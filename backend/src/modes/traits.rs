use std::sync::Arc;
use async_trait::async_trait;
use tokio::sync::RwLock;
use std::collections::HashMap;

use crate::api::{GameResult, Pr0GameApiClient};
use crate::handlers::connection::Manager;
use crate::messages::server::ServerMessage;
use crate::models::game::Game;

/// Context passed to GameMode methods
pub struct GameContext<'a> {
    pub game_id: String,
    pub player_id: String,
    pub games: Arc<RwLock<HashMap<String, Game>>>,
    pub manager: Arc<Manager>,
    pub ready_players: &'a mut HashMap<String, (u64, Vec<String>)>,
    pub api_client: Arc<Pr0GameApiClient>,
    pub history: Arc<RwLock<Vec<GameResult>>>,
}

impl<'a> GameContext<'a> {
    pub async fn get_game(&self) -> Option<Game> {
        self.games.read().await.get(&self.game_id).cloned()
    }

    pub async fn with_game_mut<F, R>(&self, f: F) -> Result<R, String>
    where
        F: FnOnce(&mut Game) -> R,
    {
        let mut games = self.games.write().await;
        let game = games.get_mut(&self.game_id)
            .ok_or("Game not found")?;
        Ok(f(game))
    }
}

/// Trait defining a game mode's behavior
/// Each game mode implements this trait to define how events are handled
#[async_trait]
pub trait GameMode: Send + Sync {
    /// Called when a player joins the queue
    async fn on_queue_join(
        &self,
        _player_id: &str,
        _manager: Arc<Manager>,
    ) -> Result<Vec<(String, ServerMessage)>, String> {
        Ok(vec![])
    }

    /// Called when a game is created
    async fn on_game_create(
        &self,
        game: &Game,
    ) -> Result<Vec<(String, ServerMessage)>, String>;

    /// Called when a player signals they're ready (animations finished)
    async fn on_round_ready(
        &self,
        ctx: &mut GameContext<'_>,
    ) -> Result<Vec<(String, ServerMessage)>, String>;

    /// Called when a player selects a card
    async fn on_card_select(
        &self,
        ctx: &mut GameContext<'_>,
        card_id: u16,
    ) -> Result<Vec<(String, ServerMessage)>, String>;

    /// Called when a player selects a trait
    async fn on_trait_select(
        &self,
        ctx: &mut GameContext<'_>,
        trait_type: String,
    ) -> Result<Vec<(String, ServerMessage)>, String>;

    /// Called when a player's timer expires
    async fn on_timer_expire(
        &self,
        ctx: &mut GameContext<'_>,
    ) -> Result<Vec<(String, ServerMessage)>, String>;

    /// Called when a player submits their redraw request
    async fn on_redraw_cards(
        &self,
        ctx: &mut GameContext<'_>,
        card_ids: Vec<u16>,
    ) -> Result<Vec<(String, ServerMessage)>, String>;

    /// Called when a player disconnects
    async fn on_disconnect(
        &self,
        _game_id: &str,
        _player_id: &str,
    ) -> Result<Vec<(String, ServerMessage)>, String> {
        Ok(vec![])
    }

    /// Get the name of this game mode
    fn name(&self) -> &'static str;
}
