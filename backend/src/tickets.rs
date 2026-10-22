//! Meldungen von Spielern (Fehler, Spieler melden, Sonstiges) – Warteschlange im Dev-Panel.
//! SQLite in `DATA_DIR/tickets.sqlite` (ohne `DATA_DIR` im Speicher).
//! Spieler sehen ihre eigenen Meldungen mit Status und Antwort (`reply`), nicht die interne Notiz.
//! Screenshots (höchstens [`MAX_IMAGES`]) liegen als Dateien in `DATA_DIR/ticket_images` (`<Meldung>-<n>.<ext>`);
//! der Client verkleinert sie vorher (und entfernt dabei Metadaten wie den Aufnahmeort).

use std::path::Path;
use std::sync::Mutex;

use rusqlite::{Connection, OptionalExtension, params};
use serde::{Deserialize, Serialize};

pub const MAX_TEXT_CHARS: usize = 2000;
pub const MIN_TEXT_CHARS: usize = 10;
pub const MAX_NAME_CHARS: usize = 40;
/// Höchstens so viele Meldungen pro Spieler und Stunde
pub const MAX_PER_HOUR: u32 = 5;
/// Screenshots je Meldung
pub const MAX_IMAGES: usize = 3;
/// Größe je Screenshot (nach dem Verkleinern im Browser)
pub const MAX_IMAGE_BYTES: usize = 1536 * 1024;

/// Screenshot prüfen: PNG, JPEG oder WebP, nicht zu groß. Gibt die Endung zurück.
pub fn image_ext(bytes: &[u8]) -> Option<&'static str> {
    if bytes.len() > MAX_IMAGE_BYTES {
        return None;
    }
    match crate::assets::sniff(bytes) {
        Some((crate::assets::Kind::Image, ext)) if ["png", "jpg", "webp"].contains(&ext) => Some(ext),
        _ => None,
    }
}

/// Gültiger Dateiname eines Screenshots (`12-0.jpg`) – schützt vor Pfaden von außen
pub fn is_image_name(name: &str) -> bool {
    let Some((stem, ext)) = name.split_once('.') else { return false };
    let Some((id, n)) = stem.split_once('-') else { return false };
    ["png", "jpg", "webp"].contains(&ext)
        && !id.is_empty()
        && id.chars().all(|c| c.is_ascii_digit())
        && n.len() == 1
        && n.chars().all(|c| c.is_ascii_digit())
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "snake_case")]
pub enum TicketCategory {
    /// Fehler im Spiel
    Bug,
    /// Spieler melden (unfaires Verhalten, Verdacht auf Mehrfach-Accounts …)
    Player,
    Other,
}

impl TicketCategory {
    fn as_str(self) -> &'static str {
        match self {
            TicketCategory::Bug => "bug",
            TicketCategory::Player => "player",
            TicketCategory::Other => "other",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "snake_case")]
pub enum TicketStatus {
    Open,
    InProgress,
    Closed,
}

impl TicketStatus {
    fn as_str(self) -> &'static str {
        match self {
            TicketStatus::Open => "open",
            TicketStatus::InProgress => "in_progress",
            TicketStatus::Closed => "closed",
        }
    }
}

/// Was der Client mitschickt; Spieler, Zeit und laufendes Spiel ergänzt der Server.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
pub struct TicketContext {
    /// Bildschirm, z.B. „lobby“, „game“, „decks“
    #[serde(default)]
    pub screen: String,
    /// Browser (gekürzt)
    #[serde(default)]
    pub user_agent: String,
}

/// Neue Meldung, wie sie gespeichert wird
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewTicket {
    pub user_id: i64,
    pub user_name: String,
    pub category: TicketCategory,
    pub text: String,
    pub reported_player: Option<String>,
    pub game_id: Option<String>,
    pub context: TicketContext,
}

/// Meldung im Dev-Panel
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Ticket {
    pub id: i64,
    pub created_at: String,
    pub user_id: i64,
    pub user_name: String,
    pub category: String,
    pub text: String,
    pub reported_player: Option<String>,
    pub game_id: Option<String>,
    pub screen: String,
    pub user_agent: String,
    pub status: String,
    pub note: String,
    /// Antwort an den Spieler (z.B. Grund fürs Schließen) – sieht der Spieler
    pub reply: String,
    pub updated_at: Option<String>,
    pub updated_by: Option<String>,
    /// Screenshots (Dateinamen)
    pub images: Vec<String>,
}

/// Eigene Meldung aus Sicht des Spielers (ohne interne Notiz und Admin-Namen)
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ts_rs::TS)]
pub struct PlayerTicket {
    pub id: i64,
    /// UTC, `YYYY-MM-DD HH:MM:SS`
    pub created_at: String,
    pub category: TicketCategory,
    pub text: String,
    pub status: TicketStatus,
    /// Antwort bzw. Grund fürs Schließen; leer = keine
    pub reply: String,
    #[ts(optional)]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub updated_at: Option<String>,
    /// Anzahl angehängter Screenshots
    pub images: u32,
}

fn split_images(s: &str) -> Vec<String> {
    s.split(',').filter(|f| !f.is_empty()).map(str::to_string).collect()
}

fn category_from(s: &str) -> TicketCategory {
    match s {
        "bug" => TicketCategory::Bug,
        "player" => TicketCategory::Player,
        _ => TicketCategory::Other,
    }
}

fn status_from(s: &str) -> TicketStatus {
    match s {
        "in_progress" => TicketStatus::InProgress,
        "closed" => TicketStatus::Closed,
        _ => TicketStatus::Open,
    }
}

/// Prüft Text und Namen; gibt die bereinigte Fassung zurück.
pub fn clean(text: &str, reported_player: Option<&str>) -> Result<(String, Option<String>), &'static str> {
    let text = text.trim();
    let n = text.chars().count();
    if n < MIN_TEXT_CHARS {
        return Err("report_too_short");
    }
    if n > MAX_TEXT_CHARS {
        return Err("report_too_long");
    }
    let player = reported_player.map(str::trim).filter(|p| !p.is_empty());
    if player.is_some_and(|p| p.chars().count() > MAX_NAME_CHARS) {
        return Err("report_name_too_long");
    }
    Ok((text.to_string(), player.map(str::to_string)))
}

pub struct TicketStore {
    db: Mutex<Connection>,
    /// Ablage der Screenshots; ohne `DATA_DIR` keine
    images_dir: Option<std::path::PathBuf>,
}

const SCHEMA: &str = "
CREATE TABLE IF NOT EXISTS tickets (
    id              INTEGER PRIMARY KEY AUTOINCREMENT,
    created_at      TEXT NOT NULL DEFAULT (strftime('%Y-%m-%d %H:%M:%S', 'now')),
    user_id         INTEGER NOT NULL,
    user_name       TEXT NOT NULL,
    category        TEXT NOT NULL,
    text            TEXT NOT NULL,
    reported_player TEXT,
    game_id         TEXT,
    screen          TEXT NOT NULL DEFAULT '',
    user_agent      TEXT NOT NULL DEFAULT '',
    status          TEXT NOT NULL DEFAULT 'open',
    note            TEXT NOT NULL DEFAULT '',
    updated_at      TEXT,
    updated_by      TEXT
);
CREATE INDEX IF NOT EXISTS tickets_status ON tickets (status);
CREATE INDEX IF NOT EXISTS tickets_user ON tickets (user_id, created_at);
";

impl TicketStore {
    pub fn open(path: Option<&Path>) -> rusqlite::Result<Self> {
        let db = match path {
            Some(p) => Connection::open(p)?,
            None => Connection::open_in_memory()?,
        };
        db.execute_batch(SCHEMA)?;
        // Spalte `reply` kam später dazu
        let has_reply: bool =
            db.query_row("SELECT count(*) > 0 FROM pragma_table_info('tickets') WHERE name = 'reply'", [], |r| r.get(0))?;
        if !has_reply {
            db.execute_batch("ALTER TABLE tickets ADD COLUMN reply TEXT NOT NULL DEFAULT ''")?;
        }
        // Screenshots: Dateinamen durch Komma getrennt
        let has_images: bool =
            db.query_row("SELECT count(*) > 0 FROM pragma_table_info('tickets') WHERE name = 'images'", [], |r| r.get(0))?;
        if !has_images {
            db.execute_batch("ALTER TABLE tickets ADD COLUMN images TEXT NOT NULL DEFAULT ''")?;
        }
        let images_dir = path.and_then(Path::parent).map(|d| d.join("ticket_images"));
        Ok(Self { db: Mutex::new(db), images_dir })
    }

    /// Screenshots möglich? (nur mit `DATA_DIR`)
    pub fn images_enabled(&self) -> bool {
        self.images_dir.is_some()
    }

    /// Screenshots einer Meldung speichern (schon geprüft: `image_ext`). Gibt die Dateinamen zurück.
    pub fn add_images(&self, id: i64, images: &[(Vec<u8>, &'static str)]) -> std::io::Result<Vec<String>> {
        let Some(dir) = &self.images_dir else { return Ok(Vec::new()) };
        std::fs::create_dir_all(dir)?;
        let mut names = Vec::new();
        for (n, (bytes, ext)) in images.iter().enumerate().take(MAX_IMAGES) {
            let name = format!("{id}-{n}.{ext}");
            std::fs::write(dir.join(&name), bytes)?;
            names.push(name);
        }
        self.lock().execute("UPDATE tickets SET images = ?2 WHERE id = ?1", params![id, names.join(",")]).map_err(std::io::Error::other)?;
        Ok(names)
    }

    /// Pfad eines Screenshots (Dev-Panel); `None` = ungültiger Name oder keine Ablage
    pub fn image_path(&self, name: &str) -> Option<std::path::PathBuf> {
        is_image_name(name).then(|| self.images_dir.as_ref().map(|d| d.join(name))).flatten()
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, Connection> {
        self.db.lock().expect("Ticket-DB vergiftet")
    }

    /// Spieler gelöscht (DSGVO): seine Meldungen weg; in Meldungen anderer über ihn steht kein Name mehr.
    /// Gibt die Anzahl gelöschter Meldungen zurück.
    pub fn delete_user(&self, user_id: i64, name: Option<&str>) -> rusqlite::Result<usize> {
        let mut db = self.lock();
        // Screenshots seiner Meldungen gleich mit
        if let Some(dir) = &self.images_dir {
            let mut stmt = db.prepare("SELECT images FROM tickets WHERE user_id = ?1 AND images != ''")?;
            let files: Vec<String> = stmt.query_map([user_id], |r| r.get(0))?.collect::<rusqlite::Result<_>>()?;
            drop(stmt);
            for f in files.iter().flat_map(|l| l.split(',')).filter(|f| is_image_name(f)) {
                if let Err(e) = std::fs::remove_file(dir.join(f))
                    && e.kind() != std::io::ErrorKind::NotFound
                {
                    tracing::warn!("Screenshot {f} nicht gelöscht: {e}");
                }
            }
        }
        let tx = db.transaction()?;
        let n = tx.execute("DELETE FROM tickets WHERE user_id = ?1", [user_id])?;
        if let Some(name) = name {
            tx.execute(
                "UPDATE tickets SET reported_player = ?2 WHERE reported_player = ?1 COLLATE NOCASE",
                params![name, crate::gdpr::DELETED_NAME],
            )?;
        }
        tx.commit()?;
        Ok(n)
    }

    /// Meldungen dieses Spielers in der letzten Stunde
    pub fn recent_count(&self, user_id: i64) -> rusqlite::Result<u32> {
        self.lock().query_row(
            "SELECT count(*) FROM tickets WHERE user_id = ?1 AND created_at > strftime('%Y-%m-%d %H:%M:%S', 'now', '-1 hour')",
            [user_id],
            |r| r.get(0),
        )
    }

    pub fn insert(&self, t: &NewTicket) -> rusqlite::Result<i64> {
        let ua: String = t.context.user_agent.chars().take(300).collect();
        let screen: String = t.context.screen.chars().take(40).collect();
        let db = self.lock();
        db.execute(
            "INSERT INTO tickets (user_id, user_name, category, text, reported_player, game_id, screen, user_agent)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
            params![t.user_id, t.user_name, t.category.as_str(), t.text, t.reported_player, t.game_id, screen, ua],
        )?;
        Ok(db.last_insert_rowid())
    }

    /// Neueste zuerst; `status = None` → alle
    pub fn list(&self, status: Option<TicketStatus>, limit: usize) -> rusqlite::Result<Vec<Ticket>> {
        let db = self.lock();
        let mut stmt = db.prepare(
            "SELECT id, created_at, user_id, user_name, category, text, reported_player, game_id, screen, user_agent,
                    status, note, updated_at, updated_by, reply, images
               FROM tickets WHERE ?1 IS NULL OR status = ?1 ORDER BY id DESC LIMIT ?2",
        )?;
        let rows = stmt.query_map(params![status.map(TicketStatus::as_str), limit as i64], |r| {
            Ok(Ticket {
                id: r.get(0)?,
                created_at: r.get(1)?,
                user_id: r.get(2)?,
                user_name: r.get(3)?,
                category: r.get(4)?,
                text: r.get(5)?,
                reported_player: r.get(6)?,
                game_id: r.get(7)?,
                screen: r.get(8)?,
                user_agent: r.get(9)?,
                status: r.get(10)?,
                note: r.get(11)?,
                updated_at: r.get(12)?,
                updated_by: r.get(13)?,
                reply: r.get(14)?,
                images: split_images(&r.get::<_, String>(15)?),
            })
        })?;
        rows.collect()
    }

    /// Eigene Meldungen eines Spielers, neueste zuerst
    pub fn by_user(&self, user_id: i64, limit: usize) -> rusqlite::Result<Vec<PlayerTicket>> {
        let db = self.lock();
        let mut stmt = db.prepare(
            "SELECT id, created_at, category, text, status, reply, updated_at, images FROM tickets
              WHERE user_id = ?1 ORDER BY id DESC LIMIT ?2",
        )?;
        let rows = stmt.query_map(params![user_id, limit as i64], |r| {
            Ok(PlayerTicket {
                id: r.get(0)?,
                created_at: r.get(1)?,
                category: category_from(&r.get::<_, String>(2)?),
                text: r.get(3)?,
                status: status_from(&r.get::<_, String>(4)?),
                reply: r.get(5)?,
                updated_at: r.get(6)?,
                images: split_images(&r.get::<_, String>(7)?).len() as u32,
            })
        })?;
        rows.collect()
    }

    /// Offene Meldungen (Zahl im Reiter)
    pub fn open_count(&self) -> rusqlite::Result<u32> {
        self.lock().query_row("SELECT count(*) FROM tickets WHERE status != 'closed'", [], |r| r.get(0))
    }

    /// Status, interne Notiz und Antwort an den Spieler setzen. Gibt den Spieler der Meldung zurück und
    /// ob sich für ihn etwas geändert hat (Status oder Antwort – die interne Notiz sieht er nicht).
    /// `None` = Meldung gibt es nicht.
    pub fn update(&self, id: i64, status: TicketStatus, note: &str, reply: &str, by: &str) -> rusqlite::Result<Option<(i64, bool)>> {
        let note: String = note.chars().take(MAX_TEXT_CHARS).collect();
        let reply: String = reply.trim().chars().take(MAX_TEXT_CHARS).collect();
        let db = self.lock();
        let before: Option<(i64, String, String)> = db
            .query_row("SELECT user_id, status, reply FROM tickets WHERE id = ?1", [id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
            .optional()?;
        let Some((user_id, old_status, old_reply)) = before else { return Ok(None) };
        let n = db.execute(
            "UPDATE tickets SET status = ?2, note = ?3, reply = ?4, updated_by = ?5,
                    updated_at = strftime('%Y-%m-%d %H:%M:%S', 'now') WHERE id = ?1",
            params![id, status.as_str(), note, reply, by],
        )?;
        if n != 1 {
            return Ok(None);
        }
        Ok(Some((user_id, old_status != status.as_str() || old_reply != reply)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn screenshots_are_checked_stored_and_deleted_with_the_player() {
        assert!(is_image_name("12-0.jpg") && is_image_name("3-2.webp"));
        for bad in ["../x.jpg", "12-0.gif", "12-10.png", "a-0.png", "12-0", "12.png"] {
            assert!(!is_image_name(bad), "{bad}");
        }
        let png = b"\x89PNG\r\n\x1a\nrest".to_vec();
        assert_eq!(image_ext(&png), Some("png"));
        assert_eq!(image_ext(b"GIF89a....."), None, "keine GIFs");
        assert_eq!(image_ext(&vec![0u8; MAX_IMAGE_BYTES + 1]), None);

        let dir = std::env::temp_dir().join(format!("pr0arena-tickets-{}-{}", std::process::id(), rand::random::<u32>()));
        std::fs::create_dir_all(&dir).unwrap();
        let s = TicketStore::open(Some(&dir.join("tickets.sqlite"))).unwrap();
        assert!(s.images_enabled());
        let id = s
            .insert(&NewTicket {
                user_id: 5,
                user_name: "u5".into(),
                category: TicketCategory::Bug,
                text: "kaputt, siehe Bild".into(),
                reported_player: None,
                game_id: None,
                context: TicketContext::default(),
            })
            .unwrap();
        let names = s.add_images(id, &[(png.clone(), "png"), (png, "png")]).unwrap();
        assert_eq!(names, [format!("{id}-0.png"), format!("{id}-1.png")]);
        assert_eq!(s.list(None, 10).unwrap()[0].images, names);
        assert_eq!(s.by_user(5, 10).unwrap()[0].images, 2);
        let file = s.image_path(&names[0]).unwrap();
        assert!(file.exists());
        assert_eq!(s.image_path("../tickets.sqlite"), None);
        s.delete_user(5, None).unwrap();
        assert!(!file.exists(), "Screenshot mit dem Spieler gelöscht");
        drop(s);
        std::fs::remove_dir_all(dir).ok();
    }

    fn ticket(user_id: i64, category: TicketCategory) -> NewTicket {
        NewTicket {
            user_id,
            user_name: format!("u{user_id}"),
            category,
            text: "Die Karte hängt nach dem Konter".into(),
            reported_player: None,
            game_id: Some("abc".into()),
            context: TicketContext { screen: "game".into(), user_agent: "x".repeat(500) },
        }
    }

    #[test]
    fn insert_list_filter_update() {
        let s = TicketStore::open(None).unwrap();
        let a = s.insert(&ticket(1, TicketCategory::Bug)).unwrap();
        let b = s.insert(&ticket(2, TicketCategory::Player)).unwrap();
        assert_eq!(s.open_count().unwrap(), 2);

        let all = s.list(None, 100).unwrap();
        assert_eq!(all.iter().map(|t| t.id).collect::<Vec<_>>(), vec![b, a], "neueste zuerst");
        assert_eq!(all[1].category, "bug");
        assert_eq!(all[1].user_agent.len(), 300, "Browser-Kennung gekürzt");
        assert_eq!(all[1].status, "open");

        assert_eq!(s.update(a, TicketStatus::Closed, "behoben in 1.2", " Danke, ist behoben. ", "admin").unwrap(), Some((1, true)));
        assert_eq!(
            s.update(a, TicketStatus::Closed, "nur die Notiz", "Danke, ist behoben.", "admin").unwrap(),
            Some((1, false)),
            "nur interne Notiz geändert → für den Spieler nichts Neues"
        );
        s.update(a, TicketStatus::Closed, "behoben in 1.2", "Danke, ist behoben.", "admin").unwrap();
        assert_eq!(s.update(999, TicketStatus::Closed, "", "", "admin").unwrap(), None, "unbekannte Meldung");
        let closed = s.list(Some(TicketStatus::Closed), 100).unwrap();
        assert_eq!(closed.len(), 1);
        assert_eq!((closed[0].note.as_str(), closed[0].updated_by.as_deref()), ("behoben in 1.2", Some("admin")));
        assert_eq!(s.list(Some(TicketStatus::Open), 100).unwrap().len(), 1);
        assert_eq!(s.open_count().unwrap(), 1);

        // Spieler sieht nur seine Meldungen, mit Antwort, ohne interne Notiz
        let mine = s.by_user(1, 10).unwrap();
        assert_eq!(mine.len(), 1);
        assert_eq!((mine[0].status, mine[0].reply.as_str()), (TicketStatus::Closed, "Danke, ist behoben."));
        assert_eq!(mine[0].category, TicketCategory::Bug);
        assert!(!serde_json::to_string(&mine[0]).unwrap().contains("behoben in 1.2"), "interne Notiz bleibt intern");
        assert_eq!(s.by_user(2, 10).unwrap()[0].status, TicketStatus::Open);
    }

    #[test]
    fn old_db_without_reply_column_is_migrated() {
        let path = std::env::temp_dir().join(format!("pr0arena-tickets-migrate-{}.sqlite", std::process::id()));
        let _ = std::fs::remove_file(&path);
        {
            let db = Connection::open(&path).unwrap();
            db.execute_batch(SCHEMA).unwrap(); // Stand vor der Spalte `reply`
            db.execute("INSERT INTO tickets (user_id, user_name, category, text) VALUES (1, 'a', 'bug', 'alt genug hier')", []).unwrap();
        }
        let s = TicketStore::open(Some(&path)).unwrap();
        assert_eq!(s.by_user(1, 10).unwrap()[0].reply, "");
        drop(s);
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn counts_recent_reports_per_user() {
        let s = TicketStore::open(None).unwrap();
        for _ in 0..3 {
            s.insert(&ticket(1, TicketCategory::Other)).unwrap();
        }
        s.insert(&ticket(2, TicketCategory::Other)).unwrap();
        assert_eq!(s.recent_count(1).unwrap(), 3);
        assert_eq!(s.recent_count(2).unwrap(), 1);
        // alte Meldungen zählen nicht
        s.lock().execute("UPDATE tickets SET created_at = '2000-01-01 00:00:00' WHERE user_id = 1", []).unwrap();
        assert_eq!(s.recent_count(1).unwrap(), 0);
    }

    #[test]
    fn text_and_name_are_checked() {
        assert_eq!(clean("  kurz ", None), Err("report_too_short"));
        assert_eq!(clean(&"x".repeat(MAX_TEXT_CHARS + 1), None), Err("report_too_long"));
        assert_eq!(clean("lang genug hier", Some(&"n".repeat(41))), Err("report_name_too_long"));
        assert_eq!(clean("  lang genug hier ", Some("  ")), Ok(("lang genug hier".into(), None)));
        assert_eq!(clean("lang genug hier", Some(" Bert ")), Ok(("lang genug hier".into(), Some("Bert".into()))));
    }
}
