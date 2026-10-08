use std::sync::Arc;
use tokio::sync::mpsc;

use crate::{
    actions::game_setup,
    handlers::connection::MatchResult,
    handlers::helpers::create_game_info,
    messages::server::ServerMessage,
    AppState,
};

/// Handle JoinQueue message
pub async fn handle_join_queue(
    state: &Arc<AppState>,
    player_id: &str,
    username: &str,
    deck_id: i32,
    game_mode: String,
    tx: &mpsc::UnboundedSender<ServerMessage>,
) {
    // Handle AI game mode
    if game_mode == "ai" {
        handle_start_ai_game(state, player_id, username, deck_id, tx).await;
        return;
    }

    // Try to match with another player
    match state.manager.join_queue(player_id, deck_id, &game_mode) {
        Some(match_result) => {
            // Broadcast updated queue status (both players removed)
            state.manager.broadcast_queue_status();
            start_pvp_game(state, player_id, username, &match_result, tx).await;
        }
        None => {
            let _ = tx.send(ServerMessage::QueueJoined);
            // Broadcast updated queue status (player added)
            state.manager.broadcast_queue_status();
        }
    }
}

/// Start a PvP game after match found
pub async fn start_pvp_game(
    state: &Arc<AppState>,
    player_id: &str,
    username: &str,
    match_result: &MatchResult,
    tx: &mpsc::UnboundedSender<ServerMessage>,
) {
    let game_id = &match_result.game_id;
    let opponent_id = &match_result.player1_id;
    let opponent_deck_id = match_result.player1_deck_id;
    let deck_id = match_result.player2_deck_id;

    // Send MatchFound to both players
    let match_msg = ServerMessage::MatchFound {
        game_id: game_id.clone(),
        opponent_id: opponent_id.clone(),
    };
    let _ = tx.send(match_msg);

    let opponent_match_msg = ServerMessage::MatchFound {
        game_id: game_id.clone(),
        opponent_id: player_id.to_string(),
    };
    state.manager.send_to_user(opponent_id, opponent_match_msg);

    let combat_settings = state.get_combat_settings().await;

    let player_avatar = state.manager.get_avatar(player_id);
    let opponent_avatar = state.manager.get_avatar(opponent_id);
    let opponent_name = state.manager.get_username(opponent_id)
        .unwrap_or_else(|| opponent_id.clone());

    match game_setup::create_game(
        &state.api_client,
        game_id.clone(),
        player_id.to_string(),
        username.to_string(),
        deck_id,
        opponent_id.clone(),
        opponent_name,
        opponent_deck_id,
        &combat_settings,
        player_avatar.clone(),
        opponent_avatar.clone(),
        match_result.game_mode.clone(),
    ).await {
        Ok((game, game_start_p1, game_start_p2)) => {
            // Create broadcast channel for spectators
            state.manager.create_game_broadcast(game_id);

            // Broadcast GameAdded
            let game_info = create_game_info(&game, player_avatar, opponent_avatar, 0);
            state.manager.broadcast_all(ServerMessage::GameAdded { game: game_info });

            state.game_store.insert_game(game_id.clone(), game).await;

            // Set game for both players
            state.manager.set_user_game(player_id, Some(game_id.clone()));
            state.manager.set_user_game(opponent_id, Some(game_id.clone()));

            let _ = tx.send(game_start_p1);
            state.manager.send_to_user(opponent_id, game_start_p2);
            tracing::info!("Game {} started", game_id);
        }
        Err(e) => {
            tracing::error!("Failed to create game {}: {}", game_id, e);
            let _ = tx.send(ServerMessage::Error {
                message: format!("Failed to start game: {}", e),
            });
        }
    }
}

/// Handle starting an AI game
pub async fn handle_start_ai_game(
    state: &Arc<AppState>,
    player_id: &str,
    username: &str,
    deck_id: i32,
    tx: &mpsc::UnboundedSender<ServerMessage>,
) {
    let player_user_id = player_id.parse::<i32>().ok();
    let (ai_deck_id, ai_deck, ai_user_id, ai_name, ai_avatar) = match game_setup::load_random_deck_for_ai(&state.api_client, player_user_id).await {
        Some(data) => data,
        None => {
            let _ = tx.send(ServerMessage::Error {
                message: "Failed to load AI deck".to_string(),
            });
            return;
        }
    };

    let game_id = uuid::Uuid::new_v4().to_string();
    let ai_id = ai_user_id.to_string();

    tracing::info!("Starting AI game {} for player {} vs AI '{}' (deck {})",
        game_id, player_id, ai_name, ai_deck_id);

    let match_msg = ServerMessage::MatchFound {
        game_id: game_id.clone(),
        opponent_id: ai_id.clone(),
    };
    let _ = tx.send(match_msg);

    let combat_settings = state.get_combat_settings().await;
    let player_avatar = state.manager.get_avatar(player_id);

    match game_setup::create_ai_game(
        &state.api_client,
        game_id.clone(),
        player_id.to_string(),
        username.to_string(),
        deck_id,
        ai_id.clone(),
        ai_name.clone(),
        ai_deck_id,
        ai_deck,
        &combat_settings,
        player_avatar.clone(),
        Some(ai_avatar.clone()),
    ).await {
        Ok((game, game_start_msg)) => {
            // Create broadcast channel for spectators
            state.manager.create_game_broadcast(&game_id);

            let game_info = create_game_info(&game, player_avatar, Some(ai_avatar), 0);
            state.manager.broadcast_all(ServerMessage::GameAdded { game: game_info });

            state.game_store.insert_game(game_id.clone(), game).await;
            state.manager.set_user_game(player_id, Some(game_id.clone()));

            let _ = tx.send(game_start_msg);
            tracing::info!("AI Game {} started: {} vs {}", game_id, username, ai_name);
        }
        Err(e) => {
            tracing::error!("Failed to create AI game {}: {}", game_id, e);
            let _ = tx.send(ServerMessage::Error {
                message: format!("Failed to start AI game: {}", e),
            });
        }
    }
}
