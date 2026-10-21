//! Spieler-Einstellungen, die fürs Konto gelten (nicht nur für ein Gerät), in SQLite
//! (`DATA_DIR/players.sqlite`, ohne `DATA_DIR` im Speicher). pr0data bietet dafür nichts an.

use std::path::Path;
use std::sync::Mutex;

use rusqlite::{Connection, OptionalExtension, params};
use serde::{Deserialize, Serialize};

/// Einstellungen eines Spielers. Neue Felder immer mit `#[serde(default)]` – alte Einträge bleiben lesbar.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
pub struct PlayerPrefs {
    /// Zuschauer sehen die eigene Hand nicht (nur die Anzahl). Gilt ab dem nächsten Spiel.
    #[serde(default)]
    pub hide_hand_from_spectators: bool,
}

/// Wer die Arena benutzt hat (Dev-Panel „Spieler“)
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct SeenPlayer {
    pub user_id: i64,
    pub name: String,
    pub first_seen: String,
    pub last_seen: String,
}

pub struct PrefsStore {
    db: Mutex<Connection>,
}

impl PrefsStore {
    pub fn open(path: Option<&Path>) -> rusqlite::Result<Self> {
        let db = match path {
            Some(p) => Connection::open(p)?,
            None => Connection::open_in_memory()?,
        };
        db.execute_batch(
            "CREATE TABLE IF NOT EXISTS player_prefs (user_id INTEGER PRIMARY KEY, payload TEXT NOT NULL);
             CREATE TABLE IF NOT EXISTS avatars (
                 user_id  INTEGER PRIMARY KEY,
                 file     TEXT NOT NULL,
                 -- Bild vor dem ersten eigenen (pr0data) – gilt nach dem Entfernen wieder
                 original TEXT NOT NULL DEFAULT ''
             );
             -- Profilbild gesperrt (Admin): der Spieler kann es nicht mehr ändern oder entfernen
             CREATE TABLE IF NOT EXISTS avatar_locks (
                 user_id INTEGER PRIMARY KEY,
                 by      TEXT NOT NULL,
                 at      TEXT NOT NULL DEFAULT (strftime('%Y-%m-%d %H:%M:%S', 'now'))
             );
             CREATE TABLE IF NOT EXISTS players (
                 user_id    INTEGER PRIMARY KEY,
                 name       TEXT NOT NULL,
                 first_seen TEXT NOT NULL DEFAULT (strftime('%Y-%m-%d %H:%M:%S', 'now')),
                 last_seen  TEXT NOT NULL DEFAULT (strftime('%Y-%m-%d %H:%M:%S', 'now'))
             );",
        )?;
        Ok(Self { db: Mutex::new(db) })
    }

    /// Einstellungen des Users; unbekannt oder unlesbar → Standard
    pub fn get(&self, user_id: i64) -> PlayerPrefs {
        let db = self.db.lock().expect("Prefs-DB vergiftet");
        let payload: Option<String> =
            db.query_row("SELECT payload FROM player_prefs WHERE user_id = ?1", [user_id], |r| r.get(0)).optional().unwrap_or_else(|e| {
                tracing::warn!("Einstellungen von {user_id} nicht lesbar: {e}");
                None
            });
        payload.and_then(|p| serde_json::from_str(&p).ok()).unwrap_or_default()
    }

    pub fn set(&self, user_id: i64, prefs: PlayerPrefs) -> rusqlite::Result<()> {
        let payload = serde_json::to_string(&prefs).expect("serialisierbar");
        self.db.lock().expect("Prefs-DB vergiftet").execute(
            "INSERT INTO player_prefs (user_id, payload) VALUES (?1, ?2)
             ON CONFLICT(user_id) DO UPDATE SET payload = excluded.payload",
            params![user_id, payload],
        )?;
        Ok(())
    }
}

impl PrefsStore {
    /// Verbinden/Trennen merken: Name aktuell halten, „zuletzt gesehen“ auf jetzt
    /// Neuer Anzeigename in der Spielerliste (ohne „zuletzt gesehen“ zu ändern)
    pub fn rename(&self, user_id: i64, name: &str) -> rusqlite::Result<()> {
        self.db.lock().expect("Prefs-DB vergiftet").execute("UPDATE players SET name = ?2 WHERE user_id = ?1", params![user_id, name])?;
        Ok(())
    }

    pub fn touch(&self, user_id: i64, name: &str) -> rusqlite::Result<()> {
        self.db.lock().expect("Prefs-DB vergiftet").execute(
            "INSERT INTO players (user_id, name) VALUES (?1, ?2)
             ON CONFLICT(user_id) DO UPDATE SET name = excluded.name, last_seen = strftime('%Y-%m-%d %H:%M:%S', 'now')",
            params![user_id, name],
        )?;
        Ok(())
    }

    /// Spieler gelöscht (DSGVO): Einstellungen, Profilbild samt Sperre, „zuletzt gesehen“. Gibt die Datei des
    /// Profilbilds zurück (zum Löschen).
    pub fn delete_user(&self, user_id: i64) -> rusqlite::Result<Option<String>> {
        let mut db = self.db.lock().expect("Prefs-DB vergiftet");
        let tx = db.transaction()?;
        let file: Option<String> = tx.query_row("SELECT file FROM avatars WHERE user_id = ?1", [user_id], |r| r.get(0)).optional()?;
        for table in ["player_prefs", "avatars", "avatar_locks", "players"] {
            tx.execute(&format!("DELETE FROM {table} WHERE user_id = ?1"), [user_id])?;
        }
        tx.commit()?;
        Ok(file)
    }

    /// Profilbild gesperrt? (von wem, wann)
    pub fn avatar_lock(&self, user_id: i64) -> Option<(String, String)> {
        let db = self.db.lock().expect("Prefs-DB vergiftet");
        db.query_row("SELECT by, at FROM avatar_locks WHERE user_id = ?1", [user_id], |r| Ok((r.get(0)?, r.get(1)?)))
            .optional()
            .unwrap_or_else(|e| {
                tracing::warn!("Sperre des Profilbilds von {user_id} nicht lesbar: {e}");
                None
            })
    }

    /// Sperren (`Some(admin)`) oder freigeben (`None`)
    pub fn set_avatar_lock(&self, user_id: i64, by: Option<&str>) -> rusqlite::Result<()> {
        let db = self.db.lock().expect("Prefs-DB vergiftet");
        match by {
            Some(by) => db.execute(
                "INSERT INTO avatar_locks (user_id, by) VALUES (?1, ?2)
                 ON CONFLICT(user_id) DO UPDATE SET by = excluded.by, at = strftime('%Y-%m-%d %H:%M:%S', 'now')",
                params![user_id, by],
            )?,
            None => db.execute("DELETE FROM avatar_locks WHERE user_id = ?1", [user_id])?,
        };
        Ok(())
    }

    /// Alle Dateien, die noch als Profilbild gelten (zum Aufräumen von `DATA_DIR/avatars`)
    pub fn avatar_files(&self) -> rusqlite::Result<std::collections::HashSet<String>> {
        let db = self.db.lock().expect("Prefs-DB vergiftet");
        let mut stmt = db.prepare("SELECT file FROM avatars")?;
        let rows = stmt.query_map([], |r| r.get(0))?;
        rows.collect()
    }

    /// Eigenes Profilbild (Dateiname in `DATA_DIR/avatars`)
    pub fn avatar(&self, user_id: i64) -> rusqlite::Result<Option<String>> {
        self.db
            .lock()
            .expect("Prefs-DB vergiftet")
            .query_row("SELECT file FROM avatars WHERE user_id = ?1", [user_id], |r| r.get(0))
            .optional()
    }

    /// Eigenes Profilbild setzen; `original` nur beim ersten (sonst bleibt das gemerkte). Gibt die alte Datei zurück.
    pub fn set_avatar(&self, user_id: i64, file: &str, original: Option<&str>) -> rusqlite::Result<Option<String>> {
        let db = self.db.lock().expect("Prefs-DB vergiftet");
        let old: Option<String> = db.query_row("SELECT file FROM avatars WHERE user_id = ?1", [user_id], |r| r.get(0)).optional()?;
        db.execute(
            "INSERT INTO avatars (user_id, file, original) VALUES (?1, ?2, coalesce(?3, ''))
             ON CONFLICT(user_id) DO UPDATE SET file = excluded.file",
            params![user_id, file, original],
        )?;
        Ok(old)
    }

    /// Eigenes Profilbild entfernen; gibt (Datei, ursprüngliches Bild) zurück
    pub fn remove_avatar(&self, user_id: i64) -> rusqlite::Result<Option<(String, String)>> {
        let db = self.db.lock().expect("Prefs-DB vergiftet");
        let row: Option<(String, String)> =
            db.query_row("SELECT file, original FROM avatars WHERE user_id = ?1", [user_id], |r| Ok((r.get(0)?, r.get(1)?))).optional()?;
        db.execute("DELETE FROM avatars WHERE user_id = ?1", [user_id])?;
        Ok(row)
    }

    /// Alle bekannten Spieler, zuletzt gesehene zuerst
    pub fn seen(&self) -> rusqlite::Result<Vec<SeenPlayer>> {
        let db = self.db.lock().expect("Prefs-DB vergiftet");
        let mut stmt = db.prepare("SELECT user_id, name, first_seen, last_seen FROM players ORDER BY last_seen DESC")?;
        let rows =
            stmt.query_map([], |r| Ok(SeenPlayer { user_id: r.get(0)?, name: r.get(1)?, first_seen: r.get(2)?, last_seen: r.get(3)? }))?;
        rows.collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_set_and_reopen() {
        let path = std::env::temp_dir().join(format!("pr0arena-prefs-test-{}.sqlite", std::process::id()));
        {
            let s = PrefsStore::open(Some(&path)).unwrap();
            assert_eq!(s.get(1), PlayerPrefs::default());
            s.set(1, PlayerPrefs { hide_hand_from_spectators: true }).unwrap();
            s.set(1, PlayerPrefs { hide_hand_from_spectators: true }).unwrap(); // überschreiben geht
            assert!(s.get(1).hide_hand_from_spectators);
            assert!(!s.get(2).hide_hand_from_spectators, "andere User unberührt");
        }
        let s = PrefsStore::open(Some(&path)).unwrap();
        assert!(s.get(1).hide_hand_from_spectators, "nach Neustart noch da");
        drop(s);
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn touch_keeps_first_seen_and_updates_name() {
        let s = PrefsStore::open(None).unwrap();
        s.touch(7, "Alt").unwrap();
        s.db.lock()
            .unwrap()
            .execute("UPDATE players SET first_seen = '2020-01-01 00:00:00', last_seen = '2020-01-01 00:00:00'", [])
            .unwrap();
        s.touch(7, "Neu").unwrap();
        s.touch(8, "Zweiter").unwrap();
        let seen = s.seen().unwrap();
        assert_eq!(seen.len(), 2);
        let p = seen.iter().find(|p| p.user_id == 7).unwrap();
        assert_eq!((p.name.as_str(), p.first_seen.as_str()), ("Neu", "2020-01-01 00:00:00"));
        assert!(p.last_seen.as_str() > "2020-01-01 00:00:00");
    }

    #[test]
    fn avatar_keeps_first_original() {
        let s = PrefsStore::open(None).unwrap();
        assert_eq!(s.set_avatar(1, "a.webp", Some("https://pr0data/alt.png")).unwrap(), None);
        assert_eq!(s.set_avatar(1, "b.webp", Some("/avatars/a.webp")).unwrap(), Some("a.webp".into()));
        assert_eq!(s.avatar(1).unwrap(), Some("b.webp".into()));
        assert_eq!(s.remove_avatar(1).unwrap(), Some(("b.webp".into(), "https://pr0data/alt.png".into())), "ursprüngliches bleibt");
        assert_eq!(s.avatar(1).unwrap(), None);
        assert_eq!(s.remove_avatar(1).unwrap(), None);
    }

    #[test]
    fn old_entries_without_new_fields_stay_readable() {
        let s = PrefsStore::open(None).unwrap();
        s.db.lock().unwrap().execute("INSERT INTO player_prefs VALUES (5, '{}')", []).unwrap();
        assert_eq!(s.get(5), PlayerPrefs::default());
    }
}
