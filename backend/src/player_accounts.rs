//! Eigene Spielerkonten (ohne pr0data): Name + Passwort, Passwort nur als Argon2-Hash
//! (`DATA_DIR/player_accounts.sqlite`, ohne `DATA_DIR` im Speicher).
//!
//! Angezeigt wird der Anzeigename (`nick`), nie der Anmeldename. Ohne Anzeigenamen wählt der Spieler gleich nach dem
//! Anmelden einen (ein Admin kann ihn zurücksetzen, dann wieder). Ändern im Profil höchstens alle
//! [`NICK_COOLDOWN_DAYS`] Tage; ein Admin kann einen Namen setzen und sperren.
//!
//! IDs beginnen bei [`FIRST_ID`], damit sie nie mit pr0data-IDs kollidieren – später lässt sich ein
//! pr0data-Konto verknüpfen. `version` steigt beim Zurücksetzen des Passworts; Sitzungen mit älterer
//! Version gelten dann nicht mehr.

use std::collections::HashMap;
use std::path::Path;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use argon2::Argon2;
use argon2::password_hash::{PasswordHash, PasswordHasher, PasswordVerifier, SaltString};
use rand::RngCore;
use rusqlite::{Connection, OptionalExtension, params};

/// Erste ID eigener Konten (pr0data-IDs liegen darunter)
pub const FIRST_ID: i64 = 1_000_000;
pub const MIN_PASSWORD: usize = 8;
const MAX_PASSWORD: usize = 200;
const NAME_LEN: std::ops::RangeInclusive<usize> = 3..=24;
/// Namen, die niemand bekommt (Groß-/Kleinschreibung egal)
const RESERVED: &[&str] = &["admin", "superadmin", "ki", "ai", "system", "server", "pr0data", "arena", "mod", "moderator"];
/// So viele Tage nach einer Änderung des Anzeigenamens erst die nächste (das erste Wählen zählt nicht)
pub const NICK_COOLDOWN_DAYS: u32 = 7;
const MAX_FAILURES: u32 = 5;
const LOCKOUT: Duration = Duration::from_secs(10 * 60);
/// Neue Konten je IP und Stunde
const MAX_REGISTRATIONS: u32 = 5;
const REGISTRATION_WINDOW: Duration = Duration::from_secs(3600);

/// Ist das ein eigenes Konto (nicht pr0data)?
pub fn is_own(user_id: i64) -> bool {
    user_id >= FIRST_ID
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlayerAccount {
    pub id: i64,
    pub name: String,
    pub version: u32,
}

#[derive(Debug, thiserror::Error, PartialEq)]
pub enum PlayerAccountError {
    #[error("Name: {min}–{max} Zeichen, nur Buchstaben, Ziffern, _ - .", min = NAME_LEN.start(), max = NAME_LEN.end())]
    NameInvalid,
    #[error("Diesen Namen gibt es schon")]
    NameTaken,
    #[error("Passwort: mindestens {MIN_PASSWORD} Zeichen")]
    PasswordTooShort,
    #[error("Name oder Passwort falsch")]
    BadLogin,
    #[error("Zu viele Versuche – bitte in ein paar Minuten nochmal")]
    Locked,
    #[error("Zu viele neue Konten – bitte später nochmal")]
    TooManyRegistrations,
    #[error("Anzeigename: {min}–{max} Zeichen, nur Buchstaben, Ziffern, _ - .", min = NAME_LEN.start(), max = NAME_LEN.end())]
    NickInvalid,
    #[error("Diesen Anzeigenamen gibt es schon")]
    NickTaken,
    #[error("Der Anzeigename muss sich vom Anmeldenamen unterscheiden")]
    NickIsLogin,
    #[error("Dein Anzeigename wurde von einem Admin festgelegt")]
    NickLocked,
    #[error("Der Anzeigename steht schon fest")]
    NickSet,
    /// Zeitpunkt (UTC), ab dem wieder geändert werden darf
    #[error("Anzeigename erst ab {0} (UTC) wieder änderbar")]
    NickCooldown(String),
    #[error("Konto gibt es nicht")]
    Unknown,
    #[error("Datenbankfehler: {0}")]
    Db(#[from] rusqlite::Error),
}

impl PlayerAccountError {
    /// Code fürs Frontend (übersetzt dort)
    pub fn code(&self) -> &'static str {
        match self {
            PlayerAccountError::NameInvalid => "name_invalid",
            PlayerAccountError::NameTaken => "name_taken",
            PlayerAccountError::PasswordTooShort => "password_too_short",
            PlayerAccountError::BadLogin => "login_bad",
            PlayerAccountError::Locked => "login_locked",
            PlayerAccountError::TooManyRegistrations => "too_many_registrations",
            PlayerAccountError::NickInvalid => "nick_invalid",
            PlayerAccountError::NickTaken => "nick_taken",
            PlayerAccountError::NickIsLogin => "nick_is_login",
            PlayerAccountError::NickLocked => "nick_locked",
            PlayerAccountError::NickSet => "nick_set",
            PlayerAccountError::NickCooldown(_) => "nick_cooldown",
            PlayerAccountError::Unknown => "account_unknown",
            PlayerAccountError::Db(_) => "account_failed",
        }
    }
}

fn valid_name(name: &str) -> bool {
    NAME_LEN.contains(&name.chars().count())
        && name.chars().all(|c| c.is_alphanumeric() || "_-.".contains(c))
        && !RESERVED.contains(&name.to_lowercase().as_str())
}

fn hash(password: &str) -> String {
    let mut salt = [0u8; 16];
    rand::thread_rng().fill_bytes(&mut salt);
    let salt = SaltString::encode_b64(&salt).expect("16 Byte Salz sind gültig");
    Argon2::default().hash_password(password.as_bytes(), &salt).expect("Argon2 mit Standardwerten").to_string()
}

fn check_password(password: &str) -> Result<(), PlayerAccountError> {
    let n = password.chars().count();
    if (MIN_PASSWORD..=MAX_PASSWORD).contains(&n) { Ok(()) } else { Err(PlayerAccountError::PasswordTooShort) }
}

/// Lesbares Einmal-Passwort (ohne verwechselbare Zeichen wie 0/O, 1/l)
fn temp_password() -> String {
    const CHARS: &[u8] = b"abcdefghjkmnpqrstuvwxyzABCDEFGHJKLMNPQRSTUVWXYZ23456789";
    let mut b = [0u8; 12];
    rand::thread_rng().fill_bytes(&mut b);
    b.iter().map(|x| CHARS[*x as usize % CHARS.len()] as char).collect()
}

pub struct PlayerAccounts {
    db: Mutex<Connection>,
    /// Fehlversuche je Name+IP (nicht je Name allein – sonst könnte jeder fremde Konten sperren)
    failures: Mutex<HashMap<String, (u32, Instant)>>,
    /// Neue Konten je IP
    registrations: Mutex<HashMap<String, (u32, Instant)>>,
}

impl PlayerAccounts {
    pub fn open(path: Option<&Path>) -> rusqlite::Result<Self> {
        let db = match path {
            Some(p) => Connection::open(p)?,
            None => Connection::open_in_memory()?,
        };
        db.execute_batch(
            "CREATE TABLE IF NOT EXISTS accounts (
                 id         INTEGER PRIMARY KEY,
                 name       TEXT NOT NULL UNIQUE COLLATE NOCASE,
                 hash       TEXT NOT NULL,
                 version    INTEGER NOT NULL DEFAULT 1,
                 created_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%d %H:%M:%S', 'now')),
                 pr0data_user_id INTEGER
             );",
        )?;
        // Anzeigename samt letzter Änderung und Sperre (ältere Datenbanken haben die Spalten noch nicht)
        for column in ["nick", "nick_changed_at", "nick_locked_by", "nick_locked_at"] {
            let has: bool =
                db.query_row("SELECT count(*) > 0 FROM pragma_table_info('accounts') WHERE name = ?1", [column], |r| r.get(0))?;
            if !has {
                db.execute_batch(&format!("ALTER TABLE accounts ADD COLUMN {column} TEXT"))?;
            }
        }
        db.execute_batch("CREATE UNIQUE INDEX IF NOT EXISTS accounts_nick ON accounts (nick COLLATE NOCASE)")?;
        Ok(Self { db: Mutex::new(db), failures: Mutex::new(HashMap::new()), registrations: Mutex::new(HashMap::new()) })
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, Connection> {
        self.db.lock().expect("Spielerkonten-DB vergiftet")
    }

    /// Eigenes Konto löschen (DSGVO): Name und Passwort weg, alte Sitzungen gelten nicht mehr
    pub fn delete(&self, id: i64) -> rusqlite::Result<bool> {
        Ok(self.lock().execute("DELETE FROM accounts WHERE id = ?1", [id])? > 0)
    }

    /// Neues Konto. Langsam (Argon2) – im Async-Kontext per `spawn_blocking` aufrufen.
    pub fn register(&self, name: &str, password: &str, ip: Option<&str>) -> Result<PlayerAccount, PlayerAccountError> {
        let name = name.trim();
        if !valid_name(name) {
            return Err(PlayerAccountError::NameInvalid);
        }
        check_password(password)?;
        if let Some(ip) = ip {
            let mut regs = self.registrations.lock().expect("Spielerkonten-Lock");
            regs.retain(|_, (_, since)| since.elapsed() < REGISTRATION_WINDOW);
            if regs.get(ip).is_some_and(|(n, _)| *n >= MAX_REGISTRATIONS) {
                return Err(PlayerAccountError::TooManyRegistrations);
            }
        }
        let hash = hash(password);
        let db = self.lock();
        let taken: bool = db.query_row("SELECT count(*) > 0 FROM accounts WHERE name = ?1", [name], |r| r.get(0))?;
        if taken {
            return Err(PlayerAccountError::NameTaken);
        }
        db.execute(
            "INSERT INTO accounts (id, name, hash) VALUES ((SELECT max(coalesce(max(id), 0) + 1, ?1) FROM accounts), ?2, ?3)",
            params![FIRST_ID, name, hash],
        )?;
        let id = db.last_insert_rowid();
        if let Some(ip) = ip {
            self.registrations.lock().expect("Spielerkonten-Lock").entry(ip.to_string()).or_insert((0, Instant::now())).0 += 1;
        }
        Ok(PlayerAccount { id, name: name.to_string(), version: 1 })
    }

    /// Anmelden. Langsam (Argon2) – im Async-Kontext per `spawn_blocking` aufrufen.
    pub fn login(&self, name: &str, password: &str, ip: Option<&str>) -> Result<PlayerAccount, PlayerAccountError> {
        let name = name.trim();
        let key = format!("{}|{}", name.to_lowercase(), ip.unwrap_or(""));
        {
            let mut failures = self.failures.lock().expect("Spielerkonten-Lock");
            failures.retain(|_, (_, since)| since.elapsed() < LOCKOUT);
            if failures.get(&key).is_some_and(|(n, _)| *n >= MAX_FAILURES) {
                return Err(PlayerAccountError::Locked);
            }
        }
        let row: Option<(i64, String, String, u32)> = self
            .lock()
            .query_row("SELECT id, name, hash, version FROM accounts WHERE name = ?1", [name], |r| {
                Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?))
            })
            .optional()?;
        let found = match row {
            Some((id, name, h, version)) => PasswordHash::new(&h)
                .is_ok_and(|ph| Argon2::default().verify_password(password.as_bytes(), &ph).is_ok())
                .then_some(PlayerAccount { id, name, version }),
            None => {
                // gleiche Dauer wie bei einem echten Konto – verrät nicht, welche Namen es gibt
                let _ = hash(password);
                None
            }
        };
        let mut failures = self.failures.lock().expect("Spielerkonten-Lock");
        match found {
            Some(acc) => {
                failures.remove(&key);
                Ok(acc)
            }
            None => {
                let e = failures.entry(key).or_insert((0, Instant::now()));
                e.0 += 1;
                tracing::info!("Spieler-Login fehlgeschlagen für „{name}“ ({}. Versuch)", e.0);
                Err(PlayerAccountError::BadLogin)
            }
        }
    }

    /// Passwort selbst ändern (altes Passwort nötig). Gibt die neue Version zurück – ältere Sitzungen
    /// (andere Geräte) gelten danach nicht mehr. Langsam (Argon2).
    pub fn change_password(&self, id: i64, old: &str, new: &str) -> Result<u32, PlayerAccountError> {
        check_password(new)?;
        let hash_now: Option<String> = self.lock().query_row("SELECT hash FROM accounts WHERE id = ?1", [id], |r| r.get(0)).optional()?;
        let hash_now = hash_now.ok_or(PlayerAccountError::Unknown)?;
        let ok = PasswordHash::new(&hash_now).is_ok_and(|ph| Argon2::default().verify_password(old.as_bytes(), &ph).is_ok());
        if !ok {
            return Err(PlayerAccountError::BadLogin);
        }
        let new_hash = hash(new);
        let db = self.lock();
        db.execute("UPDATE accounts SET hash = ?2, version = version + 1 WHERE id = ?1", params![id, new_hash])?;
        Ok(db.query_row("SELECT version FROM accounts WHERE id = ?1", [id], |r| r.get(0))?)
    }

    /// Passwort zurücksetzen (Dev-Panel): neues Einmal-Passwort, alte Sitzungen werden ungültig.
    /// Langsam (Argon2).
    pub fn reset_password(&self, id: i64) -> Result<(String, String), PlayerAccountError> {
        let password = temp_password();
        let hash = hash(&password);
        let db = self.lock();
        let name: Option<String> = db.query_row("SELECT name FROM accounts WHERE id = ?1", [id], |r| r.get(0)).optional()?;
        let name = name.ok_or(PlayerAccountError::Unknown)?;
        db.execute("UPDATE accounts SET hash = ?2, version = version + 1 WHERE id = ?1", params![id, hash])?;
        Ok((name, password))
    }

    /// Für die Datenauskunft: (Name, angelegt am, verknüpfte pr0data-ID)
    pub fn info(&self, id: i64) -> Option<(String, String, Option<i64>)> {
        self.lock()
            .query_row("SELECT name, created_at, pr0data_user_id FROM accounts WHERE id = ?1", [id], |r| {
                Ok((r.get(0)?, r.get(1)?, r.get(2)?))
            })
            .optional()
            .ok()
            .flatten()
    }

    /// Anzeigename; `None` = noch keiner gewählt (oder Konto gibt es nicht)
    pub fn nick(&self, id: i64) -> Option<String> {
        self.lock().query_row("SELECT nick FROM accounts WHERE id = ?1", [id], |r| r.get(0)).optional().ok().flatten().flatten()
    }

    /// Anzeigenamen festlegen: gleiche Regeln wie der Anmeldename, nicht derselbe wie der eigene Anmeldename und
    /// unter den Anzeigenamen eindeutig. Gegen Anmeldenamen anderer wird bewusst nicht geprüft – sonst verriete
    /// „gibt es schon“, welche Anmeldenamen es gibt.
    ///
    /// Das erste Wählen: nur, solange noch keiner gesetzt ist (eine zweite, ältere Verbindung darf einen inzwischen
    /// gesetzten – oder vom Admin gesperrten – Namen nicht überschreiben).
    pub fn set_nick(&self, id: i64, nick: &str) -> Result<String, PlayerAccountError> {
        self.store_nick(id, nick, true)
    }

    /// Anzeigenamen prüfen und speichern; `first` = nur, wenn noch keiner gesetzt ist
    fn store_nick(&self, id: i64, nick: &str, first: bool) -> Result<String, PlayerAccountError> {
        let nick = nick.trim();
        if !valid_name(nick) {
            return Err(PlayerAccountError::NickInvalid);
        }
        let db = self.lock();
        let login: Option<String> = db.query_row("SELECT name FROM accounts WHERE id = ?1", [id], |r| r.get(0)).optional()?;
        let login = login.ok_or(PlayerAccountError::Unknown)?;
        if login.to_lowercase() == nick.to_lowercase() {
            return Err(PlayerAccountError::NickIsLogin);
        }
        let taken: bool =
            db.query_row("SELECT count(*) > 0 FROM accounts WHERE nick = ?1 COLLATE NOCASE AND id != ?2", params![nick, id], |r| r.get(0))?;
        if taken {
            return Err(PlayerAccountError::NickTaken);
        }
        match db.execute("UPDATE accounts SET nick = ?2 WHERE id = ?1 AND (?3 = 0 OR nick IS NULL)", params![id, nick, first]) {
            Ok(0) => Err(PlayerAccountError::NickSet),
            Ok(_) => Ok(nick.to_string()),
            // gleichzeitig vergeben (eindeutiger Index)
            Err(rusqlite::Error::SqliteFailure(e, _)) if e.code == rusqlite::ErrorCode::ConstraintViolation => {
                Err(PlayerAccountError::NickTaken)
            }
            Err(e) => Err(e.into()),
        }
    }

    /// Anzeigenamen zurücksetzen (Dev-Panel) – der Spieler wählt beim nächsten Verbinden einen neuen; eine Sperre fällt weg
    pub fn clear_nick(&self, id: i64) -> rusqlite::Result<bool> {
        Ok(self.lock().execute(
            "UPDATE accounts SET nick = NULL, nick_locked_by = NULL, nick_locked_at = NULL WHERE id = ?1 AND nick IS NOT NULL",
            [id],
        )? > 0)
    }

    /// Der Spieler ändert seinen Anzeigenamen selbst: nicht gesperrt, letzte Änderung lange genug her
    pub fn change_nick(&self, id: i64, nick: &str) -> Result<String, PlayerAccountError> {
        if self.nick_lock(id).is_some() {
            return Err(PlayerAccountError::NickLocked);
        }
        if let Some(until) = self.nick_cooldown_until(id) {
            return Err(PlayerAccountError::NickCooldown(until));
        }
        let nick = self.store_nick(id, nick, false)?;
        self.lock().execute("UPDATE accounts SET nick_changed_at = strftime('%Y-%m-%d %H:%M:%S', 'now') WHERE id = ?1", [id])?;
        Ok(nick)
    }

    /// Ein Admin setzt den Anzeigenamen; `lock_by` = sperren (der Spieler kann ihn nicht mehr ändern), sonst frei
    pub fn admin_set_nick(&self, id: i64, nick: &str, lock_by: Option<&str>) -> Result<String, PlayerAccountError> {
        let nick = self.store_nick(id, nick, false)?;
        self.set_lock_columns(id, lock_by)?;
        Ok(nick)
    }

    /// Anzeigenamen sperren (`Some(admin)`) oder freigeben; `false` = kein Anzeigename da
    pub fn set_nick_lock(&self, id: i64, by: Option<&str>) -> rusqlite::Result<bool> {
        if self.nick(id).is_none() {
            return Ok(false);
        }
        self.set_lock_columns(id, by)?;
        Ok(true)
    }

    fn set_lock_columns(&self, id: i64, by: Option<&str>) -> rusqlite::Result<()> {
        self.lock().execute(
            "UPDATE accounts SET nick_locked_by = ?2,
                    nick_locked_at = CASE WHEN ?2 IS NULL THEN NULL ELSE strftime('%Y-%m-%d %H:%M:%S', 'now') END
              WHERE id = ?1",
            params![id, by],
        )?;
        Ok(())
    }

    /// Sperre des Anzeigenamens: (von wem, wann)
    pub fn nick_lock(&self, id: i64) -> Option<(String, String)> {
        self.lock()
            .query_row("SELECT nick_locked_by, nick_locked_at FROM accounts WHERE id = ?1 AND nick_locked_by IS NOT NULL", [id], |r| {
                Ok((r.get(0)?, r.get(1)?))
            })
            .optional()
            .ok()
            .flatten()
    }

    /// Ab wann (UTC) der Spieler wieder ändern darf; `None` = jetzt schon
    pub fn nick_cooldown_until(&self, id: i64) -> Option<String> {
        self.lock()
            .query_row(
                "SELECT datetime(nick_changed_at, ?2) FROM accounts
                  WHERE id = ?1 AND nick_changed_at IS NOT NULL AND datetime(nick_changed_at, ?2) > datetime('now')",
                params![id, format!("+{NICK_COOLDOWN_DAYS} days")],
                |r| r.get(0),
            )
            .optional()
            .ok()
            .flatten()
    }

    /// Aktuelle Version (für die Prüfung von Sitzungen); `None` = Konto gibt es nicht
    pub fn version(&self, id: i64) -> Option<u32> {
        self.lock().query_row("SELECT version FROM accounts WHERE id = ?1", [id], |r| r.get(0)).optional().ok().flatten()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nick_rules() {
        let a = PlayerAccounts::open(None).unwrap();
        let anna = a.register("anna_login", "geheim123", None).unwrap();
        let bob = a.register("bob_login", "geheim123", None).unwrap();
        assert_eq!(a.nick(anna.id), None);
        assert_eq!(a.set_nick(anna.id, "ANNA_LOGIN"), Err(PlayerAccountError::NickIsLogin));
        assert_eq!(a.set_nick(anna.id, "x"), Err(PlayerAccountError::NickInvalid));
        assert_eq!(a.set_nick(anna.id, "admin"), Err(PlayerAccountError::NickInvalid));
        assert_eq!(a.set_nick(anna.id, " Sternenkind "), Ok("Sternenkind".into()));
        assert_eq!(a.set_nick(bob.id, "sternenkind"), Err(PlayerAccountError::NickTaken), "Groß-/Kleinschreibung egal");
        // fremder Anmeldename als Anzeigename verrät nichts – erlaubt
        assert_eq!(a.set_nick(bob.id, "anna_login"), Ok("anna_login".into()));
        // Anmelden bleibt beim Anmeldenamen
        assert_eq!(a.login("anna_login", "geheim123", None).unwrap().id, anna.id);
        assert!(a.clear_nick(anna.id).unwrap());
        assert_eq!(a.nick(anna.id), None);
        assert_eq!(a.set_nick(bob.id, "Sternenkind"), Err(PlayerAccountError::NickSet), "erstes Wählen nur ohne Namen");
        assert_eq!(a.change_nick(bob.id, "Sternenkind"), Ok("Sternenkind".into()), "nach dem Zurücksetzen frei");
    }

    #[test]
    fn nick_change_has_a_cooldown_and_admin_lock_blocks_it() {
        let a = PlayerAccounts::open(None).unwrap();
        let id = a.register("login_x", "geheim123", None).unwrap().id;
        a.set_nick(id, "Erster").unwrap();
        // das erste Wählen zählt nicht: gleich ändern geht, danach Sperrfrist
        assert_eq!(a.nick_cooldown_until(id), None);
        assert_eq!(a.change_nick(id, "Zweiter"), Ok("Zweiter".into()));
        let until = a.nick_cooldown_until(id).expect("Sperrfrist");
        assert_eq!(a.change_nick(id, "Dritter"), Err(PlayerAccountError::NickCooldown(until)));
        // Frist abgelaufen (8 Tage her)
        a.lock().execute("UPDATE accounts SET nick_changed_at = datetime('now', '-8 days') WHERE id = ?1", [id]).unwrap();
        assert_eq!(a.change_nick(id, "Dritter"), Ok("Dritter".into()));
        // Admin setzt und sperrt: der Spieler kann nicht mehr ändern, auch ohne Frist
        a.lock().execute("UPDATE accounts SET nick_changed_at = NULL WHERE id = ?1", [id]).unwrap();
        assert_eq!(a.admin_set_nick(id, "Ordentlich", Some("admin")), Ok("Ordentlich".into()));
        assert_eq!(a.nick_lock(id).map(|(by, _)| by), Some("admin".into()));
        assert_eq!(a.change_nick(id, "Quatsch"), Err(PlayerAccountError::NickLocked));
        assert!(a.set_nick_lock(id, None).unwrap());
        assert_eq!(a.change_nick(id, "Wieder_frei"), Ok("Wieder_frei".into()));
        // Zurücksetzen hebt eine Sperre auf
        a.set_nick_lock(id, Some("admin")).unwrap();
        a.clear_nick(id).unwrap();
        assert_eq!(a.nick_lock(id), None);
    }

    #[test]
    fn register_login_and_rules() {
        let a = PlayerAccounts::open(None).unwrap();
        let anna = a.register(" Anna ", "geheim123", None).unwrap();
        assert_eq!((anna.id, anna.name.as_str(), anna.version), (FIRST_ID, "Anna", 1));
        assert_eq!(a.register("Bob", "geheim123", None).unwrap().id, FIRST_ID + 1);
        assert_eq!(a.register("anna", "geheim123", None), Err(PlayerAccountError::NameTaken), "Groß-/Kleinschreibung egal");
        assert_eq!(a.register("ab", "geheim123", None), Err(PlayerAccountError::NameInvalid));
        assert_eq!(a.register("Hans Wurst", "geheim123", None), Err(PlayerAccountError::NameInvalid), "keine Leerzeichen");
        assert_eq!(a.register("Admin", "geheim123", None), Err(PlayerAccountError::NameInvalid), "reserviert");
        assert_eq!(a.register("Carl", "kurz", None), Err(PlayerAccountError::PasswordTooShort));
        assert!(a.register("Jürgen_2.0", "geheim123", None).is_ok(), "Umlaute, _ und . erlaubt");

        assert_eq!(a.login("ANNA", "geheim123", None).unwrap().id, FIRST_ID);
        assert_eq!(a.login("Anna", "falsch!!!", None), Err(PlayerAccountError::BadLogin));
        assert_eq!(a.login("Niemand", "geheim123", None), Err(PlayerAccountError::BadLogin));
        assert!(is_own(FIRST_ID) && !is_own(1001));
    }

    #[test]
    fn lockout_is_per_name_and_ip() {
        let a = PlayerAccounts::open(None).unwrap();
        a.register("Anna", "geheim123", None).unwrap();
        for _ in 0..MAX_FAILURES {
            assert_eq!(a.login("Anna", "falsch!!!", Some("1.2.3.4")), Err(PlayerAccountError::BadLogin));
        }
        assert_eq!(a.login("Anna", "geheim123", Some("1.2.3.4")), Err(PlayerAccountError::Locked));
        assert!(a.login("Anna", "geheim123", Some("5.6.7.8")).is_ok(), "andere IP nicht gesperrt");
    }

    #[test]
    fn registrations_limited_per_ip() {
        let a = PlayerAccounts::open(None).unwrap();
        for i in 0..MAX_REGISTRATIONS {
            a.register(&format!("Spieler{i}"), "geheim123", Some("1.2.3.4")).unwrap();
        }
        assert_eq!(a.register("Noch1", "geheim123", Some("1.2.3.4")), Err(PlayerAccountError::TooManyRegistrations));
        assert!(a.register("Noch1", "geheim123", Some("5.6.7.8")).is_ok());
    }

    #[test]
    fn change_password_needs_old_one() {
        let a = PlayerAccounts::open(None).unwrap();
        let anna = a.register("Anna", "geheim123", None).unwrap();
        assert_eq!(a.change_password(anna.id, "falsch!!!", "neues-pw-1"), Err(PlayerAccountError::BadLogin));
        assert_eq!(a.change_password(anna.id, "geheim123", "kurz"), Err(PlayerAccountError::PasswordTooShort));
        assert_eq!(a.change_password(anna.id, "geheim123", "neues-pw-1"), Ok(2));
        assert!(a.login("Anna", "neues-pw-1", None).is_ok());
        assert_eq!(a.change_password(42, "x", "neues-pw-1"), Err(PlayerAccountError::Unknown));
    }

    #[test]
    fn reset_password_bumps_version() {
        let a = PlayerAccounts::open(None).unwrap();
        let anna = a.register("Anna", "geheim123", None).unwrap();
        let (name, pw) = a.reset_password(anna.id).unwrap();
        assert_eq!(name, "Anna");
        assert_eq!(pw.len(), 12);
        assert_eq!(a.version(anna.id), Some(2));
        assert_eq!(a.login("Anna", "geheim123", None), Err(PlayerAccountError::BadLogin));
        assert_eq!(a.login("Anna", &pw, None).unwrap().version, 2);
        assert_eq!(a.reset_password(42), Err(PlayerAccountError::Unknown));
        assert_eq!(a.version(42), None);
    }
}
