//! Zugriff auf pr0data. In Produktion pr0data, in Tests ein Fake – der Rest des Servers kennt nur dieses Trait.
//!
//! Von pr0data braucht die Arena (gemeinsamer Schlüssel `X-ARENA-KEY`):
//! - den **Kartenkatalog** (`/api/getcards`): einmal beim Start und per Knopf im Dev-Panel
//! - die **Sammlung** eines Spielers (`/api/getusercards?user_id=`): Karten-IDs aus dem Katalog,
//!   dazu bei Bedarf ein eigenes Bild (signierte Karten)
//!
//! Name, ID und Profilbild kommen im Login-Token.
//! Decks, Ergebnisse, Einstellungen, Kartenrückseiten usw. liegen in eigenen Datenbanken.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::RwLock;

use async_trait::async_trait;
use serde::Serialize;
use serde_json::Value;

use crate::api::types::{ApiCard, ApiCombatValue, CardList, OwnedRef};
use crate::api::{ApiError, Pr0DataClient};
use crate::engine::{CardTemplate, Stat};

#[derive(Debug, Clone, Serialize, PartialEq, Eq, ts_rs::TS)]
pub struct DeckInfo {
    pub id: i64,
    pub name: String,
}

/// Karte in der Sammlung eines Users (Deck-Editor).
#[derive(Debug, Clone, Serialize, PartialEq, Eq, ts_rs::TS)]
pub struct OwnedCard {
    /// ID der Karte in ihrer Variante (kommt ins Deck)
    pub id: i64,
    pub base_card_id: i64,
    pub name: String,
    /// Variante, z.B. „Common“, „Holo“ (falls pr0data sie liefert)
    pub variant: Option<String>,
    pub image_url: String,
    /// Kartenset (falls pr0data es liefert)
    pub set: Option<String>,
    /// Aktuelle Werte (leer, falls pr0data sie nicht liefert)
    pub stats: Vec<Stat>,
}

impl OwnedCard {
    /// Karte fürs Spiel (Werte wie in der Sammlung; eigene Werte aus dem Dev-Panel kommen danach)
    pub fn to_template(&self) -> CardTemplate {
        CardTemplate {
            base_card_id: self.base_card_id as u32,
            name: self.name.clone(),
            image_url: self.image_url.clone(),
            stats: self.stats.clone(),
            set: self.set.clone(),
        }
    }
}

/// Deck für einen Bot-Gegner, inkl. Besitzer (wird als Gegnername angezeigt).
#[derive(Debug, Clone)]
pub struct BotDeck {
    pub deck_id: i64,
    pub deck_name: String,
    pub owner_id: i64,
    pub owner_name: String,
    pub owner_avatar: String,
    pub cards: Vec<CardTemplate>,
}

#[async_trait]
pub trait DataSource: Send + Sync {
    /// Sammlung eines Spielers mit Werten
    async fn user_cards(&self, user_id: i64) -> Result<Vec<OwnedCard>, ApiError>;

    /// Kartenkatalog neu laden; gibt alle Karten zurück. Bei Fehlern bleibt der bisherige Katalog.
    async fn refresh_catalog(&self) -> Result<Vec<OwnedCard>, ApiError>;
}

/// pr0data für pr0data-Konten, das Karten-Repo für eigene Konten (IDs ab `player_accounts::FIRST_ID`)
pub struct Combined {
    pub pr0data: std::sync::Arc<dyn DataSource>,
    pub own: Option<std::sync::Arc<crate::card_repo::CardRepo>>,
}

#[async_trait]
impl DataSource for Combined {
    async fn user_cards(&self, user_id: i64) -> Result<Vec<OwnedCard>, ApiError> {
        if !crate::player_accounts::is_own(user_id) {
            return self.pr0data.user_cards(user_id).await;
        }
        // eigene Konten: bis es Besitz gibt, alle Karten in allen Versionen
        self.own.as_ref().map(|repo| repo.all()).ok_or(ApiError::NoData)
    }

    async fn refresh_catalog(&self) -> Result<Vec<OwnedCard>, ApiError> {
        self.pr0data.refresh_catalog().await
    }
}

pub struct Pr0Data {
    client: Pr0DataClient,
    /// Alle Karten nach ID
    catalog: RwLock<HashMap<i64, OwnedCard>>,
    /// Kopie des Katalogs: Neustart klappt auch, wenn pr0data gerade nicht erreichbar ist
    cache: Option<PathBuf>,
}

impl Pr0Data {
    /// `cache` = Datei für die Kopie des Katalogs (`DATA_DIR/pr0data_cards.json`); fehlt sie, ist der Katalog bis
    /// zum ersten `refresh_catalog` leer
    pub fn new(client: Pr0DataClient, cache: Option<PathBuf>) -> Self {
        let cards: Vec<ApiCard> = cache
            .as_ref()
            .and_then(|p| std::fs::read_to_string(p).ok())
            .and_then(|t| serde_json::from_str(&t).map_err(|e| tracing::error!("Kopie des Kartenkatalogs ungültig ({e}) – ignoriert")).ok())
            .unwrap_or_default();
        let catalog = cards.into_iter().map(|c| (c.id, owned_card(c))).collect();
        Self { client, catalog: RwLock::new(catalog), cache }
    }

    fn save_cache(&self, cards: &[ApiCard]) {
        let Some(path) = &self.cache else { return };
        let tmp = path.with_extension("tmp");
        let result =
            std::fs::write(&tmp, serde_json::to_string(cards).expect("JSON serialisierbar")).and_then(|_| std::fs::rename(&tmp, path));
        if let Err(e) = result {
            tracing::error!("{} nicht schreibbar ({e})", path.display());
        }
    }
}

fn owned_card(c: ApiCard) -> OwnedCard {
    let (set, edition) = from_image_path(&c.thumbnail_url);
    OwnedCard {
        id: c.id,
        base_card_id: c.base_card_id,
        name: c.name,
        variant: c.internal_name.or(edition),
        image_url: c.thumbnail_url,
        set: c.card_set.or(set),
        stats: parse_stats(c.id, c.combat_values),
    }
}

#[async_trait]
impl DataSource for Pr0Data {
    async fn user_cards(&self, user_id: i64) -> Result<Vec<OwnedCard>, ApiError> {
        // ohne Katalog sähe jede Sammlung leer aus – lieber eine Fehlermeldung
        if self.catalog.read().expect("Katalog-Lock").is_empty() {
            return Err(ApiError::Api("Kartenkatalog noch nicht geladen".into()));
        }
        let refs: CardList<OwnedRef> = self.client.get(&format!("getusercards?user_id={user_id}")).await?;
        let catalog = self.catalog.read().expect("Katalog-Lock");
        // mehrfach besessene Karten zählen einmal; das eigene Bild (signiert) geht vor
        let mut ids: Vec<i64> = Vec::new();
        let mut images: HashMap<i64, Option<String>> = HashMap::new();
        for (id, image) in refs.into_vec().into_iter().map(OwnedRef::into_parts) {
            let known = images.entry(id).or_insert_with(|| {
                ids.push(id);
                None
            });
            if known.is_none() {
                *known = image;
            }
        }
        let cards: Vec<OwnedCard> = ids
            .iter()
            .filter_map(|id| {
                let mut card = catalog.get(id)?.clone();
                if let Some(Some(url)) = images.remove(id) {
                    card.image_url = url;
                }
                Some(card)
            })
            .collect();
        if cards.len() < ids.len() {
            let unknown: Vec<&i64> = ids.iter().filter(|id| !catalog.contains_key(id)).take(5).collect();
            tracing::warn!(
                "Sammlung von {user_id}: {} Karte(n) nicht im Katalog, z.B. {unknown:?} – im Dev-Panel „Karten von pr0data laden“",
                ids.len() - cards.len()
            );
        }
        Ok(cards)
    }

    async fn refresh_catalog(&self) -> Result<Vec<OwnedCard>, ApiError> {
        let cards = self.client.get::<CardList<ApiCard>>("getcards").await?.into_vec();
        // eine leere Liste ist ein Fehler bei pr0data – sonst hätte auf einen Schlag niemand mehr Karten
        if cards.is_empty() {
            return Err(ApiError::Api("getcards liefert keine Karten".into()));
        }
        self.save_cache(&cards);
        let owned: Vec<OwnedCard> = cards.into_iter().map(owned_card).collect();
        let without = owned.iter().filter(|c| c.stats.is_empty()).count();
        if without > 0 {
            tracing::warn!("Kartenkatalog: {without} von {} Karten ohne Kampfwerte", owned.len());
        }
        *self.catalog.write().expect("Katalog-Lock") = owned.iter().map(|c| (c.id, c.clone())).collect();
        Ok(owned)
    }
}

/// Set und Edition aus dem Bildpfad (Ordner der Kartenbilder), falls pr0data sie nicht mitschickt:
/// `common-holo/Folie3.gif` → Classic, „Common Holo“; `u1l/Belfy_semi_rare.png` → U1L, „Semi Rare“;
/// `allstars/723.PNG` → Allstars, „Artwork“. Unbekannte Pfade → nichts.
pub fn from_image_path(url: &str) -> (Option<String>, Option<String>) {
    let path = url.split(['?', '#']).next().unwrap_or("");
    let parts: Vec<&str> = path.rsplit('/').take(3).collect();
    let [file, dir, parent] = [0, 1, 2].map(|i| parts.get(i).copied().unwrap_or("").to_lowercase());
    let stem = file.rsplit_once('.').map_or(file.as_str(), |(s, _)| s).to_string();
    let (dir_base, dir_holo) = match dir.strip_suffix("-holo") {
        Some(d) => (d.to_string(), true),
        None => (dir.clone(), false),
    };
    let label = |edition: &str, holo: bool| {
        let mut words: Vec<String> = edition
            .split(['_', '-'])
            .filter(|w| !w.is_empty())
            .map(|w| {
                let mut c = w.chars();
                c.next().map(|f| f.to_uppercase().chain(c).collect()).unwrap_or_default()
            })
            .collect();
        if holo && words.last().map(String::as_str) != Some("Holo") {
            words.push("Holo".into());
        }
        Some(words.join(" "))
    };
    // Classic: Ordner = Edition
    let classic = match dir_base.as_str() {
        "common" => Some("common"),
        "rainbow" => Some("rainbow_rare"),
        "semi-rare" => Some("semi_rare"),
        _ => None,
    };
    if let Some(e) = classic {
        return (Some("classic".into()), label(e, dir_holo));
    }
    if dir == "artworks" {
        let set = if parent == "u1l" { "u1l" } else { "classic" };
        return (Some(set.into()), label("artwork", false));
    }
    // Neuere Sets: Ordner = Set (`u6heroes-gold` = Gold), Edition steht im Dateinamen
    const SETS: [&str; 4] = ["allstars", "u1l", "u6heroes", "unbreakable_bonds"];
    let (set, gold) = match dir_base.strip_suffix("-gold") {
        Some(s) => (s.to_string(), true),
        None => (dir_base.clone(), false),
    };
    if !SETS.contains(&set.as_str()) {
        return (None, None);
    }
    if gold {
        return (Some(set), label("gold", false));
    }
    const EDITIONS: [&str; 5] = ["semi_rare", "rainbow_rare", "common", "gold", "artwork"];
    // Im `-holo`-Ordner: mit `_holo` im Namen = Holo, ohne = animiert (`u1l-holo/Ava_common.gif`)
    let (rest, holo) = match stem.strip_suffix("_holo") {
        Some(r) => (r, true),
        None => (stem.as_str(), false),
    };
    let animated = dir_holo && !holo;
    let edition = EDITIONS.iter().find(|e| rest.ends_with(&format!("_{e}"))).copied();
    let edition = match edition {
        Some(e) => Some(e),
        // nur Ziffern (`723.PNG`, `723_holo.gif`) = Artwork
        None if !rest.is_empty() && rest.chars().all(|c| c.is_ascii_digit()) => Some("artwork"),
        None => None,
    };
    let label = edition.and_then(|e| label(&format!("{e}{}", if animated { "_animated" } else { "" }), holo));
    (Some(set), label)
}

/// pr0data-Werte → Engine-Werte. Nicht lesbare Werte werden übersprungen.
fn parse_stats(card_id: i64, values: Vec<ApiCombatValue>) -> Vec<Stat> {
    values
        .into_iter()
        .filter_map(|cv| {
            let value = match &cv.value {
                Value::Number(n) => n.as_u64(),
                Value::String(s) => s.trim().parse().ok(),
                _ => None,
            };
            match value.and_then(|v| u32::try_from(v).ok()) {
                Some(value) => Some(Stat { name: cv.unit, value }),
                None => {
                    tracing::warn!("Karte {card_id}: Wert {:?} für „{}“ unlesbar – ignoriert", cv.value, cv.unit);
                    None
                }
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_original_card_format() {
        // wie `Card` bei pr0data: card_name, image_url, combat_values als Strings, in `CardData { cards }` oder als Liste
        let json = r#"{"cards":[{"id":7,"card_name":"Aalmann","base_card_id":3,"image_url":"https://x/cards/allstars/723.PNG",
            "combat_values":[{"unit":"REP","value":"98"},{"unit":"DIP","value":"83"}]}]}"#;
        let cards = serde_json::from_str::<CardList<ApiCard>>(json).unwrap().into_vec();
        let list =
            serde_json::from_str::<CardList<ApiCard>>(&format!("[{}]", serde_json::to_string(&cards[0]).unwrap())).unwrap().into_vec();
        for c in [&cards[0], &list[0]] {
            assert_eq!((c.id, c.name.as_str(), c.base_card_id), (7, "Aalmann", 3));
            assert_eq!(c.thumbnail_url, "https://x/cards/allstars/723.PNG");
            assert_eq!(parse_stats(c.id, c.combat_values.clone()).len(), 2);
        }
    }

    #[test]
    fn set_and_edition_from_image_path() {
        let s = |u: &str| from_image_path(u);
        let both = |set: &str, ed: &str| (Some(set.to_string()), Some(ed.to_string()));
        assert_eq!(s("https://x/c/common/Folie1.PNG"), both("classic", "Common"));
        assert_eq!(s("https://x/c/rainbow-holo/_Folie5.gif"), both("classic", "Rainbow Rare Holo"));
        assert_eq!(s("/c/semi-rare/Folie2.PNG?v=3"), both("classic", "Semi Rare"));
        assert_eq!(s("/c/artworks/fullart-41.PNG"), both("classic", "Artwork"));
        assert_eq!(s("/c/u1l/artworks/513.PNG"), both("u1l", "Artwork"));
        assert_eq!(s("/c/allstars/723.PNG"), both("allstars", "Artwork"));
        assert_eq!(s("/c/allstars-holo/723_holo.gif"), both("allstars", "Artwork Holo"));
        assert_eq!(s("/c/u1l/Belfy_semi_rare.png"), both("u1l", "Semi Rare"));
        assert_eq!(s("/c/u1l-holo/Belfy_rainbow_rare_holo.gif"), both("u1l", "Rainbow Rare Holo"));
        assert_eq!(s("/c/u1l-holo/Ava_common.gif"), both("u1l", "Common Animated"));
        assert_eq!(s("/c/u1l-holo/Tag-Team:_Masterspiel_&_Reed_rainbow_rare.gif"), both("u1l", "Rainbow Rare Animated"));
        assert_eq!(s("/c/u6heroes-gold/Anda_gold.png"), both("u6heroes", "Gold"));
        assert_eq!(s("/c/unbreakable_bonds/X_common.png"), both("unbreakable_bonds", "Common"));
        assert_eq!(s("/images/placeholder/3.svg"), (None, None));
        assert_eq!(s("/c/u1l/Komisch.png"), (Some("u1l".into()), None));
    }

    #[test]
    fn converts_string_and_number_values() {
        let values: Vec<ApiCombatValue> =
            serde_json::from_str(r#"[{"unit":"A","value":"42"},{"unit":"B","value":13},{"unit":"C","value":"kaputt"}]"#).unwrap();
        assert_eq!(parse_stats(1, values), vec![Stat { name: "A".into(), value: 42 }, Stat { name: "B".into(), value: 13 }]);
    }
}
