//! Ein Spiel = ein Task. Der Actor besitzt den Spielzustand allein und bearbeitet
//! Befehle strikt nacheinander – keine Locks, keine Races.
//!
//! Lebenszyklus: läuft → Ergebnis steht fest → finale Views + `game_closed` →
//! Ergebnis in die eigene Ergebnis-DB (`results.rs`) → Hub räumt auf → Task endet.
//! Jedes Spielende (Punkte, Aufgabe, Disconnect, Inaktivität, Admin) läuft hier durch.
//!
//! Rundentimer: Wer handeln muss, hat `turn_timeout` Zeit. Läuft sie ab, wählt die KI
//! für ihn und er hat ab dann nur noch `turn_timeout_missed` – bis er wieder selbst handelt.

use std::sync::Arc;
use std::time::Duration;

use tokio::sync::mpsc;
use tokio::time::Instant;

use crate::bots;
use crate::engine::{Action, EndReason, Event, Game, GameView, Outcome, Seat, Viewer};
use crate::hub::Hub;
use crate::net::protocol::{PlayerInfo, ServerMsg, TurnTimer};

use super::result;

#[derive(Debug, Clone)]
pub enum Participant {
    Human {
        user_id: i64,
        name: String,
        avatar: String,
        deck_id: i64,
        deck_name: String,
        /// Spieler-Einstellung beim Spielstart: Zuschauer sehen seine Hand nicht
        hide_hand: bool,
        /// Bild der gewählten Kartenrückseite (sehen Gegner und Zuschauer); `None` = Standard
        card_back: Option<String>,
    },
    /// Bot spielt mit dem Deck eines anderen Users (`name` = Besitzer); angezeigt wird `display` – beim Deck eines
    /// Spielers dessen Name, Profilbild und Kartenrückseite des Decks
    Bot { owner_id: i64, name: String, avatar: String, deck_id: i64, deck_name: String, display: String, card_back: Option<String> },
}

impl Participant {
    pub fn user_id(&self) -> i64 {
        match self {
            Participant::Human { user_id, .. } => *user_id,
            Participant::Bot { owner_id, .. } => *owner_id,
        }
    }
    pub fn name(&self) -> &str {
        match self {
            Participant::Human { name, .. } | Participant::Bot { name, .. } => name,
        }
    }
    pub fn avatar(&self) -> &str {
        match self {
            Participant::Human { avatar, .. } | Participant::Bot { avatar, .. } => avatar,
        }
    }
    pub fn deck_id(&self) -> i64 {
        match self {
            Participant::Human { deck_id, .. } | Participant::Bot { deck_id, .. } => *deck_id,
        }
    }
    pub fn is_bot(&self) -> bool {
        matches!(self, Participant::Bot { .. })
    }
    /// Öffentliche Infos: KI heißt „KI“, der Deck-Besitzer steht dabei
    pub fn public_info(&self) -> PlayerInfo {
        match self {
            Participant::Human { name, avatar, deck_name, hide_hand, card_back, .. } => PlayerInfo {
                name: name.clone(),
                avatar: avatar.clone(),
                bot: false,
                deck_owner: None,
                deck_name: deck_name.clone(),
                connected: true,
                forfeits_in: None,
                turn_timer: None,
                hides_hand: *hide_hand,
                card_back: card_back.clone(),
            },
            Participant::Bot { name, avatar, deck_name, display, card_back, .. } => PlayerInfo {
                name: display.clone(),
                avatar: avatar.clone(),
                bot: true,
                deck_owner: Some(name.clone()),
                deck_name: deck_name.clone(),
                connected: true,
                forfeits_in: None,
                turn_timer: None,
                hides_hand: false,
                card_back: card_back.clone(),
            },
        }
    }

    /// Zuschauer dürfen die Hand dieses Spielers nicht sehen
    pub fn hides_hand(&self) -> bool {
        matches!(self, Participant::Human { hide_hand: true, .. })
    }
    pub fn human_id(&self) -> Option<i64> {
        match self {
            Participant::Human { user_id, .. } => Some(*user_id),
            Participant::Bot { .. } => None,
        }
    }
}

/// Sendekanal zu genau einer WebSocket-Verbindung.
#[derive(Debug, Clone)]
pub struct Outbox {
    pub conn_id: u64,
    /// Begrenzter Puffer – ein Client, der nicht mehr liest, kann den Server nicht volllaufen lassen
    pub tx: mpsc::Sender<ServerMsg>,
    /// Wird ausgelöst, wenn der Puffer voll ist; die Verbindung trennt sich dann
    /// (der Client verbindet neu und bekommt den aktuellen Stand).
    pub overflow: std::sync::Arc<tokio::sync::Notify>,
}

impl Outbox {
    pub fn send(&self, msg: ServerMsg) -> bool {
        match self.tx.try_send(msg) {
            Ok(()) => true,
            Err(mpsc::error::TrySendError::Full(_)) => {
                self.overflow.notify_one();
                false
            }
            Err(mpsc::error::TrySendError::Closed(_)) => false,
        }
    }
}

#[derive(Debug)]
pub enum GameCmd {
    Action {
        user_id: i64,
        action: Action,
    },
    /// Spieler hat (wieder) eine Verbindung
    Attach {
        user_id: i64,
        outbox: Outbox,
    },
    /// Verbindung weg – nur wirksam, wenn `conn_id` die aktuelle ist
    Detach {
        user_id: i64,
        conn_id: u64,
    },
    Forfeit {
        user_id: i64,
    },
    /// `blind`: Zuschauer sieht keine Hände (markiertes Konto oder mit einem Spieler verknüpft)
    Spectate {
        outbox: Outbox,
        blind: bool,
    },
    Unspectate {
        conn_id: u64,
    },
    /// Emote an beide Spieler und alle Zuschauer (Besitz prüft der Hub)
    Emote {
        user_id: i64,
        image: String,
        name: String,
    },
    /// Spiel von außen beenden (Admin, Herunterfahren)
    End(Outcome),
    /// Dev-Panel: Stechen erzwingen; Antwort, ob das ging
    ForceTiebreak(tokio::sync::oneshot::Sender<bool>),
}

/// So oft darf ein Spieler höchstens ein Emote zeigen
const EMOTE_COOLDOWN: Duration = Duration::from_secs(3);

/// Antwort der KI auf ein Emote, kommt kurz danach
struct BotEmote {
    due: Instant,
    seat: Seat,
    image: String,
    name: String,
}

#[derive(Debug, Clone)]
pub struct ActorConfig {
    pub disconnect_grace: Duration,
    /// Testmodus: KI-Plätze sehen Gegnerhand und kommende Deckkarten (`bots.cheat`)
    pub bot_cheats: bool,
    pub idle_timeout: Duration,
    pub bot_delay: Duration,
    /// 0 = kein Rundentimer
    pub turn_timeout: Duration,
    pub turn_timeout_missed: Duration,
}

struct SeatState {
    who: Participant,
    conn: Option<Outbox>,
    disconnected_at: Option<Instant>,
    /// Rundentimer läuft, solange dieser (menschliche) Spieler handeln muss
    turn_due: Option<Instant>,
    turn_total: Duration,
    /// Letzten Zug verpasst → verkürzter Timer, bis er wieder selbst handelt
    missed: bool,
    last_emote: Option<Instant>,
}

pub struct GameActor {
    id: String,
    mode: String,
    game: Box<dyn Game>,
    seats: [SeatState; 2],
    spectators: Vec<Outbox>,
    /// Zuschauer (conn_id), die keine Hände sehen dürfen
    blind: std::collections::HashSet<u64>,
    version: u64,
    last_activity: Instant,
    bot_due: Option<Instant>,
    bot_emote: Option<BotEmote>,
    cfg: ActorConfig,
    hub: Arc<Hub>,
}

impl GameActor {
    pub fn spawn(
        id: String,
        mode: String,
        game: Box<dyn Game>,
        players: [(Participant, Option<Outbox>); 2],
        cfg: ActorConfig,
        hub: Arc<Hub>,
    ) -> mpsc::UnboundedSender<GameCmd> {
        let (tx, rx) = mpsc::unbounded_channel();
        let now = Instant::now();
        let [(p1, c1), (p2, c2)] = players;
        let seat = |who: Participant, conn: Option<Outbox>| SeatState {
            disconnected_at: (conn.is_none() && !who.is_bot()).then_some(now),
            who,
            conn,
            turn_due: None,
            turn_total: Duration::ZERO,
            missed: false,
            last_emote: None,
        };
        let actor = GameActor {
            id,
            mode,
            game,
            seats: [seat(p1, c1), seat(p2, c2)],
            spectators: Vec::new(),
            blind: Default::default(),
            version: 0,
            last_activity: now,
            bot_due: None,
            bot_emote: None,
            cfg,
            hub,
        };
        // Überwachung: Stürzt der Spiel-Task ab (Programmfehler), werden die Spieler
        // trotzdem freigegeben – sonst hingen sie bis zum Neustart „im Spiel“ fest.
        let (game_id, hub) = (actor.id.clone(), actor.hub.clone());
        let task = tokio::spawn(actor.run(rx));
        tokio::spawn(async move {
            if let Err(e) = task.await
                && e.is_panic()
            {
                tracing::error!("Spiel {game_id}: Task abgestürzt ({e}) – Spieler werden freigegeben");
                hub.game_crashed(&game_id);
            }
        });
        tx
    }

    async fn run(mut self, mut rx: mpsc::UnboundedReceiver<GameCmd>) {
        tracing::info!("Spiel {} ({}) gestartet: {} vs {}", self.id, self.mode, self.seats[0].who.name(), self.seats[1].who.name());
        self.broadcast(Vec::new(), None);

        while self.game.outcome().is_none() {
            let deadline = self.next_deadline();
            tokio::select! {
                cmd = rx.recv() => match cmd {
                    Some(cmd) => self.handle(cmd),
                    // Hub ist weg (Server fährt herunter)
                    None => self.end(Outcome::draw(EndReason::Aborted)),
                },
                _ = tokio::time::sleep_until(deadline) => self.on_deadline(),
            }
        }
        self.close();
    }

    fn seat_of(&self, user_id: i64) -> Option<Seat> {
        Seat::BOTH.into_iter().find(|s| self.seats[s.index()].who.human_id() == Some(user_id))
    }

    fn handle(&mut self, cmd: GameCmd) {
        match cmd {
            GameCmd::Action { user_id, action } => {
                let Some(seat) = self.seat_of(user_id) else { return };
                match self.game.apply(seat, action) {
                    Ok(events) => {
                        self.last_activity = Instant::now();
                        // Spieler ist wieder da → wieder volle Zeit
                        self.seats[seat.index()].missed = false;
                        self.broadcast(events, Some(seat));
                    }
                    Err(e) => {
                        // Abgelehnt → Fehlermeldung + aktueller Stand, damit der Client sicher synchron ist
                        if let Some(conn) = &self.seats[seat.index()].conn {
                            conn.send(ServerMsg::error(e));
                        }
                        self.send_state(seat, Vec::new());
                    }
                }
            }
            GameCmd::Attach { user_id, outbox } => {
                let Some(seat) = self.seat_of(user_id) else { return };
                let s = &mut self.seats[seat.index()];
                s.conn = Some(outbox);
                s.disconnected_at = None;
                self.hub.game_connection(&self.id, seat.index(), true);
                self.broadcast(Vec::new(), None);
            }
            GameCmd::Detach { user_id, conn_id } => {
                let Some(seat) = self.seat_of(user_id) else { return };
                let s = &mut self.seats[seat.index()];
                if s.conn.as_ref().is_some_and(|c| c.conn_id == conn_id) {
                    s.conn = None;
                    s.disconnected_at = Some(Instant::now());
                    tracing::info!("Spiel {}: {} getrennt", self.id, s.who.name());
                    self.hub.game_connection(&self.id, seat.index(), false);
                    self.broadcast(Vec::new(), None);
                }
            }
            GameCmd::Forfeit { user_id } => {
                if let Some(seat) = self.seat_of(user_id) {
                    self.end(Outcome::win(seat.other(), EndReason::Forfeit));
                }
            }
            GameCmd::Spectate { outbox, blind } => {
                if blind {
                    self.blind.insert(outbox.conn_id);
                }
                let view = self.spectator_view(blind);
                outbox.send(ServerMsg::Game {
                    game_id: self.id.clone(),
                    version: self.version,
                    players: self.player_infos(),
                    view: Box::new(view),
                    events: Vec::new(),
                });
                self.spectators.push(outbox);
            }
            GameCmd::Unspectate { conn_id } => {
                self.spectators.retain(|s| s.conn_id != conn_id);
                self.blind.remove(&conn_id);
            }
            GameCmd::Emote { user_id, image, name } => {
                let Some(seat) = self.seat_of(user_id) else { return };
                let s = &mut self.seats[seat.index()];
                if s.last_emote.is_some_and(|t| t.elapsed() < EMOTE_COOLDOWN) {
                    return;
                }
                s.last_emote = Some(Instant::now());
                self.send_emote(seat, image, name);
                self.queue_bot_emote(seat.other());
            }
            GameCmd::End(outcome) => self.end(outcome),
            GameCmd::ForceTiebreak(reply) => {
                let ok = self.game.force_tiebreak();
                if ok {
                    self.broadcast(Vec::new(), None);
                }
                let _ = reply.send(ok);
            }
        }
    }

    fn send_emote(&mut self, seat: Seat, image: String, name: String) {
        let msg = ServerMsg::Emote { game_id: self.id.clone(), seat, image, name };
        for conn in self.seats.iter().filter_map(|s| s.conn.as_ref()) {
            conn.send(msg.clone());
        }
        self.spectators.retain(|s| s.send(msg.clone()));
    }

    /// Die KI antwortet auf ein Emote mit einem zufälligen aktiven Emote aus dem Katalog –
    /// nach einer kurzen Pause wie ein Mensch, höchstens eine Antwort gleichzeitig
    fn queue_bot_emote(&mut self, bot: Seat) {
        use rand::Rng;
        use rand::seq::SliceRandom;
        if !self.seats[bot.index()].who.is_bot() || self.bot_emote.is_some() {
            return;
        }
        let emotes: Vec<_> =
            self.hub.cardbacks.catalog().into_iter().filter(|d| d.active && d.kind == crate::cardbacks::ItemKind::Emote).collect();
        let mut rng = rand::thread_rng();
        let Some(def) = emotes.choose(&mut rng) else { return };
        let delay = self.cfg.bot_delay.mul_f64(rng.gen_range(1.0..2.0));
        self.bot_emote = Some(BotEmote { due: Instant::now() + delay, seat: bot, image: def.image.clone(), name: def.name.clone() });
    }

    fn next_deadline(&self) -> Instant {
        let disconnects = self.seats.iter().filter_map(|s| s.disconnected_at).map(|t| t + self.cfg.disconnect_grace);
        disconnects
            .chain(self.bot_due)
            .chain(self.bot_emote.as_ref().map(|e| e.due))
            .chain(self.seats.iter().filter_map(|s| s.turn_due))
            .chain([self.last_activity + self.cfg.idle_timeout])
            .min()
            .expect("idle-Deadline existiert immer")
    }

    fn on_deadline(&mut self) {
        let now = Instant::now();

        // Getrennt zu lange → verloren (wer zuerst abgelaufen ist)
        let expired = Seat::BOTH
            .into_iter()
            .filter_map(|s| self.seats[s.index()].disconnected_at.map(|t| (s, t)))
            .filter(|(_, t)| *t + self.cfg.disconnect_grace <= now)
            .min_by_key(|(_, t)| *t);
        if let Some((seat, _)) = expired {
            tracing::info!("Spiel {}: {} zu lange getrennt", self.id, self.seats[seat.index()].who.name());
            self.end(Outcome::win(seat.other(), EndReason::Disconnect));
            return;
        }

        if let Some(e) = self.bot_emote.take_if(|e| e.due <= now) {
            self.seats[e.seat.index()].last_emote = Some(now);
            self.send_emote(e.seat, e.image, e.name);
            return;
        }

        if self.bot_due.is_some_and(|t| t <= now) {
            self.bot_due = None;
            if let Some(bot) = Seat::BOTH.into_iter().find(|s| self.seats[s.index()].who.is_bot()) {
                self.play_for(bot);
            }
            return;
        }

        // Rundentimer abgelaufen → KI spielt für den Spieler, ab jetzt verkürzte Zeit
        let missed = Seat::BOTH
            .into_iter()
            .filter_map(|s| self.seats[s.index()].turn_due.map(|t| (s, t)))
            .filter(|(_, t)| *t <= now)
            .min_by_key(|(_, t)| *t);
        if let Some((seat, _)) = missed {
            let s = &mut self.seats[seat.index()];
            tracing::info!("Spiel {}: {} hat den Zug verpasst – KI spielt", self.id, s.who.name());
            s.missed = true;
            s.turn_due = None;
            self.play_for(seat);
            return;
        }

        if self.last_activity + self.cfg.idle_timeout <= now {
            let stalling: Vec<Seat> = Seat::BOTH.into_iter().filter(|s| !self.game.view(Viewer::Player(*s)).allowed.is_empty()).collect();
            let outcome = match stalling.as_slice() {
                [one] => Outcome::win(one.other(), EndReason::Inactivity),
                _ => Outcome::draw(EndReason::Aborted),
            };
            tracing::info!("Spiel {}: Inaktivität → {:?}", self.id, outcome);
            self.end(outcome);
        }
    }

    /// KI wählt die Aktion für `seat` – für Bots und für Spieler, die den Rundentimer verpasst haben.
    /// Ein verpasster Zug zählt nicht als Aktivität: Sind beide weg, greift weiter die Inaktivität.
    fn play_for(&mut self, seat: Seat) {
        // Nur echte KI-Plätze schummeln (Testmodus), nie der Autoplay für verpasste Züge
        let view = if self.cfg.bot_cheats && self.seats[seat.index()].who.is_bot() {
            bots::cheat_view(self.game.as_ref(), seat)
        } else {
            self.game.view(Viewer::Player(seat))
        };
        let Some(action) = bots::choose(&view) else { return };
        match self.game.apply(seat, action) {
            Ok(events) => {
                if self.seats[seat.index()].who.is_bot() {
                    self.last_activity = Instant::now();
                }
                self.broadcast(events, Some(seat));
            }
            Err(e) => {
                tracing::error!("Spiel {}: KI-Aktion abgelehnt ({e}) – Spiel wird abgebrochen", self.id);
                self.end(Outcome::draw(EndReason::Aborted));
            }
        }
    }

    /// Rundentimer neu setzen: läuft für jeden Menschen, der handeln muss. Ein bereits
    /// laufender Timer bleibt stehen (z.B. Starthand: der Gegner bestätigt), außer
    /// dieser Spieler hat selbst gerade gehandelt (`acted`).
    fn update_turn_timers(&mut self, acted: Option<Seat>) {
        let now = Instant::now();
        let enabled = !self.cfg.turn_timeout.is_zero() && self.game.outcome().is_none();
        let (full, short) = (self.cfg.turn_timeout, self.cfg.turn_timeout_missed);
        for seat in Seat::BOTH {
            let must_act = enabled && !self.seats[seat.index()].who.is_bot() && !self.game.view(Viewer::Player(seat)).allowed.is_empty();
            let s = &mut self.seats[seat.index()];
            if !must_act {
                s.turn_due = None;
            } else if s.turn_due.is_none() || acted == Some(seat) {
                s.turn_total = if s.missed && !short.is_zero() { short } else { full };
                s.turn_due = Some(now + s.turn_total);
            }
        }
    }

    fn end(&mut self, outcome: Outcome) {
        let events = self.game.finish(outcome);
        if !events.is_empty() {
            self.broadcast(events, None);
        }
    }

    fn player_infos(&self) -> [PlayerInfo; 2] {
        let now = Instant::now();
        let info = |s: &SeatState| PlayerInfo {
            connected: s.who.is_bot() || s.conn.is_some(),
            forfeits_in: s.disconnected_at.map(|t| (t + self.cfg.disconnect_grace).saturating_duration_since(now).as_secs()),
            turn_timer: s.turn_due.map(|t| TurnTimer {
                remaining_ms: t.saturating_duration_since(now).as_millis() as u64,
                total_ms: s.turn_total.as_millis() as u64,
                missed: s.missed,
            }),
            ..s.who.public_info()
        };
        [info(&self.seats[0]), info(&self.seats[1])]
    }

    fn send_state(&self, seat: Seat, events: Vec<Event>) {
        if let Some(conn) = &self.seats[seat.index()].conn {
            conn.send(ServerMsg::Game {
                game_id: self.id.clone(),
                version: self.version,
                players: self.player_infos(),
                view: Box::new(self.game.view(Viewer::Player(seat))),
                events,
            });
        }
    }

    /// Sicht der Zuschauer: alles offen, außer den Händen von Spielern, die das verbergen
    /// (Spieler-Einstellung). Gilt für jeden Modus – Hände stehen nur in `players[].hand`.
    /// `blind`: gar keine Hände (Zuschauer ist markiert oder mit einem Spieler verknüpft).
    fn spectator_view(&self, blind: bool) -> GameView {
        let mut view = self.game.view(Viewer::Spectator);
        for seat in Seat::BOTH {
            if blind || self.seats[seat.index()].who.hides_hand() {
                view.players[seat.index()].hand = None;
            }
        }
        view
    }

    /// Neue Version an alle: jeder bekommt seine eigene, gefilterte View.
    /// `acted` = wer diese Änderung ausgelöst hat (setzt seinen Rundentimer neu).
    fn broadcast(&mut self, events: Vec<Event>, acted: Option<Seat>) {
        self.version += 1;
        self.update_turn_timers(acted);
        for seat in Seat::BOTH {
            self.send_state(seat, events.clone());
        }
        if !self.spectators.is_empty() {
            let msg = |blind: bool| ServerMsg::Game {
                game_id: self.id.clone(),
                version: self.version,
                players: self.player_infos(),
                view: Box::new(self.spectator_view(blind)),
                events: events.clone(),
            };
            let open = msg(false);
            let hidden = (!self.blind.is_empty()).then(|| msg(true));
            let blind = &self.blind;
            self.spectators.retain(|s| match (&hidden, blind.contains(&s.conn_id)) {
                (Some(h), true) => s.send(h.clone()),
                _ => s.send(open.clone()),
            });
        }

        let bot_must_act = self.game.outcome().is_none()
            && Seat::BOTH.into_iter().any(|s| self.seats[s.index()].who.is_bot() && !self.game.view(Viewer::Player(s)).allowed.is_empty());
        self.bot_due = bot_must_act.then(|| Instant::now() + self.cfg.bot_delay);
    }

    fn close(self) {
        let outcome = self.game.outcome().expect("close nur nach Spielende");
        tracing::info!("Spiel {} beendet: {:?}", self.id, outcome);

        let closed = ServerMsg::GameClosed { game_id: self.id.clone() };
        for conn in self.seats.iter().filter_map(|s| s.conn.as_ref()).chain(&self.spectators) {
            conn.send(closed.clone());
        }

        let players = [self.seats[0].who.clone(), self.seats[1].who.clone()];
        self.check_suspicious_end(&outcome);
        if let Some(result) = result::build(&self.mode, &players, &outcome, self.game.scores(), self.game.log()) {
            match self.hub.results.insert(&result) {
                Ok(n) => {
                    tracing::info!("Spiel {}: Ergebnis {n} gespeichert", self.id);
                    self.hub.leaderboard_changed();
                }
                Err(e) => tracing::error!(
                    "Spiel {}: Ergebnis nicht gespeichert ({e}) – manuell nachtragen: {}",
                    self.id,
                    serde_json::to_string(&result).unwrap_or_default()
                ),
            }
        }

        self.check_repeated_pair();
        self.reward(&outcome);
        self.hub.game_finished(&self.id, outcome.winner.map(|w| w.index()), self.game.scores());
        self.hub.game_closed(&self.id);
    }

    /// Münzen und Meilensteine (nicht bei Abbruch); blockierend, daher in eigenem Thread
    fn reward(&self, outcome: &Outcome) {
        if outcome.reason == EndReason::Aborted {
            return;
        }
        let humans: Vec<(i64, Option<bool>)> = Seat::BOTH
            .into_iter()
            .filter_map(|s| self.seats[s.index()].who.human_id().map(|id| (id, outcome.winner.map(|w| w == s))))
            .collect();
        let end = crate::hub::GameEnd { mode: self.mode.clone(), pvp: humans.len() == 2, humans, rounds: self.game.log().len() };
        let hub = self.hub.clone();
        tokio::task::spawn_blocking(move || hub.reward_game(&end));
    }

    /// Beide Plätze menschlich? → ((id, Name), (id, Name))
    fn humans(&self) -> Option<((i64, String), (i64, String))> {
        let [a, b] = &self.seats;
        Some(((a.who.human_id()?, a.who.name().to_string()), (b.who.human_id()?, b.who.name().to_string())))
    }

    /// PvP sehr früh durch Aufgabe/Trennung beendet → Verdachtsfall (Punkte schieben?)
    fn check_suspicious_end(&self, outcome: &Outcome) {
        use crate::integrity::{EARLY_END_ROUNDS, SuspicionKind};
        let Some((a, b)) = self.humans() else { return };
        let early = matches!(outcome.reason, EndReason::Forfeit | EndReason::Disconnect) && self.game.log().len() < EARLY_END_ROUNDS;
        let Some(winner) = outcome.winner.filter(|_| early) else { return };
        let (loser, won) = if winner == Seat::One { (&b, &a) } else { (&a, &b) };
        let how = if outcome.reason == EndReason::Forfeit { "Aufgabe" } else { "Trennung" };
        let detail = format!("{how} nach {} Runde(n), Sieg für {}", self.game.log().len(), won.1);
        if let Err(e) = self.hub.integrity.suspect(SuspicionKind::EarlyEnd, &self.id, (loser.0, &loser.1), (won.0, &won.1), &detail) {
            tracing::warn!("Verdachtsfall nicht gespeichert: {e}");
        }
    }

    /// Dieselben zwei Konten spielen auffällig oft gegeneinander → ein Verdachtsfall pro Tag
    fn check_repeated_pair(&self) {
        use crate::integrity::{REPEATED_PAIR_GAMES, SuspicionKind};
        let Some((a, b)) = self.humans() else { return };
        let Ok(n) = self.hub.results.pvp_count_between(a.0, b.0, 24) else { return };
        if n < REPEATED_PAIR_GAMES {
            return;
        }
        let (lo, hi) = if a.0 < b.0 { (&a, &b) } else { (&b, &a) };
        let day = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs() / 86_400).unwrap_or(0);
        let detail = format!("{n} PvP-Spiele in 24 h");
        if let Err(e) =
            self.hub.integrity.suspect(SuspicionKind::RepeatedPair, &format!("tag-{day}"), (lo.0, &lo.1), (hi.0, &hi.1), &detail)
        {
            tracing::warn!("Verdachtsfall nicht gespeichert: {e}");
        }
    }
}
