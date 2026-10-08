use std::sync::Arc;
use std::time::Duration;
use tokio::sync::mpsc;

use crate::{
    handlers::spectator::handle_game_end_for_spectators,
    messages::server::ServerMessage,
    AppState,
};

/// Spawn a delayed task that checks if player is still disconnected
fn spawn_delayed_check<F>(
    state: Arc<AppState>,
    player_id: String,
    delay: Duration,
    action: F,
) where
    F: FnOnce(Arc<AppState>, String) + Send + 'static,
{
    tokio::spawn(async move {
        tokio::time::sleep(delay).await;
        // Skip if user is reconnecting or already reconnected
        if !state.manager.is_reconnecting(&player_id) && !state.manager.is_user_connected(&player_id) {
            action(state, player_id);
        }
    });
}

/// Handle player disconnect
pub async fn handle_disconnect(state: &Arc<AppState>, player_id: &str, conn_id: uuid::Uuid) {
    state.manager.remove_connection(conn_id);

    // Check if user is reconnecting (old connection being replaced by new one)
    if state.manager.is_reconnecting(player_id) {
        tracing::info!("Player {} is reconnecting, skipping disconnect handling", player_id);
        return;
    }

    if state.manager.is_user_connected(player_id) {
        tracing::info!("Player {} still has other connections", player_id);
        return;
    }

    if let Some(game_id) = state.manager.get_user_game(player_id) {
        if let Some(opponent_id) = state.manager.get_opponent_id(player_id, &game_id) {
            state.manager.send_to_user(&opponent_id, ServerMessage::OpponentDisconnected {
                reconnect_timeout: state.config.session_timeout_secs as u32,
                claim_victory_available_in: state.config.claim_victory_delay_secs as u32,
            });

            // Claim victory notification after delay
            let opponent_id_clone = opponent_id.clone();
            spawn_delayed_check(
                state.clone(),
                player_id.to_string(),
                Duration::from_secs(state.config.claim_victory_delay_secs),
                move |s, _| {
                    s.manager.send_to_user(&opponent_id_clone, ServerMessage::ClaimVictoryAvailable);
                },
            );

            // Auto-forfeit after session timeout
            let game_id_clone = game_id.clone();
            let state_clone = state.clone();
            let player_id_owned = player_id.to_string();
            tokio::spawn(async move {
                tokio::time::sleep(Duration::from_secs(state_clone.config.session_timeout_secs)).await;
                // Double-check user is not reconnecting and still disconnected
                if !state_clone.manager.is_reconnecting(&player_id_owned)
                    && !state_clone.manager.is_user_connected(&player_id_owned) {
                    handle_game_forfeit(&state_clone, &player_id_owned, &game_id_clone, "Opponent disconnected (timeout)").await;
                }
            });
        }
    }

    tracing::info!("Player {} fully disconnected", player_id);
}

/// Handle game forfeit
pub async fn handle_game_forfeit(state: &Arc<AppState>, disconnected_player_id: &str, game_id: &str, reason: &str) {
    let games = state.game_store.games();
    let games_read = games.read().await;

    let Some(game) = games_read.get(game_id) else { return };

    // Don't process forfeit if game already ended (e.g., draw or normal win)
    if game.game_ended {
        tracing::info!("Game {} already ended, skipping forfeit for {}", game_id, disconnected_player_id);
        return;
    }

    let is_player1_disconnected = game.player1.id == disconnected_player_id;
    let (winner, loser) = if is_player1_disconnected {
        (&game.player2, &game.player1)
    } else {
        (&game.player1, &game.player2)
    };

    let opponent_id = winner.id.clone();
    let winner_id = winner.id.clone();
    let winner_score = winner.score;
    let winner_deck_id = winner.deck_id;
    let winner_username = winner.name.clone();
    let winner_avatar = winner.avatar.clone();
    let loser_id = loser.id.clone();
    let loser_score = loser.score;
    let loser_deck_id = loser.deck_id;
    let loser_username = loser.name.clone();
    let loser_avatar = loser.avatar.clone();
    let gamemode = game.gamemode.clone();
    let rounds_log = game.rounds_log.clone();
    let bot_id = if gamemode == "ai" { game.player2.id.parse::<i64>().ok() } else { None };
    drop(games_read);

    // Submit game result to API
    if let (Ok(winner_id_parsed), Ok(loser_id_parsed)) = (winner_id.parse::<i64>(), loser_id.parse::<i64>()) {
        let result = crate::api::GameResult {
            id: None,
            winner_id: winner_id_parsed,
            winner_username: Some(winner_username),
            winner_avatar,
            loser_id: loser_id_parsed,
            loser_username: Some(loser_username),
            loser_avatar,
            winner_points: winner_score,
            loser_points: loser_score,
            fought_at: None,
            winner_deck_id,
            loser_deck_id,
            gamemode: gamemode.clone(),
            pvp_flag: if gamemode == "ai" { 0 } else { 1 },
            human_id: bot_id,
            data: Some(rounds_log),
        };
        if let Err(e) = state.api_client.submit_game_result(&result).await {
            tracing::error!("Failed to submit forfeit game result: {}", e);
        }
        // Add to local history
        state.history.write().await.push(result);
    }

    // Only send messages and clear game state for real players, not AI bots
    // In AI games, player2 is a bot with a real user's ID (the deck owner)
    // We must not send messages to or modify state of that real user
    if gamemode != "ai" {
        state.manager.send_to_user(&opponent_id, ServerMessage::VictoryClaimed { reason: reason.to_string() });
    }
    state.manager.send_to_user(disconnected_player_id, ServerMessage::DefeatByDisconnect { reason: reason.to_string() });

    state.manager.set_user_game(disconnected_player_id, None);
    if gamemode != "ai" {
        state.manager.set_user_game(&opponent_id, None);
    }

    handle_game_end_for_spectators(state, game_id).await;

    let mut games_write = games.write().await;
    games_write.remove(game_id);
    tracing::info!("Game {} forfeited by {} due to: {}", game_id, disconnected_player_id, reason);

    if state.manager.get_user_game(disconnected_player_id).is_none() {
        state.manager.users.remove(disconnected_player_id);
    }
}

/// Handle ClaimVictory message
pub async fn handle_claim_victory(
    state: &Arc<AppState>,
    player_id: &str,
    tx: &mpsc::UnboundedSender<ServerMessage>,
) {
    let Some(game_id) = state.manager.get_user_game(player_id) else {
        let _ = tx.send(ServerMessage::Error { message: "Not in a game".to_string() });
        return;
    };

    let Some(opponent_id) = state.manager.get_opponent_id(player_id, &game_id) else {
        let _ = tx.send(ServerMessage::Error { message: "Opponent not found".to_string() });
        return;
    };

    if state.manager.is_user_connected(&opponent_id) {
        let _ = tx.send(ServerMessage::Error {
            message: "Cannot claim victory - opponent is still connected".to_string(),
        });
        return;
    }

    handle_game_forfeit(state, &opponent_id, &game_id, "Opponent claimed victory").await;
}
