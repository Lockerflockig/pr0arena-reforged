//! Spieleinstellungen, dynamisch geladen. Priorität (höchste zuletzt):
//! 1. Standardwerte im Code (in den Modi, `FEATURES`)
//! 2. lokale Datei `settings.toml` (optional, `SETTINGS_FILE`)
//! 3. pr0data `/api/getsettings` – überschreibt Feld für Feld
//! 4. Dev-Panel (`/dev`), gespeichert in `OVERRIDES_FILE` – überschreibt Feld für Feld
//!
//! pr0data wird regelmäßig neu geladen. Schlägt das Laden fehl, bleibt der letzte gültige Stand.
//! Laufende Spiele behalten ihre Regeln; nur neue Spiele bekommen neue Einstellungen.

use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;
use std::sync::{Arc, RwLock};
use std::time::Duration;

use serde::Serialize;
use serde_json::{Value, json};

use crate::data::DataSource;
use crate::engine::ModeInfo;
use crate::modes::Registry;
use crate::user_error::UserError;

/// Funktionen, die für alle Spieler an- und abgeschaltet werden können (Standard: an).
/// Ausgewertet im Frontend; die Beschriftungen stehen im Dev-Panel.
pub const FEATURES: &[&str] = &["leaderboard", "patchnotes", "stat_overlay", "screen_transitions", "end_effects", "touch_preview"];

/// Aktuell gültige Einstellungen (unveränderlich, wird als Ganzes ersetzt).
pub struct Snapshot {
    pub registry: Registry,
    pub bots_enabled: bool,
    /// Testmodus: KI sieht Gegnerhand und kommende Deckkarten (`bots.cheat`)
    pub bot_cheats: bool,
    /// Ausgeschaltete Kartensets (`[sets] name = false`); Karten ohne Set sind immer aktiv
    pub disabled_sets: BTreeSet<String>,
    /// Erlaubte Deckgröße (`[decks]`)
    pub deck_rules: DeckRules,
    /// Rundentimer (`[turn_timer]`)
    pub turn_timer: TurnTimerSettings,
    /// Alle bekannten Funktionen mit Zustand
    pub features: BTreeMap<String, bool>,
    /// Alle Ebenen zusammengeführt, inkl. Standardwerten – für das Dev-Panel
    pub effective: Value,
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

/// Erlaubte Anzahl Karten im Deck. 0 = keine Grenze; `exact_cards` hat Vorrang vor min/max.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, ts_rs::TS)]
pub struct DeckRules {
    pub min_cards: u32,
    pub max_cards: u32,
    pub exact_cards: u32,
}

/// Obergrenze für alle drei Werte (Dev-Panel und Prüfung)
pub const MAX_DECK_CARDS: u32 = 200;

impl DeckRules {
    pub fn check(&self, count: usize) -> Result<(), UserError> {
        let n = count as u32;
        if self.exact_cards > 0 {
            if n != self.exact_cards {
                return Err(UserError::new(
                    "deck_size_exact",
                    format!("Ein Deck muss genau {} Karten haben (jetzt {n})", self.exact_cards),
                )
                .with("exact", self.exact_cards)
                .with("count", n));
            }
            return Ok(());
        }
        if self.min_cards > 0 && n < self.min_cards {
            return Err(UserError::new("deck_too_small", format!("Ein Deck braucht mindestens {} Karten (jetzt {n})", self.min_cards))
                .with("min", self.min_cards)
                .with("count", n));
        }
        if self.max_cards > 0 && n > self.max_cards {
            return Err(UserError::new("deck_too_large", format!("Ein Deck darf höchstens {} Karten haben (jetzt {n})", self.max_cards))
                .with("max", self.max_cards)
                .with("count", n));
        }
        Ok(())
    }
}

/// `[decks]`: min_cards, max_cards, exact_cards (0 = aus)
fn deck_rules(v: &Value) -> Result<DeckRules, SettingsError> {
    let invalid = |msg: String| SettingsError::Invalid(format!("decks: {msg}"));
    match v {
        Value::Null => return Ok(DeckRules::default()),
        Value::Object(o) => {
            if let Some(k) = o.keys().find(|k| !["min_cards", "max_cards", "exact_cards"].contains(&k.as_str())) {
                return Err(invalid(format!("unbekannter Eintrag „{k}“")));
            }
        }
        _ => return Err(invalid("muss eine Tabelle sein".into())),
    }
    let num = |key: &str| -> Result<u32, SettingsError> {
        match &v[key] {
            Value::Null => Ok(0),
            other => match other.as_u64() {
                Some(n) if n <= MAX_DECK_CARDS as u64 => Ok(n as u32),
                _ => Err(invalid(format!("{key} muss 0–{MAX_DECK_CARDS} sein, nicht {other}"))),
            },
        }
    };
    let rules = DeckRules { min_cards: num("min_cards")?, max_cards: num("max_cards")?, exact_cards: num("exact_cards")? };
    if rules.min_cards > 0 && rules.max_cards > 0 && rules.min_cards > rules.max_cards {
        return Err(invalid(format!("min_cards ({}) ist größer als max_cards ({})", rules.min_cards, rules.max_cards)));
    }
    Ok(rules)
}

/// Rundentimer: Zeit pro Zug; nach einem verpassten Zug spielt die KI und es gilt
/// `missed`, bis der Spieler wieder selbst handelt.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TurnTimerSettings {
    pub enabled: bool,
    pub full: Duration,
    pub missed: Duration,
}

impl Default for TurnTimerSettings {
    fn default() -> Self {
        Self { enabled: true, full: Duration::from_secs(60), missed: Duration::from_secs(10) }
    }
}

pub struct SettingsStore {
    file: Value,
    /// Letzte gültige Antwort von pr0data
    api: RwLock<Option<Value>>,
    overrides: RwLock<Value>,
    overrides_path: Option<PathBuf>,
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
                    let table: toml::Table =
                        text.parse().map_err(|e: toml::de::Error| SettingsError::File { path: path.into(), msg: e.to_string() })?;
                    serde_json::to_value(table).map_err(|e| SettingsError::File { path: path.into(), msg: e.to_string() })?
                }
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                    tracing::info!("Keine Settings-Datei unter {path} – nur Standardwerte + pr0data");
                    json!({})
                }
                Err(e) => return Err(SettingsError::File { path: path.into(), msg: e.to_string() }),
            },
        };
        let snapshot = build_layers(&file, None, &json!({}), "datei")?;
        Ok(Self {
            file,
            api: RwLock::new(None),
            overrides: RwLock::new(json!({})),
            overrides_path: None,
            current: RwLock::new(Arc::new(snapshot)),
        })
    }

    /// Änderungen aus dem Dev-Panel in dieser Datei speichern und beim Start laden.
    /// Eine kaputte oder unpassende Datei wird gemeldet und ignoriert (der Server startet trotzdem).
    pub fn with_overrides_file(mut self, path: &str) -> Self {
        match std::fs::read_to_string(path) {
            Ok(text) => match serde_json::from_str::<Value>(&text) {
                Ok(v) if v.is_object() => match build_layers(&self.file, None, &v, "datei") {
                    Ok(snapshot) => {
                        tracing::info!("Dev-Panel-Einstellungen aus {path} geladen");
                        self.overrides = RwLock::new(v);
                        self.current = RwLock::new(Arc::new(snapshot));
                    }
                    Err(e) => tracing::error!("Dev-Panel-Einstellungen in {path} ungültig ({e}) – ignoriert"),
                },
                _ => tracing::error!("Dev-Panel-Einstellungen in {path} sind kein JSON-Objekt – ignoriert"),
            },
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(e) => tracing::error!("Dev-Panel-Einstellungen {path} nicht lesbar ({e}) – ignoriert"),
        }
        self.overrides_path = Some(path.into());
        self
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
        let overrides = self.overrides();
        match build_layers(&self.file, Some(&api), &overrides, "pr0data") {
            Ok(snapshot) => {
                tracing::info!(
                    "Einstellungen geladen ({}): Modi {:?}, Bots {}, Rundentimer {:?}",
                    snapshot.source,
                    snapshot.registry.list().iter().map(|m| m.id).collect::<Vec<_>>(),
                    snapshot.bots_enabled,
                    snapshot.turn_timer
                );
                *self.api.write().expect("settings lock") = Some(api);
                *self.current.write().expect("settings lock") = Arc::new(snapshot);
                true
            }
            Err(e) => {
                tracing::error!("Einstellungen von pr0data ungültig ({e}) – behalte aktuellen Stand");
                false
            }
        }
    }

    pub fn overrides(&self) -> Value {
        self.overrides.read().expect("settings lock").clone()
    }

    /// Die einzelnen Ebenen (ohne Standardwerte) – für das Dev-Panel
    pub fn layers(&self) -> Value {
        let api = self.api.read().expect("settings lock").as_ref().map(from_pr0data);
        json!({ "file": self.file, "pr0data": api, "overrides": self.overrides() })
    }

    pub fn persistent(&self) -> bool {
        self.overrides_path.is_some()
    }

    /// Was würde gelten, wenn diese Dev-Panel-Einstellungen gesetzt wären? (prüft, ändert nichts)
    pub fn preview_overrides(&self, overrides: &Value) -> Result<Value, SettingsError> {
        if !overrides.is_object() {
            return Err(SettingsError::Invalid("Einstellungen müssen ein Objekt sein".into()));
        }
        let api = self.api.read().expect("settings lock").clone();
        build_layers(&self.file, api.as_ref(), overrides, "vorschau").map(|s| s.effective)
    }

    /// Neue Dev-Panel-Einstellungen: prüfen, speichern, sofort übernehmen.
    pub fn set_overrides(&self, overrides: Value) -> Result<Arc<Snapshot>, SettingsError> {
        if !overrides.is_object() {
            return Err(SettingsError::Invalid("Einstellungen müssen ein Objekt sein".into()));
        }
        let api = self.api.read().expect("settings lock").clone();
        let source = if api.is_some() { "pr0data" } else { "datei" };
        let snapshot = Arc::new(build_layers(&self.file, api.as_ref(), &overrides, source)?);
        if let Some(path) = &self.overrides_path {
            let text = serde_json::to_string_pretty(&overrides).expect("JSON serialisierbar");
            let tmp = path.with_extension("tmp");
            std::fs::write(&tmp, text)
                .and_then(|_| std::fs::rename(&tmp, path))
                .map_err(|e| SettingsError::File { path: path.display().to_string(), msg: e.to_string() })?;
        }
        *self.overrides.write().expect("settings lock") = overrides;
        *self.current.write().expect("settings lock") = snapshot.clone();
        tracing::warn!("Dev-Panel: Einstellungen geändert");
        Ok(snapshot)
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
    // Rundentimer bewusst NICHT von pr0data: dessen altes `turn_time_limit` (devapi: 30) würde sonst
    // still die eigenen Werte (settings.toml, Dev-Panel) ersetzen.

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

/// Standardwerte aller Einstellungen im Format von `settings.toml`
pub fn defaults() -> Value {
    json!({
        "bots": { "enabled": true, "cheat": false },
        "modes": crate::modes::defaults(),
        "sets": {},
        "decks": { "min_cards": 0, "max_cards": 0, "exact_cards": 0 },
        "turn_timer": { "enabled": true, "seconds": 60, "missed_seconds": 10 },
        "features": FEATURES.iter().map(|f| (f.to_string(), Value::Bool(true))).collect::<serde_json::Map<_, _>>(),
    })
}

#[cfg(test)]
fn build(file: &Value, api: Option<&Value>, source: &'static str) -> Result<Snapshot, SettingsError> {
    build_layers(file, api, &json!({}), source)
}

/// Snapshot aus einer `settings.toml`-artigen Tabelle (Tests anderer Module)
#[cfg(test)]
pub fn test_snapshot(file: Value) -> Snapshot {
    build(&file, None, "test").expect("gültige Test-Einstellungen")
}

fn build_layers(file: &Value, api: Option<&Value>, overrides: &Value, source: &'static str) -> Result<Snapshot, SettingsError> {
    let mut effective = file.clone();
    if let Some(api) = api {
        merge(&mut effective, &from_pr0data(api));
    }
    merge(&mut effective, overrides);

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
    let bot_cheats = match &effective["bots"]["cheat"] {
        Value::Null => false,
        Value::Bool(b) => *b,
        other => return Err(SettingsError::Invalid(format!("bots.cheat muss true/false sein, nicht {other}"))),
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
    let deck_rules = deck_rules(&effective["decks"])?;
    let mut features: BTreeMap<String, bool> = FEATURES.iter().map(|f| (f.to_string(), true)).collect();
    match &effective["features"] {
        Value::Null => {}
        Value::Object(map) => {
            for (name, on) in map {
                let Some(slot) = features.get_mut(name) else {
                    return Err(SettingsError::Invalid(format!("unbekannte Funktion „{name}“")));
                };
                *slot = on.as_bool().ok_or_else(|| SettingsError::Invalid(format!("features.{name} muss true/false sein, nicht {on}")))?;
            }
        }
        _ => return Err(SettingsError::Invalid("[features] muss eine Tabelle sein".into())),
    }

    let turn_timer = turn_timer(&effective["turn_timer"])?;

    let mut with_defaults = defaults();
    merge(&mut with_defaults, &effective);
    Ok(Snapshot { registry, bots_enabled, bot_cheats, disabled_sets, deck_rules, turn_timer, features, effective: with_defaults, source })
}

/// `[turn_timer]`: enabled, seconds, missed_seconds – fehlende Werte = Standard.
fn turn_timer(v: &Value) -> Result<TurnTimerSettings, SettingsError> {
    let invalid = |msg: String| SettingsError::Invalid(format!("turn_timer: {msg}"));
    let mut t = TurnTimerSettings::default();
    match v {
        Value::Null => return Ok(t),
        Value::Object(o) => {
            if let Some(k) = o.keys().find(|k| !["enabled", "seconds", "missed_seconds"].contains(&k.as_str())) {
                return Err(invalid(format!("unbekannter Eintrag „{k}“")));
            }
        }
        _ => return Err(invalid("muss eine Tabelle sein".into())),
    }
    match &v["enabled"] {
        Value::Null => {}
        Value::Bool(b) => t.enabled = *b,
        other => return Err(invalid(format!("enabled muss true/false sein, nicht {other}"))),
    }
    let secs = |key: &str, default: Duration| -> Result<Duration, SettingsError> {
        match &v[key] {
            Value::Null => Ok(default),
            other => match other.as_u64() {
                Some(s @ 1..=3600) => Ok(Duration::from_secs(s)),
                _ => Err(invalid(format!("{key} muss 1–3600 Sekunden sein, nicht {other}"))),
            },
        }
    };
    t.full = secs("seconds", t.full)?;
    t.missed = secs("missed_seconds", t.missed)?;
    Ok(t)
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
    fn deck_rules_parse_and_check() {
        assert_eq!(build(&json!({}), None, "standard").unwrap().deck_rules, DeckRules::default());
        let snap = build(&json!({ "decks": { "min_cards": 10, "max_cards": 20 } }), None, "datei").unwrap();
        let r = snap.deck_rules;
        assert_eq!(r.check(9).unwrap_err().code, "deck_too_small");
        assert!(r.check(10).is_ok() && r.check(20).is_ok());
        assert_eq!(r.check(21).unwrap_err().code, "deck_too_large");
        let exact = DeckRules { min_cards: 10, max_cards: 20, exact_cards: 15 };
        assert_eq!(exact.check(10).unwrap_err().code, "deck_size_exact", "genau hat Vorrang");
        assert!(exact.check(15).is_ok());
        assert!(DeckRules::default().check(1).is_ok());

        for bad in
            [json!({ "min_cards": 20, "max_cards": 10 }), json!({ "exact_cards": 999 }), json!({ "min": 3 }), json!({ "max_cards": "x" })]
        {
            assert!(build(&json!({ "decks": bad }), None, "datei").is_err(), "{bad}");
        }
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
    fn overrides_win_and_features_are_checked() {
        let api = json!({ "combat_settings": { "max_score": 3 } });
        let o = json!({ "modes": { "classic": { "max_score": 9 } }, "features": { "leaderboard": false } });
        let snap = build_layers(&file(), Some(&api), &o, "pr0data").unwrap();
        assert_eq!(snap.effective["modes"]["classic"]["max_score"], 9, "Dev-Panel vor pr0data");
        assert!(!snap.features["leaderboard"]);
        assert!(snap.features["patchnotes"], "nicht genannt → an");
        assert_eq!(snap.effective["modes"]["chaos"]["overload_bonus"], 10, "Standardwert sichtbar");
        assert!(build_layers(&file(), None, &json!({ "features": { "gibtsnicht": true } }), "datei").is_err());
    }

    #[test]
    fn overrides_are_saved_and_invalid_ones_rejected() {
        let path = std::env::temp_dir().join(format!("pr0arena-overrides-test-{}.json", std::process::id()));
        let path = path.to_str().unwrap();
        let store = SettingsStore::new(None).unwrap().with_overrides_file(path);
        assert!(store.set_overrides(json!({ "modes": { "chaos": { "max_energy": 0 } } })).is_err());
        store.set_overrides(json!({ "modes": { "chaos": { "overload_bonus": 25 } } })).unwrap();
        assert_eq!(store.get().effective["modes"]["chaos"]["overload_bonus"], 25);
        let reloaded = SettingsStore::new(None).unwrap().with_overrides_file(path);
        assert_eq!(reloaded.get().effective["modes"]["chaos"]["overload_bonus"], 25, "nach Neustart noch da");
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn turn_timer_from_file_and_api() {
        assert_eq!(build(&json!({}), None, "standard").unwrap().turn_timer, TurnTimerSettings::default());

        let file = json!({ "turn_timer": { "enabled": true, "seconds": 45, "missed_seconds": 5 } });
        let t = build(&file, None, "datei").unwrap().turn_timer;
        assert_eq!((t.enabled, t.full.as_secs(), t.missed.as_secs()), (true, 45, 5));

        let api = json!({ "combat_settings": { "turn_timer_enabled": false, "turn_time_limit": 30 } });
        let t = build(&file, Some(&api), "pr0data").unwrap().turn_timer;
        assert_eq!((t.enabled, t.full.as_secs(), t.missed.as_secs()), (true, 45, 5), "pr0data ändert den Timer nicht");
        let o = json!({ "turn_timer": { "enabled": false } });
        let t = build_layers(&file, Some(&api), &o, "pr0data").unwrap().turn_timer;
        assert!(!t.enabled, "Dev-Panel schaltet ihn aus");

        for bad in [json!({ "seconds": 0 }), json!({ "missed_seconds": "x" }), json!({ "enabled": 1 }), json!({ "secs": 5 })] {
            assert!(build(&json!({ "turn_timer": bad }), None, "datei").is_err(), "{bad}");
        }
    }

    #[test]
    fn invalid_api_values_are_rejected() {
        let api = json!({ "combat_settings": { "max_score": 0 } });
        assert!(build(&file(), Some(&api), "pr0data").is_err());
    }
}
