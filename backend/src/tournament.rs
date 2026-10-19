//! Draft-Turnier (PLAN.md Abschnitt 6): Lobby, KO-Baum mit 2, 4, 8 oder 16 Spielern, Draft einmal pro
//! Turnier (Standard) oder vor jedem Match, Finale Best of 3, Preise aus einem Topf, der mit der
//! Spielerzahl wächst.
//!
//! Ein Turnier = ein Task (`Tournament::run`), wie ein Spiel. Spiele und Draft-Runden startet der Hub;
//! deren Ende kommt als Befehl zurück. Der Stand geht als `TournamentView` an alle in der Lobby.

use std::sync::Arc;
use std::time::Duration;

use rand::Rng;
use rand::seq::SliceRandom;
use serde::Serialize;
use serde_json::Value;
use tokio::sync::mpsc;
use tokio::time::Instant;

use crate::draft_session::{DraftCard, DraftEnd};
use crate::hub::Hub;
use crate::user_error::UserError;

// ==================== Einstellungen ====================

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct TournamentSettings {
    pub enabled: bool,
    /// Spielregeln der Matches: „draft“ (Classic mit den Draft-Werten), „classic“, „chaos“, „supertrumpf“
    pub rules: String,
    /// Woher die Decks kommen: „draft“ (Draft-Runde) oder „own“ (eigene Decks der Spieler)
    pub decks: String,
    /// höchstens so viele Spieler (2, 4, 8 oder 16)
    pub max_players: usize,
    /// Draft einmal für alle (sonst vor jedem Match)
    pub draft_once: bool,
    /// Best of bei nur 2 Spielern
    pub best_of_two: u32,
    /// Best of in den KO-Runden vor dem Finale
    pub best_of_rounds: u32,
    pub best_of_final: u32,
    /// offene Lobby verfällt nach so vielen Minuten ohne Start
    pub lobby_minutes: u64,
    pub pot_base: i64,
    pub pot_per_player: i64,
    /// Anteile in Prozent: Sieger, Finalist, Halbfinalisten (zusammen)
    pub share_first: i64,
    pub share_second: i64,
    pub share_semis: i64,
    /// Eröffner darf freie Plätze mit KI füllen (zum Testen und für kleine Runden)
    pub allow_bots: bool,
    /// KI gegen KI wird sofort ausgespielt; das Ergebnis erscheint nach so vielen Sekunden
    pub bot_match_seconds: u64,
}

impl Default for TournamentSettings {
    fn default() -> Self {
        Self {
            enabled: true,
            rules: "draft".into(),
            decks: "draft".into(),
            max_players: 8,
            draft_once: true,
            best_of_two: 3,
            best_of_rounds: 1,
            best_of_final: 3,
            lobby_minutes: 30,
            pot_base: 50,
            pot_per_player: 25,
            share_first: 50,
            share_second: 25,
            share_semis: 25,
            allow_bots: true,
            bot_match_seconds: 8,
        }
    }
}

/// Mögliche Spielregeln eines Turniers (Modus-IDs)
pub const RULES: [&str; 4] = ["draft", "classic", "chaos", "supertrumpf"];

/// Ungerade Zahl ≥ 1 (gerade wird abgerundet)
fn odd(n: u64) -> u32 {
    let n = n.clamp(1, 9) as u32;
    if n.is_multiple_of(2) { n - 1 } else { n }
}

impl TournamentSettings {
    pub fn from_settings(v: &Value) -> Self {
        let d = Self::default();
        let num = |k: &str, def: u64, max: u64| v[k].as_u64().unwrap_or(def).min(max);
        let int = |k: &str, def: i64| v[k].as_i64().unwrap_or(def).clamp(0, 100_000);
        let max = num("max_players", d.max_players as u64, 16).max(2) as usize;
        Self {
            enabled: v["enabled"].as_bool().unwrap_or(d.enabled),
            rules: v["rules"].as_str().filter(|r| RULES.contains(r)).unwrap_or(&d.rules).to_string(),
            decks: v["decks"].as_str().filter(|r| ["draft", "own"].contains(r)).unwrap_or(&d.decks).to_string(),
            // auf eine Zweierpotenz abrunden
            max_players: 1 << (usize::BITS - 1 - max.leading_zeros()),
            draft_once: v["draft_once"].as_bool().unwrap_or(d.draft_once),
            best_of_two: odd(num("best_of_two", d.best_of_two.into(), 9)),
            best_of_rounds: odd(num("best_of_rounds", d.best_of_rounds.into(), 9)),
            best_of_final: odd(num("best_of_final", d.best_of_final.into(), 9)),
            lobby_minutes: num("lobby_minutes", d.lobby_minutes, 24 * 60).max(1),
            pot_base: int("pot_base", d.pot_base),
            pot_per_player: int("pot_per_player", d.pot_per_player),
            share_first: int("share_first", d.share_first),
            share_second: int("share_second", d.share_second),
            share_semis: int("share_semis", d.share_semis),
            allow_bots: v["allow_bots"].as_bool().unwrap_or(d.allow_bots),
            bot_match_seconds: num("bot_match_seconds", d.bot_match_seconds, 120),
        }
    }

    /// Spieler bringen eigene Decks mit (kein Draft)
    pub fn own_decks(&self) -> bool {
        self.decks == "own"
    }

    /// Startgrößen: 2, 4, 8, 16 bis `max_players`
    pub fn sizes(&self) -> Vec<usize> {
        [2, 4, 8, 16].into_iter().filter(|n| *n <= self.max_players).collect()
    }

    /// Topf; zählt nur menschliche Spieler (KI-Plätze machen ihn nicht größer)
    pub fn pot(&self, players: usize) -> i64 {
        self.pot_base + self.pot_per_player * players as i64
    }
}

// ==================== KO-Baum ====================

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Match {
    /// Spieler-Index (Reihenfolge der Anmeldung)
    pub players: [Option<usize>; 2],
    pub winner: Option<usize>,
    pub game_id: Option<String>,
    /// gestartet (Draft oder Spiel läuft)
    pub started: bool,
    /// gewonnene Teilspiele, nach `players`
    pub score: Option<[u32; 2]>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Bracket {
    /// Runde 0 = erste Runde; letzte = Finale
    pub rounds: Vec<Vec<Match>>,
}

impl Bracket {
    /// `seeding`: Spieler-Indizes in Setz-Reihenfolge (Länge = Zweierpotenz ≥ 2)
    pub fn new(seeding: &[usize]) -> Self {
        let n = seeding.len();
        assert!(n >= 2 && n.is_power_of_two(), "Turnier braucht 2, 4, 8 oder 16 Spieler");
        let mut rounds = Vec::new();
        let first: Vec<Match> = seeding.chunks(2).map(|p| Match { players: [Some(p[0]), Some(p[1])], ..Default::default() }).collect();
        rounds.push(first);
        let mut size = n / 2;
        while size > 1 {
            size /= 2;
            rounds.push(vec![Match::default(); size]);
        }
        Self { rounds }
    }

    pub fn is_final(&self, round: usize) -> bool {
        round + 1 == self.rounds.len()
    }

    /// Sieger eintragen und in die nächste Runde setzen
    pub fn set_winner(&mut self, round: usize, idx: usize, winner: usize) {
        let m = &mut self.rounds[round][idx];
        debug_assert!(m.players.contains(&Some(winner)));
        m.winner = Some(winner);
        m.started = true;
        if round + 1 < self.rounds.len() {
            self.rounds[round + 1][idx / 2].players[idx % 2] = Some(winner);
        }
    }

    /// Matches, deren Spieler feststehen und die noch nicht laufen
    pub fn ready(&self) -> Vec<(usize, usize)> {
        let mut out = Vec::new();
        for (r, round) in self.rounds.iter().enumerate() {
            for (i, m) in round.iter().enumerate() {
                if m.players.iter().all(Option::is_some) && m.winner.is_none() && !m.started {
                    out.push((r, i));
                }
            }
        }
        out
    }

    pub fn champion(&self) -> Option<usize> {
        self.rounds.last().and_then(|r| r[0].winner)
    }

    /// Platz je Spieler (1, 2, 3, 5, 9 …): ausgeschieden in Runde r → 2^(Runden−r−1) + 1
    pub fn places(&self) -> Vec<(usize, usize)> {
        let total = self.rounds.len();
        let mut out = Vec::new();
        if let Some(c) = self.champion() {
            out.push((c, 1));
        }
        for (r, round) in self.rounds.iter().enumerate() {
            for m in round {
                if let Some(w) = m.winner {
                    for p in m.players.iter().flatten().filter(|p| **p != w) {
                        out.push((*p, (1 << (total - r - 1)) + 1));
                    }
                }
            }
        }
        out.sort_by_key(|(_, place)| *place);
        out
    }
}

/// Preise nach Platz aus dem Topf. Anteile gelten für Platz 1, 2 und (gemeinsam) 3; fehlen Plätze
/// (2 Spieler: kein Platz 3), werden die übrigen Anteile hochgerechnet. Gibt (Spieler, Betrag).
pub fn prizes(places: &[(usize, usize)], pot: i64, s: &TournamentSettings) -> Vec<(usize, i64)> {
    let thirds = places.iter().filter(|(_, p)| *p == 3).count() as i64;
    let share = |place: usize| match place {
        1 => s.share_first,
        2 => s.share_second,
        3 => s.share_semis,
        _ => 0,
    };
    let used: i64 = [1, 2, 3].into_iter().filter(|p| places.iter().any(|(_, x)| x == p)).map(share).sum();
    if used == 0 {
        return Vec::new();
    }
    places
        .iter()
        .filter_map(|(player, place)| {
            let per = if *place == 3 { thirds.max(1) } else { 1 };
            let amount = pot * share(*place) / used / per;
            (amount > 0).then_some((*player, amount))
        })
        .collect()
}

// ==================== KI gegen KI ====================

fn templates(deck: &[DraftCard]) -> Vec<crate::engine::CardTemplate> {
    deck.iter().map(DraftCard::template).collect()
}

/// Serie zwischen zwei KI-Plätzen nach den echten Regeln ausspielen (`mode` = Serie des Turniers).
/// Gibt (Sieger-Sitzplatz, gewonnene Teilspiele).
pub fn simulate(mode: &dyn crate::engine::GameMode, decks: [Vec<crate::engine::CardTemplate>; 2], seed: u64) -> (Option<usize>, [u32; 2]) {
    use crate::engine::{Seat, Viewer};
    let Ok(mut game) = mode.create(decks, seed) else { return (None, [0, 0]) };
    for _ in 0..20_000 {
        if game.outcome().is_some() {
            break;
        }
        let Some((seat, action)) = Seat::BOTH.into_iter().find_map(|s| {
            let view = game.view(Viewer::Player(s));
            if view.allowed.is_empty() { None } else { crate::bots::choose(&view).map(|a| (s, a)) }
        }) else {
            break;
        };
        if game.apply(seat, action).is_err() {
            break;
        }
    }
    (game.outcome().and_then(|o| o.winner).map(|w| w.index()), game.scores())
}

// ==================== Ansicht für die Lobby ====================

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, serde::Deserialize, ts_rs::TS)]
#[serde(rename_all = "snake_case")]
pub enum TournamentStatus {
    Open,
    Draft,
    Running,
    Finished,
    Cancelled,
}

#[derive(Debug, Clone, PartialEq, Serialize, serde::Deserialize, ts_rs::TS)]
pub struct TournamentPlayer {
    pub user_id: i64,
    pub name: String,
    pub avatar: String,
    /// ausgeschieden
    pub out: bool,
    /// hat das Turnier verlassen
    pub left: bool,
    /// KI-Platz
    pub bot: bool,
    /// Name des eigenen Decks (Turnier mit eigenen Decks)
    pub deck: Option<String>,
    /// Endplatz (nach dem Turnier)
    pub place: Option<u32>,
    /// gewonnene Dunkle Materie
    pub prize: Option<i64>,
}

#[derive(Debug, Clone, PartialEq, Serialize, serde::Deserialize, ts_rs::TS)]
pub struct MatchView {
    /// Index in `players`
    pub players: [Option<u32>; 2],
    pub winner: Option<u32>,
    /// gewonnene Teilspiele (nach `players`), sobald entschieden
    pub score: Option<[u32; 2]>,
    /// laufendes Spiel (zum Zuschauen; bei KI gegen KI keins)
    pub game_id: Option<String>,
    pub best_of: u32,
    pub live: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, serde::Deserialize, ts_rs::TS)]
pub struct TournamentView {
    pub id: String,
    pub name: String,
    pub host: String,
    pub host_id: i64,
    pub status: TournamentStatus,
    pub players: Vec<TournamentPlayer>,
    pub max_players: u32,
    /// erlaubte Startgrößen
    pub sizes: Vec<u32>,
    pub draft_once: bool,
    /// Spielregeln (Modus-ID, „draft“ = Classic mit Draft-Werten)
    pub rules: String,
    /// eigene Decks statt Draft
    pub own_decks: bool,
    pub rounds: Vec<Vec<MatchView>>,
    /// Topf bei der aktuellen Spielerzahl
    pub pot: i64,
    pub best_of_two: u32,
    pub best_of_rounds: u32,
    pub best_of_final: u32,
    /// Unix-Sekunden; neueste zuerst in der Lobby
    pub opened_at: u64,
}

/// Beendetes Turnier im Verlauf
#[derive(Debug, Clone, Serialize, ts_rs::TS)]
#[ts(export)]
pub struct TournamentRecord {
    pub finished_at: String,
    pub tournament: TournamentView,
}

// ==================== Turnier-Task ====================

#[derive(Debug)]
pub enum TournamentCmd {
    Join {
        user_id: i64,
        name: String,
        avatar: String,
        /// eigenes Deck (ID, Name) – nur bei Turnieren mit eigenen Decks
        deck: Option<(i64, String)>,
    },
    Leave {
        user_id: i64,
    },
    Start {
        user_id: i64,
    },
    /// Eröffner füllt einen Platz mit KI
    AddBot {
        user_id: i64,
    },
    RemoveBot {
        user_id: i64,
        bot_id: i64,
    },
    /// Draft für alle fertig
    DraftDone(Result<DraftEnd, UserError>),
    /// Draft vor einem Match fertig
    MatchDraftDone {
        round: usize,
        idx: usize,
        end: Result<DraftEnd, UserError>,
    },
    /// Spiel eines Matches beendet; `winner` = Sitzplatz (None = ohne Sieger, dann entscheidet das Los),
    /// `scores` = gewonnene Teilspiele nach Sitzplatz
    GameEnded {
        game_id: String,
        winner: Option<usize>,
        scores: [u32; 2],
    },
    /// Spiel konnte nicht starten
    GameFailed {
        game_id: String,
    },
    Cancel,
}

struct Player {
    /// KI-Plätze haben negative IDs
    user_id: i64,
    bot: bool,
    name: String,
    avatar: String,
    out: bool,
    left: bool,
    deck: Vec<DraftCard>,
    /// eigenes Deck (ID, Name)
    own_deck: Option<(i64, String)>,
    place: Option<u32>,
    prize: Option<i64>,
}

/// Platz in einem Match: Draft-Deck, eigenes Deck oder KI (bringt ein KI-Deck mit)
#[derive(Debug, Clone)]
pub enum MatchSeat {
    Drafted { user_id: Option<i64>, deck: Vec<DraftCard>, name: String },
    Own { user_id: i64, deck_id: i64 },
    Bot { name: String },
}

impl MatchSeat {
    fn human(&self) -> bool {
        matches!(self, MatchSeat::Own { .. } | MatchSeat::Drafted { user_id: Some(_), .. })
    }
}

pub struct Tournament {
    id: String,
    name: String,
    host: i64,
    s: TournamentSettings,
    status: TournamentStatus,
    players: Vec<Player>,
    bracket: Option<Bracket>,
    next_bot: i64,
    created: Instant,
    opened_at: u64,
    /// wann ein beendetes Turnier aus der Liste verschwindet
    closes_at: Option<Instant>,
    hub: Arc<Hub>,
    tx: mpsc::UnboundedSender<TournamentCmd>,
}

/// Draft-Task abgestürzt (Programmfehler) – das Turnier entscheidet dann wie bei einem Abbruch
fn crashed() -> UserError {
    UserError::new("draft_aborted", "Draft abgebrochen")
}

/// So lange bleibt ein beendetes Turnier in der Lobby sichtbar
const SHOW_FINISHED: Duration = Duration::from_secs(10 * 60);

impl Tournament {
    /// Neues Turnier mit dem Eröffner als erstem Spieler; startet den Task
    pub fn spawn(
        id: String,
        host: (i64, String, String),
        host_deck: Option<(i64, String)>,
        s: TournamentSettings,
        hub: Arc<Hub>,
    ) -> mpsc::UnboundedSender<TournamentCmd> {
        let (tx, rx) = mpsc::unbounded_channel();
        let name = format!("Turnier von {}", host.1);
        let t = Tournament {
            id,
            name,
            host: host.0,
            s,
            status: TournamentStatus::Open,
            players: vec![Player {
                user_id: host.0,
                bot: false,
                name: host.1,
                avatar: host.2,
                out: false,
                left: false,
                deck: Vec::new(),
                own_deck: host_deck,
                place: None,
                prize: None,
            }],
            bracket: None,
            next_bot: 0,
            created: Instant::now(),
            opened_at: std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs()),
            closes_at: None,
            hub,
            tx: tx.clone(),
        };
        // Überwachung: stürzt der Turnier-Task ab, werden die Spieler freigegeben (sonst steckten sie fest)
        let (hub, id) = (t.hub.clone(), t.id.clone());
        let task = tokio::spawn(t.run(rx));
        tokio::spawn(async move {
            if let Err(e) = task.await
                && e.is_panic()
            {
                tracing::error!("Turnier {id}: Task abgestürzt ({e}) – Spieler werden freigegeben");
                hub.tournament_cancel_running(&id);
                hub.tournament_removed(&id);
            }
        });
        tx
    }

    async fn run(mut self, mut rx: mpsc::UnboundedReceiver<TournamentCmd>) {
        tracing::info!("Turnier {} eröffnet", self.id);
        self.publish();
        loop {
            let deadline = match (self.status, self.closes_at) {
                (TournamentStatus::Open, _) => self.created + Duration::from_secs(self.s.lobby_minutes * 60),
                (_, Some(t)) => t,
                _ => Instant::now() + Duration::from_secs(24 * 3600),
            };
            tokio::select! {
                cmd = rx.recv() => match cmd {
                    Some(cmd) => self.handle(cmd),
                    None => break,
                },
                _ = tokio::time::sleep_until(deadline) => {
                    if self.status == TournamentStatus::Open {
                        tracing::info!("Turnier {}: nicht gestartet – verfällt", self.id);
                        self.cancel();
                    }
                    if self.closes_at.is_some_and(|t| t <= Instant::now()) {
                        break;
                    }
                }
            }
        }
        self.hub.tournament_removed(&self.id);
    }

    fn index_of(&self, user_id: i64) -> Option<usize> {
        self.players.iter().position(|p| p.user_id == user_id)
    }

    fn handle(&mut self, cmd: TournamentCmd) {
        match cmd {
            TournamentCmd::Join { user_id, name, avatar, deck } => {
                if self.status != TournamentStatus::Open || self.index_of(user_id).is_some() || self.players.len() >= self.s.max_players {
                    self.hub.send_error(user_id, UserError::new("tournament_full", "Diesem Turnier kannst du gerade nicht beitreten"));
                    self.hub.tournament_released(&self.id, user_id);
                    return;
                }
                self.players.push(Player {
                    user_id,
                    bot: false,
                    name,
                    avatar,
                    out: false,
                    left: false,
                    deck: Vec::new(),
                    own_deck: deck,
                    place: None,
                    prize: None,
                });
                self.publish();
            }
            TournamentCmd::Leave { user_id } => self.leave(user_id),
            TournamentCmd::Start { user_id } => self.start(user_id),
            TournamentCmd::AddBot { user_id } => self.add_bot(user_id),
            TournamentCmd::RemoveBot { user_id, bot_id } => self.remove_bot(user_id, bot_id),
            TournamentCmd::DraftDone(end) => self.draft_done(end),
            TournamentCmd::MatchDraftDone { round, idx, end } => self.match_draft_done(round, idx, end),
            TournamentCmd::GameEnded { game_id, winner, scores } => self.game_ended(&game_id, winner, Some(scores)),
            TournamentCmd::GameFailed { game_id } => self.game_ended(&game_id, None, None),
            TournamentCmd::Cancel => self.cancel(),
        }
    }

    /// User-ID für Hub-Aufrufe; `None` = KI
    fn uid(&self, i: usize) -> Option<i64> {
        let p = &self.players[i];
        (!p.bot).then_some(p.user_id)
    }

    fn humans(&self) -> usize {
        self.players.iter().filter(|p| !p.bot).count()
    }

    fn add_bot(&mut self, user_id: i64) {
        if user_id != self.host || self.status != TournamentStatus::Open || !self.s.allow_bots || self.players.len() >= self.s.max_players {
            return;
        }
        self.next_bot += 1;
        self.players.push(Player {
            user_id: -self.next_bot,
            bot: true,
            name: crate::bot_names::pick(&self.players.iter().map(|p| p.name.as_str()).collect::<Vec<_>>()),
            avatar: String::new(),
            out: false,
            left: false,
            deck: Vec::new(),
            own_deck: None,
            place: None,
            prize: None,
        });
        self.publish();
    }

    fn remove_bot(&mut self, user_id: i64, bot_id: i64) {
        if user_id != self.host || self.status != TournamentStatus::Open {
            return;
        }
        let before = self.players.len();
        self.players.retain(|p| !(p.bot && p.user_id == bot_id));
        if self.players.len() != before {
            self.publish();
        }
    }

    fn leave(&mut self, user_id: i64) {
        let Some(i) = self.index_of(user_id) else { return };
        match self.status {
            TournamentStatus::Open => {
                self.players.remove(i);
                self.hub.tournament_released(&self.id, user_id);
                // nur noch KI: niemand könnte starten
                let Some(next) = self.players.iter().find(|p| !p.bot) else {
                    self.cancel();
                    return;
                };
                if self.host == user_id {
                    self.host = next.user_id;
                    self.name = format!("Turnier von {}", next.name);
                }
            }
            TournamentStatus::Draft | TournamentStatus::Running => {
                // bleibt im Baum; offene Matches verliert er (ein laufendes Spiel gibt der Hub auf)
                self.players[i].left = true;
                self.hub.tournament_released(&self.id, user_id);
                self.hub.tournament_leave_running(user_id);
                if self.status == TournamentStatus::Running {
                    self.start_ready();
                }
            }
            TournamentStatus::Finished | TournamentStatus::Cancelled => self.hub.tournament_released(&self.id, user_id),
        }
        self.publish();
    }

    fn start(&mut self, user_id: i64) {
        if user_id != self.host || self.status != TournamentStatus::Open {
            return;
        }
        let n = self.players.len();
        if !self.s.sizes().contains(&n) {
            let sizes = self.s.sizes().iter().map(|s| s.to_string()).collect::<Vec<_>>().join(", ");
            self.hub
                .send_error(user_id, UserError::new("tournament_size", format!("Start nur mit {sizes} Spielern")).with("sizes", &sizes));
            return;
        }
        tracing::info!("Turnier {} startet mit {n} Spielern", self.id);
        let mut seeding: Vec<usize> = (0..n).collect();
        seeding.shuffle(&mut rand::thread_rng());
        self.bracket = Some(Bracket::new(&seeding));
        if self.s.own_decks() {
            // eigene Decks: kein Draft, sofort los
            self.status = TournamentStatus::Running;
            self.start_ready();
        } else if self.s.draft_once {
            self.status = TournamentStatus::Draft;
            let players: Vec<Option<i64>> = (0..self.players.len()).map(|i| self.uid(i)).collect();
            let names: Vec<String> = self.players.iter().map(|p| p.name.clone()).collect();
            let (hub, tx, id) = (self.hub.clone(), self.tx.clone(), self.id.clone());
            let title = format!("{} – Draft", self.name);
            tokio::spawn(async move {
                let draft = tokio::spawn(async move { hub.run_draft(&format!("{id}-draft"), title, &players, &names, false).await });
                let _ = tx.send(TournamentCmd::DraftDone(draft.await.unwrap_or_else(|_| Err(crashed()))));
            });
        } else {
            self.status = TournamentStatus::Running;
            self.start_ready();
        }
        self.publish();
    }

    fn draft_done(&mut self, end: Result<DraftEnd, UserError>) {
        if self.status != TournamentStatus::Draft {
            return;
        }
        match end {
            Ok(DraftEnd::Done(decks)) => {
                for (p, deck) in self.players.iter_mut().zip(decks) {
                    p.deck = deck;
                }
                self.status = TournamentStatus::Running;
                self.start_ready();
            }
            Ok(other) => {
                tracing::warn!("Turnier {}: Draft endete ohne Decks ({other:?})", self.id);
                self.cancel();
            }
            Err(e) => {
                tracing::warn!("Turnier {}: Draft nicht startbar ({e})", self.id);
                for p in &self.players {
                    self.hub.send_error(p.user_id, e.clone());
                }
                self.cancel();
            }
        }
        self.publish();
    }

    fn best_of(&self, round: usize) -> u32 {
        let b = self.bracket.as_ref().expect("läuft");
        if self.players.len() == 2 {
            self.s.best_of_two
        } else if b.is_final(round) {
            self.s.best_of_final
        } else {
            self.s.best_of_rounds
        }
    }

    /// Alle Matches starten, deren Spieler feststehen; wer das Turnier verlassen hat, verliert kampflos
    fn start_ready(&mut self) {
        loop {
            let Some(b) = &self.bracket else { return };
            let ready = b.ready();
            if ready.is_empty() {
                break;
            }
            let mut progressed = false;
            for (round, idx) in ready {
                let [Some(a), Some(c)] = self.bracket.as_ref().expect("läuft").rounds[round][idx].players else { continue };
                let (left_a, left_c) = (self.players[a].left, self.players[c].left);
                if left_a || left_c {
                    let winner = match (left_a, left_c) {
                        (true, false) => c,
                        (false, true) => a,
                        _ => {
                            if rand::thread_rng().gen_bool(0.5) {
                                a
                            } else {
                                c
                            }
                        }
                    };
                    self.decide(round, idx, winner);
                    progressed = true;
                    continue;
                }
                self.launch(round, idx, a, c);
            }
            if !progressed {
                break;
            }
        }
        self.check_finished();
    }

    fn launch(&mut self, round: usize, idx: usize, a: usize, c: usize) {
        let game_id = format!("{}-{round}-{idx}", self.id);
        let best_of = self.best_of(round);
        let m = &mut self.bracket.as_mut().expect("läuft").rounds[round][idx];
        m.started = true;
        m.game_id = Some(game_id.clone());
        let users = [self.uid(a), self.uid(c)];
        let names = [self.players[a].name.clone(), self.players[c].name.clone()];
        if self.s.own_decks() {
            let seats = [self.own_seat(a), self.own_seat(c)];
            self.play_match(game_id, seats, best_of);
        } else if self.s.draft_once {
            let seats = [self.drafted_seat(a, self.players[a].deck.clone()), self.drafted_seat(c, self.players[c].deck.clone())];
            self.play_match(game_id, seats, best_of);
        } else {
            let (hub, tx) = (self.hub.clone(), self.tx.clone());
            let title = format!("{} – Runde {}", self.name, round + 1);
            tokio::spawn(async move {
                let draft = tokio::spawn(async move { hub.run_draft(&game_id, title, &users, &names, true).await });
                let end = draft.await.unwrap_or_else(|_| Err(crashed()));
                let _ = tx.send(TournamentCmd::MatchDraftDone { round, idx, end });
            });
        }
    }

    fn own_seat(&self, i: usize) -> MatchSeat {
        match (self.uid(i), &self.players[i].own_deck) {
            (Some(user_id), Some((deck_id, _))) => MatchSeat::Own { user_id, deck_id: *deck_id },
            _ => MatchSeat::Bot { name: self.players[i].name.clone() },
        }
    }

    fn drafted_seat(&self, i: usize, deck: Vec<DraftCard>) -> MatchSeat {
        MatchSeat::Drafted { user_id: self.uid(i), deck, name: self.players[i].name.clone() }
    }

    /// Match spielen: mit mindestens einem Menschen als echtes Spiel, KI gegen KI sofort ausgespielt
    /// (Ergebnis nach `bot_match_seconds`, damit man den Baum wachsen sieht)
    fn play_match(&self, game_id: String, seats: [MatchSeat; 2], best_of: u32) {
        if seats.iter().any(MatchSeat::human) {
            self.hub.start_tournament_game(&self.id, game_id, seats, best_of);
            return;
        }
        let deck = |s: &MatchSeat| match s {
            MatchSeat::Drafted { deck, .. } => templates(deck),
            _ => self.hub.bot_templates(),
        };
        let decks = [deck(&seats[0]), deck(&seats[1])];
        let (winner, scores) = match self.hub.tournament_mode(best_of) {
            Ok(mode) => simulate(mode.as_ref(), decks, rand::random()),
            Err(e) => {
                tracing::warn!("Turnier {}: KI-Match nicht spielbar ({e}) – Los", self.id);
                (None, [0, 0])
            }
        };
        let (tx, delay) = (self.tx.clone(), Duration::from_secs(self.s.bot_match_seconds));
        tokio::spawn(async move {
            tokio::time::sleep(delay).await;
            let _ = tx.send(TournamentCmd::GameEnded { game_id, winner, scores });
        });
    }

    fn match_draft_done(&mut self, round: usize, idx: usize, end: Result<DraftEnd, UserError>) {
        let Some(b) = &self.bracket else { return };
        let m = &b.rounds[round][idx];
        let [Some(a), Some(c)] = m.players else { return };
        let game_id = m.game_id.clone().unwrap_or_default();
        match end {
            Ok(DraftEnd::Done(decks)) => {
                let seats = [self.drafted_seat(a, decks[0].clone()), self.drafted_seat(c, decks[1].clone())];
                self.play_match(game_id, seats, self.best_of(round));
            }
            Ok(DraftEnd::Left(u)) => {
                let winner = if self.players[a].user_id == u { c } else { a };
                self.decide(round, idx, winner);
                self.start_ready();
            }
            _ => {
                let winner = if rand::thread_rng().gen_bool(0.5) { a } else { c };
                self.decide(round, idx, winner);
                self.start_ready();
            }
        }
        self.publish();
    }

    fn game_ended(&mut self, game_id: &str, winner: Option<usize>, scores: Option<[u32; 2]>) {
        let Some(b) = &self.bracket else { return };
        let found =
            b.rounds.iter().enumerate().find_map(|(r, round)| {
                round.iter().position(|m| m.game_id.as_deref() == Some(game_id) && m.winner.is_none()).map(|i| (r, i))
            });
        let Some((round, idx)) = found else { return };
        let [Some(a), Some(c)] = b.rounds[round][idx].players else { return };
        // Sitzplatz 0 = erster Spieler des Matches
        let w = match winner {
            Some(0) => a,
            Some(1) => c,
            // ohne Sieger (abgebrochen): Los
            _ => {
                if rand::thread_rng().gen_bool(0.5) {
                    a
                } else {
                    c
                }
            }
        };
        if let Some(b) = self.bracket.as_mut() {
            b.rounds[round][idx].score = scores;
        }
        self.decide(round, idx, w);
        self.start_ready();
        self.publish();
    }

    fn decide(&mut self, round: usize, idx: usize, winner: usize) {
        let b = self.bracket.as_mut().expect("läuft");
        let loser = b.rounds[round][idx].players.iter().flatten().copied().find(|p| *p != winner);
        b.set_winner(round, idx, winner);
        if let Some(l) = loser {
            self.players[l].out = true;
            // ausgeschieden → wieder frei für andere Spiele
            if let Some(u) = self.uid(l) {
                self.hub.tournament_released(&self.id, u);
            }
        }
        tracing::info!("Turnier {}: Runde {} Match {} → {}", self.id, round + 1, idx + 1, self.players[winner].name);
    }

    fn check_finished(&mut self) {
        let Some(b) = &self.bracket else { return };
        if b.champion().is_none() || self.status == TournamentStatus::Finished {
            return;
        }
        let places = b.places();
        let pot = self.s.pot(self.humans());
        for (i, place) in &places {
            self.players[*i].place = Some(*place as u32);
        }
        for (i, amount) in prizes(&places, pot, &self.s) {
            let p = &mut self.players[i];
            if p.bot {
                continue;
            }
            p.prize = Some(amount);
            self.hub.tournament_prize(p.user_id, amount, &format!("Turnierpreis: Platz {}", p.place.unwrap_or(0)));
        }
        self.status = TournamentStatus::Finished;
        self.closes_at = Some(Instant::now() + SHOW_FINISHED);
        for p in &self.players {
            self.hub.tournament_released(&self.id, p.user_id);
        }
        tracing::info!("Turnier {} beendet: Sieger {}", self.id, self.players[places[0].0].name);
        if let Err(e) = self.hub.results.insert_tournament(&self.view()) {
            tracing::warn!("Turnier {} nicht im Verlauf gespeichert: {e}", self.id);
        }
    }

    fn cancel(&mut self) {
        if matches!(self.status, TournamentStatus::Finished | TournamentStatus::Cancelled) {
            return;
        }
        self.status = TournamentStatus::Cancelled;
        self.closes_at = Some(Instant::now() + Duration::from_secs(60));
        for p in &self.players {
            self.hub.tournament_released(&self.id, p.user_id);
        }
        self.hub.tournament_cancel_running(&self.id);
        self.publish();
    }

    fn view(&self) -> TournamentView {
        let rounds = match &self.bracket {
            None => Vec::new(),
            Some(b) => b
                .rounds
                .iter()
                .enumerate()
                .map(|(r, round)| {
                    round
                        .iter()
                        .map(|m| MatchView {
                            players: m.players.map(|p| p.map(|x| x as u32)),
                            winner: m.winner.map(|x| x as u32),
                            score: m.score,
                            game_id: m.game_id.clone().filter(|_| m.winner.is_none()),
                            best_of: self.best_of(r),
                            live: m.started && m.winner.is_none(),
                        })
                        .collect()
                })
                .collect(),
        };
        TournamentView {
            id: self.id.clone(),
            name: self.name.clone(),
            host: self.players.iter().find(|p| p.user_id == self.host).map(|p| p.name.clone()).unwrap_or_default(),
            host_id: self.host,
            status: self.status,
            players: self
                .players
                .iter()
                .map(|p| TournamentPlayer {
                    user_id: p.user_id,
                    name: p.name.clone(),
                    avatar: p.avatar.clone(),
                    bot: p.bot,
                    deck: p.own_deck.as_ref().map(|(_, n)| n.clone()),
                    out: p.out,
                    left: p.left,
                    place: p.place,
                    prize: p.prize,
                })
                .collect(),
            max_players: self.s.max_players as u32,
            sizes: self.s.sizes().into_iter().map(|s| s as u32).collect(),
            draft_once: self.s.draft_once,
            rules: self.s.rules.clone(),
            own_decks: self.s.own_decks(),
            rounds,
            pot: self.s.pot(self.humans()),
            best_of_two: self.s.best_of_two,
            best_of_rounds: self.s.best_of_rounds,
            best_of_final: self.s.best_of_final,
            opened_at: self.opened_at,
        }
    }

    fn publish(&self) {
        self.hub.publish_tournament(self.view());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settings_round_to_power_of_two_and_odd_best_of() {
        let s = TournamentSettings::from_settings(&serde_json::json!({ "max_players": 12, "best_of_final": 4 }));
        assert_eq!(s.max_players, 8);
        assert_eq!(s.sizes(), [2, 4, 8]);
        assert_eq!(s.best_of_final, 3);
        assert_eq!(TournamentSettings::from_settings(&Value::Null), TournamentSettings::default());
        assert_eq!(TournamentSettings::from_settings(&serde_json::json!({ "max_players": 2 })).sizes(), [2]);
    }

    #[test]
    fn bracket_of_eight_advances_to_final() {
        let mut b = Bracket::new(&[0, 1, 2, 3, 4, 5, 6, 7]);
        assert_eq!(b.rounds.iter().map(Vec::len).collect::<Vec<_>>(), [4, 2, 1]);
        assert_eq!(b.ready().len(), 4);
        for (i, w) in [0, 3, 4, 7].into_iter().enumerate() {
            b.set_winner(0, i, w);
        }
        assert_eq!(b.rounds[1][0].players, [Some(0), Some(3)]);
        assert_eq!(b.ready(), [(1, 0), (1, 1)]);
        b.set_winner(1, 0, 3);
        assert_eq!(b.ready(), [(1, 1)], "Finale erst, wenn beide Halbfinale vorbei sind");
        b.set_winner(1, 1, 4);
        assert!(b.is_final(2));
        b.set_winner(2, 0, 4);
        assert_eq!(b.champion(), Some(4));
        let places = b.places();
        assert_eq!(places[0], (4, 1));
        assert_eq!(places[1], (3, 2));
        let thirds: Vec<usize> = places.iter().filter(|(_, p)| *p == 3).map(|(i, _)| *i).collect();
        assert_eq!(thirds, [0, 7]);
        assert_eq!(places.iter().filter(|(_, p)| *p == 5).count(), 4);
    }

    #[test]
    fn bot_series_is_played_to_the_end() {
        use crate::engine::testutil::deck;
        let reg = crate::modes::Registry::from_config(&std::collections::BTreeMap::new()).unwrap();
        for (rules, seed) in RULES.iter().flat_map(|r| (0..8).map(move |s| (*r, s))) {
            let inner = reg.get(rules).unwrap();
            let mode = crate::modes::series::series_mode(inner, None, 3);
            let (winner, scores) = simulate(mode.as_ref(), [deck(8, 1), deck(8, 2)], seed);
            let w = winner.expect("Serie hat immer einen Sieger");
            assert_eq!(scores[w], 2, "Best of 3: Sieger hat 2 Spiele");
            assert!(scores[1 - w] <= 1);
        }
    }

    #[test]
    fn prizes_grow_with_players_and_split_semis() {
        let s = TournamentSettings::default();
        assert!(s.pot(8) > s.pot(4));
        // 4 Spieler: Topf 150 → 75 / 37 / je 18
        let mut b = Bracket::new(&[0, 1, 2, 3]);
        b.set_winner(0, 0, 0);
        b.set_winner(0, 1, 2);
        b.set_winner(1, 0, 2);
        let p = prizes(&b.places(), s.pot(4), &s);
        assert_eq!(p, [(2, 75), (0, 37), (1, 18), (3, 18)]);
        // 2 Spieler: kein Platz 3 → Sieger und Finalist teilen den ganzen Topf im Verhältnis 50:25
        let mut b = Bracket::new(&[0, 1]);
        b.set_winner(0, 0, 1);
        assert_eq!(prizes(&b.places(), 100, &s), [(1, 66), (0, 33)]);
    }
}
