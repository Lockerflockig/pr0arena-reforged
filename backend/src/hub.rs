//! Zentrale Verwaltung: Online-User, Warteschlange, laufende Spiele.
//! (Sitzungen sind signierte Tokens, siehe `session.rs` – der Hub speichert sie nicht.)
//!
//! Der Zustand liegt hinter einem einzigen Mutex, der nie über ein `await`
//! gehalten wird. Langsame Dinge (Decks laden) laufen in eigenen Tasks.
//! Den eigentlichen Spielzustand kennt der Hub nicht – den hat nur der GameActor.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;

use rand::RngCore;
use rand::seq::SliceRandom;
use tokio::sync::mpsc;
use tokio::time::Instant;

use crate::accounts::Accounts;
use crate::assets::AssetStore;
use crate::bots::{self, DeckStats};
use crate::card_layouts::CardLayouts;
use crate::cardbacks::{CardBackStore, GameRecord};
use crate::cards::CardBalance;
use crate::changelog::ChangeLog;
use crate::config::Config;
use crate::data::{BotDeck, DataSource};
use crate::deck_store::{DeckStore, StoredDeck};
use crate::engine::{Action, CardTemplate, EndReason, GameMode, Outcome};
use crate::game::{ActorConfig, GameActor, GameCmd, Outbox, Participant};
use crate::integrity::{IntegrityStore, SuspicionKind};
use crate::net::protocol::{GameSummary, PlayerInfo, QueueEntry, ServerMsg, UserInfo};
use crate::patchnotes::PatchNotes;
use crate::prefs::PrefsStore;
use crate::results::ResultStore;
use crate::settings::{SettingsStore, TurnTimerSettings};
use crate::tickets::TicketStore;
use crate::user_error::UserError;

/// Für eine neue Draft-Runde: Angebote ohne Sperren, Einstellungen, ggf. die Sperrphase
type DraftPrep = (Vec<Vec<crate::draft_session::DraftCard>>, crate::draft_session::SessionSettings, Option<crate::draft_session::BanSetup>);

struct UserEntry {
    info: UserInfo,
    conn: Option<Outbox>,
    /// Gesetzt ab Matchmaking (auch während das Spiel noch geladen wird)
    game: Option<String>,
    spectating: Option<String>,
    queued: Option<Ticket>,
    /// Laufende Draft-Runde (vor dem Spiel)
    draft: Option<String>,
    /// Turnier, in dem der Spieler gerade ist (offen oder laufend, noch nicht ausgeschieden zählt nicht extra)
    tournament: Option<String>,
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
    /// Menschliche Spieler (id, Name) – für die Prüfung von Zuschauern
    humans: Vec<(i64, String)>,
    started: Instant,
}

struct TournamentEntry {
    tx: Option<mpsc::UnboundedSender<crate::tournament::TournamentCmd>>,
    view: crate::tournament::TournamentView,
}

#[derive(Default)]
struct State {
    users: HashMap<i64, UserEntry>,
    games: HashMap<String, GameEntry>,
    /// Laufende Draft-Runden
    drafts: HashMap<String, mpsc::UnboundedSender<crate::draft_session::DraftCmd>>,
    /// Turniere (offen, laufend, kurz nach dem Ende)
    tournaments: HashMap<String, TournamentEntry>,
    /// Spiel-ID → Turnier
    tournament_games: HashMap<String, String>,
    /// Turnierverlauf neu begonnen: beendete Turniere, deren Task noch kurz läuft, nicht wieder in die Lobby
    hidden_tournaments: std::collections::HashSet<String>,
    next_conn: u64,
}

/// Sammlung eines Spielers (geteilt, unveränderlich)
type Collection = Arc<Vec<crate::data::OwnedCard>>;

/// So lange gilt eine geladene Sammlung (Deck prüfen → Spiel starten)
const COLLECTION_TTL: Duration = Duration::from_secs(30);

/// So lange gilt die berechnete Bestenliste (sie liest die ganze Historie); nach einem Spiel sofort neu
const LEADERBOARD_TTL: Duration = Duration::from_secs(60);

/// Wie lange die Deck-Rangliste für die KI gilt, bevor die Historie neu geladen wird
const DECK_RANKING_TTL: Duration = Duration::from_secs(10 * 60);

pub struct Hub {
    state: Mutex<State>,
    /// Erfolgreichste Decks (aus der Match-Historie), zwischengespeichert
    deck_ranking: Mutex<Option<(Instant, Arc<Vec<DeckStats>>)>>,
    /// Bestenliste, zwischengespeichert (`LEADERBOARD_TTL`, nach jedem Spielende neu)
    leaderboard_cache: Mutex<Option<(Instant, Arc<crate::leaderboard::Rankings>)>>,
    /// Sammlungen kurz zwischengespeichert: Deck prüfen und Spiel starten laden sonst zweimal von pr0data
    collections: Mutex<HashMap<i64, (Instant, Collection)>>,
    pub data: Arc<dyn DataSource>,
    pub settings: Arc<SettingsStore>,
    /// Live-Assets (Dev-Panel)
    pub assets: AssetStore,
    /// Änderungsprotokoll und veröffentlichte Patchnotes (Dev-Panel)
    pub changelog: ChangeLog,
    pub patchnotes: PatchNotes,
    /// Wertfelder für Kartenbilder (Dev-Panel „Kartenlayouts“)
    pub card_layouts: CardLayouts,
    /// Admin-Konten für Dev-Panel und Test-Admin
    pub accounts: Accounts,
    /// Eigene Kartenwerte (Dev-Panel)
    pub cards: CardBalance,
    /// Eigene Draft-Bewertungen (Dev-Panel)
    pub draft: crate::draft::DraftRatings,
    pub cfg: Config,
    /// Spielergebnisse (eigene DB)
    pub results: ResultStore,
    /// Konto-Einstellungen der Spieler (eigene DB)
    pub prefs: PrefsStore,
    /// Eigene Spielerkonten (Name + Passwort)
    pub player_accounts: crate::player_accounts::PlayerAccounts,
    /// Kartenkatalog für eigene Konten (gesetzt beim Start, wenn `CARDS_DIR` da ist)
    pub card_repo: std::sync::OnceLock<Arc<crate::card_repo::CardRepo>>,
    /// Meldungen von Spielern (Dev-Panel „Tickets“)
    pub tickets: TicketStore,
    /// Hinweise auf Mehrfach-Accounts, Verdachtsfälle, markierte Konten
    pub integrity: IntegrityStore,
    /// Kartenrückseiten, Münzen, Meilensteine (eigene DB)
    pub cardbacks: CardBackStore,
    /// Decks der Spieler (eigene DB; pr0data liefert nur die Sammlung)
    pub decks: DeckStore,
    /// Booster-Packs: Packs, ungeöffnete Packs, gezogene Karten (eigene DB)
    pub boosters: crate::boosters::BoosterStore,
}

/// Ende eines Spiels aus Sicht von Münzen und Meilensteinen
#[derive(Debug, Clone)]
pub struct GameEnd {
    pub mode: String,
    /// Menschliche Spieler: (User-ID, gewonnen? `None` = Unentschieden)
    pub humans: Vec<(i64, Option<bool>)>,
    pub pvp: bool,
    pub rounds: usize,
}

/// Modus-ID des Drafts (Lobby: ohne eigenes Deck, erst Draft-Runde)
pub const DRAFT: &str = "draft";

/// Fehler beim Anzeigenamen fürs Frontend (Sperrfrist mit Zeitpunkt)
fn nick_error(e: crate::player_accounts::PlayerAccountError) -> UserError {
    let until = match &e {
        crate::player_accounts::PlayerAccountError::NickCooldown(until) => Some(until.clone()),
        _ => None,
    };
    let err = UserError::new(e.code(), e.to_string());
    match until {
        Some(u) => err.with("until", u),
        None => err,
    }
}

fn booster_error(e: crate::boosters::BoosterError) -> UserError {
    if let crate::boosters::BoosterError::Db(err) = &e {
        tracing::error!("Booster-DB: {err}");
        return UserError::new(e.code(), "Das hat nicht geklappt – bitte später erneut versuchen");
    }
    UserError::new(e.code(), e.to_string())
}

fn not_logged_in() -> UserError {
    UserError::new("not_logged_in", "Nicht angemeldet")
}

/// Wer in ein neues Spiel kommt
enum Seat {
    Human {
        user_id: i64,
        deck_id: i64,
    },
    Bot {
        opponent_of: i64,
        name: String,
    },
    /// Deck aus einer Draft-Runde; `user_id: None` = KI namens `bot_name`
    Drafted {
        user_id: Option<i64>,
        cards: Vec<CardTemplate>,
        bot_name: String,
    },
}

fn random_id(bytes: usize) -> String {
    let mut buf = vec![0u8; bytes];
    rand::thread_rng().fill_bytes(&mut buf);
    buf.iter().map(|b| format!("{b:02x}")).collect()
}

impl Hub {
    pub fn new(data: Arc<dyn DataSource>, settings: Arc<SettingsStore>, cfg: Config) -> Arc<Self> {
        let assets = AssetStore::open(cfg.assets_dir.as_deref());
        let data_dir = cfg.data_dir.as_deref().filter(|d| !d.is_empty()).map(std::path::PathBuf::from);
        let changelog = ChangeLog::open(data_dir.as_ref().map(|d| d.join("changelog.jsonl")));
        let patchnotes = PatchNotes::open(data_dir.as_ref().map(|d| d.join("patchnotes.json")));
        let card_layouts = CardLayouts::open(data_dir.as_ref().map(|d| d.join("card_layouts.json")));
        let accounts = Accounts::open(data_dir.as_ref().map(|d| d.join("accounts.json")));
        let cards = CardBalance::open(data_dir.clone());
        let draft = crate::draft::DraftRatings::open(data_dir.as_ref().map(|d| d.join("draft_ratings.json")));
        let results_path = data_dir.as_ref().map(|d| d.join("results.sqlite"));
        if results_path.is_none() {
            tracing::warn!("DATA_DIR nicht gesetzt – Spielergebnisse nur im Speicher, weg nach Neustart");
        }
        let results =
            ResultStore::open(results_path.as_deref()).unwrap_or_else(|e| panic!("Ergebnis-DB {results_path:?} nicht nutzbar: {e}"));
        let prefs_path = data_dir.as_ref().map(|d| d.join("players.sqlite"));
        let prefs = PrefsStore::open(prefs_path.as_deref()).unwrap_or_else(|e| panic!("Spieler-DB {prefs_path:?} nicht nutzbar: {e}"));
        let player_accounts_path = data_dir.as_ref().map(|d| d.join("player_accounts.sqlite"));
        let player_accounts = crate::player_accounts::PlayerAccounts::open(player_accounts_path.as_deref())
            .unwrap_or_else(|e| panic!("Konten-DB {player_accounts_path:?} nicht nutzbar: {e}"));
        let tickets_path = data_dir.as_ref().map(|d| d.join("tickets.sqlite"));
        let tickets =
            TicketStore::open(tickets_path.as_deref()).unwrap_or_else(|e| panic!("Ticket-DB {tickets_path:?} nicht nutzbar: {e}"));
        let integrity_path = data_dir.as_ref().map(|d| d.join("integrity.sqlite"));
        let integrity = IntegrityStore::open(integrity_path.as_deref())
            .unwrap_or_else(|e| panic!("Integritäts-DB {integrity_path:?} nicht nutzbar: {e}"));
        let decks_path = data_dir.as_ref().map(|d| d.join("decks.sqlite"));
        let decks = DeckStore::open(decks_path.as_deref()).unwrap_or_else(|e| panic!("Deck-DB {decks_path:?} nicht nutzbar: {e}"));
        let cardbacks_path = data_dir.as_ref().map(|d| d.join("cardbacks.sqlite"));
        let cardbacks = CardBackStore::open(cardbacks_path.as_deref())
            .unwrap_or_else(|e| panic!("Kartenrückseiten-DB {cardbacks_path:?} nicht nutzbar: {e}"));
        let boosters_path = data_dir.as_ref().map(|d| d.join("boosters.sqlite"));
        let boosters = crate::boosters::BoosterStore::open(boosters_path.as_deref())
            .unwrap_or_else(|e| panic!("Booster-DB {boosters_path:?} nicht nutzbar: {e}"));
        Arc::new(Self {
            state: Mutex::new(State::default()),
            deck_ranking: Mutex::new(None),
            leaderboard_cache: Mutex::new(None),
            collections: Mutex::new(HashMap::new()),
            data,
            settings,
            assets,
            changelog,
            patchnotes,
            card_layouts,
            accounts,
            cards,
            draft,
            results,
            prefs,
            player_accounts,
            card_repo: std::sync::OnceLock::new(),
            tickets,
            integrity,
            cardbacks,
            decks,
            boosters,
            cfg,
        })
    }

    fn lock(&self) -> MutexGuard<'_, State> {
        self.state.lock().expect("Hub-Mutex vergiftet")
    }

    // ==================== Verbindungen & Sessions ====================

    /// Registriert eine neue Verbindung. Eine ältere Verbindung desselben Users
    /// wird ersetzt (z.B. zweiter Tab). Läuft ein Spiel, wird neu angehängt.
    pub fn connect(&self, info: UserInfo, tx: mpsc::Sender<ServerMsg>, overflow: std::sync::Arc<tokio::sync::Notify>) -> Outbox {
        let mut st = self.lock();
        st.next_conn += 1;
        let outbox = Outbox { conn_id: st.next_conn, tx, overflow };
        let user_id = info.id;

        let entry = st.users.entry(user_id).or_insert_with(|| UserEntry {
            info: info.clone(),
            conn: None,
            game: None,
            spectating: None,
            queued: None,
            draft: None,
            tournament: None,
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
        let draft = st.users.get(&user_id).and_then(|u| u.draft.clone());
        if let Some(d) = draft.and_then(|id| st.drafts.get(&id)) {
            let _ = d.send(crate::draft_session::DraftCmd::Resend { user_id });
        }
        outbox
    }

    /// Anzeigenamen wählen (eigene Konten, gleich nach dem Anmelden). Langsam (schreibt die Historie um) –
    /// per `spawn_blocking` aufrufen.
    pub fn set_nick(&self, user_id: i64, nick: &str) -> Result<String, UserError> {
        self.check_nick(user_id, nick)?;
        let nick = self.player_accounts.set_nick(user_id, nick).map_err(nick_error)?;
        self.apply_nick(user_id, &nick, false);
        Ok(nick)
    }

    /// Der Spieler ändert seinen Anzeigenamen im Profil (Sperrfrist, Sperre durch einen Admin). Nicht während
    /// eines Spiels, Drafts oder Turniers. Langsam – per `spawn_blocking`.
    pub fn change_nick(&self, user_id: i64, nick: &str) -> Result<String, UserError> {
        if self.busy(user_id) {
            return Err(UserError::new("nick_busy", "Während eines Spiels, Drafts oder Turniers nicht änderbar"));
        }
        self.check_nick(user_id, nick)?;
        let nick = self.player_accounts.change_nick(user_id, nick).map_err(nick_error)?;
        self.apply_nick(user_id, &nick, false);
        Ok(nick)
    }

    /// Ein Admin setzt den Anzeigenamen (`lock_by` = zugleich sperren). Langsam – per `spawn_blocking`.
    pub fn admin_set_nick(&self, user_id: i64, nick: &str, lock_by: Option<&str>) -> Result<String, UserError> {
        if self.busy(user_id) {
            return Err(UserError::new("player_busy", "Der Spieler ist gerade in einem Spiel, Draft oder Turnier – danach ändern"));
        }
        self.check_nick(user_id, nick)?;
        let nick = self.player_accounts.admin_set_nick(user_id, nick, lock_by).map_err(nick_error)?;
        self.apply_nick(user_id, &nick, true);
        Ok(nick)
    }

    /// Eigenes Konto, und kein anderer Spieler wird gerade so angezeigt (pr0data-Spieler, Anzeigenamen, ältere eigene
    /// Konten ohne Anzeigenamen unter ihrem Anmeldenamen)
    fn check_nick(&self, user_id: i64, nick: &str) -> Result<(), UserError> {
        if !crate::player_accounts::is_own(user_id) {
            return Err(UserError::new("nick_own_only", "Nur eigene Konten haben einen Anzeigenamen"));
        }
        let shown = self.prefs.name_shown_for_other(nick.trim(), user_id).unwrap_or_else(|e| {
            tracing::warn!("Spielerliste nicht lesbar: {e}");
            false
        });
        if shown {
            return Err(nick_error(crate::player_accounts::PlayerAccountError::NickTaken));
        }
        Ok(())
    }

    /// Neuer Anzeigename überall: bisherige Spiele, Turniere und Decks, Spielerliste, Lobby – und beim Spieler selbst
    fn apply_nick(&self, user_id: i64, nick: &str, by_admin: bool) {
        if let Err(e) = self.results.rename_player(user_id, nick) {
            tracing::error!("Ergebnis-DB: Anzeigename von {user_id} nicht übernommen: {e}");
        }
        if let Err(e) = self.decks.rename_owner(user_id, nick) {
            tracing::error!("Deck-DB: Anzeigename von {user_id} nicht übernommen: {e}");
        }
        if let Err(e) = self.prefs.rename(user_id, nick) {
            tracing::warn!("Spielerliste: Anzeigename von {user_id} nicht übernommen: {e}");
        }
        *self.leaderboard_cache.lock().expect("Mutex vergiftet") = None;
        *self.deck_ranking.lock().expect("Mutex vergiftet") = None;
        let mut st = self.lock();
        if let Some(u) = st.users.get_mut(&user_id) {
            u.info.name = nick.to_string();
            if let Some(conn) = &u.conn {
                conn.send(ServerMsg::NickChanged { name: nick.to_string(), by_admin });
            }
            self.broadcast_lobby(&st);
        }
        tracing::info!("Anzeigename {}: {user_id} → {nick}", if by_admin { "vom Admin gesetzt" } else { "gewählt" });
    }

    /// Anzeigenamen sperren (`Some(admin)`) oder freigeben; `false` = noch kein Anzeigename
    pub fn lock_nick(&self, user_id: i64, by: Option<&str>) -> Result<bool, UserError> {
        self.player_accounts.set_nick_lock(user_id, by).map_err(|e| UserError::new("account_failed", e.to_string()))
    }

    /// Spielt, draftet oder ist im Turnier
    fn busy(&self, user_id: i64) -> bool {
        self.lock().users.get(&user_id).is_some_and(|e| e.game.is_some() || e.draft.is_some() || e.tournament.is_some())
    }

    /// Anzeigenamen zurücksetzen (Dev-Panel): Ein angemeldeter Spieler wird getrennt und wählt beim Wiederverbinden
    /// einen neuen. Nicht, solange er spielt, draftet oder im Turnier ist.
    pub fn reset_nick(&self, user_id: i64) -> Result<bool, UserError> {
        if self.busy(user_id) {
            return Err(UserError::new("player_busy", "Der Spieler ist gerade in einem Spiel, Draft oder Turnier – danach zurücksetzen"));
        }
        let st = self.lock();
        let changed = self.player_accounts.clear_nick(user_id).map_err(|e| UserError::new("account_failed", e.to_string()))?;
        if changed && let Some(conn) = st.users.get(&user_id).and_then(|e| e.conn.as_ref()) {
            conn.send(ServerMsg::NickReset);
        }
        Ok(changed)
    }

    /// Spieler wird gelöscht: aus dem Hub nehmen und abmelden. Nicht, solange er spielt, draftet oder im Turnier ist.
    pub fn forget_user(&self, user_id: i64) -> Result<(), UserError> {
        let mut st = self.lock();
        if let Some(entry) = st.users.get(&user_id) {
            if entry.game.is_some() || entry.draft.is_some() || entry.tournament.is_some() {
                return Err(UserError::new("player_busy", "Der Spieler ist gerade in einem Spiel, Draft oder Turnier – danach löschen"));
            }
            if let Some(conn) = &entry.conn {
                conn.send(ServerMsg::AccountDeleted);
            }
        }
        st.users.remove(&user_id);
        self.broadcast_lobby(&st);
        drop(st);
        self.collections.lock().expect("Mutex vergiftet").remove(&user_id);
        *self.leaderboard_cache.lock().expect("Mutex vergiftet") = None;
        *self.deck_ranking.lock().expect("Mutex vergiftet") = None;
        Ok(())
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

    /// Verwaiste User entfernen (ohne Verbindung und ohne Spiel; regelmäßig aufrufen).
    pub fn cleanup(&self) {
        self.lock().users.retain(|_, u| u.conn.is_some() || u.game.is_some() || u.tournament.is_some());
    }

    /// Beim Herunterfahren: alle Spiele abbrechen und alle Verbundenen informieren.
    pub fn shutdown(&self, notice: UserError) {
        let st = self.lock();
        for g in st.games.values() {
            let _ = g.tx.send(GameCmd::End(Outcome::draw(EndReason::Aborted)));
        }
        for d in st.drafts.values() {
            let _ = d.send(crate::draft_session::DraftCmd::Abort);
        }
        for t in st.tournaments.values().filter_map(|t| t.tx.as_ref()) {
            let _ = t.send(crate::tournament::TournamentCmd::Cancel);
        }
        for conn in st.users.values().filter_map(|u| u.conn.as_ref()) {
            conn.send(ServerMsg::Notice { notice: notice.clone() });
        }
    }

    // ==================== Lobby ====================

    fn lobby_msg(st: &State) -> ServerMsg {
        let mut queue: Vec<(&Ticket, &UserEntry)> = st.users.values().filter_map(|u| u.queued.as_ref().map(|t| (t, u))).collect();
        queue.sort_by_key(|(t, _)| t.since);
        let mut games: Vec<GameSummary> = st
            .games
            .iter()
            .map(|(id, g)| GameSummary { game_id: id.clone(), mode: g.mode.clone(), players: g.players.clone(), spectators: g.spectators })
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

    /// Geänderte Einstellungen an alle Verbundenen
    pub fn push_config(&self) {
        let s = self.settings.get();
        let msg = ServerMsg::Config {
            modes: s.modes(),
            bots_enabled: s.bots_enabled,
            deck_rules: s.deck_rules,
            features: s.features.clone(),
            ui: s.ui,
            tournaments: self.tournaments_enabled(),
            assets: self.assets.manifest(),
        };
        let st = self.lock();
        for conn in st.users.values().filter_map(|u| u.conn.as_ref()) {
            conn.send(msg.clone());
        }
    }

    /// Laufendes Spiel eines Users (nur wenn es schon gestartet ist)
    pub fn current_game(&self, user_id: i64) -> Option<String> {
        let st = self.lock();
        st.users.get(&user_id).and_then(|u| u.game.clone()).filter(|g| st.games.contains_key(g))
    }

    pub fn lobby(&self) -> ServerMsg {
        Self::lobby_msg(&self.lock())
    }

    // ==================== Matchmaking ====================

    pub fn queue_join(self: &Arc<Self>, user_id: i64, mode_id: String, deck_id: i64, vs_bot: bool) -> Result<(), UserError> {
        let snapshot = self.settings.get();
        let timer = snapshot.turn_timer;
        let mode =
            snapshot.registry.get(&mode_id).ok_or_else(|| UserError::new("mode_unavailable", "Diesen Spielmodus gibt es gerade nicht"))?;
        if vs_bot && !snapshot.bots_enabled {
            return Err(UserError::new("bots_disabled", "Spiele gegen die KI sind gerade deaktiviert"));
        }

        let mut st = self.lock();
        let entry = st.users.get_mut(&user_id).ok_or_else(not_logged_in)?;
        if entry.game.is_some() {
            return Err(UserError::new("already_in_game", "Du bist bereits in einem Spiel"));
        }
        if entry.spectating.is_some() {
            return Err(UserError::new("leave_spectating_first", "Verlasse zuerst den Zuschauermodus"));
        }
        if entry.tournament.is_some() {
            return Err(UserError::new("in_tournament", "Du bist in einem Turnier – erst verlassen oder warten, bis es vorbei ist"));
        }

        if vs_bot {
            entry.queued = None;
            let game_id = random_id(8);
            entry.game = Some(game_id.clone());
            self.broadcast_lobby(&st);
            drop(st);
            if mode_id == DRAFT {
                self.supervise_start(game_id.clone(), self.clone().run_draft_match(game_id, mode, timer, [Some(user_id), None]));
                return Ok(());
            }
            let seats = [Seat::Human { user_id, deck_id }, Seat::Bot { opponent_of: user_id, name: crate::bot_names::pick(&[]) }];
            self.supervise_start(game_id.clone(), self.clone().start_game(game_id, mode_id, mode, timer, seats));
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
                if mode_id == DRAFT {
                    self.supervise_start(
                        game_id.clone(),
                        self.clone().run_draft_match(game_id, mode, timer, [Some(opp_id), Some(user_id)]),
                    );
                    return Ok(());
                }
                let seats = [Seat::Human { user_id: opp_id, deck_id: opp_deck }, Seat::Human { user_id, deck_id }];
                self.supervise_start(game_id.clone(), self.clone().start_game(game_id, mode_id, mode, timer, seats));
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

    // ==================== Decks ====================

    /// Decks eines Spielers (eigene Deck-DB)
    pub fn user_decks(&self, user: &UserInfo) -> Result<Vec<crate::data::DeckInfo>, UserError> {
        self.decks.list(user.id).map_err(|e| {
            tracing::error!("Deck-DB: Decks von {} nicht lesbar: {e}", user.id);
            UserError::new("decks_load_failed", "Deine Decks konnten nicht geladen werden")
        })
    }

    /// Karten eines gespeicherten Decks aus der aktuellen Sammlung des Besitzers
    async fn deck_cards(&self, deck: &StoredDeck) -> Result<Vec<CardTemplate>, UserError> {
        let owned = self.collection(deck.user_id).await?;
        crate::decks::resolve(&deck.card_ids, &owned)
    }

    /// Sammlung eines Spielers; bis `COLLECTION_TTL` aus dem Zwischenspeicher
    async fn collection(&self, user_id: i64) -> Result<Collection, UserError> {
        if let Some((at, cards)) = self.collections.lock().expect("Mutex vergiftet").get(&user_id)
            && at.elapsed() < COLLECTION_TTL
        {
            return Ok(cards.clone());
        }
        let cards = Arc::new(self.user_cards(user_id).await.map_err(|e| {
            tracing::warn!("Sammlung von {user_id} nicht ladbar: {e}");
            UserError::new("collection_load_failed", "Die Sammlung konnte nicht geladen werden")
        })?);
        self.remember_collection(user_id, cards.clone());
        Ok(cards)
    }

    /// Sammlung frisch laden: pr0data bzw. Karten-Repo, dazu gezogene Booster-Karten (pr0data-Konten, Funktion an)
    pub async fn user_cards(&self, user_id: i64) -> Result<Vec<crate::data::OwnedCard>, crate::api::ApiError> {
        let mut cards = self.data.user_cards(user_id).await?;
        if self.boosters_on()
            && !crate::player_accounts::is_own(user_id)
            && let Some(repo) = self.card_repo.get()
        {
            // schon besessene Karte in derselben Version nicht doppelt anbieten
            let key = |c: &crate::data::OwnedCard| (c.base_card_id, c.variant.as_deref().unwrap_or("").to_lowercase());
            let have: std::collections::HashSet<_> = cards.iter().map(key).collect();
            let pulled = self.boosters.collection(user_id, &repo.all());
            cards.extend(pulled.into_iter().filter(|c| !have.contains(&key(c))));
        }
        Ok(cards)
    }

    /// Funktion an? Unbekannte gelten als an (wie im Frontend)
    pub fn feature(&self, name: &str) -> bool {
        self.settings.get().features.get(name).copied().unwrap_or(true)
    }

    pub fn boosters_on(&self) -> bool {
        self.settings.get().features.get(crate::boosters::FEATURE).copied().unwrap_or(false)
    }

    pub fn boosters_allowed(&self) -> Result<(), UserError> {
        if self.boosters_on() { Ok(()) } else { Err(UserError::new("feature_off", "Diese Funktion ist gerade aus")) }
    }

    /// Packs kaufen: Dunkle Materie abziehen, ungeöffnete Packs gutschreiben
    pub fn buy_boosters(&self, user_id: i64, pack_id: &str, count: u32) -> Result<(), UserError> {
        use crate::boosters::{BoosterError, MAX_AT_ONCE};
        self.boosters_allowed()?;
        if !(1..=MAX_AT_ONCE).contains(&count) {
            return Err(booster_error(BoosterError::Invalid(format!("1–{MAX_AT_ONCE} Packs auf einmal"))));
        }
        let def = self.boosters.pack(pack_id).filter(|p| p.active).ok_or_else(|| booster_error(BoosterError::Unknown))?;
        let total = i64::from(def.price) * i64::from(count);
        self.cardbacks
            .spend(user_id, total, &format!("Booster: {count} × {}", def.name))
            .map_err(|e| UserError::new(e.code(), e.to_string()))?;
        if let Err(e) = self.boosters.add(user_id, pack_id, count) {
            // Packs nicht gutgeschrieben → Dunkle Materie zurück
            if let Err(refund) = self.cardbacks.add_coins(user_id, total, "Booster: Erstattung") {
                tracing::error!("Booster-Kauf von {user_id}: Erstattung von {total} fehlgeschlagen: {refund}");
            }
            return Err(booster_error(e));
        }
        Ok(())
    }

    /// Gezogene Karten mit Anzahl und Aufwertung, dazu ziehbare Karten je Set (Seite „Sammlung“)
    pub fn pulls(&self, user_id: i64) -> Result<ServerMsg, UserError> {
        self.boosters_allowed()?;
        let (repo, available) = self.card_repo.get().map(|r| (r.all(), r.with_images())).unwrap_or_default();
        Ok(ServerMsg::Pulls {
            cards: self.boosters.collection_view(user_id, &repo, &available),
            sets: crate::boosters::set_totals(&available),
        })
    }

    /// Eine Karte aufwerten (`Some`) oder alles, was geht (`None`, behält je Version eine Kopie)
    pub fn upgrade_card(&self, user_id: i64, card_id: Option<i64>) -> Result<Vec<crate::boosters::UpgradeStep>, UserError> {
        self.boosters_allowed()?;
        let cards = self.card_repo.get().ok_or_else(|| booster_error(crate::boosters::BoosterError::NoCards))?;
        let (repo, available) = (cards.all(), cards.with_images());
        let steps = match card_id {
            Some(id) => vec![self.boosters.upgrade(user_id, id, &repo, &available).map_err(booster_error)?],
            None => self.boosters.auto_upgrade(user_id, &repo, &available).map_err(booster_error)?,
        };
        self.collections.lock().expect("Mutex vergiftet").remove(&user_id);
        Ok(steps)
    }

    /// Packs öffnen; die Sammlung wird danach frisch geladen (neue Karten im Deck-Editor)
    pub fn open_boosters(&self, user_id: i64, pack_id: &str, count: u32) -> Result<Vec<Vec<crate::boosters::PulledCard>>, UserError> {
        use crate::boosters::{BoosterError, MAX_AT_ONCE};
        self.boosters_allowed()?;
        if !(1..=MAX_AT_ONCE).contains(&count) {
            return Err(booster_error(BoosterError::Invalid(format!("1–{MAX_AT_ONCE} Packs auf einmal"))));
        }
        let repo = self.card_repo.get().ok_or_else(|| booster_error(BoosterError::NoCards))?;
        let (settings, off) = (self.settings.get(), self.cards.disabled());
        let allowed = |c: &crate::data::OwnedCard| settings.set_enabled(c.set.as_deref()) && !off.contains(&c.base_card_id);
        let packs = self
            .boosters
            .open_packs(user_id, pack_id, count, &repo.with_images(), allowed, &mut rand::thread_rng())
            .map_err(booster_error)?;
        self.collections.lock().expect("Mutex vergiftet").remove(&user_id);
        Ok(packs)
    }

    /// Frisch geladene Sammlung merken (z.B. aus dem Deck-Editor); alte Einträge fallen dabei raus
    pub fn remember_collection(&self, user_id: i64, cards: Collection) {
        let mut map = self.collections.lock().expect("Mutex vergiftet");
        map.retain(|_, (at, _)| at.elapsed() < COLLECTION_TTL);
        map.insert(user_id, (Instant::now(), cards));
    }

    async fn load_human(&self, user_id: i64, deck_id: i64) -> Result<(Participant, Vec<CardTemplate>), UserError> {
        let deck = self.decks.get_owned(user_id, deck_id).map_err(crate::decks::store_err("deck_load_failed", "Deck laden"))?;
        let cards = self.deck_cards(&deck).await?;
        let deck_name = deck.name;
        let info = self
            .lock()
            .users
            .get(&user_id)
            .map(|u| u.info.clone())
            .ok_or_else(|| UserError::new("player_gone", "Spieler nicht mehr da"))?;
        let hide_hand = self.prefs.get(user_id).hide_hand_from_spectators;
        let card_back = self.cardbacks.for_deck(user_id, deck_id).map(|d| d.image);
        Ok((Participant::Human { user_id, name: info.name, avatar: info.avatar, deck_id, deck_name, hide_hand, card_back }, cards))
    }

    /// Lädt Spieler + Deck. Ein Spielerdeck muss den aktuellen Regeln entsprechen (die Einstellungen
    /// können sich seit dem Anmelden geändert haben). Beim KI-Deck werden Karten aus
    /// ausgeschalteten Sets herausgenommen – die KI kann ihr Deck nicht anpassen.
    async fn load_seat(&self, seat: &Seat) -> Result<(Participant, Vec<CardTemplate>), UserError> {
        if let Seat::Drafted { user_id, cards, bot_name } = seat {
            return self.drafted_seat(*user_id, cards.clone(), bot_name.clone());
        }
        let (who, mut cards) = self.load_seat_raw(seat).await?;
        self.cards.apply_templates(&mut cards);
        let settings = self.settings.get();
        match seat {
            Seat::Human { .. } | Seat::Drafted { .. } => crate::decks::check_playable(&cards, &settings, &self.cards.disabled())?,
            Seat::Bot { .. } => {
                let off = self.cards.disabled();
                cards.retain(|c| settings.set_enabled(c.set.as_deref()) && !off.contains(&i64::from(c.base_card_id)));
                if cards.is_empty() {
                    return Err(UserError::new(
                        "bot_deck_only_disabled_sets",
                        "Das KI-Deck enthält nur Karten aus ausgeschalteten Sets – bitte erneut versuchen",
                    ));
                }
            }
        }
        Ok((who, cards))
    }

    /// Prüft vor dem Anmelden, ob mit dem Deck gespielt werden darf (Lobby-Hinweis und Warteschlange).
    pub async fn check_deck(&self, user_id: i64, deck_id: i64) -> Result<(), UserError> {
        let (_, mut cards) = self.load_human(user_id, deck_id).await?;
        self.cards.apply_templates(&mut cards);
        crate::decks::check_playable(&cards, &self.settings.get(), &self.cards.disabled())
    }

    async fn load_seat_raw(&self, seat: &Seat) -> Result<(Participant, Vec<CardTemplate>), UserError> {
        match *seat {
            Seat::Human { user_id, deck_id } => self.load_human(user_id, deck_id).await,
            Seat::Drafted { user_id, ref cards, ref bot_name } => self.drafted_seat(user_id, cards.clone(), bot_name.clone()),
            Seat::Bot { opponent_of, ref name } => {
                let d = match self.top_deck(opponent_of).await {
                    Some(d) => d,
                    None => match self.random_bot_deck(opponent_of).await {
                        Some(d) => d,
                        None => self.catalog_bot_deck()?,
                    },
                };
                // Deck eines Spielers: die KI tritt mit seinem Namen (eigene Konten: Anzeigename), Bild und der
                // Rückseite des Decks an. Eigenes Konto ohne Anzeigenamen: KI-Name – nie den Anmeldenamen.
                let shown = match d.owner_id {
                    0 => None,
                    id if crate::player_accounts::is_own(id) => self.player_accounts.nick(id),
                    _ => Some(d.owner_name.clone()),
                };
                let (owner, display, avatar, card_back) = match shown {
                    Some(n) => {
                        let avatar = crate::avatars::url_of(self, d.owner_id).unwrap_or(d.owner_avatar);
                        (n.clone(), n, avatar, self.cardbacks.for_deck(d.owner_id, d.deck_id).map(|b| b.image))
                    }
                    None if d.owner_id == 0 => (d.owner_name, name.clone(), String::new(), None),
                    None => (name.clone(), name.clone(), String::new(), None),
                };
                Ok((
                    Participant::Bot {
                        owner_id: d.owner_id,
                        name: owner,
                        avatar,
                        deck_id: d.deck_id,
                        deck_name: d.deck_name,
                        display,
                        card_back,
                    },
                    d.cards,
                ))
            }
        }
    }

    async fn deck_ranking(&self) -> Option<Arc<Vec<DeckStats>>> {
        if let Some((at, ranking)) = &*self.deck_ranking.lock().expect("Mutex vergiftet")
            && at.elapsed() < DECK_RANKING_TTL
        {
            return Some(ranking.clone());
        }
        let results = match self.results.all() {
            Ok(r) => r,
            Err(e) => {
                tracing::warn!("Ergebnisse für KI-Deckwahl nicht lesbar: {e}");
                return None;
            }
        };
        // Decks markierter Konten spielt die KI nicht
        let flagged = self.flagged_ids();
        let mut ranking = bots::rank_decks(&results);
        ranking.retain(|d| !flagged.contains(&d.owner_id));
        let ranking = Arc::new(ranking);
        *self.deck_ranking.lock().expect("Mutex vergiftet") = Some((Instant::now(), ranking.clone()));
        Some(ranking)
    }

    /// Gespeichertes Deck als KI-Deck; `None`, wenn es nicht (mehr) spielbar ist
    async fn bot_deck_from(&self, deck: StoredDeck) -> Option<BotDeck> {
        match self.deck_cards(&deck).await {
            Ok(cards) if !cards.is_empty() => Some(BotDeck {
                deck_id: deck.id,
                deck_name: deck.name,
                owner_id: deck.user_id,
                owner_name: deck.owner_name,
                owner_avatar: deck.owner_avatar,
                cards,
            }),
            Ok(_) => None,
            Err(e) => {
                tracing::info!("KI: Deck {} von {} nicht spielbar ({})", deck.id, deck.user_id, e.message);
                None
            }
        }
    }

    /// Zufälliges Deck aus den erfolgreichsten (nicht vom Gegner selbst).
    /// `None` → Aufrufer nimmt ein beliebiges Zufallsdeck (z.B. noch keine Historie).
    async fn top_deck(&self, opponent: i64) -> Option<BotDeck> {
        let ranking = self.deck_ranking().await?;
        let pick = bots::top_decks_against(&ranking, opponent).choose(&mut rand::thread_rng()).map(|d| (*d).clone())?;
        // gelöschtes oder inzwischen fremdes Deck → Rückfall
        let deck = self
            .decks
            .get(pick.deck_id)
            .map_err(|e| tracing::error!("Deck-DB: Top-Deck {} nicht lesbar: {e}", pick.deck_id))
            .ok()
            .flatten()
            .filter(|d| d.user_id == pick.owner_id)?;
        let mut d = self.bot_deck_from(deck).await?;
        tracing::info!("KI spielt Top-Deck {} von {} ({}:{})", pick.deck_id, pick.owner_name, pick.wins, pick.losses);
        // Name/Avatar aus der Historie sind aktueller als beim letzten Speichern
        d.owner_name = pick.owner_name;
        d.owner_avatar = pick.owner_avatar;
        Some(d)
    }

    /// Zufälliges Deck eines anderen Spielers (es gibt noch keine Rangliste)
    async fn random_bot_deck(&self, opponent: i64) -> Option<BotDeck> {
        for _ in 0..3 {
            let deck =
                self.decks.random_other(opponent).map_err(|e| tracing::error!("Deck-DB: Zufallsdeck nicht lesbar: {e}")).ok().flatten()?;
            if let Some(d) = self.bot_deck_from(deck).await {
                return Some(d);
            }
        }
        None
    }

    /// Letzter Rückfall (noch kein anderer Spieler hat ein Deck): zufällige bekannte Karten
    fn catalog_bot_deck(&self) -> Result<BotDeck, UserError> {
        let rules = self.settings.get().deck_rules;
        let n = if rules.exact_cards > 0 { rules.exact_cards } else { rules.min_cards.max(15) } as usize;
        let cards = self.cards.random_templates(n);
        if cards.is_empty() {
            return Err(UserError::new("bot_deck_missing", "Für die KI wurde kein Deck gefunden"));
        }
        tracing::info!("KI spielt ein Zufallsdeck aus {} bekannten Karten", cards.len());
        Ok(BotDeck {
            deck_id: 0,
            deck_name: "Zufallsdeck".into(),
            owner_id: 0,
            owner_name: "Arena".into(),
            owner_avatar: String::new(),
            cards,
        })
    }

    /// `timer` stammt wie `mode` aus den Einstellungen beim Matchmaking – laufende Spiele behalten ihre Regeln.
    /// PvP zwischen Konten mit gleicher IP oder gleichem Gerät → Verdachtsfall
    fn check_linked_players(&self, game_id: &str, a: &(i64, String), b: &(i64, String)) {
        for kind in self.integrity.shared(a.0, b.0).unwrap_or_default() {
            let (k, what) =
                if kind == "ip" { (SuspicionKind::SameIp, "dieselbe IP") } else { (SuspicionKind::SameDevice, "dasselbe Gerät") };
            if let Err(e) = self.integrity.suspect(k, game_id, (a.0, &a.1), (b.0, &b.1), &format!("PvP über {what}")) {
                tracing::warn!("Verdachtsfall nicht gespeichert: {e}");
            }
        }
    }

    /// Markierte Konten (leer, wenn nicht lesbar)
    fn flagged_ids(&self) -> std::collections::HashSet<i64> {
        match self.integrity.flags() {
            Ok(f) => f.into_iter().map(|f| f.user_id).collect(),
            Err(e) => {
                tracing::warn!("Markierte Konten nicht lesbar: {e}");
                Default::default()
            }
        }
    }

    /// Bestenliste ohne markierte Konten. Spiele gegen markierte Konten zählen für den unmarkierten
    /// Spieler normal (bei Mehrfach-Accounts werden beide markiert).
    pub fn leaderboard(&self, results: &[crate::api::types::GameResult]) -> Vec<crate::leaderboard::LeaderboardEntry> {
        let flagged = self.flagged_ids();
        let mut list = crate::leaderboard::compute(results);
        list.retain(|e| !flagged.contains(&e.user_id));
        list
    }

    /// Bestenliste für die Lobby: zwischengespeichert, Berechnung (ganze Historie lesen) im Blocking-Thread
    pub async fn leaderboard_cached(self: &Arc<Self>) -> Result<Arc<crate::leaderboard::Rankings>, UserError> {
        if let Some((at, list)) = &*self.leaderboard_cache.lock().expect("Mutex vergiftet")
            && at.elapsed() < LEADERBOARD_TTL
        {
            return Ok(list.clone());
        }
        let hub = self.clone();
        let list = tokio::task::spawn_blocking(move || {
            hub.results.leaderboard_results().map(|all| crate::leaderboard::rankings(&hub.leaderboard(&all)))
        })
        .await
        .map_err(|_| UserError::new("leaderboard_load_failed", "Bestenliste konnte nicht geladen werden"))?
        .map_err(|e| {
            tracing::warn!("Bestenliste nicht ladbar: {e}");
            UserError::new("leaderboard_load_failed", "Bestenliste konnte nicht geladen werden")
        })?;
        let list = Arc::new(list);
        *self.leaderboard_cache.lock().expect("Mutex vergiftet") = Some((Instant::now(), list.clone()));
        Ok(list)
    }

    /// Neues Ergebnis gespeichert → Bestenliste beim nächsten Abruf neu berechnen
    pub fn leaderboard_changed(&self) {
        *self.leaderboard_cache.lock().expect("Mutex vergiftet") = None;
    }

    /// Platz 1 der PvP-Rangliste (ohne markierte Konten) – Siege gegen die KI zählen dafür nicht. Per SQL über die
    /// Ergebnis-Spalten; nur bei Gleichstand an der Spitze wird die ganze Rangliste berechnet.
    fn top_player(&self) -> Option<i64> {
        let flagged: Vec<i64> = self.flagged_ids().into_iter().collect();
        let top = self.results.top_winners(&flagged).map_err(|e| tracing::warn!("Bestenliste nicht lesbar: {e}")).ok()?;
        match top.as_slice() {
            [] => None,
            [(id, w)] => (*w > 0).then_some(*id),
            [(id, w), (_, w2)] if w != w2 => (*w > 0).then_some(*id),
            _ => {
                let all = self.results.leaderboard_results().ok()?;
                let pvp = crate::leaderboard::rankings(&self.leaderboard(&all)).pvp;
                pvp.into_iter().next().filter(|t| t.wins_vs_human > 0).map(|t| t.user_id)
            }
        }
    }

    /// Ist der Spieler in einem Spiel (oder wird eines gerade gestartet)?
    pub fn in_game(&self, user_id: i64) -> bool {
        self.lock().users.get(&user_id).is_some_and(|u| u.game.is_some())
    }

    /// Nach einer Katalogänderung (Dev-Panel): Meilensteine aller Spieler neu prüfen, die gerade nicht
    /// spielen – wer spielt, bekommt sie wie immer nach seinem Spiel. Gibt die Zahl der Freischaltungen zurück.
    pub fn reevaluate_milestones(&self) -> usize {
        let players = match self.cardbacks.players() {
            Ok(p) => p,
            Err(e) => {
                tracing::error!("Kartenrückseiten: Spieler nicht lesbar: {e}");
                return 0;
            }
        };
        let mut total = 0;
        for user_id in players.into_iter().filter(|id| !self.in_game(*id)) {
            match self.cardbacks.evaluate(user_id) {
                Ok(new) if !new.is_empty() => {
                    total += new.len();
                    tracing::info!("{user_id} schaltet nach Katalogänderung frei: {}", new.join(", "));
                    let unlocked = self.cardbacks.views(user_id).into_iter().filter(|v| new.contains(&v.id)).collect();
                    let coins = self.cardbacks.coins(user_id);
                    self.send_to(user_id, ServerMsg::Rewards { earned: 0, coins, unlocked });
                }
                Ok(_) => {}
                Err(e) => tracing::error!("Meilensteine von {user_id} nicht geprüft: {e}"),
            }
        }
        total
    }

    /// Nachricht an einen User, wenn er verbunden ist
    /// Profilbild, das gerade gilt (nur für angemeldete Spieler)
    pub fn user_avatar(&self, user_id: i64) -> Option<String> {
        self.lock().users.get(&user_id).map(|u| u.info.avatar.clone())
    }

    /// Neues Profilbild für Lobby und kommende Spiele
    pub fn set_user_avatar(&self, user_id: i64, url: &str) {
        let mut st = self.lock();
        if let Some(u) = st.users.get_mut(&user_id) {
            u.info.avatar = url.to_string();
        }
        self.broadcast_lobby(&st);
    }

    pub fn send_to(&self, user_id: i64, msg: ServerMsg) {
        if let Some(c) = self.lock().users.get(&user_id).and_then(|u| u.conn.as_ref()) {
            c.send(msg);
        }
    }

    /// Nach einem Spiel: Zähler, Münzen und Meilensteine; danach Platz 1 der Bestenliste prüfen.
    /// Läuft blockierend (SQLite, Bestenliste) – aus dem Actor per `spawn_blocking`.
    /// Zählt nicht: zu früh beendet, markierte Konten. Wer gegen ein markiertes Konto spielt, bekommt
    /// alles normal (bei Mehrfach-Accounts werden beide markiert).
    pub fn reward_game(&self, end: &GameEnd) {
        let rules = self.cardbacks.coin_rules();
        if end.rounds < rules.min_rounds as usize {
            return;
        }
        let flagged: Vec<bool> = end.humans.iter().map(|(id, _)| self.integrity.is_flagged(*id)).collect();
        let mut rewards = Vec::new();
        for ((user_id, won), flagged) in end.humans.iter().zip(flagged) {
            if flagged {
                continue;
            }
            let game = GameRecord { mode: end.mode.clone(), pvp: end.pvp, won: *won };
            match self.cardbacks.record_game(*user_id, &game, end.pvp || rules.bot_games) {
                Ok(r) => rewards.push((*user_id, r)),
                Err(e) => tracing::warn!("Dunkle Materie/Meilensteine von {user_id} nicht gespeichert: {e}"),
            }
        }
        // Platz 1: nur die Spieler dieses Spiels können sich verbessert haben
        if let Some(top) = self.top_player().filter(|id| rewards.iter().any(|(r, _)| r == id)) {
            match self.cardbacks.mark_top_rank(top) {
                Ok(new) => {
                    if let Some((_, r)) = rewards.iter_mut().find(|(id, _)| *id == top) {
                        r.unlocked.extend(new);
                    }
                }
                Err(e) => tracing::warn!("Platz 1 von {top} nicht gespeichert: {e}"),
            }
        }
        for (user_id, r) in rewards {
            if !r.unlocked.is_empty() {
                tracing::info!("{user_id} schaltet frei: {}", r.unlocked.join(", "));
            }
            let unlocked = self.cardbacks.views(user_id).into_iter().filter(|v| r.unlocked.contains(&v.id)).collect();
            self.send_to(user_id, ServerMsg::Rewards { earned: r.earned, coins: r.coins, unlocked });
        }
    }

    async fn start_game(
        self: Arc<Self>,
        game_id: String,
        mode_id: String,
        mode: Arc<dyn GameMode>,
        timer: TurnTimerSettings,
        seats: [Seat; 2],
    ) {
        let humans: Vec<i64> = seats
            .iter()
            .filter_map(|s| match s {
                Seat::Human { user_id, .. } => Some(*user_id),
                Seat::Drafted { user_id, .. } => *user_id,
                Seat::Bot { .. } => None,
            })
            .collect();

        let loaded = async {
            let (a, b) = tokio::join!(self.load_seat(&seats[0]), self.load_seat(&seats[1]));
            let ((p1, d1), (p2, d2)) = (a?, b?);
            let game = mode.create([d1, d2], rand::random()).map_err(UserError::from)?;
            Ok::<_, UserError>((p1, p2, game))
        }
        .await;

        let mut st = self.lock();
        let (p1, p2, game) = match loaded {
            Ok(x) => x,
            Err(msg) => {
                tracing::warn!("Spiel {game_id} konnte nicht starten: {msg}");
                if let Some(tx) = st.tournament_games.remove(&game_id).and_then(|t| st.tournaments.get(&t)).and_then(|t| t.tx.clone()) {
                    let _ = tx.send(crate::tournament::TournamentCmd::GameFailed { game_id: game_id.clone() });
                }
                for id in &humans {
                    if let Some(u) = st.users.get_mut(id) {
                        u.game = None;
                        if let Some(c) = &u.conn {
                            c.send(ServerMsg::error(
                                UserError::new("game_start_failed", "Spiel konnte nicht starten").because(msg.clone()),
                            ));
                        }
                    }
                }
                self.broadcast_lobby(&st);
                return;
            }
        };

        let conn_of = |p: &Participant| p.human_id().and_then(|id| st.users.get(&id)).and_then(|u| u.conn.clone());
        let players = [(p1.clone(), conn_of(&p1)), (p2.clone(), conn_of(&p2))];
        // Stand für Lobby/Dev-Panel: wer beim Start keine Verbindung hat, steht gleich als getrennt da
        let listed = players.clone().map(|(p, conn)| {
            let mut info = p.public_info();
            info.connected = p.is_bot() || conn.is_some();
            info
        });
        let cfg = ActorConfig {
            disconnect_grace: self.cfg.disconnect_grace,
            idle_timeout: self.cfg.idle_timeout,
            bot_delay: self.cfg.bot_delay,
            // Testmodus aus dem Dev-Panel (wirkt nur auf KI-Plätze)
            bot_cheats: self.settings.get().bot_cheats,
            turn_timeout: if timer.enabled { timer.full } else { Duration::ZERO },
            turn_timeout_missed: timer.missed,
        };
        let tx = GameActor::spawn(game_id.clone(), mode_id.clone(), game, players, cfg, self.clone());
        let humans: Vec<(i64, String)> = [&p1, &p2].iter().filter_map(|p| p.human_id().map(|id| (id, p.name().to_string()))).collect();
        st.games.insert(
            game_id.clone(),
            GameEntry { tx, mode: mode_id, players: listed, spectators: 0, humans: humans.clone(), started: Instant::now() },
        );
        self.broadcast_lobby(&st);
        // Datenbank (Verdachtsfälle) erst nach dem Hub-Lock – sonst warten alle Verbindungen darauf
        drop(st);
        if let [a, b] = humans.as_slice() {
            self.check_linked_players(&game_id, a, b);
        }
    }

    /// Spielstart (Decks laden, Draft-Runde) in eigenem Task; stürzt er ab (Programmfehler), werden die
    /// Spieler freigegeben – sonst blieben sie bis zum Neustart „im Spiel“ und könnten nicht mehr spielen.
    fn supervise_start<F>(self: &Arc<Self>, game_id: String, start: F)
    where
        F: std::future::Future<Output = ()> + Send + 'static,
    {
        let hub = self.clone();
        let task = tokio::spawn(start);
        tokio::spawn(async move {
            if let Err(e) = task.await
                && e.is_panic()
            {
                tracing::error!("Spielstart {game_id}: Task abgestürzt ({e}) – Spieler werden freigegeben");
                hub.start_crashed(&game_id);
            }
        });
    }

    /// Spielstart abgestürzt: wer noch in diesem Spiel bzw. dieser Draft-Runde eingetragen ist, wird frei
    /// und informiert; ein Turnier erfährt, dass das Match nicht starten konnte.
    fn start_crashed(&self, game_id: &str) {
        let mut st = self.lock();
        // läuft das Spiel schon, kümmert sich der GameActor
        if st.games.contains_key(game_id) {
            return;
        }
        st.drafts.remove(game_id);
        let msg = ServerMsg::error(UserError::new("game_start_failed", "Spiel konnte nicht starten"));
        for u in st.users.values_mut() {
            let in_game = u.game.as_deref() == Some(game_id);
            let in_draft = u.draft.as_deref() == Some(game_id);
            if in_game {
                u.game = None;
            }
            if in_draft {
                u.draft = None;
            }
            if let (true, Some(c)) = (in_game || in_draft, &u.conn) {
                c.send(msg.clone());
                c.send(ServerMsg::DraftClosed { id: game_id.to_string() });
                c.send(ServerMsg::GameClosed { game_id: game_id.to_string() });
            }
        }
        if let Some(tx) = st.tournament_games.remove(game_id).and_then(|t| st.tournaments.get(&t)).and_then(|t| t.tx.clone()) {
            let _ = tx.send(crate::tournament::TournamentCmd::GameFailed { game_id: game_id.to_string() });
        }
        self.broadcast_lobby(&st);
    }

    /// Spiel-Task ist abgestürzt: Beteiligte informieren und freigeben.
    pub fn game_crashed(&self, game_id: &str) {
        {
            let st = self.lock();
            let msg = ServerMsg::error(UserError::new("game_crashed", "Das Spiel wurde wegen eines Serverfehlers abgebrochen."));
            for u in st.users.values() {
                let involved = u.game.as_deref() == Some(game_id) || u.spectating.as_deref() == Some(game_id);
                if let (true, Some(c)) = (involved, &u.conn) {
                    c.send(msg.clone());
                    c.send(ServerMsg::GameClosed { game_id: game_id.to_string() });
                }
            }
        }
        self.game_closed(game_id);
    }

    /// Vom GameActor: Spieler verbunden/getrennt – für Lobby und Dev-Panel (sonst bliebe der Stand vom Spielstart)
    pub fn game_connection(&self, game_id: &str, seat: usize, connected: bool) {
        let mut st = self.lock();
        let Some(p) = st.games.get_mut(game_id).and_then(|g| g.players.get_mut(seat)) else { return };
        if p.connected != connected {
            p.connected = connected;
            self.broadcast_lobby(&st);
        }
    }

    /// Vom GameActor beim Spielende (vor `game_closed`): Turnierspiele melden Sieger-Sitzplatz und Stand
    pub fn game_finished(&self, game_id: &str, winner: Option<usize>, scores: [u32; 2]) {
        let mut st = self.lock();
        let Some(tid) = st.tournament_games.remove(game_id) else { return };
        if let Some(tx) = st.tournaments.get(&tid).and_then(|t| t.tx.as_ref()) {
            let _ = tx.send(crate::tournament::TournamentCmd::GameEnded { game_id: game_id.to_string(), winner, scores });
        }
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

    fn game_tx(&self, user_id: i64) -> Result<mpsc::UnboundedSender<GameCmd>, UserError> {
        let st = self.lock();
        let gid =
            st.users.get(&user_id).and_then(|u| u.game.clone()).ok_or_else(|| UserError::new("not_in_game", "Du bist in keinem Spiel"))?;
        st.games.get(&gid).map(|g| g.tx.clone()).ok_or_else(|| UserError::new("game_preparing", "Das Spiel wird noch vorbereitet"))
    }

    pub fn action(&self, user_id: i64, action: Action) -> Result<(), UserError> {
        let _ = self.game_tx(user_id)?.send(GameCmd::Action { user_id, action });
        Ok(())
    }

    pub fn forfeit(&self, user_id: i64) -> Result<(), UserError> {
        if let Some(d) = self.draft_tx(user_id) {
            let _ = d.send(crate::draft_session::DraftCmd::Leave { user_id });
            return Ok(());
        }
        let _ = self.game_tx(user_id)?.send(GameCmd::Forfeit { user_id });
        Ok(())
    }

    // ==================== Turniere ====================

    fn tournaments_msg(st: &State) -> ServerMsg {
        let mut list: Vec<crate::tournament::TournamentView> = st.tournaments.values().map(|t| t.view.clone()).collect();
        list.sort_by(|a, b| b.opened_at.cmp(&a.opened_at).then_with(|| a.id.cmp(&b.id)));
        ServerMsg::Tournaments { tournaments: list }
    }

    pub fn tournaments(&self) -> ServerMsg {
        Self::tournaments_msg(&self.lock())
    }

    /// Stand eines Turniers an alle
    pub fn publish_tournament(&self, view: crate::tournament::TournamentView) {
        let mut st = self.lock();
        if st.hidden_tournaments.contains(&view.id) {
            return;
        }
        match st.tournaments.get_mut(&view.id) {
            Some(t) => t.view = view,
            None => {
                st.tournaments.insert(view.id.clone(), TournamentEntry { tx: None, view });
            }
        }
        let msg = Self::tournaments_msg(&st);
        for conn in st.users.values().filter_map(|u| u.conn.as_ref()) {
            conn.send(msg.clone());
        }
    }

    /// Turnierverlauf neu begonnen: beendete und abgebrochene Turniere aus der Lobby nehmen
    pub fn clear_finished_tournaments(&self) -> usize {
        use crate::tournament::TournamentStatus;
        let mut st = self.lock();
        let done: Vec<String> = st
            .tournaments
            .iter()
            .filter(|(_, t)| matches!(t.view.status, TournamentStatus::Finished | TournamentStatus::Cancelled))
            .map(|(id, _)| id.clone())
            .collect();
        for id in &done {
            st.tournaments.remove(id);
        }
        // bis ihr Task endet (`tournament_removed`), veröffentlicht er sie nicht wieder
        st.hidden_tournaments.extend(done.iter().cloned());
        let removed = done.len();
        if removed > 0 {
            let msg = Self::tournaments_msg(&st);
            for conn in st.users.values().filter_map(|u| u.conn.as_ref()) {
                conn.send(msg.clone());
            }
        }
        removed
    }

    pub fn tournament_removed(&self, id: &str) {
        let mut st = self.lock();
        st.tournaments.remove(id);
        st.hidden_tournaments.remove(id);
        for u in st.users.values_mut() {
            if u.tournament.as_deref() == Some(id) {
                u.tournament = None;
            }
        }
        let msg = Self::tournaments_msg(&st);
        for conn in st.users.values().filter_map(|u| u.conn.as_ref()) {
            conn.send(msg.clone());
        }
    }

    /// Spieler ist nicht mehr an das Turnier gebunden (verlassen, ausgeschieden-und-vorbei, abgebrochen)
    pub fn tournament_released(&self, id: &str, user_id: i64) {
        if let Some(u) = self.lock().users.get_mut(&user_id)
            && u.tournament.as_deref() == Some(id)
        {
            u.tournament = None;
        }
    }

    /// Spieler verlässt ein laufendes Turnier: laufendes Spiel aufgeben bzw. im Draft automatisch wählen lassen
    pub fn tournament_leave_running(&self, user_id: i64) {
        let _ = self.forfeit(user_id);
    }

    /// Turnier abgebrochen: seine Spiele ohne Wertung beenden, seine Draft-Runden abbrechen
    pub fn tournament_cancel_running(&self, id: &str) {
        let st = self.lock();
        let prefix = format!("{id}-");
        for (gid, g) in st.games.iter().filter(|(gid, _)| gid.starts_with(&prefix)) {
            tracing::info!("Turnier {id} abgebrochen: Spiel {gid} endet");
            let _ = g.tx.send(GameCmd::End(Outcome::draw(EndReason::Aborted)));
        }
        for d in st.drafts.iter().filter(|(did, _)| did.starts_with(&prefix)).map(|(_, d)| d) {
            let _ = d.send(crate::draft_session::DraftCmd::Abort);
        }
    }

    /// Turnierpreis gutschreiben und anzeigen
    pub fn tournament_prize(&self, user_id: i64, amount: i64, reason: &str) {
        match self.cardbacks.add_coins(user_id, amount, reason) {
            Ok(coins) => self.send_to(user_id, ServerMsg::Rewards { earned: amount.max(0) as u32, coins, unlocked: Vec::new() }),
            Err(e) => tracing::error!("Turnierpreis für {user_id} nicht gebucht ({amount}): {e}"),
        }
    }

    pub fn send_error(&self, user_id: i64, e: UserError) {
        self.send_to(user_id, ServerMsg::error(e));
    }

    fn tournament_tx(&self, id: &str) -> Option<mpsc::UnboundedSender<crate::tournament::TournamentCmd>> {
        self.lock().tournaments.get(id).and_then(|t| t.tx.clone())
    }

    /// Prüft, ob der Spieler frei ist (kein Spiel, Draft, Warteschlange, Turnier)
    fn ensure_free(entry: &UserEntry) -> Result<(), UserError> {
        if entry.game.is_some() || entry.draft.is_some() {
            return Err(UserError::new("already_in_game", "Du bist bereits in einem Spiel"));
        }
        if entry.tournament.is_some() {
            return Err(UserError::new("in_tournament", "Du bist in einem Turnier – erst verlassen oder warten, bis es vorbei ist"));
        }
        Ok(())
    }

    /// Turniere an und Draft-Modus aktiv (Lobby zeigt den Turnier-Bereich)
    pub fn tournaments_enabled(&self) -> bool {
        self.tournament_settings().is_ok()
    }

    fn tournament_settings(&self) -> Result<crate::tournament::TournamentSettings, UserError> {
        let snapshot = self.settings.get();
        let s = crate::tournament::TournamentSettings::from_settings(&snapshot.effective["tournament"]);
        // Turniere brauchen den Modus ihrer Regeln
        if !s.enabled || snapshot.registry.get(&s.rules).is_none() {
            return Err(UserError::new("tournaments_off", "Turniere sind gerade aus"));
        }
        Ok(s)
    }

    /// Serie mit den Regeln des Turniers („draft“ = Classic mit den Draft-Werten)
    pub fn tournament_mode(&self, best_of: u32) -> Result<Arc<dyn GameMode>, UserError> {
        let s = self.tournament_settings()?;
        if s.rules == DRAFT {
            return Ok(crate::modes::draft::with_best_of(self.draft_config(), best_of));
        }
        let inner =
            self.settings.get().registry.get(&s.rules).ok_or_else(|| UserError::new("tournaments_off", "Turniere sind gerade aus"))?;
        Ok(crate::modes::series::series_mode(inner, None, best_of))
    }

    /// Deck für einen KI-Platz (KI gegen KI): zufällige bekannte Karten in erlaubter Deckgröße
    pub fn bot_templates(&self) -> Vec<CardTemplate> {
        self.catalog_bot_deck().map(|d| d.cards).unwrap_or_default()
    }

    /// Bei Turnieren mit eigenen Decks: Deck prüfen (Regeln, Sets) und Namen holen
    async fn tournament_deck(
        &self,
        user_id: i64,
        s: &crate::tournament::TournamentSettings,
        deck_id: Option<i64>,
    ) -> Result<Option<(i64, String)>, UserError> {
        if !s.own_decks() {
            return Ok(None);
        }
        let deck_id =
            deck_id.ok_or_else(|| UserError::new("tournament_needs_deck", "Für dieses Turnier brauchst du ein Deck – erst eins wählen"))?;
        self.check_deck(user_id, deck_id).await?;
        let name = self.decks.get_owned(user_id, deck_id).map(|d| d.name).unwrap_or_default();
        Ok(Some((deck_id, name)))
    }

    pub async fn tournament_create(self: &Arc<Self>, user_id: i64, deck_id: Option<i64>) -> Result<(), UserError> {
        let s = self.tournament_settings()?;
        let deck = self.tournament_deck(user_id, &s, deck_id).await?;
        let mut st = self.lock();
        let entry = st.users.get_mut(&user_id).ok_or_else(not_logged_in)?;
        Self::ensure_free(entry)?;
        let id = format!("t{}", random_id(4));
        entry.tournament = Some(id.clone());
        entry.queued = None;
        let host = (user_id, entry.info.name.clone(), entry.info.avatar.clone());
        drop(st);
        let tx = crate::tournament::Tournament::spawn(id.clone(), host, deck, s, self.clone());
        let mut st = self.lock();
        match st.tournaments.get_mut(&id) {
            Some(t) => t.tx = Some(tx),
            None => {
                let view = crate::tournament::TournamentView {
                    id: id.clone(),
                    name: String::new(),
                    host: String::new(),
                    host_id: user_id,
                    status: crate::tournament::TournamentStatus::Open,
                    players: Vec::new(),
                    max_players: 0,
                    sizes: Vec::new(),
                    draft_once: true,
                    rules: String::new(),
                    own_decks: false,
                    rounds: Vec::new(),
                    pot: 0,
                    best_of_two: 1,
                    best_of_rounds: 1,
                    best_of_final: 1,
                    opened_at: 0,
                };
                st.tournaments.insert(id, TournamentEntry { tx: Some(tx), view });
            }
        }
        Ok(())
    }

    pub async fn tournament_join(&self, user_id: i64, id: &str, deck_id: Option<i64>) -> Result<(), UserError> {
        let tx = self.tournament_tx(id).ok_or_else(|| UserError::new("tournament_gone", "Dieses Turnier gibt es nicht mehr"))?;
        let s = self.tournament_settings()?;
        let deck = self.tournament_deck(user_id, &s, deck_id).await?;
        let mut st = self.lock();
        let entry = st.users.get_mut(&user_id).ok_or_else(not_logged_in)?;
        Self::ensure_free(entry)?;
        entry.tournament = Some(id.to_string());
        entry.queued = None;
        let _ = tx.send(crate::tournament::TournamentCmd::Join {
            user_id,
            name: entry.info.name.clone(),
            avatar: entry.info.avatar.clone(),
            deck,
        });
        self.broadcast_lobby(&st);
        Ok(())
    }

    fn my_tournament(&self, user_id: i64) -> Result<mpsc::UnboundedSender<crate::tournament::TournamentCmd>, UserError> {
        let id = self.lock().users.get(&user_id).and_then(|u| u.tournament.clone());
        id.and_then(|id| self.tournament_tx(&id)).ok_or_else(|| UserError::new("not_in_tournament", "Du bist in keinem Turnier"))
    }

    pub fn tournament_leave(&self, user_id: i64) -> Result<(), UserError> {
        let _ = self.my_tournament(user_id)?.send(crate::tournament::TournamentCmd::Leave { user_id });
        Ok(())
    }

    pub fn tournament_start(&self, user_id: i64) -> Result<(), UserError> {
        let _ = self.my_tournament(user_id)?.send(crate::tournament::TournamentCmd::Start { user_id });
        Ok(())
    }

    /// Turnier abbrechen (Dev-Panel)
    pub fn tournament_cancel(&self, id: &str) -> bool {
        self.tournament_tx(id).is_some_and(|tx| tx.send(crate::tournament::TournamentCmd::Cancel).is_ok())
    }

    /// Regeln des Draft-Spiels aus den Einstellungen
    pub fn draft_config(&self) -> crate::modes::draft::DraftConfig {
        serde_json::from_value(self.settings.get().effective["modes"][DRAFT].clone()).unwrap_or_default()
    }

    /// Eröffner füllt einen Platz mit KI
    pub fn tournament_add_bot(&self, user_id: i64) -> Result<(), UserError> {
        let s = self.tournament_settings()?;
        if !s.allow_bots || !self.settings.get().bots_enabled {
            return Err(UserError::new("bots_disabled", "Spiele gegen die KI sind gerade deaktiviert"));
        }
        let _ = self.my_tournament(user_id)?.send(crate::tournament::TournamentCmd::AddBot { user_id });
        Ok(())
    }

    pub fn tournament_remove_bot(&self, user_id: i64, bot_id: i64) -> Result<(), UserError> {
        let _ = self.my_tournament(user_id)?.send(crate::tournament::TournamentCmd::RemoveBot { user_id, bot_id });
        Ok(())
    }

    /// Turnierspiel mit Draft-Decks starten (`None` = KI-Platz)
    pub fn start_tournament_game(
        self: &Arc<Self>,
        tournament: &str,
        game_id: String,
        seats: [crate::tournament::MatchSeat; 2],
        best_of: u32,
    ) {
        use crate::tournament::MatchSeat;
        let snapshot = self.settings.get();
        let timer = snapshot.turn_timer;
        let rules = crate::tournament::TournamentSettings::from_settings(&snapshot.effective["tournament"]).rules;
        let users: Vec<i64> = seats
            .iter()
            .filter_map(|s| match s {
                MatchSeat::Own { user_id, .. } => Some(*user_id),
                MatchSeat::Drafted { user_id, .. } => *user_id,
                MatchSeat::Bot { .. } => None,
            })
            .collect();
        {
            let mut st = self.lock();
            st.tournament_games.insert(game_id.clone(), tournament.to_string());
            for id in &users {
                if let Some(u) = st.users.get_mut(id) {
                    u.queued = None;
                    u.game = Some(game_id.clone());
                }
            }
        }
        let mode = match self.tournament_mode(best_of) {
            Ok(m) => m,
            Err(e) => {
                tracing::warn!("Turnierspiel {game_id} nicht startbar: {e}");
                let mut st = self.lock();
                for id in &users {
                    if let Some(u) = st.users.get_mut(id) {
                        u.game = None;
                    }
                }
                if let Some(tx) = st.tournament_games.remove(&game_id).and_then(|t| st.tournaments.get(&t)).and_then(|t| t.tx.clone()) {
                    let _ = tx.send(crate::tournament::TournamentCmd::GameFailed { game_id });
                }
                return;
            }
        };
        // KI-Platz mit eigenem Deck spielt ein KI-Deck (wie gegen die KI aus der Lobby)
        let opponent = users.first().copied().unwrap_or(0);
        let seat = |s: MatchSeat| match s {
            MatchSeat::Drafted { user_id, deck, name } => {
                Seat::Drafted { user_id, cards: deck.iter().map(|c| c.template()).collect(), bot_name: name }
            }
            MatchSeat::Own { user_id, deck_id } => Seat::Human { user_id, deck_id },
            MatchSeat::Bot { name } => Seat::Bot { opponent_of: opponent, name },
        };
        let [a, b] = seats;
        self.supervise_start(game_id.clone(), self.clone().start_game(game_id, rules, mode, timer, [seat(a), seat(b)]));
    }

    /// Spieler hat eine Turnier-Draft-Runde verlassen: zurück in die Lobby
    pub fn draft_left(&self, user_id: i64, draft_id: &str) {
        let mut st = self.lock();
        if let Some(u) = st.users.get_mut(&user_id)
            && u.draft.as_deref() == Some(draft_id)
        {
            u.draft = None;
            if let Some(c) = &u.conn {
                c.send(ServerMsg::DraftClosed { id: draft_id.to_string() });
            }
        }
    }

    // ==================== Draft ====================

    fn draft_tx(&self, user_id: i64) -> Option<mpsc::UnboundedSender<crate::draft_session::DraftCmd>> {
        let st = self.lock();
        st.users.get(&user_id).and_then(|u| u.draft.as_ref()).and_then(|id| st.drafts.get(id)).cloned()
    }

    pub fn draft_pick(&self, user_id: i64, index: usize) -> Result<(), UserError> {
        let d = self.draft_tx(user_id).ok_or_else(|| UserError::new("not_in_draft", "Du bist in keinem Draft"))?;
        let _ = d.send(crate::draft_session::DraftCmd::Pick { user_id, index });
        Ok(())
    }

    /// Sperrphase: Booster-Serie sperren (`None` = keine)
    pub fn draft_ban(&self, user_id: i64, set: Option<String>) -> Result<(), UserError> {
        let d = self.draft_tx(user_id).ok_or_else(|| UserError::new("not_in_draft", "Du bist in keinem Draft"))?;
        let _ = d.send(crate::draft_session::DraftCmd::Ban { user_id, set });
        Ok(())
    }

    /// Platz mit Draft-Deck (Mensch oder KI)
    fn drafted_seat(
        &self,
        user_id: Option<i64>,
        cards: Vec<CardTemplate>,
        bot_name: String,
    ) -> Result<(Participant, Vec<CardTemplate>), UserError> {
        let deck_name = "Draft-Deck".to_string();
        let Some(user_id) = user_id else {
            let who = Participant::Bot {
                owner_id: 0,
                name: "Arena".into(),
                avatar: String::new(),
                deck_id: 0,
                deck_name,
                display: bot_name,
                card_back: None,
            };
            return Ok((who, cards));
        };
        let info = self
            .lock()
            .users
            .get(&user_id)
            .map(|u| u.info.clone())
            .ok_or_else(|| UserError::new("player_gone", "Spieler nicht mehr da"))?;
        let hide_hand = self.prefs.get(user_id).hide_hand_from_spectators;
        let card_back = self.cardbacks.selected_image(user_id);
        Ok((Participant::Human { user_id, name: info.name, avatar: info.avatar, deck_id: 0, deck_name, hide_hand, card_back }, cards))
    }

    /// Angebote und Einstellungen für eine neue Draft-Runde; mit Sperrphase (Dev-Panel) auch deren Serien.
    /// Die Angebote ohne Sperren prüfen vorab, ob der Pool reicht, und bleiben die Rückfalllösung.
    fn draft_offers(&self) -> Result<DraftPrep, UserError> {
        let fail = |msg: String| UserError::new("draft_unavailable", format!("Draft gerade nicht möglich: {msg}"));
        let snapshot = self.settings.get();
        let rating = crate::draft::RatingSettings::from_settings(&snapshot.effective["draft"]);
        let session = crate::draft_session::SessionSettings::from_settings(&snapshot.effective["draft"]).map_err(fail)?;
        let mut rated = crate::draft::rate(&crate::draft::pool(self), rating, &self.draft.overrides());
        if session.rarities {
            let weights = self.boosters.odds().weights;
            crate::draft::dress(&mut rated, &crate::draft::versions(self), &weights, &mut rand::thread_rng());
        }
        let offers = crate::draft_session::make_offers(&rated, &session, &mut rand::thread_rng()).map_err(fail)?;
        let bans = if session.bans {
            // Packbild je Serie: ein Pack nur mit diesem Set (aktive zuerst); „Gemischt“ hat keine Sets
            let mut packs = self.boosters.packs();
            packs.sort_by_key(|p| !p.active);
            let mut images = std::collections::BTreeMap::new();
            for p in packs.iter().filter(|p| p.sets.len() == 1 && !p.image.is_empty()) {
                images.entry(p.sets[0].clone()).or_insert_with(|| p.image.clone());
            }
            crate::draft_session::ban_setup(rated, &images, session.ban_time)
        } else {
            None
        };
        Ok((offers, session, bans))
    }

    /// Draft-Runde starten; liefert das Ergebnis, sobald sie fertig ist. `players`: `None` = KI,
    /// die dann `names` am selben Platz trägt. Die Spieler sind während der Runde im Draft eingetragen.
    pub(crate) async fn run_draft(
        self: &Arc<Self>,
        id: &str,
        title: String,
        players: &[Option<i64>],
        names: &[String],
        leave_ends: bool,
    ) -> Result<crate::draft_session::DraftEnd, UserError> {
        use crate::draft_session::{DraftSeat, Session};
        let (offers, settings, bans) = self.draft_offers()?;
        let seats: Vec<DraftSeat> = {
            let st = self.lock();
            players
                .iter()
                .enumerate()
                .map(|(i, p)| match p.and_then(|id| st.users.get(&id).map(|u| (id, u))) {
                    Some((user_id, u)) => DraftSeat::Human { user_id, name: u.info.name.clone(), avatar: u.info.avatar.clone() },
                    None => DraftSeat::Bot { name: names.get(i).cloned().unwrap_or_else(|| crate::bot_names::pick(&[])) },
                })
                .collect()
        };
        let session = Session::new(id.to_string(), title, seats, offers, settings);
        let session = if leave_ends { session } else { session.keep_running_on_leave() };
        let session = match bans {
            Some(bans) => session.with_bans(bans),
            None => session,
        };
        let (tx, done) = session.spawn(self.clone());
        {
            let mut st = self.lock();
            st.drafts.insert(id.to_string(), tx);
            for p in players.iter().flatten() {
                if let Some(u) = st.users.get_mut(p) {
                    u.draft = Some(id.to_string());
                }
            }
        }
        let end = done.await.unwrap_or(crate::draft_session::DraftEnd::Aborted);
        let mut st = self.lock();
        st.drafts.remove(id);
        for u in st.users.values_mut() {
            if u.draft.as_deref() == Some(id) {
                u.draft = None;
            }
        }
        Ok(end)
    }

    /// 1 gegen 1 aus der Lobby: erst Draft, dann die Serie im Modus „draft“
    async fn run_draft_match(
        self: Arc<Self>,
        game_id: String,
        mode: Arc<dyn GameMode>,
        timer: TurnTimerSettings,
        players: [Option<i64>; 2],
    ) {
        use crate::draft_session::DraftEnd;
        let title = if players[1].is_none() { "Draft gegen die KI" } else { "Draft" }.to_string();
        let release = |hub: &Self, notice: Option<UserError>| {
            let mut st = hub.lock();
            for id in players.iter().flatten() {
                if let Some(u) = st.users.get_mut(id) {
                    u.game = None;
                    if let Some(c) = &u.conn {
                        if let Some(n) = &notice {
                            c.send(ServerMsg::Notice { notice: n.clone() });
                        }
                        c.send(ServerMsg::DraftClosed { id: game_id.clone() });
                    }
                }
            }
            hub.broadcast_lobby(&st);
        };
        let bot = crate::bot_names::pick(&[]);
        let names = [bot.clone(), bot.clone()];
        match self.run_draft(&game_id, title, &players, &names, true).await {
            Ok(DraftEnd::Done(decks)) => {
                let seat = |i: usize| Seat::Drafted {
                    user_id: players[i],
                    cards: decks[i].iter().map(|c| c.template()).collect(),
                    bot_name: bot.clone(),
                };
                self.clone().start_game(game_id, DRAFT.to_string(), mode, timer, [seat(0), seat(1)]).await;
            }
            Ok(DraftEnd::Left(who)) => {
                let name = self.lock().users.get(&who).map(|u| u.info.name.clone()).unwrap_or_default();
                tracing::info!("Draft {game_id}: {name} hat verlassen");
                release(&self, Some(UserError::new("draft_left", format!("{name} hat den Draft verlassen")).with("name", &name)));
            }
            Ok(DraftEnd::Aborted) => release(&self, Some(UserError::new("draft_aborted", "Draft abgebrochen"))),
            Err(e) => {
                tracing::warn!("Draft {game_id} nicht startbar: {e}");
                {
                    let st = self.lock();
                    for id in players.iter().flatten() {
                        if let Some(c) = st.users.get(id).and_then(|u| u.conn.as_ref()) {
                            c.send(ServerMsg::error(e.clone()));
                        }
                    }
                }
                release(&self, None);
            }
        }
    }

    /// Emote im eigenen laufenden Spiel zeigen (nur Spieler, nur eigene Emotes)
    pub fn emote(&self, user_id: i64, id: &str) -> Result<(), UserError> {
        let (image, name) = self.cardbacks.emote(user_id, id).map_err(|e| UserError::new(e.code(), e.to_string()))?;
        let _ = self.game_tx(user_id)?.send(GameCmd::Emote { user_id, image, name });
        Ok(())
    }

    /// Spiel per Admin beenden (abbrechen oder mit festgelegtem Ergebnis).
    /// `None` = Spiel läuft nicht, `Some(false)` = keine Serie bzw. schon im Stechen
    pub async fn force_tiebreak(&self, game_id: &str) -> Option<bool> {
        let (tx, rx) = tokio::sync::oneshot::channel();
        self.lock().games.get(game_id)?.tx.send(GameCmd::ForceTiebreak(tx)).ok()?;
        rx.await.ok()
    }

    pub fn end_game(&self, game_id: &str, outcome: Outcome) -> bool {
        self.lock().games.get(game_id).is_some_and(|g| g.tx.send(GameCmd::End(outcome)).is_ok())
    }

    /// Spiel per Admin beenden; mit Grund (z.B. „Multi-Account“) erfahren die Spieler ihn als Hinweis
    pub fn end_game_by_admin(&self, game_id: &str, outcome: Outcome, reason: &str) -> bool {
        let humans: Vec<i64> = match self.lock().games.get(game_id) {
            Some(g) => g.humans.iter().map(|(id, _)| *id).collect(),
            None => return false,
        };
        if !self.end_game(game_id, outcome) {
            return false;
        }
        if !reason.is_empty() {
            let notice = UserError::new("game_ended_reason", format!("Ein Admin hat das Spiel beendet: {reason}")).with("reason", reason);
            for id in humans {
                self.send_to(id, ServerMsg::Notice { notice: notice.clone() });
            }
        }
        true
    }

    /// Laufende Spiele (wie in der Lobby)
    pub fn games(&self) -> Vec<GameSummary> {
        match Self::lobby_msg(&self.lock()) {
            ServerMsg::Lobby { games, .. } => games,
            _ => Vec::new(),
        }
    }

    /// Laufende Spiele fürs Dev-Panel: wie in der Lobby, dazu User-IDs und Laufzeit
    pub fn admin_games(&self) -> Vec<serde_json::Value> {
        let st = self.lock();
        let mut out: Vec<_> = st
            .games
            .iter()
            .map(|(id, g)| {
                serde_json::json!({
                    "game_id": id,
                    "mode": g.mode,
                    "players": g.players,
                    "humans": g.humans.iter().map(|(id, name)| serde_json::json!({ "user_id": id, "name": name })).collect::<Vec<_>>(),
                    "spectators": g.spectators,
                    "running_secs": g.started.elapsed().as_secs(),
                })
            })
            .collect();
        out.sort_by_key(|g| std::cmp::Reverse(g["running_secs"].as_u64()));
        out
    }

    /// Verbundene User → Spiel, in dem sie gerade sind
    pub fn online(&self) -> HashMap<i64, Option<String>> {
        self.lock().users.iter().filter(|(_, u)| u.conn.is_some()).map(|(id, u)| (*id, u.game.clone())).collect()
    }

    pub fn game_count(&self) -> usize {
        self.lock().games.len()
    }

    // ==================== Zuschauen ====================

    pub fn spectate(&self, user_id: i64, game_id: &str) -> Result<(), UserError> {
        // 1. prüfen (unter dem Hub-Lock, ohne Datenbank)
        let (my_name, humans) = {
            let st = self.lock();
            let entry = st.users.get(&user_id).ok_or_else(not_logged_in)?;
            if entry.game.is_some() {
                return Err(UserError::new("spectate_own_game", "Während eines eigenen Spiels kannst du nicht zuschauen"));
            }
            if entry.spectating.as_deref() == Some(game_id) {
                return Ok(());
            }
            let game = st.games.get(game_id).ok_or_else(|| UserError::new("game_not_running", "Dieses Spiel läuft nicht mehr"))?;
            (entry.info.name.clone(), game.humans.clone())
        };

        // 2. Markierte Konten und Konten, die IP/Gerät mit einem Spieler teilen, sehen keine Hände
        //    (Datenbank – außerhalb des Hub-Locks)
        let mut blind = self.integrity.is_flagged(user_id);
        for (pid, pname) in &humans {
            let shared = self.integrity.shared(*pid, user_id).unwrap_or_default();
            if !shared.is_empty() {
                blind = true;
                let detail = format!("Zuschauer {my_name} teilt {} mit Spieler {pname}", shared.join(" + "));
                if let Err(e) = self.integrity.suspect(SuspicionKind::SpectatorLink, game_id, (*pid, pname), (user_id, &my_name), &detail) {
                    tracing::warn!("Verdachtsfall nicht gespeichert: {e}");
                }
            }
        }

        // 3. eintragen – inzwischen kann sich etwas geändert haben, also erneut prüfen
        let mut st = self.lock();
        let entry = st.users.get(&user_id).ok_or_else(not_logged_in)?;
        if entry.game.is_some() {
            return Err(UserError::new("spectate_own_game", "Während eines eigenen Spiels kannst du nicht zuschauen"));
        }
        let outbox = entry.conn.clone().ok_or_else(|| UserError::new("no_connection", "Keine Verbindung"))?;
        let previous = entry.spectating.clone();
        if previous.as_deref() == Some(game_id) {
            return Ok(());
        }
        if !st.games.contains_key(game_id) {
            return Err(UserError::new("game_not_running", "Dieses Spiel läuft nicht mehr"));
        }
        if let Some(g) = previous.and_then(|p| st.games.get_mut(&p)) {
            g.spectators = g.spectators.saturating_sub(1);
            let _ = g.tx.send(GameCmd::Unspectate { conn_id: outbox.conn_id });
        }
        let g = st.games.get_mut(game_id).expect("geprüft");
        g.spectators += 1;
        let _ = g.tx.send(GameCmd::Spectate { outbox: outbox.clone(), blind });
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
