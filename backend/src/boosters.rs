//! Booster-Packs (Funktion `boosters`, Standard aus): im Shop für Dunkle Materie kaufen, öffnen, Karten ziehen.
//!
//! Seltenheit = Kartenversion aus dem Karten-Repo (common, common_holo, semi_rare …). Packs legt man im Dev-Panel an:
//! Kartensets, Karten pro Pack, Gewicht je Seltenheit, Mindest-Seltenheit der letzten Karte. Gezogenes zählt je
//! Spieler und Exemplar; pr0data-Konten bekommen es zusätzlich in ihre Sammlung, eigene Konten haben ohnehin alle
//! Karten. Ist die Funktion aus, gibt es nichts davon – auch nicht in der Sammlung.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::path::Path;
use std::sync::Mutex;

use rand::Rng;
use rand::seq::SliceRandom;
use rusqlite::{Connection, OptionalExtension, params};
use serde::{Deserialize, Serialize};

use crate::card_repo::VERSIONS;
use crate::data::OwnedCard;

/// Schlüssel unter `features` in den Einstellungen
pub const FEATURE: &str = "boosters";

/// Seltenheit aufsteigend. Index = Rang (0 = gewöhnlich).
pub const RARITIES: [&str; 14] = [
    "common",
    "common_holo",
    "semi_rare",
    "semi_rare_holo",
    "rainbow_rare",
    "rainbow_rare_holo",
    "artwork",
    "artwork_holo",
    "gold",
    "common_animated",
    "semi_rare_animated",
    "rainbow_rare_animated",
    "tagteam_common_animated",
    "tagteam_rainbow_rare_animated",
];

/// Gezogene Exemplare in pr0data-Sammlungen: eigener ID-Bereich, damit sie nie mit pr0data-IDs kollidieren
pub const PULL_ID_OFFSET: i64 = 1_000_000_000_000;

/// So viele Packs höchstens auf einmal kaufen oder öffnen
pub const MAX_AT_ONCE: u32 = 100;

pub fn rank(version: &str) -> Option<usize> {
    RARITIES.iter().position(|r| *r == version)
}

/// Version eines Exemplars aus dem Karten-Repo (ID = Basis-ID × 100 + Platz in `VERSIONS`)
pub fn version_of(card: &OwnedCard) -> Option<&'static str> {
    VERSIONS.get(card.id.rem_euclid(100) as usize).copied()
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PackDef {
    pub id: String,
    pub name: String,
    /// Bild des Packs (Assets); leer = gezeichnetes Pack
    #[serde(default)]
    pub image: String,
    /// Preis in Dunkler Materie
    pub price: u32,
    /// Kartensets (IDs wie `classic`); leer = alle
    #[serde(default)]
    pub sets: Vec<String>,
    /// Karten pro Pack
    pub cards: u32,
    /// Gewicht je Seltenheit; fehlt oder 0 = kommt nicht vor
    pub weights: BTreeMap<String, u32>,
    /// Die letzte Karte ist mindestens so selten
    pub last_min: String,
    pub active: bool,
    #[serde(default)]
    pub order: i32,
}

fn default_weights() -> BTreeMap<String, u32> {
    [
        ("common", 600),
        ("common_holo", 200),
        ("semi_rare", 100),
        ("semi_rare_holo", 50),
        ("rainbow_rare", 30),
        ("rainbow_rare_holo", 15),
        ("artwork", 5),
    ]
    .into_iter()
    .map(|(k, v)| (k.to_string(), v))
    .collect()
}

/// Packs beim ersten Start: eins mit allen Sets, dazu eins je Set
pub fn builtin_packs() -> Vec<PackDef> {
    let pack = |id: &str, name: &str, sets: &[&str], order: i32| PackDef {
        id: id.into(),
        name: name.into(),
        image: String::new(),
        price: 50,
        sets: sets.iter().map(|s| s.to_string()).collect(),
        cards: 5,
        weights: default_weights(),
        last_min: "common_holo".into(),
        active: true,
        order,
    };
    vec![
        pack("mixed", "Gemischtes Pack", &[], 0),
        pack("classic", "Classic-Pack", &["classic"], 1),
        pack("u1l", "U1L-Pack", &["u1l"], 2),
        pack("u6heroes", "U6-Heroes-Pack", &["u6heroes"], 3),
        pack("allstars", "Allstars-Pack", &["allstars"], 4),
        pack("unbreakable_bonds", "Unbreakable-Bonds-Pack", &["unbreakable_bonds"], 5),
    ]
}

#[derive(Debug, thiserror::Error)]
pub enum BoosterError {
    #[error("Dieses Pack gibt es nicht")]
    Unknown,
    #[error("Du hast nicht genug ungeöffnete Packs")]
    NotEnough,
    #[error("In diesem Pack gibt es gerade keine Karten")]
    NoCards,
    #[error("Ungültig: {0}")]
    Invalid(String),
    #[error("Datenbankfehler: {0}")]
    Db(#[from] rusqlite::Error),
}

impl BoosterError {
    pub fn code(&self) -> &'static str {
        match self {
            BoosterError::Unknown => "booster_unknown",
            BoosterError::NotEnough => "booster_not_enough",
            BoosterError::NoCards => "booster_no_cards",
            BoosterError::Invalid(_) => "booster_invalid",
            BoosterError::Db(_) => "booster_failed",
        }
    }
}

pub fn validate(def: &PackDef) -> Result<(), BoosterError> {
    let bad = |m: &str| Err(BoosterError::Invalid(m.into()));
    if def.id.is_empty() || def.id.len() > 40 || !def.id.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_') {
        return bad("ID: 1–40 Zeichen a–z, 0–9, _");
    }
    if def.name.trim().is_empty() || def.name.chars().count() > 60 {
        return bad("Name: 1–60 Zeichen");
    }
    if def.price > 1_000_000 {
        return bad("Preis zu hoch");
    }
    if !(1..=15).contains(&def.cards) {
        return bad("1–15 Karten pro Pack");
    }
    if let Some(k) = def.weights.keys().find(|k| rank(k).is_none()) {
        return Err(BoosterError::Invalid(format!("unbekannte Seltenheit „{k}“")));
    }
    if def.weights.values().all(|w| *w == 0) {
        return bad("mindestens eine Seltenheit braucht ein Gewicht");
    }
    let Some(min) = rank(&def.last_min) else { return bad("Mindest-Seltenheit der letzten Karte unbekannt") };
    if !def.weights.iter().any(|(k, w)| *w > 0 && rank(k).is_some_and(|r| r >= min)) {
        return bad("für die letzte Karte gibt es keine Seltenheit mit Gewicht");
    }
    Ok(())
}

/// Ein Pack ziehen. `pool`: Karten aus dem Karten-Repo, schon auf die Sets des Packs beschränkt.
/// Fehlt eine Seltenheit im Pool, kommt nur vor, was es gibt; für die letzte Karte zählt die Mindest-Seltenheit,
/// solange es darüber etwas gibt.
pub fn roll<R: Rng>(def: &PackDef, pool: &[OwnedCard], rng: &mut R) -> Vec<OwnedCard> {
    let mut by_version: HashMap<&str, Vec<&OwnedCard>> = HashMap::new();
    for c in pool {
        if let Some(v) = version_of(c) {
            by_version.entry(v).or_default().push(c);
        }
    }
    let pick_version = |rng: &mut R, min: usize| -> Option<&'static str> {
        let options: Vec<(&'static str, u32)> = RARITIES
            .iter()
            .enumerate()
            .filter(|(i, v)| *i >= min && by_version.contains_key(**v))
            .map(|(_, v)| (*v, def.weights.get(*v).copied().unwrap_or(0)))
            .filter(|(_, w)| *w > 0)
            .collect();
        let total: u32 = options.iter().map(|(_, w)| w).sum();
        if total == 0 {
            return None;
        }
        let mut x = rng.gen_range(0..total);
        options
            .into_iter()
            .find(|(_, w)| {
                if x < *w {
                    true
                } else {
                    x -= w;
                    false
                }
            })
            .map(|(v, _)| v)
    };
    let last_min = rank(&def.last_min).unwrap_or(0);
    let mut out = Vec::new();
    for slot in 0..def.cards {
        let min = if slot + 1 == def.cards { last_min } else { 0 };
        let Some(version) = pick_version(rng, min).or_else(|| pick_version(rng, 0)) else { break };
        if let Some(card) = by_version[version].choose(rng) {
            out.push((*card).clone());
        }
    }
    out
}

/// Eine gezogene Karte (Ansicht beim Öffnen)
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ts_rs::TS)]
#[ts(export)]
pub struct PulledCard {
    pub card: OwnedCard,
    /// Version, z.B. `common_holo`
    pub version: String,
    /// Rang der Seltenheit (0 = gewöhnlich)
    pub rarity: u32,
    /// zum ersten Mal gezogen
    pub new: bool,
}

/// Pack im Shop (Spieler)
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ts_rs::TS)]
#[ts(export)]
pub struct PackView {
    pub id: String,
    pub name: String,
    pub image: String,
    pub price: u32,
    pub sets: Vec<String>,
    pub cards: u32,
    /// ungeöffnete Packs im Besitz
    pub owned: u32,
}

const SCHEMA: &str = "
CREATE TABLE IF NOT EXISTS meta (key TEXT PRIMARY KEY, value TEXT NOT NULL);
CREATE TABLE IF NOT EXISTS packs (id TEXT PRIMARY KEY, payload TEXT NOT NULL);
CREATE TABLE IF NOT EXISTS inventory (
    user_id INTEGER NOT NULL,
    pack_id TEXT NOT NULL,
    count   INTEGER NOT NULL,
    PRIMARY KEY (user_id, pack_id)
);
CREATE TABLE IF NOT EXISTS pulls (
    user_id  INTEGER NOT NULL,
    card_id  INTEGER NOT NULL,
    count    INTEGER NOT NULL,
    first_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%d %H:%M:%S', 'now')),
    PRIMARY KEY (user_id, card_id)
);
CREATE TABLE IF NOT EXISTS openings (
    id      INTEGER PRIMARY KEY AUTOINCREMENT,
    user_id INTEGER NOT NULL,
    pack_id TEXT NOT NULL,
    cards   TEXT NOT NULL,
    at      TEXT NOT NULL DEFAULT (strftime('%Y-%m-%d %H:%M:%S', 'now'))
);
";

pub struct BoosterStore {
    db: Mutex<Connection>,
}

impl BoosterStore {
    /// `path = None` → nur im Speicher (Tests, Entwicklung ohne `DATA_DIR`)
    pub fn open(path: Option<&Path>) -> rusqlite::Result<Self> {
        let db = match path {
            Some(p) => Connection::open(p)?,
            None => Connection::open_in_memory()?,
        };
        db.execute_batch(SCHEMA)?;
        // eingebaute Packs nur einmal übernehmen – im Dev-Panel Gelöschtes kommt nicht wieder
        let seeded: bool = db.query_row("SELECT count(*) > 0 FROM meta WHERE key = 'seeded'", [], |r| r.get(0))?;
        if !seeded {
            for def in builtin_packs() {
                db.execute(
                    "INSERT OR IGNORE INTO packs (id, payload) VALUES (?1, ?2)",
                    params![def.id, serde_json::to_string(&def).expect("serialisierbar")],
                )?;
            }
            db.execute("INSERT INTO meta (key, value) VALUES ('seeded', '1')", [])?;
        }
        Ok(Self { db: Mutex::new(db) })
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, Connection> {
        self.db.lock().expect("Booster-DB vergiftet")
    }

    fn packs_in(db: &Connection) -> Vec<PackDef> {
        let read = || -> rusqlite::Result<Vec<PackDef>> {
            let mut stmt = db.prepare("SELECT payload FROM packs")?;
            let rows = stmt.query_map([], |r| r.get::<_, String>(0))?;
            Ok(rows.filter_map(|p| p.ok().and_then(|p| serde_json::from_str(&p).ok())).collect())
        };
        let mut list = read().unwrap_or_else(|e| {
            tracing::warn!("Booster-Packs nicht lesbar: {e}");
            Vec::new()
        });
        list.sort_by(|a, b| a.order.cmp(&b.order).then_with(|| a.name.cmp(&b.name)));
        list
    }

    /// Alle Packs (Dev-Panel), sortiert
    pub fn packs(&self) -> Vec<PackDef> {
        Self::packs_in(&self.lock())
    }

    pub fn pack(&self, id: &str) -> Option<PackDef> {
        self.packs().into_iter().find(|p| p.id == id)
    }

    pub fn upsert(&self, def: &PackDef) -> Result<(), BoosterError> {
        validate(def)?;
        self.lock().execute(
            "INSERT INTO packs (id, payload) VALUES (?1, ?2) ON CONFLICT(id) DO UPDATE SET payload = excluded.payload",
            params![def.id, serde_json::to_string(def).expect("serialisierbar")],
        )?;
        Ok(())
    }

    /// Pack löschen; ungeöffnete Packs der Spieler verfallen mit
    pub fn delete(&self, id: &str) -> Result<bool, BoosterError> {
        let mut db = self.lock();
        let tx = db.transaction()?;
        let n = tx.execute("DELETE FROM packs WHERE id = ?1", [id])?;
        tx.execute("DELETE FROM inventory WHERE pack_id = ?1", [id])?;
        tx.commit()?;
        Ok(n > 0)
    }

    pub fn inventory(&self, user_id: i64) -> BTreeMap<String, u32> {
        let db = self.lock();
        let read = || -> rusqlite::Result<BTreeMap<String, u32>> {
            let mut stmt = db.prepare("SELECT pack_id, count FROM inventory WHERE user_id = ?1 AND count > 0")?;
            let rows = stmt.query_map([user_id], |r| Ok((r.get(0)?, r.get(1)?)))?;
            rows.collect()
        };
        read().unwrap_or_default()
    }

    /// Shop-Ansicht: aktive Packs plus solche, von denen der Spieler noch ungeöffnete hat
    pub fn views(&self, user_id: i64) -> Vec<PackView> {
        let inv = self.inventory(user_id);
        self.packs()
            .into_iter()
            .filter(|p| p.active || inv.contains_key(&p.id))
            .map(|p| PackView {
                owned: inv.get(&p.id).copied().unwrap_or(0),
                id: p.id,
                name: p.name,
                image: p.image,
                price: p.price,
                sets: p.sets,
                cards: p.cards,
            })
            .collect()
    }

    /// Ungeöffnete Packs gutschreiben (Kauf, Dev-Panel)
    pub fn add(&self, user_id: i64, pack_id: &str, count: u32) -> Result<u32, BoosterError> {
        let db = self.lock();
        if !Self::packs_in(&db).iter().any(|p| p.id == pack_id) {
            return Err(BoosterError::Unknown);
        }
        db.execute(
            "INSERT INTO inventory (user_id, pack_id, count) VALUES (?1, ?2, ?3)
             ON CONFLICT(user_id, pack_id) DO UPDATE SET count = count + excluded.count",
            params![user_id, pack_id, count],
        )?;
        Ok(db.query_row("SELECT count FROM inventory WHERE user_id = ?1 AND pack_id = ?2", params![user_id, pack_id], |r| r.get(0))?)
    }

    /// `count` Packs öffnen. `pool`: alle Karten aus dem Karten-Repo (Sets filtert das Pack, `disabled_sets` sind aus).
    pub fn open_packs<R: Rng>(
        &self,
        user_id: i64,
        pack_id: &str,
        count: u32,
        pool: &[OwnedCard],
        disabled_sets: &BTreeSet<String>,
        rng: &mut R,
    ) -> Result<Vec<Vec<PulledCard>>, BoosterError> {
        let mut db = self.lock();
        let def = Self::packs_in(&db).into_iter().find(|p| p.id == pack_id).ok_or(BoosterError::Unknown)?;
        let have: u32 = db
            .query_row("SELECT count FROM inventory WHERE user_id = ?1 AND pack_id = ?2", params![user_id, pack_id], |r| r.get(0))
            .optional()?
            .unwrap_or(0);
        if count == 0 || count > have {
            return Err(BoosterError::NotEnough);
        }
        let pool: Vec<OwnedCard> = pool
            .iter()
            .filter(|c| {
                let set = c.set.as_deref().unwrap_or("");
                (def.sets.is_empty() || def.sets.iter().any(|s| s == set)) && !disabled_sets.contains(set)
            })
            .cloned()
            .collect();
        let packs: Vec<Vec<OwnedCard>> = (0..count).map(|_| roll(&def, &pool, rng)).collect();
        if packs.iter().any(Vec::is_empty) {
            return Err(BoosterError::NoCards);
        }

        let tx = db.transaction()?;
        let mut seen: HashSet<i64> = {
            let mut stmt = tx.prepare("SELECT card_id FROM pulls WHERE user_id = ?1")?;
            let rows = stmt.query_map([user_id], |r| r.get(0))?;
            rows.collect::<rusqlite::Result<_>>()?
        };
        tx.execute("UPDATE inventory SET count = count - ?3 WHERE user_id = ?1 AND pack_id = ?2", params![user_id, pack_id, count])?;
        let mut out = Vec::with_capacity(packs.len());
        for cards in packs {
            let mut pulled = Vec::with_capacity(cards.len());
            for card in cards {
                tx.execute(
                    "INSERT INTO pulls (user_id, card_id, count) VALUES (?1, ?2, 1)
                     ON CONFLICT(user_id, card_id) DO UPDATE SET count = count + 1",
                    params![user_id, card.id],
                )?;
                let version = version_of(&card).unwrap_or("common");
                pulled.push(PulledCard {
                    new: seen.insert(card.id),
                    version: version.into(),
                    rarity: rank(version).unwrap_or(0) as u32,
                    card,
                });
            }
            let ids: Vec<i64> = pulled.iter().map(|p| p.card.id).collect();
            tx.execute(
                "INSERT INTO openings (user_id, pack_id, cards) VALUES (?1, ?2, ?3)",
                params![user_id, pack_id, serde_json::to_string(&ids).expect("serialisierbar")],
            )?;
            out.push(pulled);
        }
        tx.commit()?;
        Ok(out)
    }

    /// Gezogene Exemplare eines Spielers: Karten-ID im Repo → Anzahl
    pub fn pulls(&self, user_id: i64) -> BTreeMap<i64, u32> {
        let db = self.lock();
        let read = || -> rusqlite::Result<BTreeMap<i64, u32>> {
            let mut stmt = db.prepare("SELECT card_id, count FROM pulls WHERE user_id = ?1")?;
            let rows = stmt.query_map([user_id], |r| Ok((r.get(0)?, r.get(1)?)))?;
            rows.collect()
        };
        read().unwrap_or_default()
    }

    /// Gezogene Karten als Sammlung (pr0data-Konten): ein Exemplar je Karte und Version, eigener ID-Bereich
    pub fn collection(&self, user_id: i64, repo: &[OwnedCard]) -> Vec<OwnedCard> {
        let pulls = self.pulls(user_id);
        repo.iter().filter(|c| pulls.contains_key(&c.id)).map(|c| OwnedCard { id: PULL_ID_OFFSET + c.id, ..c.clone() }).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rand::SeedableRng;
    use rand::rngs::StdRng;

    /// Karte `base` in den Versionen `versions` (Plätze in `VERSIONS`), Set `set`
    fn cards(base: i64, set: &str, versions: &[&str]) -> Vec<OwnedCard> {
        versions
            .iter()
            .map(|v| OwnedCard {
                id: base * 100 + VERSIONS.iter().position(|x| x == v).unwrap() as i64,
                base_card_id: base,
                name: format!("K{base}"),
                variant: Some(v.to_string()),
                image_url: String::new(),
                set: Some(set.into()),
                stats: Vec::new(),
            })
            .collect()
    }

    fn pool() -> Vec<OwnedCard> {
        let mut p = Vec::new();
        for b in 1..=10 {
            p.extend(cards(b, if b <= 5 { "classic" } else { "u1l" }, &["common", "common_holo", "semi_rare", "rainbow_rare", "gold"]));
        }
        p
    }

    #[test]
    fn builtin_packs_are_valid() {
        for p in builtin_packs() {
            validate(&p).unwrap();
        }
    }

    #[test]
    fn last_card_is_at_least_the_minimum_and_weights_count() {
        let def = builtin_packs().remove(0);
        let mut rng = StdRng::seed_from_u64(7);
        let mut commons = 0;
        for _ in 0..500 {
            let pack = roll(&def, &pool(), &mut rng);
            assert_eq!(pack.len(), 5);
            let last = version_of(pack.last().unwrap()).unwrap();
            assert!(rank(last).unwrap() >= rank("common_holo").unwrap(), "letzte Karte {last}");
            assert_ne!(last, "gold", "Gewicht 0 kommt nie");
            commons += pack[..4].iter().filter(|c| version_of(c) == Some("common")).count();
        }
        // 600 von 930 Gewicht (ohne Versionen, die im Pool fehlen) → etwa zwei Drittel der ersten vier Karten
        assert!((1100..1450).contains(&commons), "{commons} gewöhnliche von 2000");
    }

    #[test]
    fn missing_rarities_fall_back_to_what_exists() {
        let mut def = builtin_packs().remove(0);
        def.last_min = "artwork".into();
        let only_common = cards(1, "classic", &["common"]);
        let pack = roll(&def, &only_common, &mut StdRng::seed_from_u64(1));
        assert_eq!(pack.len(), 5, "letzte Karte nimmt, was es gibt");
    }

    #[test]
    fn open_uses_inventory_counts_pulls_and_respects_sets() {
        let s = BoosterStore::open(None).unwrap();
        let mut rng = StdRng::seed_from_u64(3);
        assert!(matches!(s.open_packs(1, "u1l", 1, &pool(), &BTreeSet::new(), &mut rng), Err(BoosterError::NotEnough)));
        assert_eq!(s.add(1, "u1l", 3).unwrap(), 3);
        let packs = s.open_packs(1, "u1l", 2, &pool(), &BTreeSet::new(), &mut rng).unwrap();
        assert_eq!(packs.len(), 2);
        assert!(packs.iter().flatten().all(|p| p.card.set.as_deref() == Some("u1l")), "nur Karten aus dem Set");
        assert_eq!(s.inventory(1)["u1l"], 1);
        let total: u32 = s.pulls(1).values().sum();
        assert_eq!(total, 10);
        // „neu“ nur beim ersten Mal
        let firsts = packs.iter().flatten().filter(|p| p.new).count();
        assert_eq!(firsts, s.pulls(1).len());
        // ausgeschaltetes Set: keine Karten mehr
        let off: BTreeSet<String> = ["u1l".to_string()].into();
        assert!(matches!(s.open_packs(1, "u1l", 1, &pool(), &off, &mut rng), Err(BoosterError::NoCards)));
        assert_eq!(s.inventory(1)["u1l"], 1, "nichts verbraucht");
    }

    #[test]
    fn pulled_cards_get_their_own_ids() {
        let s = BoosterStore::open(None).unwrap();
        s.add(5, "classic", 1).unwrap();
        s.open_packs(5, "classic", 1, &pool(), &BTreeSet::new(), &mut StdRng::seed_from_u64(9)).unwrap();
        let coll = s.collection(5, &pool());
        assert!(!coll.is_empty());
        assert!(coll.iter().all(|c| c.id > PULL_ID_OFFSET));
        assert!(s.collection(6, &pool()).is_empty(), "andere Spieler haben nichts");
    }

    #[test]
    fn validation() {
        let mut p = builtin_packs().remove(0);
        p.cards = 0;
        assert!(validate(&p).is_err());
        let mut p = builtin_packs().remove(0);
        p.weights.insert("glitzer".into(), 5);
        assert!(validate(&p).is_err());
        let mut p = builtin_packs().remove(0);
        p.weights = [("common".to_string(), 10)].into();
        assert!(validate(&p).is_err(), "letzte Karte braucht etwas ab common_holo");
    }
}
