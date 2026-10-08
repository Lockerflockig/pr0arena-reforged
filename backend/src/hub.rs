//! Zentrale Verwaltung: Online-User, Sessions, Warteschlange, laufende Spiele.
//!
//! Der Zustand liegt hinter einem einzigen Mutex, der nie über ein `await`
//! gehalten wird. Langsame Dinge (Decks laden) laufen in eigenen Tasks.
//! Den eigentlichen Spielzustand kennt der Hub nicht – den hat nur der GameActor.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, MutexGuard};

use rand::RngCore;
use tokio::sync::mpsc;
use tokio::time::Instant;

use crate::config::Config;
use crate::data::DataSource;
use crate::engine::{Action, CardTemplate, GameMode};
use crate::game::{ActorConfig, GameActor, GameCmd, Outbox, Participant};
use crate::net::protocol::{GameSummary, PlayerInfo, QueueEntry, ServerMsg, UserInfo};
use crate::settings::SettingsStore;

struct UserEntry {
    info: UserInfo,
    conn: Option<Outbox>,
    /// Gesetzt ab Matchmaking (auch während das Spiel noch geladen wird)
    game: Option<String>,
    spectating: Option<String>,
    queued: Option<Ticket>,
}

#[derive(Clone)]
struct Ticket {
    mode: String,
    deck_id: i64,
    since: Instant,
}

struct GameEntry {
    tx: mpsc::UnboundedSender<GameCmd>,
    mode: String,
    players: [PlayerInfo; 2],
    spectators: usize,
}

struct Session {
    user_id: i64,
    expires: Instant,
}

#[derive(Default)]
struct State {
    users: HashMap<i64, UserEntry>,
    sessions: HashMap<String, Session>,
    games: HashMap<String, GameEntry>,
    next_conn: u64,
}

pub struct Hub {
    state: Mutex<State>,
    pub data: Arc<dyn DataSource>,
    pub settings: Arc<SettingsStore>,
    pub cfg: Config,
}

/// Wer in ein neues Spiel kommt
enum Seat {
    Human { user_id: i64, deck_id: i64 },
    Bot { opponent_of: i64 },
}

fn random_id(bytes: usize) -> String {
    let mut buf = vec![0u8; bytes];
    rand::thread_rng().fill_bytes(&mut buf);
    buf.iter().map(|b| format!("{b:02x}")).collect()
}

impl Hub {
    pub fn new(data: Arc<dyn DataSource>, settings: Arc<SettingsStore>, cfg: Config) -> Arc<Self> {
        Arc::new(Self { state: Mutex::new(State::default()), data, settings, cfg })
    }

    fn lock(&self) -> MutexGuard<'_, State> {
        self.state.lock().expect("Hub-Mutex vergiftet")
    }

    // ==================== Verbindungen & Sessions ====================

    /// Registriert eine neue Verbindung. Eine ältere Verbindung desselben Users
    /// wird ersetzt (z.B. zweiter Tab). Läuft ein Spiel, wird neu angehängt.
    pub fn connect(&self, info: UserInfo, tx: mpsc::UnboundedSender<ServerMsg>) -> Outbox {
        let mut st = self.lock();
        st.next_conn += 1;
        let outbox = Outbox { conn_id: st.next_conn, tx };
        let user_id = info.id;

        let entry = st.users.entry(user_id).or_insert_with(|| UserEntry {
            info: info.clone(),
            conn: None,
            game: None,
            spectating: None,
            queued: None,
        });
        entry.info = info;
        if let Some(old) = entry.conn.replace(outbox.clone()) {
            old.send(ServerMsg::Replaced);
        }
        let game = entry.game.clone();
        let spectating = entry.spectating.take();

        if let Some(gid) = spectating
            && let Some(g) = st.games.get_mut(&gid)
        {
            g.spectators = g.spectators.saturating_sub(1);
        }
        if let Some(g) = game.and_then(|gid| st.games.get(&gid)) {
            let _ = g.tx.send(GameCmd::Attach { user_id, outbox: outbox.clone() });
        }
        outbox
    }

    pub fn create_session(&self, user_id: i64) -> String {
        let id = random_id(32);
        let expires = Instant::now() + self.cfg.session_ttl;
        self.lock().sessions.insert(id.clone(), Session { user_id, expires });
        id
    }

    /// Gültige Session → User-Info (Session wird verlängert).
    pub fn resume(&self, session: &str) -> Option<UserInfo> {
        let mut st = self.lock();
        let ttl = self.cfg.session_ttl;
        let s = st.sessions.get_mut(session)?;
        if s.expires <= Instant::now() {
            st.sessions.remove(session);
            return None;
        }
        s.expires = Instant::now() + ttl;
        let user_id = s.user_id;
        st.users.get(&user_id).map(|u| u.info.clone())
    }

    pub fn disconnect(&self, user_id: i64, conn_id: u64) {
        let mut st = self.lock();
        let Some(entry) = st.users.get_mut(&user_id) else { return };
        if entry.conn.as_ref().is_none_or(|c| c.conn_id != conn_id) {
            return; // ältere, bereits ersetzte Verbindung
        }
        entry.conn = None;
        let was_queued = entry.queued.take().is_some();
        let spectating = entry.spectating.take();
        let game = entry.game.clone();

        if let Some(g) = spectating.and_then(|gid| st.games.get_mut(&gid)) {
            g.spectators = g.spectators.saturating_sub(1);
            let _ = g.tx.send(GameCmd::Unspectate { conn_id });
        }
        if let Some(g) = game.and_then(|gid| st.games.get(&gid)) {
            let _ = g.tx.send(GameCmd::Detach { user_id, conn_id });
        }
        if was_queued {
            self.broadcast_lobby(&st);
        }
    }

    /// Abgelaufene Sessions und verwaiste User entfernen (regelmäßig aufrufen).
    pub fn cleanup(&self) {
        let mut st = self.lock();
        let now = Instant::now();
        st.sessions.retain(|_, s| s.expires > now);
        let with_session: std::collections::HashSet<i64> = st.sessions.values().map(|s| s.user_id).collect();
        st.users
            .retain(|id, u| u.conn.is_some() || u.game.is_some() || with_session.contains(id));
    }

    // ==================== Lobby ====================

    fn lobby_msg(st: &State) -> ServerMsg {
        let mut queue: Vec<(&Ticket, &UserEntry)> =
            st.users.values().filter_map(|u| u.queued.as_ref().map(|t| (t, u))).collect();
        queue.sort_by_key(|(t, _)| t.since);
        let mut games: Vec<GameSummary> = st
            .games
            .iter()
            .map(|(id, g)| GameSummary {
                game_id: id.clone(),
                mode: g.mode.clone(),
                players: g.players.clone(),
                spectators: g.spectators,
            })
            .collect();
        games.sort_by(|a, b| a.game_id.cmp(&b.game_id));
        ServerMsg::Lobby {
            queue: queue
                .into_iter()
                .map(|(t, u)| QueueEntry { name: u.info.name.clone(), avatar: u.info.avatar.clone(), mode: t.mode.clone() })
                .collect(),
            games,
        }
    }

    fn broadcast_lobby(&self, st: &State) {
        let msg = Self::lobby_msg(st);
        for conn in st.users.values().filter_map(|u| u.conn.as_ref()) {
            conn.send(msg.clone());
        }
    }

    pub fn lobby(&self) -> ServerMsg {
        Self::lobby_msg(&self.lock())
    }

    // ==================== Matchmaking ====================

    pub fn queue_join(self: &Arc<Self>, user_id: i64, mode_id: String, deck_id: i64, vs_bot: bool) -> Result<(), String> {
        let snapshot = self.settings.get();
        let mode = snapshot.registry.get(&mode_id).ok_or("Diesen Spielmodus gibt es gerade nicht")?;
        if vs_bot && !snapshot.bots_enabled {
            return Err("Spiele gegen die KI sind gerade deaktiviert".into());
        }

        let mut st = self.lock();
        let entry = st.users.get_mut(&user_id).ok_or("Nicht angemeldet")?;
        if entry.game.is_some() {
            return Err("Du bist bereits in einem Spiel".into());
        }
        if entry.spectating.is_some() {
            return Err("Verlasse zuerst den Zuschauermodus".into());
        }

        if vs_bot {
            entry.queued = None;
            let game_id = random_id(8);
            entry.game = Some(game_id.clone());
            self.broadcast_lobby(&st);
            drop(st);
            let seats = [Seat::Human { user_id, deck_id }, Seat::Bot { opponent_of: user_id }];
            tokio::spawn(self.clone().start_game(game_id, mode_id, mode, seats));
            return Ok(());
        }

        // Gegner mit gleichem Modus suchen (wer am längsten wartet, zuerst)
        let opponent = st
            .users
            .iter()
            .filter(|(id, u)| **id != user_id && u.queued.as_ref().is_some_and(|t| t.mode == mode_id))
            .min_by_key(|(_, u)| u.queued.as_ref().map(|t| t.since))
            .map(|(id, u)| (*id, u.queued.as_ref().map(|t| t.deck_id).unwrap_or_default()));

        match opponent {
            Some((opp_id, opp_deck)) => {
                let game_id = random_id(8);
                for id in [user_id, opp_id] {
                    let u = st.users.get_mut(&id).expect("existiert");
                    u.queued = None;
                    u.game = Some(game_id.clone());
                }
                self.broadcast_lobby(&st);
                drop(st);
                let seats =
                    [Seat::Human { user_id: opp_id, deck_id: opp_deck }, Seat::Human { user_id, deck_id }];
                tokio::spawn(self.clone().start_game(game_id, mode_id, mode, seats));
            }
            None => {
                let entry = st.users.get_mut(&user_id).expect("existiert");
                entry.queued = Some(Ticket { mode: mode_id.clone(), deck_id, since: Instant::now() });
                if let Some(c) = &entry.conn {
                    c.send(ServerMsg::Queued { mode: mode_id });
                }
                self.broadcast_lobby(&st);
            }
        }
        Ok(())
    }

    pub fn queue_leave(&self, user_id: i64) {
        let mut st = self.lock();
        if let Some(u) = st.users.get_mut(&user_id)
            && u.queued.take().is_some()
        {
            if let Some(c) = &u.conn {
                c.send(ServerMsg::QueueLeft);
            }
            self.broadcast_lobby(&st);
        }
    }

    async fn load_human(&self, user_id: i64, deck_id: i64) -> Result<(Participant, Vec<CardTemplate>), String> {
        let decks = self.data.user_decks(user_id).await.map_err(|e| {
            tracing::warn!("Decks von {user_id} nicht ladbar: {e}");
            "Deine Decks konnten nicht geladen werden".to_string()
        })?;
        if !decks.iter().any(|d| d.id == deck_id) {
            return Err("Dieses Deck gehört dir nicht".into());
        }
        let cards = self.data.deck_cards(deck_id).await.map_err(|e| {
            tracing::warn!("Deck {deck_id} nicht ladbar: {e}");
            "Dein Deck konnte nicht geladen werden".to_string()
        })?;
        let info = self.lock().users.get(&user_id).map(|u| u.info.clone()).ok_or("Spieler nicht mehr da")?;
        Ok((Participant::Human { user_id, name: info.name, avatar: info.avatar, deck_id }, cards))
    }

    async fn load_seat(&self, seat: &Seat) -> Result<(Participant, Vec<CardTemplate>), String> {
        match *seat {
            Seat::Human { user_id, deck_id } => self.load_human(user_id, deck_id).await,
            Seat::Bot { opponent_of } => {
                let d = self.data.random_deck(opponent_of).await.map_err(|e| {
                    tracing::warn!("Bot-Deck nicht ladbar: {e}");
                    "Für die KI wurde kein Deck gefunden".to_string()
                })?;
                Ok((
                    Participant::Bot { owner_id: d.owner_id, name: d.owner_name, avatar: d.owner_avatar, deck_id: d.deck_id },
                    d.cards,
                ))
            }
        }
    }

    async fn start_game(self: Arc<Self>, game_id: String, mode_id: String, mode: Arc<dyn GameMode>, seats: [Seat; 2]) {
        let humans: Vec<i64> = seats
            .iter()
            .filter_map(|s| match s {
                Seat::Human { user_id, .. } => Some(*user_id),
                Seat::Bot { .. } => None,
            })
            .collect();

        let loaded = async {
            let (a, b) = tokio::join!(self.load_seat(&seats[0]), self.load_seat(&seats[1]));
            let ((p1, d1), (p2, d2)) = (a?, b?);
            let game = mode.create([d1, d2], rand::random()).map_err(|e| e.to_string())?;
            Ok::<_, String>((p1, p2, game))
        }
        .await;

        let mut st = self.lock();
        let (p1, p2, game) = match loaded {
            Ok(x) => x,
            Err(msg) => {
                tracing::warn!("Spiel {game_id} konnte nicht starten: {msg}");
                for id in &humans {
                    if let Some(u) = st.users.get_mut(id) {
                        u.game = None;
                        if let Some(c) = &u.conn {
                            c.send(ServerMsg::error(format!("Spiel konnte nicht starten: {msg}")));
                        }
                    }
                }
                self.broadcast_lobby(&st);
                return;
            }
        };

        let conn_of = |p: &Participant| p.human_id().and_then(|id| st.users.get(&id)).and_then(|u| u.conn.clone());
        let players = [(p1.clone(), conn_of(&p1)), (p2.clone(), conn_of(&p2))];
        let info = |p: &Participant| PlayerInfo {
            name: p.name().to_string(),
            avatar: p.avatar().to_string(),
            bot: p.is_bot(),
            connected: true,
            forfeits_in: None,
        };
        let cfg = ActorConfig {
            disconnect_grace: self.cfg.disconnect_grace,
            idle_timeout: self.cfg.idle_timeout,
            bot_delay: self.cfg.bot_delay,
        };
        let tx = GameActor::spawn(game_id.clone(), mode_id.clone(), game, players, cfg, self.clone(), self.data.clone());
        st.games.insert(game_id, GameEntry { tx, mode: mode_id, players: [info(&p1), info(&p2)], spectators: 0 });
        self.broadcast_lobby(&st);
    }

    /// Vom GameActor aufgerufen, wenn das Spiel abgeschlossen ist.
    pub fn game_closed(&self, game_id: &str) {
        let mut st = self.lock();
        st.games.remove(game_id);
        for u in st.users.values_mut() {
            if u.game.as_deref() == Some(game_id) {
                u.game = None;
            }
            if u.spectating.as_deref() == Some(game_id) {
                u.spectating = None;
            }
        }
        self.broadcast_lobby(&st);
    }

    // ==================== Im Spiel ====================

    fn game_tx(&self, user_id: i64) -> Result<mpsc::UnboundedSender<GameCmd>, String> {
        let st = self.lock();
        let gid = st.users.get(&user_id).and_then(|u| u.game.clone()).ok_or("Du bist in keinem Spiel")?;
        st.games.get(&gid).map(|g| g.tx.clone()).ok_or_else(|| "Das Spiel wird noch vorbereitet".into())
    }

    pub fn action(&self, user_id: i64, action: Action) -> Result<(), String> {
        let _ = self.game_tx(user_id)?.send(GameCmd::Action { user_id, action });
        Ok(())
    }

    pub fn forfeit(&self, user_id: i64) -> Result<(), String> {
        let _ = self.game_tx(user_id)?.send(GameCmd::Forfeit { user_id });
        Ok(())
    }

    /// Spiel per Admin abbrechen.
    pub fn abort_game(&self, game_id: &str) -> bool {
        self.lock().games.get(game_id).is_some_and(|g| g.tx.send(GameCmd::Abort).is_ok())
    }

    pub fn game_count(&self) -> usize {
        self.lock().games.len()
    }

    // ==================== Zuschauen ====================

    pub fn spectate(&self, user_id: i64, game_id: &str) -> Result<(), String> {
        let mut st = self.lock();
        let entry = st.users.get(&user_id).ok_or("Nicht angemeldet")?;
        if entry.game.is_some() {
            return Err("Während eines eigenen Spiels kannst du nicht zuschauen".into());
        }
        let outbox = entry.conn.clone().ok_or("Keine Verbindung")?;
        let previous = entry.spectating.clone();
        if previous.as_deref() == Some(game_id) {
            return Ok(());
        }
        if !st.games.contains_key(game_id) {
            return Err("Dieses Spiel läuft nicht mehr".into());
        }
        if let Some(g) = previous.and_then(|p| st.games.get_mut(&p)) {
            g.spectators = g.spectators.saturating_sub(1);
            let _ = g.tx.send(GameCmd::Unspectate { conn_id: outbox.conn_id });
        }
        let g = st.games.get_mut(game_id).expect("geprüft");
        g.spectators += 1;
        let _ = g.tx.send(GameCmd::Spectate { outbox: outbox.clone() });
        if let Some(u) = st.users.get_mut(&user_id) {
            u.queued = None;
            u.spectating = Some(game_id.to_string());
        }
        self.broadcast_lobby(&st);
        Ok(())
    }

    pub fn spectate_leave(&self, user_id: i64) {
        let mut st = self.lock();
        let Some(u) = st.users.get_mut(&user_id) else { return };
        let Some(gid) = u.spectating.take() else { return };
        let conn = u.conn.clone();
        if let Some(c) = &conn {
            c.send(ServerMsg::SpectateLeft);
        }
        if let Some(g) = st.games.get_mut(&gid) {
            g.spectators = g.spectators.saturating_sub(1);
            if let Some(c) = conn {
                let _ = g.tx.send(GameCmd::Unspectate { conn_id: c.conn_id });
            }
        }
        self.broadcast_lobby(&st);
    }
}
