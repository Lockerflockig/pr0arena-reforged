use std::sync::Arc;
use tokio::sync::mpsc;

use crate::{
    handlers::connection::{SpectatorUpdate, SpectatorSpecialUsed},
    handlers::connection_actor::ConnectionActor,
    messages::server::{ServerMessage, SpectatorPlayerInfo, SpectatorBattleResult},
    models::card::Card,
    models::game::{Game, PlayerSide},
    models::player::Player,
    AppState,
};

/// Helper to receive spectator updates
pub async fn recv_spectator(
    rx: &mut Option<tokio::sync::broadcast::Receiver<SpectatorUpdate>>,
) -> Option<Result<SpectatorUpdate, tokio::sync::broadcast::error::RecvError>> {
    match rx {
        Some(receiver) => Some(receiver.recv().await),
        None => {
            std::future::pending::<()>().await;
            None
        }
    }
}

/// Convert PlayerSide to string
fn player_side_to_string(side: PlayerSide) -> String {
    match side {
        PlayerSide::Player1 => "player1".to_string(),
        PlayerSide::Player2 => "player2".to_string(),
    }
}

/// Create SpectatorPlayerInfo from Player
fn create_player_info(player: &Player, avatar: Option<String>) -> SpectatorPlayerInfo {
    SpectatorPlayerInfo {
        name: player.name.clone(),
        avatar,
        hand: player.hand.clone(),
        deck_count: player.deck_count(),
        score: player.score,
        selected_card: player.selected_card.clone(),
        selected_trait: player.selected_trait.clone(),
    }
}

/// Create SpectatorUpdate from game state
fn create_spectator_update(game: &Game) -> SpectatorUpdate {
    SpectatorUpdate {
        player1_hand: Some(game.player1.hand.clone()),
        player2_hand: Some(game.player2.hand.clone()),
        player1_deck_count: Some(game.player1.deck_count()),
        player2_deck_count: Some(game.player2.deck_count()),
        player1_selected_card: game.player1.selected_card.clone(),
        player2_selected_card: game.player2.selected_card.clone(),
        player1_selected_trait: game.player1.selected_trait.clone(),
        player2_selected_trait: game.player2.selected_trait.clone(),
        phase: Some(game.phase.clone()),
        player1_score: Some(game.player1.score),
        player2_score: Some(game.player2.score),
        current_turn: Some(player_side_to_string(game.current_turn)),
        game_ended: game.game_ended,
        battle_result: None,
        special_used: None,
    }
}

/// Create empty SpectatorUpdate for game end
fn create_game_ended_update() -> SpectatorUpdate {
    SpectatorUpdate {
        player1_hand: None,
        player2_hand: None,
        player1_deck_count: None,
        player2_deck_count: None,
        player1_selected_card: None,
        player2_selected_card: None,
        player1_selected_trait: None,
        player2_selected_trait: None,
        phase: None,
        player1_score: None,
        player2_score: None,
        current_turn: None,
        game_ended: true,
        battle_result: None,
        special_used: None,
    }
}

/// Convert SpectatorUpdate to ServerMessage
pub fn spectator_update_to_message(update: SpectatorUpdate) -> ServerMessage {
    // If special_used is present, send that as a separate message type
    if let Some(special) = update.special_used {
        return ServerMessage::SpectateSpecialUsed {
            special: special.special,
            player: special.player,
            card: special.card,
            bonus: special.bonus,
            destroyed_card: special.destroyed_card,
        };
    }

    ServerMessage::SpectateUpdate {
        player1_hand: update.player1_hand,
        player2_hand: update.player2_hand,
        player1_deck_count: update.player1_deck_count,
        player2_deck_count: update.player2_deck_count,
        player1_selected_card: update.player1_selected_card,
        player2_selected_card: update.player2_selected_card,
        player1_selected_trait: update.player1_selected_trait,
        player2_selected_trait: update.player2_selected_trait,
        phase: update.phase,
        player1_score: update.player1_score,
        player2_score: update.player2_score,
        current_turn: update.current_turn,
        battle_result: update.battle_result,
    }
}

/// Create SpectateState message from game
pub fn create_spectate_state(
    game: &Game,
    player1_avatar: Option<String>,
    player2_avatar: Option<String>,
) -> ServerMessage {
    ServerMessage::SpectateState {
        game_id: game.id.clone(),
        game_mode: game.gamemode.clone(),
        phase: game.phase.clone(),
        current_turn: player_side_to_string(game.current_turn),
        player1: create_player_info(&game.player1, player1_avatar),
        player2: create_player_info(&game.player2, player2_avatar),
    }
}

/// Send game state update to all spectators
pub async fn send_spectator_game_update(state: &Arc<AppState>, game_id: &str) -> bool {
    let games = state.game_store.games();
    let games_read = games.read().await;

    let Some(game) = games_read.get(game_id).cloned() else {
        return false;
    };
    drop(games_read);

    state.manager.broadcast_game(game_id, create_spectator_update(&game));
    game.game_ended
}

/// Send battle result to all spectators of a game
pub fn send_spectator_battle_result(
    state: &Arc<AppState>,
    game_id: &str,
    winner: &str,
    trait_used: &str,
    player1_value: u32,
    player2_value: u32,
    player1_score: u32,
    player2_score: u32,
) {
    let update = SpectatorUpdate {
        player1_hand: None,
        player2_hand: None,
        player1_deck_count: None,
        player2_deck_count: None,
        player1_selected_card: None,
        player2_selected_card: None,
        player1_selected_trait: None,
        player2_selected_trait: None,
        phase: None,
        player1_score: Some(player1_score),
        player2_score: Some(player2_score),
        current_turn: None,
        game_ended: false,
        battle_result: Some(SpectatorBattleResult {
            winner: winner.to_string(),
            trait_used: trait_used.to_string(),
            player1_value,
            player2_value,
        }),
        special_used: None,
    };
    state.manager.broadcast_game(game_id, update);
}

/// Send special usage notification to all spectators of a game
pub fn send_spectator_special_used(
    state: &Arc<AppState>,
    game_id: &str,
    special: &str,
    player: PlayerSide,
    card: Option<Card>,
    bonus: Option<u32>,
    destroyed_card: Option<Card>,
) {
    let player_str = match player {
        PlayerSide::Player1 => "player1",
        PlayerSide::Player2 => "player2",
    };
    let update = SpectatorUpdate {
        player1_hand: None,
        player2_hand: None,
        player1_deck_count: None,
        player2_deck_count: None,
        player1_selected_card: None,
        player2_selected_card: None,
        player1_selected_trait: None,
        player2_selected_trait: None,
        phase: None,
        player1_score: None,
        player2_score: None,
        current_turn: None,
        game_ended: false,
        battle_result: None,
        special_used: Some(SpectatorSpecialUsed {
            special: special.to_string(),
            player: player_str.to_string(),
            card,
            bonus,
            destroyed_card,
        }),
    };
    state.manager.broadcast_game(game_id, update);
}

/// Handle spectator cleanup when game ends
pub async fn handle_game_end_for_spectators(state: &Arc<AppState>, game_id: &str) {
    state.manager.broadcast_game(game_id, create_game_ended_update());
    state.manager.remove_game_broadcast(game_id);
    state.manager.broadcast_all(ServerMessage::GameRemoved { game_id: game_id.to_string() });
}

/// Handle SpectateJoin message
pub async fn handle_spectate_join(
    state: &Arc<AppState>,
    player_id: &str,
    game_id: &str,
    tx: &mpsc::UnboundedSender<ServerMessage>,
    actor: &mut ConnectionActor,
) {
    if state.manager.get_user_game(player_id).is_some() {
        let _ = tx.send(ServerMessage::Error {
            message: "Cannot spectate while in an active game".to_string(),
        });
        return;
    }

    let games = state.game_store.games();
    let games_read = games.read().await;
    let Some(game) = games_read.get(game_id).cloned() else {
        let _ = tx.send(ServerMessage::Error { message: "Game not found".to_string() });
        return;
    };
    drop(games_read);

    if let Some(rx) = state.manager.subscribe_game(player_id, game_id) {
        actor.spectator_rx = Some(rx);

        let player1_avatar = state.manager.get_avatar(&game.player1.id);
        let player2_avatar = state.manager.get_avatar(&game.player2.id);
        let _ = tx.send(create_spectate_state(&game, player1_avatar, player2_avatar));

        tracing::info!("Player {} joined as spectator for game {}", player_id, game_id);
    } else {
        let _ = tx.send(ServerMessage::Error {
            message: "Failed to join as spectator".to_string(),
        });
    }
}

/// Handle SpectateLeave message
pub async fn handle_spectate_leave(
    state: &Arc<AppState>,
    player_id: &str,
    tx: &mpsc::UnboundedSender<ServerMessage>,
    actor: &mut ConnectionActor,
) {
    actor.spectator_rx = None;
    state.manager.unsubscribe_game(player_id);
    let _ = tx.send(ServerMessage::SpectateLeft { reason: None });
    tracing::info!("Player {} left spectator mode", player_id);
}
