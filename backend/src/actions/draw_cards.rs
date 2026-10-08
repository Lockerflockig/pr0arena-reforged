use crate::messages::server::ServerMessage;
use crate::models::game::Game;

/// Draw cards for both players and generate messages
pub fn execute(game: &mut Game) -> Vec<(String, ServerMessage)> {
    let (card1, card2) = game.draw_cards();

    let player1_id = game.player1.id.clone();
    let player2_id = game.player2.id.clone();

    let mut messages = vec![];

    if let Some(c1) = card1 {
        messages.push((player1_id, ServerMessage::DrawCard {
            card: c1,
            your_deck_count: game.player1.deck_count(),
            opponent_card_count: game.player2.hand_count(),
            opponent_deck_count: game.player2.deck_count(),
        }));
    }

    if let Some(c2) = card2 {
        messages.push((player2_id, ServerMessage::DrawCard {
            card: c2,
            your_deck_count: game.player2.deck_count(),
            opponent_card_count: game.player1.hand_count(),
            opponent_deck_count: game.player1.deck_count(),
        }));
    }

    messages
}
