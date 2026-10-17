//! Kartenkatalog aus dem Karten-Repo (`CARDS_DIR`: `cards.json` + Bilder) für eigene Konten.
//!
//! Solange es keinen Besitz gibt, hat jedes eigene Konto jede Karte in jeder Version (siehe PLAN.md, K4).
//! Basiskarten-IDs = Position in `cards.json` (ab 1, wie in der devapi), Exemplar-IDs = Basis-ID × 100 +
//! Platz der Version in [`VERSIONS`] – beides bleibt stabil, solange `cards.json` nur hinten wächst.
//! Bilder liefert die Arena unter `/cards/…` selbst aus.

use std::collections::BTreeMap;
use std::path::Path;

use serde::Deserialize;

use crate::data::OwnedCard;
use crate::engine::Stat;

/// Alle bekannten Versionen; die Reihenfolge bestimmt die Exemplar-IDs → nur hinten ergänzen
const VERSIONS: [&str; 14] = [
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

#[derive(Deserialize)]
struct CardDef {
    name: String,
    set: String,
    stats: BTreeMap<String, u32>,
    /// Version → Bildpfad relativ zu `CARDS_DIR`
    versions: BTreeMap<String, String>,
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
fn image_url(path: &str) -> String {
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

pub struct CardRepo {
    cards: Vec<OwnedCard>,
}

impl CardRepo {
    /// `cards.json` aus dem Ordner lesen
    pub fn load(dir: &Path) -> Result<Self, String> {
        let path = dir.join("cards.json");
        let text = std::fs::read_to_string(&path).map_err(|e| format!("{} nicht lesbar: {e}", path.display()))?;
        Self::parse(&text)
    }

    pub fn parse(json: &str) -> Result<Self, String> {
        let defs: Vec<CardDef> = serde_json::from_str(json).map_err(|e| format!("cards.json ungültig: {e}"))?;
        let mut cards = Vec::new();
        for (i, def) in defs.iter().enumerate() {
            let base_id = i as i64 + 1;
            // Werte wie bei pr0data/devapi: Kürzel in Großbuchstaben, feste Reihenfolge
            let stats: Vec<Stat> = ["rep", "dip", "agg", "end", "tac", "act"]
                .iter()
                .filter_map(|k| def.stats.get(*k).map(|v| Stat { name: k.to_uppercase(), value: *v }))
                .collect();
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
        Ok(Self { cards })
    }

    /// Sammlung eines eigenen Kontos: alles
    pub fn all(&self) -> Vec<OwnedCard> {
        self.cards.clone()
    }

    pub fn len(&self) -> usize {
        self.cards.len()
    }

    pub fn is_empty(&self) -> bool {
        self.cards.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
}
