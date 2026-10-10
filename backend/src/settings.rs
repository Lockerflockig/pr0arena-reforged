//! Spieleinstellungen, dynamisch geladen. Priorität (höchste zuletzt):
//! 1. Standardwerte im Code (in den Modi)
//! 2. lokale Datei `settings.toml` (optional, `SETTINGS_FILE`)
//! 3. pr0data `/api/getsettings` – überschreibt Feld für Feld
//!
//! Wird regelmäßig neu geladen. Schlägt das Laden fehl, bleibt der letzte gültige Stand.
//! Laufende Spiele behalten ihre Regeln; nur neue Spiele bekommen neue Einstellungen.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::{Arc, RwLock};

use serde_json::{json, Value};

use crate::data::DataSource;
use crate::engine::ModeInfo;
use crate::modes::Registry;

/// Aktuell gültige Einstellungen (unveränderlich, wird als Ganzes ersetzt).
pub struct Snapshot {
    pub registry: Registry,
    pub bots_enabled: bool,
    /// Ausgeschaltete Kartensets (`[sets] name = false`); Karten ohne Set sind immer aktiv
    pub disabled_sets: BTreeSet<String>,
    /// Woher die Werte stammen – fürs Logging/Admin
    pub source: &'static str,
}

impl Snapshot {
    pub fn modes(&self) -> Vec<ModeInfo> {
        self.registry.list()
    }

    pub fn set_enabled(&self, set: Option<&str>) -> bool {
        set.is_none_or(|s| !self.disabled_sets.contains(s))
    }
}

pub struct SettingsStore {
    file: Value,
    current: RwLock<Arc<Snapshot>>,
}

#[derive(Debug, thiserror::Error)]
pub enum SettingsError {
    #[error("Settings-Datei {path}: {msg}")]
    File { path: String, msg: String },
    #[error("ungültige Einstellungen: {0}")]
    Invalid(String),
}

impl SettingsStore {
    /// Lädt die lokale Datei (falls vorhanden). pr0data wird erst mit `refresh` abgefragt.
    pub fn new(file_path: Option<&str>) -> Result<Self, SettingsError> {
        let file = match file_path {
            None => json!({}),
            Some(path) => match std::fs::read_to_string(path) {
                Ok(text) => {
                    let table: toml::Table = text
                        .parse()
                        .map_err(|e: toml::de::Error| SettingsError::File { path: path.into(), msg: e.to_string() })?;
                    serde_json::to_value(table).map_err(|e| SettingsError::File { path: path.into(), msg: e.to_string() })?
                }
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                    tracing::info!("Keine Settings-Datei unter {path} – nur Standardwerte + pr0data");
                    json!({})
                }
                Err(e) => return Err(SettingsError::File { path: path.into(), msg: e.to_string() }),
            },
        };
        let snapshot = build(&file, None, "datei")?;
        Ok(Self { file, current: RwLock::new(Arc::new(snapshot)) })
    }

    pub fn get(&self) -> Arc<Snapshot> {
        self.current.read().expect("settings lock").clone()
    }

    /// Holt die Einstellungen von pr0data und ersetzt den aktuellen Stand.
    /// Bei Fehlern bleibt der bisherige Stand aktiv. Gibt zurück, ob neu geladen wurde.
    pub async fn refresh(&self, data: &dyn DataSource) -> bool {
        let api = match data.settings().await {
            Ok(v) => v,
            Err(e) => {
                tracing::warn!("Einstellungen von pr0data nicht ladbar ({e}) – behalte aktuellen Stand");
                return false;
            }
        };
        match build(&self.file, Some(&api), "pr0data") {
            Ok(snapshot) => {
                tracing::info!(
                    "Einstellungen geladen ({}): Modi {:?}, Bots {}",
                    snapshot.source,
                    snapshot.registry.list().iter().map(|m| m.id).collect::<Vec<_>>(),
                    snapshot.bots_enabled
                );
                *self.current.write().expect("settings lock") = Arc::new(snapshot);
                true
            }
            Err(e) => {
                tracing::error!("Einstellungen von pr0data ungültig ({e}) – behalte aktuellen Stand");
                false
            }
        }
    }
}

/// Übersetzt die pr0data-Antwort in dasselbe Format wie `settings.toml`.
/// Fehlende Felder bleiben weg und werden damit nicht überschrieben.
fn from_pr0data(api: &Value) -> Value {
    let cs = &api["combat_settings"];
    let em = &cs["enabled_modes"];
    let mut out = json!({ "bots": {}, "modes": { "classic": {}, "supertrumpf": {}, "chaos": {} } });
    if !em["ai"].is_null() {
        out["bots"]["enabled"] = em["ai"].clone();
    }
    // Kartensets: { "classic": true, "allstars": false, ... } (noch nicht bei pr0data, aber vorbereitet)
    if cs["enabled_sets"].is_object() {
        out["sets"] = cs["enabled_sets"].clone();
    }

    let mut set_mode = |mode: &str, key: &str, value: &Value| {
        if !value.is_null() {
            out["modes"][mode][key] = value.clone();
        }
    };
    set_mode("classic", "enabled", &em["classic"]);
    set_mode("classic", "max_score", &cs["max_score"]);
    set_mode("classic", "hand_size", &cs["initial_hand_size"]);
    // Chaos nutzt die gemeinsamen Classic-Werte; vom alten Chaos-Block passt nur der Bonus
    set_mode("chaos", "enabled", &em["chaos"]);
    set_mode("chaos", "max_score", &cs["max_score"]);
    set_mode("chaos", "hand_size", &cs["initial_hand_size"]);
    set_mode("chaos", "overload_bonus", &cs["chaos"]["chaos_counter_bonus"]);
    set_mode("supertrumpf", "enabled", &em["supertrumpf"]);
    set_mode("supertrumpf", "max_rounds", &cs["supertrumpf"]["max_rounds"]);
    out
}

/// Rekursives Zusammenführen: Werte aus `over` gewinnen.
fn merge(base: &mut Value, over: &Value) {
    match (base, over) {
        (Value::Object(b), Value::Object(o)) => {
            for (k, v) in o {
                merge(b.entry(k.clone()).or_insert(Value::Null), v);
            }
        }
        (b, o) => *b = o.clone(),
    }
}

fn build(file: &Value, api: Option<&Value>, source: &'static str) -> Result<Snapshot, SettingsError> {
    let mut effective = file.clone();
    if let Some(api) = api {
        merge(&mut effective, &from_pr0data(api));
    }

    let modes: BTreeMap<String, Value> = match &effective["modes"] {
        Value::Null => BTreeMap::new(),
        Value::Object(m) => m.clone().into_iter().collect(),
        _ => return Err(SettingsError::Invalid("[modes] muss eine Tabelle sein".into())),
    };
    let registry = Registry::from_config(&modes).map_err(|e| SettingsError::Invalid(e.to_string()))?;
    let bots_enabled = match &effective["bots"]["enabled"] {
        Value::Null => true,
        Value::Bool(b) => *b,
        other => return Err(SettingsError::Invalid(format!("bots.enabled muss true/false sein, nicht {other}"))),
    };
    let disabled_sets = match &effective["sets"] {
        Value::Null => BTreeSet::new(),
        Value::Object(sets) => {
            let mut off = BTreeSet::new();
            for (name, on) in sets {
                match on {
                    Value::Bool(true) => {}
                    Value::Bool(false) => {
                        off.insert(name.clone());
                    }
                    other => {
                        return Err(SettingsError::Invalid(format!("sets.{name} muss true/false sein, nicht {other}")));
                    }
                }
            }
            off
        }
        _ => return Err(SettingsError::Invalid("[sets] muss eine Tabelle sein".into())),
    };

    Ok(Snapshot { registry, bots_enabled, disabled_sets, source })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn file() -> Value {
        let t: toml::Table = r#"
            [bots]
            enabled = false
            [modes.classic]
            max_score = 7
            [modes.supertrumpf]
            max_rounds = 30
        "#
        .parse()
        .unwrap();
        serde_json::to_value(t).unwrap()
    }

    #[test]
    fn api_overrides_file_field_by_field() {
        let api = json!({ "combat_settings": {
            "max_score": 3, "initial_hand_size": 4, "turn_time_limit": 30,
            "enabled_modes": { "classic": true, "ai": true, "chaos": true }
        }});
        let mut eff = file();
        merge(&mut eff, &from_pr0data(&api));
        assert_eq!(eff["modes"]["classic"]["max_score"], 3, "API hat Vorrang");
        assert_eq!(eff["modes"]["classic"]["hand_size"], 4);
        assert_eq!(eff["modes"]["supertrumpf"]["max_rounds"], 30, "fehlt in API → Datei");
        assert_eq!(eff["bots"]["enabled"], true);

        let snap = build(&file(), Some(&api), "pr0data").unwrap();
        assert!(snap.registry.get("classic").is_some());
        assert!(snap.registry.get("supertrumpf").is_some(), "fehlt in API → bleibt aktiv");
        assert!(snap.registry.get("chaos").is_some(), "chaos per API aktiviert");
    }

    #[test]
    fn api_can_disable_modes() {
        let api = json!({ "combat_settings": { "enabled_modes": { "supertrumpf": false, "ai": false } } });
        let snap = build(&file(), Some(&api), "pr0data").unwrap();
        assert!(snap.registry.get("supertrumpf").is_none());
        assert!(!snap.bots_enabled);
    }

    #[test]
    fn without_api_file_and_defaults_apply() {
        let snap = build(&file(), None, "datei").unwrap();
        assert!(!snap.bots_enabled);
        assert_eq!(snap.registry.list().len(), 3);
        let empty = build(&json!({}), None, "standard").unwrap();
        assert!(empty.bots_enabled);
    }

    #[test]
    fn sets_from_file_and_api() {
        let t: toml::Table = "[sets]\nclassic = true\nallstars = false\nu1l = false".parse().unwrap();
        let file = serde_json::to_value(t).unwrap();
        let snap = build(&file, None, "datei").unwrap();
        assert_eq!(snap.disabled_sets.iter().collect::<Vec<_>>(), ["allstars", "u1l"]);
        assert!(snap.set_enabled(Some("classic")));
        assert!(!snap.set_enabled(Some("allstars")));
        assert!(snap.set_enabled(Some("unbekannt")), "nicht genannt → aktiv");
        assert!(snap.set_enabled(None), "Karte ohne Set → aktiv");

        let api = json!({ "combat_settings": { "enabled_sets": { "u1l": true } } });
        let snap = build(&file, Some(&api), "pr0data").unwrap();
        assert_eq!(snap.disabled_sets.iter().collect::<Vec<_>>(), ["allstars"], "API schaltet u1l wieder ein");

        let bad: toml::Table = "[sets]\nclassic = \"ja\"".parse().unwrap();
        assert!(build(&serde_json::to_value(bad).unwrap(), None, "datei").is_err());
    }

    #[test]
    fn invalid_api_values_are_rejected() {
        let api = json!({ "combat_settings": { "max_score": 0 } });
        assert!(build(&file(), Some(&api), "pr0data").is_err());
    }
}
