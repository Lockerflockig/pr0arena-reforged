//! Zugriff auf pr0data. In Produktion pr0data, in Tests ein Fake – der Rest des Servers kennt nur dieses Trait.
//!
//! Von pr0data braucht die Arena im Betrieb nur noch die **Sammlung** eines Spielers (`user_cards`),
//! Login kommt per JWT. Decks, Ergebnisse, Kartenrückseiten usw. liegen in eigenen Datenbanken.
//! Optional: Spieleinstellungen (`settings`). Nur für die einmalige Übernahme alter Daten:
//! `match_history`, `legacy_user_decks`, `legacy_deck_card_ids`.

use async_trait::async_trait;
use serde::Serialize;
use serde_json::Value;

use crate::api::types::{ApiCard, ApiCombatValue, GameResult, UserCard, UserDeckInfo};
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
    /// ID des Exemplars (kommt ins Deck)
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
    /// Sammlung eines Spielers: alle Kartenexemplare mit Werten (`/api/getusercards`) – im Betrieb nötig
    async fn user_cards(&self, user_id: i64) -> Result<Vec<OwnedCard>, ApiError>;
    /// Rohdaten von `/api/getsettings` (siehe `settings.rs`) – optional, sonst gelten Datei und Dev-Panel
    async fn settings(&self) -> Result<Value, ApiError>;
    /// Bisherige Historie bei pr0data – nur für die einmalige Übernahme in die eigene Ergebnis-DB
    async fn match_history(&self) -> Result<Vec<GameResult>, ApiError>;
    /// Alte Decks bei pr0data (`/api/getuserdecks`) – nur für die einmalige Übernahme je Spieler
    async fn legacy_user_decks(&self, user_id: i64) -> Result<Vec<DeckInfo>, ApiError>;
    /// Exemplar-IDs eines alten Decks (`/api/getdeckcards`) – nur für die einmalige Übernahme
    async fn legacy_deck_card_ids(&self, deck_id: i64) -> Result<Vec<i64>, ApiError>;
}

pub struct Pr0Data {
    client: Pr0DataClient,
}

impl Pr0Data {
    pub fn new(client: Pr0DataClient) -> Self {
        Self { client }
    }
}

#[async_trait]
impl DataSource for Pr0Data {
    async fn settings(&self) -> Result<Value, ApiError> {
        self.client.get("getsettings").await
    }

    async fn legacy_user_decks(&self, user_id: i64) -> Result<Vec<DeckInfo>, ApiError> {
        let decks: Vec<UserDeckInfo> = self.client.get(&format!("getuserdecks?user_id={user_id}")).await?;
        Ok(decks.into_iter().map(|d| DeckInfo { id: d.id, name: d.name }).collect())
    }

    async fn match_history(&self) -> Result<Vec<GameResult>, ApiError> {
        self.client.get("getmatchresults").await
    }

    async fn user_cards(&self, user_id: i64) -> Result<Vec<OwnedCard>, ApiError> {
        let cards: Vec<UserCard> = self.client.get(&format!("getusercards?user_id={user_id}")).await?;
        Ok(cards
            .into_iter()
            .map(|c| OwnedCard {
                id: c.id,
                base_card_id: c.base_card_id,
                name: c.name,
                variant: c.internal_name,
                image_url: c.thumbnail_url,
                set: c.card_set,
                stats: parse_stats(c.id, c.combat_values),
            })
            .collect())
    }

    async fn legacy_deck_card_ids(&self, deck_id: i64) -> Result<Vec<i64>, ApiError> {
        let cards: Vec<ApiCard> = self.client.get(&format!("getdeckcards?deck_id={deck_id}")).await?;
        Ok(cards.into_iter().map(|c| c.id).collect())
    }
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

/// pr0data-Karte → Engine-Karte.
pub fn to_template(card: ApiCard) -> CardTemplate {
    let stats = parse_stats(card.id, card.combat_values);
    CardTemplate { base_card_id: card.base_card_id as u32, name: card.card_name, image_url: card.image_url, stats, set: card.card_set }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn converts_string_and_number_values() {
        let card: ApiCard = serde_json::from_str(
            r#"{"id":1,"card_name":"X","base_card_id":7,"image_url":"u",
                "combat_values":[{"unit":"A","value":"42"},{"unit":"B","value":13},{"unit":"C","value":"kaputt"}]}"#,
        )
        .unwrap();
        let t = to_template(card);
        assert_eq!(t.base_card_id, 7);
        assert_eq!(t.stats, vec![Stat { name: "A".into(), value: 42 }, Stat { name: "B".into(), value: 13 }]);
    }
}
