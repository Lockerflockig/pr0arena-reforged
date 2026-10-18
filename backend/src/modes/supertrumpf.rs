//! Supertrumpf: jeder spielt nur mit seiner obersten Karte. Wer am Zug ist,
//! wählt eine Eigenschaft; der höhere Wert gewinnt beide Karten und bleibt am Zug.
//! Gleichstand → Karten in den Mittelstapel, den der nächste Rundengewinner bekommt.
//! Ende: ein Spieler hat keine Karten mehr, oder Rundenlimit (mehr Karten gewinnt).
//!
//! Umsetzung: Die oberste Karte liegt als einzige Karte in `hand`,
//! `score` ist die Anzahl eigener Karten (Hand + Deck).

use std::sync::Arc;

use serde::{Deserialize, Serialize};
use serde_json::json;

use crate::engine::table::{Table, compare};
use crate::engine::{
    Action, AllowedAction, Card, CardTemplate, EndReason, Event, Game, GameMode, GameView, ModeInfo, Outcome, Phase, RoundRecord,
    RuleError, Seat, SetupError, Viewer,
};

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields, default)]
pub struct SupertrumpfConfig {
    pub max_rounds: u32,
}

impl Default for SupertrumpfConfig {
    fn default() -> Self {
        Self { max_rounds: 60 }
    }
}

pub fn build(cfg: &serde_json::Value) -> Result<Arc<dyn GameMode>, SetupError> {
    let cfg: SupertrumpfConfig = serde_json::from_value(cfg.clone()).map_err(|e| SetupError::InvalidConfig(format!("supertrumpf: {e}")))?;
    if cfg.max_rounds == 0 {
        return Err(SetupError::InvalidConfig("supertrumpf: max_rounds muss > 0 sein".into()));
    }
    Ok(Arc::new(Supertrumpf { cfg }))
}

pub struct Supertrumpf {
    cfg: SupertrumpfConfig,
}

impl GameMode for Supertrumpf {
    fn info(&self) -> ModeInfo {
        ModeInfo {
            id: "supertrumpf",
            name: "Supertrumpf",
            description: "Nur die oberste Karte zählt. Der Gewinner nimmt beide Karten – wer alle Karten hat, gewinnt.",
        }
    }

    fn create(&self, decks: [Vec<CardTemplate>; 2], seed: u64) -> Result<Box<dyn Game>, SetupError> {
        self.create_starting(decks, seed, None)
    }

    fn create_starting(&self, decks: [Vec<CardTemplate>; 2], seed: u64, starter: Option<Seat>) -> Result<Box<dyn Game>, SetupError> {
        let mut t = Table::new(decks, seed, Phase::Attack)?;
        if let Some(s) = starter {
            t.turn = s;
        }
        for seat in Seat::BOTH {
            t.draw(seat, 1);
        }
        let mut g = SupertrumpfGame { cfg: self.cfg.clone(), t, pot: Vec::new() };
        g.sync_scores();
        Ok(Box::new(g))
    }
}

pub struct SupertrumpfGame {
    cfg: SupertrumpfConfig,
    t: Table,
    /// Mittelstapel aus Gleichständen
    pot: Vec<Card>,
}

impl SupertrumpfGame {
    fn sync_scores(&mut self) {
        for side in &mut self.t.sides {
            side.score = (side.hand.len() + side.deck.len()) as u32;
        }
    }

    fn top(&self, seat: Seat) -> Option<&Card> {
        self.t.side(seat).hand.first()
    }

    fn choose_stat(&mut self, seat: Seat, stat: String) -> Result<Vec<Event>, RuleError> {
        self.t.ensure_phase(Phase::Attack)?;
        self.t.ensure_turn(seat)?;
        let top = self.top(seat).ok_or(RuleError::ActionNotAllowed)?;
        if !top.has_stat(&stat) {
            return Err(RuleError::UnknownStat(stat));
        }

        let attacker = seat;
        let cards = [
            self.t.side_mut(Seat::One).hand.pop().expect("Spiel läuft → beide haben eine Karte"),
            self.t.side_mut(Seat::Two).hand.pop().expect("Spiel läuft → beide haben eine Karte"),
        ];
        let values = [cards[0].stat(&stat).unwrap_or(0), cards[1].stat(&stat).unwrap_or(0)];
        let winner = compare(values);

        self.t.log.push(RoundRecord {
            round: self.t.round,
            attacker,
            stat: stat.clone(),
            base_card_ids: [cards[0].base_card_id, cards[1].base_card_id],
            values,
            winner,
            blocked: false,
        });
        let mut events = vec![Event::Battle { attacker, stat, cards: cards.clone(), values, winner, blocked: false }];

        let [c1, c2] = cards;
        match winner {
            Some(w) => {
                let (own, other) = if w == Seat::One { (c1, c2) } else { (c2, c1) };
                let deck = &mut self.t.side_mut(w).deck;
                deck.push_back(own);
                deck.push_back(other);
                deck.extend(self.pot.drain(..));
            }
            None => self.pot.extend([c1, c2]),
        }

        self.t.draw_both(1, &mut events);
        self.sync_scores();
        self.t.round += 1;

        let empty = [!self.t.has_cards(Seat::One), !self.t.has_cards(Seat::Two)];
        let outcome = match empty {
            [true, true] => Some(Outcome::draw(EndReason::OutOfCards)),
            [true, false] => Some(Outcome::win(Seat::Two, EndReason::OutOfCards)),
            [false, true] => Some(Outcome::win(Seat::One, EndReason::OutOfCards)),
            [false, false] if self.t.round > self.cfg.max_rounds => Some(Outcome::by_score(self.t.scores(), EndReason::RoundLimit)),
            [false, false] => None,
        };

        match outcome {
            Some(o) => events.extend(self.t.finish(o)),
            None => self.t.start_turn(winner.unwrap_or(attacker), &mut events),
        }
        Ok(events)
    }

    fn allowed(&self, seat: Seat) -> Vec<AllowedAction> {
        if self.t.outcome.is_some() || self.t.phase != Phase::Attack || seat != self.t.turn {
            return Vec::new();
        }
        match self.top(seat) {
            Some(card) => vec![AllowedAction::ChooseStat { stats: card.stats.iter().map(|s| s.name.clone()).collect() }],
            None => Vec::new(),
        }
    }
}

impl Game for SupertrumpfGame {
    fn apply(&mut self, seat: Seat, action: Action) -> Result<Vec<Event>, RuleError> {
        self.t.ensure_running()?;
        match action {
            Action::ChooseStat { stat } => self.choose_stat(seat, stat),
            _ => Err(RuleError::ActionNotAllowed),
        }
    }

    fn view(&self, viewer: Viewer) -> GameView {
        GameView {
            mode: "supertrumpf".into(),
            phase: self.t.phase,
            round: self.t.round,
            turn: self.t.turn,
            you: match viewer {
                Viewer::Player(s) => Some(s),
                Viewer::Spectator => None,
            },
            players: self.t.player_views(viewer),
            stat: None,
            allowed: match viewer {
                Viewer::Player(s) => self.allowed(s),
                Viewer::Spectator => Vec::new(),
            },
            log: self.t.log.clone(),
            outcome: self.t.outcome,
            extra: json!({ "pot": self.pot.len(), "max_rounds": self.cfg.max_rounds }),
        }
    }

    fn outcome(&self) -> Option<Outcome> {
        self.t.outcome
    }

    fn finish(&mut self, outcome: Outcome) -> Vec<Event> {
        self.t.finish(outcome)
    }

    fn scores(&self) -> [u32; 2] {
        self.t.scores()
    }

    fn log(&self) -> &[RoundRecord] {
        &self.t.log
    }

    fn peek_deck(&self, seat: Seat, n: usize) -> Vec<crate::engine::Card> {
        self.t.side(seat).deck.iter().take(n).cloned().collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::testutil::{card, stat_name};

    fn new_game(d1: Vec<CardTemplate>, d2: Vec<CardTemplate>, seed: u64) -> SupertrumpfGame {
        let mut t = Table::new([d1, d2], seed, Phase::Attack).unwrap();
        for s in Seat::BOTH {
            t.draw(s, 1);
        }
        let mut g = SupertrumpfGame { cfg: SupertrumpfConfig::default(), t, pot: Vec::new() };
        g.sync_scores();
        g
    }

    fn total(g: &SupertrumpfGame) -> usize {
        g.t.card_count() + g.pot.len()
    }

    #[test]
    fn winner_takes_both_cards_and_keeps_turn() {
        // Seat One hat nur starke Karten, Seat Two nur schwache
        let mut g = new_game(vec![card(1, 90), card(2, 90)], vec![card(3, 10), card(4, 10)], 1);
        g.t.turn = Seat::Two;
        let ev = g.apply(Seat::Two, Action::ChooseStat { stat: stat_name(0) }).unwrap();
        assert!(matches!(ev[0], Event::Battle { winner: Some(Seat::One), .. }));
        assert_eq!(g.t.scores(), [3, 1]);
        assert_eq!(g.t.turn, Seat::One, "Gewinner ist am Zug");
        assert_eq!(total(&g), 4);
    }

    #[test]
    fn tie_goes_to_pot_and_next_winner_takes_it() {
        let mut g = new_game(vec![card(1, 50), card(2, 90)], vec![card(3, 50), card(4, 10)], 2);
        // Reihenfolge festlegen: oberste Karten sind die 50er
        for (seat, top_base) in [(Seat::One, 1), (Seat::Two, 3)] {
            let side = g.t.side_mut(seat);
            let mut all: Vec<_> = side.hand.drain(..).chain(side.deck.drain(..)).collect();
            all.sort_by_key(|c| c.base_card_id != top_base);
            side.hand.push(all.remove(0));
            side.deck.extend(all);
        }
        g.t.turn = Seat::One;

        g.apply(Seat::One, Action::ChooseStat { stat: stat_name(0) }).unwrap();
        assert_eq!(g.pot.len(), 2);
        assert_eq!(g.t.turn, Seat::One, "bei Gleichstand bleibt der Zug");
        assert_eq!(total(&g), 4);

        let ev = g.apply(Seat::One, Action::ChooseStat { stat: stat_name(0) }).unwrap();
        assert!(g.pot.is_empty());
        assert_eq!(g.t.scores(), [4, 0]);
        assert!(matches!(ev.last(), Some(Event::GameOver { outcome }) if outcome.winner == Some(Seat::One)));
    }

    #[test]
    fn only_turn_player_may_choose_and_stat_must_exist() {
        let mut g = new_game(vec![card(1, 1)], vec![card(2, 2)], 3);
        let other = g.t.turn.other();
        assert_eq!(g.apply(other, Action::ChooseStat { stat: stat_name(0) }), Err(RuleError::NotYourTurn));
        let turn = g.t.turn;
        assert_eq!(g.apply(turn, Action::ChooseStat { stat: "x".into() }), Err(RuleError::UnknownStat("x".into())));
        assert_eq!(g.apply(turn, Action::Defend { card_id: crate::engine::CardId(0), ability: None }), Err(RuleError::ActionNotAllowed));
    }

    #[test]
    fn round_limit_ends_game_by_card_count() {
        let deck = |b: u32| (0..10u32).map(|i| card(b + i, 50)).collect::<Vec<_>>();
        let mut g = new_game(deck(0), deck(100), 4);
        g.cfg.max_rounds = 3;
        for _ in 0..3 {
            let s = g.t.turn;
            g.apply(s, Action::ChooseStat { stat: stat_name(0) }).unwrap();
        }
        // Alles Gleichstände → Karten liegen im Pot, beide haben gleich viele
        let o = g.outcome().unwrap();
        assert_eq!(o.reason, EndReason::RoundLimit);
        assert_eq!(o.winner, None);
        assert_eq!(total(&g), 20);
    }
}
