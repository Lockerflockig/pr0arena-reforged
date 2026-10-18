//! Chaos v2: Classic + Energie + drei Fähigkeiten (siehe PLAN.md, „Chaos v2“).
//!
//! - Energie: Start 1, max. 3, +2 wenn der Gegner einen Punkt macht (Aufholmechanik)
//! - Wer nicht anfängt, hat eine Handkarte mehr (Ausgleich für den Startvorteil)
//! - Scan (1, nur wer hinten liegt): Angreifer sieht vor dem Angriff die gegnerische Hand
//! - Rapidfire (intern `overload`, 1, nur Angreifer): eigene Karte +10 in dieser Runde, für den Gegner sichtbar
//! - Schild (2, nur Verteidiger): verliert man die Runde, bekommt der Gegner keinen Punkt
//!
//! Wann Rapidfire und Schild gehen (Angriff/Konter) und in welcher Spiellage, ist einstellbar
//! (`*_when`, `*_condition`); die Angaben oben sind die Standardwerte.
//!
//! Baut auf `ClassicGame` auf – die Grundregeln stehen nur dort.

use std::sync::Arc;

use serde::{Deserialize, Serialize};
use serde_json::json;

use super::classic::{BattleMods, ClassicConfig, ClassicGame};
use crate::engine::table::Table;
use crate::engine::{
    Action, AllowedAction, CardTemplate, Event, Game, GameMode, GameView, ModeInfo, Outcome, Phase, RoundRecord, RuleError, Seat,
    SetupError, Viewer,
};

pub const SCAN: &str = "scan";
pub const OVERLOAD: &str = "overload";
pub const SHIELD: &str = "shield";

/// Bei welcher Aktion eine Kampf-Fähigkeit mit ausgewählt werden darf
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum When {
    Attack,
    Defend,
    Both,
}

impl When {
    fn includes(self, kind: When) -> bool {
        self == When::Both || self == kind
    }
}

/// In welcher Spiellage eine Fähigkeit freigeschaltet ist
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Condition {
    Always,
    /// nur wer nach Punkten hinten liegt (bei Gleichstand nicht)
    Behind,
    /// nur wer nicht führt (hinten oder Gleichstand)
    NotLeading,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields, default)]
pub struct ChaosConfig {
    pub max_score: u32,
    pub hand_size: usize,
    pub start_energy: u32,
    pub max_energy: u32,
    /// Energie, wenn der Gegner einen Punkt macht
    pub energy_per_point_conceded: u32,
    /// Ausgleich für den Nachteil, nicht anzufangen: Start-Energie zusätzlich
    pub second_player_energy: u32,
    /// … bzw. so viele Handkarten mehr (das ganze Spiel)
    pub second_player_extra_cards: usize,
    pub scan_cost: u32,
    pub scan_condition: Condition,
    pub overload_cost: u32,
    pub overload_bonus: u32,
    pub overload_when: When,
    pub overload_condition: Condition,
    pub shield_cost: u32,
    pub shield_when: When,
    pub shield_condition: Condition,
}

impl Default for ChaosConfig {
    fn default() -> Self {
        Self {
            max_score: 5,
            hand_size: 3,
            start_energy: 1,
            max_energy: 3,
            // +2 statt +1: Wende nach 0:2 wieder auf Classic-Niveau; 2. Spieler +1 Karte gegen den
            // Startvorteil (Simulation 2026-10-15, PLAN.md E1)
            energy_per_point_conceded: 2,
            second_player_energy: 0,
            second_player_extra_cards: 1,
            // Werte per Simulation geprüft (balance_report), siehe PLAN.md „Chaos v2“
            scan_cost: 1,
            scan_condition: Condition::Behind,
            overload_cost: 1,
            overload_bonus: 10,
            overload_when: When::Attack,
            overload_condition: Condition::Always,
            shield_cost: 2,
            shield_when: When::Defend,
            shield_condition: Condition::Always,
        }
    }
}

pub fn build(cfg: &serde_json::Value) -> Result<Arc<dyn GameMode>, SetupError> {
    let cfg: ChaosConfig = serde_json::from_value(cfg.clone()).map_err(|e| SetupError::InvalidConfig(format!("chaos: {e}")))?;
    if cfg.max_score == 0 || cfg.hand_size == 0 || cfg.max_energy == 0 {
        return Err(SetupError::InvalidConfig("chaos: max_score, hand_size und max_energy müssen > 0 sein".into()));
    }
    if cfg.start_energy > cfg.max_energy {
        return Err(SetupError::InvalidConfig("chaos: start_energy darf nicht über max_energy liegen".into()));
    }
    Ok(Arc::new(Chaos { cfg }))
}

pub struct Chaos {
    cfg: ChaosConfig,
}

impl GameMode for Chaos {
    fn info(&self) -> ModeInfo {
        ModeInfo {
            id: "chaos",
            // Vorläufiger Name (intern weiter „chaos“, siehe PLAN.md)
            name: "Adventure",
            description: "Classic mit Energie und Fähigkeiten: Scan, Rapidfire, Schild.",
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
        Ok(Box::new(ChaosGame::new(self.cfg.clone(), t)))
    }
}

pub struct ChaosGame {
    inner: ClassicGame,
    cfg: ChaosConfig,
    energy: [u32; 2],
    /// Wirkung der Fähigkeiten im laufenden Kampf
    mods: BattleMods,
    /// In dieser Runde eingesetzte Fähigkeiten (öffentlich, für die Anzeige)
    used: [Option<&'static str>; 2],
    /// Wer in dieser Runde gescannt hat
    scanned: [bool; 2],
}

impl ChaosGame {
    pub(crate) fn new(cfg: ChaosConfig, t: Table) -> Self {
        let classic =
            ClassicConfig { max_score: cfg.max_score, hand_size: cfg.hand_size, second_player_extra_cards: cfg.second_player_extra_cards };
        let mut energy = [cfg.start_energy; 2];
        let second = t.turn.other().index();
        energy[second] = (energy[second] + cfg.second_player_energy).min(cfg.max_energy);
        Self { inner: ClassicGame::new(classic, t), energy, cfg, mods: BattleMods::default(), used: [None; 2], scanned: [false; 2] }
    }

    fn cost(&self, ability: &str) -> Option<u32> {
        match ability {
            SCAN => Some(self.cfg.scan_cost),
            OVERLOAD => Some(self.cfg.overload_cost),
            SHIELD => Some(self.cfg.shield_cost),
            _ => None,
        }
    }

    fn leading(&self, seat: Seat) -> bool {
        let s = self.inner.t.scores();
        s[seat.index()] > s[seat.other().index()]
    }

    fn behind(&self, seat: Seat) -> bool {
        let s = self.inner.t.scores();
        s[seat.index()] < s[seat.other().index()]
    }

    /// Ist die Fähigkeit für `seat` in der aktuellen Spiellage überhaupt freigeschaltet?
    fn unlocked(&self, seat: Seat, ability: &str) -> bool {
        let condition = match ability {
            SCAN => self.cfg.scan_condition,
            OVERLOAD => self.cfg.overload_condition,
            SHIELD => self.cfg.shield_condition,
            _ => return false,
        };
        match condition {
            Condition::Always => true,
            Condition::Behind => self.behind(seat),
            Condition::NotLeading => !self.leading(seat),
        }
    }

    /// Kampf-Fähigkeiten, die zu dieser Aktion (Angriff oder Konter) passen
    fn battle_abilities(&self, kind: When) -> Vec<&'static str> {
        [(OVERLOAD, self.cfg.overload_when), (SHIELD, self.cfg.shield_when)]
            .into_iter()
            .filter(|(_, when)| when.includes(kind))
            .map(|(a, _)| a)
            .collect()
    }

    /// Prüft eine mit Angriff/Konter eingesetzte Fähigkeit (ohne etwas zu ändern).
    fn check_battle_ability(&self, seat: Seat, ability: &Option<String>, kind: When) -> Result<Option<&'static str>, RuleError> {
        let Some(name) = ability else { return Ok(None) };
        let ability = match name.as_str() {
            OVERLOAD => OVERLOAD,
            SHIELD => SHIELD,
            _ => return Err(RuleError::UnknownAbility(name.clone())),
        };
        if !self.battle_abilities(kind).contains(&ability) {
            return Err(RuleError::ActionNotAllowed);
        }
        if self.used[seat.index()].is_some() {
            return Err(RuleError::AlreadyUsed);
        }
        if !self.unlocked(seat, ability) {
            return Err(RuleError::ActionNotAllowed);
        }
        if self.energy[seat.index()] < self.cost(ability).expect("bekannt") {
            return Err(RuleError::NotEnoughEnergy);
        }
        Ok(Some(ability))
    }

    fn spend(&mut self, seat: Seat, ability: &'static str, events: &mut Vec<Event>) {
        let i = seat.index();
        self.energy[i] -= self.cost(ability).expect("bekannt");
        match ability {
            OVERLOAD => self.mods.bonus[i] = self.cfg.overload_bonus,
            SHIELD => self.mods.shield[i] = true,
            _ => {}
        }
        if ability != SCAN {
            self.used[i] = Some(ability);
        }
        events.push(Event::AbilityUsed { seat, ability: ability.to_string() });
    }

    fn scan(&mut self, seat: Seat) -> Result<Vec<Event>, RuleError> {
        let t = &self.inner.t;
        t.ensure_phase(Phase::Attack)?;
        t.ensure_turn(seat)?;
        if self.scanned[seat.index()] {
            return Err(RuleError::AlreadyUsed);
        }
        if !self.unlocked(seat, SCAN) {
            return Err(RuleError::ActionNotAllowed);
        }
        if self.energy[seat.index()] < self.cfg.scan_cost {
            return Err(RuleError::NotEnoughEnergy);
        }
        self.scanned[seat.index()] = true;
        let mut events = Vec::new();
        self.spend(seat, SCAN, &mut events);
        Ok(events)
    }

    /// Nach dem Kampf: Energie für den, der einen Punkt kassiert hat; Rundenstatus zurücksetzen.
    fn after_battle(&mut self, events: &[Event]) {
        for ev in events {
            if let Event::Battle { winner: Some(w), blocked: false, .. } = ev {
                let loser = w.other().index();
                self.energy[loser] = (self.energy[loser] + self.cfg.energy_per_point_conceded).min(self.cfg.max_energy);
            }
        }
        self.mods = BattleMods::default();
        self.used = [None; 2];
        self.scanned = [false; 2];
    }

    fn affordable(&self, seat: Seat, options: &[&'static str]) -> Vec<String> {
        if self.used[seat.index()].is_some() {
            return Vec::new();
        }
        options
            .iter()
            .filter(|a| self.unlocked(seat, a) && self.energy[seat.index()] >= self.cost(a).expect("bekannt"))
            .map(|a| a.to_string())
            .collect()
    }

    fn allowed(&self, seat: Seat) -> Vec<AllowedAction> {
        let mut allowed: Vec<AllowedAction> = self
            .inner
            .allowed(seat)
            .into_iter()
            .map(|a| match a {
                AllowedAction::Attack { card_ids, .. } => {
                    AllowedAction::Attack { card_ids, abilities: self.affordable(seat, &self.battle_abilities(When::Attack)) }
                }
                AllowedAction::Defend { card_ids, .. } => {
                    AllowedAction::Defend { card_ids, abilities: self.affordable(seat, &self.battle_abilities(When::Defend)) }
                }
                other => other,
            })
            .collect();
        let can_scan = allowed.iter().any(|a| matches!(a, AllowedAction::Attack { .. }))
            && !self.scanned[seat.index()]
            && self.unlocked(seat, SCAN)
            && self.energy[seat.index()] >= self.cfg.scan_cost;
        if can_scan {
            allowed.push(AllowedAction::Special { name: SCAN.into() });
        }
        allowed
    }
}

impl Game for ChaosGame {
    fn apply(&mut self, seat: Seat, action: Action) -> Result<Vec<Event>, RuleError> {
        self.inner.t.ensure_running()?;
        match action {
            Action::Mulligan { card_ids } => self.inner.mulligan(seat, card_ids),
            Action::Special { name } if name == SCAN => self.scan(seat),
            Action::Special { name } => Err(RuleError::UnknownAbility(name)),
            Action::Attack { card_id, stat, ability } => {
                let ability = self.check_battle_ability(seat, &ability, When::Attack)?;
                let mut events = self.inner.attack(seat, card_id, stat)?;
                if let Some(a) = ability {
                    self.spend(seat, a, &mut events);
                }
                Ok(events)
            }
            Action::Defend { card_id, ability } => {
                let ability = self.check_battle_ability(seat, &ability, When::Defend)?;
                self.inner.check_defend(seat, card_id)?;
                let mut events = Vec::new();
                if let Some(a) = ability {
                    self.spend(seat, a, &mut events);
                }
                let battle = self.inner.defend(seat, card_id, self.mods)?;
                self.after_battle(&battle);
                events.extend(battle);
                Ok(events)
            }
            Action::ChooseStat { .. } => Err(RuleError::ActionNotAllowed),
        }
    }

    fn view(&self, viewer: Viewer) -> GameView {
        let mut view = self.inner.view(viewer);
        view.mode = "chaos".into();
        let mut scanning = false;
        if let Viewer::Player(seat) = viewer {
            view.allowed = self.allowed(seat);
            // Scan: Gegnerhand für diese Runde offen – nur für den, der gescannt hat
            if self.scanned[seat.index()] {
                let opp = seat.other();
                view.players[opp.index()].hand = Some(self.inner.t.side(opp).hand.clone());
                scanning = true;
            }
        }
        view.extra = json!({
            "max_score": self.cfg.max_score,
            "energy": self.energy,
            "max_energy": self.cfg.max_energy,
            "costs": { SCAN: self.cfg.scan_cost, OVERLOAD: self.cfg.overload_cost, SHIELD: self.cfg.shield_cost },
            "overload_bonus": self.cfg.overload_bonus,
            // Regeln für die Erklärungen in der Oberfläche
            "rules": {
                SCAN: { "condition": self.cfg.scan_condition },
                OVERLOAD: { "when": self.cfg.overload_when, "condition": self.cfg.overload_condition },
                SHIELD: { "when": self.cfg.shield_when, "condition": self.cfg.shield_condition },
            },
            // öffentlich: in dieser Runde eingesetzte Fähigkeiten
            "used": self.used,
            // nur für den Betrachter: sieht er gerade die Gegnerhand per Scan?
            "scanning": scanning,
        });
        view
    }

    fn outcome(&self) -> Option<Outcome> {
        self.inner.outcome()
    }

    fn finish(&mut self, outcome: Outcome) -> Vec<Event> {
        self.inner.finish(outcome)
    }

    fn scores(&self) -> [u32; 2] {
        self.inner.scores()
    }

    fn log(&self) -> &[RoundRecord] {
        self.inner.log()
    }

    fn peek_deck(&self, seat: Seat, n: usize) -> Vec<crate::engine::Card> {
        self.inner.t.side(seat).deck.iter().take(n).cloned().collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::testutil::{card, deck, stat_name};

    fn game_with(d1: Vec<CardTemplate>, d2: Vec<CardTemplate>, cfg: ChaosConfig) -> ChaosGame {
        let mut t = Table::new([d1, d2], 1, Phase::Mulligan).unwrap();
        for s in Seat::BOTH {
            t.draw(s, cfg.hand_size);
        }
        let mut g = ChaosGame::new(cfg, t);
        g.apply(Seat::One, Action::Mulligan { card_ids: vec![] }).unwrap();
        g.apply(Seat::Two, Action::Mulligan { card_ids: vec![] }).unwrap();
        g
    }

    /// Angreifer = Seat One mit 3 Karten Wert `a`, Verteidiger mit Wert `d`
    fn duel(a: u32, d: u32, cfg: ChaosConfig) -> ChaosGame {
        let mut g = game_with((0..8).map(|i| card(i, a)).collect(), (100..108).map(|i| card(i, d)).collect(), cfg);
        g.inner.t.turn = Seat::One;
        g
    }

    fn first(g: &ChaosGame, seat: Seat) -> crate::engine::CardId {
        g.inner.t.side(seat).hand[0].id
    }

    fn attack(g: &mut ChaosGame, ability: Option<&str>) -> Result<Vec<Event>, RuleError> {
        let c = first(g, Seat::One);
        g.apply(Seat::One, Action::Attack { card_id: c, stat: stat_name(0), ability: ability.map(Into::into) })
    }

    fn defend(g: &mut ChaosGame, ability: Option<&str>) -> Result<Vec<Event>, RuleError> {
        let c = first(g, Seat::Two);
        g.apply(Seat::Two, Action::Defend { card_id: c, ability: ability.map(Into::into) })
    }

    fn rich() -> ChaosConfig {
        ChaosConfig { start_energy: 3, scan_condition: Condition::Always, ..Default::default() }
    }

    #[test]
    fn overload_turns_a_loss_into_a_win() {
        let mut g = duel(45, 50, rich());
        let ev = attack(&mut g, Some(OVERLOAD)).unwrap();
        assert!(ev.iter().any(|e| matches!(e, Event::AbilityUsed { seat: Seat::One, .. })));
        let ev = defend(&mut g, None).unwrap();
        assert!(ev.iter().any(|e| matches!(e, Event::Battle { winner: Some(Seat::One), values: [55, 50], .. })));
        assert_eq!(g.inner.t.scores(), [1, 0]);
        assert_eq!(g.energy[0], 2, "3 − 1 Energie");
    }

    #[test]
    fn overload_only_for_attack_and_shield_only_for_defence() {
        let mut g = duel(50, 50, rich());
        assert_eq!(attack(&mut g, Some(SHIELD)), Err(RuleError::ActionNotAllowed));
        attack(&mut g, None).unwrap();
        assert_eq!(defend(&mut g, Some(OVERLOAD)), Err(RuleError::ActionNotAllowed));
        assert_eq!(g.inner.t.phase, Phase::Defend, "Fehler ändern nichts");
    }

    #[test]
    fn overload_is_capped_at_99() {
        let mut g = duel(95, 10, rich());
        let ev = attack(&mut g, Some(OVERLOAD)).unwrap();
        assert!(ev.iter().any(|e| matches!(e, Event::AbilityUsed { seat: Seat::One, .. })));
        let ev = defend(&mut g, None).unwrap();
        assert!(ev.iter().any(|e| matches!(e, Event::Battle { values: [99, 10], .. })));
    }

    #[test]
    fn shield_blocks_the_point_and_gives_no_energy() {
        let mut g = duel(80, 20, rich());
        attack(&mut g, None).unwrap();
        let ev = defend(&mut g, Some(SHIELD)).unwrap();
        assert!(ev.iter().any(|e| matches!(e, Event::Battle { winner: Some(Seat::One), blocked: true, .. })));
        assert_eq!(g.inner.t.scores(), [0, 0], "geblockt → kein Punkt");
        assert_eq!(g.energy[1], 1, "Schild (2) bezahlt, kein Energie-Gewinn ohne kassierten Punkt");
        assert!(g.inner.log()[0].blocked);
    }

    #[test]
    fn conceding_a_point_gives_energy_up_to_max() {
        let mut g = duel(80, 20, ChaosConfig::default());
        attack(&mut g, None).unwrap();
        defend(&mut g, None).unwrap();
        assert_eq!(g.energy, [1, 3], "Verlierer +2");
        g.inner.t.turn = Seat::One; // noch einmal derselbe Angreifer
        attack(&mut g, None).unwrap();
        defend(&mut g, None).unwrap();
        assert_eq!(g.energy, [1, 3], "nicht über max_energy");
    }

    #[test]
    fn second_player_gets_extra_cards_and_energy() {
        let reg = crate::modes::Registry::from_config(
            &[("chaos".to_string(), serde_json::json!({ "second_player_energy": 1, "second_player_extra_cards": 2 }))]
                .into_iter()
                .collect(),
        )
        .unwrap();
        for seed in 0..20 {
            let g = reg.get("chaos").unwrap().create([deck(20, 1), deck(20, 2)], seed).unwrap();
            let v = g.view(Viewer::Spectator);
            let (first, second) = (v.turn.index(), v.turn.other().index());
            assert_eq!((v.players[first].hand_count, v.players[second].hand_count), (3, 5), "Seed {seed}");
            assert_eq!((v.extra["energy"][first].as_u64(), v.extra["energy"][second].as_u64()), (Some(1), Some(2)));
        }
    }

    #[test]
    fn costs_and_limits_are_enforced() {
        let mut g = duel(50, 50, ChaosConfig { start_energy: 0, ..Default::default() });
        assert_eq!(attack(&mut g, Some(OVERLOAD)), Err(RuleError::NotEnoughEnergy));
        // Standard: Scan nur, wer hinten liegt – bei 0:0 nicht
        assert_eq!(g.apply(Seat::One, Action::Special { name: SCAN.into() }), Err(RuleError::ActionNotAllowed));
        assert!(!g.view(Viewer::Player(Seat::One)).allowed.iter().any(|a| matches!(a, AllowedAction::Special { name } if name == SCAN)));
        assert_eq!(attack(&mut g, Some("zauber")), Err(RuleError::UnknownAbility("zauber".into())));
        assert_eq!(g.inner.t.phase, Phase::Attack, "Fehler ändern nichts");

        let mut g = duel(50, 50, rich());
        // Verteidiger darf nicht scannen
        assert_eq!(g.apply(Seat::Two, Action::Special { name: SCAN.into() }), Err(RuleError::NotYourTurn));
        g.apply(Seat::One, Action::Special { name: SCAN.into() }).unwrap();
        assert_eq!(g.apply(Seat::One, Action::Special { name: SCAN.into() }), Err(RuleError::AlreadyUsed));
    }

    #[test]
    fn scan_reveals_hand_only_to_scanner_and_only_this_round() {
        let mut g = game_with(deck(8, 1), deck(8, 2), rich());
        g.inner.t.turn = Seat::One;
        assert!(g.view(Viewer::Player(Seat::One)).players[1].hand.is_none());
        g.apply(Seat::One, Action::Special { name: SCAN.into() }).unwrap();
        let v = g.view(Viewer::Player(Seat::One));
        assert!(v.players[1].hand.is_some(), "Scanner sieht die Gegnerhand");
        assert_eq!(v.extra["scanning"], true);
        assert!(g.view(Viewer::Player(Seat::Two)).players[0].hand.is_none(), "umgekehrt nicht");

        attack(&mut g, None).unwrap();
        defend(&mut g, None).unwrap();
        assert!(g.view(Viewer::Player(Seat::One)).players[1].hand.is_none(), "nach der Runde wieder verdeckt");
    }

    #[test]
    fn attacker_ability_is_public() {
        let mut g = duel(50, 50, rich());
        let v = g.view(Viewer::Player(Seat::One));
        let AllowedAction::Attack { abilities, .. } = &v.allowed[0] else { panic!() };
        assert_eq!(abilities, &vec![OVERLOAD.to_string()], "Angreifer: nur Rapidfire");
        attack(&mut g, Some(OVERLOAD)).unwrap();
        let v = g.view(Viewer::Player(Seat::Two));
        assert_eq!(v.extra["used"][0], OVERLOAD);
        assert_eq!(v.allowed.len(), 1);
        let AllowedAction::Defend { abilities, .. } = &v.allowed[0] else { panic!() };
        assert_eq!(abilities, &vec![SHIELD.to_string()], "Verteidiger: nur Schild");
    }

    /// KI nach Scan: Rapidfire nur, wenn es die Runde wirklich dreht (Obergrenze 99 beachtet)
    #[test]
    fn bot_uses_overload_only_when_it_wins_the_round() {
        let bot_ability = |a: u32, d: u32| {
            let mut g = duel(a, d, rich());
            g.apply(Seat::One, Action::Special { name: SCAN.into() }).unwrap();
            match crate::bots::choose(&g.view(Viewer::Player(Seat::One))) {
                Some(Action::Attack { ability, .. }) => ability,
                other => panic!("Angriff erwartet, nicht {other:?}"),
            }
        };
        assert_eq!(bot_ability(99, 99), None, "99 gegen 99 bleibt auch mit Bonus unentschieden");
        assert_eq!(bot_ability(90, 95), Some(OVERLOAD.to_string()), "90+10 schlägt 95");
        assert_eq!(bot_ability(80, 95), None, "80+10 reicht nicht");
        assert_eq!(bot_ability(96, 95), None, "gewinnt schon ohne");
    }

    #[test]
    fn when_and_condition_are_configurable() {
        let cfg = ChaosConfig { overload_when: When::Both, shield_when: When::Both, ..rich() };
        let mut g = duel(50, 45, cfg);
        let v = g.view(Viewer::Player(Seat::One));
        let AllowedAction::Attack { abilities, .. } = &v.allowed[0] else { panic!() };
        assert_eq!(abilities, &vec![OVERLOAD.to_string(), SHIELD.to_string()]);
        attack(&mut g, None).unwrap();
        // Verteidiger dreht die Runde mit Rapidfire
        let ev = defend(&mut g, Some(OVERLOAD)).unwrap();
        assert!(ev.iter().any(|e| matches!(e, Event::Battle { winner: Some(Seat::Two), values: [50, 55], .. })));

        let cfg = ChaosConfig { overload_condition: Condition::Behind, ..rich() };
        let mut g = duel(50, 50, cfg);
        assert_eq!(attack(&mut g, Some(OVERLOAD)), Err(RuleError::ActionNotAllowed), "0:0 – nicht hinten");
        g.inner.t.side_mut(Seat::Two).score = 1;
        assert!(attack(&mut g, Some(OVERLOAD)).is_ok(), "0:1 – hinten");
    }
}

/// Balance-Bericht: `cargo test --release --lib balance_report -- --ignored --nocapture`
#[cfg(test)]
mod balance {
    use crate::bots;
    use crate::engine::testutil::deck;
    use crate::engine::{CardTemplate, Event, Seat, Viewer};
    use crate::modes::Registry;

    struct Stats {
        starter_wins: u32,
        decided: u32,
        comebacks: u32,
        trailing: u32,
        /// Sieg nach 0:1-Rückstand / Partien mit 0:1
        comebacks1: u32,
        trailing1: u32,
        stronger_wins: u32,
        rounds: usize,
        uses: std::collections::BTreeMap<String, u32>,
    }

    fn strength(d: &[CardTemplate]) -> u32 {
        d.iter().map(|c| c.stats.iter().map(|s| s.value).max().unwrap_or(0)).sum()
    }

    fn run(mode: &str, same_decks: bool, n: u64) -> Stats {
        run_with(mode, same_decks, n, serde_json::json!({}))
    }

    fn run_with(mode: &str, same_decks: bool, n: u64, cfg: serde_json::Value) -> Stats {
        let reg = Registry::from_config(&[(mode.to_string(), cfg)].into_iter().collect()).unwrap();
        let mut st = Stats {
            starter_wins: 0,
            decided: 0,
            comebacks: 0,
            trailing: 0,
            comebacks1: 0,
            trailing1: 0,
            stronger_wins: 0,
            rounds: 0,
            uses: Default::default(),
        };
        for seed in 0..n {
            let d1 = deck(20, (seed % 7 + 1) as u32);
            let d2 = if same_decks { d1.clone() } else { deck(20, (seed % 5 + 11) as u32) };
            let stronger = if strength(&d1) >= strength(&d2) { Seat::One } else { Seat::Two };
            let mut g = reg.get(mode).unwrap().create([d1, d2], seed).unwrap();
            let starter = g.view(Viewer::Spectator).turn;
            let mut behind: Option<Seat> = None;
            let mut behind1: Option<Seat> = None;
            while g.outcome().is_none() {
                for seat in Seat::BOTH {
                    if let Some(a) = bots::choose(&g.view(Viewer::Player(seat))) {
                        for ev in g.apply(seat, a).unwrap() {
                            if let Event::AbilityUsed { ability, .. } = ev {
                                *st.uses.entry(ability).or_default() += 1;
                            }
                        }
                        break;
                    }
                }
                let s = g.scores();
                if behind1.is_none() && s[0] + s[1] == 1 {
                    behind1 = Some(if s[0] < s[1] { Seat::One } else { Seat::Two });
                }
                if behind.is_none() && s[0] + s[1] == 2 && s[0] != s[1] {
                    behind = Some(if s[0] < s[1] { Seat::One } else { Seat::Two });
                }
            }
            st.rounds += g.log().len();
            if let Some(w) = g.outcome().unwrap().winner {
                st.decided += 1;
                st.starter_wins += (w == starter) as u32;
                st.stronger_wins += (w == stronger) as u32;
                if let Some(b) = behind {
                    st.trailing += 1;
                    st.comebacks += (b == w) as u32;
                }
                if let Some(b) = behind1 {
                    st.trailing1 += 1;
                    st.comebacks1 += (b == w) as u32;
                }
            }
        }
        st
    }

    fn pct(a: u32, b: u32) -> f64 {
        100.0 * a as f64 / b.max(1) as f64
    }

    /// Wer setzt welche Fähigkeit in welcher Lage ein, und gewinnt er die Runde?
    #[test]
    #[ignore]
    fn ability_report() {
        let reg = Registry::from_config(&Default::default()).unwrap();
        let mut stats = std::collections::BTreeMap::<String, (u32, u32)>::new();
        let mut energy_at_0_2 = (0u32, 0u32, 0u32);
        for seed in 0..3000u64 {
            let d = deck(20, (seed % 7 + 1) as u32);
            let mut g = reg.get("chaos").unwrap().create([d.clone(), d], seed).unwrap();
            let mut seen = false;
            while g.outcome().is_none() {
                for seat in Seat::BOTH {
                    let Some(a) = bots::choose(&g.view(Viewer::Player(seat))) else { continue };
                    let sc = g.scores();
                    let lage = match sc[seat.index()].cmp(&sc[seat.other().index()]) {
                        std::cmp::Ordering::Greater => "führend",
                        std::cmp::Ordering::Less => "hinten",
                        std::cmp::Ordering::Equal => "gleich",
                    };
                    let evs = g.apply(seat, a).unwrap();
                    let used: Vec<String> = evs
                        .iter()
                        .filter_map(|e| match e {
                            Event::AbilityUsed { seat: s, ability } if *s == seat => Some(ability.clone()),
                            _ => None,
                        })
                        .collect();
                    let won = evs.iter().find_map(|e| match e {
                        Event::Battle { winner, blocked, .. } => Some(*winner == Some(seat) || (*blocked && *winner != Some(seat))),
                        _ => None,
                    });
                    for u in used {
                        let e = stats.entry(format!("{u:9} {lage}")).or_default();
                        e.0 += 1;
                        e.1 += won.unwrap_or(false) as u32;
                    }
                    break;
                }
                let s = g.scores();
                if !seen && (s == [0, 2] || s == [2, 0]) {
                    seen = true;
                    let v = g.view(Viewer::Spectator);
                    let behind = if s[0] < s[1] { 0 } else { 1 };
                    energy_at_0_2.0 += 1;
                    energy_at_0_2.1 += v.extra["energy"][behind].as_u64().unwrap() as u32;
                    energy_at_0_2.2 += v.extra["energy"][1 - behind].as_u64().unwrap() as u32;
                }
            }
        }
        for (k, (n, w)) in &stats {
            println!("{k:20} {n:6}× | Runde gewonnen/geblockt danach: {:.0}%", 100.0 * *w as f64 / *n as f64);
        }
        let (n, b, l) = energy_at_0_2;
        println!("Energie bei 0:2 – hinten Ø {:.2}, vorne Ø {:.2} ({n} Fälle)", b as f64 / n as f64, l as f64 / n as f64);
    }

    /// Energie-Varianten mit großer Stichprobe (Entscheidung E1 in PLAN.md):
    /// `BALANCE_N=40000 cargo test --release --lib energy_report -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn energy_report() {
        let n: u64 = std::env::var("BALANCE_N").ok().and_then(|v| v.parse().ok()).unwrap_or(20_000);
        let classic = run("classic", true, n);
        let classic_diff = run("classic", false, n);
        let line = |label: &str, same: &Stats, diff: &Stats| {
            println!(
                "{label:31} Startspieler {:5.1}% | nach 0:1 {:5.1}% | nach 0:2 {:5.1}% ({:5}) | stärkeres Deck {:5.1}% | Ø Runden {:4.1} | {:?}",
                pct(same.starter_wins, same.decided),
                pct(same.comebacks1, same.trailing1),
                pct(same.comebacks, same.trailing),
                same.trailing,
                pct(diff.stronger_wins, diff.decided),
                same.rounds as f64 / n as f64,
                same.uses.iter().map(|(k, v)| format!("{k} {:.1}", *v as f64 / n as f64)).collect::<Vec<_>>()
            )
        };
        println!("{n} Partien je Variante");
        line("Classic", &classic, &classic_diff);
        for (label, cfg) in [
            ("Adventure Standard (+1)", serde_json::json!({})),
            ("+2/Punkt", serde_json::json!({ "energy_per_point_conceded": 2 })),
            ("+2/Punkt, max 4", serde_json::json!({ "energy_per_point_conceded": 2, "max_energy": 4 })),
            ("+2/Punkt, Start 0", serde_json::json!({ "energy_per_point_conceded": 2, "start_energy": 0 })),
            ("+2/Punkt, Schild 3", serde_json::json!({ "energy_per_point_conceded": 2, "shield_cost": 3 })),
            ("+2/Punkt, Schild nicht führend", serde_json::json!({ "energy_per_point_conceded": 2, "shield_condition": "not_leading" })),
            ("+3/Punkt", serde_json::json!({ "energy_per_point_conceded": 3 })),
        ] {
            let same = run_with("chaos", true, n, cfg.clone());
            let diff = run_with("chaos", false, n, cfg);
            line(label, &same, &diff);
        }
    }

    /// Ausgleich für den zweiten Spieler (Startvorteil):
    /// `BALANCE_N=20000 cargo test --release --lib second_player_report -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn second_player_report() {
        let n: u64 = std::env::var("BALANCE_N").ok().and_then(|v| v.parse().ok()).unwrap_or(20_000);
        let line = |label: &str, same: &Stats, diff: &Stats| {
            println!(
                "{label:36} Startspieler {:5.1}% | nach 0:1 {:5.1}% | nach 0:2 {:5.1}% ({:5}) | stärkeres Deck {:5.1}% | Ø Runden {:4.1}",
                pct(same.starter_wins, same.decided),
                pct(same.comebacks1, same.trailing1),
                pct(same.comebacks, same.trailing),
                same.trailing,
                pct(diff.stronger_wins, diff.decided),
                same.rounds as f64 / n as f64,
            )
        };
        println!("{n} Partien je Variante");
        for (label, cfg) in
            [("Classic", serde_json::json!({})), ("Classic, 2. Spieler +1 Karte", serde_json::json!({ "second_player_extra_cards": 1 }))]
        {
            line(label, &run_with("classic", true, n, cfg.clone()), &run_with("classic", false, n, cfg));
        }
        let e2 = |extra: serde_json::Value| {
            let mut base = serde_json::json!({ "energy_per_point_conceded": 2 });
            base.as_object_mut().unwrap().extend(extra.as_object().unwrap().clone());
            base
        };
        for (label, cfg) in [
            ("A +2/Punkt", e2(serde_json::json!({}))),
            ("A +2, Start 0", e2(serde_json::json!({ "start_energy": 0 }))),
            ("A +2, 2. Spieler +1 Energie", e2(serde_json::json!({ "second_player_energy": 1 }))),
            ("A +2, 2. Spieler +2 Energie", e2(serde_json::json!({ "second_player_energy": 2 }))),
            ("A +2, Start 0, 2. +1 Energie", e2(serde_json::json!({ "start_energy": 0, "second_player_energy": 1 }))),
            ("A +2, Start 0, 2. +2 Energie", e2(serde_json::json!({ "start_energy": 0, "second_player_energy": 2 }))),
            ("A +2, 2. Spieler +1 Karte", e2(serde_json::json!({ "second_player_extra_cards": 1 }))),
            ("A +2, Start 0, 2. +1 Karte", e2(serde_json::json!({ "start_energy": 0, "second_player_extra_cards": 1 }))),
        ] {
            let same = run_with("chaos", true, n, cfg.clone());
            let diff = run_with("chaos", false, n, cfg);
            line(label, &same, &diff);
        }
    }

    #[test]
    #[ignore]
    fn balance_report() {
        let n = 4000;
        for mode in ["classic", "chaos"] {
            let same = run(mode, true, n);
            let diff = run(mode, false, n);
            println!(
                "{mode:8} gleiche Decks: Startspieler {:.1}% | Wende nach 0:2 {:.1}% ({}) | Ø Runden {:.1} || ungleiche Decks: stärkeres Deck gewinnt {:.1}% || Fähigkeiten/Spiel {:?}",
                pct(same.starter_wins, same.decided),
                pct(same.comebacks, same.trailing),
                same.trailing,
                same.rounds as f64 / n as f64,
                pct(diff.stronger_wins, diff.decided),
                same.uses.iter().map(|(k, v)| format!("{k} {:.2}", *v as f64 / n as f64)).collect::<Vec<_>>()
            );
        }
        // Varianten zum Vergleich (nur Chaos, gleiche Decks)
        for (label, cfg) in [
            ("Scan immer", serde_json::json!({ "scan_condition": "always" })),
            ("Schild 1", serde_json::json!({ "shield_cost": 1 })),
            ("Schild 3", serde_json::json!({ "shield_cost": 3 })),
            ("Schild nicht führend", serde_json::json!({ "shield_condition": "not_leading" })),
            ("Rapidfire +20", serde_json::json!({ "overload_bonus": 20 })),
            ("Energie +2/Punkt", serde_json::json!({ "energy_per_point_conceded": 2 })),
            ("Start 0 Energie", serde_json::json!({ "start_energy": 0 })),
        ] {
            let st = run_with("chaos", true, n, cfg);
            println!(
                "  chaos {label:16} Startspieler {:.1}% | Wende nach 0:2 {:.1}% ({}) | Fähigkeiten/Spiel {:?}",
                pct(st.starter_wins, st.decided),
                pct(st.comebacks, st.trailing),
                st.trailing,
                st.uses.iter().map(|(k, v)| format!("{k} {:.2}", *v as f64 / n as f64)).collect::<Vec<_>>()
            );
        }
    }
}

#[cfg(test)]
mod scan_rule {
    use super::*;
    use crate::engine::testutil::card;

    #[test]
    fn only_the_trailing_player_may_scan() {
        let mut t =
            Table::new([(0..8).map(|i| card(i, 50)).collect(), (100..108).map(|i| card(i, 50)).collect()], 1, Phase::Mulligan).unwrap();
        for s in Seat::BOTH {
            t.draw(s, 3);
        }
        let mut g = ChaosGame::new(ChaosConfig::default(), t);
        g.apply(Seat::One, Action::Mulligan { card_ids: vec![] }).unwrap();
        g.apply(Seat::Two, Action::Mulligan { card_ids: vec![] }).unwrap();
        g.inner.t.turn = Seat::One;
        let can_scan = |g: &ChaosGame| {
            g.view(Viewer::Player(Seat::One)).allowed.iter().any(|a| matches!(a, AllowedAction::Special { name } if name == SCAN))
        };

        assert!(!can_scan(&g), "0:0 – niemand liegt hinten");
        g.inner.t.side_mut(Seat::Two).score = 1;
        assert!(can_scan(&g), "0:1 – Seat One liegt hinten");
        g.apply(Seat::One, Action::Special { name: SCAN.into() }).unwrap();
        g.inner.t.side_mut(Seat::One).score = 2;
        assert!(!can_scan(&g), "führend – kein Scan");
    }
}
