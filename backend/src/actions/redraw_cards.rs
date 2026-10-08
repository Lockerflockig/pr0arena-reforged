use crate::messages::server::ServerMessage;
use crate::models::game::{Game, GamePhase, PlayerSide};
use super::ActionResult;

/// Execute redraw for a player
/// Returns the new cards drawn and updates game state
pub fn execute(game: &mut Game, player_id: &str, card_ids: &[u16]) -> Result<ActionResult, String> {
    // Verify game is in redraw phase
    if game.phase != GamePhase::Redrawing {
        return Err("Not in redraw phase".to_string());
    }

    // Determine player side
    let side = if game.player1.id == player_id {
        PlayerSide::Player1
    } else if game.player2.id == player_id {
        PlayerSide::Player2
    } else {
        return Err("Player not in game".to_string());
    };

    // Check if player already completed redraw
    let already_complete = match side {
        PlayerSide::Player1 => game.redraw_complete.0,
        PlayerSide::Player2 => game.redraw_complete.1,
    };
    if already_complete {
        return Ok(ActionResult::NoOp);
    }

    // Get player and perform redraw
    let player = game.get_player_mut(side);
    let new_cards = player.redraw_cards(card_ids);
    let deck_count = player.deck_count();
    let player_id_owned = player.id.clone();

    // Mark redraw as complete for this player
    game.mark_redraw_complete(side);

    // Send redraw_complete to this player
    let messages = vec![(
        player_id_owned,
        ServerMessage::RedrawComplete {
            new_cards,
            your_deck_count: deck_count,
        },
    )];

    Ok(ActionResult::Messages(messages))
}

/// Check if both players are done with redraw and start the game
/// Returns timer_started messages if both are ready
pub fn check_both_complete(game: &mut Game) -> Option<Vec<(String, ServerMessage)>> {
    if !game.both_redraws_complete() {
        return None;
    }

    // Transition to SelectCard phase
    game.finish_redraw_phase();

    // No timer messages here - we'll use the existing round_ready mechanism
    // The game will now be in SelectCard phase, clients should send player_ready
    None
}
