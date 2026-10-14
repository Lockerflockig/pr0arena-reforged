//! Spieler-Einstellungen, die fürs Konto gelten (nicht nur für ein Gerät), in SQLite
//! (`DATA_DIR/players.sqlite`, ohne `DATA_DIR` im Speicher). pr0data bietet dafür nichts an.

use std::path::Path;
use std::sync::Mutex;

use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};

/// Einstellungen eines Spielers. Neue Felder immer mit `#[serde(default)]` – alte Einträge bleiben lesbar.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
pub struct PlayerPrefs {
    /// Zuschauer sehen die eigene Hand nicht (nur die Anzahl). Gilt ab dem nächsten Spiel.
    #[serde(default)]
    pub hide_hand_from_spectators: bool,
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
        db.execute_batch("CREATE TABLE IF NOT EXISTS player_prefs (user_id INTEGER PRIMARY KEY, payload TEXT NOT NULL);")?;
        Ok(Self { db: Mutex::new(db) })
    }

    /// Einstellungen des Users; unbekannt oder unlesbar → Standard
    pub fn get(&self, user_id: i64) -> PlayerPrefs {
        let db = self.db.lock().expect("Prefs-DB vergiftet");
        let payload: Option<String> = db
            .query_row("SELECT payload FROM player_prefs WHERE user_id = ?1", [user_id], |r| r.get(0))
            .optional()
            .unwrap_or_else(|e| {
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
    fn old_entries_without_new_fields_stay_readable() {
        let s = PrefsStore::open(None).unwrap();
        s.db.lock().unwrap().execute("INSERT INTO player_prefs VALUES (5, '{}')", []).unwrap();
        assert_eq!(s.get(5), PlayerPrefs::default());
    }
}
