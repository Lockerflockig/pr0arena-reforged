//! Eigene Profilbilder. Der Browser schneidet quadratisch zu und verkleinert (256 × 256), der Server prüft
//! Art und Größe und legt die Datei in `DATA_DIR/avatars/` (ausgeliefert unter `/avatars/…`).
//! GIFs kommen unverändert und werden hier Bild für Bild verkleinert, damit die Animation bleibt.
//! Welches Bild gilt, steht in `players.sqlite` (`prefs.rs`) – samt dem ursprünglichen Bild (pr0data),
//! das nach dem Entfernen wieder gilt. Admins können Bilder im Dev-Panel entfernen, selbst eins setzen und das
//! Profilbild sperren (dann kann der Spieler es weder ändern noch entfernen).

use rand::RngCore;

use crate::hub::Hub;
use crate::net::protocol::ServerMsg;

/// Nach dem Verkleinern im Browser sind es meist < 100 KB
pub const MAX_BYTES: usize = 1024 * 1024;
/// GIFs kommen unverkleinert (Animation) – so groß darf die hochgeladene Datei sein
pub const MAX_UPLOAD: usize = 5 * 1024 * 1024;
/// Kantenlänge des fertigen Bildes
const SIZE: u32 = 256;
/// Grenzen für GIFs (Rechenzeit und Speicher)
const MAX_GIF_SIDE: u32 = 2048;
const MAX_GIF_FRAMES: usize = 400;

#[derive(Debug, thiserror::Error, PartialEq)]
pub enum AvatarError {
    #[error("Profilbilder sind auf diesem Server aus")]
    Off,
    #[error("Dein Profilbild wurde von einem Admin gesperrt")]
    Locked,
    #[error("Nur Bilder (PNG, JPG, WebP, GIF) bis 5 MB")]
    Invalid,
    #[error("GIF zu groß: höchstens 2048 × 2048 Pixel")]
    GifTooLarge,
    #[error("GIF zu lang: höchstens 400 Einzelbilder")]
    GifTooLong,
    #[error("Speichern fehlgeschlagen: {0}")]
    Io(String),
}

impl AvatarError {
    pub fn code(&self) -> &'static str {
        match self {
            AvatarError::Off => "avatar_off",
            AvatarError::Locked => "avatar_locked",
            AvatarError::Invalid => "avatar_invalid",
            AvatarError::GifTooLarge => "avatar_gif_large",
            AvatarError::GifTooLong => "avatar_gif_long",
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

/// Neues Bild vom Spieler selbst; gesperrt → abgelehnt
pub fn set(hub: &Hub, user_id: i64, current: &str, bytes: &[u8]) -> Result<String, AvatarError> {
    if hub.prefs.avatar_lock(user_id).is_some() {
        return Err(AvatarError::Locked);
    }
    store(hub, user_id, current, bytes)
}

/// Bild von einem Admin setzen und das Profilbild dabei sperren
pub fn set_by_admin(hub: &Hub, user_id: i64, bytes: &[u8], admin: &str) -> Result<String, AvatarError> {
    let current = hub.user_avatar(user_id).unwrap_or_default();
    hub.prefs.set_avatar_lock(user_id, Some(admin)).map_err(|e| AvatarError::Io(e.to_string()))?;
    store(hub, user_id, &current, bytes)
}

/// Sperre setzen oder aufheben; der Spieler sieht es sofort im Profil
pub fn set_lock(hub: &Hub, user_id: i64, admin: Option<&str>) -> Result<(), AvatarError> {
    hub.prefs.set_avatar_lock(user_id, admin).map_err(|e| AvatarError::Io(e.to_string()))?;
    if let Some(url) = hub.user_avatar(user_id) {
        announce(hub, user_id, &url);
    }
    Ok(())
}

/// Neues Bild speichern; `current` = das Bild, das gerade gilt (wird beim ersten eigenen Bild als
/// ursprüngliches gemerkt). Gibt die neue URL zurück und meldet sie dem Spieler.
fn store(hub: &Hub, user_id: i64, current: &str, bytes: &[u8]) -> Result<String, AvatarError> {
    let dir = dir(hub).ok_or(AvatarError::Off)?;
    let ext = match crate::assets::sniff(bytes) {
        Some((crate::assets::Kind::Image, ext)) if ["png", "jpg", "webp", "gif"].contains(&ext) => ext,
        _ => return Err(AvatarError::Invalid),
    };
    // Animationen kommen unverkleinert und werden hier Bild für Bild verkleinert (immer als GIF gespeichert)
    let scaled;
    let animated = ext == "gif" || (ext == "webp" && is_animated_webp(bytes));
    let (bytes, ext) = if animated {
        if bytes.len() > MAX_UPLOAD {
            return Err(AvatarError::Invalid);
        }
        scaled = scale_animation(bytes, ext)?;
        (&scaled[..], "gif")
    } else if bytes.len() > MAX_BYTES {
        return Err(AvatarError::Invalid);
    } else {
        (bytes, ext)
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
        delete_file(&dir.join(old));
    }
    let url = format!("/avatars/{file}");
    announce(hub, user_id, &url);
    Ok(url)
}

/// WebP mit Animation (erweitertes Format „VP8X“ mit gesetztem Animations-Bit)
fn is_animated_webp(b: &[u8]) -> bool {
    b.len() > 20 && &b[0..4] == b"RIFF" && &b[8..12] == b"WEBP" && &b[12..16] == b"VP8X" && b[20] & 0x02 != 0
}

/// Animiertes GIF oder WebP quadratisch aus der Mitte schneiden, jedes Bild auf höchstens 256 × 256
/// verkleinern und als animiertes GIF zurückgeben
fn scale_animation(bytes: &[u8], ext: &str) -> Result<Vec<u8>, AvatarError> {
    use image::codecs::gif::GifDecoder;
    use image::codecs::webp::WebPDecoder;
    use image::{AnimationDecoder, ImageDecoder};

    let reader = std::io::Cursor::new(bytes);
    if ext == "webp" {
        let dec = WebPDecoder::new(reader).map_err(|_| AvatarError::Invalid)?;
        let (w, h) = dec.dimensions();
        encode_frames(w, h, dec.into_frames())
    } else {
        let dec = GifDecoder::new(reader).map_err(|_| AvatarError::Invalid)?;
        let (w, h) = dec.dimensions();
        encode_frames(w, h, dec.into_frames())
    }
}

fn encode_frames(w: u32, h: u32, frames: image::Frames<'_>) -> Result<Vec<u8>, AvatarError> {
    use image::Frame;
    use image::codecs::gif::{GifEncoder, Repeat};
    use image::imageops::{self, FilterType};

    if w == 0 || h == 0 {
        return Err(AvatarError::Invalid);
    }
    if w > MAX_GIF_SIDE || h > MAX_GIF_SIDE {
        return Err(AvatarError::GifTooLarge);
    }
    let side = w.min(h);
    let size = side.min(SIZE);
    let mut out = Vec::new();
    {
        let mut enc = GifEncoder::new_with_speed(&mut out, 10);
        enc.set_repeat(Repeat::Infinite).map_err(|e| AvatarError::Io(e.to_string()))?;
        for (i, frame) in frames.enumerate() {
            if i >= MAX_GIF_FRAMES {
                return Err(AvatarError::GifTooLong);
            }
            let frame = frame.map_err(|_| AvatarError::Invalid)?;
            let delay = frame.delay();
            let buf = frame.into_buffer();
            let square = imageops::crop_imm(&buf, (w - side) / 2, (h - side) / 2, side, side).to_image();
            let small = if size == side { square } else { imageops::resize(&square, size, size, FilterType::Triangle) };
            enc.encode_frame(Frame::from_parts(small, 0, 0, delay)).map_err(|e| AvatarError::Io(e.to_string()))?;
        }
    }
    if out.len() > MAX_UPLOAD {
        return Err(AvatarError::Invalid);
    }
    Ok(out)
}

/// Der Spieler entfernt sein Bild selbst; gesperrt → abgelehnt
pub fn remove_own(hub: &Hub, user_id: i64) -> Result<bool, AvatarError> {
    if hub.prefs.avatar_lock(user_id).is_some() {
        return Err(AvatarError::Locked);
    }
    remove(hub, user_id)
}

/// Eigenes Bild entfernen (Admin; eine Sperre bleibt); danach gilt wieder das ursprüngliche. `false` = gab keins.
pub fn remove(hub: &Hub, user_id: i64) -> Result<bool, AvatarError> {
    let Some((file, original)) = hub.prefs.remove_avatar(user_id).map_err(|e| AvatarError::Io(e.to_string()))? else {
        return Ok(false);
    };
    if let Some(dir) = dir(hub) {
        delete_file(&dir.join(file));
    }
    announce(hub, user_id, &original);
    Ok(true)
}

/// Bilddatei eines gelöschten Spielers sofort entfernen
pub fn delete_stored(hub: &Hub, file: &str) {
    if let Some(dir) = dir(hub) {
        delete_file(&dir.join(file));
    }
}

/// Abgelöstes oder entferntes Bild löschen; schlägt das fehl, räumt `remove_orphans` später auf
fn delete_file(path: &std::path::Path) {
    if let Err(e) = std::fs::remove_file(path)
        && e.kind() != std::io::ErrorKind::NotFound
    {
        tracing::warn!("Profilbild {} nicht gelöscht: {e}", path.display());
    }
}

/// Dateien in `DATA_DIR/avatars`, die kein Profilbild mehr sind, endgültig löschen (beim Start und täglich).
/// Gibt die Anzahl zurück.
pub fn remove_orphans(hub: &Hub) -> usize {
    let Some(dir) = dir(hub) else { return 0 };
    match hub.prefs.avatar_files() {
        Ok(used) => delete_unreferenced(&dir, &used),
        Err(e) => {
            tracing::warn!("Profilbilder nicht aufgeräumt: {e}");
            0
        }
    }
}

fn delete_unreferenced(dir: &std::path::Path, used: &std::collections::HashSet<String>) -> usize {
    let Ok(entries) = std::fs::read_dir(dir) else { return 0 };
    let mut n = 0;
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        if entry.path().is_file() && !used.contains(&name) {
            match std::fs::remove_file(entry.path()) {
                Ok(()) => n += 1,
                Err(e) => tracing::warn!("Altes Profilbild {name} nicht gelöscht: {e}"),
            }
        }
    }
    n
}

/// Lobby, laufende Spiele (ab dem nächsten) und der Spieler selbst sehen das neue Bild
fn announce(hub: &Hub, user_id: i64, url: &str) {
    hub.set_user_avatar(user_id, url);
    hub.send_to(user_id, ServerMsg::AvatarChanged { avatar: url.to_string(), locked: hub.prefs.avatar_lock(user_id).is_some() });
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::codecs::gif::{GifEncoder, Repeat};
    use image::{AnimationDecoder, Delay, Frame, ImageDecoder, Rgba, RgbaImage};

    /// Animiertes GIF w × h mit `n` einfarbigen Bildern
    fn gif(w: u32, h: u32, n: u8) -> Vec<u8> {
        let mut out = Vec::new();
        {
            let mut enc = GifEncoder::new(&mut out);
            enc.set_repeat(Repeat::Infinite).unwrap();
            for i in 0..n {
                let img = RgbaImage::from_pixel(w, h, Rgba([i.wrapping_mul(60), 0, 255 - i.wrapping_mul(60), 255]));
                enc.encode_frame(Frame::from_parts(img, 0, 0, Delay::from_numer_denom_ms(100, 1))).unwrap();
            }
        }
        out
    }

    #[test]
    fn unreferenced_files_are_deleted() {
        let dir = std::env::temp_dir().join(format!("pr0arena-avatars-{}-{}", std::process::id(), rand::random::<u32>()));
        std::fs::create_dir_all(&dir).unwrap();
        for f in ["1-aa.webp", "2-bb.gif", "3-cc.png"] {
            std::fs::write(dir.join(f), b"x").unwrap();
        }
        let used: std::collections::HashSet<String> = ["2-bb.gif".to_string()].into();
        assert_eq!(delete_unreferenced(&dir, &used), 2);
        let left: Vec<String> = std::fs::read_dir(&dir).unwrap().flatten().map(|e| e.file_name().to_string_lossy().into_owned()).collect();
        assert_eq!(left, ["2-bb.gif"]);
        std::fs::remove_dir_all(dir).ok();
    }

    #[test]
    fn gif_stays_animated_and_square() {
        let out = scale_animation(&gif(600, 400, 3), "gif").unwrap();
        let dec = image::codecs::gif::GifDecoder::new(std::io::Cursor::new(&out)).unwrap();
        assert_eq!(dec.dimensions(), (256, 256));
        assert_eq!(dec.into_frames().count(), 3, "alle Bilder bleiben");
    }

    #[test]
    fn small_gif_is_not_enlarged() {
        let out = scale_animation(&gif(100, 120, 2), "gif").unwrap();
        let dec = image::codecs::gif::GifDecoder::new(std::io::Cursor::new(&out)).unwrap();
        assert_eq!(dec.dimensions(), (100, 100));
    }

    #[test]
    fn animated_webp_becomes_animated_gif() {
        // 60 × 40, 3 Bilder (ffmpeg testsrc, libwebp_anim)
        let webp = include_bytes!("testdata/anim.webp");
        assert!(is_animated_webp(webp));
        let out = scale_animation(webp, "webp").unwrap();
        assert_eq!(&out[..6], b"GIF89a");
        let dec = image::codecs::gif::GifDecoder::new(std::io::Cursor::new(&out)).unwrap();
        assert_eq!(dec.dimensions(), (40, 40));
        assert_eq!(dec.into_frames().count(), 3);
    }

    #[test]
    fn still_webp_is_not_animated() {
        // einfaches WebP (VP8 ohne erweiterten Kopf)
        assert!(!is_animated_webp(b"RIFF\x24\0\0\0WEBPVP8 \x18\0\0\0\0\0\0\0\0\0\0\0"));
    }

    #[test]
    fn broken_gif_is_invalid() {
        assert_eq!(scale_animation(b"GIF89a kaputt", "gif"), Err(AvatarError::Invalid));
    }
}
