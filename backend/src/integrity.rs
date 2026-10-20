//! Fairness: Hinweise auf Mehrfach-Accounts sammeln, Verdachtsfälle markieren, Konten markieren.
//! Nichts wird automatisch bestraft – Admins prüfen im Dev-Panel („Integrität“) und markieren
//! Konten von Hand. Markierte Konten sehen als Zuschauer keine Handkarten, stehen nicht in der
//! Bestenliste und bekommen keine Dunkle Materie und keine Meilensteine. Wer gegen ein markiertes
//! Konto spielt, bekommt alles normal – bei Mehrfach-Accounts werden beide Konten markiert.
//!
//! Datenschutz: IP-Adressen und Geräte-IDs werden nur als HMAC gespeichert (Gleichheit vergleichbar,
//! Adresse nicht zurückrechenbar ohne den Schlüssel, der nicht in der DB liegt) und nach
//! `RETENTION_DAYS` gelöscht. SQLite in `DATA_DIR/integrity.sqlite`.

use std::path::Path;
use std::sync::{Mutex, RwLock};

use hmac::{Hmac, Mac};
use rand::RngCore;
use rusqlite::{Connection, OptionalExtension, params};
use serde::{Deserialize, Serialize};
use sha2::Sha256;

pub const RETENTION_DAYS: u32 = 30;
/// So viele PvP-Spiele derselben zwei Konten in 24 h gelten als auffällig
pub const REPEATED_PAIR_GAMES: u32 = 5;
/// Aufgabe/Trennung vor dieser Runde gilt als auffällig (bei PvP)
pub const EARLY_END_ROUNDS: usize = 3;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SuspicionKind {
    /// Beide Spieler einer PvP-Partie mit gleicher IP
    SameIp,
    /// … mit gleicher Geräte-ID
    SameDevice,
    /// Zuschauer teilt IP/Gerät mit einem Spieler (Hand mitlesen über Zweitaccount)
    SpectatorLink,
    /// PvP-Partie nach Aufgabe/Trennung sehr früh beendet
    EarlyEnd,
    /// Dieselben zwei Konten spielen auffällig oft gegeneinander
    RepeatedPair,
}

impl SuspicionKind {
    pub fn as_str(self) -> &'static str {
        match self {
            SuspicionKind::SameIp => "same_ip",
            SuspicionKind::SameDevice => "same_device",
            SuspicionKind::SpectatorLink => "spectator_link",
            SuspicionKind::EarlyEnd => "early_end",
            SuspicionKind::RepeatedPair => "repeated_pair",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SuspicionStatus {
    Open,
    /// geprüft, harmlos
    Dismissed,
    /// geprüft, bestätigt
    Confirmed,
}

impl SuspicionStatus {
    fn as_str(self) -> &'static str {
        match self {
            SuspicionStatus::Open => "open",
            SuspicionStatus::Dismissed => "dismissed",
            SuspicionStatus::Confirmed => "confirmed",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Suspicion {
    pub id: i64,
    pub created_at: String,
    pub kind: String,
    pub game_id: String,
    pub user_a: i64,
    pub name_a: String,
    pub user_b: i64,
    pub name_b: String,
    pub detail: String,
    pub status: String,
    pub reviewed_by: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Flag {
    pub user_id: i64,
    pub user_name: String,
    pub reason: String,
    pub flagged_by: String,
    pub flagged_at: String,
}

/// Anderes Konto, das IP oder Gerät mit dem gesuchten teilt
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Link {
    pub user_id: i64,
    pub user_name: String,
    /// „ip“ und/oder „device“
    pub shared: Vec<String>,
    pub last_seen: String,
}

const SCHEMA: &str = "
CREATE TABLE IF NOT EXISTS sightings (
    user_id   INTEGER NOT NULL,
    user_name TEXT NOT NULL,
    kind      TEXT NOT NULL,
    hash      TEXT NOT NULL,
    last_seen TEXT NOT NULL,
    PRIMARY KEY (user_id, kind, hash)
);
CREATE INDEX IF NOT EXISTS sightings_hash ON sightings (kind, hash);
CREATE TABLE IF NOT EXISTS flags (
    user_id    INTEGER PRIMARY KEY,
    user_name  TEXT NOT NULL,
    reason     TEXT NOT NULL,
    flagged_by TEXT NOT NULL,
    flagged_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%d %H:%M:%S', 'now'))
);
CREATE TABLE IF NOT EXISTS suspicions (
    id          INTEGER PRIMARY KEY AUTOINCREMENT,
    created_at  TEXT NOT NULL DEFAULT (strftime('%Y-%m-%d %H:%M:%S', 'now')),
    kind        TEXT NOT NULL,
    game_id     TEXT NOT NULL,
    user_a      INTEGER NOT NULL,
    name_a      TEXT NOT NULL,
    user_b      INTEGER NOT NULL,
    name_b      TEXT NOT NULL,
    detail      TEXT NOT NULL DEFAULT '',
    status      TEXT NOT NULL DEFAULT 'open',
    reviewed_by TEXT,
    reviewed_at TEXT,
    UNIQUE (kind, game_id, user_a, user_b)
);
";

const NOW: &str = "strftime('%Y-%m-%d %H:%M:%S', 'now')";

pub struct IntegrityStore {
    db: Mutex<Connection>,
    /// HMAC-Schlüssel; ohne `set_key` zufällig (dann nur innerhalb eines Prozesses vergleichbar)
    key: RwLock<Vec<u8>>,
}

impl IntegrityStore {
    pub fn open(path: Option<&Path>) -> rusqlite::Result<Self> {
        let db = match path {
            Some(p) => Connection::open(p)?,
            None => Connection::open_in_memory()?,
        };
        db.execute_batch(SCHEMA)?;
        let mut key = vec![0u8; 32];
        rand::thread_rng().fill_bytes(&mut key);
        let store = Self { db: Mutex::new(db), key: RwLock::new(key) };
        store.purge_old()?;
        Ok(store)
    }

    /// Fester Schlüssel aus einem Secret (z.B. JWT-Secret), damit Hashes Neustarts überleben
    pub fn set_key(&self, secret: &[u8]) {
        let mut mac = <Hmac<Sha256> as Mac>::new_from_slice(secret).expect("HMAC nimmt jede Länge");
        mac.update(b"pr0arena-integrity-v1");
        *self.key.write().expect("Schlüssel-Lock") = mac.finalize().into_bytes().to_vec();
    }

    fn hash(&self, kind: &str, value: &str) -> String {
        let key = self.key.read().expect("Schlüssel-Lock");
        let mut mac = <Hmac<Sha256> as Mac>::new_from_slice(&key).expect("HMAC nimmt jede Länge");
        mac.update(kind.as_bytes());
        mac.update(b":");
        mac.update(value.as_bytes());
        mac.finalize().into_bytes()[..16].iter().map(|b| format!("{b:02x}")).collect()
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, Connection> {
        self.db.lock().expect("Integritäts-DB vergiftet")
    }

    /// Spieler gelöscht (DSGVO): Spuren, Markierung und Verdachtsfälle, an denen er beteiligt ist
    pub fn delete_user(&self, user_id: i64) -> rusqlite::Result<()> {
        let mut db = self.lock();
        let tx = db.transaction()?;
        tx.execute("DELETE FROM sightings WHERE user_id = ?1", [user_id])?;
        tx.execute("DELETE FROM flags WHERE user_id = ?1", [user_id])?;
        tx.execute("DELETE FROM suspicions WHERE user_a = ?1 OR user_b = ?1", [user_id])?;
        tx.commit()
    }

    /// Alte Spuren löschen (Datenschutz)
    pub fn purge_old(&self) -> rusqlite::Result<usize> {
        self.lock()
            .execute(&format!("DELETE FROM sightings WHERE last_seen < strftime('%Y-%m-%d %H:%M:%S', 'now', '-{RETENTION_DAYS} days')"), [])
    }

    /// Verbindung eines Users merken (bei jeder Anmeldung)
    pub fn record(&self, user_id: i64, user_name: &str, ip: Option<&str>, device: Option<&str>) -> rusqlite::Result<()> {
        let db = self.lock();
        for (kind, value) in [("ip", ip), ("device", device)] {
            let Some(v) = value.map(str::trim).filter(|v| !v.is_empty()) else { continue };
            db.execute(
                &format!(
                    "INSERT INTO sightings (user_id, user_name, kind, hash, last_seen) VALUES (?1, ?2, ?3, ?4, {NOW})
                     ON CONFLICT(user_id, kind, hash) DO UPDATE SET last_seen = {NOW}, user_name = excluded.user_name"
                ),
                params![user_id, user_name, kind, self.hash(kind, v)],
            )?;
        }
        Ok(())
    }

    /// Was zwei Konten gemeinsam haben: „ip“, „device“ (leer = nichts)
    pub fn shared(&self, a: i64, b: i64) -> rusqlite::Result<Vec<String>> {
        if a == b {
            return Ok(Vec::new());
        }
        let db = self.lock();
        let mut stmt = db.prepare(
            "SELECT DISTINCT x.kind FROM sightings x JOIN sightings y ON x.kind = y.kind AND x.hash = y.hash
              WHERE x.user_id = ?1 AND y.user_id = ?2 ORDER BY x.kind",
        )?;
        stmt.query_map(params![a, b], |r| r.get(0))?.collect()
    }

    /// Für die Datenauskunft: gespeicherte Spuren (Art, zuletzt gesehen) – die Hashes selbst sagen niemandem etwas
    pub fn sightings_of(&self, user_id: i64) -> rusqlite::Result<Vec<(String, String)>> {
        let db = self.lock();
        let mut stmt = db.prepare("SELECT kind, last_seen FROM sightings WHERE user_id = ?1 ORDER BY last_seen DESC")?;
        stmt.query_map([user_id], |r| Ok((r.get(0)?, r.get(1)?)))?.collect()
    }

    /// Alle Konten, die IP oder Gerät mit `user_id` teilen
    pub fn links(&self, user_id: i64) -> rusqlite::Result<Vec<Link>> {
        let db = self.lock();
        let mut stmt = db.prepare(
            "SELECT y.user_id, max(y.user_name), group_concat(DISTINCT y.kind), max(y.last_seen)
               FROM sightings x JOIN sightings y ON x.kind = y.kind AND x.hash = y.hash AND y.user_id != x.user_id
              WHERE x.user_id = ?1 GROUP BY y.user_id ORDER BY max(y.last_seen) DESC",
        )?;
        let rows = stmt.query_map([user_id], |r| {
            let kinds: String = r.get(2)?;
            let mut shared: Vec<String> = kinds.split(',').map(str::to_string).collect();
            shared.sort();
            Ok(Link { user_id: r.get(0)?, user_name: r.get(1)?, shared, last_seen: r.get(3)? })
        })?;
        rows.collect()
    }

    // ---------- Markierungen ----------

    pub fn is_flagged(&self, user_id: i64) -> bool {
        self.lock()
            .query_row("SELECT 1 FROM flags WHERE user_id = ?1", [user_id], |_| Ok(()))
            .optional()
            .unwrap_or_else(|e| {
                tracing::warn!("Markierung von {user_id} nicht lesbar: {e}");
                None
            })
            .is_some()
    }

    pub fn flag(&self, user_id: i64, user_name: &str, reason: &str, by: &str) -> rusqlite::Result<()> {
        let reason: String = reason.trim().chars().take(500).collect();
        self.lock().execute(
            "INSERT INTO flags (user_id, user_name, reason, flagged_by) VALUES (?1, ?2, ?3, ?4)
             ON CONFLICT(user_id) DO UPDATE SET reason = excluded.reason, flagged_by = excluded.flagged_by,
                 flagged_at = strftime('%Y-%m-%d %H:%M:%S', 'now')",
            params![user_id, user_name, reason, by],
        )?;
        Ok(())
    }

    /// `false` = war nicht markiert
    pub fn unflag(&self, user_id: i64) -> rusqlite::Result<bool> {
        Ok(self.lock().execute("DELETE FROM flags WHERE user_id = ?1", [user_id])? == 1)
    }

    pub fn flags(&self) -> rusqlite::Result<Vec<Flag>> {
        let db = self.lock();
        let mut stmt = db.prepare("SELECT user_id, user_name, reason, flagged_by, flagged_at FROM flags ORDER BY flagged_at DESC")?;
        let rows = stmt.query_map([], |r| {
            Ok(Flag { user_id: r.get(0)?, user_name: r.get(1)?, reason: r.get(2)?, flagged_by: r.get(3)?, flagged_at: r.get(4)? })
        })?;
        rows.collect()
    }

    /// Alle je gesehenen User: (ID, letzter Name, zuletzt gesehen) – auch aus der Zeit vor der Spielerliste
    pub fn known_users(&self) -> rusqlite::Result<Vec<(i64, String, String)>> {
        let db = self.lock();
        // bei max() liefert SQLite die übrigen Spalten aus derselben Zeile
        let mut stmt = db.prepare("SELECT user_id, user_name, max(last_seen) FROM sightings GROUP BY user_id")?;
        let rows = stmt.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?;
        rows.collect()
    }

    /// Bekannter Name eines Users (für Markierungen per ID)
    pub fn name_of(&self, user_id: i64) -> Option<String> {
        self.lock()
            .query_row("SELECT user_name FROM sightings WHERE user_id = ?1 ORDER BY last_seen DESC LIMIT 1", [user_id], |r| r.get(0))
            .optional()
            .ok()
            .flatten()
    }

    // ---------- Verdachtsfälle ----------

    /// Neuer Verdachtsfall; derselbe Fall (Art, Spiel, Konten) wird nur einmal angelegt.
    /// Gibt `true` zurück, wenn er neu ist.
    pub fn suspect(&self, kind: SuspicionKind, game_id: &str, a: (i64, &str), b: (i64, &str), detail: &str) -> rusqlite::Result<bool> {
        let n = self.lock().execute(
            "INSERT OR IGNORE INTO suspicions (kind, game_id, user_a, name_a, user_b, name_b, detail)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
            params![kind.as_str(), game_id, a.0, a.1, b.0, b.1, detail],
        )?;
        if n == 1 {
            tracing::info!("Verdacht {}: {} ({}) / {} ({}) – {detail}", kind.as_str(), a.1, a.0, b.1, b.0);
        }
        Ok(n == 1)
    }

    pub fn suspicions(&self, status: Option<SuspicionStatus>, limit: usize) -> rusqlite::Result<Vec<Suspicion>> {
        let db = self.lock();
        let mut stmt = db.prepare(
            "SELECT id, created_at, kind, game_id, user_a, name_a, user_b, name_b, detail, status, reviewed_by
               FROM suspicions WHERE ?1 IS NULL OR status = ?1 ORDER BY id DESC LIMIT ?2",
        )?;
        let rows = stmt.query_map(params![status.map(SuspicionStatus::as_str), limit as i64], |r| {
            Ok(Suspicion {
                id: r.get(0)?,
                created_at: r.get(1)?,
                kind: r.get(2)?,
                game_id: r.get(3)?,
                user_a: r.get(4)?,
                name_a: r.get(5)?,
                user_b: r.get(6)?,
                name_b: r.get(7)?,
                detail: r.get(8)?,
                status: r.get(9)?,
                reviewed_by: r.get(10)?,
            })
        })?;
        rows.collect()
    }

    pub fn open_suspicions(&self) -> rusqlite::Result<u32> {
        self.lock().query_row("SELECT count(*) FROM suspicions WHERE status = 'open'", [], |r| r.get(0))
    }

    /// `false` = Fall gibt es nicht
    pub fn review(&self, id: i64, status: SuspicionStatus, by: &str) -> rusqlite::Result<bool> {
        let n = self.lock().execute(
            &format!("UPDATE suspicions SET status = ?2, reviewed_by = ?3, reviewed_at = {NOW} WHERE id = ?1"),
            params![id, status.as_str(), by],
        )?;
        Ok(n == 1)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shared_ip_or_device_links_accounts_without_storing_addresses() {
        let s = IntegrityStore::open(None).unwrap();
        s.set_key(b"geheim");
        s.record(1, "Main", Some("203.0.113.7"), Some("dev-a")).unwrap();
        s.record(2, "Alt", Some("203.0.113.7"), Some("dev-b")).unwrap();
        s.record(3, "Fremd", Some("198.51.100.1"), Some("dev-a")).unwrap();
        s.record(4, "Andere", Some("198.51.100.9"), None).unwrap();

        assert_eq!(s.shared(1, 2).unwrap(), ["ip"]);
        assert_eq!(s.shared(1, 3).unwrap(), ["device"]);
        assert!(s.shared(2, 4).unwrap().is_empty());
        assert!(s.shared(1, 1).unwrap().is_empty(), "mit sich selbst nie");

        let links = s.links(1).unwrap();
        let ids: Vec<i64> = links.iter().map(|l| l.user_id).collect();
        assert!(ids.contains(&2) && ids.contains(&3) && !ids.contains(&4));

        // in der DB steht keine Adresse im Klartext
        let raw: Vec<String> =
            s.lock().prepare("SELECT hash FROM sightings").unwrap().query_map([], |r| r.get(0)).unwrap().map(Result::unwrap).collect();
        assert!(raw.iter().all(|h| h.len() == 32 && !h.contains("203.0")));
    }

    #[test]
    fn same_key_gives_same_hash_across_restarts() {
        let path = std::env::temp_dir().join(format!("pr0arena-integrity-test-{}.sqlite", std::process::id()));
        {
            let s = IntegrityStore::open(Some(&path)).unwrap();
            s.set_key(b"geheim");
            s.record(1, "Main", Some("203.0.113.7"), None).unwrap();
        }
        let s = IntegrityStore::open(Some(&path)).unwrap();
        s.set_key(b"geheim");
        s.record(2, "Alt", Some("203.0.113.7"), None).unwrap();
        assert_eq!(s.shared(1, 2).unwrap(), ["ip"]);
        drop(s);
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn old_sightings_are_purged() {
        let s = IntegrityStore::open(None).unwrap();
        s.record(1, "A", Some("203.0.113.7"), None).unwrap();
        s.record(2, "B", Some("203.0.113.7"), None).unwrap();
        s.lock().execute("UPDATE sightings SET last_seen = '2000-01-01 00:00:00' WHERE user_id = 1", []).unwrap();
        assert_eq!(s.purge_old().unwrap(), 1);
        assert!(s.shared(1, 2).unwrap().is_empty());
    }

    #[test]
    fn flags_and_suspicions() {
        let s = IntegrityStore::open(None).unwrap();
        assert!(!s.is_flagged(2));
        s.flag(2, "Alt", "Zweitaccount von Main", "admin").unwrap();
        assert!(s.is_flagged(2));
        assert_eq!(s.flags().unwrap()[0].reason, "Zweitaccount von Main");
        assert!(s.unflag(2).unwrap());
        assert!(!s.unflag(2).unwrap());
        assert!(!s.is_flagged(2));

        assert!(s.suspect(SuspicionKind::SameIp, "g1", (1, "Main"), (2, "Alt"), "ip").unwrap());
        assert!(!s.suspect(SuspicionKind::SameIp, "g1", (1, "Main"), (2, "Alt"), "ip").unwrap(), "nur einmal");
        assert!(s.suspect(SuspicionKind::EarlyEnd, "g1", (1, "Main"), (2, "Alt"), "Aufgabe in Runde 1").unwrap());
        assert_eq!(s.open_suspicions().unwrap(), 2);
        let id = s.suspicions(None, 10).unwrap()[0].id;
        assert!(s.review(id, SuspicionStatus::Dismissed, "admin").unwrap());
        assert_eq!(s.open_suspicions().unwrap(), 1);
        assert_eq!(s.suspicions(Some(SuspicionStatus::Dismissed), 10).unwrap()[0].reviewed_by.as_deref(), Some("admin"));
    }
}
