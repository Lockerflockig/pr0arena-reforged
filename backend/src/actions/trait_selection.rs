use crate::actions::ActionResult;
use crate::actions::card_selection::get_player_side;
use crate::messages::server::ServerMessage;
use crate::models::game::{Game, GamePhase};

/// Execute trait selection for a player
/// If both players are ready after this, battle messages will be included
pub fn execute(
    game: &mut Game,
    player_id: &str,
    trait_type: String,
) -> Result<ActionResult, String> {
    // Check if game has ended
    if game.game_ended || game.check_game_end().is_some() {
        return Err("Game has already ended".to_string());
    }

    let side = get_player_side(game, player_id)?;

    // Turn validation: only the current_turn player (trait selector) can select a trait.
    // The counter-selecting player only picks a card, not a trait.
    if side != game.current_turn {
        return Err("Nicht dein Zug".to_string());
    }

    // Idempotent trait selection
    let changed = game.select_trait(side, trait_type.clone())?;
    if !changed {
        tracing::debug!(
            "Trait {} already selected for player {} in game {}",
            trait_type, player_id, game.id
        );
        return Ok(ActionResult::NoOp);
    }

    // Player actively played - reset auto_played flag
    game.get_player_mut(side).auto_played = false;

    tracing::info!("Player {} selected trait {} in game {}", player_id, trait_type, game.id);

    let opponent_id = game.get_opponent(side).id.clone();
    let player1_id = game.player1.id.clone();
    let player2_id = game.player2.id.clone();

    // Check if both players are ready for battle
    if game.both_players_ready() {
        tracing::info!("Both players ready - resolving battle in game {}", game.id);

        // Get the selected cards and traits before battle
        let p1_card = game.player1.selected_card.clone();
        let p2_card = game.player2.selected_card.clone();
        let trait_used = game.player1.selected_trait.clone()
            .or_else(|| game.player2.selected_trait.clone());

        let seq = game.next_sequence();

        // Pre-battle reveal messages
        let messages = vec![
            (player1_id.clone(), ServerMessage::Batch {
                sequence: seq,
                messages: vec![
                    ServerMessage::PhaseChange {
                        phase: GamePhase::CardsPlayed,
                    },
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
            (player2_id.clone(), ServerMessage::Batch {
                sequence: seq,
                messages: vec![
                    ServerMessage::PhaseChange {
                        phase: GamePhase::CardsPlayed,
                    },
                    ServerMessage::CardPlayed {
                        player: "opponent".to_string(),
                        card: p1_card.clone(),
                        card_index: None,
                        trait_selected: trait_used.clone(),
                    },
                    ServerMessage::CardPlayed {
                        player: "player".to_string(),
                        card: p2_card.clone(),
                        card_index: None,
                        trait_selected: trait_used,
                    },
                ],
            }),
        ];

        return Ok(ActionResult::Messages(messages));
    }

    // Not both ready yet - first player selected trait, reveal card to opponent
    let current_player_card = game.get_player(side).selected_card.clone();
    let seq = game.next_sequence();

    let messages = vec![
        (player_id.to_string(), ServerMessage::Batch {
            sequence: seq,
            messages: vec![
                ServerMessage::CardPlayed {
                    player: "player".to_string(),
                    card: current_player_card.clone(),
                    card_index: None,
                    trait_selected: Some(trait_type.clone()),
                },
                ServerMessage::PhaseChange {
                    phase: GamePhase::OpponentSelecting,
                },
            ],
        }),
        (opponent_id, ServerMessage::Batch {
            sequence: seq,
            messages: vec![
                ServerMessage::CardPlayed {
                    player: "opponent".to_string(),
                    card: current_player_card,
                    card_index: None,
                    trait_selected: Some(trait_type),
                },
                ServerMessage::PhaseChange {
                    phase: GamePhase::SelectCard,
                },
            ],
        }),
    ];

    Ok(ActionResult::Messages(messages))
}
