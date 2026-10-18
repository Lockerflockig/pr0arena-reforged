//! Admin-Konten für Dev-Panel und Test-Admin (devapi): Name, Passwort (Argon2), Rechte je Bereich.
//! Superadmins dürfen alles und verwalten die Konten. Notzugang: Benutzer `superadmin` mit dem
//! Admin-Token als Passwort (zum Einrichten und falls man sich aussperrt).
//!
//! Gespeichert in `DATA_DIR/accounts.json`; Sitzungen und Übergabe-Tickets nur im Speicher.

use std::collections::{BTreeSet, HashMap};
use std::path::PathBuf;
use std::sync::{Mutex, RwLock};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use argon2::Argon2;
use argon2::password_hash::{PasswordHash, PasswordHasher, PasswordVerifier, SaltString};
use rand::RngCore;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

/// Rechte je Bereich (Kennung, Beschriftung)
pub const RIGHTS: &[(&str, &str)] = &[
    ("settings", "Einstellungen & Balancing"),
    ("assets", "Assets (Musik, Sounds, Hintergrund)"),
    ("patchnotes", "Patchnotes"),
    ("testadmin", "Test-Admin (Spiele, Spieler, Karten, Historie)"),
    ("tickets", "Tickets (Meldungen von Spielern)"),
    ("integrity", "Integrität (Verdachtsfälle, markierte Konten)"),
    ("cardbacks", "Shop & Dunkle Materie"),
    ("games", "Laufende Spiele & Spielerliste"),
];
/// Notzugang mit dem Admin-Token
pub const TOKEN_USER: &str = "superadmin";

const SESSION_TTL: Duration = Duration::from_secs(12 * 3600);
const TICKET_TTL: Duration = Duration::from_secs(60);
const MAX_FAILURES: u32 = 5;
const LOCKOUT: Duration = Duration::from_secs(10 * 60);
const MIN_PASSWORD: usize = 10;

#[derive(Debug, Clone, Serialize, Deserialize)]
struct Account {
    username: String,
    hash: String,
    #[serde(default)]
    rights: BTreeSet<String>,
    #[serde(default)]
    superadmin: bool,
    #[serde(default)]
    disabled: bool,
    #[serde(default)]
    created_at: u64,
}

/// Angemeldeter Admin
#[derive(Debug, Clone, Serialize)]
pub struct Principal {
    pub username: String,
    pub superadmin: bool,
    pub rights: BTreeSet<String>,
}

impl Principal {
    pub fn can(&self, right: &str) -> bool {
        self.superadmin || self.rights.contains(right)
    }

    fn token_superadmin() -> Self {
        Self { username: TOKEN_USER.into(), superadmin: true, rights: RIGHTS.iter().map(|(r, _)| r.to_string()).collect() }
    }
}

#[derive(Debug, thiserror::Error)]
pub enum AccountError {
    #[error("Name oder Passwort falsch")]
    BadLogin,
    #[error("Zu viele Fehlversuche – bitte in ein paar Minuten erneut")]
    Locked,
    #[error("{0}")]
    Invalid(String),
    #[error("Konto {0} nicht gefunden")]
    NotFound(String),
    #[error("Speicherfehler: {0}")]
    Io(#[from] std::io::Error),
}

/// Änderungen an einem Konto (nur gesetzte Felder werden geändert)
#[derive(Debug, Default, Deserialize)]
pub struct AccountUpdate {
    pub password: Option<String>,
    pub rights: Option<BTreeSet<String>>,
    pub superadmin: Option<bool>,
    pub disabled: Option<bool>,
}

pub struct Accounts {
    path: Option<PathBuf>,
    list: RwLock<Vec<Account>>,
    sessions: Mutex<HashMap<String, (String, Instant)>>,
    tickets: Mutex<HashMap<String, (String, Instant)>>,
    failures: Mutex<HashMap<String, (u32, Instant)>>,
}

fn random_id() -> String {
    let mut b = [0u8; 24];
    rand::thread_rng().fill_bytes(&mut b);
    b.iter().map(|x| format!("{x:02x}")).collect()
}

fn now_secs() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

fn hash_password(password: &str) -> Result<String, AccountError> {
    if password.chars().count() < MIN_PASSWORD {
        return Err(AccountError::Invalid(format!("Passwort mit mindestens {MIN_PASSWORD} Zeichen")));
    }
    let mut salt = [0u8; 16];
    rand::thread_rng().fill_bytes(&mut salt);
    let salt = SaltString::encode_b64(&salt).map_err(|e| AccountError::Invalid(e.to_string()))?;
    Argon2::default().hash_password(password.as_bytes(), &salt).map(|h| h.to_string()).map_err(|e| AccountError::Invalid(e.to_string()))
}

fn check_rights(rights: &BTreeSet<String>) -> Result<(), AccountError> {
    match rights.iter().find(|r| !RIGHTS.iter().any(|(k, _)| k == r)) {
        Some(r) => Err(AccountError::Invalid(format!("unbekanntes Recht „{r}“"))),
        None => Ok(()),
    }
}

impl Accounts {
    pub fn open(path: Option<PathBuf>) -> Self {
        let mut list = Vec::new();
        if let Some(p) = &path {
            match std::fs::read_to_string(p) {
                Ok(text) => match serde_json::from_str(&text) {
                    Ok(l) => list = l,
                    Err(e) => tracing::error!("Admin-Konten {} ungültig ({e}) – nur Notzugang aktiv", p.display()),
                },
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
                Err(e) => tracing::error!("Admin-Konten {} nicht lesbar ({e})", p.display()),
            }
        }
        Self {
            path,
            list: RwLock::new(list),
            sessions: Mutex::new(HashMap::new()),
            tickets: Mutex::new(HashMap::new()),
            failures: Mutex::new(HashMap::new()),
        }
    }

    pub fn persistent(&self) -> bool {
        self.path.is_some()
    }

    fn save(&self, list: &[Account]) -> Result<(), AccountError> {
        if let Some(p) = &self.path {
            let tmp = p.with_extension("tmp");
            std::fs::write(&tmp, serde_json::to_string_pretty(list).expect("JSON serialisierbar"))?;
            std::fs::rename(&tmp, p)?;
        }
        Ok(())
    }

    /// Aktueller Stand eines Kontos (Rechte gelten sofort, gesperrte/gelöschte Konten sind weg)
    pub fn principal(&self, username: &str) -> Option<Principal> {
        if username == TOKEN_USER {
            return Some(Principal::token_superadmin());
        }
        let list = self.list.read().expect("accounts lock");
        list.iter().find(|a| a.username == username && !a.disabled).map(|a| Principal {
            username: a.username.clone(),
            superadmin: a.superadmin,
            rights: a.rights.clone(),
        })
    }

    /// Anmelden. Langsam (Argon2) – im Async-Kontext über `crate::hashing::run` aufrufen.
    /// Fehlversuche zählen je Name **und IP**: Wer von woanders falsch rät, sperrt den echten Admin nicht aus.
    pub fn verify(&self, username: &str, password: &str, admin_token: &str, ip: Option<&str>) -> Result<Principal, AccountError> {
        let key = format!("{}|{}", username.trim().to_lowercase(), ip.unwrap_or(""));
        {
            let mut failures = self.failures.lock().expect("accounts lock");
            failures.retain(|_, (_, since)| since.elapsed() < LOCKOUT);
            if failures.get(&key).is_some_and(|(n, _)| *n >= MAX_FAILURES) {
                return Err(AccountError::Locked);
            }
        }
        let ok = if username == TOKEN_USER {
            crate::constant_time_eq(password.as_bytes(), admin_token.as_bytes())
        } else {
            let hash =
                self.list.read().expect("accounts lock").iter().find(|a| a.username == username && !a.disabled).map(|a| a.hash.clone());
            match hash {
                Some(h) => PasswordHash::new(&h).is_ok_and(|ph| Argon2::default().verify_password(password.as_bytes(), &ph).is_ok()),
                None => {
                    // gleiche Dauer wie bei einem echten Konto – verrät nicht, welche Namen es gibt
                    let _ = hash_password("x".repeat(MIN_PASSWORD).as_str());
                    false
                }
            }
        };
        let mut failures = self.failures.lock().expect("accounts lock");
        if ok {
            failures.remove(&key);
            self.principal(username).ok_or(AccountError::BadLogin)
        } else {
            let e = failures.entry(key).or_insert((0, Instant::now()));
            e.0 += 1;
            tracing::warn!("Admin-Login fehlgeschlagen für „{username}“ ({}. Versuch)", e.0);
            Err(AccountError::BadLogin)
        }
    }

    /// Kontenliste ohne Passwörter
    pub fn view(&self) -> Value {
        let list = self.list.read().expect("accounts lock");
        Value::Array(
            list.iter()
                .map(|a| {
                    json!({ "username": a.username, "rights": a.rights, "superadmin": a.superadmin,
                            "disabled": a.disabled, "created_at": a.created_at })
                })
                .collect(),
        )
    }

    pub fn create(&self, username: &str, password: &str, rights: BTreeSet<String>, superadmin: bool) -> Result<(), AccountError> {
        let name = username.trim();
        let valid = (2..=30).contains(&name.len()) && name.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.'));
        if !valid {
            return Err(AccountError::Invalid("Name: 2–30 Zeichen, Buchstaben, Ziffern, _ - .".into()));
        }
        if name.eq_ignore_ascii_case(TOKEN_USER) {
            return Err(AccountError::Invalid(format!("„{TOKEN_USER}“ ist für den Notzugang reserviert")));
        }
        check_rights(&rights)?;
        let hash = hash_password(password)?;
        let mut list = self.list.write().expect("accounts lock");
        if list.iter().any(|a| a.username.eq_ignore_ascii_case(name)) {
            return Err(AccountError::Invalid("Name schon vergeben".into()));
        }
        let mut next = list.clone();
        next.push(Account { username: name.into(), hash, rights, superadmin, disabled: false, created_at: now_secs() });
        self.save(&next)?;
        *list = next;
        Ok(())
    }

    pub fn update(&self, username: &str, upd: AccountUpdate) -> Result<(), AccountError> {
        let hash = upd.password.as_deref().map(hash_password).transpose()?;
        if let Some(r) = &upd.rights {
            check_rights(r)?;
        }
        let mut list = self.list.write().expect("accounts lock");
        let mut next = list.clone();
        let a = next.iter_mut().find(|a| a.username == username).ok_or_else(|| AccountError::NotFound(username.into()))?;
        if let Some(h) = hash {
            a.hash = h;
        }
        if let Some(r) = upd.rights {
            a.rights = r;
        }
        if let Some(s) = upd.superadmin {
            a.superadmin = s;
        }
        if let Some(d) = upd.disabled {
            a.disabled = d;
        }
        self.save(&next)?;
        *list = next;
        Ok(())
    }

    pub fn delete(&self, username: &str) -> Result<(), AccountError> {
        let mut list = self.list.write().expect("accounts lock");
        let next: Vec<Account> = list.iter().filter(|a| a.username != username).cloned().collect();
        if next.len() == list.len() {
            return Err(AccountError::NotFound(username.into()));
        }
        self.save(&next)?;
        *list = next;
        self.sessions.lock().expect("accounts lock").retain(|_, (u, _)| u != username);
        Ok(())
    }

    // ---------- Sitzungen ----------

    pub fn start_session(&self, username: &str) -> String {
        let id = random_id();
        let mut s = self.sessions.lock().expect("accounts lock");
        s.retain(|_, (_, at)| at.elapsed() < SESSION_TTL);
        s.insert(id.clone(), (username.into(), Instant::now()));
        id
    }

    pub fn session(&self, id: &str) -> Option<Principal> {
        let username = {
            let s = self.sessions.lock().expect("accounts lock");
            s.get(id).filter(|(_, at)| at.elapsed() < SESSION_TTL).map(|(u, _)| u.clone())?
        };
        self.principal(&username)
    }

    pub fn end_session(&self, id: &str) {
        self.sessions.lock().expect("accounts lock").remove(id);
    }

    // ---------- Übergabe zwischen Dev-Panel und Test-Admin ----------

    /// Einmal-Ticket (60 s) für die Anmeldung im jeweils anderen Panel
    pub fn issue_ticket(&self, username: &str) -> Option<String> {
        self.principal(username)?;
        let id = random_id();
        let mut t = self.tickets.lock().expect("accounts lock");
        t.retain(|_, (_, at)| at.elapsed() < TICKET_TTL);
        t.insert(id.clone(), (username.into(), Instant::now()));
        Some(id)
    }

    pub fn redeem_ticket(&self, id: &str) -> Option<Principal> {
        let (username, at) = self.tickets.lock().expect("accounts lock").remove(id)?;
        (at.elapsed() < TICKET_TTL).then(|| self.principal(&username)).flatten()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn store() -> (Accounts, PathBuf) {
        let path = std::env::temp_dir().join(format!("pr0arena-accounts-{}-{}.json", std::process::id(), rand::random::<u32>()));
        (Accounts::open(Some(path.clone())), path)
    }

    #[test]
    fn login_rights_and_persistence() {
        let (acc, path) = store();
        let rights: BTreeSet<String> = ["assets".to_string()].into();
        assert!(acc.create("anna", "kurz", rights.clone(), false).is_err(), "Passwort zu kurz");
        assert!(acc.create(TOKEN_USER, "langespasswort", rights.clone(), false).is_err(), "reserviert");
        assert!(acc.create("anna", "x", ["zaubern".to_string()].into(), false).is_err());
        acc.create("anna", "geheimgeheim", rights.clone(), false).unwrap();
        assert!(acc.create("Anna", "geheimgeheim", rights, false).is_err(), "Name doppelt");

        let p = acc.verify("anna", "geheimgeheim", "token", None).unwrap();
        assert!(p.can("assets") && !p.can("settings") && !p.superadmin);
        assert!(matches!(acc.verify("anna", "falsch", "token", None), Err(AccountError::BadLogin)));
        assert!(acc.verify(TOKEN_USER, "token", "token", None).unwrap().superadmin, "Notzugang");

        let reopened = Accounts::open(Some(path.clone()));
        assert!(reopened.verify("anna", "geheimgeheim", "token", None).is_ok(), "überlebt Neustart");
        reopened.update("anna", AccountUpdate { disabled: Some(true), ..Default::default() }).unwrap();
        assert!(reopened.principal("anna").is_none(), "gesperrt");
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn lockout_after_failures() {
        let (acc, path) = store();
        acc.create("ben", "geheimgeheim", BTreeSet::new(), false).unwrap();
        for _ in 0..MAX_FAILURES {
            let _ = acc.verify("ben", "falsch", "t", Some("6.6.6.6"));
        }
        assert!(matches!(acc.verify("ben", "geheimgeheim", "t", Some("6.6.6.6")), Err(AccountError::Locked)));
        // von einer anderen IP aus geht es weiter (sonst könnte jeder Admins dauerhaft aussperren)
        assert!(acc.verify("ben", "geheimgeheim", "t", Some("1.2.3.4")).is_ok());
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn sessions_and_tickets() {
        let (acc, path) = store();
        acc.create("cara", "geheimgeheim", ["testadmin".to_string()].into(), false).unwrap();
        let sid = acc.start_session("cara");
        assert_eq!(acc.session(&sid).unwrap().username, "cara");
        let ticket = acc.issue_ticket("cara").unwrap();
        assert_eq!(acc.redeem_ticket(&ticket).unwrap().username, "cara");
        assert!(acc.redeem_ticket(&ticket).is_none(), "nur einmal");
        assert!(acc.issue_ticket("gibtsnicht").is_none());
        acc.delete("cara").unwrap();
        assert!(acc.session(&sid).is_none(), "Konto weg → Sitzung weg");
        let _ = std::fs::remove_file(path);
    }
}
