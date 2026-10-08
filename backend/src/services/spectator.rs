use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use tokio::sync::RwLock;

use crate::messages::server::{GameInfo, ServerMessage, SpectatorPlayerInfo, SpectatorBattleResult};
use crate::models::card::Card;
use crate::models::game::{Game, GamePhase, PlayerSide};
use crate::services::session::SessionManager;

/// Manages spectators and their subscriptions to games
pub struct SpectatorManager {
    /// Maps game_id -> set of player_ids watching that game
    game_spectators: Arc<RwLock<HashMap<String, HashSet<String>>>>,
    /// Maps player_id -> game_id they are watching (a player can only watch one game at a time)
    player_watching: Arc<RwLock<HashMap<String, String>>>,
    /// Set of all connected player IDs (for broadcasting games list updates)
    connected_players: Arc<RwLock<HashSet<String>>>,
}

impl SpectatorManager {
    pub fn new() -> Self {
        Self {
            game_spectators: Arc::new(RwLock::new(HashMap::new())),
            player_watching: Arc::new(RwLock::new(HashMap::new())),
            connected_players: Arc::new(RwLock::new(HashSet::new())),
        }
    }

    /// Register a player as connected (for receiving games list broadcasts)
    pub async fn register_player(&self, player_id: &str) {
        let mut connected = self.connected_players.write().await;
        connected.insert(player_id.to_string());
    }

    /// Unregister a player when they disconnect
    pub async fn unregister_player(&self, player_id: &str) {
        let mut connected = self.connected_players.write().await;
        connected.remove(player_id);

        // Also remove from any spectating session
        self.leave_spectate(player_id).await;
    }

    /// Get all connected player IDs
    pub async fn get_connected_players(&self) -> Vec<String> {
        let connected = self.connected_players.read().await;
        connected.iter().cloned().collect()
    }

    /// Join as spectator for a game
    pub async fn join_spectate(&self, player_id: &str, game_id: &str) -> Result<(), String> {
        // First leave any existing spectate session
        self.leave_spectate(player_id).await;

        let mut game_spectators = self.game_spectators.write().await;
        let mut player_watching = self.player_watching.write().await;

        // Add to game's spectator set
        game_spectators
            .entry(game_id.to_string())
            .or_insert_with(HashSet::new)
            .insert(player_id.to_string());

        // Record which game the player is watching
        player_watching.insert(player_id.to_string(), game_id.to_string());

        tracing::info!("Player {} joined as spectator for game {}", player_id, game_id);
        Ok(())
    }

    /// Leave spectator mode
    pub async fn leave_spectate(&self, player_id: &str) {
        let mut game_spectators = self.game_spectators.write().await;
        let mut player_watching = self.player_watching.write().await;

        if let Some(game_id) = player_watching.remove(player_id) {
            if let Some(spectators) = game_spectators.get_mut(&game_id) {
                spectators.remove(player_id);
                if spectators.is_empty() {
                    game_spectators.remove(&game_id);
                }
            }
            tracing::info!("Player {} left spectating game {}", player_id, game_id);
        }
    }

    /// Get the game a player is currently spectating
    pub async fn get_watched_game(&self, player_id: &str) -> Option<String> {
        let player_watching = self.player_watching.read().await;
        player_watching.get(player_id).cloned()
    }

    /// Get all spectators for a game
    pub async fn get_spectators(&self, game_id: &str) -> Vec<String> {
        let game_spectators = self.game_spectators.read().await;
        game_spectators
            .get(game_id)
            .map(|s| s.iter().cloned().collect())
            .unwrap_or_default()
    }

    /// Get spectator count for a game
    pub async fn get_spectator_count(&self, game_id: &str) -> u32 {
        let game_spectators = self.game_spectators.read().await;
        game_spectators
            .get(game_id)
            .map(|s| s.len() as u32)
            .unwrap_or(0)
    }

    /// Clean up spectators when a game ends
    pub async fn game_ended(&self, game_id: &str) {
        let mut game_spectators = self.game_spectators.write().await;
        let mut player_watching = self.player_watching.write().await;

        if let Some(spectators) = game_spectators.remove(game_id) {
            for spectator_id in spectators {
                player_watching.remove(&spectator_id);
            }
            tracing::info!("Cleaned up spectators for ended game {}", game_id);
        }
    }

    /// Send a message to all spectators of a game
    pub async fn send_to_spectators(
        &self,
        game_id: &str,
        message: ServerMessage,
        session_manager: &SessionManager,
    ) {
        let spectators = self.get_spectators(game_id).await;
        for spectator_id in spectators {
            session_manager.send_to_player(&spectator_id, message.clone()).await;
        }
    }

    /// Broadcast games list to all connected players
    pub async fn broadcast_games_list(
        &self,
        games: Vec<GameInfo>,
        session_manager: &SessionManager,
    ) {
        let message = ServerMessage::GamesList { games };
        let connected = self.get_connected_players().await;
        for player_id in connected {
            session_manager.send_to_player(&player_id, message.clone()).await;
        }
    }

    /// Broadcast that a game was added
    pub async fn broadcast_game_added(
        &self,
        game: GameInfo,
        session_manager: &SessionManager,
    ) {
        let message = ServerMessage::GameAdded { game };
        let connected = self.get_connected_players().await;
        for player_id in connected {
            session_manager.send_to_player(&player_id, message.clone()).await;
        }
    }

    /// Broadcast that a game was removed
    pub async fn broadcast_game_removed(
        &self,
        game_id: &str,
        session_manager: &SessionManager,
    ) {
        let message = ServerMessage::GameRemoved {
            game_id: game_id.to_string(),
        };
        let connected = self.get_connected_players().await;
        for player_id in connected {
            session_manager.send_to_player(&player_id, message.clone()).await;
        }
    }

    /// Create SpectateState message from a Game
    pub fn create_spectate_state(game: &Game) -> ServerMessage {
        let current_turn = match game.current_turn {
            PlayerSide::Player1 => "player1".to_string(),
            PlayerSide::Player2 => "player2".to_string(),
        };

        ServerMessage::SpectateState {
            game_id: game.id.clone(),
            game_mode: game.gamemode.clone(),
            phase: game.phase.clone(),
            current_turn,
            player1: SpectatorPlayerInfo {
                name: game.player1.name.clone(),
                avatar: None, // Will be filled from session manager if needed
                hand: game.player1.hand.clone(),
                deck_count: game.player1.deck_count(),
                score: game.player1.score,
                selected_card: game.player1.selected_card.clone(),
                selected_trait: game.player1.selected_trait.clone(),
            },
            player2: SpectatorPlayerInfo {
                name: game.player2.name.clone(),
                avatar: None,
                hand: game.player2.hand.clone(),
                deck_count: game.player2.deck_count(),
                score: game.player2.score,
                selected_card: game.player2.selected_card.clone(),
                selected_trait: game.player2.selected_trait.clone(),
            },
        }
    }

    /// Create SpectateState message from a Game with avatars
    pub fn create_spectate_state_with_avatars(
        game: &Game,
        player1_avatar: Option<String>,
        player2_avatar: Option<String>,
    ) -> ServerMessage {
        let current_turn = match game.current_turn {
            PlayerSide::Player1 => "player1".to_string(),
            PlayerSide::Player2 => "player2".to_string(),
        };

        ServerMessage::SpectateState {
            game_id: game.id.clone(),
            game_mode: game.gamemode.clone(),
            phase: game.phase.clone(),
            current_turn,
            player1: SpectatorPlayerInfo {
                name: game.player1.name.clone(),
                avatar: player1_avatar,
                hand: game.player1.hand.clone(),
                deck_count: game.player1.deck_count(),
                score: game.player1.score,
                selected_card: game.player1.selected_card.clone(),
                selected_trait: game.player1.selected_trait.clone(),
            },
            player2: SpectatorPlayerInfo {
                name: game.player2.name.clone(),
                avatar: player2_avatar,
                hand: game.player2.hand.clone(),
                deck_count: game.player2.deck_count(),
                score: game.player2.score,
                selected_card: game.player2.selected_card.clone(),
                selected_trait: game.player2.selected_trait.clone(),
            },
        }
    }

    /// Create a spectator update message for card selection
    pub fn create_card_selected_update(
        player_side: PlayerSide,
        card: Card,
    ) -> ServerMessage {
        match player_side {
            PlayerSide::Player1 => ServerMessage::SpectateUpdate {
                player1_hand: None,
                player2_hand: None,
                player1_selected_card: Some(card),
                player2_selected_card: None,
                player1_selected_trait: None,
                player2_selected_trait: None,
                phase: None,
                player1_score: None,
                player2_score: None,
                current_turn: None,
                battle_result: None,
            },
            PlayerSide::Player2 => ServerMessage::SpectateUpdate {
                player1_hand: None,
                player2_hand: None,
                player1_selected_card: None,
                player2_selected_card: Some(card),
                player1_selected_trait: None,
                player2_selected_trait: None,
                phase: None,
                player1_score: None,
                player2_score: None,
                current_turn: None,
                battle_result: None,
            },
        }
    }

    /// Create a spectator update message for trait selection
    pub fn create_trait_selected_update(
        player_side: PlayerSide,
        trait_name: String,
    ) -> ServerMessage {
        match player_side {
            PlayerSide::Player1 => ServerMessage::SpectateUpdate {
                player1_hand: None,
                player2_hand: None,
                player1_selected_card: None,
                player2_selected_card: None,
                player1_selected_trait: Some(trait_name),
                player2_selected_trait: None,
                phase: None,
                player1_score: None,
                player2_score: None,
                current_turn: None,
                battle_result: None,
            },
            PlayerSide::Player2 => ServerMessage::SpectateUpdate {
                player1_hand: None,
                player2_hand: None,
                player1_selected_card: None,
                player2_selected_card: None,
                player1_selected_trait: None,
                player2_selected_trait: Some(trait_name),
                phase: None,
                player1_score: None,
                player2_score: None,
                current_turn: None,
                battle_result: None,
            },
        }
    }

    /// Create a spectator update message for phase change
    pub fn create_phase_change_update(phase: GamePhase) -> ServerMessage {
        ServerMessage::SpectateUpdate {
            player1_hand: None,
            player2_hand: None,
            player1_selected_card: None,
            player2_selected_card: None,
            player1_selected_trait: None,
            player2_selected_trait: None,
            phase: Some(phase),
            player1_score: None,
            player2_score: None,
            current_turn: None,
            battle_result: None,
        }
    }

    /// Create a spectator update message for battle result
    pub fn create_battle_result_update(
        winner: &str,
        trait_used: &str,
        player1_value: u32,
        player2_value: u32,
        player1_score: u32,
        player2_score: u32,
        current_turn: String,
    ) -> ServerMessage {
        let battle_result = SpectatorBattleResult {
            winner: winner.to_string(),
            trait_used: trait_used.to_string(),
            player1_value,
            player2_value,
        };

        ServerMessage::SpectateUpdate {
            player1_hand: None,
            player2_hand: None,
            player1_selected_card: None,
            player2_selected_card: None,
            player1_selected_trait: None,
            player2_selected_trait: None,
            phase: None,
            player1_score: Some(player1_score),
            player2_score: Some(player2_score),
            current_turn: Some(current_turn),
            battle_result: Some(battle_result),
        }
    }

    /// Create a spectator update message for draw cards
    pub fn create_draw_cards_update(
        player1_hand: Vec<Card>,
        player2_hand: Vec<Card>,
    ) -> ServerMessage {
        ServerMessage::SpectateUpdate {
            player1_hand: Some(player1_hand),
            player2_hand: Some(player2_hand),
            player1_selected_card: None,
            player2_selected_card: None,
            player1_selected_trait: None,
            player2_selected_trait: None,
            phase: None,
            player1_score: None,
            player2_score: None,
            current_turn: None,
            battle_result: None,
        }
    }
}

impl Default for SpectatorManager {
    fn default() -> Self {
        Self::new()
    }
}

/// Helper to create GameInfo from a Game
pub fn create_game_info(
    game: &Game,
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
