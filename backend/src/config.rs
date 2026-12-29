//! Konfiguration. Strikt getrennt:
//! - `Config`: nicht geheime Einstellungen aus ENV
//! - `Secrets`: nur aus Dateien (`<NAME>_FILE`, z.B. Docker/Swarm Secrets unter `/run/secrets/`)
//!
//! Spielregeln (max_score usw.) kommen NICHT von hier, sondern von pr0data (`/api/getsettings`).

use std::fmt;
use std::time::Duration;

/// Geheimer Wert. `Debug`/`Display` zeigen nie den Inhalt.
#[derive(Clone)]
pub struct Secret(String);

impl Secret {
    pub fn new(value: impl Into<String>) -> Self {
        Self(value.into())
    }

    pub fn expose(&self) -> &str {
        &self.0
    }
}

impl fmt::Debug for Secret {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Secret(***)")
    }
}

#[derive(Debug, Clone)]
pub struct Secrets {
    /// Server-Schlüssel für pr0data (`X-ARENA-KEY`)
    pub pr0data_api_key: Secret,
    /// HS256-Secret, mit dem pr0data die Login-JWTs signiert
    pub jwt_secret: Secret,
    /// Token für `/admin/*`
    pub admin_token: Secret,
    /// Schlüssel, mit dem pr0data Ergebnisse abholt (`/api/export/*`); fehlt → Export aus
    pub export_api_key: Option<Secret>,
}

#[derive(Debug, Clone)]
pub struct Config {
    pub host: String,
    pub port: u16,
    pub api_base_url: String,
    /// Erlaubte Browser-Origin für die WebSocket-Verbindung (leer = alle, nur für Entwicklung)
    pub allowed_origin: Option<String>,
    pub ping_interval: Duration,
    pub pong_timeout: Duration,
    /// Wie lange eine Sitzung nach dem Verbindungsabbruch wiederaufnehmbar ist
    pub session_ttl: Duration,
    /// Wie lange ein getrennter Spieler Zeit hat, bevor er das Spiel verliert
    pub disconnect_grace: Duration,
    /// Spiel ohne jede Aktion wird nach dieser Zeit beendet
    pub idle_timeout: Duration,
    /// Verzögerung, bevor ein Bot handelt (wirkt natürlicher)
    pub bot_delay: Duration,
    /// Mindestabstand zwischen teuren Anfragen eines Clients (lösen pr0data-Aufrufe aus)
    pub expensive_cooldown: Duration,
    /// Dev-Panel unter /dev (`DEV_PANEL=1`); Zugang mit dem Admin-Token
    pub dev_panel: bool,
    /// Ordner für Live-Assets aus dem Dev-Panel (`ASSETS_DIR`); ohne = aus
    pub assets_dir: Option<String>,
    /// Ordner für Änderungsprotokoll, Patchnotes und Admin-Konten des Dev-Panels (`DATA_DIR`); ohne = nur im Speicher
    pub data_dir: Option<String>,
    /// Öffentliche Adresse des Test-Admins der devapi (`TESTADMIN_URL`, z.B. https://dev.example.org/admin)
    pub testadmin_url: Option<String>,
    /// Karten-Repo (`cards.json` + Bilder) mit allen Karten (`CARDS_DIR`): Katalog für Draft und Dev-Panel, Sammlung eigener Konten
    pub cards_dir: Option<String>,
    /// Eigene Konten mit Name + Passwort erlauben (`OWN_LOGIN=1`, braucht `CARDS_DIR`); aus = nur pr0data-Login
    pub own_login: bool,
}

#[derive(Debug, thiserror::Error)]
pub enum ConfigError {
    #[error("{0} fehlt – Secrets werden nur aus Dateien gelesen ({0}_FILE=/run/secrets/...)")]
    MissingSecret(String),
    #[error("{name}_FILE ({path}) nicht lesbar: {err}")]
    UnreadableSecret { name: String, path: String, err: std::io::Error },
    #[error("{0} ist leer")]
    EmptySecret(String),
    #[error("{name}: ungültiger Wert „{value}“")]
    Invalid { name: String, value: String },
}

fn var(name: &str) -> Option<String> {
    std::env::var(name).ok().filter(|v| !v.trim().is_empty())
}

fn parse<T: std::str::FromStr>(name: &str, default: T) -> Result<T, ConfigError> {
    match var(name) {
        None => Ok(default),
        Some(v) => v.trim().parse().map_err(|_| ConfigError::Invalid { name: name.into(), value: v }),
    }
}

fn secs(name: &str, default: u64) -> Result<Duration, ConfigError> {
    parse(name, default).map(Duration::from_secs)
}

impl Config {
    pub fn from_env() -> Result<Self, ConfigError> {
        Ok(Self {
            host: var("HOST").unwrap_or_else(|| "0.0.0.0".into()),
            port: parse("PORT", 8080)?,
            api_base_url: var("API_BASE_URL").unwrap_or_else(|| "https://tcg.pr0data.com".into()),
            allowed_origin: var("ALLOWED_ORIGIN"),
            ping_interval: secs("PING_INTERVAL_SECS", 20)?,
            pong_timeout: secs("PONG_TIMEOUT_SECS", 45)?,
            session_ttl: secs("SESSION_TTL_SECS", 12 * 3600)?,
            disconnect_grace: secs("DISCONNECT_GRACE_SECS", 90)?,
            idle_timeout: secs("IDLE_TIMEOUT_SECS", 15 * 60)?,
            bot_delay: Duration::from_millis(parse("BOT_DELAY_MS", 900)?),
            expensive_cooldown: Duration::from_millis(parse("EXPENSIVE_COOLDOWN_MS", 800)?),
            dev_panel: parse::<u8>("DEV_PANEL", 0)? == 1,
            assets_dir: var("ASSETS_DIR"),
            data_dir: var("DATA_DIR"),
            testadmin_url: var("TESTADMIN_URL"),
            cards_dir: var("CARDS_DIR"),
            own_login: parse::<u8>("OWN_LOGIN", 0)? == 1,
        })
    }

    /// Dürfen sich eigene Konten anmelden? Ohne Karten-Repo hätten sie keine Karten.
    pub fn own_accounts(&self) -> bool {
        self.own_login && self.cards_dir.is_some()
    }

    pub fn address(&self) -> String {
        format!("{}:{}", self.host, self.port)
    }
}

impl Secrets {
    pub fn from_files() -> Result<Self, ConfigError> {
        Ok(Self {
            pr0data_api_key: read_secret("PR0DATA_API_KEY")?,
            jwt_secret: read_secret("JWT_SECRET")?,
            admin_token: read_secret("ADMIN_TOKEN")?,
            export_api_key: match read_secret("EXPORT_API_KEY") {
                Err(ConfigError::MissingSecret(_)) => None,
                other => Some(other?),
            },
        })
    }
}

/// Liest `<NAME>_FILE`. Absichtlich KEIN Fallback auf eine Klartext-Variable `<NAME>`.
fn read_secret(name: &str) -> Result<Secret, ConfigError> {
    let file_var = format!("{name}_FILE");
    let path = var(&file_var).ok_or_else(|| ConfigError::MissingSecret(name.into()))?;
    let value =
        std::fs::read_to_string(&path).map_err(|err| ConfigError::UnreadableSecret { name: name.into(), path: path.clone(), err })?;
    let value = value.trim();
    if value.is_empty() {
        return Err(ConfigError::EmptySecret(file_var));
    }
    Ok(Secret::new(value))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn secret_is_never_printed() {
        let s = Secret::new("super-geheim");
        assert!(!format!("{s:?}").contains("geheim"));
        let all = Secrets { pr0data_api_key: s.clone(), jwt_secret: s.clone(), admin_token: s.clone(), export_api_key: Some(s) };
        assert!(!format!("{all:?}").contains("geheim"));
    }
}
