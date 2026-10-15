//! Im Dev-Panel veröffentlichte Patchnotes (`DATA_DIR/patchnotes.json`), öffentlich unter
//! `/live/patchnotes.json`. Die Lobby zeigt sie zusammen mit `frontend/public/patchnotes.json`.

use std::path::PathBuf;
use std::sync::RwLock;

use serde_json::{Value, json};

pub struct PatchNotes {
    path: Option<PathBuf>,
    list: RwLock<Value>,
}

/// Prüft die Liste: `[{ "date": "JJJJ-MM-TT", "title": "…", "items": ["…"] }]`
pub fn validate(v: &Value) -> Result<(), String> {
    let list = v.as_array().ok_or("Patchnotes müssen eine Liste sein")?;
    if list.len() > 200 {
        return Err("höchstens 200 Einträge".into());
    }
    for (i, n) in list.iter().enumerate() {
        let n_ = i + 1;
        let date = n["date"].as_str().unwrap_or("");
        let ok_date =
            date.len() == 10 && date.chars().enumerate().all(|(i, c)| if i == 4 || i == 7 { c == '-' } else { c.is_ascii_digit() });
        if !ok_date {
            return Err(format!("Eintrag {n_}: Datum als JJJJ-MM-TT"));
        }
        let title = n["title"].as_str().unwrap_or("").trim();
        if title.is_empty() || title.chars().count() > 80 {
            return Err(format!("Eintrag {n_}: Titel mit 1–80 Zeichen"));
        }
        let items = n["items"].as_array().ok_or(format!("Eintrag {n_}: items muss eine Liste sein"))?;
        if items.is_empty() || items.len() > 40 {
            return Err(format!("Eintrag {n_}: 1–40 Punkte"));
        }
        if items.iter().any(|it| it.as_str().is_none_or(|s| s.trim().is_empty() || s.chars().count() > 300)) {
            return Err(format!("Eintrag {n_}: Punkte mit 1–300 Zeichen"));
        }
        if n.as_object().is_some_and(|o| o.keys().any(|k| !["date", "title", "items"].contains(&k.as_str()))) {
            return Err(format!("Eintrag {n_}: nur date, title, items"));
        }
    }
    Ok(())
}

impl PatchNotes {
    pub fn open(path: Option<PathBuf>) -> Self {
        let mut list = json!([]);
        if let Some(p) = &path {
            match std::fs::read_to_string(p) {
                Ok(text) => match serde_json::from_str::<Value>(&text).map_err(|e| e.to_string()).and_then(|v| {
                    validate(&v)?;
                    Ok(v)
                }) {
                    Ok(v) => list = v,
                    Err(e) => tracing::error!("Patchnotes {} ungültig ({e}) – ignoriert", p.display()),
                },
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
                Err(e) => tracing::error!("Patchnotes {} nicht lesbar ({e})", p.display()),
            }
        }
        Self { path, list: RwLock::new(list) }
    }

    pub fn get(&self) -> Value {
        self.list.read().expect("patchnotes lock").clone()
    }

    /// Liste ersetzen (neueste zuerst wird beim Anzeigen sortiert)
    pub fn set(&self, v: Value) -> Result<(), String> {
        validate(&v)?;
        if let Some(p) = &self.path {
            let tmp = p.with_extension("tmp");
            std::fs::write(&tmp, serde_json::to_string_pretty(&v).expect("JSON serialisierbar"))
                .and_then(|_| std::fs::rename(&tmp, p))
                .map_err(|e| format!("Speicherfehler: {e}"))?;
        }
        *self.list.write().expect("patchnotes lock") = v;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validates_entries() {
        let ok = json!([{ "date": "2026-10-12", "title": "Balancing", "items": ["Rapidfire +15"] }]);
        assert!(validate(&ok).is_ok());
        assert!(validate(&json!([{ "date": "12.10.2026", "title": "x", "items": ["a"] }])).is_err());
        assert!(validate(&json!([{ "date": "2026-10-12", "title": "", "items": ["a"] }])).is_err());
        assert!(validate(&json!([{ "date": "2026-10-12", "title": "x", "items": [] }])).is_err());
        assert!(validate(&json!([{ "date": "2026-10-12", "title": "x", "items": ["a"], "html": "<b>" }])).is_err());
    }
}
