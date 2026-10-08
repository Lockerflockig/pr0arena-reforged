use std::sync::Arc;
use tokio::sync::mpsc;

use crate::{
    actions::battle::{self, BattleInfo},
    handlers::helpers::get_game_mode_for_game,
    handlers::spectator::{handle_game_end_for_spectators, send_spectator_battle_result, send_spectator_game_update, send_spectator_special_used},
    messages::server::ServerMessage,
    models::card::Card,
    models::game::PlayerSide,
    modes::chaos::{use_chaos_counter, use_mind_swap, use_sabotage},
    modes::traits::GameContext,
    AppState,
};

/// Send error message to client
fn send_error(tx: &mpsc::UnboundedSender<ServerMessage>, message: &str) {
    let _ = tx.send(ServerMessage::Error { message: message.to_string() });
}

/// Dispatch messages to target users
fn dispatch_messages(state: &Arc<AppState>, messages: Vec<(String, ServerMessage)>) {
    for (target_id, msg) in messages {
        state.manager.send_to_user(&target_id, msg);
    }
}

/// Update spectators and handle game end if needed
async fn update_spectators(state: &Arc<AppState>, game_id: &str) {
    let game_ended = send_spectator_game_update(state, game_id).await;
    if game_ended {
        handle_game_end_for_spectators(state, game_id).await;
    }
}

/// Handle SelectCard message
pub async fn handle_select_card(
    state: &Arc<AppState>,
    player_id: &str,
    card_id: u16,
    tx: &mpsc::UnboundedSender<ServerMessage>,
) {
    let Some(game_id) = state.manager.get_user_game(player_id) else {
        send_error(tx, "Not in a game");
        return;
    };

    let Some(game_mode) = get_game_mode_for_game(state, &game_id).await else {
        send_error(tx, "Game not found");
        return;
    };

    let mut ready_players = state.ready_players.write().await;
    let mut ctx = GameContext {
        game_id: game_id.clone(),
        player_id: player_id.to_string(),
        games: state.game_store.games(),
        manager: state.manager.clone(),
        ready_players: &mut ready_players,
        api_client: state.api_client.clone(),
        history: state.history.clone(),
    };

    match game_mode.on_card_select(&mut ctx, card_id).await {
        Ok(messages) => {
            dispatch_messages(state, messages);
            update_spectators(state, &game_id).await;
        }
        Err(e) => send_error(tx, &format!("Failed to select card: {}", e)),
    }
}

/// Handle SelectTrait message
pub async fn handle_select_trait(
    state: &Arc<AppState>,
    player_id: &str,
    trait_type: String,
    tx: &mpsc::UnboundedSender<ServerMessage>,
) {
    let Some(game_id) = state.manager.get_user_game(player_id) else {
        send_error(tx, "Not in a game");
        return;
    };

    let Some(game_mode) = get_game_mode_for_game(state, &game_id).await else {
        send_error(tx, "Game not found");
        return;
    };

    let mut ready_players = state.ready_players.write().await;
    let mut ctx = GameContext {
        game_id: game_id.clone(),
        player_id: player_id.to_string(),
        games: state.game_store.games(),
        manager: state.manager.clone(),
        ready_players: &mut ready_players,
        api_client: state.api_client.clone(),
        history: state.history.clone(),
    };

    match game_mode.on_trait_select(&mut ctx, trait_type).await {
        Ok(messages) => {
            dispatch_messages(state, messages);
            update_spectators(state, &game_id).await;
        }
        Err(e) => send_error(tx, &format!("Failed to select trait: {}", e)),
    }
}

/// Handle RoundReady message
pub async fn handle_round_ready(state: &Arc<AppState>, player_id: &str) {
    let Some(game_id) = state.manager.get_user_game(player_id) else { return };
    let Some(game_mode) = get_game_mode_for_game(state, &game_id).await else { return };

    let mut ready_players = state.ready_players.write().await;
    let mut ctx = GameContext {
        game_id: game_id.clone(),
        player_id: player_id.to_string(),
        games: state.game_store.games(),
        manager: state.manager.clone(),
        ready_players: &mut ready_players,
        api_client: state.api_client.clone(),
        history: state.history.clone(),
    };

    match game_mode.on_round_ready(&mut ctx).await {
        Ok(messages) => dispatch_messages(state, messages),
        Err(e) => tracing::error!("Failed to handle round ready: {}", e),
    }
}

/// Handle RedrawCards message
pub async fn handle_redraw_cards(
    state: &Arc<AppState>,
    player_id: &str,
    card_ids: Vec<u16>,
    tx: &mpsc::UnboundedSender<ServerMessage>,
) {
    let Some(game_id) = state.manager.get_user_game(player_id) else {
        send_error(tx, "Not in a game");
        return;
    };

    let Some(game_mode) = get_game_mode_for_game(state, &game_id).await else {
        send_error(tx, "Game not found");
        return;
    };

    let mut ready_players = state.ready_players.write().await;
    let mut ctx = GameContext {
        game_id: game_id.clone(),
        player_id: player_id.to_string(),
        games: state.game_store.games(),
        manager: state.manager.clone(),
        ready_players: &mut ready_players,
        api_client: state.api_client.clone(),
        history: state.history.clone(),
    };

    match game_mode.on_redraw_cards(&mut ctx, card_ids).await {
        Ok(messages) => {
            dispatch_messages(state, messages);
            send_spectator_game_update(state, &game_id).await;
        }
        Err(e) => send_error(tx, &format!("Failed to redraw cards: {}", e)),
    }
}

/// Handle UseSpecial message (chaos mode specials)
pub async fn handle_use_special(
    state: &Arc<AppState>,
    player_id: &str,
    special: String,
    card_id: Option<u16>,
    tx: &mpsc::UnboundedSender<ServerMessage>,
) {
    let Some(game_id) = state.manager.get_user_game(player_id) else {
        send_error(tx, "Not in a game");
        return;
    };

    // Get game and determine player side
    let games_arc = state.game_store.games();
    let mut games = games_arc.write().await;
    let Some(game) = games.get_mut(&game_id) else {
        send_error(tx, "Game not found");
        return;
    };

    // Check if chaos mode
    if !game.is_chaos_mode() {
        send_error(tx, "Specials are only available in chaos mode");
        return;
    }

    // Determine player side
    let player_side = if game.player1.id == player_id {
        PlayerSide::Player1
    } else if game.player2.id == player_id {
        PlayerSide::Player2
    } else {
        send_error(tx, "Player not in this game");
        return;
    };

    // Info for spectator notification
    struct SpecialInfo {
        card: Option<Card>,
        bonus: Option<u32>,
        destroyed_card: Option<Card>,
    }

    // Execute the special
    let result: Result<(Vec<(String, ServerMessage)>, bool, SpecialInfo), String> = match special.as_str() {
        "chaos_counter" => {
            let Some(card_id) = card_id else {
                send_error(tx, "Chaos Counter requires a card_id");
                return;
            };
            match use_chaos_counter(game, player_side, card_id) {
                Ok((card, _value, messages)) => Ok((messages, true, SpecialInfo {
                    card: Some(card),
                    bonus: Some(game.chaos_counter_bonus),
                    destroyed_card: None,
                })),
                Err(e) => Err(e),
            }
        }
        "sabotage" => {
            // Get destroyed card from messages (sent to opponent)
            match use_sabotage(game, player_side) {
                Ok(messages) => {
                    // Find destroyed card from opponent's message
                    let destroyed = messages.iter()
                        .find_map(|(_, msg)| {
                            if let ServerMessage::SpecialUsed { destroyed_card, .. } = msg {
                                destroyed_card.clone()
                            } else {
                                None
                            }
                        });
                    Ok((messages, false, SpecialInfo {
                        card: None,
                        bonus: None,
                        destroyed_card: destroyed,
                    }))
                }
                Err(e) => Err(e),
            }
        }
        "mind_swap" => {
            let Some(card_id) = card_id else {
                send_error(tx, "Mind Swap requires a card_id");
                return;
            };
            match use_mind_swap(game, player_side, card_id) {
                Ok(messages) => {
                    // Find new card from player's message
                    let swapped = messages.iter()
                        .find_map(|(_, msg)| {
                            if let ServerMessage::SpecialUsed { new_card, .. } = msg {
                                new_card.clone()
                            } else {
                                None
                            }
                        });
                    Ok((messages, false, SpecialInfo {
                        card: swapped,
                        bonus: None,
                        destroyed_card: None,
                    }))
                }
                Err(e) => Err(e),
            }
        }
        _ => {
            send_error(tx, &format!("Unknown special: {}", special));
            return;
        }
    };

    match result {
        Ok((mut messages, may_trigger_battle, special_info)) => {
            // Check if battle should be triggered (for chaos_counter)
            let mut battle_info: Option<BattleInfo> = None;
            if may_trigger_battle && game.both_players_ready() {
                match battle::execute(game) {
                    Ok((battle_messages, info)) => {
                        messages.extend(battle_messages);
                        battle_info = Some(info);
                    }
                    Err(e) => {
                        tracing::error!("Failed to execute battle after chaos_counter: {}", e);
                    }
                }
            }

            let game_ended = game.game_ended;

            // Release the lock before dispatching
            drop(games);

            dispatch_messages(state, messages);

            // Notify spectators about the special usage
            send_spectator_special_used(
                state,
                &game_id,
                &special,
                player_side,
                special_info.card,
                special_info.bonus,
                special_info.destroyed_card,
            );

            // Notify spectators about battle result if battle occurred
            if let Some(info) = battle_info {
                send_spectator_battle_result(
                    state,
                    &game_id,
                    &info.winner,
                    &info.trait_used,
                    info.player1_value,
                    info.player2_value,
                    info.player1_score,
                    info.player2_score,
                );
            }

            update_spectators(state, &game_id).await;
            tracing::info!("Player {} used special '{}' in game {}", player_id, special, game_id);

            if game_ended {
                handle_game_end_for_spectators(state, &game_id).await;
            }
        }
        Err(e) => {
            drop(games);
            send_error(tx, &e);
        }
    }
}
