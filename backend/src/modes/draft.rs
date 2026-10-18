//! Draft: Classic-Regeln mit gedrafteten Decks, als Serie „Best of N“ in einem Spiel (PLAN.md Abschnitt 6).
//!
//! Nach jedem Teilspiel beginnt sofort das nächste (wieder mit Starthand); anfangen darf, wer das
//! vorige verloren hat. Endet ein Teilspiel unentschieden, entscheidet ein **Stechen**: beide wählen
//! geheim eine Karte aus ihrem Deck, dann wird eine Eigenschaft zufällig gezogen – niemand wählt sie,
//! also hat der Angreifer keinen Vorteil. Gleichstand → nächstes Stechen mit den übrigen Karten.
//!
//! Die Decks kommen aus dem Draft (`crate::draft`), nicht aus der Deck-DB.

use std::sync::Arc;

use rand::rngs::StdRng;
use rand::seq::SliceRandom;
use rand::{Rng, SeedableRng};
use serde::{Deserialize, Serialize};
use serde_json::json;

use super::classic::{ClassicConfig, ClassicGame};
use crate::engine::table::{Table, compare};
use crate::engine::{
    Action, AllowedAction, Card, CardId, CardTemplate, EndReason, Event, Game, GameMode, GameView, ModeInfo, Outcome, Phase, PlayerView,
    RoundRecord, RuleError, Seat, SetupError, Viewer,
};

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields, default)]
pub struct DraftConfig {
    /// Punkte zum Sieg eines Teilspiels (bei 8 Karten endet „bis 5“ meist durch leere Hände)
    pub max_score: u32,
    pub hand_size: usize,
    pub second_player_extra_cards: usize,
    /// Teilspiele einer Serie (ungerade); gilt für 1 gegen 1 aus der Lobby
    pub best_of: u32,
}

impl Default for DraftConfig {
    fn default() -> Self {
        Self { max_score: 3, hand_size: 3, second_player_extra_cards: 1, best_of: 3 }
    }
}

impl DraftConfig {
    fn classic(&self) -> ClassicConfig {
        ClassicConfig { max_score: self.max_score, hand_size: self.hand_size, second_player_extra_cards: self.second_player_extra_cards }
    }
}

pub fn build(cfg: &serde_json::Value) -> Result<Arc<dyn GameMode>, SetupError> {
    let cfg: DraftConfig = serde_json::from_value(cfg.clone()).map_err(|e| SetupError::InvalidConfig(format!("draft: {e}")))?;
    if cfg.max_score == 0 || cfg.hand_size == 0 {
        return Err(SetupError::InvalidConfig("draft: max_score und hand_size müssen > 0 sein".into()));
    }
    if cfg.best_of == 0 || cfg.best_of.is_multiple_of(2) {
        return Err(SetupError::InvalidConfig("draft: best_of muss ungerade sein (1, 3, 5 …)".into()));
    }
    Ok(Arc::new(Draft { cfg }))
}

pub struct Draft {
    cfg: DraftConfig,
}

/// Draft-Modus mit eigenem „Best of“ (Turnier: KO-Runden und Finale)
pub fn with_best_of(mut cfg: DraftConfig, best_of: u32) -> Arc<dyn GameMode> {
    cfg.best_of = best_of.max(1);
    Arc::new(Draft { cfg })
}

impl Draft {
    pub fn config(&self) -> &DraftConfig {
        &self.cfg
    }
}

impl GameMode for Draft {
    fn info(&self) -> ModeInfo {
        ModeInfo {
            id: "draft",
            name: "Draft",
            description: "Deck aus je drei gleich starken Karten zusammenstellen, dann Classic – wer zuerst die Serie gewinnt.",
        }
    }

    fn create(&self, decks: [Vec<CardTemplate>; 2], seed: u64) -> Result<Box<dyn Game>, SetupError> {
        Ok(Box::new(DraftGame::new(self.cfg.clone(), decks, self.cfg.best_of, seed)?))
    }
}

/// Stechen nach einem unentschiedenen Teilspiel
struct Duel {
    hands: [Vec<Card>; 2],
    picks: [Option<Card>; 2],
}

enum Stage {
    Play(Box<ClassicGame>),
    Duel(Duel),
}

pub struct DraftGame {
    cfg: DraftConfig,
    decks: [Vec<CardTemplate>; 2],
    best_of: u32,
    rng: StdRng,
    wins: [u32; 2],
    /// Gewinner der bisherigen Teilspiele
    results: Vec<Seat>,
    /// Zusammenfassung je Teilspiel (Zwischenbildschirm im Client)
    games: Vec<serde_json::Value>,
    /// Punkte des laufenden bzw. zuletzt beendeten Teilspiels (bleiben fürs Stechen stehen)
    points: [u32; 2],
    /// Protokoll-Länge zu Beginn des laufenden Teilspiels
    game_start: usize,
    stage: Stage,
    /// Protokoll aller Teilspiele (Runden laufen durch)
    past_log: Vec<RoundRecord>,
    log: Vec<RoundRecord>,
    outcome: Option<Outcome>,
}

impl DraftGame {
    pub fn new(cfg: DraftConfig, decks: [Vec<CardTemplate>; 2], best_of: u32, seed: u64) -> Result<Self, SetupError> {
        let best_of = best_of.max(1);
        let mut rng = StdRng::seed_from_u64(seed);
        let starter = if rng.gen_bool(0.5) { Seat::One } else { Seat::Two };
        let first = Self::new_classic(&cfg, &decks, starter, rng.r#gen(), 1)?;
        Ok(Self {
            cfg,
            decks,
            best_of,
            rng,
            wins: [0, 0],
            results: Vec::new(),
            games: Vec::new(),
            points: [0, 0],
            game_start: 0,
            stage: Stage::Play(Box::new(first)),
            past_log: Vec::new(),
            log: Vec::new(),
            outcome: None,
        })
    }

    fn new_classic(
        cfg: &DraftConfig,
        decks: &[Vec<CardTemplate>; 2],
        starter: Seat,
        seed: u64,
        round: u32,
    ) -> Result<ClassicGame, SetupError> {
        let mut t = Table::new(decks.clone(), seed, Phase::Mulligan)?;
        t.turn = starter;
        t.round = round;
        for seat in Seat::BOTH {
            t.draw(seat, cfg.hand_size);
        }
        t.draw(starter.other(), cfg.second_player_extra_cards);
        Ok(ClassicGame::new(cfg.classic(), t))
    }

    fn needed(&self) -> u32 {
        self.best_of / 2 + 1
    }

    fn next_round(&self) -> u32 {
        self.log.last().map_or(1, |r| r.round + 1)
    }

    /// Protokoll = abgeschlossene Teilspiele + laufendes
    fn sync_log(&mut self) {
        self.log = self.past_log.clone();
        if let Stage::Play(g) = &self.stage {
            self.log.extend(g.t.log.iter().cloned());
        }
    }

    /// Teilspiel entschieden → Serie zu Ende oder nächstes Teilspiel (Verlierer beginnt)
    fn game_won(&mut self, winner: Seat, events: &mut Vec<Event>) {
        self.wins[winner.index()] += 1;
        self.results.push(winner);
        self.games.push(json!({
            "winner": winner,
            "points": self.points,
            "rounds": self.log.len() - self.game_start,
            "duel": matches!(self.stage, Stage::Duel(_)),
        }));
        self.past_log = self.log.clone();
        self.game_start = self.log.len();
        self.points = [0, 0];
        if self.wins[winner.index()] >= self.needed() {
            self.outcome = Some(Outcome::win(winner, EndReason::ScoreReached));
            events.push(Event::GameOver { outcome: Outcome::win(winner, EndReason::ScoreReached) });
            return;
        }
        let round = self.next_round();
        let seed = self.rng.r#gen();
        match Self::new_classic(&self.cfg, &self.decks, winner.other(), seed, round) {
            Ok(g) => self.stage = Stage::Play(Box::new(g)),
            Err(e) => {
                tracing::error!("Draft: nächstes Teilspiel nicht startbar ({e}) – Serie endet");
                let o = Outcome::draw(EndReason::Aborted);
                self.outcome = Some(o);
                events.push(Event::GameOver { outcome: o });
            }
        }
    }

    /// Stechen: jeder bekommt sein ganzes Deck (neue Karten-IDs)
    fn start_duel(&mut self) {
        self.past_log = self.log.clone();
        let mut used = std::collections::HashSet::new();
        let mut hand = |deck: &[CardTemplate], rng: &mut StdRng| -> Vec<Card> {
            deck.iter()
                .cloned()
                .map(|t| {
                    let id = loop {
                        let id = CardId(rng.r#gen());
                        if used.insert(id) {
                            break id;
                        }
                    };
                    t.into_card(id)
                })
                .collect()
        };
        let a = hand(&self.decks[0], &mut self.rng);
        let b = hand(&self.decks[1], &mut self.rng);
        self.stage = Stage::Duel(Duel { hands: [a, b], picks: [None, None] });
    }

    fn duel_pick(&mut self, seat: Seat, card_id: CardId) -> Result<Vec<Event>, RuleError> {
        let Stage::Duel(d) = &mut self.stage else { return Err(RuleError::ActionNotAllowed) };
        if d.picks[seat.index()].is_some() {
            return Err(RuleError::ActionNotAllowed);
        }
        let pos = d.hands[seat.index()].iter().position(|c| c.id == card_id).ok_or(RuleError::CardNotInHand)?;
        let card = d.hands[seat.index()].remove(pos);
        d.picks[seat.index()] = Some(card);
        if d.picks.iter().any(Option::is_none) {
            return Ok(Vec::new());
        }

        // Beide gewählt: Eigenschaft auslosen
        let [Some(a), Some(b)] = std::mem::take(&mut d.picks) else { unreachable!("beide gewählt") };
        let empty = d.hands.iter().any(Vec::is_empty);
        let names: Vec<String> = a.stats.iter().map(|s| s.name.clone()).filter(|n| b.has_stat(n)).collect();
        let stat = names.choose(&mut self.rng).cloned().unwrap_or_default();
        let values = [a.stat(&stat).unwrap_or(0), b.stat(&stat).unwrap_or(0)];
        let winner = compare(values);
        let round = self.next_round();
        let record = RoundRecord {
            round,
            attacker: Seat::One,
            stat: stat.clone(),
            base_card_ids: [a.base_card_id, b.base_card_id],
            values,
            winner,
            blocked: false,
        };
        self.log.push(record);
        let mut events = vec![Event::Battle { attacker: Seat::One, stat, cards: [a, b], values, winner, blocked: false }];
        match winner {
            Some(w) => self.game_won(w, &mut events),
            // Gleichstand und keine Karten mehr (fast unmöglich): Los
            None if empty => {
                let w = if self.rng.gen_bool(0.5) { Seat::One } else { Seat::Two };
                self.game_won(w, &mut events);
            }
            None => self.past_log = self.log.clone(),
        }
        Ok(events)
    }

    fn play(&mut self, seat: Seat, action: Action) -> Result<Vec<Event>, RuleError> {
        let Stage::Play(g) = &mut self.stage else { unreachable!("nur im Spiel") };
        let mut events = g.apply(seat, action)?;
        let ended = g.t.outcome;
        self.points = g.t.scores();
        // Teilspiel-Ende ist nicht das Ende der Serie
        events.retain(|e| !matches!(e, Event::GameOver { .. }));
        self.sync_log();
        match ended {
            Some(Outcome { winner: Some(w), .. }) => self.game_won(w, &mut events),
            Some(_) => self.start_duel(),
            None => {}
        }
        Ok(events)
    }

    fn series(&self) -> serde_json::Value {
        json!({
            "best_of": self.best_of,
            "needed": self.needed(),
            "wins": self.wins,
            "game": self.results.len() + 1,
            "results": self.results,
            "games": self.games,
            "duel": matches!(self.stage, Stage::Duel(_)),
        })
    }

    fn duel_view(&self, d: &Duel, viewer: Viewer) -> GameView {
        let player = |seat: Seat| PlayerView {
            hand: viewer.may_see_hand_of(seat).then(|| d.hands[seat.index()].clone()),
            hand_count: d.hands[seat.index()].len(),
            deck_count: 0,
            score: 0,
            // gewählte Karte bleibt verdeckt, bis beide gewählt haben
            played: None,
            done: d.picks[seat.index()].is_some(),
        };
        let allowed = match viewer {
            Viewer::Player(s) if self.outcome.is_none() && d.picks[s.index()].is_none() => {
                vec![AllowedAction::Defend { card_ids: d.hands[s.index()].iter().map(|c| c.id).collect(), abilities: vec![] }]
            }
            _ => Vec::new(),
        };
        GameView {
            mode: "draft".into(),
            phase: if self.outcome.is_some() { Phase::Finished } else { Phase::Duel },
            round: self.next_round(),
            turn: Seat::One,
            you: match viewer {
                Viewer::Player(s) => Some(s),
                Viewer::Spectator => None,
            },
            players: [player(Seat::One), player(Seat::Two)],
            stat: None,
            allowed,
            log: self.log.clone(),
            outcome: self.outcome,
            extra: json!({ "max_score": self.cfg.max_score, "series": self.series() }),
        }
    }
}

impl Game for DraftGame {
    fn apply(&mut self, seat: Seat, action: Action) -> Result<Vec<Event>, RuleError> {
        if self.outcome.is_some() {
            return Err(RuleError::GameOver);
        }
        match (&self.stage, action) {
            (Stage::Duel(_), Action::Defend { card_id, ability: None }) => self.duel_pick(seat, card_id),
            (Stage::Duel(_), _) => Err(RuleError::ActionNotAllowed),
            (Stage::Play(_), action) => self.play(seat, action),
        }
    }

    fn view(&self, viewer: Viewer) -> GameView {
        match &self.stage {
            Stage::Duel(d) => self.duel_view(d, viewer),
            Stage::Play(g) => {
                let mut v = g.view(viewer);
                v.mode = "draft".into();
                v.log = self.log.clone();
                v.extra = json!({ "max_score": self.cfg.max_score, "series": self.series() });
                if self.outcome.is_some() {
                    v.outcome = self.outcome;
                    v.phase = Phase::Finished;
                    v.allowed = Vec::new();
                }
                v
            }
        }
    }

    fn outcome(&self) -> Option<Outcome> {
        self.outcome
    }

    fn finish(&mut self, outcome: Outcome) -> Vec<Event> {
        if self.outcome.is_some() {
            return Vec::new();
        }
        // Von außen entschieden (Aufgabe, Trennung, Admin): Sieger bekommt die fehlenden Spiele,
        // damit der Stand zum Ergebnis passt (Best of 1 → 1:0, Best of 3 → 2:x)
        if let Some(w) = outcome.winner {
            self.wins[w.index()] = self.wins[w.index()].max(self.needed());
        }
        self.outcome = Some(outcome);
        vec![Event::GameOver { outcome }]
    }

    /// Gewonnene Teilspiele
    fn scores(&self) -> [u32; 2] {
        self.wins
    }

    fn log(&self) -> &[RoundRecord] {
        &self.log
    }

    fn peek_deck(&self, seat: Seat, n: usize) -> Vec<Card> {
        match &self.stage {
            Stage::Play(g) => g.peek_deck(seat, n),
            Stage::Duel(_) => Vec::new(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::testutil::{card, deck, stat_name};

    fn same_deck(value: u32) -> Vec<CardTemplate> {
        (0..8).map(|i| card(100 + i, value)).collect()
    }

    /// Spielt ein Teilspiel: Starthand behalten, jeweils erste Karte, erste Eigenschaft
    fn play_game(g: &mut DraftGame) {
        let games = g.results.len();
        for s in Seat::BOTH {
            if matches!(g.view(Viewer::Player(s)).allowed.as_slice(), [AllowedAction::Mulligan { .. }]) {
                g.apply(s, Action::Mulligan { card_ids: vec![] }).unwrap();
            }
        }
        while g.results.len() == games && g.outcome.is_none() && matches!(g.stage, Stage::Play(_)) {
            let v = g.view(Viewer::Spectator);
            let att = v.turn;
            let card_id = v.players[att.index()].hand.as_ref().unwrap()[0].id;
            g.apply(att, Action::Attack { card_id, stat: stat_name(0), ability: None }).unwrap();
            let d = g.view(Viewer::Spectator).players[att.other().index()].hand.as_ref().unwrap()[0].id;
            g.apply(att.other(), Action::Defend { card_id: d, ability: None }).unwrap();
        }
    }

    #[test]
    fn best_of_three_needs_two_wins_and_loser_starts_next() {
        // Sitz 1 hat überall 90, Sitz 2 überall 10 → Sitz 1 gewinnt jedes Teilspiel
        let mut g = DraftGame::new(DraftConfig::default(), [same_deck(90), same_deck(10)], 3, 1).unwrap();
        play_game(&mut g);
        assert_eq!(g.wins, [1, 0]);
        assert!(g.outcome.is_none(), "eine Serie ist nach einem Sieg nicht vorbei");
        let v = g.view(Viewer::Spectator);
        assert_eq!(v.phase, Phase::Mulligan, "nächstes Teilspiel beginnt mit der Starthand");
        assert_eq!(v.turn, Seat::Two, "Verlierer beginnt");
        assert_eq!(v.extra["series"]["game"], 2);
        let first = &v.extra["series"]["games"][0];
        assert_eq!(first["winner"], 0);
        assert_eq!(first["points"][0], 3, "Sieger hat die Punkte zum Sieg");
        assert_eq!(first["duel"], false);
        assert!(first["rounds"].as_u64().unwrap() >= 3);
        assert!(v.outcome.is_none());
        play_game(&mut g);
        assert_eq!(g.outcome, Some(Outcome::win(Seat::One, EndReason::ScoreReached)));
        assert_eq!(g.scores(), [2, 0]);
        assert!(g.log().len() >= 6, "Protokoll umfasst beide Teilspiele");
    }

    #[test]
    fn drawn_game_goes_to_duel_with_random_stat() {
        // überall gleiche Werte → jede Runde unentschieden → 0:0 → Stechen (bis die Karten aus sind: Los)
        let decks = [same_deck(50), same_deck(50)];
        let mut g = DraftGame::new(DraftConfig { max_score: 99, ..Default::default() }, decks, 1, 7).unwrap();
        play_game(&mut g);
        assert!(matches!(g.stage, Stage::Duel(_)));
        let v1 = g.view(Viewer::Player(Seat::One));
        assert_eq!(v1.phase, Phase::Duel);
        assert_eq!(v1.players[0].hand.as_ref().unwrap().len(), 8, "ganzes Deck zur Wahl");
        assert!(v1.players[1].hand.is_none(), "Gegnerkarten verdeckt");
        let a = v1.players[0].hand.as_ref().unwrap()[0].id;
        assert!(g.apply(Seat::One, Action::Defend { card_id: a, ability: None }).unwrap().is_empty(), "Wahl bleibt geheim");
        assert!(g.view(Viewer::Player(Seat::Two)).players[0].played.is_none());
        assert!(g.view(Viewer::Player(Seat::One)).allowed.is_empty(), "nur einmal wählen");
        // Sitz 2 wählt dieselbe Karte (gleiche Werte) → Gleichstand → nächstes Stechen, bis jemand gewinnt
        let mut rounds = 0;
        let mut first = true;
        while g.outcome.is_none() {
            rounds += 1;
            assert!(rounds < 20);
            if !first {
                let id = g.view(Viewer::Player(Seat::One)).players[0].hand.as_ref().unwrap()[0].id;
                g.apply(Seat::One, Action::Defend { card_id: id, ability: None }).unwrap();
            }
            first = false;
            let hand = g.view(Viewer::Player(Seat::Two)).players[1].hand.clone().unwrap();
            let id = hand.last().unwrap().id;
            let ev = g.apply(Seat::Two, Action::Defend { card_id: id, ability: None }).unwrap();
            assert!(matches!(ev[0], Event::Battle { .. }));
        }
        assert!(g.outcome.unwrap().winner.is_some(), "Stechen entscheidet immer");
        let summary = &g.series()["games"][0];
        assert_eq!(summary["duel"], true);
        assert_eq!(summary["points"], json!([0, 0]), "Punktestand vor dem Stechen");
    }

    #[test]
    fn forfeit_ends_series() {
        let mut g = DraftGame::new(DraftConfig::default(), [deck(8, 1), deck(8, 2)], 3, 3).unwrap();
        let ev = g.finish(Outcome::win(Seat::Two, EndReason::Forfeit));
        assert_eq!(ev.len(), 1);
        assert_eq!(g.scores(), [0, 2], "Sieger bekommt die fehlenden Spiele");
        let mut aborted = DraftGame::new(DraftConfig::default(), [deck(8, 1), deck(8, 2)], 1, 3).unwrap();
        aborted.finish(Outcome::draw(EndReason::Aborted));
        assert_eq!(aborted.scores(), [0, 0], "ohne Sieger bleibt der Stand");
        assert_eq!(g.view(Viewer::Player(Seat::One)).phase, Phase::Finished);
        assert!(g.view(Viewer::Player(Seat::One)).allowed.is_empty());
    }

    #[test]
    fn config_rejects_even_best_of() {
        assert!(build(&json!({ "best_of": 2 })).is_err());
        assert!(build(&json!({ "best_of": 5, "max_score": 3 })).is_ok());
    }
}
