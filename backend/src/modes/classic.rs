use std::sync::Arc;
use async_trait::async_trait;
use tokio::sync::RwLock;
use tokio::time::{sleep, Duration};

use crate::actions::{card_selection, trait_selection, battle, redraw_cards};
use crate::api::{Pr0GameApiClient, GameResult};
use crate::messages::server::ServerMessage;
use crate::models::game::{Game, GamePhase};
use crate::modes::traits::{GameContext, GameMode};

/// Classic game mode - standard pr0game arena rules
pub struct ClassicMode;

impl ClassicMode {
    pub fn new() -> Self {
        Self
    }
}

#[async_trait]
impl GameMode for ClassicMode {
    async fn on_game_create(
        &self,
        _game: &Game,
    ) -> Result<Vec<(String, ServerMessage)>, String> {
        // Game start messages are already created in game_setup action
        Ok(vec![])
    }

    async fn on_round_ready(
        &self,
        ctx: &mut GameContext<'_>,
    ) -> Result<Vec<(String, ServerMessage)>, String> {
        let game_id = ctx.game_id.clone();
        let player_id = ctx.player_id.clone();

        // Get current round number
        let current_round = {
            let games = ctx.games.read().await;
            let game = games.get(&game_id).ok_or("Game not found")?;

            if game.game_ended || game.check_game_end().is_some() {
                tracing::info!("Game {} has ended, ignoring player_ready from {}", game_id, player_id);
                return Ok(vec![]);
            }

            game.round_number
        };

        // Update ready state
        let (stored_round, ready_list) = ctx.ready_players
            .entry(game_id.clone())
            .or_insert_with(|| (current_round, Vec::new()));

        if *stored_round != current_round {
            tracing::info!("Round changed from {} to {} in game {}, resetting ready list",
                *stored_round, current_round, game_id);
            *stored_round = current_round;
            ready_list.clear();
        }

        if !ready_list.contains(&player_id) {
            ready_list.push(player_id.clone());
        }

        tracing::info!("Player {} ready in game {} (round {}). Ready: {}/2",
            player_id, game_id, current_round, ready_list.len());

        // If not both ready, wait
        if ready_list.len() < 2 {
            return Ok(vec![]);
        }

        // Both ready - clear list
        ready_list.clear();

        tracing::info!("Both players ready in game {} (round {})", game_id, current_round);

        // No timer - players can take as long as they need
        Ok(vec![])
    }

    async fn on_card_select(
        &self,
        ctx: &mut GameContext<'_>,
        card_id: u16,
    ) -> Result<Vec<(String, ServerMessage)>, String> {
        let player_id = ctx.player_id.clone();
        let game_id = ctx.game_id.clone();

        // Execute card selection and check if both players are ready for battle
        let (messages, both_ready) = ctx.with_game_mut(|game| {
            let result = card_selection::execute(game, &player_id, card_id)?;
            let both_ready = game.both_players_ready();
            Ok::<_, String>((result, both_ready))
        }).await??;

        let mut all_messages = messages.into_messages().unwrap_or_default();

        // If both players are ready (counter-select completed), resolve battle
        if both_ready {
            // Generate pre-battle reveal messages
            let reveal_messages = ctx.with_game_mut(|game| {
                let p1_card = game.player1.selected_card.clone();
                let p2_card = game.player2.selected_card.clone();
                let trait_used = game.player1.selected_trait.clone()
                    .or_else(|| game.player2.selected_trait.clone());
                let player1_id = game.player1.id.clone();
                let player2_id = game.player2.id.clone();
                let seq = game.next_sequence();

                Ok::<_, String>(vec![
                    (player1_id, ServerMessage::Batch {
                        sequence: seq,
                        messages: vec![
                            ServerMessage::PhaseChange { phase: GamePhase::CardsPlayed },
                            ServerMessage::CardPlayed {
                                player: "player".to_string(),
                                card: p1_card.clone(),
                                card_index: None,
                                trait_selected: trait_used.clone(),
                            },
                            ServerMessage::CardPlayed {
                                player: "opponent".to_string(),
                                card: p2_card.clone(),
                                card_index: None,
                                trait_selected: trait_used.clone(),
                            },
                        ],
                    }),
                    (player2_id, ServerMessage::Batch {
                        sequence: seq,
                        messages: vec![
                            ServerMessage::PhaseChange { phase: GamePhase::CardsPlayed },
                            ServerMessage::CardPlayed {
                                player: "opponent".to_string(),
                                card: p1_card,
                                card_index: None,
                                trait_selected: trait_used.clone(),
                            },
                            ServerMessage::CardPlayed {
                                player: "player".to_string(),
                                card: p2_card,
                                card_index: None,
                                trait_selected: trait_used,
                            },
                        ],
                    }),
                ])
            }).await??;
            all_messages.extend(reveal_messages);

            // Execute battle (same logic as on_trait_select)
            let (battle_messages, game_ended, player1_id, player2_id, game_result_data, battle_info) = ctx.with_game_mut(|game| {
                let (msgs, info) = battle::execute(game)?;
                let ended = game.game_ended;
                let p1 = game.player1.id.clone();
                let p2 = game.player2.id.clone();

                let result_data = if ended {
                    Some((
                        game.player1.score,
                        game.player2.score,
                        game.player1.deck_id,
                        game.player2.deck_id,
                        game.gamemode.clone(),
                        game.rounds_log.clone(),
                    ))
                } else {
                    None
                };

                Ok::<_, String>((msgs, ended, p1, p2, result_data, info))
            }).await??;
            all_messages.extend(battle_messages);

            ctx.manager.broadcast_battle_result(&ctx.game_id, &battle_info);

            if game_ended {
                let games = ctx.games.clone();
                let manager = ctx.manager.clone();
                let api_client = ctx.api_client.clone();
                let history = ctx.history.clone();

                if let Some((p1_score, p2_score, p1_deck_id, p2_deck_id, gamemode, rounds_log)) = game_result_data {
                    let p1_id = player1_id.clone();
                    let p2_id = player2_id.clone();

                    let p1_username = ctx.manager.get_username(&p1_id);
                    let p1_avatar = ctx.manager.get_avatar(&p1_id);
                    let p2_username = ctx.manager.get_username(&p2_id);
                    let p2_avatar = ctx.manager.get_avatar(&p2_id);

                    tokio::spawn(async move {
                        submit_game_result(
                            &api_client,
                            Some(history),
                            &p1_id,
                            p1_score,
                            p1_deck_id,
                            p1_username,
                            p1_avatar,
                            &p2_id,
                            p2_score,
                            p2_deck_id,
                            p2_username,
                            p2_avatar,
                            &gamemode,
                            None,
                            Some(rounds_log),
                        ).await;

                        sleep(Duration::from_secs(5)).await;

                        manager.set_user_game(&p1_id, None);
                        manager.set_user_game(&p2_id, None);

                        games.write().await.remove(&game_id);
                        tracing::info!("Game {} cleaned up", game_id);
                    });
                }
            }
        }

        Ok(all_messages)
    }

    async fn on_trait_select(
        &self,
        ctx: &mut GameContext<'_>,
        trait_type: String,
    ) -> Result<Vec<(String, ServerMessage)>, String> {
        let player_id = ctx.player_id.clone();
        let game_id = ctx.game_id.clone();

        // First, execute trait selection and check if battle ready
        let (messages, both_ready) = ctx.with_game_mut(|game| {
            let result = trait_selection::execute(game, &player_id, trait_type)?;
            let both_ready = game.both_players_ready();
            Ok::<_, String>((result, both_ready))
        }).await??;

        let mut all_messages = messages.into_messages().unwrap_or_default();

        // If both ready, resolve battle
        if both_ready {
            let (battle_messages, game_ended, player1_id, player2_id, game_result_data, battle_info) = ctx.with_game_mut(|game| {
                let (msgs, info) = battle::execute(game)?;
                let ended = game.game_ended;
                let p1 = game.player1.id.clone();
                let p2 = game.player2.id.clone();

                // Collect game result data if game ended
                let result_data = if ended {
                    Some((
                        game.player1.score,
                        game.player2.score,
                        game.player1.deck_id,
                        game.player2.deck_id,
                        game.gamemode.clone(),
                        game.rounds_log.clone(),
                    ))
                } else {
                    None
                };

                Ok::<_, String>((msgs, ended, p1, p2, result_data, info))
            }).await??;
            all_messages.extend(battle_messages);

            // Store battle info for spectator notification
            ctx.manager.broadcast_battle_result(&ctx.game_id, &battle_info);

            // If game ended, submit result and schedule cleanup
            if game_ended {
                let games = ctx.games.clone();
                let manager = ctx.manager.clone();
                let api_client = ctx.api_client.clone();
                let history = ctx.history.clone();

                if let Some((p1_score, p2_score, p1_deck_id, p2_deck_id, gamemode, rounds_log)) = game_result_data {
                    let p1_id = player1_id.clone();
                    let p2_id = player2_id.clone();

                    // Get usernames and avatars before async move
                    let p1_username = ctx.manager.get_username(&p1_id);
                    let p1_avatar = ctx.manager.get_avatar(&p1_id);
                    let p2_username = ctx.manager.get_username(&p2_id);
                    let p2_avatar = ctx.manager.get_avatar(&p2_id);

                    tokio::spawn(async move {
                        // Submit game result to API (no bot_id for PvP)
                        submit_game_result(
                            &api_client,
                            Some(history),
                            &p1_id,
                            p1_score,
                            p1_deck_id,
                            p1_username,
                            p1_avatar,
                            &p2_id,
                            p2_score,
                            p2_deck_id,
                            p2_username,
                            p2_avatar,
                            &gamemode,
                            None,
                            Some(rounds_log),
                        ).await;

                        // Wait a bit for messages to be delivered
                        sleep(Duration::from_secs(5)).await;

                        // Clear player_games associations
                        manager.set_user_game(&p1_id, None);
                        manager.set_user_game(&p2_id, None);

                        // Remove game from store
                        games.write().await.remove(&game_id);
                        tracing::info!("Game {} cleaned up, players {} and {} can match again",
                            game_id, p1_id, p2_id);
                    });
                }
            }
        }

        Ok(all_messages)
    }

    async fn on_timer_expire(
        &self,
        _ctx: &mut GameContext<'_>,
    ) -> Result<Vec<(String, ServerMessage)>, String> {
        // Timer functionality removed - players can take as long as they need
        Ok(vec![])
    }

    async fn on_redraw_cards(
        &self,
        ctx: &mut GameContext<'_>,
        card_ids: Vec<u16>,
    ) -> Result<Vec<(String, ServerMessage)>, String> {
        let player_id = ctx.player_id.clone();
        let game_id = ctx.game_id.clone();

        // Execute redraw and check if both players are done
        let (redraw_result, both_complete) = ctx.with_game_mut(|game| {
            let result = redraw_cards::execute(game, &player_id, &card_ids)?;

            // Check if phase transition is needed
            let both_done = game.both_redraws_complete();

            if both_done {
                // Transition to SelectCard phase
                game.finish_redraw_phase();
            }

            Ok::<_, String>((result, both_done))
        }).await??;

        let mut all_messages = redraw_result.into_messages().unwrap_or_default();

        // If both players completed redraw, send phase change
        if both_complete {
            // Get current turn info
            let (current_player_id, opponent_id) = {
                let games = ctx.games.read().await;
                let game = games.get(&game_id).ok_or("Game not found")?;
                let current = game.get_player(game.current_turn);
                let opponent = game.get_opponent(game.current_turn);
                (current.id.clone(), opponent.id.clone())
            };

            tracing::info!("Both players completed redraw in game {}", game_id);

            // Send SelectCard to starting player, OpponentSelecting to the other
            all_messages.extend(vec![
                (current_player_id, ServerMessage::PhaseChange { phase: GamePhase::SelectCard }),
                (opponent_id, ServerMessage::PhaseChange { phase: GamePhase::OpponentSelecting }),
            ]);
        }

        Ok(all_messages)
    }

    fn name(&self) -> &'static str {
        "classic"
    }
}

/// Submit game result to API and add to history
pub async fn submit_game_result(
    api_client: &Arc<Pr0GameApiClient>,
    history: Option<Arc<RwLock<Vec<GameResult>>>>,
    player1_id: &str,
    player1_score: u32,
    player1_deck_id: i32,
    player1_username: Option<String>,
    player1_avatar: Option<String>,
    player2_id: &str,
    player2_score: u32,
    player2_deck_id: i32,
    player2_username: Option<String>,
    player2_avatar: Option<String>,
    gamemode: &str,
    human_id: Option<&str>,
    rounds_log: Option<Vec<crate::models::game::RoundLog>>,
) {
    // Handle draw case - when scores are equal, don't submit a win/loss result
    // Both players already received victory messages
    if player1_score == player2_score {
        tracing::info!(
            "Game ended in draw ({} vs {}), not submitting win/loss result",
            player1_id, player2_id
        );
        return;
    }

    // Determine winner and loser (with username and avatar)
    let (winner_id, winner_score, winner_deck_id, winner_username, winner_avatar,
         loser_id, loser_score, loser_deck_id, loser_username, loser_avatar) =
        if player1_score > player2_score {
            (player1_id, player1_score, player1_deck_id, player1_username, player1_avatar,
             player2_id, player2_score, player2_deck_id, player2_username, player2_avatar)
        } else {
            (player2_id, player2_score, player2_deck_id, player2_username, player2_avatar,
             player1_id, player1_score, player1_deck_id, player1_username, player1_avatar)
        };

    // Parse player IDs to i64
    let winner_id_parsed = match winner_id.parse::<i64>() {
        Ok(id) => id,
        Err(e) => {
            tracing::error!("Failed to parse winner_id '{}': {}", winner_id, e);
            return;
        }
    };
    let loser_id_parsed = match loser_id.parse::<i64>() {
        Ok(id) => id,
        Err(e) => {
            tracing::error!("Failed to parse loser_id '{}': {}", loser_id, e);
            return;
        }
    };

    // Parse bot_id if present
    let bot_id_parsed = human_id.and_then(|id| id.parse::<i64>().ok());

    // pvp_flag: 0 for AI games, 1 for PvP games
    let pvp_flag = if gamemode == "ai" { 0 } else { 1 };

    let result = GameResult {
        id: None,
        winner_id: winner_id_parsed,
        winner_username,
        winner_avatar,
        loser_id: loser_id_parsed,
        loser_username,
        loser_avatar,
        winner_points: winner_score,
        loser_points: loser_score,
        fought_at: None,
        winner_deck_id,
        loser_deck_id,
        gamemode: gamemode.to_string(),
        pvp_flag,
        human_id: bot_id_parsed,
        data: rounds_log,
    };


    if let Err(e) = api_client.submit_game_result(&result).await {
        tracing::error!("Failed to submit game result: {}", e);
    }

    // Add to local history
    if let Some(history) = history {
        history.write().await.push(result);
    }
}
