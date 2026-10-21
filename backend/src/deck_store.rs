//! Decks der Spieler in eigener SQLite-Datenbank (`DATA_DIR/decks.sqlite`, ohne `DATA_DIR` im Speicher).
//! pr0data liefert nur noch die Sammlung (welche Kartenexemplare jemand besitzt); ein Deck ist hier eine
//! Liste von Exemplar-IDs. Beim Spielen werden die Karten aus der aktuellen Sammlung aufgelöst – fehlt
//! ein Exemplar (abgegeben, getauscht), ist das Deck nicht spielbar, bis es angepasst wurde.
//!
//! Decks kommen nicht von pr0data. `import` legt Decks mit fester ID an (Tests, spätere Datenübernahme).

use std::path::Path;
use std::sync::Mutex;

use rusqlite::{Connection, OptionalExtension, params};

use crate::data::DeckInfo;

const SCHEMA: &str = "
CREATE TABLE IF NOT EXISTS decks (
    id           INTEGER PRIMARY KEY AUTOINCREMENT,
    user_id      INTEGER NOT NULL,
    name         TEXT NOT NULL,
    -- Name und Avatar des Besitzers beim letzten Speichern (Anzeige, wenn die KI das Deck spielt)
    owner_name   TEXT NOT NULL DEFAULT '',
    owner_avatar TEXT NOT NULL DEFAULT '',
    created_at   TEXT NOT NULL DEFAULT (strftime('%Y-%m-%d %H:%M:%S', 'now')),
    updated_at   TEXT NOT NULL DEFAULT (strftime('%Y-%m-%d %H:%M:%S', 'now'))
);
CREATE INDEX IF NOT EXISTS decks_user ON decks (user_id);
CREATE TABLE IF NOT EXISTS deck_cards (
    deck_id  INTEGER NOT NULL,
    position INTEGER NOT NULL,
    card_id  INTEGER NOT NULL,
    PRIMARY KEY (deck_id, position)
);
CREATE TABLE IF NOT EXISTS imported_users (
    user_id INTEGER PRIMARY KEY,
    at      TEXT NOT NULL DEFAULT (strftime('%Y-%m-%d %H:%M:%S', 'now'))
);
";

/// Gespeichertes Deck
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StoredDeck {
    pub id: i64,
    pub user_id: i64,
    pub name: String,
    pub owner_name: String,
    pub owner_avatar: String,
    pub card_ids: Vec<i64>,
}

/// Deck mit fester ID für `import`
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LegacyDeck {
    pub id: i64,
    pub name: String,
    pub card_ids: Vec<i64>,
}

#[derive(Debug, thiserror::Error)]
pub enum DeckStoreError {
    /// Deck gibt es nicht oder es gehört jemand anderem
    #[error("Deck nicht gefunden")]
    NotFound,
    #[error("Datenbankfehler: {0}")]
    Db(#[from] rusqlite::Error),
}

pub struct DeckStore {
    db: Mutex<Connection>,
}

impl DeckStore {
    pub fn open(path: Option<&Path>) -> rusqlite::Result<Self> {
        let db = match path {
            Some(p) => Connection::open(p)?,
            None => Connection::open_in_memory()?,
        };
        db.execute_batch(SCHEMA)?;
        Ok(Self { db: Mutex::new(db) })
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, Connection> {
        self.db.lock().expect("Deck-DB vergiftet")
    }

    /// Neuer Anzeigename: Besitzername an allen Decks (die KI zeigt ihn, wenn sie das Deck spielt)
    pub fn rename_owner(&self, user_id: i64, name: &str) -> rusqlite::Result<usize> {
        self.lock().execute("UPDATE decks SET owner_name = ?2 WHERE user_id = ?1", params![user_id, name])
    }

    /// Spieler gelöscht (DSGVO): alle seine Decks; gibt die Anzahl zurück
    pub fn delete_user(&self, user_id: i64) -> rusqlite::Result<usize> {
        let mut db = self.lock();
        let tx = db.transaction()?;
        tx.execute("DELETE FROM deck_cards WHERE deck_id IN (SELECT id FROM decks WHERE user_id = ?1)", [user_id])?;
        let n = tx.execute("DELETE FROM decks WHERE user_id = ?1", [user_id])?;
        tx.execute("DELETE FROM imported_users WHERE user_id = ?1", [user_id])?;
        tx.commit()?;
        Ok(n)
    }

    fn cards_of(db: &Connection, deck_id: i64) -> rusqlite::Result<Vec<i64>> {
        let mut stmt = db.prepare("SELECT card_id FROM deck_cards WHERE deck_id = ?1 ORDER BY position")?;
        let rows = stmt.query_map([deck_id], |r| r.get(0))?;
        rows.collect()
    }

    fn write_cards(db: &Connection, deck_id: i64, card_ids: &[i64]) -> rusqlite::Result<()> {
        db.execute("DELETE FROM deck_cards WHERE deck_id = ?1", [deck_id])?;
        let mut stmt = db.prepare("INSERT INTO deck_cards (deck_id, position, card_id) VALUES (?1, ?2, ?3)")?;
        for (i, id) in card_ids.iter().enumerate() {
            stmt.execute(params![deck_id, i as i64, id])?;
        }
        Ok(())
    }

    /// Decks eines Spielers (älteste zuerst)
    pub fn list(&self, user_id: i64) -> rusqlite::Result<Vec<DeckInfo>> {
        let db = self.lock();
        let mut stmt = db.prepare("SELECT id, name FROM decks WHERE user_id = ?1 ORDER BY id")?;
        let rows = stmt.query_map([user_id], |r| Ok(DeckInfo { id: r.get(0)?, name: r.get(1)? }))?;
        rows.collect()
    }

    /// Deck mit Karten; `None` = gibt es nicht
    pub fn get(&self, deck_id: i64) -> rusqlite::Result<Option<StoredDeck>> {
        let db = self.lock();
        let head = db
            .query_row("SELECT id, user_id, name, owner_name, owner_avatar FROM decks WHERE id = ?1", [deck_id], |r| {
                Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?))
            })
            .optional()?;
        let Some((id, user_id, name, owner_name, owner_avatar)) = head else { return Ok(None) };
        Ok(Some(StoredDeck { id, user_id, name, owner_name, owner_avatar, card_ids: Self::cards_of(&db, id)? }))
    }

    /// Deck eines bestimmten Spielers (fremde Decks gibt es für ihn nicht)
    pub fn get_owned(&self, user_id: i64, deck_id: i64) -> Result<StoredDeck, DeckStoreError> {
        self.get(deck_id)?.filter(|d| d.user_id == user_id).ok_or(DeckStoreError::NotFound)
    }

    /// Anlegen (`deck_id = None`) oder ersetzen; gibt die Deck-ID zurück
    pub fn save(
        &self,
        user_id: i64,
        owner: (&str, &str),
        deck_id: Option<i64>,
        name: &str,
        card_ids: &[i64],
    ) -> Result<i64, DeckStoreError> {
        let mut db = self.lock();
        let tx = db.transaction()?;
        let id = match deck_id {
            Some(id) => {
                let n = tx.execute(
                    "UPDATE decks SET name = ?3, owner_name = ?4, owner_avatar = ?5,
                            updated_at = strftime('%Y-%m-%d %H:%M:%S', 'now') WHERE id = ?1 AND user_id = ?2",
                    params![id, user_id, name, owner.0, owner.1],
                )?;
                if n == 0 {
                    return Err(DeckStoreError::NotFound);
                }
                id
            }
            None => {
                tx.execute(
                    "INSERT INTO decks (user_id, name, owner_name, owner_avatar) VALUES (?1, ?2, ?3, ?4)",
                    params![user_id, name, owner.0, owner.1],
                )?;
                tx.last_insert_rowid()
            }
        };
        Self::write_cards(&tx, id, card_ids)?;
        tx.commit()?;
        Ok(id)
    }

    /// `false` = gab es nicht (oder gehört jemand anderem)
    pub fn delete(&self, user_id: i64, deck_id: i64) -> rusqlite::Result<bool> {
        let mut db = self.lock();
        let tx = db.transaction()?;
        let n = tx.execute("DELETE FROM decks WHERE id = ?1 AND user_id = ?2", params![deck_id, user_id])?;
        if n > 0 {
            tx.execute("DELETE FROM deck_cards WHERE deck_id = ?1", [deck_id])?;
        }
        tx.commit()?;
        Ok(n > 0)
    }

    /// Wurden die alten Decks dieses Spielers schon übernommen?
    pub fn imported(&self, user_id: i64) -> bool {
        self.lock().query_row("SELECT 1 FROM imported_users WHERE user_id = ?1", [user_id], |_| Ok(())).optional().ok().flatten().is_some()
    }

    /// Alte Decks einmalig übernehmen. Deck-IDs bleiben erhalten, solange sie frei sind (sonst neue ID).
    /// Gibt die Zahl übernommener Decks zurück; danach gilt der Spieler als übernommen.
    pub fn import(&self, user_id: i64, owner: (&str, &str), decks: &[LegacyDeck]) -> rusqlite::Result<usize> {
        let mut db = self.lock();
        let tx = db.transaction()?;
        let already: bool = tx.query_row("SELECT count(*) > 0 FROM imported_users WHERE user_id = ?1", [user_id], |r| r.get(0))?;
        if already {
            return Ok(0);
        }
        let mut n = 0;
        for d in decks {
            let taken: bool = tx.query_row("SELECT count(*) > 0 FROM decks WHERE id = ?1", [d.id], |r| r.get(0))?;
            let id = if taken || d.id <= 0 {
                tx.execute(
                    "INSERT INTO decks (user_id, name, owner_name, owner_avatar) VALUES (?1, ?2, ?3, ?4)",
                    params![user_id, d.name, owner.0, owner.1],
                )?;
                tx.last_insert_rowid()
            } else {
                tx.execute(
                    "INSERT INTO decks (id, user_id, name, owner_name, owner_avatar) VALUES (?1, ?2, ?3, ?4, ?5)",
                    params![d.id, user_id, d.name, owner.0, owner.1],
                )?;
                d.id
            };
            Self::write_cards(&tx, id, &d.card_ids)?;
            n += 1;
        }
        tx.execute("INSERT INTO imported_users (user_id) VALUES (?1)", [user_id])?;
        tx.commit()?;
        Ok(n)
    }

    /// Zufälliges Deck eines anderen Spielers mit Karten (für die KI, wenn es noch keine Rangliste gibt)
    pub fn random_other(&self, exclude_user: i64) -> rusqlite::Result<Option<StoredDeck>> {
        let id: Option<i64> = self
            .lock()
            .query_row(
                "SELECT d.id FROM decks d WHERE d.user_id != ?1 AND EXISTS (SELECT 1 FROM deck_cards c WHERE c.deck_id = d.id)
                  ORDER BY random() LIMIT 1",
                [exclude_user],
                |r| r.get(0),
            )
            .optional()?;
        match id {
            Some(id) => self.get(id),
            None => Ok(None),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ME: (&str, &str) = ("Anna", "");

    #[test]
    fn delete_user_removes_all_decks_of_that_user_only() {
        let s = DeckStore::open(None).unwrap();
        let mine = s.save(1, ME, None, "A", &[1, 2]).unwrap();
        s.save(1, ME, None, "B", &[3]).unwrap();
        let other = s.save(2, ME, None, "C", &[4]).unwrap();
        assert_eq!(s.delete_user(1).unwrap(), 2);
        assert!(s.list(1).unwrap().is_empty());
        assert!(s.get(mine).unwrap().is_none());
        assert!(s.get(other).unwrap().is_some(), "andere bleiben");
    }

    #[test]
    fn save_list_get_delete_with_ownership() {
        let s = DeckStore::open(None).unwrap();
        let id = s.save(1, ME, None, "Erstes", &[3, 1, 2]).unwrap();
        assert_eq!(s.list(1).unwrap(), vec![DeckInfo { id, name: "Erstes".into() }]);
        assert_eq!(s.get_owned(1, id).unwrap().card_ids, vec![3, 1, 2], "Reihenfolge bleibt");
        assert!(matches!(s.get_owned(2, id), Err(DeckStoreError::NotFound)), "fremdes Deck");
        assert!(matches!(s.save(2, ME, Some(id), "Meins", &[9]), Err(DeckStoreError::NotFound)), "fremdes Deck ändern");
        s.save(1, ("Anna2", "a.png"), Some(id), "Neu", &[5]).unwrap();
        let d = s.get_owned(1, id).unwrap();
        assert_eq!((d.name.as_str(), d.card_ids.clone(), d.owner_name.as_str()), ("Neu", vec![5], "Anna2"));
        assert!(!s.delete(2, id).unwrap(), "fremdes Deck löschen");
        assert!(s.delete(1, id).unwrap());
        assert!(s.list(1).unwrap().is_empty());
        assert!(s.get(id).unwrap().is_none());
    }

    #[test]
    fn import_once_keeps_ids_and_new_decks_get_higher_ids() {
        let s = DeckStore::open(None).unwrap();
        assert!(!s.imported(1));
        let legacy = [LegacyDeck { id: 40, name: "Alt".into(), card_ids: vec![1, 2] }];
        assert_eq!(s.import(1, ME, &legacy).unwrap(), 1);
        assert!(s.imported(1));
        assert_eq!(s.import(1, ME, &legacy).unwrap(), 0, "nur einmal");
        assert_eq!(s.get_owned(1, 40).unwrap().card_ids, vec![1, 2]);
        // ID schon vergeben (anderer Spieler) → neue ID statt Überschreiben
        let other = [LegacyDeck { id: 40, name: "Kollision".into(), card_ids: vec![7] }];
        s.import(2, ("Bert", ""), &other).unwrap();
        let bert = s.list(2).unwrap();
        assert_eq!(bert.len(), 1);
        assert_ne!(bert[0].id, 40);
        assert_eq!(s.get_owned(1, 40).unwrap().name, "Alt", "Annas Deck unberührt");
        let new = s.save(1, ME, None, "Neu", &[3]).unwrap();
        assert!(new > 40, "neue Decks nach den übernommenen IDs");
    }

    #[test]
    fn random_deck_of_someone_else() {
        let s = DeckStore::open(None).unwrap();
        assert!(s.random_other(1).unwrap().is_none());
        s.save(1, ME, None, "Meins", &[1]).unwrap();
        assert!(s.random_other(1).unwrap().is_none(), "nie das eigene");
        s.save(2, ("Bert", ""), None, "Leer", &[]).unwrap();
        assert!(s.random_other(1).unwrap().is_none(), "nur Decks mit Karten");
        let id = s.save(2, ("Bert", ""), None, "Bert", &[5, 6]).unwrap();
        let d = s.random_other(1).unwrap().unwrap();
        assert_eq!((d.id, d.owner_name.as_str()), (id, "Bert"));
    }

    #[test]
    fn survives_reopen() {
        let path = std::env::temp_dir().join(format!("pr0arena-decks-{}.sqlite", std::process::id()));
        let _ = std::fs::remove_file(&path);
        let id = DeckStore::open(Some(&path)).unwrap().save(1, ME, None, "Bleibt", &[1, 2]).unwrap();
        let s = DeckStore::open(Some(&path)).unwrap();
        assert_eq!(s.get_owned(1, id).unwrap().card_ids, vec![1, 2]);
        drop(s);
        let _ = std::fs::remove_file(&path);
    }
}
