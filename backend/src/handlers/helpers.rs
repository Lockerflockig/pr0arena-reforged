use axum::extract::ws::{Message, WebSocket};
use futures::SinkExt;
use std::sync::Arc;
use tokio::sync::mpsc;

use crate::{
    messages::server::{ChaosUsesInfo, DeckInfo, GameInfo, ServerMessage},
    modes::traits::GameMode,
    AppState,
};

/// Send JSON message over WebSocket
pub async fn send_json(
    sender: &mut futures::stream::SplitSink<WebSocket, Message>,
    msg: &ServerMessage,
) -> Result<(), String> {
    let json = serde_json::to_string(msg).map_err(|e| e.to_string())?;
    sender.send(Message::Text(json)).await.map_err(|e| e.to_string())
}

/// Send error message to client
pub async fn send_error(sender: &mut futures::stream::SplitSink<WebSocket, Message>, message: &str) {
    let error_msg = ServerMessage::Error {
        message: message.to_string(),
    };
    if let Ok(msg_json) = serde_json::to_string(&error_msg) {
        let _ = sender.send(Message::Text(msg_json)).await;
    }
    let _ = sender.send(Message::Close(None)).await;
}

/// Get list of all active games for spectating
pub async fn get_games_list(state: &Arc<AppState>) -> Vec<GameInfo> {
    let games = state.game_store.games();
    let games_read = games.read().await;

    let mut game_infos = Vec::new();
    for (_, game) in games_read.iter() {
        let player1_avatar = state.manager.get_avatar(&game.player1.id);
        let player2_avatar = state.manager.get_avatar(&game.player2.id);
        let spectator_count = state.manager.get_spectator_count(&game.id);

        game_infos.push(create_game_info(game, player1_avatar, player2_avatar, spectator_count as u32));
    }

    game_infos
}

/// Create GameInfo from game state
pub fn create_game_info(
    game: &crate::models::game::Game,
    player1_avatar: Option<String>,
    player2_avatar: Option<String>,
    spectator_count: u32,
) -> GameInfo {
    GameInfo {
        game_id: game.id.clone(),
        player1_name: game.player1.name.clone(),
        player2_name: game.player2.name.clone(),
        player1_avatar,
        player2_avatar,
        game_mode: game.gamemode.clone(),
        spectator_count,
    }
}

/// Get the appropriate game mode for a game
pub async fn get_game_mode_for_game(state: &Arc<AppState>, game_id: &str) -> Option<Arc<dyn GameMode>> {
    let games = state.game_store.games();
    let games_read = games.read().await;
    let game = games_read.get(game_id)?;

    Some(match game.gamemode.as_str() {
        "ai" => state.ai_mode.clone() as Arc<dyn GameMode>,
        "chaos" => state.chaos_mode.clone() as Arc<dyn GameMode>,
        _ => state.game_mode.clone() as Arc<dyn GameMode>,
    })
}

/// Get user decks from API (no caching)
pub async fn get_user_decks(
    state: &Arc<AppState>,
    user_id: i64,
) -> Result<Vec<crate::api::types::UserDeckInfo>, String> {
    match state.api_client.get_user_decks_by_id(user_id).await {
        Ok(decks) => {
            tracing::info!("Loaded {} decks from API for user {}", decks.len(), user_id);
            Ok(decks)
        }
        Err(e) => {
            tracing::error!("Failed to load decks from API for user {}: {}", user_id, e);
            Err(e.to_string())
        }
    }
}

/// Send current game state to player
pub async fn send_game_state(
    state: &Arc<AppState>,
    player_id: &str,
    tx: &mpsc::UnboundedSender<ServerMessage>,
) {
    use crate::models::game::PlayerSide;

    let game_id = match state.manager.get_user_game(player_id) {
        Some(id) => id,
        None => {
            tracing::debug!("Player {} requested game state but has no active game", player_id);
            return;
        }
    };

    let games = state.game_store.games();
    let games_read = games.read().await;
    let game = match games_read.get(&game_id) {
        Some(g) => g.clone(),
        None => {
            tracing::warn!("Player {} game {} not found, clearing stale game reference", player_id, game_id);
            drop(games_read);
            // Clear stale current_game reference - game was already cleaned up
            state.manager.set_user_game(player_id, None);
            // Don't send error - this is a normal condition after game cleanup
            return;
        }
    };
    drop(games_read);

    let (player_side, player, opponent) = if game.player1.id == player_id {
        (PlayerSide::Player1, &game.player1, &game.player2)
    } else if game.player2.id == player_id {
        (PlayerSide::Player2, &game.player2, &game.player1)
    } else {
        let _ = tx.send(ServerMessage::Error { message: "Player not in game".to_string() });
        return;
    };

    let player_avatar = state.manager.get_avatar(player_id);
    let opponent_avatar = state.manager.get_avatar(&opponent.id);

    let current_turn = if game.current_turn == player_side {
        "player".to_string()
    } else {
        "opponent".to_string()
    };

    // Show opponent's played card if player needs to counter (not their turn and opponent played)
    let opponent_played_card = if game.current_turn != player_side && opponent.selected_card.is_some() {
        opponent.selected_card.clone()
    } else {
        None
    };

    // Check if opponent is disconnected
    let opponent_disconnected = !state.manager.is_user_connected(&opponent.id);

    // Build chaos uses info if in chaos mode
    let (your_chaos_uses, opponent_chaos_uses, chaos_counter_bonus, chaos_counter_uses, sabotage_uses_flat, mind_swap_uses_flat) = if game.is_chaos_mode() {
        let your_chaos = game.get_chaos_state(player_side).map(|cs| ChaosUsesInfo {
            chaos_counter_uses: cs.chaos_counter_uses,
            sabotage_uses: cs.sabotage_uses,
            mind_swap_uses: cs.mind_swap_uses,
        });
        let opp_chaos = game.get_chaos_state(player_side.opposite()).map(|cs| ChaosUsesInfo {
            chaos_counter_uses: cs.chaos_counter_uses,
            sabotage_uses: cs.sabotage_uses,
            mind_swap_uses: cs.mind_swap_uses,
        });
        // Extract flat uses from player's chaos state
        let (cc_uses, sab_uses, ms_uses) = if let Some(ref chaos) = your_chaos {
            (Some(chaos.chaos_counter_uses), Some(chaos.sabotage_uses), Some(chaos.mind_swap_uses))
        } else {
            (None, None, None)
        };
        (your_chaos, opp_chaos, Some(game.chaos_counter_bonus), cc_uses, sab_uses, ms_uses)
    } else {
        (None, None, None, None, None, None)
    };

    let game_state = ServerMessage::GameState {
        game_id,
        game_mode: game.gamemode.clone(),
        opponent_name: opponent.name.clone(),
        your_hand: player.hand.clone(),
        your_deck_count: player.deck_count(),
        opponent_card_count: opponent.hand_count(),
        opponent_deck_count: opponent.deck_count(),
        player_avatar,
        opponent_avatar,
        phase: game.phase.clone(),
        player_score: player.score,
        opponent_score: opponent.score,
        your_played_card: player.selected_card.clone(),
        opponent_has_played: opponent.selected_card.is_some(),
        opponent_played_card,
        selected_trait: player.selected_trait.clone().or_else(|| opponent.selected_trait.clone()),
        current_turn,
        opponent_disconnected,
        your_chaos_uses,
        opponent_chaos_uses,
        chaos_counter_bonus,
        chaos_counter_uses,
        sabotage_uses: sabotage_uses_flat,
        mind_swap_uses: mind_swap_uses_flat,
    };

    let _ = tx.send(game_state);
    tracing::info!("Sent game state to player {}", player_id);
}

/// Handle RefreshDecks request
pub async fn handle_refresh_decks(
    state: &Arc<AppState>,
    player_id: &str,
    tx: &mpsc::UnboundedSender<ServerMessage>,
) {
    let user_id: i64 = match player_id.parse() {
        Ok(id) => id,
        Err(_) => {
            let _ = tx.send(ServerMessage::Error {
                message: "Invalid player ID".to_string(),
            });
            return;
        }
    };

    match state.api_client.get_user_decks_by_id(user_id).await {
        Ok(decks) => {
            tracing::info!("Refreshed {} decks for user {}", decks.len(), user_id);

            let deck_infos: Vec<DeckInfo> = decks
                .iter()
                .map(|d| DeckInfo {
                    id: d.id,
                    name: d.name.clone(),
                })
                .collect();

            let _ = tx.send(ServerMessage::DecksRefreshed { decks: deck_infos });
        }
        Err(e) => {
            tracing::error!("Failed to refresh decks for user {}: {}", user_id, e);
            let _ = tx.send(ServerMessage::Error {
                message: format!("Failed to refresh decks: {}", e),
            });
        }
    }
}
