//! Eigene Profilbilder. Der Browser schneidet quadratisch zu und verkleinert (256 × 256), der Server prüft
//! Art und Größe und legt die Datei in `DATA_DIR/avatars/` (ausgeliefert unter `/avatars/…`).
//! GIFs kommen unverändert und werden hier Bild für Bild verkleinert, damit die Animation bleibt.
//! Welches Bild gilt, steht in `players.sqlite` (`prefs.rs`) – samt dem ursprünglichen Bild (pr0data),
//! das nach dem Entfernen wieder gilt. Admins können Bilder im Dev-Panel entfernen.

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

/// Neues Bild speichern; `current` = das Bild, das gerade gilt (wird beim ersten eigenen Bild als
/// ursprüngliches gemerkt). Gibt die neue URL zurück und meldet sie dem Spieler.
pub fn set(hub: &Hub, user_id: i64, current: &str, bytes: &[u8]) -> Result<String, AvatarError> {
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
        let _ = std::fs::remove_file(dir.join(old));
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
