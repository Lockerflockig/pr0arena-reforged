use std::collections::HashMap;
use std::sync::Arc;
use tokio::sync::RwLock;

use crate::models::game::Game;

/// Pure state container for games
/// Game logic is handled by GameModes
pub struct GameStore {
    games: Arc<RwLock<HashMap<String, Game>>>,
    ready_players: Arc<RwLock<HashMap<String, (u64, Vec<String>)>>>,
}

impl GameStore {
    pub fn new() -> Self {
        Self {
            games: Arc::new(RwLock::new(HashMap::new())),
            ready_players: Arc::new(RwLock::new(HashMap::new())),
        }
    }

    /// Get a clone of the games Arc for passing to modes
    pub fn games(&self) -> Arc<RwLock<HashMap<String, Game>>> {
        self.games.clone()
    }

    /// Get a mutable reference to ready_players
    pub async fn ready_players_mut(&self) -> tokio::sync::RwLockWriteGuard<'_, HashMap<String, (u64, Vec<String>)>> {
        self.ready_players.write().await
    }

    /// Insert a new game
    pub async fn insert_game(&self, game_id: String, game: Game) {
        self.games.write().await.insert(game_id, game);
    }

    /// Get a game by ID
    pub async fn get_game(&self, game_id: &str) -> Option<Game> {
        self.games.read().await.get(game_id).cloned()
    }

    /// Check if a game exists
    pub async fn has_game(&self, game_id: &str) -> bool {
        self.games.read().await.contains_key(game_id)
    }

    /// Remove a game
    pub async fn remove_game(&self, game_id: &str) {
        self.games.write().await.remove(game_id);
        self.ready_players.write().await.remove(game_id);
        tracing::info!("Game {} removed", game_id);
    }

    /// Execute a function with mutable access to a game
    pub async fn with_game_mut<F, R>(&self, game_id: &str, f: F) -> Result<R, String>
    where
        F: FnOnce(&mut Game) -> R,
    {
        let mut games = self.games.write().await;
        let game = games.get_mut(game_id).ok_or("Game not found")?;
        Ok(f(game))
    }
}

impl Default for GameStore {
    fn default() -> Self {
        Self::new()
    }
}
