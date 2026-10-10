//! Chaos v2: Classic + Energie + drei Fähigkeiten (siehe PLAN.md, „Chaos v2“).
//!
//! - Energie: Start 1, max. 3, +1 wenn der Gegner einen Punkt macht (Aufholmechanik)
//! - Scan (1, nur wer hinten liegt): Angreifer sieht vor dem Angriff die gegnerische Hand
//! - Rapidfire (intern `overload`, 1): eigene Karte +10 in dieser Runde (Angreifer sichtbar / Verteidiger)
//! - Schild (2): verliert man die Runde, bekommt der Gegner keinen Punkt
//!
//! Baut auf `ClassicGame` auf – die Grundregeln stehen nur dort.

use std::sync::Arc;

use serde::Deserialize;
use serde_json::json;

use super::classic::{BattleMods, ClassicConfig, ClassicGame};
use crate::engine::table::Table;
use crate::engine::{
    Action, AllowedAction, CardTemplate, Event, Game, GameMode, GameView, ModeInfo, Outcome, Phase,
    RoundRecord, RuleError, Seat, SetupError, Viewer,
};

pub const SCAN: &str = "scan";
pub const OVERLOAD: &str = "overload";
pub const SHIELD: &str = "shield";
pub const EXPEDITION: &str = "expedition";

/// Mögliche Ergebnisse einer Expedition (wie in pr0game)
pub const EXPEDITION_RESULTS: [&str; 6] = ["nothing", "resources", "ships", "pirates", "aliens", "black_hole"];

/// Gewichte der Expeditions-Ergebnisse (relativ, müssen nicht 100 ergeben)
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct ExpeditionWeights {
    pub nothing: u32,
    /// Ressourcenfund: +Energie
    pub resources: u32,
    /// Schiffsfund: zusätzliche Karte(n) ziehen
    pub ships: u32,
    /// Piraten: −Energie
    pub pirates: u32,
    /// Aliens: eine zufällige Handkarte zerstört
    pub aliens: u32,
    /// Schwarzes Loch: ganze Hand zerstört, neu ziehen
    pub black_hole: u32,
}

impl Default for ExpeditionWeights {
    fn default() -> Self {
        Self { nothing: 30, resources: 25, ships: 10, pirates: 15, aliens: 12, black_hole: 8 }
    }
}

impl ExpeditionWeights {
    fn list(&self) -> [u32; 6] {
        [self.nothing, self.resources, self.ships, self.pirates, self.aliens, self.black_hole]
    }
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct ChaosConfig {
    pub max_score: u32,
    pub hand_size: usize,
    pub start_energy: u32,
    pub max_energy: u32,
    /// Energie, wenn der Gegner einen Punkt macht
    pub energy_per_point_conceded: u32,
    pub scan_cost: u32,
    pub overload_cost: u32,
    pub overload_bonus: u32,
    pub shield_cost: u32,
    /// Schild nur, wenn man nicht führt (reines Aufholwerkzeug)
    pub shield_only_if_not_leading: bool,
    /// Scan nur, wenn man hinten liegt (bei Gleichstand nicht) – Aufholwerkzeug
    pub scan_only_if_behind: bool,
    /// Expedition: einmal pro Spiel, vor dem eigenen Angriff, kostet nichts
    pub expedition_enabled: bool,
    pub expedition_weights: ExpeditionWeights,
    pub expedition_resources_energy: u32,
    pub expedition_pirates_energy: u32,
    pub expedition_ships_cards: usize,
}

impl Default for ChaosConfig {
    fn default() -> Self {
        Self {
            max_score: 5,
            hand_size: 3,
            start_energy: 1,
            max_energy: 3,
            energy_per_point_conceded: 1,
            // Werte per Simulation geprüft (balance_report), siehe PLAN.md „Chaos v2“
            scan_cost: 1,
            overload_cost: 1,
            overload_bonus: 10,
            shield_cost: 2,
            shield_only_if_not_leading: false,
            scan_only_if_behind: true,
            expedition_enabled: true,
            expedition_weights: ExpeditionWeights::default(),
            expedition_resources_energy: 2,
            expedition_pirates_energy: 1,
            expedition_ships_cards: 1,
        }
    }
}

pub fn build(cfg: &serde_json::Value) -> Result<Arc<dyn GameMode>, SetupError> {
    let cfg: ChaosConfig = serde_json::from_value(cfg.clone())
        .map_err(|e| SetupError::InvalidConfig(format!("chaos: {e}")))?;
    if cfg.max_score == 0 || cfg.hand_size == 0 || cfg.max_energy == 0 {
        return Err(SetupError::InvalidConfig("chaos: max_score, hand_size und max_energy müssen > 0 sein".into()));
    }
    if cfg.expedition_enabled && cfg.expedition_weights.list().iter().sum::<u32>() == 0 {
        return Err(SetupError::InvalidConfig("chaos: Expeditions-Gewichte dürfen nicht alle 0 sein".into()));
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
            description: "Classic mit Energie und Fähigkeiten: Scan, Rapidfire, Schild, Expedition.",
        }
    }

    fn create(&self, decks: [Vec<CardTemplate>; 2], seed: u64) -> Result<Box<dyn Game>, SetupError> {
        let mut t = Table::new(decks, seed, Phase::Mulligan)?;
        for seat in Seat::BOTH {
            t.draw(seat, self.cfg.hand_size);
        }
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
    /// Wer seine (einmalige) Expedition schon hatte
    expedition_used: [bool; 2],
}

impl ChaosGame {
    pub(crate) fn new(cfg: ChaosConfig, t: Table) -> Self {
        let classic = ClassicConfig { max_score: cfg.max_score, hand_size: cfg.hand_size };
        Self {
            inner: ClassicGame::new(classic, t),
            energy: [cfg.start_energy; 2],
            cfg,
            mods: BattleMods::default(),
            used: [None; 2],
            scanned: [false; 2],
            expedition_used: [false; 2],
        }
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
        match ability {
            SHIELD => !(self.cfg.shield_only_if_not_leading && self.leading(seat)),
            SCAN => !self.cfg.scan_only_if_behind || self.behind(seat),
            _ => true,
        }
    }

    /// Prüft eine mit Angriff/Konter eingesetzte Fähigkeit (ohne etwas zu ändern).
    fn check_battle_ability(&self, seat: Seat, ability: &Option<String>) -> Result<Option<&'static str>, RuleError> {
        let Some(name) = ability else { return Ok(None) };
        let ability = match name.as_str() {
            OVERLOAD => OVERLOAD,
            SHIELD => SHIELD,
            _ => return Err(RuleError::UnknownAbility(name.clone())),
        };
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

    fn can_expedition(&self, seat: Seat) -> bool {
        let t = &self.inner.t;
        self.cfg.expedition_enabled
            && !self.expedition_used[seat.index()]
            && t.phase == Phase::Attack
            && t.turn == seat
            && t.outcome.is_none()
    }

    fn roll_expedition(&mut self) -> &'static str {
        use rand::Rng;
        let weights = self.cfg.expedition_weights.list();
        let total: u32 = weights.iter().sum();
        let mut roll = self.inner.t.rng.gen_range(0..total);
        for (result, weight) in EXPEDITION_RESULTS.iter().zip(weights) {
            if roll < weight {
                return result;
            }
            roll -= weight;
        }
        "nothing"
    }

    /// Expedition: zufälliges Ereignis (serverseitig, mit dem Spiel-RNG).
    fn expedition(&mut self, seat: Seat) -> Result<Vec<Event>, RuleError> {
        use rand::Rng;
        if !self.cfg.expedition_enabled {
            return Err(RuleError::UnknownAbility(EXPEDITION.into()));
        }
        self.inner.t.ensure_phase(Phase::Attack)?;
        self.inner.t.ensure_turn(seat)?;
        if self.expedition_used[seat.index()] {
            return Err(RuleError::AlreadyUsed);
        }
        self.expedition_used[seat.index()] = true;
        let result = self.roll_expedition();
        let i = seat.index();
        let mut events = vec![
            Event::AbilityUsed { seat, ability: EXPEDITION.into() },
            Event::Expedition { seat, result: result.into() },
        ];
        let max_energy = self.cfg.max_energy;
        let t = &mut self.inner.t;
        match result {
            "resources" => self.energy[i] = (self.energy[i] + self.cfg.expedition_resources_energy).min(max_energy),
            "pirates" => self.energy[i] = self.energy[i].saturating_sub(self.cfg.expedition_pirates_energy),
            "ships" => {
                let count = t.draw(seat, self.cfg.expedition_ships_cards);
                if count > 0 {
                    events.push(Event::CardsDrawn { seat, count });
                }
            }
            "aliens" => {
                let len = t.sides[i].hand.len();
                if len > 0 {
                    let k = t.rng.gen_range(0..len);
                    t.sides[i].hand.remove(k);
                }
            }
            "black_hole" => {
                // Totalverlust: ganze Hand weg, gleich viele Karten neu ziehen (soweit möglich)
                let lost = t.sides[i].hand.len();
                t.sides[i].hand.clear();
                let count = t.draw(seat, lost);
                if count > 0 {
                    events.push(Event::CardsDrawn { seat, count });
                }
            }
            _ => {}
        }
        // Der Angreifer braucht mindestens eine Karte – sonst nachziehen oder Spielende
        if t.sides[i].hand.is_empty() {
            let count = t.draw(seat, 1);
            if count > 0 {
                events.push(Event::CardsDrawn { seat, count });
            } else {
                let outcome = Outcome::by_score(t.scores(), crate::engine::EndReason::OutOfCards);
                events.extend(t.finish(outcome));
            }
        }
        Ok(events)
    }

    /// Chancen in Prozent (für die Anzeige)
    fn expedition_chances(&self) -> serde_json::Value {
        let weights = self.cfg.expedition_weights.list();
        let total = weights.iter().sum::<u32>().max(1) as f64;
        let map: serde_json::Map<String, serde_json::Value> = EXPEDITION_RESULTS
            .iter()
            .zip(weights)
            .map(|(r, w)| (r.to_string(), json!((w as f64 * 100.0 / total).round())))
            .collect();
        serde_json::Value::Object(map)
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
                    AllowedAction::Attack { card_ids, abilities: self.affordable(seat, &[OVERLOAD, SHIELD]) }
                }
                AllowedAction::Defend { card_ids, .. } => {
                    AllowedAction::Defend { card_ids, abilities: self.affordable(seat, &[OVERLOAD, SHIELD]) }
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
        if self.can_expedition(seat) {
            allowed.push(AllowedAction::Special { name: EXPEDITION.into() });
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
            Action::Special { name } if name == EXPEDITION => self.expedition(seat),
            Action::Special { name } => Err(RuleError::UnknownAbility(name)),
            Action::Attack { card_id, stat, ability } => {
                let ability = self.check_battle_ability(seat, &ability)?;
                let mut events = self.inner.attack(seat, card_id, stat)?;
                if let Some(a) = ability {
                    self.spend(seat, a, &mut events);
                }
                Ok(events)
            }
            Action::Defend { card_id, ability } => {
                let ability = self.check_battle_ability(seat, &ability)?;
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
            // öffentlich: in dieser Runde eingesetzte Fähigkeiten
            "used": self.used,
            // nur für den Betrachter: sieht er gerade die Gegnerhand per Scan?
            "scanning": scanning,
            "expedition": {
                "enabled": self.cfg.expedition_enabled,
                "used": self.expedition_used,
                "chances": self.expedition_chances(),
                "resources_energy": self.cfg.expedition_resources_energy,
                "pirates_energy": self.cfg.expedition_pirates_energy,
                "ships_cards": self.cfg.expedition_ships_cards,
            },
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
        ChaosConfig { start_energy: 3, scan_only_if_behind: false, ..Default::default() }
    }

    #[test]
    fn overload_turns_a_loss_into_a_win() {
        let mut g = duel(50, 45, rich());
        attack(&mut g, None).unwrap();
        let ev = defend(&mut g, Some(OVERLOAD)).unwrap();
        assert!(matches!(ev[0], Event::AbilityUsed { seat: Seat::Two, .. }));
        assert!(ev.iter().any(|e| matches!(e, Event::Battle { winner: Some(Seat::Two), values: [50, 55], .. })));
        assert_eq!(g.inner.t.scores(), [0, 1]);
        assert_eq!(g.energy[1], 2, "3 − 1 Energie");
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
        assert_eq!(g.energy, [1, 2], "Verlierer +1");
    }

    #[test]
    fn costs_and_limits_are_enforced() {
        let mut g = duel(50, 50, ChaosConfig::default()); // 1 Energie
        assert_eq!(attack(&mut g, Some(SHIELD)), Err(RuleError::NotEnoughEnergy));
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
        attack(&mut g, Some(SHIELD)).unwrap();
        let v = g.view(Viewer::Player(Seat::Two));
        assert_eq!(v.extra["used"][0], SHIELD);
        assert_eq!(v.allowed.len(), 1);
        let AllowedAction::Defend { abilities, .. } = &v.allowed[0] else { panic!() };
        assert_eq!(abilities, &vec![OVERLOAD.to_string(), SHIELD.to_string()]);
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
        let mut st = Stats { starter_wins: 0, decided: 0, comebacks: 0, trailing: 0, stronger_wins: 0, rounds: 0, uses: Default::default() };
        for seed in 0..n {
            let d1 = deck(20, (seed % 7 + 1) as u32);
            let d2 = if same_decks { d1.clone() } else { deck(20, (seed % 5 + 11) as u32) };
            let stronger = if strength(&d1) >= strength(&d2) { Seat::One } else { Seat::Two };
            let mut g = reg.get(mode).unwrap().create([d1, d2], seed).unwrap();
            let starter = g.view(Viewer::Spectator).turn;
            let mut behind: Option<Seat> = None;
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
                    let used: Vec<String> = evs.iter().filter_map(|e| match e { Event::AbilityUsed { seat: s, ability } if *s == seat => Some(ability.clone()), _ => None }).collect();
                    let won = evs.iter().find_map(|e| match e { Event::Battle { winner, blocked, .. } => Some(*winner == Some(seat) || (*blocked && *winner != Some(seat))), _ => None });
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
            ("Scan immer", serde_json::json!({ "scan_only_if_behind": false })),
            ("Scan immer, Schild 3", serde_json::json!({ "scan_only_if_behind": false, "shield_cost": 3 })),
            ("Schild 3", serde_json::json!({ "shield_cost": 3 })),
        ] {
            let st = run_with("chaos", true, n, cfg);
            println!(
                "  chaos {label:16} Startspieler {:.1}% | Wende nach 0:2 {:.1}% ({}) | Fähigkeiten/Spiel {:?}",
                pct(st.starter_wins, st.decided), pct(st.comebacks, st.trailing), st.trailing,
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
        let mut t = Table::new([(0..8).map(|i| card(i, 50)).collect(), (100..108).map(|i| card(i, 50)).collect()], 1, Phase::Mulligan).unwrap();
        for s in Seat::BOTH {
            t.draw(s, 3);
        }
        let mut g = ChaosGame::new(ChaosConfig::default(), t);
        g.apply(Seat::One, Action::Mulligan { card_ids: vec![] }).unwrap();
        g.apply(Seat::Two, Action::Mulligan { card_ids: vec![] }).unwrap();
        g.inner.t.turn = Seat::One;
        let can_scan = |g: &ChaosGame| g.view(Viewer::Player(Seat::One)).allowed.iter().any(|a| matches!(a, AllowedAction::Special { name } if name == SCAN));

        assert!(!can_scan(&g), "0:0 – niemand liegt hinten");
        g.inner.t.side_mut(Seat::Two).score = 1;
        assert!(can_scan(&g), "0:1 – Seat One liegt hinten");
        g.apply(Seat::One, Action::Special { name: SCAN.into() }).unwrap();
        g.inner.t.side_mut(Seat::One).score = 2;
        assert!(!can_scan(&g), "führend – kein Scan");
    }
}

#[cfg(test)]
mod expedition {
    use super::*;
    use crate::engine::testutil::card;

    fn game(weights: ExpeditionWeights, deck_size: u32) -> ChaosGame {
        let cfg = ChaosConfig { expedition_weights: weights, ..Default::default() };
        let decks = [(0..deck_size).map(|i| card(i, 50)).collect(), (100..100 + deck_size).map(|i| card(i, 50)).collect()];
        let mut t = Table::new(decks, 7, Phase::Mulligan).unwrap();
        for s in Seat::BOTH {
            t.draw(s, 3);
        }
        let mut g = ChaosGame::new(cfg, t);
        g.apply(Seat::One, Action::Mulligan { card_ids: vec![] }).unwrap();
        g.apply(Seat::Two, Action::Mulligan { card_ids: vec![] }).unwrap();
        g.inner.t.turn = Seat::One;
        g
    }

    fn only(result: &str) -> ExpeditionWeights {
        let mut w = ExpeditionWeights { nothing: 0, resources: 0, ships: 0, pirates: 0, aliens: 0, black_hole: 0 };
        match result {
            "nothing" => w.nothing = 1,
            "resources" => w.resources = 1,
            "ships" => w.ships = 1,
            "pirates" => w.pirates = 1,
            "aliens" => w.aliens = 1,
            _ => w.black_hole = 1,
        }
        w
    }

    fn go(g: &mut ChaosGame) -> Vec<Event> {
        g.apply(Seat::One, Action::Special { name: EXPEDITION.into() }).unwrap()
    }

    #[test]
    fn each_result_does_what_it_says() {
        let mut g = game(only("resources"), 10);
        go(&mut g);
        assert_eq!(g.energy[0], 3, "1 + 2");

        let mut g = game(only("pirates"), 10);
        go(&mut g);
        assert_eq!(g.energy[0], 0, "1 − 1");

        let mut g = game(only("ships"), 10);
        go(&mut g);
        assert_eq!(g.inner.t.side(Seat::One).hand.len(), 4);

        let mut g = game(only("aliens"), 10);
        go(&mut g);
        assert_eq!(g.inner.t.side(Seat::One).hand.len(), 2);
        assert_eq!(g.inner.t.side(Seat::One).deck.len(), 7, "zerstört, nicht zurück ins Deck");

        let mut g = game(only("black_hole"), 10);
        let before: Vec<_> = g.inner.t.side(Seat::One).hand.iter().map(|c| c.id).collect();
        let ev = go(&mut g);
        assert!(ev.iter().any(|e| matches!(e, Event::Expedition { result, .. } if result == "black_hole")));
        let after: Vec<_> = g.inner.t.side(Seat::One).hand.iter().map(|c| c.id).collect();
        assert_eq!(after.len(), 3, "neu gezogen");
        assert!(after.iter().all(|id| !before.contains(id)), "ganz neue Hand");
        assert_eq!(g.inner.t.side(Seat::One).deck.len(), 4);
    }

    #[test]
    fn once_per_game_and_only_before_own_attack() {
        let mut g = game(only("nothing"), 10);
        assert_eq!(g.apply(Seat::Two, Action::Special { name: EXPEDITION.into() }), Err(RuleError::NotYourTurn));
        go(&mut g);
        assert_eq!(g.apply(Seat::One, Action::Special { name: EXPEDITION.into() }), Err(RuleError::AlreadyUsed));
        let allowed = g.view(Viewer::Player(Seat::One)).allowed;
        assert!(!allowed.iter().any(|a| matches!(a, AllowedAction::Special { name } if name == EXPEDITION)));
    }

    #[test]
    fn black_hole_with_empty_deck_ends_game_instead_of_hanging() {
        let mut g = game(only("black_hole"), 3); // Deck leer nach der Starthand
        let ev = go(&mut g);
        assert!(g.outcome().is_some(), "ohne Karten endet das Spiel");
        assert!(ev.iter().any(|e| matches!(e, Event::GameOver { .. })));
    }

    #[test]
    fn chances_are_shown_in_percent() {
        let g = game(ExpeditionWeights::default(), 10);
        let v = g.view(Viewer::Player(Seat::One));
        assert_eq!(v.extra["expedition"]["chances"]["black_hole"], 8.0);
        assert_eq!(v.extra["expedition"]["chances"]["ships"], 10.0);
    }
}
