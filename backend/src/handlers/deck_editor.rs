//! Deck editor message handlers
//!
//! Handles deck management operations: get user cards, save/delete decks

use std::collections::HashSet;
use std::sync::Arc;
use tokio::sync::mpsc;

use crate::api::types::SaveDeckRequest;
use crate::messages::server::{ServerMessage, UserCardInfo, DeckCardInfo};
use crate::AppState;

/// Handle get_user_cards request - returns all cards owned by the user
pub async fn handle_get_user_cards(
    state: &Arc<AppState>,
    player_id: &str,
    tx: &mpsc::UnboundedSender<ServerMessage>,
) {
    let user_id = match player_id.parse::<i64>() {
        Ok(id) => id,
        Err(_) => {
            let _ = tx.send(ServerMessage::Error {
                message: "Invalid player ID".to_string(),
            });
            return;
        }
    };

    tracing::info!("Getting user cards for user {}", user_id);

    match state.api_client.get_user_cards(user_id).await {
        Ok(cards) => {
            let card_infos: Vec<UserCardInfo> = cards
                .into_iter()
                .map(|c| UserCardInfo {
                    id: c.id,
                    name: c.name,
                    internal_name: c.internal_name,
                    base_card_id: c.base_card_id,
                    thumbnail_url: c.thumbnail_url,
                })
                .collect();

            tracing::info!("Loaded {} cards for user {}", card_infos.len(), user_id);
            let _ = tx.send(ServerMessage::UserCards { cards: card_infos });
        }
        Err(e) => {
            tracing::error!("Failed to get user cards for {}: {}", user_id, e);
            let _ = tx.send(ServerMessage::Error {
                message: format!("Failed to load cards: {}", e),
            });
        }
    }
}

/// Handle save_deck request - validates and saves a deck
pub async fn handle_save_deck(
    state: &Arc<AppState>,
    player_id: &str,
    name: String,
    cards: Vec<u32>,
    deck_id: Option<i32>,
    tx: &mpsc::UnboundedSender<ServerMessage>,
) {
    let user_id = match player_id.parse::<i64>() {
        Ok(id) => id,
        Err(_) => {
            let _ = tx.send(ServerMessage::Error {
                message: "Invalid player ID".to_string(),
            });
            return;
        }
    };

    tracing::info!(
        "Saving deck for user {}: name='{}', cards={}, deck_id={:?}",
        user_id, name, cards.len(), deck_id
    );

    // Validate deck name
    if name.trim().is_empty() {
        let _ = tx.send(ServerMessage::Error {
            message: "Deck name cannot be empty".to_string(),
        });
        return;
    }

    // Validate: no duplicate base_card_ids
    // First, get all user cards to check base_card_ids
    let user_cards = match state.api_client.get_user_cards(user_id).await {
        Ok(cards) => cards,
        Err(e) => {
            tracing::error!("Failed to get user cards for validation: {}", e);
            let _ = tx.send(ServerMessage::Error {
                message: "Failed to validate deck".to_string(),
            });
            return;
        }
    };

    // Build a map of card_id -> base_card_id
    let card_to_base: std::collections::HashMap<u32, u32> = user_cards
        .iter()
        .map(|c| (c.id, c.base_card_id))
        .collect();

    // Check for duplicate base_card_ids
    let mut seen_base_ids: HashSet<u32> = HashSet::new();
    for card_id in &cards {
        if let Some(&base_id) = card_to_base.get(card_id) {
            if !seen_base_ids.insert(base_id) {
                let _ = tx.send(ServerMessage::Error {
                    message: format!(
                        "Duplicate base card detected: only one card per base type allowed (base_card_id: {})",
                        base_id
                    ),
                });
                return;
            }
        } else {
            let _ = tx.send(ServerMessage::Error {
                message: format!("Card {} not found in your collection", card_id),
            });
            return;
        }
    }

    // All validations passed, save the deck
    let request = SaveDeckRequest {
        user_id,
        name: name.clone(),
        cards,
        deck_id,
    };

    match state.api_client.save_user_deck(&request).await {
        Ok(response) => {
            tracing::info!("Deck saved successfully: id={}", response.deck_id);
            let _ = tx.send(ServerMessage::DeckSaved {
                deck_id: response.deck_id,
                name,
            });

            // Also send updated decks list
            if let Ok(decks) = state.api_client.get_user_decks_by_id(user_id).await {
                let deck_infos: Vec<crate::messages::server::DeckInfo> = decks
                    .iter()
                    .map(|d| crate::messages::server::DeckInfo {
                        id: d.id,
                        name: d.name.clone(),
                    })
                    .collect();
                let _ = tx.send(ServerMessage::DecksRefreshed { decks: deck_infos });
            }
        }
        Err(e) => {
            tracing::error!("Failed to save deck: {}", e);
            let _ = tx.send(ServerMessage::Error {
                message: format!("Failed to save deck: {}", e),
            });
        }
    }
}

/// Handle delete_deck request - deletes a deck
pub async fn handle_delete_deck(
    state: &Arc<AppState>,
    player_id: &str,
    deck_id: i32,
    tx: &mpsc::UnboundedSender<ServerMessage>,
) {
    let user_id = match player_id.parse::<i64>() {
        Ok(id) => id,
        Err(_) => {
            let _ = tx.send(ServerMessage::Error {
                message: "Invalid player ID".to_string(),
            });
            return;
        }
    };

    tracing::info!("Deleting deck {} for user {}", deck_id, user_id);

    match state.api_client.delete_deck(deck_id).await {
        Ok(()) => {
            tracing::info!("Deck {} deleted successfully", deck_id);
            let _ = tx.send(ServerMessage::DeckDeleted { deck_id });

            // Also send updated decks list
            if let Ok(decks) = state.api_client.get_user_decks_by_id(user_id).await {
                let deck_infos: Vec<crate::messages::server::DeckInfo> = decks
                    .iter()
                    .map(|d| crate::messages::server::DeckInfo {
                        id: d.id,
                        name: d.name.clone(),
                    })
                    .collect();
                let _ = tx.send(ServerMessage::DecksRefreshed { decks: deck_infos });
            }
        }
        Err(e) => {
            tracing::error!("Failed to delete deck {}: {}", deck_id, e);
            let _ = tx.send(ServerMessage::Error {
                message: format!("Failed to delete deck: {}", e),
            });
        }
    }
}

/// Handle get_deck_cards request - returns cards in a specific deck
pub async fn handle_get_deck_cards(
    state: &Arc<AppState>,
    player_id: &str,
    deck_id: i32,
    tx: &mpsc::UnboundedSender<ServerMessage>,
) {
    tracing::info!("Getting deck cards for deck {} (player: {})", deck_id, player_id);

    match state.api_client.get_deck_cards(deck_id).await {
        Ok(cards) => {
            let card_infos: Vec<DeckCardInfo> = cards
                .into_iter()
                .map(|c| DeckCardInfo {
                    id: c.id as u32,
                    name: c.card_name,
                    base_card_id: c.base_card_id as u32,
                    image_url: c.image_url,
                })
                .collect();

            tracing::info!("Loaded {} cards for deck {}", card_infos.len(), deck_id);
            let _ = tx.send(ServerMessage::DeckCards {
                deck_id,
                cards: card_infos,
            });
        }
        Err(e) => {
            tracing::error!("Failed to get deck cards for {}: {}", deck_id, e);
            let _ = tx.send(ServerMessage::Error {
                message: format!("Failed to load deck cards: {}", e),
            });
        }
    }
}
