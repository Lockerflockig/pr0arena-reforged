use async_trait::async_trait;
use tokio::time::{sleep, Duration};
use std::sync::RwLock;

use crate::actions::{card_selection, trait_selection, battle, redraw_cards};
use crate::ai::AiStrategy;
use crate::messages::server::ServerMessage;
use crate::models::game::{Game, GamePhase, PlayerSide};
use crate::modes::traits::{GameContext, GameMode};
use crate::modes::classic::submit_game_result;

/// AI game mode - play against an AI opponent
/// Now with card counting for smarter play
pub struct AiMode {
    /// Stateful AI strategy for card counting
    strategy: RwLock<AiStrategy>,
}

impl AiMode {
    pub fn new() -> Self {
        Self {
            strategy: RwLock::new(AiStrategy::new()),
        }
    }

    /// Reset AI strategy for a new game
    fn reset_strategy(&self) {
        if let Ok(mut strategy) = self.strategy.write() {
            strategy.reset();
        }
    }

    /// Record that the human player played a card (for card counting)
    fn record_human_play(&self, card_id: u16) {
        if let Ok(mut strategy) = self.strategy.write() {
            strategy.record_opponent_play(card_id);
        }
    }

    /// Execute AI's turn (select card and trait)
    fn ai_select_card_and_trait(&self, game: &mut Game) -> Result<(u16, String), String> {
        let ai_hand = &game.player2.hand;

        let (card, trait_name) = if let Ok(strategy) = self.strategy.read() {
            strategy.select_card_and_trait(ai_hand)
        } else {
            AiStrategy::select_card_and_trait_simple(ai_hand)
        }.ok_or("AI has no cards to play")?;

        Ok((card.id, trait_name))
    }

    /// Execute AI's counter-play (select card to counter opponent's trait)
    fn ai_select_counter_card(&self, game: &mut Game) -> Result<u16, String> {
        let trait_name = game.player1.selected_trait.as_ref()
            .ok_or("No trait selected by player")?;

        let player_card = game.player1.selected_card.as_ref()
            .ok_or("No card selected by player")?;

        let player_value = player_card.get_trait_value(trait_name);

        let ai_hand = &game.player2.hand;
        let counter_card = if let Ok(strategy) = self.strategy.read() {
            strategy.select_counter_card(ai_hand, player_value, trait_name)
        } else {
            AiStrategy::select_counter_card_simple(ai_hand, player_value, trait_name)
        }.ok_or("AI has no cards to counter with")?;

        Ok(counter_card.id)
    }

    /// Execute AI's redraw selection
    fn ai_select_cards_to_redraw(&self, game: &Game, max_redraws: usize) -> Vec<u16> {
        if let Ok(strategy) = self.strategy.read() {
            strategy.select_cards_to_redraw(&game.player2.hand, max_redraws)
        } else {
            vec![]
        }
    }
}

#[async_trait]
impl GameMode for AiMode {
    async fn on_game_create(
        &self,
        _game: &Game,
    ) -> Result<Vec<(String, ServerMessage)>, String> {
        // Reset card counting for new game
        self.reset_strategy();
        Ok(vec![])
    }

    async fn on_round_ready(
        &self,
        ctx: &mut GameContext<'_>,
    ) -> Result<Vec<(String, ServerMessage)>, String> {
        let game_id = ctx.game_id.clone();
        let player_id = ctx.player_id.clone();

        // Get current round and check if game ended
        let (current_round, ai_starts) = {
            let games = ctx.games.read().await;
            let game = games.get(&game_id).ok_or("Game not found")?;

            if game.game_ended || game.check_game_end().is_some() {
                tracing::info!("AI Game {} has ended, ignoring player_ready", game_id);
                return Ok(vec![]);
            }

            (game.round_number, game.current_turn == PlayerSide::Player2)
        };

        // For AI games, we only need the human player to be ready
        let ready_list = ctx.ready_players
            .entry(game_id.clone())
            .or_insert_with(|| (current_round, Vec::new()));

        if ready_list.0 != current_round {
            ready_list.0 = current_round;
            ready_list.1.clear();
        }

        if !ready_list.1.contains(&player_id) {
            ready_list.1.push(player_id.clone());
        }

        tracing::info!("Player {} ready in AI game {} (round {})", player_id, game_id, current_round);

        // Clear ready list
        ready_list.1.clear();

        // If AI starts the round, make AI play first
        if ai_starts {
            let mut messages = Vec::new();

            // AI selects card and trait
            let (ai_card_id, ai_trait) = {
                let mut games = ctx.games.write().await;
                let game = games.get_mut(&game_id).ok_or("Game not found")?;

                let (card_id, trait_name) = self.ai_select_card_and_trait(game)?;

                // Execute selection
                game.select_card(PlayerSide::Player2, card_id)?;
                game.select_trait(PlayerSide::Player2, trait_name.clone())?;

                let seq = game.next_sequence();
                let ai_card = game.player2.selected_card.clone();

                // Send AI's play to human player
                messages.push((player_id.clone(), ServerMessage::Batch {
                    sequence: seq,
                    messages: vec![
                        ServerMessage::CardPlayed {
                            player: "opponent".to_string(),
                            card: ai_card,
                            card_index: None,
                            trait_selected: Some(trait_name.clone()),
                        },
                        ServerMessage::PhaseChange {
                            phase: GamePhase::SelectCard,
                        },
                    ],
                }));

                (card_id, trait_name)
            };

            tracing::info!("AI played card {} with trait {} in game {}", ai_card_id, ai_trait, game_id);

            return Ok(messages);
        }

        // Human player starts - just send phase change
        let seq = {
            let mut games = ctx.games.write().await;
            let game = games.get_mut(&game_id).ok_or("Game not found")?;
            game.next_sequence()
        };

        Ok(vec![
            (player_id, ServerMessage::Batch {
                sequence: seq,
                messages: vec![
                    ServerMessage::PhaseChange { phase: GamePhase::SelectCard },
                ],
            }),
        ])
    }

    async fn on_card_select(
        &self,
        ctx: &mut GameContext<'_>,
        card_id: u16,
    ) -> Result<Vec<(String, ServerMessage)>, String> {
        let player_id = ctx.player_id.clone();
        let game_id = ctx.game_id.clone();

        // Record human's card play for card counting
        self.record_human_play(card_id);

        // Execute card selection
        let (result_messages, ai_already_played) = ctx.with_game_mut(|game| {
            let result = card_selection::execute(game, &player_id, card_id)?;
            // Check if AI already played (meaning AI started this round)
            let ai_played = game.player2.selected_card.is_some();
            Ok::<_, String>((result, ai_played))
        }).await??;

        let mut all_messages = result_messages.into_messages().unwrap_or_default();

        // If AI already played (AI started), we need to resolve battle
        if ai_already_played {
            let both_ready = {
                let games = ctx.games.read().await;
                let game = games.get(&game_id).ok_or("Game not found")?;
                game.both_players_ready()
            };

            if both_ready {
                let (battle_messages, game_ended, game_result_data) = ctx.with_game_mut(|game| {
                    let (msgs, _battle_info) = battle::execute(game)?;
                    let result_data = if game.game_ended {
                        Some((
                            game.player1.id.clone(),
                            game.player1.score,
                            game.player1.deck_id,
                            game.player1.name.clone(),
                            game.player1.avatar.clone(),
                            game.player2.id.clone(),
                            game.player2.score,
                            game.player2.deck_id,
                            game.player2.name.clone(),
                            game.player2.avatar.clone(),
                            game.gamemode.clone(),
                            game.rounds_log.clone(),
                        ))
                    } else {
                        None
                    };
                    Ok::<_, String>((msgs, game.game_ended, result_data))
                }).await??;

                all_messages.extend(battle_messages);

                // If game ended, submit result and clean up
                if game_ended {
                    tracing::info!("AI game ended (card_select), game_result_data: {:?}", game_result_data.is_some());

                    let games = ctx.games.clone();
                    let manager = ctx.manager.clone();
                    let api_client = ctx.api_client.clone();
                    let history = ctx.history.clone();
                    let game_id_clone = game_id.clone();
                    let player_id_clone = player_id.clone();

                    tokio::spawn(async move {
                        if let Some((p1_id, p1_score, p1_deck_id, p1_username, p1_avatar, p2_id, p2_score, p2_deck_id, p2_username, p2_avatar, gamemode, rounds_log)) = game_result_data {
                            tracing::info!("Submitting AI game result (card_select): {} vs bot {}", p1_id, p2_id);
                            submit_game_result(
                                &api_client,
                                Some(history),
                                &p1_id,
                                p1_score,
                                p1_deck_id,
                                Some(p1_username),
                                p1_avatar,
                                &p2_id,
                                p2_score,
                                p2_deck_id,
                                Some(p2_username),
                                p2_avatar,
                                &gamemode,
                                Some(p2_id.as_str()),
                                Some(rounds_log),
                            ).await;
                        } else {
                            tracing::error!("AI game ended (card_select) but game_result_data is None!");
                        }

                        sleep(Duration::from_secs(5)).await;
                        manager.set_user_game(&player_id_clone, None);
                        games.write().await.remove(&game_id_clone);
                        tracing::info!("AI Game {} cleaned up", game_id_clone);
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

        // Check if AI already played (meaning AI started this round - human should only select card)
        let ai_already_played = {
            let games = ctx.games.read().await;
            let game = games.get(&game_id).ok_or("Game not found")?;
            game.player2.selected_card.is_some()
        };

        if ai_already_played {
            // AI started this round - human shouldn't be selecting trait
            // Just execute trait selection without AI counter-select (battle handled in on_card_select)
            tracing::warn!("on_trait_select called but AI already played - ignoring AI counter-select");
            let messages = ctx.with_game_mut(|game| {
                trait_selection::execute(game, &player_id, trait_type)
            }).await??;
            return messages.into_messages().ok_or("No messages".to_string());
        }

        // Human started - execute trait selection and AI counter-selects
        let messages = ctx.with_game_mut(|game| {
            trait_selection::execute(game, &player_id, trait_type)
        }).await??;

        let mut all_messages = messages.into_messages().unwrap_or_default();

        // AI needs to counter-select (human started, so AI hasn't selected yet)
        let (ai_counter_messages, both_ready) = {
            let mut games = ctx.games.write().await;
            let game = games.get_mut(&game_id).ok_or("Game not found")?;

            // AI selects counter card
            let ai_card_id = self.ai_select_counter_card(game)?;
            game.select_card(PlayerSide::Player2, ai_card_id)?;

            let seq = game.next_sequence();
            let ai_card = game.player2.selected_card.clone();

            let msgs = vec![
                (player_id.clone(), ServerMessage::Batch {
                    sequence: seq,
                    messages: vec![
                        ServerMessage::CardPlayed {
                            player: "opponent".to_string(),
                            card: ai_card,
                            card_index: None,
                            trait_selected: None,
                        },
                    ],
                }),
            ];

            (msgs, game.both_players_ready())
        };

        all_messages.extend(ai_counter_messages);

        // Resolve battle if both ready
        if both_ready {
            let (battle_messages, game_ended, game_result_data) = ctx.with_game_mut(|game| {
                let (msgs, _battle_info) = battle::execute(game)?;
                let result_data = if game.game_ended {
                    Some((
                        game.player1.id.clone(),
                        game.player1.score,
                        game.player1.deck_id,
                        game.player1.name.clone(),
                        game.player1.avatar.clone(),
                        game.player2.id.clone(),
                        game.player2.score,
                        game.player2.deck_id,
                        game.player2.name.clone(),
                        game.player2.avatar.clone(),
                        game.gamemode.clone(),
                        game.rounds_log.clone(),
                    ))
                } else {
                    None
                };
                Ok::<_, String>((msgs, game.game_ended, result_data))
            }).await??;

            all_messages.extend(battle_messages);

            // If game ended, submit result and clean up
            if game_ended {
                tracing::info!("AI game ended, game_result_data: {:?}", game_result_data.is_some());

                let games = ctx.games.clone();
                let manager = ctx.manager.clone();
                let api_client = ctx.api_client.clone();
                let history = ctx.history.clone();
                let game_id_clone = game_id.clone();
                let player_id_clone = player_id.clone();

                tokio::spawn(async move {
                    // Submit game result to API
                    if let Some((p1_id, p1_score, p1_deck_id, p1_username, p1_avatar, p2_id, p2_score, p2_deck_id, p2_username, p2_avatar, gamemode, rounds_log)) = game_result_data {
                        tracing::info!("Submitting AI game result: {} vs bot {}", p1_id, p2_id);
                        submit_game_result(
                            &api_client,
                            Some(history),
                            &p1_id,
                            p1_score,
                            p1_deck_id,
                            Some(p1_username),
                            p1_avatar,
                            &p2_id,
                            p2_score,
                            p2_deck_id,
                            Some(p2_username),
                            p2_avatar,
                            &gamemode,
                            Some(p2_id.as_str()),
                            Some(rounds_log),
                        ).await;
                    } else {
                        tracing::error!("AI game ended but game_result_data is None!");
                    }

                    sleep(Duration::from_secs(5)).await;
                    manager.set_user_game(&player_id_clone, None);
                    games.write().await.remove(&game_id_clone);
                    tracing::info!("AI Game {} cleaned up", game_id_clone);
                });
            }
        }

        Ok(all_messages)
    }

    async fn on_timer_expire(
        &self,
        _ctx: &mut GameContext<'_>,
    ) -> Result<Vec<(String, ServerMessage)>, String> {
        // No timer in AI mode for now
        Ok(vec![])
    }

    async fn on_redraw_cards(
        &self,
        ctx: &mut GameContext<'_>,
        card_ids: Vec<u16>,
    ) -> Result<Vec<(String, ServerMessage)>, String> {
        let player_id = ctx.player_id.clone();
        let game_id = ctx.game_id.clone();

        // Execute player's redraw
        let redraw_result = ctx.with_game_mut(|game| {
            redraw_cards::execute(game, &player_id, &card_ids)
        }).await??;

        let mut all_messages = redraw_result.into_messages().unwrap_or_default();

        // AI does its redraw (using strategy)
        let ai_phase_complete = ctx.with_game_mut(|game| {
            // AI decides which cards to redraw
            let ai_cards_to_redraw = self.ai_select_cards_to_redraw(game, 2);

            if !ai_cards_to_redraw.is_empty() {
                game.player2.redraw_cards(&ai_cards_to_redraw);
                tracing::info!("AI redrawn {} cards", ai_cards_to_redraw.len());
            }

            // Mark AI redraw as complete
            game.mark_redraw_complete(PlayerSide::Player2);

            // Check if both done (player already marked in redraw_cards::execute)
            game.both_redraws_complete()
        }).await?;

        // If both done, transition to game
        if ai_phase_complete {
            let (seq, current_turn) = {
                let mut games = ctx.games.write().await;
                let game = games.get_mut(&game_id).ok_or("Game not found")?;
                game.finish_redraw_phase();
                (game.next_sequence(), game.current_turn)
            };

            // If AI starts, make AI play
            if current_turn == PlayerSide::Player2 {
                let ai_messages = {
                    let mut games = ctx.games.write().await;
                    let game = games.get_mut(&game_id).ok_or("Game not found")?;

                    let (card_id, trait_name) = self.ai_select_card_and_trait(game)?;
                    game.select_card(PlayerSide::Player2, card_id)?;
                    game.select_trait(PlayerSide::Player2, trait_name.clone())?;

                    let ai_card = game.player2.selected_card.clone();

                    vec![(player_id.clone(), ServerMessage::Batch {
                        sequence: seq,
                        messages: vec![
                            ServerMessage::PhaseChange { phase: GamePhase::SelectCard },
                            ServerMessage::CardPlayed {
                                player: "opponent".to_string(),
                                card: ai_card,
                                card_index: None,
                                trait_selected: Some(trait_name),
                            },
                        ],
                    })]
                };

                all_messages.extend(ai_messages);
            } else {
                // Human starts
                all_messages.push((player_id.clone(), ServerMessage::Batch {
                    sequence: seq,
                    messages: vec![
                        ServerMessage::PhaseChange { phase: GamePhase::SelectCard },
                    ],
                }));
            }
        }

        Ok(all_messages)
    }

    fn name(&self) -> &'static str {
        "ai"
    }
}
