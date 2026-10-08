use crate::messages::server::ServerMessage;
use crate::models::game::{Game, GameEndResult, PlayerSide};

/// Battle result info for spectator notifications
#[derive(Debug, Clone)]
pub struct BattleInfo {
    pub winner: String,
    pub trait_used: String,
    pub player1_value: u32,
    pub player2_value: u32,
    pub player1_score: u32,
    pub player2_score: u32,
}

/// Resolve battle and generate result messages
/// Returns messages for both players and battle info for spectators
pub fn execute(game: &mut Game) -> Result<(Vec<(String, ServerMessage)>, BattleInfo), String> {
    let battle_result = game.resolve_battle()
        .ok_or("Failed to resolve battle")?;

    let player1_id = game.player1.id.clone();
    let player2_id = game.player2.id.clone();

    // Determine winner for spectators (player1/player2/draw perspective)
    let spectator_winner = if battle_result.player1_value == battle_result.player2_value {
        "draw"
    } else if battle_result.winner == PlayerSide::Player1 {
        "player1"
    } else {
        "player2"
    };

    // Determine winner strings for each player's perspective
    let winner_p1 = determine_winner_string(
        battle_result.player1_value,
        battle_result.player2_value,
        battle_result.winner,
        PlayerSide::Player1,
    );

    let winner_p2 = determine_winner_string(
        battle_result.player1_value,
        battle_result.player2_value,
        battle_result.winner,
        PlayerSide::Player2,
    );

    let seq = game.next_sequence();

    // Create battle info for spectators
    let battle_info = BattleInfo {
        winner: spectator_winner.to_string(),
        trait_used: battle_result.trait_used.clone(),
        player1_value: battle_result.player1_value,
        player2_value: battle_result.player2_value,
        player1_score: game.player1.score,
        player2_score: game.player2.score,
    };

    // Check if game is over
    let game_ended = game.check_game_end();

    if let Some(end_result) = game_ended {
        // Mark game as ended
        game.mark_game_ended();
        tracing::info!("Game {} ended - result: {:?}", game.id, end_result);

        // Determine winner strings for each player
        let (end_winner_p1, end_winner_p2) = match end_result {
            GameEndResult::Winner(PlayerSide::Player1) => ("player", "opponent"),
            GameEndResult::Winner(PlayerSide::Player2) => ("opponent", "player"),
            GameEndResult::Draw => ("draw", "draw"), // Both get "draw" on tie
        };

        return Ok((vec![
            (player1_id, ServerMessage::Batch {
                sequence: seq,
                messages: vec![
                    ServerMessage::BattleResult {
                        winner: winner_p1.to_string(),
                        player_card: battle_result.player1_card.clone(),
                        opponent_card: battle_result.player2_card.clone(),
                        trait_used: battle_result.trait_used.clone(),
                        player_value: battle_result.player1_value,
                        opponent_value: battle_result.player2_value,
                        player_score: game.player1.score,
                        opponent_score: game.player2.score,
                        next_turn: None,
                    },
                    ServerMessage::GameEnd {
                        winner: end_winner_p1.to_string(),
                        player_score: game.player1.score,
                        opponent_score: game.player2.score,
                    },
                ],
            }),
            (player2_id, ServerMessage::Batch {
                sequence: seq,
                messages: vec![
                    ServerMessage::BattleResult {
                        winner: winner_p2.to_string(),
                        player_card: battle_result.player2_card.clone(),
                        opponent_card: battle_result.player1_card.clone(),
                        trait_used: battle_result.trait_used.clone(),
                        player_value: battle_result.player2_value,
                        opponent_value: battle_result.player1_value,
                        player_score: game.player2.score,
                        opponent_score: game.player1.score,
                        next_turn: None,
                    },
                    ServerMessage::GameEnd {
                        winner: end_winner_p2.to_string(),
                        player_score: game.player2.score,
                        opponent_score: game.player1.score,
                    },
                ],
            }),
        ], battle_info));
    }

    // Game continues - draw cards and switch turn
    tracing::debug!(
        "Before draw_cards: player1 deck={} hand={}, player2 deck={} hand={}",
        game.player1.deck_count(), game.player1.hand_count(),
        game.player2.deck_count(), game.player2.hand_count()
    );
    let (card1, card2) = game.draw_cards();
    tracing::debug!(
        "After draw_cards: card1={:?}, card2={:?}",
        card1.as_ref().map(|c| c.id),
        card2.as_ref().map(|c| c.id)
    );
    game.switch_turn();

    let next_turn_p1 = if game.current_turn == PlayerSide::Player1 { "player" } else { "opponent" };
    let next_turn_p2 = if game.current_turn == PlayerSide::Player2 { "player" } else { "opponent" };

    let mut p1_batch_msgs = vec![ServerMessage::BattleResult {
        winner: winner_p1.to_string(),
        player_card: battle_result.player1_card.clone(),
        opponent_card: battle_result.player2_card.clone(),
        trait_used: battle_result.trait_used.clone(),
        player_value: battle_result.player1_value,
        opponent_value: battle_result.player2_value,
        player_score: game.player1.score,
        opponent_score: game.player2.score,
        next_turn: Some(next_turn_p1.to_string()),
    }];

    let mut p2_batch_msgs = vec![ServerMessage::BattleResult {
        winner: winner_p2.to_string(),
        player_card: battle_result.player2_card.clone(),
        opponent_card: battle_result.player1_card.clone(),
        trait_used: battle_result.trait_used.clone(),
        player_value: battle_result.player2_value,
        opponent_value: battle_result.player1_value,
        player_score: game.player2.score,
        opponent_score: game.player1.score,
        next_turn: Some(next_turn_p2.to_string()),
    }];

    if let Some(c1) = card1 {
        tracing::debug!("Adding DrawCard for player1: card_id={}", c1.id);
        p1_batch_msgs.push(ServerMessage::DrawCard {
            card: c1,
            your_deck_count: game.player1.deck_count(),
            opponent_card_count: game.player2.hand_count(),
            opponent_deck_count: game.player2.deck_count(),
        });
    } else {
        tracing::warn!("No card drawn for player1 - deck empty?");
    }

    if let Some(c2) = card2 {
        tracing::debug!("Adding DrawCard for player2: card_id={}", c2.id);
        p2_batch_msgs.push(ServerMessage::DrawCard {
            card: c2,
            your_deck_count: game.player2.deck_count(),
            opponent_card_count: game.player1.hand_count(),
            opponent_deck_count: game.player1.deck_count(),
        });
    } else {
        tracing::warn!("No card drawn for player2 - deck empty?");
    }

    Ok((vec![
        (player1_id, ServerMessage::Batch {
            sequence: seq,
            messages: p1_batch_msgs,
        }),
        (player2_id, ServerMessage::Batch {
            sequence: seq,
            messages: p2_batch_msgs,
        }),
    ], battle_info))
}

fn determine_winner_string(p1_value: u32, p2_value: u32, winner: PlayerSide, perspective: PlayerSide) -> &'static str {
    if p1_value == p2_value {
        "draw"
    } else if winner == perspective {
        "player"
    } else {
        "opponent"
    }
}
