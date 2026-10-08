use axum::{
    extract::{
        ws::{Message, WebSocket, WebSocketUpgrade},
        State,
    },
    response::IntoResponse,
};
use futures::{SinkExt, StreamExt};
use std::sync::Arc;
use std::time::Duration;
use tokio::sync::{mpsc, oneshot};

use crate::{
    handlers::connection_actor::{ConnectionActor, ConnectionConfig},
    handlers::disconnect::handle_disconnect,
    handlers::game_actions::{handle_redraw_cards, handle_round_ready, handle_select_card, handle_select_trait, handle_use_special},
    handlers::helpers::{get_games_list, get_user_decks, handle_refresh_decks, send_error, send_game_state, send_json},
    handlers::matchmaking::handle_join_queue,
    handlers::spectator::{handle_spectate_join, handle_spectate_leave, recv_spectator, spectator_update_to_message},
    messages::{client::ClientMessage, server::ServerMessage},
    handlers::history::get_personal_history,
    AppState,
};

/// WebSocket handler - no query parameters needed, authentication via first message
pub async fn ws_handler(
    ws: WebSocketUpgrade,
    State(state): State<Arc<AppState>>,
) -> impl IntoResponse {
    ws.on_upgrade(move |socket| handle_socket(socket, state))
}

async fn handle_socket(socket: WebSocket, state: Arc<AppState>) {
    let (mut sender, mut receiver) = socket.split();

    // Wait for first message (authenticate or reconnect)
    let first_msg_timeout = Duration::from_secs(10);
    let first_message = tokio::time::timeout(first_msg_timeout, receiver.next()).await;

    let first_msg = match first_message {
        Ok(Some(Ok(Message::Text(text)))) => {
            match serde_json::from_str::<ClientMessage>(&text) {
                Ok(msg) => msg,
                Err(e) => {
                    tracing::warn!("Invalid first message: {}", e);
                    send_error(&mut sender, "Invalid message format").await;
                    return;
                }
            }
        }
        Ok(Some(Ok(Message::Close(_)))) => {
            tracing::debug!("Connection closed before authentication");
            return;
        }
        Ok(Some(Err(e))) => {
            tracing::error!("WebSocket error: {}", e);
            return;
        }
        Ok(None) => {
            tracing::debug!("Connection ended before first message");
            return;
        }
        Err(_) => {
            tracing::warn!("Authentication timeout");
            send_error(&mut sender, "Authentication timeout").await;
            return;
        }
        _ => {
            tracing::debug!("Unexpected message type before authentication");
            send_error(&mut sender, "Expected text message").await;
            return;
        }
    };

    // Reunite socket for actor
    let socket = match sender.reunite(receiver) {
        Ok(s) => s,
        Err(_) => {
            tracing::error!("Failed to reunite socket");
            return;
        }
    };

    // Handle first message - must be "Authenticate" or "Reconnect"
    match first_msg {
        ClientMessage::Authenticate { token } => {
            handle_authenticate(socket, state, token).await;
        }
        ClientMessage::Reconnect { session_token, user_token } => {
            handle_reconnect(socket, state, session_token, user_token).await;
        }
        _ => {
            let (mut sender, _) = socket.split();
            tracing::warn!("First message must be 'authenticate' or 'reconnect'");
            send_error(&mut sender, "First message must be 'authenticate' or 'reconnect'").await;
        }
    }
}

/// Handle JWT authentication flow
async fn handle_authenticate(
    socket: WebSocket,
    state: Arc<AppState>,
    jwt_token: String,
) {
    let (mut sender, receiver) = socket.split();

    // Check if this is a test user login (empty token + TEST_USER configured)
    let (player_id, username, avatar, auth_token, decks): (String, String, Option<String>, String, Vec<crate::api::types::UserDeckInfo>) = if jwt_token.is_empty() {
        // Check if test user mode is enabled
        if let Some(test_username) = state.test_user() {
            // Generate unique player ID for test user
            let test_player_id = format!("test_{}", uuid::Uuid::new_v4().to_string().split('-').next().unwrap_or("0"));
            tracing::info!("Test user login: {} (ID: {})", test_username, test_player_id);

            // Test user gets deck ID 0 (will be used when joining queue)
            let test_decks = vec![crate::api::types::UserDeckInfo {
                id: 0,
                name: "Test Deck".to_string(),
                created_at: String::new(),
            }];

            (test_player_id, test_username.to_string(), None, String::new(), test_decks)
        } else {
            tracing::warn!("Empty token provided but TEST_USER is not configured");
            send_error(&mut sender, "Authentication failed: empty token").await;
            return;
        }
    } else {
        // Normal JWT validation
        let user = match state.jwt_validator.validate(&jwt_token) {
            Ok(claims) => claims.user,
            Err(e) => {
                tracing::warn!("JWT validation failed: {}", e);
                send_error(&mut sender, &format!("Authentication failed: {}", e)).await;
                return;
            }
        };

        tracing::info!("JWT validated for user: {} (ID: {})", user.username, user.user_id);

        // Get user decks from API (no caching)
        let decks = match get_user_decks(&state, user.user_id).await {
            Ok(decks) => decks,
            Err(e) => {
                tracing::warn!("Failed to load decks for user {}: {}", user.username, e);
                Vec::new() // Continue with empty decks
            }
        };

        (user.user_id.to_string(), user.username.clone(), Some(user.avatar.clone()), user.token.clone(), decks)
    };

    // Reunite socket
    let socket = match sender.reunite(receiver) {
        Ok(s) => s,
        Err(_) => {
            tracing::error!("Failed to reunite socket");
            return;
        }
    };

    // Create channels
    let (tx, rx) = mpsc::unbounded_channel::<ServerMessage>();
    let (close_tx, close_rx) = oneshot::channel::<()>();

    // Authenticate with manager (closes old connections)
    let auth_result = state.manager.authenticate_single(
        player_id.clone(),
        username.clone(),
        avatar.clone(),
        auth_token,
        tx.clone(),
        close_tx,
    );

    let game_id = auth_result.user_state.current_game.clone();

    tracing::info!(
        "Player {} ({}) authenticated (reconnect: {}, game: {:?})",
        username, player_id, auth_result.is_reconnect, game_id
    );

    // Notify opponent if reconnecting to a game
    if let Some(ref gid) = game_id {
        if let Some(opponent_id) = state.manager.get_opponent_id(&player_id, gid) {
            state.manager.send_to_user(&opponent_id, ServerMessage::OpponentReconnected);
        }
    }

    // Build deck info for response
    let deck_infos: Vec<crate::messages::server::DeckInfo> = decks
        .iter()
        .map(|d| crate::messages::server::DeckInfo {
            id: d.id,
            name: d.name.clone(),
        })
        .collect();

    // Build game modes list based on enabled modes from settings
    let combat_settings = state.get_combat_settings().await;
    let mut game_modes = Vec::new();

    if combat_settings.enabled_modes.classic {
        game_modes.push(crate::messages::server::GameModeInfo {
            id: "classic".to_string(),
            name: "Classic".to_string(),
            description: "Standard pr0game arena rules".to_string(),
        });
    }
    if combat_settings.enabled_modes.ai {
        game_modes.push(crate::messages::server::GameModeInfo {
            id: "ai".to_string(),
            name: "vs AI".to_string(),
            description: "Play against an AI opponent".to_string(),
        });
    }
    if combat_settings.enabled_modes.chaos {
        game_modes.push(crate::messages::server::GameModeInfo {
            id: "chaos".to_string(),
            name: "Chaos".to_string(),
            description: "Classic rules with special abilities".to_string(),
        });
    }

    // Generate session token from connection ID
    let session_token = auth_result.connection_id.to_string();

    // Store session token → user_id mapping for reconnect
    state.manager.store_session_token(session_token.clone(), player_id.clone());

    // Send connected message
    let connected_msg = ServerMessage::Connected {
        player_id: player_id.clone(),
        username: username.clone(),
        avatar: avatar.clone().unwrap_or_default(),
        decks: deck_infos,
        game_modes,
        session_token: session_token.clone(),
    };
    let _ = tx.send(connected_msg);

    // Send games list
    let games = get_games_list(&state).await;
    let _ = tx.send(ServerMessage::GamesList { games });

    // Send queue status
    let queue_players = state.manager.get_queue_players();
    let _ = tx.send(ServerMessage::QueueStatus { players: queue_players });

    // Send game state if reconnecting to a game
    if game_id.is_some() {
        send_game_state(&state, &player_id, &tx).await;
    }

    // Create connection config from app config
    let conn_config = ConnectionConfig::from_config(&state.config);

    // Create and spawn connection actor
    let actor = ConnectionActor::new(
        auth_result.connection_id,
        player_id.clone(),
        state.manager.clone(),
        rx,
        close_rx,
        conn_config,
    );

    // Spawn actor with message handler
    let state_clone = state.clone();
    let player_id_clone = player_id.clone();
    let username_clone = username.clone();

    tokio::spawn(async move {
        run_connection_with_handler(
            actor,
            socket,
            state_clone,
            player_id_clone,
            username_clone,
            session_token,
            tx,
        ).await;
    });
}

/// Handle reconnect with session token and optional JWT fallback
///
/// Strategy:
/// 1. If JWT (user_token) is provided, always use it for authentication (most reliable)
/// 2. If only session_token is provided, try to restore session for active games
/// 3. Provide clear error messages to guide the client
async fn handle_reconnect(
    socket: WebSocket,
    state: Arc<AppState>,
    session_token: String,
    user_token: Option<String>,
) {
    let (mut sender, receiver) = socket.split();

    // Step 1: If JWT is provided, always use it (most reliable method)
    // This handles F5/refresh cases where session_token might be stale
    if let Some(jwt_token) = user_token {
        tracing::info!("Reconnect with JWT provided, using JWT authentication");

        // Reunite socket for authenticate
        let socket = match sender.reunite(receiver) {
            Ok(s) => s,
            Err(_) => {
                tracing::error!("Failed to reunite socket");
                return;
            }
        };

        // Use the authenticate flow to create/restore session
        handle_authenticate(socket, state, jwt_token).await;
        return;
    }

    // Step 2: No JWT provided - try session_token for active game reconnect only
    if let Some(user_id) = state.manager.get_user_id_by_session_token(&session_token) {
        if let Some(user_state) = state.manager.get_user(&user_id) {
            if user_state.current_game.is_some() {
                tracing::warn!(
                    "Session token valid for user {} with active game, but JWT required for security",
                    user_id
                );
                send_error(&mut sender, "Active game found. Please provide JWT token for reconnection.").await;
                return;
            }
        }
    }

    // Step 3: No valid session or game - request full re-authentication
    tracing::warn!("Reconnect failed: no valid session and no JWT provided");
    send_error(&mut sender, "Session expired. Please authenticate with your token.").await;
}

/// Run connection actor with integrated message handling
async fn run_connection_with_handler(
    mut actor: ConnectionActor,
    socket: WebSocket,
    state: Arc<AppState>,
    player_id: String,
    username: String,
    session_token: String,
    tx: mpsc::UnboundedSender<ServerMessage>,
) {
    let (mut ws_sender, mut ws_receiver) = socket.split();

    let mut ping_timer = tokio::time::interval(Duration::from_secs(actor.config.ping_interval_secs));
    let mut last_pong = tokio::time::Instant::now();

    tracing::info!("Connection started for user {} (conn: {})", player_id, actor.id);

    loop {
        tokio::select! {
            // 1. Incoming WebSocket messages
            msg = ws_receiver.next() => {
                match msg {
                    Some(Ok(Message::Text(text))) => {
                        handle_client_message(
                            &text,
                            &state,
                            &player_id,
                            &username,
                            &session_token,
                            &tx,
                            &mut actor,
                        ).await;
                    }
                    Some(Ok(Message::Pong(_))) => {
                        last_pong = tokio::time::Instant::now();
                        state.manager.update_pong(actor.id);
                    }
                    Some(Ok(Message::Ping(data))) => {
                        if ws_sender.send(Message::Pong(data)).await.is_err() {
                            break;
                        }
                    }
                    Some(Ok(Message::Close(_))) => {
                        tracing::info!("WebSocket closed by client for {}", player_id);
                        break;
                    }
                    Some(Err(e)) => {
                        tracing::warn!("WebSocket error for {}: {}", player_id, e);
                        break;
                    }
                    None => {
                        tracing::info!("WebSocket stream ended for {}", player_id);
                        break;
                    }
                    _ => {}
                }
            }

            // 2. Outgoing server messages
            msg = actor.outgoing_rx.recv() => {
                match msg {
                    Some(server_msg) => {
                        if let Err(e) = send_json(&mut ws_sender, &server_msg).await {
                            tracing::warn!("Failed to send message to {}: {}", player_id, e);
                            break;
                        }
                    }
                    None => {
                        tracing::info!("Outgoing channel closed for {}", player_id);
                        break;
                    }
                }
            }

            // 3. Spectator updates (if subscribed)
            update = recv_spectator(&mut actor.spectator_rx) => {
                if let Some(result) = update {
                    match result {
                        Ok(spectator_update) => {
                            let msg = spectator_update_to_message(spectator_update);
                            if let Err(e) = send_json(&mut ws_sender, &msg).await {
                                tracing::warn!("Failed to send spectator update to {}: {}", player_id, e);
                                break;
                            }
                        }
                        Err(tokio::sync::broadcast::error::RecvError::Closed) => {
                            let msg = ServerMessage::SpectateLeft {
                                reason: Some("Game ended".to_string()),
                            };
                            let _ = send_json(&mut ws_sender, &msg).await;
                            actor.spectator_rx = None;
                        }
                        Err(tokio::sync::broadcast::error::RecvError::Lagged(n)) => {
                            tracing::warn!("Spectator {} lagged {} messages", player_id, n);
                        }
                    }
                }
            }

            // 4. Ping timer
            _ = ping_timer.tick() => {
                if last_pong.elapsed() > Duration::from_secs(actor.config.pong_timeout_secs) {
                    tracing::warn!("Pong timeout for {} (conn: {})", player_id, actor.id);
                    break;
                }
                if ws_sender.send(Message::Ping(vec![])).await.is_err() {
                    break;
                }
            }

            // 5. Close signal from manager
            _ = &mut actor.close_rx => {
                tracing::info!("Close signal received for {} (conn: {})", player_id, actor.id);
                let _ = ws_sender.send(Message::Close(None)).await;
                break;
            }
        }
    }

    // Cleanup
    tracing::info!("Connection ended for user {} (conn: {})", player_id, actor.id);
    handle_disconnect(&state, &player_id, actor.id).await;
}

/// Handle incoming client message
async fn handle_client_message(
    text: &str,
    state: &Arc<AppState>,
    player_id: &str,
    username: &str,
    session_token: &str,
    tx: &mpsc::UnboundedSender<ServerMessage>,
    actor: &mut ConnectionActor,
) {
    let client_msg: ClientMessage = match serde_json::from_str(text) {
        Ok(msg) => msg,
        Err(e) => {
            tracing::warn!("Invalid message from {}: {}", player_id, e);
            let _ = tx.send(ServerMessage::Error {
                message: "Invalid message format".to_string(),
            });
            return;
        }
    };

    // Extract and validate session token
    let msg_session_token = match &client_msg {
        ClientMessage::Authenticate { .. } => {
            let _ = tx.send(ServerMessage::Error {
                message: "Already authenticated".to_string(),
            });
            return;
        }
        ClientMessage::JoinQueue { session_token, .. } => session_token,
        ClientMessage::LeaveQueue { session_token } => session_token,
        ClientMessage::SelectCard { session_token, .. } => session_token,
        ClientMessage::SelectTrait { session_token, .. } => session_token,
        ClientMessage::RoundReady { session_token } => session_token,
        ClientMessage::Reconnect { session_token, .. } => session_token,
        ClientMessage::ClaimVictory { session_token } => session_token,
        ClientMessage::RefreshDecks { session_token } => session_token,
        ClientMessage::RedrawCards { session_token, .. } => session_token,
        ClientMessage::SpectateJoin { session_token, .. } => session_token,
        ClientMessage::SpectateLeave { session_token } => session_token,
        ClientMessage::UseSpecial { session_token, .. } => session_token,
        ClientMessage::GetHistory { session_token, .. } => session_token,
        // Deck editor messages
        ClientMessage::GetUserCards { session_token } => session_token,
        ClientMessage::SaveDeck { session_token, .. } => session_token,
        ClientMessage::DeleteDeck { session_token, .. } => session_token,
        ClientMessage::GetDeckCards { session_token, .. } => session_token,
    };

    if msg_session_token != session_token {
        tracing::warn!("Session token mismatch for player {}", player_id);
        let _ = tx.send(ServerMessage::Error {
            message: "Invalid session token".to_string(),
        });
        return;
    }

    // Process message
    match client_msg {
        ClientMessage::JoinQueue { deck_id, game_mode, .. } => {
            handle_join_queue(state, player_id, username, deck_id, game_mode, tx).await;
        }
        ClientMessage::LeaveQueue { .. } => {
            state.manager.leave_queue(player_id);
            state.manager.broadcast_queue_status();
            tracing::info!("Player {} left queue", player_id);
        }
        ClientMessage::SelectCard { card_id, .. } => {
            handle_select_card(state, player_id, card_id, tx).await;
        }
        ClientMessage::SelectTrait { trait_type, .. } => {
            handle_select_trait(state, player_id, trait_type, tx).await;
        }
        ClientMessage::RoundReady { .. } => {
            handle_round_ready(state, player_id).await;
        }
        ClientMessage::Reconnect { .. } => {
            send_game_state(state, player_id, tx).await;
        }
        ClientMessage::ClaimVictory { .. } => {
            crate::handlers::disconnect::handle_claim_victory(state, player_id, tx).await;
        }
        ClientMessage::RefreshDecks { .. } => {
            handle_refresh_decks(state, player_id, tx).await;
        }
        ClientMessage::RedrawCards { card_ids, .. } => {
            handle_redraw_cards(state, player_id, card_ids, tx).await;
        }
        ClientMessage::SpectateJoin { game_id, .. } => {
            handle_spectate_join(state, player_id, &game_id, tx, actor).await;
        }
        ClientMessage::SpectateLeave { .. } => {
            handle_spectate_leave(state, player_id, tx, actor).await;
        }
        ClientMessage::UseSpecial { special, card_id, .. } => {
            handle_use_special(state, player_id, special, card_id, tx).await;
        }
        ClientMessage::GetHistory { .. } => {
            if let Ok(pid) = player_id.parse::<i64>() {
                get_personal_history(state.history.clone(), pid, tx).await;
            }
        }
        ClientMessage::Authenticate { .. } => {
            // Already handled above
        }
        // Deck editor messages
        ClientMessage::GetUserCards { .. } => {
            crate::handlers::deck_editor::handle_get_user_cards(state, player_id, tx).await;
        }
        ClientMessage::SaveDeck { name, cards, deck_id, .. } => {
            crate::handlers::deck_editor::handle_save_deck(state, player_id, name, cards, deck_id, tx).await;
        }
        ClientMessage::DeleteDeck { deck_id, .. } => {
            crate::handlers::deck_editor::handle_delete_deck(state, player_id, deck_id, tx).await;
        }
        ClientMessage::GetDeckCards { deck_id, .. } => {
            crate::handlers::deck_editor::handle_get_deck_cards(state, player_id, deck_id, tx).await;
        }
    }
}
