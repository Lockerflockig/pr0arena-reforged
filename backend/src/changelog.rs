//! Änderungsprotokoll des Dev-Panels: wer hat wann was geändert. Eine JSON-Zeile pro Eintrag in
//! `DATA_DIR/changelog.jsonl` (nur anhängen); ohne `DATA_DIR` nur im Speicher bis zum Neustart.
//! Jeder Eintrag hat lesbare Zeilen (`lines`) – daraus entstehen Patchnotes-Entwürfe.

use std::collections::VecDeque;
use std::io::Write;
use std::path::PathBuf;
use std::sync::Mutex;
use std::time::{SystemTime, UNIX_EPOCH};

use serde_json::{json, Value};

/// So viele Einträge hält das Panel bereit (die Datei behält alle)
const KEEP: usize = 1000;

pub struct ChangeLog {
    path: Option<PathBuf>,
    recent: Mutex<VecDeque<Value>>,
}

fn now_ms() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_millis() as u64).unwrap_or(0)
}

impl ChangeLog {
    pub fn open(path: Option<PathBuf>) -> Self {
        let mut recent = VecDeque::new();
        if let Some(p) = &path {
            match std::fs::read_to_string(p) {
                Ok(text) => {
                    for line in text.lines().filter(|l| !l.trim().is_empty()) {
                        match serde_json::from_str::<Value>(line) {
                            Ok(v) => recent.push_back(v),
                            Err(e) => tracing::warn!("Änderungsprotokoll: kaputte Zeile übersprungen ({e})"),
                        }
                        if recent.len() > KEEP {
                            recent.pop_front();
                        }
                    }
                }
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
                Err(e) => tracing::error!("Änderungsprotokoll {} nicht lesbar ({e})", p.display()),
            }
        }
        Self { path, recent: Mutex::new(recent) }
    }

    /// Neuer Eintrag; ohne lesbare Zeilen (nichts geändert) wird nichts gespeichert
    pub fn record(&self, who: &str, area: &str, lines: Vec<String>, details: Value) {
        if lines.is_empty() {
            return;
        }
        let mut recent = self.recent.lock().expect("changelog lock");
        let last = recent.back().and_then(|e| e["id"].as_u64()).unwrap_or(0);
        let at = now_ms();
        let entry = json!({ "id": at.max(last + 1), "at": at, "who": who, "area": area, "lines": lines, "details": details });
        if let Some(p) = &self.path {
            let written = std::fs::OpenOptions::new()
                .create(true)
                .append(true)
                .open(p)
                .and_then(|mut f| writeln!(f, "{entry}"));
            if let Err(e) = written {
                tracing::error!("Änderungsprotokoll {} nicht schreibbar ({e})", p.display());
            }
        }
        recent.push_back(entry);
        if recent.len() > KEEP {
            recent.pop_front();
        }
    }

    /// Neueste zuerst
    pub fn list(&self, limit: usize) -> Vec<Value> {
        self.recent.lock().expect("changelog lock").iter().rev().take(limit).cloned().collect()
    }

    pub fn persistent(&self) -> bool {
        self.path.is_some()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn records_survive_restart_and_empty_changes_are_skipped() {
        let path = std::env::temp_dir().join(format!("pr0arena-changelog-{}-{}.jsonl", std::process::id(), rand::random::<u32>()));
        let log = ChangeLog::open(Some(path.clone()));
        log.record("Anna", "settings", vec![], json!({}));
        log.record("Anna", "settings", vec!["Adventure · Rapidfire: Bonus: 10 → 15".into()], json!({}));
        log.record("Ben", "assets", vec!["Hintergrund: neues Bild".into()], json!({}));
        let list = log.list(10);
        assert_eq!(list.len(), 2);
        assert_eq!(list[0]["who"], "Ben", "neueste zuerst");
        assert!(list[0]["id"].as_u64() > list[1]["id"].as_u64());

        let reopened = ChangeLog::open(Some(path.clone()));
        assert_eq!(reopened.list(10), list);
        let _ = std::fs::remove_file(path);
    }
}
