use axum::{
    extract::{Path, State},
    http::{HeaderMap, StatusCode},
    response::Json,
};
use serde::{Deserialize, Serialize};
use std::sync::Arc;

use crate::messages::server::ServerMessage;
use crate::AppState;

/// Response for admin endpoints
#[derive(Serialize)]
pub struct AdminResponse {
    pub ok: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub message: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

impl AdminResponse {
    fn success(message: impl Into<String>) -> Self {
        Self {
            ok: true,
            message: Some(message.into()),
            error: None,
        }
    }

    fn error(error: impl Into<String>) -> Self {
        Self {
            ok: false,
            message: None,
            error: Some(error.into()),
        }
    }
}

/// Request body for terminating a game
#[derive(Deserialize)]
pub struct TerminateGameRequest {
    /// Optional reason for termination (shown to players)
    #[serde(default = "default_terminate_reason")]
    pub reason: String,
}

fn default_terminate_reason() -> String {
    "Game terminated by administrator".to_string()
}

/// Validates the admin API key from headers
fn validate_admin_key(headers: &HeaderMap, state: &AppState) -> Result<(), (StatusCode, Json<AdminResponse>)> {
    let api_key = headers
        .get("X-ARENA-KEY")
        .and_then(|v| v.to_str().ok());

    let expected_key = state.config.api_key.as_deref();

    match (api_key, expected_key) {
        (Some(provided), Some(expected)) if provided == expected => Ok(()),
        (None, _) => Err((
            StatusCode::UNAUTHORIZED,
            Json(AdminResponse::error("Missing X-ARENA-KEY header")),
        )),
        _ => Err((
            StatusCode::FORBIDDEN,
            Json(AdminResponse::error("Invalid API key")),
        )),
    }
}

/// GET /admin/status - Get server status
pub async fn get_status(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
) -> Result<Json<serde_json::Value>, (StatusCode, Json<AdminResponse>)> {
    validate_admin_key(&headers, &state)?;

    let games = state.game_store.games();
    let games_read = games.read().await;
    let active_games: Vec<serde_json::Value> = games_read
        .iter()
        .map(|(id, game)| {
            serde_json::json!({
                "id": id,
                "gamemode": game.gamemode,
                "player1": {
                    "id": game.player1.id,
                    "name": game.player1.name,
                    "score": game.player1.score
                },
                "player2": {
                    "id": game.player2.id,
                    "name": game.player2.name,
                    "score": game.player2.score
                },
                "phase": format!("{:?}", game.phase),
                "round_number": game.round_number
            })
        })
        .collect();
    drop(games_read);

    let connected_users = state.manager.get_connected_user_ids();
    let queue_players = state.manager.get_queue_players();

    Ok(Json(serde_json::json!({
        "ok": true,
        "active_games": active_games,
        "active_games_count": active_games.len(),
        "connected_users": connected_users,
        "connected_users_count": connected_users.len(),
        "queue_players": queue_players,
        "queue_players_count": queue_players.len()
    })))
}

/// GET /admin/games - List all active games
pub async fn list_games(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
) -> Result<Json<serde_json::Value>, (StatusCode, Json<AdminResponse>)> {
    validate_admin_key(&headers, &state)?;

    let games = state.game_store.games();
    let games_read = games.read().await;

    let game_list: Vec<serde_json::Value> = games_read
        .iter()
        .map(|(id, game)| {
            serde_json::json!({
                "id": id,
                "gamemode": game.gamemode,
                "player1": {
                    "id": game.player1.id,
                    "name": game.player1.name,
                    "score": game.player1.score
                },
                "player2": {
                    "id": game.player2.id,
                    "name": game.player2.name,
                    "score": game.player2.score
                },
                "phase": format!("{:?}", game.phase),
                "round_number": game.round_number
            })
        })
        .collect();

    Ok(Json(serde_json::json!({
        "ok": true,
        "games": game_list,
        "count": game_list.len()
    })))
}

/// POST /admin/games/:game_id/terminate - Terminate a specific game
pub async fn terminate_game(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    Path(game_id): Path<String>,
    Json(payload): Json<TerminateGameRequest>,
) -> Result<Json<AdminResponse>, (StatusCode, Json<AdminResponse>)> {
    validate_admin_key(&headers, &state)?;

    tracing::info!("Admin API: Terminating game {} with reason: {}", game_id, payload.reason);

    // Get game info before removing
    let games = state.game_store.games();
    let games_read = games.read().await;

    let Some(game) = games_read.get(&game_id) else {
        return Err((
            StatusCode::NOT_FOUND,
            Json(AdminResponse::error(format!("Game '{}' not found", game_id))),
        ));
    };

    let player1_id = game.player1.id.clone();
    let player2_id = game.player2.id.clone();
    let gamemode = game.gamemode.clone();
    drop(games_read);

    // Notify players
    let terminate_msg = ServerMessage::GameTerminated {
        reason: payload.reason.clone(),
    };

    state.manager.send_to_user(&player1_id, terminate_msg.clone());
    if gamemode != "ai" {
        state.manager.send_to_user(&player2_id, terminate_msg);
    }

    // Clear game state for players
    state.manager.set_user_game(&player1_id, None);
    if gamemode != "ai" {
        state.manager.set_user_game(&player2_id, None);
    }

    // Remove game broadcast for spectators
    state.manager.remove_game_broadcast(&game_id);

    // Remove game from store
    state.game_store.remove_game(&game_id).await;

    tracing::info!("Admin API: Game {} terminated successfully", game_id);

    Ok(Json(AdminResponse::success(format!(
        "Game '{}' terminated. Players: {} vs {}",
        game_id, player1_id, player2_id
    ))))
}

/// POST /admin/config/reload - Reload configuration from API/file
pub async fn reload_config(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
) -> Result<Json<AdminResponse>, (StatusCode, Json<AdminResponse>)> {
    validate_admin_key(&headers, &state)?;

    tracing::info!("Admin API: Reloading configuration...");

    let settings = state.refresh_combat_settings().await;

    tracing::info!(
        "Admin API: Configuration reloaded - max_score={}, initial_hand_size={}, turn_time_limit={}",
        settings.max_score,
        settings.initial_hand_size,
        settings.turn_time_limit
    );

    Ok(Json(AdminResponse::success(format!(
        "Configuration reloaded: max_score={}, initial_hand_size={}, turn_time_limit={}, modes: classic={}, ai={}, chaos={}",
        settings.max_score,
        settings.initial_hand_size,
        settings.turn_time_limit,
        settings.enabled_modes.classic,
        settings.enabled_modes.ai,
        settings.enabled_modes.chaos
    ))))
}
