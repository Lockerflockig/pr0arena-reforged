//! Eigene Profilbilder. Der Browser schneidet quadratisch zu und verkleinert (256 × 256), der Server prüft
//! Art und Größe und legt die Datei in `DATA_DIR/avatars/` (ausgeliefert unter `/avatars/…`).
//! Welches Bild gilt, steht in `players.sqlite` (`prefs.rs`) – samt dem ursprünglichen Bild (pr0data),
//! das nach dem Entfernen wieder gilt. Admins können Bilder im Dev-Panel entfernen.

use rand::RngCore;

use crate::hub::Hub;
use crate::net::protocol::ServerMsg;

/// Nach dem Verkleinern im Browser sind es meist < 100 KB
pub const MAX_BYTES: usize = 1024 * 1024;

#[derive(Debug, thiserror::Error, PartialEq)]
pub enum AvatarError {
    #[error("Profilbilder sind auf diesem Server aus")]
    Off,
    #[error("Nur Bilder (PNG, JPG, WebP, GIF) bis 1 MB")]
    Invalid,
    #[error("Speichern fehlgeschlagen: {0}")]
    Io(String),
}

impl AvatarError {
    pub fn code(&self) -> &'static str {
        match self {
            AvatarError::Off => "avatar_off",
            AvatarError::Invalid => "avatar_invalid",
            AvatarError::Io(_) => "avatar_failed",
        }
    }
}

fn dir(hub: &Hub) -> Option<std::path::PathBuf> {
    hub.cfg.data_dir.as_deref().filter(|d| !d.is_empty()).map(|d| std::path::Path::new(d).join("avatars"))
}

/// URL des eigenen Bildes, falls es eins gibt
pub fn url_of(hub: &Hub, user_id: i64) -> Option<String> {
    hub.prefs.avatar(user_id).ok().flatten().map(|file| format!("/avatars/{file}"))
}

/// Neues Bild speichern; `current` = das Bild, das gerade gilt (wird beim ersten eigenen Bild als
/// ursprüngliches gemerkt). Gibt die neue URL zurück und meldet sie dem Spieler.
pub fn set(hub: &Hub, user_id: i64, current: &str, bytes: &[u8]) -> Result<String, AvatarError> {
    let dir = dir(hub).ok_or(AvatarError::Off)?;
    if bytes.is_empty() || bytes.len() > MAX_BYTES {
        return Err(AvatarError::Invalid);
    }
    let ext = match crate::assets::sniff(bytes) {
        Some((crate::assets::Kind::Image, ext)) if ["png", "jpg", "webp", "gif"].contains(&ext) => ext,
        _ => return Err(AvatarError::Invalid),
    };
    std::fs::create_dir_all(&dir).map_err(|e| AvatarError::Io(e.to_string()))?;
    let mut rnd = [0u8; 6];
    rand::thread_rng().fill_bytes(&mut rnd);
    let file = format!("{user_id}-{}.{ext}", rnd.iter().map(|b| format!("{b:02x}")).collect::<String>());
    std::fs::write(dir.join(&file), bytes).map_err(|e| AvatarError::Io(e.to_string()))?;
    // ursprüngliches Bild nur beim ersten eigenen merken (sonst wäre es das alte eigene)
    let original = if hub.prefs.avatar(user_id).ok().flatten().is_some() { None } else { Some(current) };
    let old = hub.prefs.set_avatar(user_id, &file, original).map_err(|e| AvatarError::Io(e.to_string()))?;
    if let Some(old) = old {
        let _ = std::fs::remove_file(dir.join(old));
    }
    let url = format!("/avatars/{file}");
    announce(hub, user_id, &url);
    Ok(url)
}

/// Eigenes Bild entfernen (Spieler oder Admin); danach gilt wieder das ursprüngliche. `false` = gab keins.
pub fn remove(hub: &Hub, user_id: i64) -> Result<bool, AvatarError> {
    let Some((file, original)) = hub.prefs.remove_avatar(user_id).map_err(|e| AvatarError::Io(e.to_string()))? else {
        return Ok(false);
    };
    if let Some(dir) = dir(hub) {
        let _ = std::fs::remove_file(dir.join(file));
    }
    announce(hub, user_id, &original);
    Ok(true)
}

/// Lobby, laufende Spiele (ab dem nächsten) und der Spieler selbst sehen das neue Bild
fn announce(hub: &Hub, user_id: i64, url: &str) {
    hub.set_user_avatar(user_id, url);
    hub.send_to(user_id, ServerMsg::AvatarChanged { avatar: url.to_string() });
}
