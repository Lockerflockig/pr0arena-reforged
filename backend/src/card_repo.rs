//! Kartenkatalog für eigene Konten: Karten, Versionen und Grundwerte.
//!
//! - **Bilder** kommen aus dem Karten-Repo (`CARDS_DIR`, Klon von codeberg.org/unnamed1/pr0game-TCG-Cards –
//!   dort liegen nur Bilder). Die Arena liefert sie unter `/cards/…` aus.
//! - **Karten und Grundwerte** stehen in `DATA_DIR/cards.json` (unsere Datei). Beim ersten Start wird sie aus
//!   `CARDS_DIR/cards.json` übernommen (falls dort eine liegt), sonst aus der mitgelieferten `cards.default.json`.
//!   Neue Bilder aus dem Repo ordnet man im Dev-Panel zu (neue Version einer Karte oder neue Karte) – das
//!   landet hier. Eigene Werte fürs Balancing liegen getrennt in `card_overrides.json` (`cards.rs`).
//! - **IDs** stehen fest in jedem Eintrag (`id`). Fehlt sie (alte Datei), gilt die Position (ab 1) – wie
//!   bisher, damit bestehende Decks gültig bleiben. Exemplar-IDs = Basis-ID × 100 + Platz der Version in
//!   [`VERSIONS`].
//!
//! Solange es keinen Besitz gibt, hat jedes eigene Konto jede Karte in jeder Version (PLAN.md, K4).

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::RwLock;

use serde::{Deserialize, Serialize};

use crate::data::OwnedCard;
use crate::engine::Stat;

/// Mitgelieferte Kartenliste (gleich `devapi/cards.json`) für den allerersten Start
const DEFAULT_CARDS: &str = include_str!("cards.default.json");

/// Alle bekannten Versionen; die Reihenfolge bestimmt die Exemplar-IDs → nur hinten ergänzen
pub const VERSIONS: [&str; 14] = [
    "common",
    "common_holo",
    "semi_rare",
    "semi_rare_holo",
    "rainbow_rare",
    "rainbow_rare_holo",
    "gold",
    "artwork",
    "artwork_holo",
    "common_animated",
    "semi_rare_animated",
    "rainbow_rare_animated",
    "tagteam_common_animated",
    "tagteam_rainbow_rare_animated",
];

/// Werte einer Karte (Reihenfolge wie auf den Karten)
pub const STATS: [&str; 6] = ["rep", "dip", "agg", "end", "tac", "act"];
const IMAGE_EXT: [&str; 6] = ["png", "gif", "jpg", "jpeg", "webp", "avif"];

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CardDef {
    /// Feste Basis-ID (fehlt nur in alten Dateien → Position)
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub id: Option<i64>,
    pub name: String,
    pub set: String,
    pub stats: BTreeMap<String, u32>,
    /// Version → Bildpfad relativ zu `CARDS_DIR`
    pub versions: BTreeMap<String, String>,
    /// weitere Felder (z.B. `overall`) bleiben beim Speichern erhalten
    #[serde(flatten)]
    pub extra: serde_json::Map<String, serde_json::Value>,
}

/// Neue Karte aus dem Dev-Panel
#[derive(Debug, Clone, Deserialize)]
pub struct NewCard {
    pub name: String,
    pub set: String,
    pub stats: BTreeMap<String, u32>,
}

/// `rainbow_rare_holo` → `Rainbow Rare Holo`
fn label(version: &str) -> String {
    version
        .split('_')
        .map(|w| {
            let mut c = w.chars();
            c.next().map(|f| f.to_uppercase().chain(c).collect()).unwrap_or_default()
        })
        .collect::<Vec<String>>()
        .join(" ")
}

/// Pfad → URL unter `/cards/` (Dateinamen enthalten Leerzeichen, &, : … → jedes Segment kodieren)
pub fn image_url(path: &str) -> String {
    let encoded: Vec<String> = path
        .split('/')
        .map(|seg| {
            seg.bytes()
                .map(|b| match b {
                    b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'.' | b'_' | b'~' => (b as char).to_string(),
                    _ => format!("%{b:02X}"),
                })
                .collect()
        })
        .collect();
    format!("/cards/{}", encoded.join("/"))
}

/// Fehlende IDs vergeben: Position (ab 1), bei Kollision die nächste freie
fn assign_ids(defs: &mut [CardDef]) -> bool {
    let mut used: BTreeSet<i64> = defs.iter().filter_map(|d| d.id).collect();
    let mut changed = false;
    for (i, d) in defs.iter_mut().enumerate() {
        if d.id.is_none() {
            let mut id = i as i64 + 1;
            while used.contains(&id) {
                id = used.last().copied().unwrap_or(0) + 1;
            }
            used.insert(id);
            d.id = Some(id);
            changed = true;
        }
    }
    changed
}

fn owned_cards(defs: &[CardDef]) -> Vec<OwnedCard> {
    let mut cards = Vec::new();
    for def in defs {
        let base_id = def.id.unwrap_or_default();
        // Werte wie bei pr0data/devapi: Kürzel in Großbuchstaben, feste Reihenfolge
        let stats: Vec<Stat> = STATS.iter().filter_map(|k| def.stats.get(*k).map(|v| Stat { name: k.to_uppercase(), value: *v })).collect();
        for (slot, version) in VERSIONS.iter().enumerate() {
            let Some(image) = def.versions.get(*version) else { continue };
            cards.push(OwnedCard {
                id: base_id * 100 + slot as i64,
                base_card_id: base_id,
                name: def.name.clone(),
                variant: Some(label(version)),
                image_url: image_url(image),
                set: Some(def.set.clone()),
                stats: stats.clone(),
            });
        }
        if let Some(v) = def.versions.keys().find(|v| !VERSIONS.contains(&v.as_str())) {
            tracing::warn!("cards.json: {} hat unbekannte Version „{v}“ – übersprungen", def.name);
        }
    }
    cards
}

fn parse(json: &str) -> Result<Vec<CardDef>, String> {
    serde_json::from_str(json).map_err(|e| format!("cards.json ungültig: {e}"))
}

struct State {
    defs: Vec<CardDef>,
    cards: Vec<OwnedCard>,
}

pub struct CardRepo {
    /// Bilder (Klon des Karten-Repos)
    images: PathBuf,
    /// Unsere `cards.json` (ohne `DATA_DIR` nur im Speicher)
    master: Option<PathBuf>,
    state: RwLock<State>,
}

impl CardRepo {
    /// Öffnen: `DATA_DIR/cards.json`, beim ersten Start übernommen aus `CARDS_DIR/cards.json` oder der
    /// mitgelieferten Liste. Fehlende IDs werden vergeben und gespeichert.
    pub fn open(images: &Path, data_dir: Option<&Path>) -> Result<Self, String> {
        let master = data_dir.map(|d| d.join("cards.json"));
        let legacy = images.join("cards.json");
        let text = match &master {
            Some(m) if m.exists() => std::fs::read_to_string(m).map_err(|e| format!("{} nicht lesbar: {e}", m.display()))?,
            _ if legacy.exists() => std::fs::read_to_string(&legacy).map_err(|e| format!("{} nicht lesbar: {e}", legacy.display()))?,
            _ => DEFAULT_CARDS.to_string(),
        };
        let mut defs = parse(&text)?;
        let changed = assign_ids(&mut defs);
        let repo = Self { images: images.to_path_buf(), master, state: RwLock::new(State { cards: owned_cards(&defs), defs }) };
        if changed || repo.master.as_ref().is_some_and(|m| !m.exists()) {
            repo.save()?;
        }
        Ok(repo)
    }

    /// Aus einer Zeichenkette (Tests)
    pub fn parse(json: &str) -> Result<Self, String> {
        let mut defs = parse(json)?;
        assign_ids(&mut defs);
        Ok(Self { images: PathBuf::new(), master: None, state: RwLock::new(State { cards: owned_cards(&defs), defs }) })
    }

    fn save(&self) -> Result<(), String> {
        let Some(m) = &self.master else { return Ok(()) };
        let defs = &self.state.read().expect("Karten-Lock").defs;
        let json = serde_json::to_string_pretty(defs).expect("serialisierbar");
        let tmp = m.with_extension("json.tmp");
        std::fs::write(&tmp, json).and_then(|_| std::fs::rename(&tmp, m)).map_err(|e| format!("{} nicht gespeichert: {e}", m.display()))
    }

    /// `cards.json` neu einlesen (z.B. nach Änderungen von Hand) – Bilder werden ohnehin bei jedem Abruf gelesen
    pub fn reload(&self) -> Result<usize, String> {
        let Some(m) = &self.master else { return Ok(self.len()) };
        let mut defs = parse(&std::fs::read_to_string(m).map_err(|e| format!("{} nicht lesbar: {e}", m.display()))?)?;
        let changed = assign_ids(&mut defs);
        *self.state.write().expect("Karten-Lock") = State { cards: owned_cards(&defs), defs };
        if changed {
            self.save()?;
        }
        Ok(self.len())
    }

    /// Sammlung eines eigenen Kontos: alles
    pub fn all(&self) -> Vec<OwnedCard> {
        self.state.read().expect("Karten-Lock").cards.clone()
    }

    /// Nur Versionen, deren Bild im Repo wirklich liegt (Booster ziehen nichts, was sich nicht anzeigen lässt).
    /// Gibt es gar keine Bilder (Entwicklung ohne Karten-Repo), zählt alles.
    pub fn with_images(&self) -> Vec<OwnedCard> {
        let st = self.state.read().expect("Karten-Lock");
        let present: BTreeSet<i64> = st
            .defs
            .iter()
            .flat_map(|d| {
                let base = d.id.unwrap_or_default();
                VERSIONS.iter().enumerate().filter_map(move |(slot, v)| {
                    d.versions.get(*v).filter(|p| self.images.join(p).is_file()).map(|_| base * 100 + slot as i64)
                })
            })
            .collect();
        if present.is_empty() {
            return st.cards.clone();
        }
        st.cards.iter().filter(|c| present.contains(&c.id)).cloned().collect()
    }

    pub fn len(&self) -> usize {
        self.state.read().expect("Karten-Lock").cards.len()
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// Alle Karten (Dev-Panel)
    pub fn defs(&self) -> Vec<CardDef> {
        self.state.read().expect("Karten-Lock").defs.clone()
    }

    /// Bilder im Repo, die keiner Karte zugeordnet sind (relativ, `/` als Trenner, sortiert)
    pub fn uncategorized(&self) -> Vec<String> {
        let used: BTreeSet<String> =
            self.state.read().expect("Karten-Lock").defs.iter().flat_map(|d| d.versions.values().cloned()).collect();
        let mut out = Vec::new();
        let mut stack = vec![self.images.clone()];
        while let Some(dir) = stack.pop() {
            let Ok(entries) = std::fs::read_dir(&dir) else { continue };
            for e in entries.flatten() {
                let path = e.path();
                let name = e.file_name().to_string_lossy().to_string();
                if name.starts_with('.') {
                    continue; // .git usw.
                }
                if path.is_dir() {
                    stack.push(path);
                } else if IMAGE_EXT.iter().any(|x| name.to_lowercase().ends_with(&format!(".{x}"))) {
                    let Ok(rel) = path.strip_prefix(&self.images) else { continue };
                    let rel = rel.components().map(|c| c.as_os_str().to_string_lossy()).collect::<Vec<_>>().join("/");
                    if !used.contains(&rel) {
                        out.push(rel);
                    }
                }
            }
        }
        out.sort();
        out
    }

    fn check_image(&self, path: &str) -> Result<(), String> {
        if path.is_empty() || path.contains("..") || path.starts_with('/') || path.contains('\\') {
            return Err("Bildpfad ungültig".into());
        }
        if !self.images.join(path).is_file() {
            return Err(format!("Bild {path} gibt es im Karten-Repo nicht"));
        }
        let taken = self.state.read().expect("Karten-Lock").defs.iter().any(|d| d.versions.values().any(|v| v == path));
        if taken {
            return Err(format!("Bild {path} ist schon zugeordnet"));
        }
        Ok(())
    }

    fn update(&self, f: impl FnOnce(&mut Vec<CardDef>) -> Result<(), String>) -> Result<(), String> {
        {
            let mut st = self.state.write().expect("Karten-Lock");
            let mut defs = st.defs.clone();
            f(&mut defs)?;
            *st = State { cards: owned_cards(&defs), defs };
        }
        self.save()
    }

    /// Bild als (neue) Version einer bestehenden Karte zuordnen
    pub fn add_version(&self, card_id: i64, version: &str, path: &str) -> Result<String, String> {
        if !VERSIONS.contains(&version) {
            return Err(format!("unbekannte Version „{version}“"));
        }
        self.check_image(path)?;
        let mut name = String::new();
        self.update(|defs| {
            let def = defs.iter_mut().find(|d| d.id == Some(card_id)).ok_or("Karte gibt es nicht")?;
            if def.versions.contains_key(version) {
                return Err(format!("{} hat schon „{}“", def.name, label(version)));
            }
            def.versions.insert(version.to_string(), path.to_string());
            name = def.name.clone();
            Ok(())
        })?;
        Ok(name)
    }

    /// Neue Karte mit erstem Bild anlegen; gibt die neue ID zurück
    pub fn add_card(&self, card: &NewCard, version: &str, path: &str) -> Result<i64, String> {
        let name = card.name.trim();
        if name.is_empty() || name.chars().count() > 60 {
            return Err("Name: 1–60 Zeichen".into());
        }
        let set_ok = !card.set.is_empty()
            && card.set.len() <= 40
            && card.set.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_');
        if !set_ok {
            return Err("Set: a–z, 0–9 und _".into());
        }
        if STATS.iter().any(|k| card.stats.get(*k).is_none_or(|v| *v > 99)) || card.stats.len() != STATS.len() {
            return Err("Werte: alle sechs (REP, DIP, AGG, END, TAC, ACT) von 0 bis 99".into());
        }
        if !VERSIONS.contains(&version) {
            return Err(format!("unbekannte Version „{version}“"));
        }
        self.check_image(path)?;
        let mut id = 0;
        self.update(|defs| {
            if defs.iter().any(|d| d.name.eq_ignore_ascii_case(name) && d.set == card.set) {
                return Err(format!("{name} gibt es in {} schon", card.set));
            }
            id = defs.iter().filter_map(|d| d.id).max().unwrap_or(0) + 1;
            defs.push(CardDef {
                id: Some(id),
                name: name.to_string(),
                set: card.set.clone(),
                stats: card.stats.clone(),
                versions: BTreeMap::from([(version.to_string(), path.to_string())]),
                extra: serde_json::Map::new(),
            });
            Ok(())
        })?;
        Ok(id)
    }

    /// Zuordnung einer Version entfernen (Bild wird wieder „nicht eingeordnet“). Die letzte Version einer
    /// Karte bleibt – Karten verschwinden nicht, sonst wären Decks kaputt.
    pub fn remove_version(&self, card_id: i64, version: &str) -> Result<String, String> {
        let mut name = String::new();
        self.update(|defs| {
            let def = defs.iter_mut().find(|d| d.id == Some(card_id)).ok_or("Karte gibt es nicht")?;
            if !def.versions.contains_key(version) {
                return Err("Version gibt es nicht".into());
            }
            if def.versions.len() == 1 {
                return Err("Die letzte Version einer Karte bleibt".into());
            }
            def.versions.remove(version);
            name = def.name.clone();
            Ok(())
        })?;
        Ok(name)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn with_images_skips_versions_whose_image_is_missing() {
        let json = r#"[{"name":"Cornag","set":"classic","stats":{"rep":1},
            "versions":{"common":"common/a.png","common_holo":"common-holo/a.gif"}}]"#;
        let mut repo = CardRepo::parse(json).unwrap();
        // ohne ein einziges Bild (Entwicklung): alles
        repo.images = std::env::temp_dir().join(format!("pr0arena-test-noimg-{}", std::process::id()));
        assert_eq!(repo.with_images().len(), 2);
        // nur das PNG liegt da → das GIF fällt raus
        let dir = std::env::temp_dir().join(format!("pr0arena-test-img-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("common")).unwrap();
        std::fs::write(dir.join("common/a.png"), b"x").unwrap();
        repo.images = dir.clone();
        let cards = repo.with_images();
        assert_eq!(cards.len(), 1);
        assert_eq!(cards[0].variant.as_deref(), Some("Common"));
        std::fs::remove_dir_all(dir).ok();
    }

    #[test]
    fn versions_ids_and_urls() {
        let json = r#"[
          {"name":"Cornag","set":"classic","overall":93,"stats":{"rep":98,"dip":98,"agg":92,"end":72,"tac":94,"act":96},
           "versions":{"common":"common/Folie1.PNG","artwork":"artworks/fullart-41.PNG","rainbow_rare_holo":"rainbow-holo/Folie1.gif"}},
          {"name":"Masterspiel & Reed","set":"u1l","stats":{"rep":1,"dip":2,"agg":3,"end":4,"tac":5,"act":6},
           "versions":{"tagteam_common_animated":"u1l-holo/Tag-Team:_Masterspiel_&_Reed_common.gif","neu":"x.png"}}
        ]"#;
        let repo = CardRepo::parse(json).unwrap();
        let cards = repo.all();
        assert_eq!(cards.len(), 4, "unbekannte Version übersprungen");
        let ids: Vec<i64> = cards.iter().map(|c| c.id).collect();
        assert_eq!(ids, vec![100, 105, 107, 212]);
        assert_eq!(cards[1].variant.as_deref(), Some("Rainbow Rare Holo"));
        assert_eq!(cards[0].stats[0], Stat { name: "REP".into(), value: 98 });
        assert_eq!(cards[0].set.as_deref(), Some("classic"));
        assert_eq!(cards[3].image_url, "/cards/u1l-holo/Tag-Team%3A_Masterspiel_%26_Reed_common.gif");
        assert_eq!(cards[3].base_card_id, 2);
    }

    #[test]
    fn bundled_list_matches_devapi() {
        assert_eq!(parse(DEFAULT_CARDS).unwrap(), parse(include_str!("../../devapi/cards.json")).unwrap());
    }

    #[test]
    fn ids_follow_position_once_and_stay() {
        let mut defs = parse(
            r#"[{"id":5,"name":"A","set":"s","stats":{},"versions":{}},{"name":"B","set":"s","stats":{},"versions":{}},
            {"name":"C","set":"s","stats":{},"versions":{}}]"#,
        )
        .unwrap();
        assert!(assign_ids(&mut defs));
        let ids: Vec<_> = defs.iter().map(|d| d.id.unwrap()).collect();
        assert_eq!(ids, vec![5, 2, 3], "fehlende → Position");
        assert!(!assign_ids(&mut defs), "danach fest");
    }

    fn temp_repo() -> (CardRepo, PathBuf) {
        let root = std::env::temp_dir().join(format!("pr0arena-cardrepo-{}-{}", std::process::id(), rand::random::<u32>()));
        let images = root.join("images");
        let data = root.join("data");
        for p in ["common/Folie1.PNG", "promo/Cornag-promo.png", "promo/Neu.png", ".git/x.png"] {
            let f = images.join(p);
            std::fs::create_dir_all(f.parent().unwrap()).unwrap();
            std::fs::write(f, b"x").unwrap();
        }
        std::fs::create_dir_all(&data).unwrap();
        std::fs::write(
            images.join("cards.json"),
            r#"[{"name":"Cornag","set":"classic","overall":93,"stats":{"rep":1,"dip":2,"agg":3,"end":4,"tac":5,"act":6},"versions":{"common":"common/Folie1.PNG"}}]"#,
        )
        .unwrap();
        (CardRepo::open(&images, Some(&data)).unwrap(), root)
    }

    #[test]
    fn first_start_copies_list_with_ids_and_keeps_extra_fields() {
        let (repo, root) = temp_repo();
        let saved: Vec<CardDef> = parse(&std::fs::read_to_string(root.join("data/cards.json")).unwrap()).unwrap();
        assert_eq!(saved[0].id, Some(1));
        assert_eq!(saved[0].extra["overall"], 93);
        assert_eq!(repo.uncategorized(), vec!["promo/Cornag-promo.png", "promo/Neu.png"], ".git und zugeordnete Bilder fehlen");
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn categorize_new_version_new_card_and_undo() {
        let (repo, root) = temp_repo();
        let stats: BTreeMap<String, u32> = STATS.iter().map(|k| (k.to_string(), 50)).collect();
        assert_eq!(repo.add_version(1, "artwork", "promo/Cornag-promo.png").unwrap(), "Cornag");
        assert!(repo.add_version(1, "artwork", "promo/Neu.png").is_err(), "Version schon belegt");
        assert!(repo.add_version(1, "common_holo", "promo/Cornag-promo.png").is_err(), "Bild schon zugeordnet");
        assert!(repo.add_version(1, "common_holo", "../etc/passwd").is_err());
        assert!(repo.add_version(1, "erfunden", "promo/Neu.png").is_err());
        assert!(
            repo.add_card(&NewCard { name: "Neu".into(), set: "promo".into(), stats: BTreeMap::new() }, "common", "promo/Neu.png").is_err()
        );
        let id =
            repo.add_card(&NewCard { name: "Neu".into(), set: "promo".into(), stats: stats.clone() }, "common", "promo/Neu.png").unwrap();
        assert_eq!(id, 2);
        assert!(repo.uncategorized().is_empty());
        assert_eq!(repo.all().iter().filter(|c| c.base_card_id == 1).count(), 2);
        // gespeichert und nach dem Neueinlesen noch da
        assert_eq!(repo.reload().unwrap(), 3);
        assert_eq!(repo.remove_version(1, "artwork").unwrap(), "Cornag");
        assert!(repo.remove_version(2, "common").is_err(), "letzte Version bleibt");
        assert_eq!(repo.uncategorized(), vec!["promo/Cornag-promo.png"]);
        let _ = std::fs::remove_dir_all(root);
    }
}
