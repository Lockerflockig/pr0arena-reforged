//! Wertfelder für Kartenbilder, im Dev-Panel per Klick-Werkzeug aufgezogen (`DATA_DIR/card_layouts.json`),
//! öffentlich unter `/live/card-layouts.json`. Das Frontend prüft diese Layouts vor den eingebauten
//! (`frontend/src/cardLayouts.ts`) – so lassen sich Artworks, Promos und neue Sets ohne Code-Update abdecken.
//!
//! Zuordnung über `pattern`: Pfad der Bild-URL mit `*` als Platzhalter (Groß-/Kleinschreibung egal),
//! z.B. `*/artworks/fullart-41.PNG` für ein einzelnes Bild oder `*/promo/*_common.png` für eine Vorlage.

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::RwLock;

use serde::{Deserialize, Serialize};

/// Eigenschaften, für die es Felder geben kann
pub const STATS: [&str; 6] = ["REP", "DIP", "AGG", "END", "TAC", "ACT"];
const MAX_LAYOUTS: usize = 2000;
/// Höchstens so viele `*` je Muster – jedes Spiel prüft die Muster bei jeder Karte; viele Platzhalter
/// machen den Vergleich unnötig teuer
pub const MAX_WILDCARDS: usize = 4;

/// Feld in Prozent des Bildes
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StatBox {
    pub left: f64,
    pub top: f64,
    pub width: f64,
    pub height: f64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LayoutFont {
    /// Segoe UI (Classic)
    Classic,
    /// Orbitron (neuere Sets)
    Techno,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CardLayoutDef {
    pub id: String,
    pub name: String,
    pub pattern: String,
    /// Breite / Höhe des Bildes
    pub aspect: f64,
    pub boxes: BTreeMap<String, StatBox>,
    /// Schriftgröße in Prozent der Bildbreite
    pub font_size: f64,
    /// Textabstand zum Feldrand in Prozent der Bildbreite
    pub text_inset: f64,
    pub font: LayoutFont,
    pub font_weight: u32,
    pub color: String,
    /// Rückfall, wenn die Hintergrundfarbe nicht messbar ist
    pub background: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub updated_by: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub updated_at: String,
}

fn css_color_ok(c: &str) -> bool {
    let hex = c.strip_prefix('#').is_some_and(|h| matches!(h.len(), 3 | 4 | 6 | 8) && h.chars().all(|c| c.is_ascii_hexdigit()));
    let rgb = c.strip_prefix("rgb(").and_then(|r| r.strip_suffix(')')).is_some_and(|inner| {
        let parts: Vec<&str> = inner.split(',').map(str::trim).collect();
        parts.len() == 3 && parts.iter().all(|p| p.parse::<u8>().is_ok())
    });
    hex || rgb
}

/// Prüft ein Layout aus dem Dev-Panel
pub fn validate(l: &CardLayoutDef) -> Result<(), String> {
    if l.id.is_empty() || l.id.len() > 60 || !l.id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_') {
        return Err("ID: 1–60 Zeichen, nur a–z, 0–9, - und _".into());
    }
    if l.name.trim().is_empty() || l.name.chars().count() > 80 {
        return Err("Name: 1–80 Zeichen".into());
    }
    let p = l.pattern.trim();
    if p.is_empty() || p.chars().count() > 300 || p.chars().any(|c| c.is_control() || c == '\\' || c == '?' || c == '#') {
        return Err("Muster: 1–300 Zeichen, ohne \\ ? #".into());
    }
    if p.chars().all(|c| c == '*' || c == '/') {
        return Err("Muster passt auf jedes Bild – bitte genauer".into());
    }
    if p.matches('*').count() > MAX_WILDCARDS {
        return Err(format!("Muster: höchstens {MAX_WILDCARDS} *"));
    }
    if !(0.3..=2.0).contains(&l.aspect) {
        return Err("Seitenverhältnis 0,3–2".into());
    }
    if l.boxes.is_empty() {
        return Err("Mindestens ein Feld aufziehen".into());
    }
    for (k, b) in &l.boxes {
        if !STATS.contains(&k.as_str()) {
            return Err(format!("Unbekannte Eigenschaft {k}"));
        }
        let ok = |v: f64| v.is_finite() && (0.0..=100.0).contains(&v);
        if !(ok(b.left) && ok(b.top) && ok(b.width) && ok(b.height)) || b.width < 0.5 || b.height < 0.5 {
            return Err(format!("Feld {k}: Werte 0–100 %, mindestens 0,5 % groß"));
        }
        if b.left + b.width > 100.5 || b.top + b.height > 100.5 {
            return Err(format!("Feld {k} ragt aus dem Bild"));
        }
    }
    if !(0.5..=20.0).contains(&l.font_size) || !(0.0..=10.0).contains(&l.text_inset) {
        return Err("Schriftgröße 0,5–20 %, Abstand 0–10 %".into());
    }
    if !(100..=900).contains(&l.font_weight) {
        return Err("Schriftstärke 100–900".into());
    }
    if !css_color_ok(&l.color) || !css_color_ok(&l.background) {
        return Err("Farben als #rrggbb oder rgb(r, g, b)".into());
    }
    Ok(())
}

pub struct CardLayouts {
    path: Option<PathBuf>,
    list: RwLock<Vec<CardLayoutDef>>,
}

impl CardLayouts {
    pub fn open(path: Option<PathBuf>) -> Self {
        let mut list = Vec::new();
        if let Some(p) = &path {
            match std::fs::read_to_string(p) {
                Ok(text) => match serde_json::from_str::<Vec<CardLayoutDef>>(&text) {
                    Ok(v) => {
                        // einzelne ungültige Einträge überspringen statt alles zu verwerfen
                        list = v
                            .into_iter()
                            .filter(|l| validate(l).map_err(|e| tracing::error!("Kartenlayout {} ungültig: {e}", l.id)).is_ok())
                            .collect()
                    }
                    Err(e) => tracing::error!("Kartenlayouts {} ungültig ({e}) – ignoriert", p.display()),
                },
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
                Err(e) => tracing::error!("Kartenlayouts {} nicht lesbar ({e})", p.display()),
            }
        }
        Self { path, list: RwLock::new(list) }
    }

    pub fn list(&self) -> Vec<CardLayoutDef> {
        self.list.read().expect("layouts lock").clone()
    }

    /// Für `/live/card-layouts.json`: ohne Admin-Namen und Zeitstempel (öffentlich lesbar)
    pub fn public(&self) -> Vec<CardLayoutDef> {
        self.list()
            .into_iter()
            .map(|mut l| {
                l.updated_by.clear();
                l.updated_at.clear();
                l
            })
            .collect()
    }

    fn save(&self, list: Vec<CardLayoutDef>) -> Result<(), String> {
        if let Some(p) = &self.path {
            let tmp = p.with_extension("tmp");
            std::fs::write(&tmp, serde_json::to_string_pretty(&list).expect("JSON serialisierbar"))
                .and_then(|_| std::fs::rename(&tmp, p))
                .map_err(|e| format!("Speicherfehler: {e}"))?;
        }
        *self.list.write().expect("layouts lock") = list;
        Ok(())
    }

    /// Anlegen oder ersetzen; gibt das vorherige Layout zurück
    pub fn upsert(&self, mut l: CardLayoutDef, by: &str) -> Result<Option<CardLayoutDef>, String> {
        l.pattern = l.pattern.trim().to_string();
        l.name = l.name.trim().to_string();
        validate(&l)?;
        l.updated_by = by.to_string();
        l.updated_at = chrono_now();
        let mut list = self.list();
        let old = list.iter().position(|x| x.id == l.id).map(|i| list.remove(i));
        if old.is_none() && list.len() >= MAX_LAYOUTS {
            return Err(format!("höchstens {MAX_LAYOUTS} Layouts"));
        }
        list.push(l);
        list.sort_by_key(|l| l.name.to_lowercase());
        self.save(list)?;
        Ok(old)
    }

    /// `false` = gab es nicht
    pub fn delete(&self, id: &str) -> Result<bool, String> {
        let mut list = self.list();
        let before = list.len();
        list.retain(|l| l.id != id);
        if list.len() == before {
            return Ok(false);
        }
        self.save(list)?;
        Ok(true)
    }

    /// Ganze Liste ersetzen (Import); alle Einträge müssen gültig sein
    pub fn replace(&self, list: Vec<CardLayoutDef>) -> Result<(), String> {
        if list.len() > MAX_LAYOUTS {
            return Err(format!("höchstens {MAX_LAYOUTS} Layouts"));
        }
        for l in &list {
            validate(l).map_err(|e| format!("{}: {e}", l.id))?;
        }
        self.save(list)
    }
}

/// UTC-Zeitstempel `YYYY-MM-DD HH:MM:SS` ohne zusätzliche Abhängigkeit
fn chrono_now() -> String {
    let secs = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0) as i64;
    let (days, rem) = (secs.div_euclid(86_400), secs.rem_euclid(86_400));
    // Tage seit 1970 → Datum (Howard Hinnant, civil_from_days)
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + if m <= 2 { 1 } else { 0 };
    format!("{y:04}-{m:02}-{d:02} {:02}:{:02}:{:02}", rem / 3600, rem % 3600 / 60, rem % 60)
}

#[cfg(test)]
mod tests {
    use super::*;

    pub fn sample(id: &str) -> CardLayoutDef {
        CardLayoutDef {
            id: id.into(),
            name: "Artwork Cornag".into(),
            pattern: "*/artworks/fullart-41.PNG".into(),
            aspect: 0.672,
            boxes: [("REP".to_string(), StatBox { left: 30.0, top: 60.0, width: 7.0, height: 3.0 })].into_iter().collect(),
            font_size: 5.0,
            text_inset: 0.9,
            font: LayoutFont::Classic,
            font_weight: 600,
            color: "rgb(178, 249, 249)".into(),
            background: "#030507".into(),
            updated_by: String::new(),
            updated_at: String::new(),
        }
    }

    #[test]
    fn validation() {
        assert!(validate(&sample("a")).is_ok());
        let bad = |f: fn(&mut CardLayoutDef)| {
            let mut l = sample("a");
            f(&mut l);
            validate(&l).is_err()
        };
        assert!(bad(|l| l.id = "mit leerzeichen".into()));
        assert!(bad(|l| l.pattern = "*".into()), "passt auf alles");
        assert!(bad(|l| l.pattern = "*/x?.png".into()));
        assert!(bad(|l| l.pattern = "*a*a*a*a*b.png".into()), "zu viele *");
        let mut ok = sample("a");
        ok.pattern = "*/promo/*_*.png".into();
        assert!(validate(&ok).is_ok());
        assert!(bad(|l| l.color = "red; background: url(x)".into()), "nur einfache Farben");
        assert!(bad(|l| l.boxes.clear()));
        assert!(bad(|l| {
            l.boxes.insert("XYZ".into(), StatBox { left: 1.0, top: 1.0, width: 2.0, height: 2.0 });
        }));
        assert!(bad(|l| {
            l.boxes.insert("DIP".into(), StatBox { left: 98.0, top: 1.0, width: 5.0, height: 2.0 });
        }));
        assert!(bad(|l| l.font_size = 50.0));
    }

    #[test]
    fn upsert_delete_and_reopen() {
        let path = std::env::temp_dir().join(format!("pr0arena-layouts-{}.json", std::process::id()));
        let _ = std::fs::remove_file(&path);
        {
            let s = CardLayouts::open(Some(path.clone()));
            assert_eq!(s.upsert(sample("a"), "admin").unwrap(), None);
            let mut b = sample("a");
            b.name = "Neu".into();
            assert!(s.upsert(b, "admin").unwrap().is_some(), "ersetzt");
            s.upsert(sample("b"), "admin").unwrap();
            assert!(s.delete("b").unwrap());
            assert!(!s.delete("b").unwrap());
        }
        let s = CardLayouts::open(Some(path.clone()));
        let list = s.list();
        assert_eq!(list.len(), 1);
        assert_eq!((list[0].name.as_str(), list[0].updated_by.as_str()), ("Neu", "admin"));
        assert_eq!(list[0].updated_at.len(), 19);
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn timestamp_format() {
        let t = chrono_now();
        assert!(t.starts_with("20") && t.as_bytes()[4] == b'-' && t.as_bytes()[10] == b' ', "{t}");
    }
}
