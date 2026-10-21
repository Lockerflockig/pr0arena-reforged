//! Kartenrückseiten, Dunkle Materie (im Code `coins`) und Meilensteine (SQLite in `DATA_DIR/cardbacks.sqlite`,
//! ohne `DATA_DIR` im Speicher).
//!
//! Katalog und Freischaltregeln stehen in der DB und werden im Dev-Panel („Kartenrückseiten“)
//! gepflegt; beim ersten Start wird der eingebaute Katalog (`builtin_catalog`) übernommen.
//! Freischaltung: Standard (hat jeder), Shop (gegen Münzen), Meilenstein (automatisch nach einem
//! Spiel) oder von Hand (nur im Dev-Panel). Münzen gibt es pro Spiel/Sieg (Regeln im Dev-Panel),
//! nicht für markierte Konten und nicht für Spiele, die vor `min_rounds` Runden enden.
//!
//! Gewählt wird die Rückseite pro Deck (Deck-Editor). Ohne Wahl für ein Deck gilt die frühere
//! Konto-Wahl (`selected`), sonst die Standard-Rückseite.
//!
//! Neben Rückseiten verkauft der Shop weitere Artikel (`ItemKind`), z.B. Hintergründe für die Lobby.
//! Sie teilen Katalog, Freischaltregeln und Besitz; Hintergründe sieht nur der Spieler selbst.

use std::collections::{BTreeMap, HashSet};
use std::path::Path;
use std::sync::Mutex;

use rusqlite::{Connection, OptionalExtension, params};
use serde::{Deserialize, Serialize};

/// Was zählt bei einem Meilenstein
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "snake_case")]
pub enum Metric {
    /// gespielte Spiele (ohne abgebrochene)
    Games,
    Wins,
    /// längste Siegesserie
    WinStreak,
    /// einmal Platz 1 der Rangliste gegen Menschen (`count` egal)
    TopRank,
}

/// Wie eine Rückseite freigeschaltet wird
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Unlock {
    /// hat jeder
    Default,
    /// im Shop gegen Münzen
    Shop { price: u32 },
    /// automatisch, sobald der Zähler erreicht ist
    Milestone {
        metric: Metric,
        /// nur Spiele dieses Modus (z.B. `classic`); fehlt → alle Modi
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[ts(optional)]
        mode: Option<String>,
        /// nur Spiele gegen Menschen (nicht bei Platz 1 – der zählt ohnehin nur gegen Menschen)
        #[serde(default)]
        pvp_only: bool,
        #[serde(default = "one")]
        count: u32,
    },
    /// nur von Hand (Dev-Panel), z.B. für Events
    Manual,
}

fn one() -> u32 {
    1
}
fn yes() -> bool {
    true
}

/// Art eines Shop-Artikels
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "snake_case")]
pub enum ItemKind {
    /// Kartenrückseite (sehen Gegner und Zuschauer)
    #[default]
    CardBack,
    /// Hintergrund außerhalb von Spielen (sieht nur der Spieler selbst)
    Background,
    /// Emote im Spiel (sehen Gegner und Zuschauer)
    Emote,
}

impl ItemKind {
    fn key(self) -> &'static str {
        match self {
            ItemKind::CardBack => "card_back",
            ItemKind::Background => "background",
            ItemKind::Emote => "emote",
        }
    }
}

fn half() -> u8 {
    50
}

/// Ein Artikel im Katalog (Rückseite oder Hintergrund)
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CardBackDef {
    pub id: String,
    #[serde(default)]
    pub kind: ItemKind,
    pub name: String,
    /// Bild-URL: eingebaut (`/cardbacks/…`) oder hochgeladen (`/live/files/…`)
    pub image: String,
    pub unlock: Unlock,
    /// ausgeblendet → nicht wählbar, Besitz bleibt erhalten
    #[serde(default = "yes")]
    pub active: bool,
    /// Reihenfolge in der Liste
    #[serde(default)]
    pub order: i32,
    /// Nur Hintergründe: Abdunkeln in Prozent (0–90)
    #[serde(default = "half")]
    pub dim: u8,
}

/// Münzregeln (Dev-Panel)
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
pub struct CoinRules {
    /// für jedes gewertete Spiel
    pub per_game: u32,
    /// zusätzlich für einen Sieg
    pub per_win: u32,
    /// Spiele mit weniger Runden zählen nicht (Münzen und Meilensteine)
    pub min_rounds: u32,
    /// Münzen auch für Spiele gegen die KI
    pub bot_games: bool,
    /// höchstens so viele Münzen aus Spielen pro Tag (UTC); 0 = unbegrenzt
    pub daily_cap: u32,
}

impl Default for CoinRules {
    fn default() -> Self {
        Self { per_game: 5, per_win: 10, min_rounds: 3, bot_games: true, daily_cap: 300 }
    }
}

/// Fortschritt bis zum Meilenstein
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, ts_rs::TS)]
pub struct Progress {
    pub current: i64,
    pub target: i64,
}

/// Rückseite aus Sicht eines Spielers
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ts_rs::TS)]
pub struct CardBackView {
    pub id: String,
    pub kind: ItemKind,
    pub name: String,
    pub image: String,
    pub unlock: Unlock,
    pub owned: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub progress: Option<Progress>,
    /// Nur Hintergründe: Abdunkeln in Prozent
    pub dim: u8,
}

/// Gewählter Hintergrund eines Spielers
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ts_rs::TS)]
pub struct EquippedBackground {
    pub id: String,
    pub image: String,
    /// Abdunkeln in Prozent
    pub dim: u8,
}

/// Ein gewertetes Spiel aus Sicht eines Spielers
#[derive(Debug, Clone)]
pub struct GameRecord {
    pub mode: String,
    pub pvp: bool,
    /// `None` = Unentschieden
    pub won: Option<bool>,
}

/// Was ein Spiel eingebracht hat
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Reward {
    pub earned: u32,
    pub coins: i64,
    pub unlocked: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct LedgerEntry {
    pub at: String,
    pub delta: i64,
    pub reason: String,
}

#[derive(Debug, thiserror::Error, PartialEq)]
pub enum CardBackError {
    #[error("Diesen Artikel gibt es nicht")]
    Unknown,
    #[error("Dieser Artikel gehört dir nicht")]
    NotOwned,
    #[error("Diesen Artikel gibt es nicht im Shop")]
    NotForSale,
    #[error("Diesen Artikel hast du schon")]
    AlreadyOwned,
    #[error("Nicht genug Dunkle Materie")]
    TooPoor,
    #[error("{0}")]
    Invalid(String),
    #[error("Datenbankfehler: {0}")]
    Db(#[from] rusqlite::Error),
}

impl CardBackError {
    /// Code fürs Frontend (übersetzt dort)
    pub fn code(&self) -> &'static str {
        match self {
            CardBackError::Unknown => "cardback_unknown",
            CardBackError::NotOwned => "cardback_not_owned",
            CardBackError::NotForSale => "cardback_not_for_sale",
            CardBackError::AlreadyOwned => "cardback_already_owned",
            CardBackError::TooPoor => "cardback_too_poor",
            CardBackError::Invalid(_) => "cardback_invalid",
            CardBackError::Db(_) => "cardback_failed",
        }
    }
}

const SCHEMA: &str = "
CREATE TABLE IF NOT EXISTS meta (key TEXT PRIMARY KEY, value TEXT NOT NULL);
CREATE TABLE IF NOT EXISTS catalog (id TEXT PRIMARY KEY, payload TEXT NOT NULL);
CREATE TABLE IF NOT EXISTS owned (
    user_id INTEGER NOT NULL,
    back_id TEXT NOT NULL,
    source  TEXT NOT NULL,
    at      TEXT NOT NULL DEFAULT (strftime('%Y-%m-%d %H:%M:%S', 'now')),
    PRIMARY KEY (user_id, back_id)
);
CREATE TABLE IF NOT EXISTS selected (user_id INTEGER PRIMARY KEY, back_id TEXT NOT NULL);
CREATE TABLE IF NOT EXISTS equipped (user_id INTEGER NOT NULL, kind TEXT NOT NULL, item_id TEXT NOT NULL, PRIMARY KEY (user_id, kind));
CREATE TABLE IF NOT EXISTS emote_slots (user_id INTEGER NOT NULL, slot INTEGER NOT NULL, item_id TEXT NOT NULL, PRIMARY KEY (user_id, slot));
CREATE TABLE IF NOT EXISTS deck_backs (user_id INTEGER NOT NULL, deck_id INTEGER NOT NULL, back_id TEXT NOT NULL, PRIMARY KEY (user_id, deck_id));
CREATE TABLE IF NOT EXISTS wallet (user_id INTEGER PRIMARY KEY, coins INTEGER NOT NULL);
CREATE TABLE IF NOT EXISTS ledger (
    id      INTEGER PRIMARY KEY AUTOINCREMENT,
    user_id INTEGER NOT NULL,
    delta   INTEGER NOT NULL,
    reason  TEXT NOT NULL,
    at      TEXT NOT NULL DEFAULT (strftime('%Y-%m-%d %H:%M:%S', 'now'))
);
CREATE INDEX IF NOT EXISTS ledger_user ON ledger (user_id, at);
CREATE TABLE IF NOT EXISTS stats (user_id INTEGER NOT NULL, key TEXT NOT NULL, value INTEGER NOT NULL, PRIMARY KEY (user_id, key));
";

/// Emote-Plätze im Spiel: Standard und Obergrenze (Dev-Panel)
pub const DEFAULT_EMOTE_SLOTS: u32 = 6;
pub const MAX_EMOTE_SLOTS: u32 = 24;

/// Grund im Münzbuch für Spiel-Münzen (zählt fürs Tageslimit)
const REASON_GAME: &str = "game";

/// Eingebauter Katalog (Bilder in `frontend/public/cardbacks`), beim ersten Start übernommen
pub fn builtin_catalog() -> Vec<CardBackDef> {
    let m = |metric, mode: Option<&str>, count| Unlock::Milestone { metric, mode: mode.map(str::to_string), pvp_only: false, count };
    let defs = [
        ("standard", "Erstausgabe", Unlock::Default),
        ("classic", "Sternenblatt", m(Metric::Wins, None, 10)),
        ("jupiter", "Gasriese", m(Metric::Games, None, 25)),
        ("nebula_corsairs", "Nebelkorsar", m(Metric::Wins, Some("chaos"), 10)),
        ("pirate_adventure", "Käpt'n pr0", m(Metric::Games, Some("chaos"), 25)),
        ("circuit_orange", "Root-Zugriff", Unlock::Shop { price: 300 }),
        ("keyhole_silver", "Hintertür", Unlock::Shop { price: 500 }),
        ("keyhole_dark", "Darknet", Unlock::Shop { price: 500 }),
        ("black_hole", "Ereignishorizont", m(Metric::TopRank, None, 1)),
    ];
    defs.into_iter()
        .enumerate()
        .map(|(i, (id, name, unlock))| CardBackDef {
            id: id.into(),
            kind: ItemKind::CardBack,
            name: name.into(),
            image: format!("/cardbacks/{id}.webp"),
            unlock,
            active: true,
            order: i as i32 * 10,
            dim: half(),
        })
        .collect()
}

/// Frühere Namen der eingebauten Rückseiten (id, alt) – beim Start auf die neuen Namen umgestellt,
/// solange niemand den Namen im Dev-Panel geändert hat
const RENAMED: &[(&str, &str)] = &[
    ("standard", "pr0game TCG"),
    ("classic", "Sternenfächer"),
    ("jupiter", "Jupiter"),
    ("nebula_corsairs", "Nebula Corsairs"),
    ("pirate_adventure", "Adventure"),
    ("circuit_orange", "Leiterbahn"),
    ("keyhole_silver", "Schlüsselloch (Silber)"),
    ("keyhole_dark", "Schlüsselloch (Dunkel)"),
    ("black_hole", "Schwarzes Loch"),
];

/// Zähler-Schlüssel in `stats`
fn stat_key(metric: Metric, mode: Option<&str>, pvp_only: bool) -> String {
    let base = match metric {
        Metric::Games if pvp_only => "pvp_games",
        Metric::Wins if pvp_only => "pvp_wins",
        Metric::Games => "games",
        Metric::Wins => "wins",
        Metric::WinStreak if pvp_only => "best_pvp_streak",
        Metric::WinStreak => "best_streak",
        Metric::TopRank => return "top_rank".into(),
    };
    match mode {
        Some(m) => format!("{base}:{m}"),
        None => base.into(),
    }
}

/// Prüft eine Katalog-Angabe aus dem Dev-Panel
pub fn validate(def: &CardBackDef) -> Result<(), CardBackError> {
    let bad = |m: &str| Err(CardBackError::Invalid(m.into()));
    if def.id.is_empty()
        || def.id.len() > 40
        || !def.id.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_' || c == '-')
    {
        return bad("ID: 1–40 Zeichen, nur a–z, 0–9, _ und -");
    }
    if def.name.trim().is_empty() || def.name.chars().count() > 40 {
        return bad("Name: 1–40 Zeichen");
    }
    let safe = |s: &str| !s.is_empty() && s.chars().all(|c| c.is_ascii_alphanumeric() || "._-".contains(c)) && !s.contains("..");
    let image_ok = def.image.strip_prefix("/cardbacks/").or_else(|| def.image.strip_prefix("/live/files/")).is_some_and(safe);
    if !image_ok {
        return bad("Bild: /cardbacks/<datei> oder /live/files/<datei>");
    }
    if def.dim > 90 {
        return bad("Abdunkeln: 0–90 %");
    }
    if def.kind == ItemKind::Background && def.unlock == Unlock::Default {
        return bad("Hintergründe können nicht Standard sein – ohne Wahl gilt der Hintergrund aus „Assets“");
    }
    match &def.unlock {
        Unlock::Shop { price } if *price == 0 || *price > 1_000_000 => bad("Preis: 1–1000000"),
        Unlock::Milestone { count, .. } if *count == 0 || *count > 1_000_000 => bad("Anzahl: 1–1000000"),
        Unlock::Milestone { mode: Some(m), .. } if m.is_empty() || m.len() > 40 || !safe(m) => bad("Modus ungültig"),
        _ => Ok(()),
    }
}

pub struct CardBackStore {
    db: Mutex<Connection>,
}

impl CardBackStore {
    pub fn open(path: Option<&Path>) -> rusqlite::Result<Self> {
        let db = match path {
            Some(p) => Connection::open(p)?,
            None => Connection::open_in_memory()?,
        };
        db.execute_batch(SCHEMA)?;
        // eingebauten Katalog nur einmal übernehmen – im Dev-Panel Gelöschtes kommt nicht wieder
        let seeded: bool = db.query_row("SELECT count(*) > 0 FROM meta WHERE key = 'seeded'", [], |r| r.get(0))?;
        if !seeded {
            for def in builtin_catalog() {
                db.execute(
                    "INSERT OR IGNORE INTO catalog (id, payload) VALUES (?1, ?2)",
                    params![def.id, serde_json::to_string(&def).expect("serialisierbar")],
                )?;
            }
            db.execute("INSERT INTO meta (key, value) VALUES ('seeded', '1')", [])?;
        }
        let builtin = builtin_catalog();
        for (id, old) in RENAMED {
            let Some(new) = builtin.iter().find(|d| d.id == *id) else { continue };
            let stored: Option<String> = db.query_row("SELECT payload FROM catalog WHERE id = ?1", [id], |r| r.get(0)).optional()?;
            let Some(mut def) = stored.and_then(|p| serde_json::from_str::<CardBackDef>(&p).ok()) else { continue };
            if def.name == *old {
                def.name = new.name.clone();
                db.execute(
                    "UPDATE catalog SET payload = ?2 WHERE id = ?1",
                    params![id, serde_json::to_string(&def).expect("serialisierbar")],
                )?;
            }
        }
        Ok(Self { db: Mutex::new(db) })
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, Connection> {
        self.db.lock().expect("Kartenrückseiten-DB vergiftet")
    }

    // ==================== Katalog ====================

    /// Ganzer Katalog, sortiert
    pub fn catalog(&self) -> Vec<CardBackDef> {
        Self::catalog_in(&self.lock())
    }

    fn catalog_in(db: &Connection) -> Vec<CardBackDef> {
        let read = || -> rusqlite::Result<Vec<(String, String)>> {
            let mut stmt = db.prepare("SELECT id, payload FROM catalog")?;
            let rows = stmt.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?;
            rows.collect()
        };
        let mut out: Vec<CardBackDef> = read()
            .unwrap_or_else(|e| {
                tracing::warn!("Katalog nicht lesbar: {e}");
                Vec::new()
            })
            .into_iter()
            .filter_map(|(id, p)| serde_json::from_str(&p).map_err(|e| tracing::warn!("Rückseite {id} nicht lesbar: {e}")).ok())
            .collect();
        out.sort_by(|a, b| a.order.cmp(&b.order).then(a.id.cmp(&b.id)));
        out
    }

    /// Anlegen oder ersetzen. Es muss immer eine aktive Standard-Rückseite geben.
    pub fn upsert(&self, def: &CardBackDef) -> Result<(), CardBackError> {
        validate(def)?;
        let db = self.lock();
        let mut next: Vec<CardBackDef> = Self::catalog_in(&db).into_iter().filter(|d| d.id != def.id).collect();
        next.push(def.clone());
        if !next.iter().any(Self::is_default_back) {
            return Err(CardBackError::Invalid("Es muss eine aktive Standard-Rückseite geben".into()));
        }
        db.execute(
            "INSERT INTO catalog (id, payload) VALUES (?1, ?2) ON CONFLICT(id) DO UPDATE SET payload = excluded.payload",
            params![def.id, serde_json::to_string(def).expect("serialisierbar")],
        )?;
        Ok(())
    }

    /// Löschen (Besitz bleibt in der DB, zählt aber nicht mehr). `false` = gab es nicht.
    pub fn delete(&self, id: &str) -> Result<bool, CardBackError> {
        let db = self.lock();
        let rest: Vec<CardBackDef> = Self::catalog_in(&db).into_iter().filter(|d| d.id != id).collect();
        if !rest.iter().any(Self::is_default_back) {
            return Err(CardBackError::Invalid("Die letzte Standard-Rückseite kann nicht gelöscht werden".into()));
        }
        Ok(db.execute("DELETE FROM catalog WHERE id = ?1", [id])? > 0)
    }

    fn is_default_back(d: &CardBackDef) -> bool {
        d.kind == ItemKind::CardBack && d.active && d.unlock == Unlock::Default
    }

    /// Aktive Rückseite mit dieser ID
    fn find_back(catalog: &[CardBackDef], id: &str) -> Option<CardBackDef> {
        catalog.iter().find(|d| d.id == id && d.active && d.kind == ItemKind::CardBack).cloned()
    }

    /// Wie viele Emotes ein Spieler im Spiel zur Auswahl hat (Dev-Panel)
    pub fn emote_slot_count(&self) -> u32 {
        self.lock()
            .query_row("SELECT value FROM meta WHERE key = 'emote_slots'", [], |r| r.get::<_, String>(0))
            .optional()
            .ok()
            .flatten()
            .and_then(|v| v.parse().ok())
            .unwrap_or(DEFAULT_EMOTE_SLOTS)
    }

    pub fn set_emote_slot_count(&self, count: u32) -> Result<(), CardBackError> {
        if !(1..=MAX_EMOTE_SLOTS).contains(&count) {
            return Err(CardBackError::Invalid(format!("Emote-Plätze: 1–{MAX_EMOTE_SLOTS}")));
        }
        self.lock().execute(
            "INSERT INTO meta (key, value) VALUES ('emote_slots', ?1) ON CONFLICT(key) DO UPDATE SET value = excluded.value",
            [count.to_string()],
        )?;
        Ok(())
    }

    /// Emotes in der Auswahl im Spiel (Reihenfolge = Plätze). Nur aktive, besessene; zu viele werden gekürzt.
    /// Nichts gewählt → die ersten besessenen Emotes.
    pub fn emote_slots(&self, user_id: i64) -> Vec<String> {
        let max = self.emote_slot_count() as usize;
        let db = self.lock();
        let owned = Self::owned_in(&db, user_id);
        let usable: Vec<CardBackDef> =
            Self::catalog_in(&db).into_iter().filter(|d| d.kind == ItemKind::Emote && d.active && Self::has(d, &owned)).collect();
        let read = || -> rusqlite::Result<Vec<String>> {
            let mut stmt = db.prepare("SELECT item_id FROM emote_slots WHERE user_id = ?1 ORDER BY slot")?;
            let rows = stmt.query_map([user_id], |r| r.get(0))?;
            rows.collect()
        };
        let stored = read().unwrap_or_default();
        let chosen: Vec<String> = if stored.is_empty() {
            usable.iter().map(|d| d.id.clone()).collect()
        } else {
            stored.into_iter().filter(|id| usable.iter().any(|d| &d.id == id)).collect()
        };
        chosen.into_iter().take(max).collect()
    }

    /// Emote-Plätze setzen (Profil): nur eigene, aktive Emotes, keine doppelten, höchstens so viele wie Plätze
    pub fn set_emote_slots(&self, user_id: i64, ids: &[String]) -> Result<(), CardBackError> {
        let max = self.emote_slot_count() as usize;
        if ids.len() > max {
            return Err(CardBackError::Invalid(format!("Höchstens {max} Emotes")));
        }
        let mut db = self.lock();
        let owned = Self::owned_in(&db, user_id);
        let catalog = Self::catalog_in(&db);
        for (i, id) in ids.iter().enumerate() {
            if ids[..i].contains(id) {
                return Err(CardBackError::Invalid("Emote doppelt".into()));
            }
            let def = catalog.iter().find(|d| &d.id == id && d.active && d.kind == ItemKind::Emote).ok_or(CardBackError::Unknown)?;
            if !Self::has(def, &owned) {
                return Err(CardBackError::NotOwned);
            }
        }
        let tx = db.transaction()?;
        tx.execute("DELETE FROM emote_slots WHERE user_id = ?1", [user_id])?;
        for (slot, id) in ids.iter().enumerate() {
            tx.execute("INSERT INTO emote_slots (user_id, slot, item_id) VALUES (?1, ?2, ?3)", params![user_id, slot as i64, id])?;
        }
        tx.commit()?;
        Ok(())
    }

    pub fn coin_rules(&self) -> CoinRules {
        self.lock()
            .query_row("SELECT value FROM meta WHERE key = 'coin_rules'", [], |r| r.get::<_, String>(0))
            .optional()
            .ok()
            .flatten()
            .and_then(|v| serde_json::from_str(&v).ok())
            .unwrap_or_default()
    }

    pub fn set_coin_rules(&self, rules: CoinRules) -> rusqlite::Result<()> {
        self.lock().execute(
            "INSERT INTO meta (key, value) VALUES ('coin_rules', ?1) ON CONFLICT(key) DO UPDATE SET value = excluded.value",
            [serde_json::to_string(&rules).expect("serialisierbar")],
        )?;
        Ok(())
    }

    // ==================== Spieler ====================

    pub fn coins(&self, user_id: i64) -> i64 {
        Self::coins_in(&self.lock(), user_id)
    }

    /// Münzstand aller Spieler mit Konto (eine Abfrage, für Listen)
    pub fn all_coins(&self) -> rusqlite::Result<std::collections::HashMap<i64, i64>> {
        let db = self.lock();
        let mut stmt = db.prepare("SELECT user_id, coins FROM wallet")?;
        let rows = stmt.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?;
        rows.collect()
    }

    fn coins_in(db: &Connection, user_id: i64) -> i64 {
        db.query_row("SELECT coins FROM wallet WHERE user_id = ?1", [user_id], |r| r.get(0)).optional().ok().flatten().unwrap_or(0)
    }

    /// Münzen gutschreiben/abziehen (nie unter 0); gibt den neuen Stand zurück
    fn add_coins_in(db: &Connection, user_id: i64, delta: i64, reason: &str) -> rusqlite::Result<i64> {
        let now = Self::coins_in(db, user_id);
        let next = (now + delta).max(0);
        db.execute(
            "INSERT INTO wallet (user_id, coins) VALUES (?1, ?2) ON CONFLICT(user_id) DO UPDATE SET coins = excluded.coins",
            params![user_id, next],
        )?;
        if next != now {
            db.execute("INSERT INTO ledger (user_id, delta, reason) VALUES (?1, ?2, ?3)", params![user_id, next - now, reason])?;
        }
        Ok(next)
    }

    /// Spieler gelöscht (DSGVO): Besitz, Wahl je Deck, Hintergrund, Emotes, Dunkle Materie samt Buchungen, Zähler
    pub fn delete_user(&self, user_id: i64) -> rusqlite::Result<()> {
        let mut db = self.lock();
        let tx = db.transaction()?;
        for table in ["owned", "selected", "equipped", "emote_slots", "deck_backs", "wallet", "ledger", "stats"] {
            tx.execute(&format!("DELETE FROM {table} WHERE user_id = ?1"), [user_id])?;
        }
        tx.commit()
    }

    /// Dunkle Materie für etwas außerhalb des Katalogs ausgeben (z.B. Booster); gibt den neuen Stand zurück
    pub fn spend(&self, user_id: i64, amount: i64, reason: &str) -> Result<i64, CardBackError> {
        let db = self.lock();
        if Self::coins_in(&db, user_id) < amount {
            return Err(CardBackError::TooPoor);
        }
        Ok(Self::add_coins_in(&db, user_id, -amount, reason)?)
    }

    /// Münzen von Hand (Dev-Panel)
    pub fn add_coins(&self, user_id: i64, delta: i64, reason: &str) -> rusqlite::Result<i64> {
        Self::add_coins_in(&self.lock(), user_id, delta, reason)
    }

    pub fn ledger(&self, user_id: i64, limit: usize) -> rusqlite::Result<Vec<LedgerEntry>> {
        let db = self.lock();
        let mut stmt = db.prepare("SELECT at, delta, reason FROM ledger WHERE user_id = ?1 ORDER BY id DESC LIMIT ?2")?;
        let rows =
            stmt.query_map(params![user_id, limit as i64], |r| Ok(LedgerEntry { at: r.get(0)?, delta: r.get(1)?, reason: r.get(2)? }))?;
        rows.collect()
    }

    fn owned_in(db: &Connection, user_id: i64) -> HashSet<String> {
        let read = || -> rusqlite::Result<HashSet<String>> {
            let mut stmt = db.prepare("SELECT back_id FROM owned WHERE user_id = ?1")?;
            let rows = stmt.query_map([user_id], |r| r.get(0))?;
            rows.collect()
        };
        read().unwrap_or_else(|e| {
            tracing::warn!("Rückseiten von {user_id} nicht lesbar: {e}");
            HashSet::new()
        })
    }

    /// Ausdrücklich besessene IDs (ohne Standard-Rückseiten)
    pub fn owned(&self, user_id: i64) -> HashSet<String> {
        Self::owned_in(&self.lock(), user_id)
    }

    fn has(def: &CardBackDef, owned: &HashSet<String>) -> bool {
        def.unlock == Unlock::Default || owned.contains(&def.id)
    }

    /// Gewählte Rückseite: gespeicherte, wenn noch aktiv und im Besitz – sonst die erste Standard-Rückseite
    fn selected_in(db: &Connection, catalog: &[CardBackDef], user_id: i64) -> Option<CardBackDef> {
        let owned = Self::owned_in(db, user_id);
        let stored: Option<String> =
            db.query_row("SELECT back_id FROM selected WHERE user_id = ?1", [user_id], |r| r.get(0)).optional().ok().flatten();
        stored
            .and_then(|id| Self::find_back(catalog, &id).filter(|d| Self::has(d, &owned)))
            .or_else(|| catalog.iter().find(|d| Self::is_default_back(d)).cloned())
    }

    pub fn selected(&self, user_id: i64) -> Option<CardBackDef> {
        let db = self.lock();
        let catalog = Self::catalog_in(&db);
        Self::selected_in(&db, &catalog, user_id)
    }

    /// Bild der gewählten Rückseite (für Gegner und Zuschauer)
    pub fn selected_image(&self, user_id: i64) -> Option<String> {
        self.selected(user_id).map(|d| d.image)
    }

    pub fn select(&self, user_id: i64, id: &str) -> Result<(), CardBackError> {
        let db = self.lock();
        let def = Self::find_back(&Self::catalog_in(&db), id).ok_or(CardBackError::Unknown)?;
        if !Self::has(&def, &Self::owned_in(&db, user_id)) {
            return Err(CardBackError::NotOwned);
        }
        db.execute(
            "INSERT INTO selected (user_id, back_id) VALUES (?1, ?2) ON CONFLICT(user_id) DO UPDATE SET back_id = excluded.back_id",
            params![user_id, id],
        )?;
        Ok(())
    }

    /// Ausdrücklich gewählte Rückseiten je Deck (Deck-ID → Rückseiten-ID)
    pub fn deck_backs(&self, user_id: i64) -> BTreeMap<i64, String> {
        let db = self.lock();
        let read = || -> rusqlite::Result<BTreeMap<i64, String>> {
            let mut stmt = db.prepare("SELECT deck_id, back_id FROM deck_backs WHERE user_id = ?1")?;
            let rows = stmt.query_map([user_id], |r| Ok((r.get(0)?, r.get(1)?)))?;
            rows.collect()
        };
        read().unwrap_or_default()
    }

    /// Rückseite für ein Deck wählen; `None` = keine eigene Wahl (dann gilt die Standard-Wahl).
    /// Dass das Deck dem User gehört, prüft der Aufrufer.
    pub fn set_deck_back(&self, user_id: i64, deck_id: i64, id: Option<&str>) -> Result<(), CardBackError> {
        let db = self.lock();
        let Some(id) = id else {
            db.execute("DELETE FROM deck_backs WHERE user_id = ?1 AND deck_id = ?2", params![user_id, deck_id])?;
            return Ok(());
        };
        let def = Self::find_back(&Self::catalog_in(&db), id).ok_or(CardBackError::Unknown)?;
        if !Self::has(&def, &Self::owned_in(&db, user_id)) {
            return Err(CardBackError::NotOwned);
        }
        db.execute(
            "INSERT INTO deck_backs (user_id, deck_id, back_id) VALUES (?1, ?2, ?3)
             ON CONFLICT(user_id, deck_id) DO UPDATE SET back_id = excluded.back_id",
            params![user_id, deck_id, id],
        )?;
        Ok(())
    }

    /// Rückseite, mit der ein Deck spielt: eigene Wahl fürs Deck (wenn noch aktiv und im Besitz),
    /// sonst die Standard-Wahl des Kontos
    pub fn for_deck(&self, user_id: i64, deck_id: i64) -> Option<CardBackDef> {
        let db = self.lock();
        let catalog = Self::catalog_in(&db);
        let owned = Self::owned_in(&db, user_id);
        let stored: Option<String> = db
            .query_row("SELECT back_id FROM deck_backs WHERE user_id = ?1 AND deck_id = ?2", params![user_id, deck_id], |r| r.get(0))
            .optional()
            .ok()
            .flatten();
        stored
            .and_then(|id| Self::find_back(&catalog, &id).filter(|d| Self::has(d, &owned)))
            .or_else(|| Self::selected_in(&db, &catalog, user_id))
    }

    /// Emote zum Senden im Spiel: (Bild, Name), wenn aktiv und im Besitz
    pub fn emote(&self, user_id: i64, id: &str) -> Result<(String, String), CardBackError> {
        let db = self.lock();
        let def = Self::catalog_in(&db)
            .into_iter()
            .find(|d| d.id == id && d.active && d.kind == ItemKind::Emote)
            .ok_or(CardBackError::Unknown)?;
        if !Self::has(&def, &Self::owned_in(&db, user_id)) {
            return Err(CardBackError::NotOwned);
        }
        Ok((def.image, def.name))
    }

    /// Gewählter Hintergrund, wenn noch aktiv und im Besitz (`None` = Hintergrund aus „Assets“)
    pub fn background(&self, user_id: i64) -> Option<EquippedBackground> {
        let db = self.lock();
        let stored: Option<String> = db
            .query_row("SELECT item_id FROM equipped WHERE user_id = ?1 AND kind = ?2", params![user_id, ItemKind::Background.key()], |r| {
                r.get(0)
            })
            .optional()
            .ok()
            .flatten();
        let id = stored?;
        let owned = Self::owned_in(&db, user_id);
        Self::catalog_in(&db)
            .into_iter()
            .find(|d| d.id == id && d.active && d.kind == ItemKind::Background && Self::has(d, &owned))
            .map(|d| EquippedBackground { id: d.id, image: d.image, dim: d.dim })
    }

    /// Hintergrund wählen; `None` = keinen eigenen (Hintergrund aus „Assets“)
    pub fn set_background(&self, user_id: i64, id: Option<&str>) -> Result<(), CardBackError> {
        let db = self.lock();
        let kind = ItemKind::Background.key();
        let Some(id) = id else {
            db.execute("DELETE FROM equipped WHERE user_id = ?1 AND kind = ?2", params![user_id, kind])?;
            return Ok(());
        };
        let def = Self::catalog_in(&db)
            .into_iter()
            .find(|d| d.id == id && d.active && d.kind == ItemKind::Background)
            .ok_or(CardBackError::Unknown)?;
        if !Self::has(&def, &Self::owned_in(&db, user_id)) {
            return Err(CardBackError::NotOwned);
        }
        db.execute(
            "INSERT INTO equipped (user_id, kind, item_id) VALUES (?1, ?2, ?3)
             ON CONFLICT(user_id, kind) DO UPDATE SET item_id = excluded.item_id",
            params![user_id, kind, id],
        )?;
        Ok(())
    }

    /// Im Shop kaufen; gibt den neuen Münzstand zurück
    pub fn buy(&self, user_id: i64, id: &str) -> Result<i64, CardBackError> {
        let mut db = self.lock();
        let def = Self::catalog_in(&db).into_iter().find(|d| d.id == id && d.active).ok_or(CardBackError::Unknown)?;
        let Unlock::Shop { price } = def.unlock else { return Err(CardBackError::NotForSale) };
        if Self::owned_in(&db, user_id).contains(id) {
            return Err(CardBackError::AlreadyOwned);
        }
        if Self::coins_in(&db, user_id) < price as i64 {
            return Err(CardBackError::TooPoor);
        }
        let tx = db.transaction()?;
        let left = Self::add_coins_in(&tx, user_id, -(price as i64), &format!("Kauf: {id}"))?;
        tx.execute("INSERT INTO owned (user_id, back_id, source) VALUES (?1, ?2, 'shop')", params![user_id, id])?;
        tx.commit()?;
        Ok(left)
    }

    /// Von Hand vergeben (Dev-Panel). `false` = hatte er schon.
    pub fn grant(&self, user_id: i64, id: &str, source: &str) -> Result<bool, CardBackError> {
        let db = self.lock();
        if !Self::catalog_in(&db).iter().any(|d| d.id == id) {
            return Err(CardBackError::Unknown);
        }
        Ok(db.execute("INSERT OR IGNORE INTO owned (user_id, back_id, source) VALUES (?1, ?2, ?3)", params![user_id, id, source])? > 0)
    }

    /// Wieder wegnehmen (Dev-Panel). `false` = hatte er nicht.
    pub fn revoke(&self, user_id: i64, id: &str) -> rusqlite::Result<bool> {
        Ok(self.lock().execute("DELETE FROM owned WHERE user_id = ?1 AND back_id = ?2", params![user_id, id])? > 0)
    }

    pub fn stats(&self, user_id: i64) -> BTreeMap<String, i64> {
        Self::stats_in(&self.lock(), user_id)
    }

    fn stats_in(db: &Connection, user_id: i64) -> BTreeMap<String, i64> {
        let read = || -> rusqlite::Result<BTreeMap<String, i64>> {
            let mut stmt = db.prepare("SELECT key, value FROM stats WHERE user_id = ?1")?;
            let rows = stmt.query_map([user_id], |r| Ok((r.get(0)?, r.get(1)?)))?;
            rows.collect()
        };
        read().unwrap_or_default()
    }

    fn bump(db: &Connection, user_id: i64, key: &str, by: i64) -> rusqlite::Result<()> {
        db.execute(
            "INSERT INTO stats (user_id, key, value) VALUES (?1, ?2, ?3)
             ON CONFLICT(user_id, key) DO UPDATE SET value = value + excluded.value",
            params![user_id, key, by],
        )?;
        Ok(())
    }

    fn set_stat(db: &Connection, user_id: i64, key: &str, value: i64) -> rusqlite::Result<()> {
        db.execute(
            "INSERT INTO stats (user_id, key, value) VALUES (?1, ?2, ?3)
             ON CONFLICT(user_id, key) DO UPDATE SET value = excluded.value",
            params![user_id, key, value],
        )?;
        Ok(())
    }

    /// Neu erreichte Meilensteine vergeben; gibt deren IDs zurück
    fn evaluate_in(db: &Connection, user_id: i64) -> rusqlite::Result<Vec<String>> {
        let stats = Self::stats_in(db, user_id);
        let owned = Self::owned_in(db, user_id);
        let mut unlocked = Vec::new();
        for def in Self::catalog_in(db) {
            let Unlock::Milestone { metric, mode, pvp_only, count } = &def.unlock else { continue };
            if !def.active || owned.contains(&def.id) {
                continue;
            }
            let have = stats.get(&stat_key(*metric, mode.as_deref(), *pvp_only)).copied().unwrap_or(0);
            if have >= *count as i64 {
                db.execute(
                    "INSERT OR IGNORE INTO owned (user_id, back_id, source) VALUES (?1, ?2, 'milestone')",
                    params![user_id, def.id],
                )?;
                unlocked.push(def.id.clone());
            }
        }
        Ok(unlocked)
    }

    /// Ein gewertetes Spiel eintragen: Zähler, Münzen (wenn `coins`), Meilensteine.
    /// Ob es überhaupt zählt (Runden, Markierung), entscheidet der Aufrufer.
    pub fn record_game(&self, user_id: i64, game: &GameRecord, coins: bool) -> rusqlite::Result<Reward> {
        let rules = self.coin_rules();
        let mut db = self.lock();
        let tx = db.transaction()?;
        let won = game.won == Some(true);
        let mut keys = vec!["games".to_string(), format!("games:{}", game.mode)];
        if game.pvp {
            keys.extend(["pvp_games".to_string(), format!("pvp_games:{}", game.mode)]);
        }
        if won {
            keys.extend(["wins".to_string(), format!("wins:{}", game.mode)]);
            if game.pvp {
                keys.extend(["pvp_wins".to_string(), format!("pvp_wins:{}", game.mode)]);
            }
        }
        for k in &keys {
            Self::bump(&tx, user_id, k, 1)?;
        }
        // Siegesserie gesamt und je Modus; die PvP-Serie zählt nur Spiele gegen Menschen (KI-Spiele lassen sie stehen)
        let prefixes: &[&str] = if game.pvp { &["", "pvp_"] } else { &[""] };
        for prefix in prefixes {
            for suffix in [String::new(), format!(":{}", game.mode)] {
                let streak_key = format!("{prefix}streak{suffix}");
                if won {
                    Self::bump(&tx, user_id, &streak_key, 1)?;
                    let stats = Self::stats_in(&tx, user_id);
                    let streak = stats.get(&streak_key).copied().unwrap_or(0);
                    let best_key = format!("best_{prefix}streak{suffix}");
                    if streak > stats.get(&best_key).copied().unwrap_or(0) {
                        Self::set_stat(&tx, user_id, &best_key, streak)?;
                    }
                } else {
                    Self::set_stat(&tx, user_id, &streak_key, 0)?;
                }
            }
        }

        let mut earned = 0u32;
        if coins {
            let mut amount = rules.per_game + if won { rules.per_win } else { 0 };
            if rules.daily_cap > 0 {
                let today: i64 = tx.query_row(
                    "SELECT coalesce(sum(delta), 0) FROM ledger WHERE user_id = ?1 AND reason = ?2
                       AND at >= strftime('%Y-%m-%d 00:00:00', 'now')",
                    params![user_id, REASON_GAME],
                    |r| r.get(0),
                )?;
                amount = amount.min((rules.daily_cap as i64 - today).max(0) as u32);
            }
            if amount > 0 {
                Self::add_coins_in(&tx, user_id, amount as i64, REASON_GAME)?;
                earned = amount;
            }
        }
        let unlocked = Self::evaluate_in(&tx, user_id)?;
        let coins_now = Self::coins_in(&tx, user_id);
        tx.commit()?;
        Ok(Reward { earned, coins: coins_now, unlocked })
    }

    /// User war (jetzt) Platz 1 der Bestenliste → merken, Meilensteine prüfen; gibt Neues zurück
    pub fn mark_top_rank(&self, user_id: i64) -> rusqlite::Result<Vec<String>> {
        let db = self.lock();
        Self::set_stat(&db, user_id, "top_rank", 1)?;
        Self::evaluate_in(&db, user_id)
    }

    /// Meilensteine neu prüfen (z.B. nach Änderung im Katalog); gibt Neues zurück
    pub fn evaluate(&self, user_id: i64) -> rusqlite::Result<Vec<String>> {
        Self::evaluate_in(&self.lock(), user_id)
    }

    /// Alle Spieler mit Zählern (für das Neuprüfen nach Katalogänderungen)
    pub fn players(&self) -> rusqlite::Result<Vec<i64>> {
        let db = self.lock();
        let mut stmt = db.prepare("SELECT DISTINCT user_id FROM stats")?;
        let rows = stmt.query_map([], |r| r.get(0))?;
        rows.collect()
    }

    /// Alle aktiven Rückseiten aus Sicht des Users
    pub fn views(&self, user_id: i64) -> Vec<CardBackView> {
        let db = self.lock();
        let catalog = Self::catalog_in(&db);
        let owned = Self::owned_in(&db, user_id);
        let stats = Self::stats_in(&db, user_id);
        catalog
            .into_iter()
            .filter(|d| d.active)
            .map(|d| {
                let has = Self::has(&d, &owned);
                let progress = match &d.unlock {
                    Unlock::Milestone { metric, mode, pvp_only, count } if !has => Some(Progress {
                        current: stats.get(&stat_key(*metric, mode.as_deref(), *pvp_only)).copied().unwrap_or(0).min(*count as i64),
                        target: *count as i64,
                    }),
                    _ => None,
                };
                CardBackView { id: d.id, kind: d.kind, name: d.name, image: d.image, unlock: d.unlock, owned: has, progress, dim: d.dim }
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn game(mode: &str, pvp: bool, won: Option<bool>) -> GameRecord {
        GameRecord { mode: mode.into(), pvp, won }
    }

    #[test]
    fn builtin_catalog_is_valid_and_has_a_default() {
        let cat = builtin_catalog();
        for d in &cat {
            validate(d).unwrap_or_else(|e| panic!("{}: {e}", d.id));
        }
        assert_eq!(cat.iter().filter(|d| d.unlock == Unlock::Default).count(), 1);
        let s = CardBackStore::open(None).unwrap();
        assert_eq!(s.catalog().len(), cat.len());
        assert_eq!(s.selected(1).unwrap().id, "standard");
    }

    #[test]
    fn seed_only_once() {
        let path = std::env::temp_dir().join(format!("pr0arena-cardbacks-test-{}.sqlite", std::process::id()));
        let _ = std::fs::remove_file(&path);
        {
            let s = CardBackStore::open(Some(&path)).unwrap();
            assert!(s.delete("jupiter").unwrap());
            s.add_coins(1, 50, "test").unwrap();
        }
        let s = CardBackStore::open(Some(&path)).unwrap();
        assert!(!s.catalog().iter().any(|d| d.id == "jupiter"), "Gelöschtes kommt nicht wieder");
        assert_eq!(s.coins(1), 50, "nach Neustart noch da");
        drop(s);
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn buy_and_select() {
        let s = CardBackStore::open(None).unwrap();
        assert_eq!(s.buy(1, "circuit_orange"), Err(CardBackError::TooPoor));
        assert_eq!(s.select(1, "circuit_orange"), Err(CardBackError::NotOwned));
        assert_eq!(s.buy(1, "jupiter"), Err(CardBackError::NotForSale));
        assert_eq!(s.buy(1, "nope"), Err(CardBackError::Unknown));
        s.add_coins(1, 350, "test").unwrap();
        assert_eq!(s.buy(1, "circuit_orange"), Ok(50));
        assert_eq!(s.buy(1, "circuit_orange"), Err(CardBackError::AlreadyOwned));
        s.select(1, "circuit_orange").unwrap();
        assert_eq!(s.selected_image(1).as_deref(), Some("/cardbacks/circuit_orange.webp"));
        assert_eq!(s.selected(2).unwrap().id, "standard", "andere User unberührt");
        // weggenommen → zurück auf Standard
        assert!(s.revoke(1, "circuit_orange").unwrap());
        assert_eq!(s.selected(1).unwrap().id, "standard");
        assert_eq!(s.ledger(1, 10).unwrap().len(), 2, "Gutschrift + Kauf");
    }

    #[test]
    fn card_back_per_deck_with_fallback() {
        let s = CardBackStore::open(None).unwrap();
        s.add_coins(1, 1000, "t").unwrap();
        s.buy(1, "circuit_orange").unwrap();
        s.buy(1, "keyhole_dark").unwrap();
        assert_eq!(s.set_deck_back(1, 10, Some("jupiter")), Err(CardBackError::NotOwned));
        s.set_deck_back(1, 10, Some("circuit_orange")).unwrap();
        s.set_deck_back(1, 11, Some("keyhole_dark")).unwrap();
        assert_eq!(s.for_deck(1, 10).unwrap().id, "circuit_orange");
        assert_eq!(s.for_deck(1, 11).unwrap().id, "keyhole_dark");
        assert_eq!(s.for_deck(1, 12).unwrap().id, "standard", "ohne Wahl: Standard");
        s.select(1, "keyhole_dark").unwrap();
        assert_eq!(s.for_deck(1, 12).unwrap().id, "keyhole_dark", "ohne Wahl: frühere Konto-Wahl");
        s.set_deck_back(1, 10, None).unwrap();
        assert_eq!(s.deck_backs(1).into_iter().collect::<Vec<_>>(), vec![(11, "keyhole_dark".to_string())]);
        // weggenommen → zählt nicht mehr
        s.revoke(1, "keyhole_dark").unwrap();
        assert_eq!(s.for_deck(1, 11).unwrap().id, "standard");
    }

    #[test]
    fn old_builtin_names_are_renamed_unless_changed() {
        let path = std::env::temp_dir().join(format!("pr0arena-cardbacks-rename-{}.sqlite", std::process::id()));
        let _ = std::fs::remove_file(&path);
        {
            let s = CardBackStore::open(Some(&path)).unwrap();
            for (id, old) in RENAMED {
                let mut d = s.catalog().into_iter().find(|d| d.id == *id).unwrap();
                d.name = if *id == "jupiter" { "Mein Jupiter".into() } else { (*old).into() };
                s.upsert(&d).unwrap();
            }
        }
        let s = CardBackStore::open(Some(&path)).unwrap();
        let name = |id: &str| s.catalog().into_iter().find(|d| d.id == id).unwrap().name;
        assert_eq!(name("black_hole"), "Ereignishorizont");
        assert_eq!(name("standard"), "Erstausgabe");
        assert_eq!(name("jupiter"), "Mein Jupiter", "im Dev-Panel geänderte Namen bleiben");
        drop(s);
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn lowered_milestone_unlocks_on_reevaluation() {
        let s = CardBackStore::open(None).unwrap();
        for _ in 0..12 {
            s.record_game(1, &game("classic", false, None), false).unwrap();
        }
        assert_eq!(s.players().unwrap(), vec![1]);
        let mut jupiter = s.catalog().into_iter().find(|d| d.id == "jupiter").unwrap();
        jupiter.unlock = Unlock::Milestone { metric: Metric::Games, mode: None, pvp_only: false, count: 10 };
        s.upsert(&jupiter).unwrap();
        assert_eq!(s.evaluate(1).unwrap(), vec!["jupiter".to_string()]);
        assert!(s.evaluate(1).unwrap().is_empty());
    }

    #[test]
    fn coins_never_negative() {
        let s = CardBackStore::open(None).unwrap();
        s.add_coins(1, 10, "test").unwrap();
        assert_eq!(s.add_coins(1, -50, "test").unwrap(), 0);
    }

    #[test]
    fn games_give_coins_until_daily_cap() {
        let s = CardBackStore::open(None).unwrap();
        s.set_coin_rules(CoinRules { per_game: 5, per_win: 10, min_rounds: 3, bot_games: true, daily_cap: 40 }).unwrap();
        let r = s.record_game(1, &game("classic", true, Some(true)), true).unwrap();
        assert_eq!((r.earned, r.coins), (15, 15));
        let r = s.record_game(1, &game("classic", true, Some(false)), true).unwrap();
        assert_eq!((r.earned, r.coins), (5, 20));
        s.record_game(1, &game("classic", true, Some(true)), true).unwrap();
        let r = s.record_game(1, &game("classic", true, Some(true)), true).unwrap();
        assert_eq!((r.earned, r.coins), (5, 40), "Tageslimit");
        let r = s.record_game(1, &game("classic", true, Some(true)), false).unwrap();
        assert_eq!(r.earned, 0, "ohne Dunkle Materie (z.B. KI-Spiel, wenn aus)");
        assert_eq!(s.stats(1)["games"], 5);
    }

    #[test]
    fn milestones_unlock_with_progress() {
        let s = CardBackStore::open(None).unwrap();
        let jupiter = |s: &CardBackStore| s.views(1).into_iter().find(|v| v.id == "jupiter").unwrap();
        for i in 0..24 {
            let r = s.record_game(1, &game(if i % 2 == 0 { "classic" } else { "chaos" }, false, None), false).unwrap();
            assert!(r.unlocked.is_empty());
        }
        assert_eq!(jupiter(&s).progress, Some(Progress { current: 24, target: 25 }));
        let r = s.record_game(1, &game("classic", false, Some(false)), false).unwrap();
        assert_eq!(r.unlocked, vec!["jupiter".to_string()]);
        let j = jupiter(&s);
        assert!(j.owned && j.progress.is_none());
        // Modus-Meilenstein zählt nur diesen Modus
        let nebula = s.views(1).into_iter().find(|v| v.id == "nebula_corsairs").unwrap();
        assert_eq!(nebula.progress, Some(Progress { current: 0, target: 10 }));
    }

    fn background(id: &str, unlock: Unlock) -> CardBackDef {
        CardBackDef {
            id: id.into(),
            kind: ItemKind::Background,
            name: id.into(),
            image: format!("/live/files/{id}.webp"),
            unlock,
            active: true,
            order: 0,
            dim: 30,
        }
    }

    #[test]
    fn backgrounds_are_bought_and_equipped_separately() {
        let s = CardBackStore::open(None).unwrap();
        assert!(s.upsert(&background("nebel", Unlock::Default)).is_err(), "Hintergrund kann nicht Standard sein");
        s.upsert(&background("nebel", Unlock::Shop { price: 100 })).unwrap();
        // alte Katalogeinträge ohne `kind` sind Rückseiten
        let old: CardBackDef =
            serde_json::from_str(r#"{"id":"a","name":"A","image":"/cardbacks/a.webp","unlock":{"kind":"default"}}"#).unwrap();
        assert_eq!((old.kind, old.dim), (ItemKind::CardBack, 50));

        assert_eq!(s.set_background(1, Some("nebel")), Err(CardBackError::NotOwned));
        s.add_coins(1, 100, "test").unwrap();
        assert_eq!(s.buy(1, "nebel").unwrap(), 0);
        s.set_background(1, Some("nebel")).unwrap();
        assert_eq!(s.background(1), Some(EquippedBackground { id: "nebel".into(), image: "/live/files/nebel.webp".into(), dim: 30 }));
        // Hintergrund ist keine Rückseite
        assert_eq!(s.set_deck_back(1, 7, Some("nebel")), Err(CardBackError::Unknown));
        assert_eq!(s.select(1, "nebel"), Err(CardBackError::Unknown));
        assert_eq!(s.set_background(1, Some("standard")), Err(CardBackError::Unknown), "Rückseite ist kein Hintergrund");
        // ausgeblendet → nicht mehr gewählt, Besitz bleibt
        s.upsert(&CardBackDef { active: false, ..background("nebel", Unlock::Shop { price: 100 }) }).unwrap();
        assert_eq!(s.background(1), None);
        assert!(s.owned(1).contains("nebel"));
        s.set_background(1, None).unwrap();
        // die letzte Standard-Rückseite bleibt Pflicht, Hintergründe zählen nicht
        assert!(s.delete("nebel").unwrap());
        assert!(s.delete("standard").is_err());
    }

    #[test]
    fn emote_slots_order_limit_and_fallback() {
        let s = CardBackStore::open(None).unwrap();
        let emote = |id: &str| CardBackDef { kind: ItemKind::Emote, ..background(id, Unlock::Default) };
        for id in ["a", "b", "c"] {
            s.upsert(&emote(id)).unwrap();
        }
        s.upsert(&CardBackDef { kind: ItemKind::Emote, ..background("teuer", Unlock::Shop { price: 99 }) }).unwrap();
        // nichts gewählt → die ersten besessenen
        assert_eq!(s.emote_slots(1), vec!["a", "b", "c"]);
        s.set_emote_slots(1, &["c".into(), "a".into()]).unwrap();
        assert_eq!(s.emote_slots(1), vec!["c", "a"], "Reihenfolge bleibt");
        assert_eq!(s.set_emote_slots(1, &["teuer".into()]), Err(CardBackError::NotOwned));
        assert!(s.set_emote_slots(1, &["a".into(), "a".into()]).is_err(), "doppelt");
        assert_eq!(s.set_emote_slots(1, &["standard".into()]), Err(CardBackError::Unknown), "Rückseite ist kein Emote");
        // Plätze verkleinern → gekürzt; zu viele setzen → abgelehnt
        s.set_emote_slot_count(1).unwrap();
        assert_eq!(s.emote_slots(1), vec!["c"]);
        assert!(s.set_emote_slots(1, &["a".into(), "b".into()]).is_err());
        assert!(s.set_emote_slot_count(0).is_err());
        assert!(s.set_emote_slot_count(MAX_EMOTE_SLOTS + 1).is_err());
    }

    #[test]
    fn emotes_standard_and_bought() {
        let s = CardBackStore::open(None).unwrap();
        let emote = |id: &str, unlock| CardBackDef { kind: ItemKind::Emote, ..background(id, unlock) };
        s.upsert(&emote("gg", Unlock::Default)).unwrap();
        s.upsert(&emote("lol", Unlock::Shop { price: 50 })).unwrap();
        assert_eq!(s.emote(1, "gg"), Ok(("/live/files/gg.webp".into(), "gg".into())), "Standard hat jeder");
        assert_eq!(s.emote(1, "lol"), Err(CardBackError::NotOwned));
        s.add_coins(1, 50, "test").unwrap();
        s.buy(1, "lol").unwrap();
        assert!(s.emote(1, "lol").is_ok());
        assert_eq!(s.emote(1, "standard"), Err(CardBackError::Unknown), "Rückseite ist kein Emote");
        // Standard-Emotes zählen nicht als Standard-Rückseite
        assert!(s.delete("standard").is_err());
    }

    #[test]
    fn win_streak_and_top_rank() {
        let s = CardBackStore::open(None).unwrap();
        s.upsert(&CardBackDef {
            id: "streak3".into(),
            kind: ItemKind::CardBack,
            name: "Serie".into(),
            image: "/live/files/x.webp".into(),
            unlock: Unlock::Milestone { metric: Metric::WinStreak, mode: None, pvp_only: false, count: 3 },
            active: true,
            order: 0,
            dim: 50,
        })
        .unwrap();
        for won in [true, true, false, true, true] {
            assert!(s.record_game(1, &game("classic", true, Some(won)), false).unwrap().unlocked.is_empty());
        }
        assert_eq!(s.record_game(1, &game("classic", true, Some(true)), false).unwrap().unlocked, vec!["streak3".to_string()]);
        assert_eq!(s.mark_top_rank(1).unwrap(), vec!["black_hole".to_string()]);
        assert!(s.mark_top_rank(1).unwrap().is_empty(), "nur einmal");
    }

    #[test]
    fn pvp_win_streak_counts_only_games_against_humans() {
        let s = CardBackStore::open(None).unwrap();
        s.upsert(&CardBackDef {
            id: "pvp3".into(),
            kind: ItemKind::CardBack,
            name: "PvP-Serie".into(),
            image: "/live/files/x.webp".into(),
            unlock: Unlock::Milestone { metric: Metric::WinStreak, mode: None, pvp_only: true, count: 3 },
            active: true,
            order: 0,
            dim: 50,
        })
        .unwrap();
        // KI-Siege zählen nicht, eine KI-Niederlage bricht die PvP-Serie nicht – eine PvP-Niederlage schon
        for (pvp, won) in [(true, true), (false, true), (false, true), (true, false), (true, true), (true, true), (false, false)] {
            assert!(s.record_game(1, &game("classic", pvp, Some(won)), false).unwrap().unlocked.is_empty(), "{pvp} {won}");
        }
        assert_eq!(s.record_game(1, &game("classic", true, Some(true)), false).unwrap().unlocked, vec!["pvp3".to_string()]);
        assert_eq!(s.stats(1)["best_pvp_streak"], 3);
    }

    #[test]
    fn catalog_rules() {
        let s = CardBackStore::open(None).unwrap();
        let mut std = s.catalog().into_iter().find(|d| d.id == "standard").unwrap();
        std.unlock = Unlock::Shop { price: 10 };
        assert!(matches!(s.upsert(&std), Err(CardBackError::Invalid(_))), "braucht eine Standard-Rückseite");
        assert!(s.delete("standard").is_err());
        let mut bad = std.clone();
        bad.image = "https://evil.example/x.png".into();
        assert!(validate(&bad).is_err());
        bad.image = "/cardbacks/../secret".into();
        assert!(validate(&bad).is_err());
        bad.image = "/cardbacks/ok.webp".into();
        bad.id = "Mit Leerzeichen".into();
        assert!(validate(&bad).is_err());
        // ausgeblendet → nicht wählbar
        s.add_coins(1, 1000, "t").unwrap();
        s.buy(1, "keyhole_dark").unwrap();
        let mut kd = s.catalog().into_iter().find(|d| d.id == "keyhole_dark").unwrap();
        kd.active = false;
        s.upsert(&kd).unwrap();
        assert_eq!(s.select(1, "keyhole_dark"), Err(CardBackError::Unknown));
        assert!(!s.views(1).iter().any(|v| v.id == "keyhole_dark"));
    }
}
