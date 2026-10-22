//! Kartenwerte aus dem Dev-Panel: eigene Werte je Basiskarte über den Werten von pr0data.
//! Angewendet beim Spielstart (Decks) und im Deck-Editor (Sammlung). Die Kartenliste fürs Panel
//! lernt der Server aus geladenen Sammlungen und Decks (pr0data hat keine Liste aller Karten).
//!
//! Gespeichert in `DATA_DIR/card_overrides.json` und `DATA_DIR/card_catalog.json`.
//! Einzeln ausgeschaltete Karten (wie ein ausgeschaltetes Set, nur für eine Karte) in `DATA_DIR/cards_off.json`.

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::RwLock;

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::data::OwnedCard;
use crate::engine::{CardTemplate, Stat};

pub const MAX_VALUE: u32 = 99;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
struct CardInfo {
    name: String,
    image_url: String,
    set: Option<String>,
    /// Werte von pr0data (ohne eigene Werte)
    base: Vec<(String, u32)>,
}

type Overrides = BTreeMap<i64, BTreeMap<String, u32>>;

pub struct CardBalance {
    dir: Option<PathBuf>,
    catalog: RwLock<BTreeMap<i64, CardInfo>>,
    overrides: RwLock<Overrides>,
    /// ausgeschaltete Karten (Basis-IDs, gilt für alle Versionen)
    disabled: RwLock<std::collections::BTreeSet<i64>>,
}

fn load<T: for<'de> Deserialize<'de> + Default>(path: Option<PathBuf>) -> T {
    let Some(p) = path else { return T::default() };
    match std::fs::read_to_string(&p) {
        Ok(text) => serde_json::from_str(&text).unwrap_or_else(|e| {
            tracing::error!("{} ungültig ({e}) – ignoriert", p.display());
            T::default()
        }),
        Err(_) => T::default(),
    }
}

fn base_of(stats: &[Stat]) -> Vec<(String, u32)> {
    stats.iter().map(|s| (s.name.clone(), s.value)).collect()
}

/// Werte prüfen und auf echte Abweichungen von pr0data kürzen (gleich pr0data → kein eigener Wert nötig)
fn own_values(info: &CardInfo, stats: BTreeMap<String, u32>) -> Result<BTreeMap<String, u32>, String> {
    if let Some((n, _)) = stats.iter().find(|(n, v)| **v > MAX_VALUE || !info.base.iter().any(|(b, _)| b == *n)) {
        return Err(format!("{}: {n} – nur vorhandene Werte von 0 bis {MAX_VALUE}", info.name));
    }
    Ok(stats.into_iter().filter(|(n, v)| info.base.iter().any(|(b, bv)| b == n && bv != v)).collect())
}

/// „Karte Cornag: REP 98 → 85“ – oder nichts, wenn sich nichts ändert
fn change_line(info: &CardInfo, before: &BTreeMap<String, u32>, after: &BTreeMap<String, u32>) -> Option<String> {
    let shown = |o: &BTreeMap<String, u32>, n: &str, base: u32| o.get(n).copied().unwrap_or(base);
    let changes: Vec<String> = info
        .base
        .iter()
        .filter(|(n, b)| shown(before, n, *b) != shown(after, n, *b))
        .map(|(n, b)| format!("{n} {} → {}", shown(before, n, *b), shown(after, n, *b)))
        .collect();
    (!changes.is_empty()).then(|| format!("Karte {}: {}", info.name, changes.join(", ")))
}

impl CardBalance {
    pub fn open(dir: Option<PathBuf>) -> Self {
        let catalog = load(dir.as_ref().map(|d| d.join("card_catalog.json")));
        let overrides = load(dir.as_ref().map(|d| d.join("card_overrides.json")));
        let disabled = load(dir.as_ref().map(|d| d.join("cards_off.json")));
        Self { dir, catalog: RwLock::new(catalog), overrides: RwLock::new(overrides), disabled: RwLock::new(disabled) }
    }

    /// Ausgeschaltete Karten (Basis-IDs)
    pub fn disabled(&self) -> std::collections::BTreeSet<i64> {
        self.disabled.read().expect("cards lock").clone()
    }

    /// Karte ein- oder ausschalten (alle Versionen). Gibt die Zeile fürs Protokoll zurück; `None` = unverändert.
    pub fn set_enabled(&self, id: i64, on: bool) -> Result<Option<String>, String> {
        let name = self.catalog.read().expect("cards lock").get(&id).map(|c| c.name.clone()).ok_or("Karte unbekannt")?;
        let mut disabled = self.disabled.write().expect("cards lock");
        let changed = if on { disabled.remove(&id) } else { disabled.insert(id) };
        if !changed {
            return Ok(None);
        }
        self.save("cards_off.json", &*disabled);
        Ok(Some(format!("Karte {name} {}", if on { "eingeschaltet" } else { "ausgeschaltet" })))
    }

    fn save(&self, file: &str, value: &impl Serialize) {
        let Some(dir) = &self.dir else { return };
        let path = dir.join(file);
        let tmp = path.with_extension("tmp");
        let result =
            std::fs::write(&tmp, serde_json::to_string(value).expect("JSON serialisierbar")).and_then(|_| std::fs::rename(&tmp, &path));
        if let Err(e) = result {
            tracing::error!("{} nicht schreibbar ({e})", path.display());
        }
    }

    /// Karte in den Katalog aufnehmen bzw. aktualisieren; `true` = geändert (Speichern macht der Aufrufer, einmal)
    fn learn(&self, id: i64, info: CardInfo) -> bool {
        if self.catalog.read().expect("cards lock").get(&id) == Some(&info) {
            return false;
        }
        self.catalog.write().expect("cards lock").insert(id, info);
        true
    }

    fn save_catalog(&self) {
        let catalog = self.catalog.read().expect("cards lock");
        self.save("card_catalog.json", &*catalog);
    }

    fn apply(&self, id: i64, stats: &mut [Stat]) {
        let overrides = self.overrides.read().expect("cards lock");
        if let Some(o) = overrides.get(&id) {
            for s in stats.iter_mut() {
                if let Some(v) = o.get(&s.name) {
                    s.value = *v;
                }
            }
        }
    }

    /// Deck für ein Spiel: Karten merken, eigene Werte einsetzen
    pub fn apply_templates(&self, cards: &mut [CardTemplate]) {
        let mut changed = false;
        for c in cards.iter_mut() {
            let id = i64::from(c.base_card_id);
            changed |= self
                .learn(id, CardInfo { name: c.name.clone(), image_url: c.image_url.clone(), set: c.set.clone(), base: base_of(&c.stats) });
            self.apply(id, &mut c.stats);
        }
        if changed {
            self.save_catalog();
        }
    }

    /// Sammlung im Deck-Editor: dasselbe (ohne Werte von pr0data bleibt die Anzeige leer)
    pub fn apply_owned(&self, cards: &mut [OwnedCard]) {
        let mut changed = false;
        for c in cards.iter_mut().filter(|c| !c.stats.is_empty()) {
            // mehrere Varianten je Basiskarte: das zuerst gesehene Bild bleibt
            let known_image = self.catalog.read().expect("cards lock").get(&c.base_card_id).map(|i| i.image_url.clone());
            let image_url = known_image.unwrap_or_else(|| c.image_url.clone());
            changed |=
                self.learn(c.base_card_id, CardInfo { name: c.name.clone(), image_url, set: c.set.clone(), base: base_of(&c.stats) });
            self.apply(c.base_card_id, &mut c.stats);
        }
        if changed {
            self.save_catalog();
        }
    }

    /// Bis zu `n` zufällige bekannte Karten (Werte von pr0data) – letzter Rückfall fürs KI-Deck,
    /// wenn noch kein anderer Spieler ein Deck hat
    pub fn random_templates(&self, n: usize) -> Vec<CardTemplate> {
        use rand::seq::SliceRandom;
        let catalog = self.catalog.read().expect("cards lock");
        let mut all: Vec<CardTemplate> = catalog
            .iter()
            .filter(|(_, c)| !c.base.is_empty())
            .map(|(id, c)| CardTemplate {
                base_card_id: *id as u32,
                name: c.name.clone(),
                image_url: c.image_url.clone(),
                stats: c.base.iter().map(|(name, value)| Stat { name: name.clone(), value: *value }).collect(),
                set: c.set.clone(),
            })
            .collect();
        all.shuffle(&mut rand::thread_rng());
        all.truncate(n);
        all
    }

    /// Alle bekannten Karten mit Werten von pr0data (Draft-Pool ohne Karten-Repo)
    pub fn pool(&self) -> Vec<crate::draft::PoolCard> {
        let catalog = self.catalog.read().expect("cards lock");
        catalog
            .iter()
            .map(|(id, c)| crate::draft::PoolCard {
                id: *id,
                name: c.name.clone(),
                set: c.set.clone(),
                image_url: c.image_url.clone(),
                stats: c.base.clone(),
            })
            .collect()
    }

    /// Eigene Werte auf (Name, Wert)-Paare anwenden
    pub fn apply_pairs(&self, id: i64, stats: &mut [(String, u32)]) {
        let overrides = self.overrides.read().expect("cards lock");
        if let Some(o) = overrides.get(&id) {
            for (name, value) in stats.iter_mut() {
                if let Some(v) = o.get(name) {
                    *value = *v;
                }
            }
        }
    }

    /// Kartenliste fürs Dev-Panel mit Werten von pr0data und eigenen Werten
    pub fn view(&self) -> Value {
        let catalog = self.catalog.read().expect("cards lock");
        let overrides = self.overrides.read().expect("cards lock");
        let disabled = self.disabled.read().expect("cards lock");
        let list: Vec<Value> = catalog
            .iter()
            .map(|(id, c)| {
                json!({
                    "id": id, "name": c.name, "image": c.image_url, "set": c.set,
                    "base": c.base.iter().map(|(n, v)| json!({ "name": n, "value": v })).collect::<Vec<_>>(),
                    "override": overrides.get(id).cloned().unwrap_or_default(),
                    "enabled": !disabled.contains(id),
                })
            })
            .collect();
        json!({ "cards": list, "persistent": self.dir.is_some() })
    }

    /// Eigene Werte einer Karte setzen (leer = wieder Werte von pr0data).
    /// Gibt lesbare Änderungen zurück, z.B. „Cornag: REP 98 → 85“.
    pub fn set(&self, id: i64, stats: BTreeMap<String, u32>) -> Result<Vec<String>, String> {
        let info = self.catalog.read().expect("cards lock").get(&id).cloned().ok_or("Karte unbekannt")?;
        let own = own_values(&info, stats)?;
        let mut overrides = self.overrides.write().expect("cards lock");
        let before = overrides.get(&id).cloned().unwrap_or_default();
        let line = change_line(&info, &before, &own);
        if own.is_empty() {
            overrides.remove(&id);
        } else {
            overrides.insert(id, own);
        }
        self.save("card_overrides.json", &*overrides);
        Ok(line.into_iter().collect())
    }

    /// Eigene Werte für den Export (Name dabei: IDs können sich zwischen Servern unterscheiden)
    pub fn export(&self) -> Value {
        let catalog = self.catalog.read().expect("cards lock");
        let overrides = self.overrides.read().expect("cards lock");
        Value::Array(
            overrides
                .iter()
                .map(|(id, stats)| json!({ "id": id, "name": catalog.get(id).map(|c| c.name.as_str()).unwrap_or(""), "stats": stats }))
                .collect(),
        )
    }

    /// Alle eigenen Werte durch die importierten ersetzen. Zuordnung über ID, wenn der Name passt,
    /// sonst über den Namen. `apply = false`: nur Vorschau. Gibt (Änderungen, Hinweise) zurück.
    pub fn import(&self, entries: &Value, apply: bool) -> Result<(Vec<String>, Vec<String>), String> {
        let list = entries.as_array().ok_or("Kartenwerte müssen eine Liste sein")?;
        let catalog = self.catalog.read().expect("cards lock").clone();
        let mut next: Overrides = BTreeMap::new();
        let mut notes = Vec::new();
        for e in list {
            let name = e["name"].as_str().unwrap_or("");
            let by_id = e["id"].as_i64().filter(|id| catalog.get(id).is_some_and(|c| name.is_empty() || c.name == name));
            let by_name = || {
                let hits: Vec<i64> = catalog.iter().filter(|(_, c)| c.name == name).map(|(id, _)| *id).collect();
                (hits.len() == 1).then(|| hits[0])
            };
            let Some(id) = by_id.or_else(by_name) else {
                notes.push(format!("Karte „{name}“ hier unbekannt – übersprungen"));
                continue;
            };
            let stats: BTreeMap<String, u32> =
                serde_json::from_value(e["stats"].clone()).map_err(|_| format!("Karte „{name}“: Werte unlesbar"))?;
            let own = own_values(&catalog[&id], stats)?;
            if !own.is_empty() {
                next.insert(id, own);
            }
        }
        let mut overrides = self.overrides.write().expect("cards lock");
        let empty = BTreeMap::new();
        let lines: Vec<String> = catalog
            .iter()
            .filter_map(|(id, info)| change_line(info, overrides.get(id).unwrap_or(&empty), next.get(id).unwrap_or(&empty)))
            .collect();
        if apply {
            *overrides = next;
            self.save("card_overrides.json", &*overrides);
        }
        Ok((lines, notes))
    }

    /// Alle eigenen Werte entfernen; gibt die Zahl der betroffenen Karten zurück
    pub fn reset(&self) -> usize {
        let mut overrides = self.overrides.write().expect("cards lock");
        let n = overrides.len();
        overrides.clear();
        self.save("card_overrides.json", &*overrides);
        n
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn template(id: u32, value: u32) -> CardTemplate {
        CardTemplate {
            base_card_id: id,
            name: format!("K{id}"),
            image_url: String::new(),
            stats: vec![Stat { name: "REP".into(), value }, Stat { name: "AGG".into(), value }],
            set: Some("classic".into()),
        }
    }

    #[test]
    fn single_cards_can_be_switched_off_and_it_persists() {
        let dir = std::env::temp_dir().join(format!("pr0arena-cards-off-{}-{}", std::process::id(), rand::random::<u32>()));
        std::fs::create_dir_all(&dir).unwrap();
        let b = CardBalance::open(Some(dir.clone()));
        assert!(b.set_enabled(1, false).is_err(), "unbekannte Karte");
        b.apply_templates(&mut [template(1, 80), template(2, 70)]);
        assert_eq!(b.set_enabled(1, false).unwrap().as_deref(), Some("Karte K1 ausgeschaltet"));
        assert_eq!(b.set_enabled(1, false).unwrap(), None, "schon aus");
        let reopened = CardBalance::open(Some(dir.clone()));
        assert_eq!(reopened.disabled().into_iter().collect::<Vec<_>>(), [1], "überlebt Neustart");
        let view = reopened.view();
        let enabled = |id: i64| view["cards"].as_array().unwrap().iter().find(|c| c["id"] == id).unwrap()["enabled"].clone();
        assert_eq!((enabled(1), enabled(2)), (json!(false), json!(true)));
        assert_eq!(reopened.set_enabled(1, true).unwrap().as_deref(), Some("Karte K1 eingeschaltet"));
        assert!(reopened.disabled().is_empty());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn overrides_apply_and_persist() {
        let dir = std::env::temp_dir().join(format!("pr0arena-cards-{}-{}", std::process::id(), rand::random::<u32>()));
        std::fs::create_dir_all(&dir).unwrap();
        let b = CardBalance::open(Some(dir.clone()));
        assert!(b.set(1, [("REP".to_string(), 50)].into()).is_err(), "unbekannte Karte");

        let mut deck = vec![template(1, 80)];
        b.apply_templates(&mut deck);
        assert_eq!(deck[0].stats[0].value, 80, "noch keine eigenen Werte");
        let lines = b.set(1, [("REP".to_string(), 60), ("AGG".to_string(), 80)].into()).unwrap();
        assert_eq!(lines, ["Karte K1: REP 80 → 60"], "AGG = pr0data → kein eigener Wert");
        assert!(b.set(1, [("ACT".to_string(), 5)].into()).is_err(), "Wert gibt es nicht");
        assert!(b.set(1, [("REP".to_string(), 120)].into()).is_err());

        let reopened = CardBalance::open(Some(dir.clone()));
        let mut deck = vec![template(1, 80)];
        reopened.apply_templates(&mut deck);
        assert_eq!((deck[0].stats[0].value, deck[0].stats[1].value), (60, 80), "überlebt Neustart");
        assert_eq!(reopened.reset(), 1);
        let mut deck = vec![template(1, 80)];
        reopened.apply_templates(&mut deck);
        assert_eq!(deck[0].stats[0].value, 80);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn import_maps_by_name_and_previews() {
        let b = CardBalance::open(None);
        b.apply_templates(&mut [template(1, 80), template(2, 70)]);
        b.set(2, [("REP".to_string(), 10)].into()).unwrap();
        // anderer Server: K1 hat dort ID 99
        let file = json!([
            { "id": 99, "name": "K1", "stats": { "REP": 50 } },
            { "id": 5, "name": "Gibtsnicht", "stats": { "REP": 1 } },
        ]);
        let (lines, notes) = b.import(&file, false).unwrap();
        assert_eq!(lines, ["Karte K1: REP 80 → 50", "Karte K2: REP 10 → 70"], "K2 fällt auf pr0data zurück");
        assert_eq!(notes.len(), 1);
        assert_eq!(b.export()[0]["name"], "K2", "Vorschau ändert nichts");
        b.import(&file, true).unwrap();
        let exported = b.export();
        assert_eq!((exported[0]["name"].as_str(), exported.as_array().unwrap().len()), (Some("K1"), 1));
        assert!(b.import(&json!([{ "id": 1, "name": "K1", "stats": { "REP": 300 } }]), false).is_err());
    }
}
