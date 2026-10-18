//! Classic: Handkarten, der Spieler am Zug greift mit Karte + Eigenschaft an,
//! der Gegner sieht die Karte und kontert. Höherer Wert = 1 Punkt.
//! Ende bei `max_score` oder wenn ein Spieler keine Karten mehr hat.

use std::collections::HashSet;
use std::sync::Arc;

use serde::{Deserialize, Serialize};
use serde_json::json;

use crate::engine::table::{Table, compare};
use crate::engine::{
    Action, AllowedAction, CardTemplate, EndReason, Event, Game, GameMode, GameView, ModeInfo, Outcome, Phase, RoundRecord, RuleError,
    Seat, SetupError, Viewer,
};

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields, default)]
pub struct ClassicConfig {
    pub max_score: u32,
    pub hand_size: usize,
    /// Ausgleich für den Nachteil, nicht anzufangen: so viele Handkarten mehr (das ganze Spiel)
    pub second_player_extra_cards: usize,
}

impl Default for ClassicConfig {
    fn default() -> Self {
        // 2. Spieler +1 Karte gleicht den Startvorteil aus (Simulation: Startspieler 63 % → 53 %, PLAN.md E1)
        Self { max_score: 5, hand_size: 3, second_player_extra_cards: 1 }
    }
}

pub fn build(cfg: &serde_json::Value) -> Result<Arc<dyn GameMode>, SetupError> {
    let cfg: ClassicConfig = serde_json::from_value(cfg.clone()).map_err(|e| SetupError::InvalidConfig(format!("classic: {e}")))?;
    if cfg.max_score == 0 || cfg.hand_size == 0 {
        return Err(SetupError::InvalidConfig("classic: max_score und hand_size müssen > 0 sein".into()));
    }
    Ok(Arc::new(Classic { cfg }))
}

pub struct Classic {
    cfg: ClassicConfig,
}

impl GameMode for Classic {
    fn info(&self) -> ModeInfo {
        ModeInfo {
            id: "classic",
            name: "Classic",
            description: "Wähle Karte und Eigenschaft – der Gegner kontert. Wer zuerst genug Punkte hat, gewinnt.",
        }
    }

    fn create(&self, decks: [Vec<CardTemplate>; 2], seed: u64) -> Result<Box<dyn Game>, SetupError> {
        self.create_starting(decks, seed, None)
    }

    fn create_starting(&self, decks: [Vec<CardTemplate>; 2], seed: u64, starter: Option<Seat>) -> Result<Box<dyn Game>, SetupError> {
        let mut t = Table::new(decks, seed, Phase::Mulligan)?;
        if let Some(s) = starter {
            t.turn = s;
        }
        for seat in Seat::BOTH {
            t.draw(seat, self.cfg.hand_size);
        }
        let second = t.turn.other();
        t.draw(second, self.cfg.second_player_extra_cards);
        Ok(Box::new(ClassicGame { cfg: self.cfg.clone(), t }))
    }
}

pub struct ClassicGame {
    pub(crate) cfg: ClassicConfig,
    pub(crate) t: Table,
}

/// Veränderungen eines Kampfes durch andere Modi (z.B. Chaos), nach Sitzplatz.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct BattleMods {
    /// Bonus auf den Wert der eigenen Karte (Ergebnis max. 99)
    pub bonus: [u32; 2],
    /// Verliert dieser Spieler, bekommt der Gegner keinen Punkt
    pub shield: [bool; 2],
}

impl ClassicGame {
    pub(crate) fn new(cfg: ClassicConfig, t: Table) -> Self {
        Self { cfg, t }
    }

    pub(crate) fn mulligan(&mut self, seat: Seat, card_ids: Vec<crate::engine::CardId>) -> Result<Vec<Event>, RuleError> {
        self.t.ensure_phase(Phase::Mulligan)?;
        if self.t.side(seat).done {
            return Err(RuleError::ActionNotAllowed);
        }
        let mut seen = HashSet::new();
        for id in &card_ids {
            if !seen.insert(*id) {
                return Err(RuleError::DuplicateCard);
            }
            if !self.t.hand_contains(seat, *id) {
                return Err(RuleError::CardNotInHand);
            }
        }

        // Ab hier keine Fehler mehr möglich → Zustand ändern
        let count = card_ids.len();
        for id in card_ids {
            let card = self.t.take_from_hand(seat, id).expect("geprüft");
            self.t.side_mut(seat).deck.push_back(card);
        }
        if count > 0 {
            self.t.shuffle_deck(seat);
            self.t.draw(seat, count);
        }
        self.t.side_mut(seat).done = true;

        let mut events = vec![Event::Mulliganed { seat, count }];
        if Seat::BOTH.iter().all(|s| self.t.side(*s).done) {
            for s in Seat::BOTH {
                self.t.side_mut(s).done = false;
            }
            let turn = self.t.turn;
            self.t.start_turn(turn, &mut events);
        }
        Ok(events)
    }

    pub(crate) fn attack(&mut self, seat: Seat, card_id: crate::engine::CardId, stat: String) -> Result<Vec<Event>, RuleError> {
        self.t.ensure_phase(Phase::Attack)?;
        self.t.ensure_turn(seat)?;
        if !self.t.card_in_hand(seat, card_id)?.has_stat(&stat) {
            return Err(RuleError::UnknownStat(stat));
        }

        let card = self.t.take_from_hand(seat, card_id)?;
        self.t.side_mut(seat).played = Some(card.clone());
        self.t.stat = Some(stat.clone());
        self.t.phase = Phase::Defend;
        Ok(vec![Event::Attacked { seat, card, stat }])
    }

    /// Prüft, ob `seat` jetzt mit `card_id` kontern darf (ohne etwas zu ändern).
    pub(crate) fn check_defend(&self, seat: Seat, card_id: crate::engine::CardId) -> Result<(), RuleError> {
        self.t.ensure_phase(Phase::Defend)?;
        if seat != self.t.turn.other() {
            return Err(RuleError::NotYourTurn);
        }
        self.t.card_in_hand(seat, card_id).map(|_| ())
    }

    pub(crate) fn defend(&mut self, seat: Seat, card_id: crate::engine::CardId, mods: BattleMods) -> Result<Vec<Event>, RuleError> {
        self.check_defend(seat, card_id)?;
        let defense = self.t.take_from_hand(seat, card_id)?;
        Ok(self.resolve(defense, mods))
    }

    fn resolve(&mut self, defense: crate::engine::Card, mods: BattleMods) -> Vec<Event> {
        let attacker = self.t.turn;
        let stat = self.t.stat.take().expect("Defend-Phase hat immer eine Eigenschaft");
        let attack = self.t.side_mut(attacker).played.take().expect("Defend-Phase hat immer eine Angriffskarte");

        let cards = match attacker {
            Seat::One => [attack, defense],
            Seat::Two => [defense, attack],
        };
        let value = |i: usize| {
            let base = cards[i].stat(&stat).unwrap_or(0);
            if mods.bonus[i] > 0 { (base + mods.bonus[i]).min(99) } else { base }
        };
        let values = [value(0), value(1)];
        let winner = compare(values);
        let blocked = winner.is_some_and(|w| mods.shield[w.other().index()]);
        if let Some(w) = winner.filter(|_| !blocked) {
            self.t.side_mut(w).score += 1;
        }

        self.t.log.push(RoundRecord {
            round: self.t.round,
            attacker,
            stat: stat.clone(),
            base_card_ids: [cards[0].base_card_id, cards[1].base_card_id],
            values,
            winner,
            blocked,
        });
        let mut events = vec![Event::Battle { attacker, stat, cards, values, winner, blocked }];

        if let Some(w) = winner.filter(|w| !blocked && self.t.side(*w).score >= self.cfg.max_score) {
            events.extend(self.t.finish(Outcome::win(w, EndReason::ScoreReached)));
            return events;
        }

        self.t.draw_both(1, &mut events);
        if !self.t.has_cards(Seat::One) || !self.t.has_cards(Seat::Two) {
            let outcome = Outcome::by_score(self.t.scores(), EndReason::OutOfCards);
            events.extend(self.t.finish(outcome));
            return events;
        }

        self.t.round += 1;
        self.t.start_turn(attacker.other(), &mut events);
        events
    }

    pub(crate) fn allowed(&self, seat: Seat) -> Vec<AllowedAction> {
        if self.t.outcome.is_some() {
            return Vec::new();
        }
        let hand_ids = || self.t.side(seat).hand.iter().map(|c| c.id).collect();
        match self.t.phase {
            Phase::Mulligan if !self.t.side(seat).done => vec![AllowedAction::Mulligan { card_ids: hand_ids() }],
            Phase::Attack if seat == self.t.turn => vec![AllowedAction::Attack { card_ids: hand_ids(), abilities: vec![] }],
            Phase::Defend if seat != self.t.turn => vec![AllowedAction::Defend { card_ids: hand_ids(), abilities: vec![] }],
            _ => Vec::new(),
        }
    }
}

impl Game for ClassicGame {
    fn apply(&mut self, seat: Seat, action: Action) -> Result<Vec<Event>, RuleError> {
        self.t.ensure_running()?;
        match action {
            Action::Mulligan { card_ids } => self.mulligan(seat, card_ids),
            Action::Attack { card_id, stat, ability: None } => self.attack(seat, card_id, stat),
            Action::Defend { card_id, ability: None } => self.defend(seat, card_id, BattleMods::default()),
            _ => Err(RuleError::ActionNotAllowed),
        }
    }

    fn view(&self, viewer: Viewer) -> GameView {
        GameView {
            mode: "classic".into(),
            phase: self.t.phase,
            round: self.t.round,
            turn: self.t.turn,
            you: match viewer {
                Viewer::Player(s) => Some(s),
                Viewer::Spectator => None,
            },
            players: self.t.player_views(viewer),
            stat: self.t.stat.clone(),
            allowed: match viewer {
                Viewer::Player(s) => self.allowed(s),
                Viewer::Spectator => Vec::new(),
            },
            log: self.t.log.clone(),
            outcome: self.t.outcome,
            extra: json!({ "max_score": self.cfg.max_score }),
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
    use crate::engine::testutil::{deck, stat_name};

    #[test]
    fn second_player_holds_one_card_more_by_default() {
        for seed in 0..20 {
            let g = Classic { cfg: ClassicConfig::default() }.create([deck(10, 1), deck(10, 2)], seed).unwrap();
            let v = g.view(Viewer::Spectator);
            assert_eq!((v.players[v.turn.index()].hand_count, v.players[v.turn.other().index()].hand_count), (3, 4), "Seed {seed}");
        }
    }

    fn new_game(seed: u64) -> ClassicGame {
        let cfg = ClassicConfig::default();
        let t = {
            let mut t = Table::new([deck(10, 1), deck(10, 2)], seed, Phase::Mulligan).unwrap();
            for s in Seat::BOTH {
                t.draw(s, cfg.hand_size);
            }
            t
        };
        ClassicGame { cfg, t }
    }

    fn skip_mulligan(g: &mut ClassicGame) {
        g.apply(Seat::One, Action::Mulligan { card_ids: vec![] }).unwrap();
        g.apply(Seat::Two, Action::Mulligan { card_ids: vec![] }).unwrap();
    }

    #[test]
    fn setup_deals_hands_and_starts_with_mulligan() {
        let g = new_game(1);
        assert_eq!(g.t.phase, Phase::Mulligan);
        for s in Seat::BOTH {
            assert_eq!(g.t.side(s).hand.len(), 3);
            assert_eq!(g.t.side(s).deck.len(), 7);
            assert!(matches!(g.allowed(s).as_slice(), [AllowedAction::Mulligan { .. }]));
        }
    }

    #[test]
    fn mulligan_replaces_cards_and_only_once() {
        let mut g = new_game(2);
        let old: Vec<_> = g.t.side(Seat::One).hand.iter().map(|c| c.id).collect();
        let ev = g.apply(Seat::One, Action::Mulligan { card_ids: old[..2].to_vec() }).unwrap();
        assert_eq!(ev, vec![Event::Mulliganed { seat: Seat::One, count: 2 }]);
        assert_eq!(g.t.side(Seat::One).hand.len(), 3);
        assert_eq!(g.t.card_count(), 20);
        assert_eq!(g.apply(Seat::One, Action::Mulligan { card_ids: vec![] }), Err(RuleError::ActionNotAllowed));
    }

    #[test]
    fn mulligan_rejects_duplicates_and_foreign_cards() {
        let mut g = new_game(3);
        let mine = g.t.side(Seat::One).hand[0].id;
        let theirs = g.t.side(Seat::Two).hand[0].id;
        assert_eq!(g.apply(Seat::One, Action::Mulligan { card_ids: vec![mine, mine] }), Err(RuleError::DuplicateCard));
        assert_eq!(g.apply(Seat::One, Action::Mulligan { card_ids: vec![theirs] }), Err(RuleError::CardNotInHand));
        assert!(!g.t.side(Seat::One).done, "Fehler darf den Zustand nicht ändern");
    }

    #[test]
    fn attack_before_mulligan_is_rejected() {
        let mut g = new_game(4);
        let s = g.t.turn;
        let id = g.t.side(s).hand[0].id;
        assert_eq!(g.apply(s, Action::Attack { card_id: id, stat: stat_name(0), ability: None }), Err(RuleError::ActionNotAllowed));
    }

    #[test]
    fn full_round() {
        let mut g = new_game(5);
        skip_mulligan(&mut g);
        let att = g.t.turn;
        let def = att.other();
        assert_eq!(g.t.phase, Phase::Attack);

        // Falscher Spieler
        let def_card = g.t.side(def).hand[0].id;
        assert_eq!(g.apply(def, Action::Defend { card_id: def_card, ability: None }), Err(RuleError::ActionNotAllowed));

        // Unbekannte Eigenschaft
        let att_card = g.t.side(att).hand[0].clone();
        assert_eq!(
            g.apply(att, Action::Attack { card_id: att_card.id, stat: "Gibtsnicht".into(), ability: None }),
            Err(RuleError::UnknownStat("Gibtsnicht".into()))
        );

        // Angriff: Karte ist danach für den Verteidiger sichtbar
        g.apply(att, Action::Attack { card_id: att_card.id, stat: stat_name(0), ability: None }).unwrap();
        assert_eq!(g.t.phase, Phase::Defend);
        let v = g.view(Viewer::Player(def));
        assert_eq!(v.players[att.index()].played.as_ref(), Some(&att_card));
        assert!(matches!(v.allowed.as_slice(), [AllowedAction::Defend { .. }]));
        assert!(g.view(Viewer::Player(att)).allowed.is_empty());

        // Kontern
        let def_card = g.t.side(def).hand[0].clone();
        let ev = g.apply(def, Action::Defend { card_id: def_card.id, ability: None }).unwrap();
        let Event::Battle { winner, values, .. } = &ev[0] else { panic!("erstes Event muss Battle sein: {ev:?}") };
        let a = att_card.stat(&stat_name(0)).unwrap();
        let d = def_card.stat(&stat_name(0)).unwrap();
        assert_eq!(values[att.index()], a);
        assert_eq!(values[def.index()], d);
        assert_eq!(*winner, compare(values.to_owned()));

        // Beide ziehen nach, Zug wechselt
        assert_eq!(g.t.side(att).hand.len(), 3);
        assert_eq!(g.t.side(def).hand.len(), 3);
        assert_eq!(g.t.turn, def);
        assert_eq!(g.t.round, 2);
        assert_eq!(g.t.log.len(), 1);
    }

    #[test]
    fn game_ends_at_max_score_and_rejects_further_actions() {
        let mut g = new_game(6);
        g.cfg.max_score = 1;
        skip_mulligan(&mut g);
        // So lange spielen, bis jemand einen Punkt hat
        while g.t.outcome.is_none() {
            let att = g.t.turn;
            let c = g.t.side(att).hand[0].id;
            g.apply(att, Action::Attack { card_id: c, stat: stat_name(0), ability: None }).unwrap();
            let d = g.t.side(att.other()).hand[0].id;
            g.apply(att.other(), Action::Defend { card_id: d, ability: None }).unwrap();
        }
        let o = g.t.outcome.unwrap();
        assert!(matches!(o.reason, EndReason::ScoreReached | EndReason::OutOfCards));
        assert_eq!(g.t.phase, Phase::Finished);
        assert_eq!(g.apply(Seat::One, Action::Mulligan { card_ids: vec![] }), Err(RuleError::GameOver));
        assert!(g.allowed(Seat::One).is_empty() && g.allowed(Seat::Two).is_empty());
    }

    #[test]
    fn forced_finish_wins_once() {
        let mut g = new_game(7);
        let ev = g.finish(Outcome::win(Seat::Two, EndReason::Forfeit));
        assert_eq!(ev.len(), 1);
        assert!(g.finish(Outcome::win(Seat::One, EndReason::Disconnect)).is_empty());
        assert_eq!(g.outcome().unwrap().winner, Some(Seat::Two));
    }
}
