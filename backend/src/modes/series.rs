//! Serie „Best of N“ um einen beliebigen Modus, als ein Spiel (Draft, Turniere).
//!
//! Nach jedem Teilspiel beginnt sofort das nächste (wieder mit Starthand); anfangen darf, wer das
//! vorige verloren hat. Endet ein Teilspiel unentschieden, entscheidet ein **Stechen**: beide wählen
//! geheim eine Karte aus ihrem Deck, dann wird eine Eigenschaft zufällig gezogen – niemand wählt sie,
//! also hat der Angreifer keinen Vorteil. Gleichstand → nächstes Stechen mit den übrigen Karten.
//!
//! Die Ansicht ist die des laufenden Teilspiels (z.B. Adventure mit Energie und Fähigkeiten), ergänzt um
//! `extra.series`; Runden zählen über alle Teilspiele weiter.

use std::sync::Arc;

use rand::rngs::StdRng;
use rand::seq::SliceRandom;
use rand::{Rng, SeedableRng};
use serde_json::json;

use crate::engine::table::compare;
use crate::engine::{
    Action, AllowedAction, Card, CardId, CardTemplate, EndReason, Event, Game, GameMode, GameView, ModeInfo, Outcome, Phase, PlayerView,
    RoundRecord, RuleError, Seat, SetupError, Viewer,
};

/// Modus, der jedes Spiel als Serie des inneren Modus anlegt
pub struct SeriesMode {
    inner: Arc<dyn GameMode>,
    /// Modus-Kennung in der Ansicht (z.B. „draft“); `None` = die des inneren Modus
    view_mode: Option<&'static str>,
    best_of: u32,
}

/// Serie „Best of `best_of`“ um `inner`
pub fn series_mode(inner: Arc<dyn GameMode>, view_mode: Option<&'static str>, best_of: u32) -> Arc<dyn GameMode> {
    Arc::new(SeriesMode { inner, view_mode, best_of: best_of.max(1) })
}

impl GameMode for SeriesMode {
    fn info(&self) -> ModeInfo {
        self.inner.info()
    }

    fn create(&self, decks: [Vec<CardTemplate>; 2], seed: u64) -> Result<Box<dyn Game>, SetupError> {
        Ok(Box::new(Series::new(self.inner.clone(), self.view_mode, decks, self.best_of, seed)?))
    }
}

/// Stechen nach einem unentschiedenen Teilspiel
struct Duel {
    hands: [Vec<Card>; 2],
    picks: [Option<Card>; 2],
}

enum Stage {
    Play(Box<dyn Game>),
    Duel(Duel),
}

pub struct Series {
    inner: Arc<dyn GameMode>,
    view_mode: Option<&'static str>,
    decks: [Vec<CardTemplate>; 2],
    best_of: u32,
    rng: StdRng,
    wins: [u32; 2],
    /// Wer das laufende Teilspiel begonnen hat; im nächsten beginnt der andere
    starter: Seat,
    /// Gewinner der bisherigen Teilspiele
    results: Vec<Seat>,
    /// Zusammenfassung je Teilspiel (Zwischenbildschirm im Client)
    games: Vec<serde_json::Value>,
    /// Punkte des laufenden bzw. zuletzt beendeten Teilspiels (bleiben fürs Stechen stehen)
    points: [u32; 2],
    /// Protokoll-Länge zu Beginn des laufenden Teilspiels
    game_start: usize,
    stage: Stage,
    /// Protokoll aller abgeschlossenen Teilspiele (Runden laufen durch)
    past_log: Vec<RoundRecord>,
    log: Vec<RoundRecord>,
    /// Zusatzinfos des zuletzt laufenden Teilspiels (für die Ansicht im Stechen)
    last_extra: serde_json::Value,
    outcome: Option<Outcome>,
}

impl Series {
    pub fn new(
        inner: Arc<dyn GameMode>,
        view_mode: Option<&'static str>,
        decks: [Vec<CardTemplate>; 2],
        best_of: u32,
        seed: u64,
    ) -> Result<Self, SetupError> {
        let mut rng = StdRng::seed_from_u64(seed);
        let starter = if rng.gen_bool(0.5) { Seat::One } else { Seat::Two };
        let first = inner.create_starting(decks.clone(), rng.r#gen(), Some(starter))?;
        Ok(Self {
            inner,
            view_mode,
            decks,
            best_of: best_of.max(1),
            rng,
            wins: [0, 0],
            starter,
            results: Vec::new(),
            games: Vec::new(),
            points: [0, 0],
            game_start: 0,
            stage: Stage::Play(first),
            past_log: Vec::new(),
            log: Vec::new(),
            last_extra: json!({}),
            outcome: None,
        })
    }

    fn needed(&self) -> u32 {
        self.best_of / 2 + 1
    }

    fn next_round(&self) -> u32 {
        self.log.last().map_or(1, |r| r.round + 1)
    }

    /// Runden vor dem laufenden Teilspiel (Teilspiele zählen selbst ab 1)
    fn offset(&self) -> u32 {
        self.past_log.last().map_or(0, |r| r.round)
    }

    /// Protokoll = abgeschlossene Teilspiele + laufendes (Runden fortlaufend)
    fn sync_log(&mut self) {
        let offset = self.offset();
        self.log = self.past_log.clone();
        if let Stage::Play(g) = &self.stage {
            self.log.extend(g.log().iter().cloned().map(|mut r| {
                r.round += offset;
                r
            }));
        }
    }

    /// Teilspiel entschieden → Serie zu Ende oder nächstes Teilspiel (Beginner wechselt)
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
        let seed = self.rng.r#gen();
        self.starter = self.starter.other();
        match self.inner.create_starting(self.decks.clone(), seed, Some(self.starter)) {
            Ok(g) => self.stage = Stage::Play(g),
            Err(e) => {
                tracing::error!("Serie: nächstes Teilspiel nicht startbar ({e}) – Serie endet");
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
        self.log.push(RoundRecord {
            round,
            attacker: Seat::One,
            stat: stat.clone(),
            base_card_ids: [a.base_card_id, b.base_card_id],
            values,
            winner,
            blocked: false,
        });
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
        let ended = g.outcome();
        self.points = g.scores();
        self.last_extra = g.view(Viewer::Spectator).extra;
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

    pub fn series(&self) -> serde_json::Value {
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

    /// Zusatzinfos des Teilspiels plus Stand der Serie
    fn extra(&self, sub: serde_json::Value) -> serde_json::Value {
        let mut extra = match sub {
            serde_json::Value::Object(_) => sub,
            _ => json!({}),
        };
        extra["series"] = self.series();
        extra
    }

    fn mode_id(&self) -> String {
        self.view_mode.map_or_else(|| self.inner.info().id.to_string(), str::to_string)
    }

    fn duel_view(&self, d: &Duel, viewer: Viewer) -> GameView {
        let player = |seat: Seat| PlayerView {
            hand: viewer.may_see_hand_of(seat).then(|| d.hands[seat.index()].clone()),
            hand_count: d.hands[seat.index()].len(),
            deck_count: 0,
            score: self.points[seat.index()],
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
        // Stechen ohne Energie/Fähigkeiten: nur Grundinfos des Teilspiels übernehmen
        let mut sub = json!({});
        if let Some(m) = self.last_extra.get("max_score") {
            sub["max_score"] = m.clone();
        }
        GameView {
            mode: self.mode_id(),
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
            extra: self.extra(sub),
        }
    }
}

impl Game for Series {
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
                v.mode = self.mode_id();
                v.round += self.offset();
                v.log = self.log.clone();
                v.extra = self.extra(v.extra);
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

    fn force_tiebreak(&mut self) -> bool {
        if self.outcome.is_some() || !matches!(self.stage, Stage::Play(_)) {
            return false;
        }
        self.sync_log();
        self.start_duel();
        true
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
    use crate::engine::testutil::{card, deck, random_action, stat_name};

    fn classic(max_score: u32) -> Arc<dyn GameMode> {
        super::super::classic::build(&json!({ "max_score": max_score })).unwrap()
    }

    fn same_deck(value: u32) -> Vec<CardTemplate> {
        (0..8).map(|i| card(100 + i, value)).collect()
    }

    /// Spielt ein Teilspiel: Starthand behalten, jeweils erste Karte, erste Eigenschaft
    fn play_game(g: &mut Series) {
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
    fn best_of_three_needs_two_wins_and_starter_alternates() {
        // Sitz 1 hat überall 90, Sitz 2 überall 10 → Sitz 1 gewinnt jedes Teilspiel
        let mut g = Series::new(classic(3), Some("draft"), [same_deck(90), same_deck(10)], 3, 1).unwrap();
        let starter = g.starter;
        play_game(&mut g);
        assert_eq!(g.wins, [1, 0]);
        assert!(g.outcome.is_none(), "eine Serie ist nach einem Sieg nicht vorbei");
        let v = g.view(Viewer::Spectator);
        assert_eq!(v.mode, "draft");
        assert_eq!(v.phase, Phase::Mulligan, "nächstes Teilspiel beginnt mit der Starthand");
        assert_eq!(v.turn, starter.other(), "Beginner wechselt");
        assert_eq!(v.extra["series"]["game"], 2);
        assert_eq!(v.extra["max_score"], 3, "Zusatzinfos des Teilspiels bleiben");
        let first = &v.extra["series"]["games"][0];
        assert_eq!(first["winner"], 0);
        assert_eq!(first["points"][0], 3, "Sieger hat die Punkte zum Sieg");
        assert_eq!(first["duel"], false);
        let rounds = first["rounds"].as_u64().unwrap() as u32;
        assert!(rounds >= 3);
        assert_eq!(v.round, rounds + 1, "Runden zählen über Teilspiele weiter");
        assert!(v.outcome.is_none());
        play_game(&mut g);
        assert_eq!(g.outcome, Some(Outcome::win(Seat::One, EndReason::ScoreReached)));
        assert_eq!(g.scores(), [2, 0]);
        let rounds: Vec<u32> = g.log().iter().map(|r| r.round).collect();
        assert!(rounds.windows(2).all(|w| w[1] == w[0] + 1), "fortlaufend: {rounds:?}");
    }

    #[test]
    fn drawn_game_goes_to_duel_with_random_stat() {
        // überall gleiche Werte → jede Runde unentschieden → 0:0 → Stechen (bis die Karten aus sind: Los)
        let mut g = Series::new(classic(99), None, [same_deck(50), same_deck(50)], 1, 7).unwrap();
        play_game(&mut g);
        assert!(matches!(g.stage, Stage::Duel(_)));
        let v1 = g.view(Viewer::Player(Seat::One));
        assert_eq!(v1.phase, Phase::Duel);
        assert_eq!(v1.mode, "classic");
        assert_eq!(v1.players[0].hand.as_ref().unwrap().len(), 8, "ganzes Deck zur Wahl");
        assert!(v1.players[1].hand.is_none(), "Gegnerkarten verdeckt");
        let a = v1.players[0].hand.as_ref().unwrap()[0].id;
        assert!(g.apply(Seat::One, Action::Defend { card_id: a, ability: None }).unwrap().is_empty(), "Wahl bleibt geheim");
        assert!(g.view(Viewer::Player(Seat::Two)).players[0].played.is_none());
        assert!(g.view(Viewer::Player(Seat::One)).allowed.is_empty(), "nur einmal wählen");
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
    fn force_tiebreak_starts_duel() {
        let mut g = Series::new(classic(3), Some("draft"), [same_deck(90), same_deck(10)], 3, 1).unwrap();
        assert!(g.force_tiebreak());
        assert_eq!(g.view(Viewer::Spectator).phase, Phase::Duel);
        assert!(!g.force_tiebreak(), "nicht zweimal");
        let pick = |g: &Series, s: Seat| g.view(Viewer::Player(s)).players[s.index()].hand.as_ref().unwrap()[0].id;
        let (a, b) = (pick(&g, Seat::One), pick(&g, Seat::Two));
        g.apply(Seat::One, Action::Defend { card_id: a, ability: None }).unwrap();
        g.apply(Seat::Two, Action::Defend { card_id: b, ability: None }).unwrap();
        assert_eq!(g.wins, [1, 0], "Stechen entscheidet das Teilspiel");
    }

    #[test]
    fn forfeit_ends_series() {
        let mut g = Series::new(classic(3), None, [deck(8, 1), deck(8, 2)], 3, 3).unwrap();
        let ev = g.finish(Outcome::win(Seat::Two, EndReason::Forfeit));
        assert_eq!(ev.len(), 1);
        assert_eq!(g.scores(), [0, 2], "Sieger bekommt die fehlenden Spiele");
        let mut aborted = Series::new(classic(3), None, [deck(8, 1), deck(8, 2)], 1, 3).unwrap();
        aborted.finish(Outcome::draw(EndReason::Aborted));
        assert_eq!(aborted.scores(), [0, 0], "ohne Sieger bleibt der Stand");
        assert_eq!(g.view(Viewer::Player(Seat::One)).phase, Phase::Finished);
        assert!(g.view(Viewer::Player(Seat::One)).allowed.is_empty());
    }

    /// Jeder Modus lässt sich als Serie spielen: zufällige Züge, Serie endet immer mit Sieger oder Abbruch
    #[test]
    fn every_mode_works_as_series() {
        let reg = super::super::Registry::from_config(&std::collections::BTreeMap::new()).unwrap();
        for info in reg.list() {
            let mode = series_mode(reg.get(info.id).unwrap(), None, 3);
            for seed in 0..40u64 {
                let mut g = mode.create([deck(10, 1), deck(10, 2)], seed).unwrap();
                let mut rng = StdRng::seed_from_u64(seed);
                let mut steps = 0;
                while g.outcome().is_none() {
                    steps += 1;
                    assert!(steps < 20_000, "{}: Serie {seed} endet nicht", info.id);
                    let actors: Vec<Seat> = Seat::BOTH.into_iter().filter(|s| !g.view(Viewer::Player(*s)).allowed.is_empty()).collect();
                    assert!(!actors.is_empty(), "{}: Serie {seed} hängt", info.id);
                    let seat = actors[rng.gen_range(0..actors.len())];
                    let action = random_action(&g.view(Viewer::Player(seat)), &mut rng).unwrap();
                    g.apply(seat, action).unwrap_or_else(|e| panic!("{}: erlaubte Aktion abgelehnt: {e}", info.id));
                }
                let w = g.outcome().unwrap().winner.expect("Serie hat einen Sieger");
                assert_eq!(g.scores()[w.index()], 2, "{}: Best of 3", info.id);
            }
        }
    }
}
