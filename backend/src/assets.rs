//! Live-Assets aus dem Dev-Panel: hochgeladene Musik, Soundeffekte und Hintergründe plus Zuordnung
//! (`manifest.json`). Die Dateien liegen in `ASSETS_DIR/files` und sind öffentlich unter
//! `/live/files/<name>` abrufbar; die Zuordnung geht mit `session`/`config` an die Clients.
//! Ohne `ASSETS_DIR` ist alles aus (leere Zuordnung, Hochladen abgelehnt).

use std::path::{Path, PathBuf};
use std::sync::RwLock;

use rand::RngCore;
use serde::Serialize;
use serde_json::{Value, json};

/// Größte Datei (Musik)
pub const MAX_FILE_BYTES: usize = 40 * 1024 * 1024;
/// Alle Dateien zusammen
const MAX_TOTAL_BYTES: u64 = 1024 * 1024 * 1024;

/// Soundeffekt-Plätze (wie im Frontend, `utils/audio.ts`) mit Beschriftung fürs Dev-Panel
pub const SFX_SLOTS: &[(&str, &str)] = &[
    ("click", "Klick (Lobby-Buttons)"),
    ("select", "Karte/Eigenschaft gewählt"),
    ("match", "Spiel gefunden"),
    ("turn", "Du bist am Zug"),
    ("battle", "Runde aufgelöst"),
    ("win", "Sieg"),
    ("loss", "Niederlage"),
    ("scan", "Scan"),
    ("rapidfire", "Rapidfire"),
    ("shield", "Schild"),
    ("warp_in", "Warp rein (ins Spiel, auch nach der Turnierkarte)"),
    ("warp_out", "Warp raus (zur Lobby, zur Turnierkarte)"),
];
pub const MUSIC_SLOTS: &[(&str, &str)] = &[("lobby", "Lobby"), ("game", "Spiel")];

#[derive(Debug, thiserror::Error)]
pub enum AssetError {
    #[error("Assets sind aus (ASSETS_DIR nicht gesetzt)")]
    Disabled,
    #[error("{0}")]
    Invalid(String),
    #[error("Datei {0} nicht gefunden")]
    NotFound(String),
    #[error("Speicherfehler: {0}")]
    Io(#[from] std::io::Error),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    Audio,
    Image,
}

#[derive(Debug, Serialize)]
pub struct FileInfo {
    pub name: String,
    pub size: u64,
    pub kind: Kind,
}

pub struct AssetStore {
    dir: Option<PathBuf>,
    manifest: RwLock<Value>,
}

/// Dateityp am Inhalt erkennen (nicht an der Endung) – es wird nur ausgeliefert, was wirklich Audio/Bild ist
pub(crate) fn sniff(b: &[u8]) -> Option<(Kind, &'static str)> {
    let at = |i: usize, s: &[u8]| b.len() >= i + s.len() && &b[i..i + s.len()] == s;
    if at(0, b"\x89PNG\r\n\x1a\n") {
        Some((Kind::Image, "png"))
    } else if at(0, b"\xff\xd8\xff") {
        Some((Kind::Image, "jpg"))
    } else if at(0, b"RIFF") && at(8, b"WEBP") {
        Some((Kind::Image, "webp"))
    } else if at(0, b"GIF87a") || at(0, b"GIF89a") {
        Some((Kind::Image, "gif"))
    } else if at(4, b"ftypavif") || at(4, b"ftypavis") {
        // vor m4a prüfen: beide sind ISO-Container mit „ftyp“, die Marke unterscheidet sie
        Some((Kind::Image, "avif"))
    } else if at(0, b"RIFF") && at(8, b"WAVE") {
        Some((Kind::Audio, "wav"))
    } else if at(0, b"OggS") {
        Some((Kind::Audio, "ogg"))
    } else if at(0, b"fLaC") {
        Some((Kind::Audio, "flac"))
    } else if at(4, b"ftyp") {
        Some((Kind::Audio, "m4a"))
    } else if at(0, b"ID3") || (b.len() > 1 && b[0] == 0xff && b[1] & 0xe0 == 0xe0) {
        Some((Kind::Audio, "mp3"))
    } else {
        None
    }
}

fn kind_of(name: &str) -> Option<Kind> {
    match name.rsplit_once('.')?.1 {
        "png" | "jpg" | "webp" | "gif" | "avif" => Some(Kind::Image),
        "wav" | "ogg" | "flac" | "m4a" | "mp3" => Some(Kind::Audio),
        _ => None,
    }
}

/// Nur selbst vergebene Namen: Kleinbuchstaben, Ziffern, `-`, `_`, genau ein Punkt
fn valid_name(name: &str) -> bool {
    name.len() <= 80
        && name.matches('.').count() == 1
        && !name.starts_with('.')
        && name.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || matches!(c, '-' | '_' | '.'))
}

fn stem(original: &str) -> String {
    let base = original.rsplit(['/', '\\']).next().unwrap_or("");
    let base = base.rsplit_once('.').map_or(base, |(s, _)| s);
    let mut out: String = base
        .to_lowercase()
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
        .collect::<String>()
        .split('-')
        .filter(|p| !p.is_empty())
        .collect::<Vec<_>>()
        .join("-");
    out.truncate(40);
    if out.is_empty() { "datei".into() } else { out }
}

impl AssetStore {
    pub fn open(dir: Option<&str>) -> Self {
        let Some(dir) = dir.filter(|d| !d.is_empty()).map(PathBuf::from) else {
            return Self { dir: None, manifest: RwLock::new(json!({})) };
        };
        if let Err(e) = std::fs::create_dir_all(dir.join("files")) {
            tracing::error!("ASSETS_DIR {} nicht anlegbar ({e}) – Assets aus", dir.display());
            return Self { dir: None, manifest: RwLock::new(json!({})) };
        }
        let store = Self { dir: Some(dir), manifest: RwLock::new(json!({})) };
        match std::fs::read_to_string(store.manifest_path().expect("dir gesetzt")) {
            Ok(text) => match serde_json::from_str::<Value>(&text).map_err(|e| e.to_string()).and_then(|v| {
                store.validate(&v).map_err(|e| e.to_string())?;
                Ok(v)
            }) {
                Ok(v) => *store.manifest.write().expect("assets lock") = v,
                Err(e) => tracing::error!("Asset-Zuordnung ungültig ({e}) – ignoriert"),
            },
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(e) => tracing::error!("Asset-Zuordnung nicht lesbar ({e}) – ignoriert"),
        }
        store
    }

    pub fn enabled(&self) -> bool {
        self.dir.is_some()
    }

    /// Ordner mit den Dateien (für die Auslieferung)
    pub fn files_dir(&self) -> Option<PathBuf> {
        self.dir.as_ref().map(|d| d.join("files"))
    }

    fn manifest_path(&self) -> Option<PathBuf> {
        self.dir.as_ref().map(|d| d.join("manifest.json"))
    }

    fn file_path(&self, name: &str) -> Result<PathBuf, AssetError> {
        let dir = self.files_dir().ok_or(AssetError::Disabled)?;
        if !valid_name(name) {
            return Err(AssetError::Invalid(format!("ungültiger Dateiname „{name}“")));
        }
        Ok(dir.join(name))
    }

    pub fn manifest(&self) -> Value {
        self.manifest.read().expect("assets lock").clone()
    }

    pub fn files(&self) -> Result<Vec<FileInfo>, AssetError> {
        let dir = self.files_dir().ok_or(AssetError::Disabled)?;
        let mut out = Vec::new();
        for entry in std::fs::read_dir(dir)? {
            let entry = entry?;
            let name = entry.file_name().to_string_lossy().into_owned();
            if let (true, Some(kind)) = (valid_name(&name), kind_of(&name)) {
                out.push(FileInfo { size: entry.metadata()?.len(), name, kind });
            }
        }
        out.sort_by(|a, b| a.name.cmp(&b.name));
        Ok(out)
    }

    fn exists(&self, name: &str, kind: Kind) -> bool {
        kind_of(name) == Some(kind) && self.file_path(name).is_ok_and(|p| p.is_file())
    }

    /// Neue Datei speichern; der Name wird vergeben (`<name>-<zufall>.<typ>`)
    pub fn upload(&self, original: &str, bytes: &[u8]) -> Result<FileInfo, AssetError> {
        let dir = self.files_dir().ok_or(AssetError::Disabled)?;
        if bytes.is_empty() || bytes.len() > MAX_FILE_BYTES {
            return Err(AssetError::Invalid(format!("Datei leer oder größer als {} MB", MAX_FILE_BYTES / 1024 / 1024)));
        }
        let (kind, ext) = sniff(bytes)
            .ok_or_else(|| AssetError::Invalid("nur Audio (mp3, ogg, wav, m4a, flac) und Bilder (png, jpg, webp, gif, avif)".into()))?;
        let used: u64 = self.files()?.iter().map(|f| f.size).sum();
        if used + bytes.len() as u64 > MAX_TOTAL_BYTES {
            return Err(AssetError::Invalid("Speicher voll (1 GB) – erst Dateien löschen".into()));
        }
        let mut rnd = [0u8; 3];
        rand::thread_rng().fill_bytes(&mut rnd);
        let name = format!("{}-{:02x}{:02x}{:02x}.{ext}", stem(original), rnd[0], rnd[1], rnd[2]);
        let tmp = dir.join(format!(".{name}.tmp"));
        std::fs::write(&tmp, bytes)?;
        std::fs::rename(&tmp, dir.join(&name))?;
        tracing::warn!("Dev-Panel: Asset {name} hochgeladen ({} KB)", bytes.len() / 1024);
        Ok(FileInfo { name, size: bytes.len() as u64, kind })
    }

    /// Datei löschen; Verweise darauf werden aus der Zuordnung entfernt
    pub fn delete(&self, name: &str) -> Result<(), AssetError> {
        let path = self.file_path(name)?;
        if !path.is_file() {
            return Err(AssetError::NotFound(name.into()));
        }
        let mut m = self.manifest();
        // get_mut statt m["…"]: der Index-Zugriff würde fehlende Bereiche als null anlegen
        if let Some(sfx) = m.get_mut("sfx").and_then(Value::as_object_mut) {
            sfx.retain(|_, v| v != name);
        }
        if let Some(music) = m.get_mut("music").and_then(Value::as_object_mut) {
            for list in music.values_mut().filter_map(Value::as_array_mut) {
                list.retain(|t| t["file"] != name);
            }
        }
        if let Some(obj) = m.as_object_mut() {
            obj.retain(|k, v| k != "background" || v["file"] != name);
        }
        self.save_manifest(m)?;
        std::fs::remove_file(path)?;
        tracing::warn!("Dev-Panel: Asset {name} gelöscht");
        Ok(())
    }

    fn validate(&self, m: &Value) -> Result<(), AssetError> {
        let bad = |msg: String| Err(AssetError::Invalid(msg));
        let Some(obj) = m.as_object() else { return bad("Zuordnung muss ein Objekt sein".into()) };
        if let Some(k) = obj.keys().find(|k| !["sfx", "music", "background"].contains(&k.as_str())) {
            return bad(format!("unbekannter Bereich „{k}“"));
        }
        if let Some(sfx) = m.get("sfx").filter(|v| !v.is_null()) {
            let Some(sfx) = sfx.as_object() else { return bad("sfx muss ein Objekt sein".into()) };
            for (slot, file) in sfx {
                if !SFX_SLOTS.iter().any(|(s, _)| s == slot) {
                    return bad(format!("unbekannter Soundeffekt „{slot}“"));
                }
                if !file.as_str().is_some_and(|f| self.exists(f, Kind::Audio)) {
                    return bad(format!("Soundeffekt {slot}: Audiodatei {file} fehlt"));
                }
            }
        }
        if let Some(music) = m.get("music").filter(|v| !v.is_null()) {
            let Some(music) = music.as_object() else { return bad("music muss ein Objekt sein".into()) };
            for (slot, list) in music {
                if !MUSIC_SLOTS.iter().any(|(s, _)| s == slot) {
                    return bad(format!("unbekannte Playlist „{slot}“"));
                }
                let Some(list) = list.as_array() else { return bad(format!("Playlist {slot} muss eine Liste sein")) };
                for t in list {
                    if !t["file"].as_str().is_some_and(|f| self.exists(f, Kind::Audio)) {
                        return bad(format!("Playlist {slot}: Audiodatei {} fehlt", t["file"]));
                    }
                    if !t["start"].as_f64().is_some_and(|s| (0.0..=36000.0).contains(&s)) {
                        return bad(format!("Playlist {slot}: Start muss 0–36000 Sekunden sein"));
                    }
                    if !t["fade"].as_f64().is_some_and(|f| (0.0..=30.0).contains(&f)) {
                        return bad(format!("Playlist {slot}: Einblenden muss 0–30 Sekunden sein"));
                    }
                    // Nennung der Künstler (optional): Titel, Künstler, Link
                    for (key, max) in [("title", 120), ("artist", 120), ("link", 300)] {
                        match &t[key] {
                            Value::Null => {}
                            Value::String(s) if s.chars().count() <= max => {}
                            _ => return bad(format!("Playlist {slot}: {key} höchstens {max} Zeichen")),
                        }
                    }
                    if let Some(link) = t["link"].as_str().filter(|l| !l.is_empty())
                        && !(link.starts_with("https://") || link.starts_with("http://"))
                    {
                        return bad(format!("Playlist {slot}: Link muss mit https:// beginnen"));
                    }
                }
            }
        }
        if let Some(bg) = m.get("background").filter(|v| !v.is_null()) {
            if !bg["file"].as_str().is_some_and(|f| self.exists(f, Kind::Image)) {
                return bad(format!("Hintergrund: Bilddatei {} fehlt", bg["file"]));
            }
            if !bg["dim"].as_f64().is_some_and(|d| (0.0..=0.95).contains(&d)) {
                return bad("Hintergrund: Abdunkeln muss 0–0,95 sein".into());
            }
        }
        Ok(())
    }

    /// Neue Zuordnung prüfen und speichern
    pub fn save_manifest(&self, m: Value) -> Result<(), AssetError> {
        let path = self.manifest_path().ok_or(AssetError::Disabled)?;
        self.validate(&m)?;
        write_atomic(&path, &serde_json::to_string_pretty(&m).expect("JSON serialisierbar"))?;
        *self.manifest.write().expect("assets lock") = m;
        Ok(())
    }
}

fn write_atomic(path: &Path, text: &str) -> std::io::Result<()> {
    let tmp = path.with_extension("tmp");
    std::fs::write(&tmp, text)?;
    std::fs::rename(tmp, path)
}

#[cfg(test)]
mod tests {
    use super::*;

    const MP3: &[u8] = b"ID3\x04\x00\x00\x00\x00\x00\x00rest";
    const PNG: &[u8] = b"\x89PNG\r\n\x1a\n....";

    fn store() -> (AssetStore, PathBuf) {
        let dir = std::env::temp_dir().join(format!("pr0arena-assets-{}-{}", std::process::id(), rand::random::<u32>()));
        (AssetStore::open(dir.to_str()), dir)
    }

    #[test]
    fn sniffs_image_types() {
        let avif = b"\0\0\0 ftypavif\0\0\0\0avifmif1";
        assert_eq!(sniff(avif), Some((Kind::Image, "avif")), "nicht als m4a");
        assert_eq!(sniff(b"\0\0\0 ftypM4A \0\0\0\0"), Some((Kind::Audio, "m4a")));
        assert_eq!(sniff(b"GIF89a\0\0"), Some((Kind::Image, "gif")));
        assert_eq!(kind_of("x-123abc.avif"), Some(Kind::Image));
    }

    #[test]
    fn upload_sniffs_type_and_names_safely() {
        let (s, dir) = store();
        let f = s.upload("../Mein Song (Final).MP3", MP3).unwrap();
        assert!(f.name.starts_with("mein-song-final-") && f.name.ends_with(".mp3"), "{}", f.name);
        assert_eq!(f.kind, Kind::Audio);
        assert!(s.upload("x.mp3", b"<html><script>").is_err(), "kein Audio/Bild");
        let img = s.upload("bild.png", PNG).unwrap();
        assert_eq!(img.kind, Kind::Image);
        assert_eq!(s.files().unwrap().len(), 2);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn manifest_is_checked_and_delete_removes_references() {
        let (s, dir) = store();
        let song = s.upload("song.mp3", MP3).unwrap().name;
        let bg = s.upload("bg.png", PNG).unwrap().name;
        let m = json!({
            "sfx": { "click": song },
            "music": { "lobby": [{ "file": song, "start": 12, "fade": 2, "title": "Adrift", "artist": "Hayden Folker", "link": "https://www.youtube.com/watch?v=Ifzb0BZyzT0" }] },
            "background": { "file": bg, "dim": 0.5 },
        });
        s.save_manifest(m).unwrap();
        assert!(s.save_manifest(json!({ "sfx": { "overload": song } })).is_err(), "kein Platz");
        assert!(s.save_manifest(json!({ "sfx": { "click": bg } })).is_err(), "Bild als Sound");
        assert!(s.save_manifest(json!({ "background": { "file": song, "dim": 0.5 } })).is_err(), "Audio als Bild");
        assert!(s.save_manifest(json!({ "music": { "lobby": [{ "file": "fehlt.mp3", "start": 0, "fade": 2 }] } })).is_err());
        assert!(
            s.save_manifest(json!({ "music": { "lobby": [{ "file": song, "start": 0, "fade": 2, "link": "javascript:alert(1)" }] } }))
                .is_err(),
            "nur http(s)-Links"
        );

        s.delete(&song).unwrap();
        let m = s.manifest();
        assert!(m["sfx"].as_object().unwrap().is_empty());
        assert!(m["music"]["lobby"].as_array().unwrap().is_empty());
        assert_eq!(m["background"]["file"], bg.as_str(), "Hintergrund bleibt");
        assert!(s.delete("../etc.passwd").is_err());

        let reopened = AssetStore::open(dir.to_str());
        assert_eq!(reopened.manifest(), m, "Zuordnung überlebt Neustart");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn disabled_without_dir() {
        let s = AssetStore::open(None);
        assert!(!s.enabled());
        assert!(matches!(s.upload("a.mp3", MP3), Err(AssetError::Disabled)));
        assert_eq!(s.manifest(), json!({}));
    }
}
