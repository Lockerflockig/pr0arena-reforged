use crate::actions::ActionResult;
use crate::messages::server::ServerMessage;
use crate::models::game::{Game, PlayerSide};

/// Execute card selection for a player
/// Returns messages to send to both players, or NoOp if already selected
pub fn execute(
    game: &mut Game,
    player_id: &str,
    card_id: u16,
) -> Result<ActionResult, String> {
    // Check if game has ended
    if game.game_ended || game.check_game_end().is_some() {
        return Err("Game has already ended".to_string());
    }

    let side = get_player_side(game, player_id)?;

    // Turn validation: the current_turn player must play first (card + trait).
    // The opponent can only select a card after the current_turn player has
    // selected both their card and trait (counter-select).
    let is_current_turn = side == game.current_turn;
    if !is_current_turn {
        let trait_selector = game.get_player(game.current_turn);
        let trait_selector_ready = trait_selector.selected_card.is_some()
            && trait_selector.selected_trait.is_some();
        if !trait_selector_ready {
            return Err("Nicht dein Zug".to_string());
        }
    }

    // Idempotent card selection
    let changed = game.select_card(side, card_id)?;
    if !changed {
        tracing::debug!(
            "Card {} already selected for player {} in game {}",
            card_id, player_id, game.id
        );
        return Ok(ActionResult::NoOp);
    }

    // Player actively played - reset auto_played flag
    game.get_player_mut(side).auto_played = false;

    tracing::info!("Player {} selected card {} in game {}", player_id, card_id, game.id);

    let opponent_id = game.get_opponent(side).id.clone();
    let seq = game.next_sequence();

    // Send confirmation to both players as atomic batches
    let messages = vec![
        (player_id.to_string(), ServerMessage::Batch {
            sequence: seq,
            messages: vec![ServerMessage::CardPlayed {
                player: "player".to_string(),
                card: None,
                card_index: None,
                trait_selected: None,
            }],
        }),
        (opponent_id, ServerMessage::Batch {
            sequence: seq,
            messages: vec![ServerMessage::CardPlayed {
                player: "opponent".to_string(),
                card: None,
                card_index: None,
                trait_selected: None,
            }],
        }),
    ];

    Ok(ActionResult::Messages(messages))
}

/// Helper to determine which player side
pub fn get_player_side(game: &Game, player_id: &str) -> Result<PlayerSide, String> {
    if game.player1.id == player_id {
        Ok(PlayerSide::Player1)
    } else if game.player2.id == player_id {
        Ok(PlayerSide::Player2)
    } else {
        Err("Player not in this game".to_string())
    }
}
