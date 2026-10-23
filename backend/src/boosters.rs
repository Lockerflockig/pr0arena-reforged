//! Booster-Packs (Funktion `boosters`, Standard aus): im Shop für Dunkle Materie kaufen, öffnen, Karten ziehen.
//!
//! Seltenheit = Kartenversion aus dem Karten-Repo (common, common_holo, semi_rare …). Packs legt man im Dev-Panel an:
//! Kartensets, Karten pro Pack, Mindest-Seltenheit der letzten Karte. Die Chancen je Seltenheit gelten für alle Packs
//! gemeinsam; ein Pack kann eigene haben. Gezogenes zählt je
//! Spieler und Exemplar; pr0data-Konten bekommen es zusätzlich in ihre Sammlung, eigene Konten haben ohnehin alle
//! Karten. Ist die Funktion aus, gibt es nichts davon – auch nicht in der Sammlung.
//!
//! Aufwerten: mehrere Kopien einer Version ergeben eine der nächsten Version derselben Karte (Kosten je Schritt im
//! Dev-Panel). „Alle aufwerten“ behält von jeder Version eine Kopie.

use std::collections::{BTreeMap, HashMap, HashSet};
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

/// Aufwertung in dieser Reihenfolge; fehlt einer Karte eine Version, geht es zur nächsten, die sie hat
pub const UPGRADE_CHAIN: [&str; 7] =
    ["common", "common_holo", "semi_rare", "semi_rare_holo", "rainbow_rare", "rainbow_rare_holo", "artwork"];

/// Kopien je Aufwertung, Schlüssel = Ausgangsversion (alle Glieder außer dem letzten)
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[ts(export)]
pub struct UpgradeRules {
    pub costs: BTreeMap<String, u32>,
}

impl Default for UpgradeRules {
    fn default() -> Self {
        Self { costs: UPGRADE_CHAIN[..UPGRADE_CHAIN.len() - 1].iter().map(|v| (v.to_string(), 3)).collect() }
    }
}

impl UpgradeRules {
    pub fn validate(&self) -> Result<(), BoosterError> {
        for (from, cost) in &self.costs {
            if !UPGRADE_CHAIN[..UPGRADE_CHAIN.len() - 1].contains(&from.as_str()) {
                return Err(BoosterError::Invalid(format!("„{from}“ lässt sich nicht aufwerten")));
            }
            if !(2..=50).contains(cost) {
                return Err(BoosterError::Invalid("2–50 Kopien je Aufwertung".into()));
            }
        }
        Ok(())
    }

    fn cost(&self, from: &str) -> u32 {
        self.costs.get(from).copied().unwrap_or(3)
    }
}

/// Karten im Repo nach Basiskarte und Version (für Aufwertungsziele). `available`: mögliche Ziele (Versionen mit
/// Bild); gezogene Karten selbst findet der Index in `repo`, auch wenn ihr Bild inzwischen fehlt.
struct RepoIndex<'a> {
    by_id: HashMap<i64, &'a OwnedCard>,
    versions: HashMap<i64, HashMap<&'static str, i64>>,
}

impl<'a> RepoIndex<'a> {
    fn new(repo: &'a [OwnedCard], available: &[OwnedCard]) -> Self {
        let mut versions: HashMap<i64, HashMap<&'static str, i64>> = HashMap::new();
        for c in available {
            if let Some(v) = version_of(c) {
                versions.entry(c.base_card_id).or_default().insert(v, c.id);
            }
        }
        Self { by_id: repo.iter().map(|c| (c.id, c)).collect(), versions }
    }

    /// Nächste Version derselben Karte: (Karten-ID, Version)
    fn target(&self, card: &OwnedCard) -> Option<(i64, &'static str)> {
        let from = UPGRADE_CHAIN.iter().position(|v| Some(*v) == version_of(card))?;
        let have = self.versions.get(&card.base_card_id)?;
        UPGRADE_CHAIN[from + 1..].iter().find_map(|v| have.get(v).map(|id| (*id, *v)))
    }
}

/// Eine gezogene Karte in der Sammlung (Seite „Sammlung“)
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ts_rs::TS)]
#[ts(export)]
pub struct PullView {
    pub card: OwnedCard,
    pub version: String,
    pub rarity: u32,
    pub count: u32,
    /// seit dem letzten Besuch der Sammlung dazugekommen
    pub new: bool,
    /// nächste Version und Kopien dafür; fehlt = höchste Stufe
    pub upgrade: Option<UpgradeTarget>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, ts_rs::TS)]
#[ts(export)]
pub struct UpgradeTarget {
    pub version: String,
    pub cost: u32,
}

/// So viele Karten (Versionen mit Bild) lassen sich aus einem Set ziehen – für „Classic 120/420“ in der Sammlung
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ts_rs::TS)]
#[ts(export)]
pub struct SetTotal {
    /// Set-ID wie `classic`; leer = ohne Set
    pub set: String,
    pub total: u32,
}

/// Ziehbare Versionen je Set
pub fn set_totals(available: &[OwnedCard]) -> Vec<SetTotal> {
    let mut by_set: BTreeMap<String, u32> = BTreeMap::new();
    for c in available.iter().filter(|c| version_of(c).is_some()) {
        *by_set.entry(c.set.clone().unwrap_or_default()).or_default() += 1;
    }
    by_set.into_iter().map(|(set, total)| SetTotal { set, total }).collect()
}

/// Ergebnis einer Aufwertung: `count` × `from` → `to`
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ts_rs::TS)]
#[ts(export)]
pub struct UpgradeStep {
    pub name: String,
    pub from: String,
    pub to: String,
    pub count: u32,
    /// die neue Version (Bild, Werte) – das Ergebnis wird wie gezogene Karten gezeigt
    pub card: OwnedCard,
    /// Rang der neuen Version
    pub rarity: u32,
    /// diese Version gab es vorher nicht in der Sammlung
    pub new: bool,
}

impl UpgradeStep {
    fn new(card: &OwnedCard, from: &str, target: &OwnedCard, to: &str, count: u32, new: bool) -> Self {
        UpgradeStep {
            name: card.name.clone(),
            from: from.into(),
            to: to.into(),
            count,
            card: target.clone(),
            rarity: rank(to).unwrap_or(0) as u32,
            new,
        }
    }
}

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
    /// Gewicht je Seltenheit; fehlt oder 0 = kommt nicht vor. Gilt nur mit `own_odds`, sonst die gemeinsamen.
    pub weights: BTreeMap<String, u32>,
    /// eigene Chancen statt der gemeinsamen
    #[serde(default)]
    pub own_odds: bool,
    /// Die letzte Karte ist mindestens so selten
    pub last_min: String,
    pub active: bool,
    #[serde(default)]
    pub order: i32,
}

impl PackDef {
    /// Mit den Chancen, die beim Ziehen gelten
    pub fn with_odds(mut self, odds: &Odds) -> Self {
        if !self.own_odds {
            self.weights = odds.weights.clone();
        }
        self
    }
}

/// Gemeinsame Chancen je Seltenheit (Gewichte, relativ) für alle Packs ohne eigene
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Odds {
    pub weights: BTreeMap<String, u32>,
}

impl Default for Odds {
    fn default() -> Self {
        Self { weights: default_weights() }
    }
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
        own_odds: false,
        last_min: "common_holo".into(),
        active: true,
        order,
    };
    vec![
        pack("mixed", "Gemischtes Pack", &[], 0),
        pack("classic", "Classic-Pack", &["classic"], 1),
        pack("u1l", "Uni1-Legends-Pack", &["u1l"], 2),
        pack("u6heroes", "Heroes-of-Uni-6-Pack", &["u6heroes"], 3),
        pack("allstars", "Allstars-Pack", &["allstars"], 4),
        pack("unbreakable_bonds", "Unbreakable-Bonds-Pack", &["unbreakable_bonds"], 5),
    ]
}

/// Frühere Standardnamen eingebauter Packs → heutige (wie auf den Packbildern). Im Dev-Panel umbenannte bleiben.
const RENAMED_PACKS: [(&str, &str, &str); 2] =
    [("u1l", "U1L-Pack", "Uni1-Legends-Pack"), ("u6heroes", "U6-Heroes-Pack", "Heroes-of-Uni-6-Pack")];

fn rename_old_pack_names(db: &Connection) -> rusqlite::Result<()> {
    for (id, old, new) in RENAMED_PACKS {
        db.execute(
            "UPDATE packs SET payload = json_set(payload, '$.name', ?3) WHERE id = ?1 AND json_extract(payload, '$.name') = ?2",
            params![id, old, new],
        )?;
    }
    Ok(())
}

#[derive(Debug, thiserror::Error)]
pub enum BoosterError {
    #[error("Dieses Pack gibt es nicht")]
    Unknown,
    #[error("Du hast nicht genug ungeöffnete Packs")]
    NotEnough,
    #[error("In diesem Pack gibt es gerade keine Karten")]
    NoCards,
    #[error("Dafür hast du nicht genug Kopien")]
    TooFewCopies,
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
            BoosterError::TooFewCopies => "booster_too_few",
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
    unseen   INTEGER NOT NULL DEFAULT 1,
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
        // ältere Datenbank ohne neu-Markierung
        let has_unseen: bool =
            db.query_row("SELECT count(*) > 0 FROM pragma_table_info('pulls') WHERE name = 'unseen'", [], |r| r.get(0))?;
        if !has_unseen {
            db.execute("ALTER TABLE pulls ADD COLUMN unseen INTEGER NOT NULL DEFAULT 0", [])?;
        }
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
        rename_old_pack_names(&db)?;
        Ok(Self { db: Mutex::new(db) })
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, Connection> {
        self.db.lock().expect("Booster-DB vergiftet")
    }

    fn packs_in(db: &Connection) -> Vec<PackDef> {
        let read = || -> rusqlite::Result<Vec<PackDef>> {
            let mut stmt = db.prepare("SELECT payload FROM packs")?;
            let rows = stmt.query_map([], |r| r.get::<_, String>(0))?;
            Ok(rows.filter_map(|p| p.ok().and_then(|p| Self::parse_pack(&p))).collect())
        };
        let mut list = read().unwrap_or_else(|e| {
            tracing::warn!("Booster-Packs nicht lesbar: {e}");
            Vec::new()
        });
        list.sort_by(|a, b| a.order.cmp(&b.order).then_with(|| a.name.cmp(&b.name)));
        list
    }

    /// Packs von vor den gemeinsamen Chancen: eigene Chancen nur, wenn sie von den Standardwerten abweichen
    fn parse_pack(payload: &str) -> Option<PackDef> {
        let mut v: serde_json::Value = serde_json::from_str(payload).ok()?;
        if v.get("own_odds").is_none() {
            let weights = v.get("weights").and_then(|w| serde_json::from_value::<BTreeMap<String, u32>>(w.clone()).ok());
            v["own_odds"] = weights.is_some_and(|w| w != default_weights()).into();
        }
        serde_json::from_value(v).ok()
    }

    fn odds_in(db: &Connection) -> Odds {
        let stored: Option<String> = db.query_row("SELECT value FROM meta WHERE key = 'odds'", [], |r| r.get(0)).optional().ok().flatten();
        stored.and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default()
    }

    /// Gemeinsame Chancen
    pub fn odds(&self) -> Odds {
        Self::odds_in(&self.lock())
    }

    /// Gemeinsame Chancen ändern; jedes Pack ohne eigene muss damit gültig bleiben (letzte Karte)
    pub fn set_odds(&self, odds: &Odds) -> Result<(), BoosterError> {
        if let Some(k) = odds.weights.keys().find(|k| rank(k).is_none()) {
            return Err(BoosterError::Invalid(format!("unbekannte Seltenheit „{k}“")));
        }
        let db = self.lock();
        for p in Self::packs_in(&db).into_iter().filter(|p| !p.own_odds) {
            let name = p.name.clone();
            validate(&p.with_odds(odds)).map_err(|e| BoosterError::Invalid(format!("Pack „{name}“: {e}")))?;
        }
        db.execute(
            "INSERT INTO meta (key, value) VALUES ('odds', ?1) ON CONFLICT(key) DO UPDATE SET value = excluded.value",
            [serde_json::to_string(odds).expect("serialisierbar")],
        )?;
        Ok(())
    }

    /// Alle Packs (Dev-Panel), sortiert
    pub fn packs(&self) -> Vec<PackDef> {
        Self::packs_in(&self.lock())
    }

    pub fn pack(&self, id: &str) -> Option<PackDef> {
        self.packs().into_iter().find(|p| p.id == id)
    }

    pub fn upsert(&self, def: &PackDef) -> Result<(), BoosterError> {
        validate(&def.clone().with_odds(&self.odds()))?;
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

    /// `count` Packs öffnen. `pool`: alle Karten aus dem Karten-Repo (Sets filtert das Pack); `allowed`: Karte darf
    /// vorkommen (Set an, Karte nicht einzeln ausgeschaltet).
    pub fn open_packs<R: Rng>(
        &self,
        user_id: i64,
        pack_id: &str,
        count: u32,
        pool: &[OwnedCard],
        allowed: impl Fn(&OwnedCard) -> bool,
        rng: &mut R,
    ) -> Result<Vec<Vec<PulledCard>>, BoosterError> {
        let mut db = self.lock();
        let def = Self::packs_in(&db).into_iter().find(|p| p.id == pack_id).ok_or(BoosterError::Unknown)?;
        let def = def.with_odds(&Self::odds_in(&db));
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
                (def.sets.is_empty() || def.sets.iter().any(|s| s == set)) && allowed(c)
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
                    "INSERT INTO pulls (user_id, card_id, count, unseen) VALUES (?1, ?2, 1, 1)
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

    pub fn upgrade_rules(&self) -> UpgradeRules {
        let db = self.lock();
        let stored: Option<String> =
            db.query_row("SELECT value FROM meta WHERE key = 'upgrade_rules'", [], |r| r.get(0)).optional().ok().flatten();
        stored.and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default()
    }

    pub fn set_upgrade_rules(&self, rules: &UpgradeRules) -> Result<(), BoosterError> {
        rules.validate()?;
        self.lock().execute(
            "INSERT INTO meta (key, value) VALUES ('upgrade_rules', ?1) ON CONFLICT(key) DO UPDATE SET value = excluded.value",
            [serde_json::to_string(rules).expect("serialisierbar")],
        )?;
        Ok(())
    }

    /// Sammlung eines Spielers: gezogene Karten mit Anzahl, neu-Markierung und Aufwertungsziel
    pub fn collection_view(&self, user_id: i64, repo: &[OwnedCard], available: &[OwnedCard]) -> Vec<PullView> {
        let rules = self.upgrade_rules();
        let index = RepoIndex::new(repo, available);
        let db = self.lock();
        let read = || -> rusqlite::Result<Vec<(i64, u32, bool)>> {
            let mut stmt = db.prepare("SELECT card_id, count, unseen FROM pulls WHERE user_id = ?1 AND count > 0")?;
            let rows = stmt.query_map([user_id], |r| Ok((r.get(0)?, r.get(1)?, r.get::<_, i64>(2)? != 0)))?;
            rows.collect()
        };
        let mut out: Vec<PullView> = read()
            .unwrap_or_default()
            .into_iter()
            .filter_map(|(id, count, new)| {
                let card = *index.by_id.get(&id)?;
                let version = version_of(card)?;
                Some(PullView {
                    upgrade: index.target(card).map(|(_, to)| UpgradeTarget { version: to.into(), cost: rules.cost(version) }),
                    card: card.clone(),
                    version: version.into(),
                    rarity: rank(version).unwrap_or(0) as u32,
                    count,
                    new,
                })
            })
            .collect();
        out.sort_by(|a, b| a.card.base_card_id.cmp(&b.card.base_card_id).then(a.rarity.cmp(&b.rarity)));
        out
    }

    /// Sammlung angesehen: nichts mehr „neu“
    pub fn mark_seen(&self, user_id: i64) -> Result<(), BoosterError> {
        self.lock().execute("UPDATE pulls SET unseen = 0 WHERE user_id = ?1 AND unseen != 0", [user_id])?;
        Ok(())
    }

    /// `times` Aufwertungen von `from` auf `to` in einer Transaktion buchen
    fn apply_upgrade(tx: &rusqlite::Transaction, user_id: i64, from: i64, to: i64, cost: u32, times: u32) -> rusqlite::Result<()> {
        tx.execute("UPDATE pulls SET count = count - ?3 WHERE user_id = ?1 AND card_id = ?2", params![user_id, from, cost * times])?;
        tx.execute("DELETE FROM pulls WHERE user_id = ?1 AND card_id = ?2 AND count <= 0", params![user_id, from])?;
        tx.execute(
            "INSERT INTO pulls (user_id, card_id, count, unseen) VALUES (?1, ?2, ?3, 1)
             ON CONFLICT(user_id, card_id) DO UPDATE SET count = count + excluded.count",
            params![user_id, to, times],
        )?;
        Ok(())
    }

    /// Eine Karte einmal aufwerten (darf auch die letzte Kopie verbrauchen)
    pub fn upgrade(&self, user_id: i64, card_id: i64, repo: &[OwnedCard], available: &[OwnedCard]) -> Result<UpgradeStep, BoosterError> {
        let rules = self.upgrade_rules();
        let index = RepoIndex::new(repo, available);
        let card = *index.by_id.get(&card_id).ok_or(BoosterError::Unknown)?;
        let from = version_of(card).ok_or(BoosterError::Unknown)?;
        let (to_id, to) = index.target(card).ok_or_else(|| BoosterError::Invalid("höchste Stufe erreicht".into()))?;
        let cost = rules.cost(from);
        let target = *index.by_id.get(&to_id).ok_or(BoosterError::Unknown)?;
        let mut db = self.lock();
        let count_of = |db: &Connection, id: i64| -> rusqlite::Result<u32> {
            Ok(db
                .query_row("SELECT count FROM pulls WHERE user_id = ?1 AND card_id = ?2", params![user_id, id], |r| r.get(0))
                .optional()?
                .unwrap_or(0))
        };
        if count_of(&db, card_id)? < cost {
            return Err(BoosterError::TooFewCopies);
        }
        let new = count_of(&db, to_id)? == 0;
        let tx = db.transaction()?;
        Self::apply_upgrade(&tx, user_id, card_id, to_id, cost, 1)?;
        tx.commit()?;
        Ok(UpgradeStep::new(card, from, target, to, 1, new))
    }

    /// Alles aufwerten, was geht, und dabei von jeder Version eine Kopie behalten. Läuft von unten nach oben,
    /// damit Aufgewertetes gleich weiter aufsteigen kann.
    pub fn auto_upgrade(&self, user_id: i64, repo: &[OwnedCard], available: &[OwnedCard]) -> Result<Vec<UpgradeStep>, BoosterError> {
        let rules = self.upgrade_rules();
        let index = RepoIndex::new(repo, available);
        let mut db = self.lock();
        let tx = db.transaction()?;
        let mut counts: HashMap<i64, u32> = {
            let mut stmt = tx.prepare("SELECT card_id, count FROM pulls WHERE user_id = ?1")?;
            let rows = stmt.query_map([user_id], |r| Ok((r.get(0)?, r.get(1)?)))?;
            rows.collect::<rusqlite::Result<_>>()?
        };
        let mut steps = Vec::new();
        for from in &UPGRADE_CHAIN[..UPGRADE_CHAIN.len() - 1] {
            let cost = rules.cost(from);
            let mut ids: Vec<i64> =
                counts.keys().copied().filter(|id| index.by_id.get(id).is_some_and(|c| version_of(c) == Some(*from))).collect();
            ids.sort_unstable();
            for id in ids {
                let card = index.by_id[&id];
                let Some((to_id, to)) = index.target(card) else { continue };
                let Some(target) = index.by_id.get(&to_id).copied() else { continue };
                let spare = counts[&id].saturating_sub(1);
                let times = spare / cost;
                if times == 0 {
                    continue;
                }
                Self::apply_upgrade(&tx, user_id, id, to_id, cost, times)?;
                *counts.get_mut(&id).expect("vorhanden") -= cost * times;
                let had = counts.entry(to_id).or_insert(0);
                let new = *had == 0;
                *had += times;
                steps.push(UpgradeStep::new(card, from, target, to, times, new));
            }
        }
        tx.commit()?;
        Ok(steps)
    }

    /// Spieler gelöscht (DSGVO): ungeöffnete Packs, Gezogenes, Protokoll des Öffnens
    pub fn delete_user(&self, user_id: i64) -> rusqlite::Result<()> {
        let mut db = self.lock();
        let tx = db.transaction()?;
        for table in ["inventory", "pulls", "openings"] {
            tx.execute(&format!("DELETE FROM {table} WHERE user_id = ?1"), [user_id])?;
        }
        tx.commit()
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
    use std::collections::BTreeSet;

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
    fn set_totals_count_pullable_versions() {
        let mut p = pool();
        // unbekannte Version zählt nicht (lässt sich nicht ziehen)
        p.push(OwnedCard { id: 99_99, ..p[0].clone() });
        let totals = set_totals(&p);
        assert_eq!(totals, [SetTotal { set: "classic".into(), total: 25 }, SetTotal { set: "u1l".into(), total: 25 }]);
    }

    #[test]
    fn old_default_pack_names_are_renamed_custom_ones_kept() {
        let s = BoosterStore::open(None).unwrap();
        {
            let db = s.lock();
            for (id, name) in [("u1l", "U1L-Pack"), ("u6heroes", "Mein Heldenpack")] {
                let mut def = builtin_packs().into_iter().find(|p| p.id == id).unwrap();
                def.name = name.into();
                db.execute("UPDATE packs SET payload = ?2 WHERE id = ?1", params![id, serde_json::to_string(&def).unwrap()]).unwrap();
            }
            rename_old_pack_names(&db).unwrap();
        }
        assert_eq!(s.pack("u1l").unwrap().name, "Uni1-Legends-Pack");
        assert_eq!(s.pack("u6heroes").unwrap().name, "Mein Heldenpack", "selbst vergeben bleibt");
        assert_eq!(s.pack("u1l").unwrap().sets, ["u1l"], "sonst unverändert");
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
        assert!(matches!(s.open_packs(1, "u1l", 1, &pool(), |_| true, &mut rng), Err(BoosterError::NotEnough)));
        assert_eq!(s.add(1, "u1l", 3).unwrap(), 3);
        let packs = s.open_packs(1, "u1l", 2, &pool(), |_| true, &mut rng).unwrap();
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
        assert!(matches!(
            s.open_packs(1, "u1l", 1, &pool(), |c| !off.contains(c.set.as_deref().unwrap_or("")), &mut rng),
            Err(BoosterError::NoCards)
        ));
        // alle u1l-Karten bis auf eine einzeln aus → nur noch diese kommt vor
        let u1l: BTreeSet<i64> = (6..=10).filter(|b| *b != 7).collect();
        s.add(1, "u1l", 1).unwrap();
        let packs = s.open_packs(1, "u1l", 1, &pool(), |c| !u1l.contains(&c.base_card_id), &mut rng).unwrap();
        assert!(packs[0].iter().all(|c| c.card.base_card_id == 7), "nur die eingeschaltete Karte");
        assert_eq!(s.inventory(1)["u1l"], 1, "nichts verbraucht");
    }

    #[test]
    fn pulled_cards_get_their_own_ids() {
        let s = BoosterStore::open(None).unwrap();
        s.add(5, "classic", 1).unwrap();
        s.open_packs(5, "classic", 1, &pool(), |_| true, &mut StdRng::seed_from_u64(9)).unwrap();
        let coll = s.collection(5, &pool());
        assert!(!coll.is_empty());
        assert!(coll.iter().all(|c| c.id > PULL_ID_OFFSET));
        assert!(s.collection(6, &pool()).is_empty(), "andere Spieler haben nichts");
    }

    /// Spieler 1 hat `n` Kopien von `card_id` (direkt in der DB)
    fn give(s: &BoosterStore, card_id: i64, n: u32) {
        s.lock()
            .execute(
                "INSERT INTO pulls (user_id, card_id, count) VALUES (1, ?1, ?2) ON CONFLICT(user_id, card_id) DO UPDATE SET count = excluded.count",
                params![card_id, n],
            )
            .unwrap();
    }

    fn count(s: &BoosterStore, card_id: i64) -> u32 {
        s.pulls(1).get(&card_id).copied().unwrap_or(0)
    }

    #[test]
    fn manual_upgrade_may_use_the_last_copy_and_skips_missing_versions() {
        let s = BoosterStore::open(None).unwrap();
        // Karte 1 hat common, common_holo, semi_rare, rainbow_rare (kein semi_rare_holo)
        let p = pool();
        let id = |v: &str| 100 + VERSIONS.iter().position(|x| *x == v).unwrap() as i64;
        give(&s, id("common"), 3);
        let step = s.upgrade(1, id("common"), &p, &p).unwrap();
        assert_eq!((step.from.as_str(), step.to.as_str(), step.count), ("common", "common_holo", 1));
        assert_eq!(count(&s, id("common")), 0, "letzte Kopie verbraucht");
        assert_eq!(count(&s, id("common_holo")), 1);
        assert!(matches!(s.upgrade(1, id("common_holo"), &p, &p), Err(BoosterError::TooFewCopies)));
        // semi_rare → (kein semi_rare_holo) → rainbow_rare
        give(&s, id("semi_rare"), 3);
        assert_eq!(s.upgrade(1, id("semi_rare"), &p, &p).unwrap().to, "rainbow_rare");
    }

    #[test]
    fn auto_upgrade_keeps_one_of_each_and_climbs() {
        let s = BoosterStore::open(None).unwrap();
        let p = pool();
        let id = |v: &str| 200 + VERSIONS.iter().position(|x| *x == v).unwrap() as i64;
        // 10 common: 9 übrig → 3 holo; holo: 3 → 2 übrig → keine weitere (Kosten 3)
        give(&s, id("common"), 10);
        let steps = s.auto_upgrade(1, &p, &p).unwrap();
        assert_eq!(steps.len(), 1);
        // Ergebnis zeigt die neue Version
        assert_eq!((steps[0].card.id, steps[0].count, steps[0].new), (id("common_holo"), 3, true));
        assert_eq!(steps[0].rarity as usize, rank("common_holo").unwrap());
        assert_eq!(count(&s, id("common")), 1);
        assert_eq!(count(&s, id("common_holo")), 3);
        // noch 4 holo dazu → 7 → 6 übrig → 2 semi_rare
        give(&s, id("common_holo"), 7);
        s.auto_upgrade(1, &p, &p).unwrap();
        assert_eq!(count(&s, id("common_holo")), 1);
        assert_eq!(count(&s, id("semi_rare")), 2);
        // Aufgewertetes ist neu, Ansehen nimmt das weg
        let view = s.collection_view(1, &p, &p);
        assert!(view.iter().find(|v| v.card.id == id("semi_rare")).unwrap().new);
        s.mark_seen(1).unwrap();
        assert!(s.collection_view(1, &p, &p).iter().all(|v| !v.new));
    }

    #[test]
    fn upgrade_costs_come_from_the_rules() {
        let s = BoosterStore::open(None).unwrap();
        let p = pool();
        let mut rules = UpgradeRules::default();
        rules.costs.insert("common".into(), 2);
        s.set_upgrade_rules(&rules).unwrap();
        give(&s, 300, 2);
        assert_eq!(s.upgrade(1, 300, &p, &p).unwrap().to, "common_holo");
        rules.costs.insert("common".into(), 1);
        assert!(s.set_upgrade_rules(&rules).is_err(), "mindestens 2");
        rules.costs.insert("artwork".into(), 3);
        rules.costs.insert("common".into(), 3);
        assert!(s.set_upgrade_rules(&rules).is_err(), "Artwork ist die höchste Stufe");
    }

    #[test]
    fn shared_odds_apply_to_packs_without_their_own() {
        let s = BoosterStore::open(None).unwrap();
        let mut own = builtin_packs().remove(1);
        own.own_odds = true;
        own.weights = [("common".to_string(), 1), ("rainbow_rare".to_string(), 1)].into();
        s.upsert(&own).unwrap();
        // nur Gold: für die letzte Karte (ab Common Holo) gibt es etwas – alles andere kommt nicht mehr vor
        let gold = Odds { weights: [("gold".to_string(), 1)].into() };
        s.set_odds(&gold).unwrap();
        let mut rng = StdRng::seed_from_u64(3);
        let shared = s.pack("mixed").unwrap().with_odds(&s.odds());
        assert!(roll(&shared, &pool(), &mut rng).iter().all(|c| version_of(c) == Some("gold")));
        let own = s.pack(&own.id).unwrap().with_odds(&s.odds());
        assert!(roll(&own, &pool(), &mut rng).iter().all(|c| matches!(version_of(c), Some("common" | "rainbow_rare"))));
        // nur Common: die letzte Karte der gemeinsamen Packs hätte nichts → abgelehnt
        let err = s.set_odds(&Odds { weights: [("common".to_string(), 1)].into() }).unwrap_err();
        assert!(err.to_string().contains("Gemischtes Pack"), "{err}");
        assert_eq!(s.odds(), gold);
    }

    #[test]
    fn packs_from_before_shared_odds_keep_changed_weights() {
        let mut p = serde_json::to_value(builtin_packs().remove(0)).unwrap();
        p.as_object_mut().unwrap().remove("own_odds");
        assert!(!BoosterStore::parse_pack(&p.to_string()).unwrap().own_odds, "Standardwerte → gemeinsame Chancen");
        p["weights"]["common"] = 1.into();
        assert!(BoosterStore::parse_pack(&p.to_string()).unwrap().own_odds, "geändert → eigene Chancen");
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
