use std::collections::HashMap;
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio::sync::{mpsc, RwLock};
use uuid::Uuid;

use crate::messages::server::ServerMessage;

/// Duration after which a disconnected session expires and game is forfeited
/// Increased to 2 minutes to allow for unstable connections
pub const SESSION_TIMEOUT: Duration = Duration::from_secs(120);
/// Duration after which opponent can claim victory
/// Increased to 1 minute to be more lenient
pub const CLAIM_VICTORY_DELAY: Duration = Duration::from_secs(60);

/// Connection state of a player session
#[derive(Debug, Clone, PartialEq)]
pub enum ConnectionState {
    /// Player is actively connected
    Connected,
    /// Player disconnected, waiting for reconnect
    Disconnected { since: Instant },
}

impl ConnectionState {
    pub fn is_connected(&self) -> bool {
        matches!(self, ConnectionState::Connected)
    }

    pub fn is_disconnected(&self) -> bool {
        matches!(self, ConnectionState::Disconnected { .. })
    }

    /// Returns how long the player has been disconnected, if applicable
    pub fn disconnected_duration(&self) -> Option<Duration> {
        match self {
            ConnectionState::Connected => None,
            ConnectionState::Disconnected { since } => Some(since.elapsed()),
        }
    }

    /// Check if session has expired (disconnected for longer than timeout)
    pub fn is_expired(&self) -> bool {
        match self {
            ConnectionState::Connected => false,
            ConnectionState::Disconnected { since } => since.elapsed() >= SESSION_TIMEOUT,
        }
    }

    /// Check if opponent can claim victory (disconnected for longer than claim delay)
    pub fn can_opponent_claim_victory(&self) -> bool {
        match self {
            ConnectionState::Connected => false,
            ConnectionState::Disconnected { since } => since.elapsed() >= CLAIM_VICTORY_DELAY,
        }
    }
}

/// A consolidated player session containing all player state
#[derive(Debug)]
pub struct PlayerSession {
    pub player_id: String,
    pub username: String,
    pub avatar_url: Option<String>,
    pub auth_token: String,
    pub session_token: String,
    pub channel: Option<mpsc::UnboundedSender<ServerMessage>>,
    pub current_game_id: Option<String>,
    pub connection_state: ConnectionState,
    pub created_at: Instant,
}

impl PlayerSession {
    pub fn new(
        player_id: String,
        username: String,
        avatar_url: Option<String>,
        auth_token: String,
        channel: mpsc::UnboundedSender<ServerMessage>,
    ) -> Self {
        Self {
            player_id,
            username,
            avatar_url,
            auth_token,
            session_token: Uuid::new_v4().to_string(),
            channel: Some(channel),
            current_game_id: None,
            connection_state: ConnectionState::Connected,
            created_at: Instant::now(),
        }
    }

    /// Send a message to this player (if connected)
    pub fn send(&self, message: ServerMessage) -> bool {
        if let Some(ref channel) = self.channel {
            channel.send(message).is_ok()
        } else {
            false
        }
    }

    /// Check if this session can be reconnected to
    pub fn can_reconnect(&self) -> bool {
        match self.connection_state {
            ConnectionState::Connected => false, // Already connected
            ConnectionState::Disconnected { since } => since.elapsed() < SESSION_TIMEOUT,
        }
    }
}

/// Result of attempting to create or reconnect a session
#[derive(Debug)]
pub enum SessionResult {
    /// New session created successfully
    Created { session_token: String },
    /// Reconnected to existing session
    Reconnected { session_token: String, game_id: Option<String> },
    /// Session replaced (old connection will be closed)
    Replaced { session_token: String, game_id: Option<String> },
    /// Session expired, new session created
    Expired { session_token: String },
    /// Invalid session token for reconnect
    InvalidToken,
    /// Session was found but has expired - client should re-authenticate
    SessionExpired,
    /// No session found for this token
    NotFound,
}

/// Manages all player sessions with atomic operations
pub struct SessionManager {
    /// Primary storage: player_id -> PlayerSession
    sessions: Arc<RwLock<HashMap<String, PlayerSession>>>,
    /// Index for fast session token lookups: session_token -> player_id
    token_index: Arc<RwLock<HashMap<String, String>>>,
}

impl SessionManager {
    pub fn new() -> Self {
        Self {
            sessions: Arc::new(RwLock::new(HashMap::new())),
            token_index: Arc::new(RwLock::new(HashMap::new())),
        }
    }

    /// Attempt to create a new session for a player
    /// If player already has a session, replaces it (old connection will be dropped)
    pub async fn create_session(
        &self,
        player_id: String,
        username: String,
        avatar_url: Option<String>,
        auth_token: String,
        channel: mpsc::UnboundedSender<ServerMessage>,
    ) -> SessionResult {
        let mut sessions = self.sessions.write().await;
        let mut token_index = self.token_index.write().await;

        // Check if player already has a session
        let existing_game_id = if let Some(existing) = sessions.get(&player_id) {
            // Remove old session token from index
            token_index.remove(&existing.session_token);

            if existing.connection_state.is_connected() {
                tracing::info!(
                    "Player {} ({}) reconnecting - replacing existing connection",
                    username, player_id
                );
            }

            // Preserve game_id if player was in a game
            existing.current_game_id.clone()
        } else {
            None
        };

        // Create new session
        let mut session = PlayerSession::new(player_id.clone(), username.clone(), avatar_url, auth_token, channel);
        let session_token = session.session_token.clone();

        // Preserve game association
        session.current_game_id = existing_game_id.clone();

        // Update indexes atomically
        token_index.insert(session_token.clone(), player_id.clone());
        sessions.insert(player_id, session);

        // Return appropriate result
        if existing_game_id.is_some() {
            tracing::info!("Session replaced for {} with active game", username);
            SessionResult::Replaced { session_token, game_id: existing_game_id }
        } else {
            SessionResult::Created { session_token }
        }
    }

    /// Attempt to reconnect to an existing session using session token
    /// Simply replaces the channel if already connected (allows multiple devices)
    pub async fn reconnect_session(
        &self,
        player_id: &str,
        session_token: &str,
        channel: mpsc::UnboundedSender<ServerMessage>,
    ) -> SessionResult {
        let mut sessions = self.sessions.write().await;

        // Check if session exists and belongs to this player
        if let Some(session) = sessions.get_mut(player_id) {
            // Validate session token
            if session.session_token != session_token {
                tracing::warn!(
                    "Player {} attempted reconnect with invalid token: expected {}, got {}",
                    player_id,
                    &session.session_token[..8],
                    &session_token[..std::cmp::min(8, session_token.len())]
                );
                return SessionResult::InvalidToken;
            }

            // Check if session expired - return specific error so client knows to re-auth
            if session.connection_state.is_expired() {
                let expired_duration = session.connection_state.disconnected_duration()
                    .map(|d| d.as_secs())
                    .unwrap_or(0);
                tracing::info!(
                    "Player {} session expired during reconnect attempt (disconnected for {}s)",
                    player_id,
                    expired_duration
                );
                return SessionResult::SessionExpired;
            }

            // Reconnect successful - replace channel (works even if already connected)
            let game_id = session.current_game_id.clone();
            let was_connected = session.connection_state.is_connected();
            session.channel = Some(channel);
            session.connection_state = ConnectionState::Connected;

            if was_connected {
                tracing::info!(
                    "Player {} reconnected (replaced existing connection, game: {:?})",
                    player_id,
                    game_id
                );
            } else {
                tracing::info!(
                    "Player {} reconnected successfully (game: {:?})",
                    player_id,
                    game_id
                );
            }

            SessionResult::Reconnected {
                session_token: session.session_token.clone(),
                game_id,
            }
        } else {
            // No session exists for this player
            tracing::warn!(
                "Player {} attempted reconnect but no session exists",
                player_id
            );
            SessionResult::NotFound
        }
    }

    /// Mark a player as disconnected (starts the reconnect timeout)
    pub async fn mark_disconnected(&self, player_id: &str) {
        let mut sessions = self.sessions.write().await;

        if let Some(session) = sessions.get_mut(player_id) {
            session.connection_state = ConnectionState::Disconnected {
                since: Instant::now(),
            };
            session.channel = None;

            tracing::info!(
                "Player {} ({}) marked as disconnected, {}s to reconnect",
                session.username,
                player_id,
                SESSION_TIMEOUT.as_secs()
            );
        }
    }

    /// Completely remove a player's session (used when session expires or game ends)
    pub async fn remove_session(&self, player_id: &str) {
        let mut sessions = self.sessions.write().await;
        let mut token_index = self.token_index.write().await;

        if let Some(session) = sessions.remove(player_id) {
            token_index.remove(&session.session_token);
            tracing::info!(
                "Session removed for player {} ({})",
                session.username,
                player_id
            );
        }
    }

    /// Check if a player is currently connected
    pub async fn is_connected(&self, player_id: &str) -> bool {
        let sessions = self.sessions.read().await;
        sessions
            .get(player_id)
            .map(|s| s.connection_state.is_connected())
            .unwrap_or(false)
    }

    /// Check if a player has an active (non-expired) session
    pub async fn has_active_session(&self, player_id: &str) -> bool {
        let sessions = self.sessions.read().await;
        sessions
            .get(player_id)
            .map(|s| !s.connection_state.is_expired())
            .unwrap_or(false)
    }

    /// Get the session token for a player
    pub async fn get_session_token(&self, player_id: &str) -> Option<String> {
        let sessions = self.sessions.read().await;
        sessions.get(player_id).map(|s| s.session_token.clone())
    }

    /// Validate that a session token belongs to a specific player
    pub async fn validate_session_for_player(&self, session_token: &str, player_id: &str) -> bool {
        let token_index = self.token_index.read().await;
        token_index.get(session_token).map(|id| id == player_id).unwrap_or(false)
    }

    /// Get player ID from session token
    pub async fn get_player_id(&self, session_token: &str) -> Option<String> {
        let token_index = self.token_index.read().await;
        token_index.get(session_token).cloned()
    }

    /// Send a message to a player
    pub async fn send_to_player(&self, player_id: &str, message: ServerMessage) -> bool {
        let sessions = self.sessions.read().await;
        if let Some(session) = sessions.get(player_id) {
            session.send(message)
        } else {
            false
        }
    }

    /// Set the current game for a player
    pub async fn set_player_game(&self, player_id: &str, game_id: Option<String>) {
        let mut sessions = self.sessions.write().await;
        if let Some(session) = sessions.get_mut(player_id) {
            session.current_game_id = game_id;
        }
    }

    /// Get the current game ID for a player
    pub async fn get_player_game(&self, player_id: &str) -> Option<String> {
        let sessions = self.sessions.read().await;
        sessions.get(player_id).and_then(|s| s.current_game_id.clone())
    }

    /// Get player info (username, avatar)
    pub async fn get_player_info(&self, player_id: &str) -> Option<(String, Option<String>)> {
        let sessions = self.sessions.read().await;
        sessions
            .get(player_id)
            .map(|s| (s.username.clone(), s.avatar_url.clone()))
    }

    /// Get the auth token for a player (for API calls)
    pub async fn get_auth_token(&self, player_id: &str) -> Option<String> {
        let sessions = self.sessions.read().await;
        sessions.get(player_id).map(|s| s.auth_token.clone())
    }

    /// Get player's username
    pub async fn get_player_name(&self, player_id: &str) -> Option<String> {
        let sessions = self.sessions.read().await;
        sessions.get(player_id).map(|s| s.username.clone())
    }

    /// Get player's avatar
    pub async fn get_player_avatar(&self, player_id: &str) -> Option<String> {
        let sessions = self.sessions.read().await;
        sessions.get(player_id).and_then(|s| s.avatar_url.clone())
    }

    /// Check if opponent can claim victory against a disconnected player
    pub async fn can_claim_victory_against(&self, player_id: &str) -> bool {
        let sessions = self.sessions.read().await;
        sessions
            .get(player_id)
            .map(|s| s.connection_state.can_opponent_claim_victory())
            .unwrap_or(false)
    }

    /// Check if a player's session has expired
    pub async fn is_session_expired(&self, player_id: &str) -> bool {
        let sessions = self.sessions.read().await;
        sessions
            .get(player_id)
            .map(|s| s.connection_state.is_expired())
            .unwrap_or(true) // No session = expired
    }

    /// Get connection state for a player
    pub async fn get_connection_state(&self, player_id: &str) -> Option<ConnectionState> {
        let sessions = self.sessions.read().await;
        sessions.get(player_id).map(|s| s.connection_state.clone())
    }

    /// Clean up expired sessions (should be called periodically)
    pub async fn cleanup_expired_sessions(&self) -> Vec<String> {
        let mut sessions = self.sessions.write().await;
        let mut token_index = self.token_index.write().await;

        let expired: Vec<_> = sessions
            .iter()
            .filter(|(_, s)| s.connection_state.is_expired())
            .map(|(id, s)| (id.clone(), s.session_token.clone()))
            .collect();

        for (player_id, session_token) in &expired {
            sessions.remove(player_id);
            token_index.remove(session_token);
            tracing::info!("Cleaned up expired session for player {}", player_id);
        }

        expired.into_iter().map(|(id, _)| id).collect()
    }
}

impl Default for SessionManager {
    fn default() -> Self {
        Self::new()
    }
}
