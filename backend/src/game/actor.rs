//! Ein Spiel = ein Task. Der Actor besitzt den Spielzustand allein und bearbeitet
//! Befehle strikt nacheinander – keine Locks, keine Races.
//!
//! Lebenszyklus: läuft → Ergebnis steht fest → finale Views + `game_closed` →
//! Ergebnis an pr0data (mit Retry, im Hintergrund) → Hub räumt auf → Task endet.
//! Jedes Spielende (Punkte, Aufgabe, Disconnect, Inaktivität, Admin) läuft hier durch.

use std::sync::Arc;
use std::time::Duration;

use tokio::sync::mpsc;
use tokio::time::Instant;

use crate::bots;
use crate::data::DataSource;
use crate::engine::{Action, EndReason, Event, Game, Outcome, Seat, Viewer};
use crate::hub::Hub;
use crate::net::protocol::{PlayerInfo, ServerMsg};

use super::result;

#[derive(Debug, Clone)]
pub enum Participant {
    Human { user_id: i64, name: String, avatar: String, deck_id: i64, deck_name: String },
    /// Bot spielt mit dem Deck eines anderen Users und tritt unter dessen Namen auf
    Bot { owner_id: i64, name: String, avatar: String, deck_id: i64, deck_name: String },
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
            Participant::Human { name, avatar, deck_name, .. } => PlayerInfo {
                name: name.clone(),
                avatar: avatar.clone(),
                bot: false,
                deck_owner: None,
                deck_name: deck_name.clone(),
                connected: true,
                forfeits_in: None,
            },
            Participant::Bot { name, deck_name, .. } => PlayerInfo {
                name: "KI".into(),
                avatar: String::new(),
                bot: true,
                deck_owner: Some(name.clone()),
                deck_name: deck_name.clone(),
                connected: true,
                forfeits_in: None,
            },
        }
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
    Action { user_id: i64, action: Action },
    /// Spieler hat (wieder) eine Verbindung
    Attach { user_id: i64, outbox: Outbox },
    /// Verbindung weg – nur wirksam, wenn `conn_id` die aktuelle ist
    Detach { user_id: i64, conn_id: u64 },
    Forfeit { user_id: i64 },
    Spectate { outbox: Outbox },
    Unspectate { conn_id: u64 },
    /// Spiel von außen beenden (Admin, Herunterfahren)
    End(Outcome),
}

#[derive(Debug, Clone)]
pub struct ActorConfig {
    pub disconnect_grace: Duration,
    pub idle_timeout: Duration,
    pub bot_delay: Duration,
}

struct SeatState {
    who: Participant,
    conn: Option<Outbox>,
    disconnected_at: Option<Instant>,
}

pub struct GameActor {
    id: String,
    mode: String,
    game: Box<dyn Game>,
    seats: [SeatState; 2],
    spectators: Vec<Outbox>,
    version: u64,
    last_activity: Instant,
    bot_due: Option<Instant>,
    cfg: ActorConfig,
    hub: Arc<Hub>,
    data: Arc<dyn DataSource>,
}

impl GameActor {
    #[allow(clippy::too_many_arguments)]
    pub fn spawn(
        id: String,
        mode: String,
        game: Box<dyn Game>,
        players: [(Participant, Option<Outbox>); 2],
        cfg: ActorConfig,
        hub: Arc<Hub>,
        data: Arc<dyn DataSource>,
    ) -> mpsc::UnboundedSender<GameCmd> {
        let (tx, rx) = mpsc::unbounded_channel();
        let now = Instant::now();
        let [(p1, c1), (p2, c2)] = players;
        let seat = |who: Participant, conn: Option<Outbox>| SeatState {
            disconnected_at: (conn.is_none() && !who.is_bot()).then_some(now),
            who,
            conn,
        };
        let actor = GameActor {
            id,
            mode,
            game,
            seats: [seat(p1, c1), seat(p2, c2)],
            spectators: Vec::new(),
            version: 0,
            last_activity: now,
            bot_due: None,
            cfg,
            hub,
            data,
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
        self.broadcast(Vec::new());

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
                        self.broadcast(events);
                    }
                    Err(e) => {
                        // Abgelehnt → Fehlermeldung + aktueller Stand, damit der Client sicher synchron ist
                        if let Some(conn) = &self.seats[seat.index()].conn {
                            conn.send(ServerMsg::error(e.to_string()));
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
                self.broadcast(Vec::new());
            }
            GameCmd::Detach { user_id, conn_id } => {
                let Some(seat) = self.seat_of(user_id) else { return };
                let s = &mut self.seats[seat.index()];
                if s.conn.as_ref().is_some_and(|c| c.conn_id == conn_id) {
                    s.conn = None;
                    s.disconnected_at = Some(Instant::now());
                    tracing::info!("Spiel {}: {} getrennt", self.id, s.who.name());
                    self.broadcast(Vec::new());
                }
            }
            GameCmd::Forfeit { user_id } => {
                if let Some(seat) = self.seat_of(user_id) {
                    self.end(Outcome::win(seat.other(), EndReason::Forfeit));
                }
            }
            GameCmd::Spectate { outbox } => {
                let view = self.game.view(Viewer::Spectator);
                outbox.send(ServerMsg::Game {
                    game_id: self.id.clone(),
                    version: self.version,
                    players: self.player_infos(),
                    view: Box::new(view),
                    events: Vec::new(),
                });
                self.spectators.push(outbox);
            }
            GameCmd::Unspectate { conn_id } => self.spectators.retain(|s| s.conn_id != conn_id),
            GameCmd::End(outcome) => self.end(outcome),
        }
    }

    fn next_deadline(&self) -> Instant {
        let disconnects = self.seats.iter().filter_map(|s| s.disconnected_at).map(|t| t + self.cfg.disconnect_grace);
        disconnects
            .chain(self.bot_due)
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

        if self.bot_due.is_some_and(|t| t <= now) {
            self.bot_due = None;
            self.bot_turn();
            return;
        }

        if self.last_activity + self.cfg.idle_timeout <= now {
            let stalling: Vec<Seat> = Seat::BOTH
                .into_iter()
                .filter(|s| !self.game.view(Viewer::Player(*s)).allowed.is_empty())
                .collect();
            let outcome = match stalling.as_slice() {
                [one] => Outcome::win(one.other(), EndReason::Inactivity),
                _ => Outcome::draw(EndReason::Aborted),
            };
            tracing::info!("Spiel {}: Inaktivität → {:?}", self.id, outcome);
            self.end(outcome);
        }
    }

    fn bot_turn(&mut self) {
        for seat in Seat::BOTH {
            if !self.seats[seat.index()].who.is_bot() {
                continue;
            }
            let Some(action) = bots::choose(&self.game.view(Viewer::Player(seat))) else { continue };
            match self.game.apply(seat, action) {
                Ok(events) => {
                    self.last_activity = Instant::now();
                    self.broadcast(events);
                }
                Err(e) => {
                    tracing::error!("Spiel {}: Bot-Aktion abgelehnt ({e}) – Spiel wird abgebrochen", self.id);
                    self.end(Outcome::draw(EndReason::Aborted));
                }
            }
            return;
        }
    }

    fn end(&mut self, outcome: Outcome) {
        let events = self.game.finish(outcome);
        if !events.is_empty() {
            self.broadcast(events);
        }
    }

    fn player_infos(&self) -> [PlayerInfo; 2] {
        let now = Instant::now();
        let info = |s: &SeatState| PlayerInfo {
            connected: s.who.is_bot() || s.conn.is_some(),
            forfeits_in: s
                .disconnected_at
                .map(|t| (t + self.cfg.disconnect_grace).saturating_duration_since(now).as_secs()),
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

    /// Neue Version an alle: jeder bekommt seine eigene, gefilterte View.
    fn broadcast(&mut self, events: Vec<Event>) {
        self.version += 1;
        for seat in Seat::BOTH {
            self.send_state(seat, events.clone());
        }
        if !self.spectators.is_empty() {
            let msg = ServerMsg::Game {
                game_id: self.id.clone(),
                version: self.version,
                players: self.player_infos(),
                view: Box::new(self.game.view(Viewer::Spectator)),
                events,
            };
            self.spectators.retain(|s| s.send(msg.clone()));
        }

        let bot_must_act = self.game.outcome().is_none()
            && Seat::BOTH
                .into_iter()
                .any(|s| self.seats[s.index()].who.is_bot() && !self.game.view(Viewer::Player(s)).allowed.is_empty());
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
        if let Some(result) = result::build(&self.mode, &players, &outcome, self.game.scores(), self.game.log()) {
            let data = self.data.clone();
            let id = self.id.clone();
            tokio::spawn(async move {
                for (attempt, wait) in [2u64, 10, 30, 0].into_iter().enumerate() {
                    match data.submit_result(&result).await {
                        Ok(()) => {
                            tracing::info!("Spiel {id}: Ergebnis an pr0data gemeldet");
                            return;
                        }
                        Err(e) => tracing::warn!("Spiel {id}: Ergebnis melden fehlgeschlagen (Versuch {}): {e}", attempt + 1),
                    }
                    if wait > 0 {
                        tokio::time::sleep(Duration::from_secs(wait)).await;
                    }
                }
                tracing::error!(
                    "Spiel {id}: Ergebnis konnte nicht gemeldet werden – manuell nachtragen: {}",
                    serde_json::to_string(&result).unwrap_or_default()
                );
            });
        }

        self.hub.game_closed(&self.id);
    }
}
