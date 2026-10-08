use crate::messages::server::ServerMessage;
use crate::models::game::{Game, PlayerSide};

/// Generate timer_started messages for both players
pub fn start_timer_for_both(game: &Game, duration: u32) -> Vec<(String, ServerMessage)> {
    let current_player_id = game.get_player(game.current_turn).id.clone();
    let opponent_id = game.get_opponent(game.current_turn).id.clone();

    vec![
        (current_player_id, ServerMessage::TimerStarted {
            duration,
            is_your_turn: true,
        }),
        (opponent_id, ServerMessage::TimerStarted {
            duration,
            is_your_turn: false,
        }),
    ]
}

/// Determine timer duration based on game settings and player's auto_played status
/// Returns 0 if timer is disabled (turn_time_limit = 0)
pub fn get_timer_duration(game: &Game, side: PlayerSide) -> u32 {
    // Timer disabled
    if game.turn_time_limit == 0 {
        return 0;
    }

    let player = game.get_player(side);
    // Reduced timer for players who already auto-played
    if player.auto_played {
        std::cmp::min(10, game.turn_time_limit)
    } else {
        game.turn_time_limit
    }
}

/// Get timer duration for current turn player
pub fn get_current_player_timer_duration(game: &Game) -> u32 {
    get_timer_duration(game, game.current_turn)
}
