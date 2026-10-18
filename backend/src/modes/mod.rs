//! Spielmodi. Einen neuen Modus hinzufügen:
//! 1. Datei `modes/<id>.rs` mit `pub fn build(&serde_json::Value) -> Result<Arc<dyn GameMode>, SetupError>`
//! 2. Eine Zeile in `MODES` unten
//! 3. Optional Parameter in `settings.toml` unter `[modes.<id>]`

pub mod chaos;
pub mod classic;
pub mod draft;
pub mod series;
pub mod supertrumpf;

use std::collections::BTreeMap;
use std::sync::Arc;

use crate::engine::{GameMode, ModeInfo, SetupError};

type Builder = fn(&serde_json::Value) -> Result<Arc<dyn GameMode>, SetupError>;

/// Alle bekannten Modi, in Anzeigereihenfolge.
const MODES: &[(&str, Builder)] =
    &[("classic", classic::build), ("supertrumpf", supertrumpf::build), ("chaos", chaos::build), ("draft", draft::build)];

/// Die aktivierten Modi mit ihrer Konfiguration.
pub struct Registry {
    modes: Vec<(&'static str, Arc<dyn GameMode>)>,
}

impl Registry {
    /// `config` = Inhalt von `[modes]` aus den Settings, z.B.
    /// `{"classic": {"max_score": 5}, "supertrumpf": {"enabled": false}}`.
    /// Fehlende Einträge = Modus aktiv mit Standardwerten.
    pub fn from_config(config: &BTreeMap<String, serde_json::Value>) -> Result<Self, SetupError> {
        if let Some(unknown) = config.keys().find(|k| !MODES.iter().any(|(id, _)| id == k)) {
            return Err(SetupError::InvalidConfig(format!("unbekannter Modus „{unknown}“")));
        }

        let mut modes = Vec::new();
        for (id, build) in MODES {
            let mut cfg = config.get(*id).cloned().unwrap_or_else(|| serde_json::json!({}));
            let enabled = match cfg.as_object_mut().and_then(|o| o.remove("enabled")) {
                None => true,
                Some(serde_json::Value::Bool(b)) => b,
                Some(_) => return Err(SetupError::InvalidConfig(format!("{id}: enabled muss true/false sein"))),
            };
            if enabled {
                modes.push((*id, build(&cfg)?));
            }
        }
        Ok(Self { modes })
    }

    pub fn get(&self, id: &str) -> Option<Arc<dyn GameMode>> {
        self.modes.iter().find(|(m, _)| *m == id).map(|(_, mode)| mode.clone())
    }

    pub fn list(&self) -> Vec<ModeInfo> {
        self.modes.iter().map(|(_, m)| m.info()).collect()
    }
}

/// Standardwerte aller Modi im Format von `[modes]` (für das Dev-Panel)
pub fn defaults() -> serde_json::Value {
    let with_enabled = |cfg: serde_json::Value| {
        let mut cfg = cfg;
        cfg["enabled"] = true.into();
        cfg
    };
    serde_json::json!({
        "classic": with_enabled(serde_json::to_value(classic::ClassicConfig::default()).expect("serialisierbar")),
        "supertrumpf": with_enabled(serde_json::to_value(supertrumpf::SupertrumpfConfig::default()).expect("serialisierbar")),
        "chaos": with_enabled(serde_json::to_value(chaos::ChaosConfig::default()).expect("serialisierbar")),
        "draft": with_enabled(serde_json::to_value(draft::DraftConfig::default()).expect("serialisierbar")),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::testutil::{deck, random_action};
    use crate::engine::{Seat, Viewer};
    use rand::SeedableRng;
    use rand::rngs::StdRng;

    fn all_modes() -> Registry {
        Registry::from_config(&BTreeMap::new()).unwrap()
    }

    #[test]
    fn registry_ids_match_mode_info() {
        let reg = all_modes();
        for (id, mode) in &reg.modes {
            assert_eq!(*id, mode.info().id);
        }
        assert_eq!(reg.list().len(), MODES.len());
    }

    #[test]
    fn registry_config_handling() {
        let cfg: BTreeMap<String, serde_json::Value> =
            serde_json::from_str(r#"{"supertrumpf": {"enabled": false}, "classic": {"max_score": 3}}"#).unwrap();
        let reg = Registry::from_config(&cfg).unwrap();
        assert!(reg.get("classic").is_some());
        assert!(reg.get("supertrumpf").is_none());

        let bad: BTreeMap<String, serde_json::Value> = serde_json::from_str(r#"{"zauberei": {}}"#).unwrap();
        assert!(Registry::from_config(&bad).is_err());
        let typo: BTreeMap<String, serde_json::Value> = serde_json::from_str(r#"{"classic": {"max_scor": 3}}"#).unwrap();
        assert!(Registry::from_config(&typo).is_err(), "Tippfehler in der Config muss auffallen");
    }

    /// Spielt viele zufällige Partien in jedem Modus und prüft Invarianten:
    /// - jedes Spiel endet
    /// - kein Spieler sieht verdeckte Karten des Gegners
    /// - es gibt immer genau einen Spieler mit erlaubter Aktion, solange das Spiel läuft
    ///   (außer in der Mulligan-Phase, wo beide gleichzeitig dürfen)
    #[test]
    fn random_games_end_and_never_leak_hidden_cards() {
        let reg = all_modes();
        for info in reg.list() {
            let mode = reg.get(info.id).unwrap();
            for seed in 0..300u64 {
                let mut game = mode.create([deck(12, 1), deck(12, 2)], seed).unwrap();
                let mut rng = StdRng::seed_from_u64(seed);
                let mut steps = 0;

                while game.outcome().is_none() {
                    steps += 1;
                    assert!(steps < 2_000, "{}: Spiel {seed} endet nicht", info.id);

                    let spectator = game.view(Viewer::Spectator);
                    for seat in Seat::BOTH {
                        let v = game.view(Viewer::Player(seat));
                        let opp = seat.other();
                        // Einzige erlaubte Ausnahme: Chaos-Scan zeigt dem Scanner die Gegnerhand
                        if v.extra["scanning"] == true {
                            continue;
                        }
                        assert!(v.players[opp.index()].hand.is_none(), "{}: Gegnerhand sichtbar", info.id);
                        let json = serde_json::to_string(&v).unwrap();
                        for c in spectator.players[opp.index()].hand.as_ref().unwrap() {
                            assert!(
                                !json.contains(&format!("\"id\":{}", c.id.0)),
                                "{}: verdeckte Gegnerkarte {:?} in View von {seat:?}",
                                info.id,
                                c.id
                            );
                        }
                    }

                    let actors: Vec<_> = Seat::BOTH.into_iter().filter(|s| !game.view(Viewer::Player(*s)).allowed.is_empty()).collect();
                    assert!(!actors.is_empty(), "{}: Spiel {seed} hängt – niemand darf handeln", info.id);

                    let seat = actors[rand::Rng::gen_range(&mut rng, 0..actors.len())];
                    let action = random_action(&game.view(Viewer::Player(seat)), &mut rng).unwrap();
                    game.apply(seat, action).unwrap_or_else(|e| panic!("{}: erlaubte Aktion abgelehnt: {e}", info.id));
                }

                for seat in Seat::BOTH {
                    assert!(game.view(Viewer::Player(seat)).allowed.is_empty());
                }
            }
        }
    }
}
