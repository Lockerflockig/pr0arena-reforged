//! Zugriff auf Nutzer-, Deck- und Ergebnisdaten. In Produktion pr0data,
//! in Tests ein Fake – der Rest des Servers kennt nur dieses Trait.

use async_trait::async_trait;
use serde::Serialize;
use serde_json::Value;

use crate::api::types::{ApiCard, ApiCombatValue, GameResult, RandomDeckInfo, SaveDeckRequest, SaveDeckResponse, UserCard, UserDeckInfo};
use crate::api::{ApiError, Pr0DataClient};
use crate::engine::{CardTemplate, Stat};

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct DeckInfo {
    pub id: i64,
    pub name: String,
}

/// Karte in der Sammlung eines Users (Deck-Editor).
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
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
    /// Rohdaten von `/api/getsettings` (siehe `settings.rs`)
    async fn settings(&self) -> Result<Value, ApiError>;
    async fn user_decks(&self, user_id: i64) -> Result<Vec<DeckInfo>, ApiError>;
    async fn deck_cards(&self, deck_id: i64) -> Result<Vec<CardTemplate>, ApiError>;
    /// Zufälliges Deck eines anderen Users
    async fn random_deck(&self, exclude_user: i64) -> Result<BotDeck, ApiError>;
    async fn submit_result(&self, result: &GameResult) -> Result<(), ApiError>;
    async fn match_history(&self) -> Result<Vec<GameResult>, ApiError>;

    // Deck-Editor
    async fn user_cards(&self, user_id: i64) -> Result<Vec<OwnedCard>, ApiError>;
    /// IDs der Kartenexemplare in einem Deck
    async fn deck_card_ids(&self, deck_id: i64) -> Result<Vec<i64>, ApiError>;
    /// Legt ein Deck an (`deck_id = None`) oder ersetzt es; gibt die Deck-ID zurück
    async fn save_deck(&self, user_id: i64, deck_id: Option<i64>, name: &str, card_ids: &[i64]) -> Result<i64, ApiError>;
    async fn delete_deck(&self, deck_id: i64) -> Result<(), ApiError>;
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

    async fn user_decks(&self, user_id: i64) -> Result<Vec<DeckInfo>, ApiError> {
        let decks: Vec<UserDeckInfo> = self.client.get(&format!("getuserdecks?user_id={user_id}")).await?;
        Ok(decks.into_iter().map(|d| DeckInfo { id: d.id, name: d.name }).collect())
    }

    async fn deck_cards(&self, deck_id: i64) -> Result<Vec<CardTemplate>, ApiError> {
        let cards: Vec<ApiCard> = self.client.get(&format!("getdeckcards?deck_id={deck_id}")).await?;
        Ok(cards.into_iter().map(to_template).collect())
    }

    async fn random_deck(&self, exclude_user: i64) -> Result<BotDeck, ApiError> {
        let info: RandomDeckInfo = self.client.get(&format!("getrandomdeck?user_id={exclude_user}")).await?;
        let cards = self.deck_cards(info.id).await?;
        Ok(BotDeck {
            deck_id: info.id,
            deck_name: info.name,
            owner_id: info.user.id,
            owner_name: info.user.username,
            owner_avatar: info.user.avatar,
            cards,
        })
    }

    async fn submit_result(&self, result: &GameResult) -> Result<(), ApiError> {
        self.client.post::<_, Value>("savematchresult", result).await.map(|_| ())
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

    async fn deck_card_ids(&self, deck_id: i64) -> Result<Vec<i64>, ApiError> {
        let cards: Vec<ApiCard> = self.client.get(&format!("getdeckcards?deck_id={deck_id}")).await?;
        Ok(cards.into_iter().map(|c| c.id).collect())
    }

    async fn save_deck(&self, user_id: i64, deck_id: Option<i64>, name: &str, card_ids: &[i64]) -> Result<i64, ApiError> {
        let req = SaveDeckRequest { user_id, name: name.to_string(), cards: card_ids.to_vec(), deck_id };
        let resp: Option<SaveDeckResponse> = self.client.post("saveuserdeck", &req).await?;
        resp.map(|r| r.deck_id).ok_or(ApiError::NoData)
    }

    async fn delete_deck(&self, deck_id: i64) -> Result<(), ApiError> {
        self.client.post::<_, Value>("deletedeck", &serde_json::json!({ "deck_id": deck_id })).await.map(|_| ())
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
    CardTemplate {
        base_card_id: card.base_card_id as u32,
        name: card.card_name,
        image_url: card.image_url,
        stats,
        set: card.card_set,
    }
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
