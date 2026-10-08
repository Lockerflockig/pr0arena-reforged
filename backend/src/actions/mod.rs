pub mod card_selection;
pub mod trait_selection;
pub mod battle;
pub mod timer;
pub mod draw_cards;
pub mod game_setup;
pub mod redraw_cards;

use crate::messages::server::ServerMessage;

/// Result of an action execution
#[derive(Debug)]
pub enum ActionResult {
    /// No operation - action was already completed or not applicable
    NoOp,
    /// Action produced messages to send to players
    Messages(Vec<(String, ServerMessage)>),
}

impl ActionResult {
    pub fn into_messages(self) -> Option<Vec<(String, ServerMessage)>> {
        match self {
            ActionResult::NoOp => None,
            ActionResult::Messages(msgs) => Some(msgs),
        }
    }
}
