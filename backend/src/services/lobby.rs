use std::collections::HashMap;
use std::sync::Arc;
use tokio::sync::RwLock;
use uuid::Uuid;

/// Player waiting in queue with their selected deck
#[derive(Clone)]
pub struct QueuedPlayer {
    pub player_id: String,
    pub deck_id: i32,
    pub game_mode: String,
}

/// Lobby manages the matchmaking queue
/// Session management is handled by SessionManager
pub struct Lobby {
    /// Players waiting for a match
    waiting_players: Arc<RwLock<Vec<QueuedPlayer>>>,
    /// Mapping of player_id -> game_id for active games
    player_games: Arc<RwLock<HashMap<String, String>>>,
}

impl Lobby {
    pub fn new() -> Self {
        Self {
            waiting_players: Arc::new(RwLock::new(Vec::new())),
            player_games: Arc::new(RwLock::new(HashMap::new())),
        }
    }

    /// Get write access to waiting players queue
    pub async fn waiting_players_write(&self) -> tokio::sync::RwLockWriteGuard<'_, Vec<QueuedPlayer>> {
        self.waiting_players.write().await
    }

    /// Add player to queue with their selected deck and game mode
    /// Returns Some((game_id, opponent_id, opponent_deck_id, game_mode)) if match found
    pub async fn add_to_queue(&self, player_id: String, deck_id: i32, game_mode: String) -> Option<(String, String, i32, String)> {
        let mut queue = self.waiting_players.write().await;

        // Check if there's someone waiting with the same game mode
        let waiting_index = queue.iter().position(|p| p.game_mode == game_mode);

        if let Some(index) = waiting_index {
            // Found a match!
            let waiting_player = queue.remove(index);
            let game_id = Uuid::new_v4().to_string();
            tracing::info!(
                "Match created: {} (deck {}) vs {} (deck {}) mode={} (game: {})",
                waiting_player.player_id,
                waiting_player.deck_id,
                player_id,
                deck_id,
                game_mode,
                game_id
            );
            Some((game_id, waiting_player.player_id, waiting_player.deck_id, game_mode))
        } else {
            // No one waiting with same mode, add to queue
            queue.push(QueuedPlayer {
                player_id: player_id.clone(),
                deck_id,
                game_mode: game_mode.clone(),
            });
            tracing::info!(
                "Player {} (deck {}, mode {}) added to queue. Queue size: {}",
                player_id,
                deck_id,
                game_mode,
                queue.len()
            );
            None
        }
    }

    /// Remove player from queue (if they were waiting)
    pub async fn remove_from_queue(&self, player_id: &str) {
        let mut queue = self.waiting_players.write().await;
        let before = queue.len();
        queue.retain(|p| p.player_id != player_id);
        if queue.len() < before {
            tracing::info!(
                "Player {} removed from queue. Queue size: {}",
                player_id,
                queue.len()
            );
        }
    }

    /// Check if player is in queue
    pub async fn is_in_queue(&self, player_id: &str) -> bool {
        let queue = self.waiting_players.read().await;
        queue.iter().any(|p| p.player_id == player_id)
    }

    /// Register a player to a game
    pub async fn register_player_game(&self, player_id: String, game_id: String) {
        let mut games = self.player_games.write().await;
        games.insert(player_id, game_id);
    }

    /// Get the game ID for a player
    pub async fn get_player_game(&self, player_id: &str) -> Option<String> {
        let games = self.player_games.read().await;
        games.get(player_id).cloned()
    }

    /// Clear player's game association (used when game ends)
    pub async fn clear_player_game(&self, player_id: &str) {
        let mut games = self.player_games.write().await;
        games.remove(player_id);
        tracing::debug!("Cleared game association for player {}", player_id);
    }

    /// Get the opponent's player_id in a game
    pub async fn get_opponent_id(&self, player_id: &str, game_id: &str) -> Option<String> {
        let games = self.player_games.read().await;
        games
            .iter()
            .find(|(id, gid)| *gid == game_id && *id != player_id)
            .map(|(id, _)| id.clone())
    }

    /// Clean up player from lobby (remove from queue and clear game association)
    pub async fn remove_player(&self, player_id: &str) {
        self.remove_from_queue(player_id).await;
        self.clear_player_game(player_id).await;
    }
}

impl Default for Lobby {
    fn default() -> Self {
        Self::new()
    }
}
