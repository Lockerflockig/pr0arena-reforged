use async_trait::async_trait;
use rand::Rng;

use crate::messages::server::ServerMessage;
use crate::models::card::Card;
use crate::models::game::{Game, PlayerSide};
use crate::modes::classic::ClassicMode;
use crate::modes::traits::{GameContext, GameMode};

/// Chaos game mode - classic rules with special abilities
pub struct ChaosMode {
    /// Base classic mode for standard behavior
    classic: ClassicMode,
}

impl ChaosMode {
    pub fn new() -> Self {
        Self {
            classic: ClassicMode::new(),
        }
    }
}

impl Default for ChaosMode {
    fn default() -> Self {
        Self::new()
    }
}

/// Result of using a chaos special
pub struct SpecialResult {
    pub messages: Vec<(String, ServerMessage)>,
    /// For chaos counter: the random card and effective value
    pub chaos_counter_card: Option<(Card, u32)>,
}

#[async_trait]
impl GameMode for ChaosMode {
    async fn on_game_create(
        &self,
        game: &Game,
    ) -> Result<Vec<(String, ServerMessage)>, String> {
        self.classic.on_game_create(game).await
    }

    async fn on_round_ready(
        &self,
        ctx: &mut GameContext<'_>,
    ) -> Result<Vec<(String, ServerMessage)>, String> {
        self.classic.on_round_ready(ctx).await
    }

    async fn on_card_select(
        &self,
        ctx: &mut GameContext<'_>,
        card_id: u16,
    ) -> Result<Vec<(String, ServerMessage)>, String> {
        self.classic.on_card_select(ctx, card_id).await
    }

    async fn on_trait_select(
        &self,
        ctx: &mut GameContext<'_>,
        trait_type: String,
    ) -> Result<Vec<(String, ServerMessage)>, String> {
        self.classic.on_trait_select(ctx, trait_type).await
    }

    async fn on_timer_expire(
        &self,
        ctx: &mut GameContext<'_>,
    ) -> Result<Vec<(String, ServerMessage)>, String> {
        self.classic.on_timer_expire(ctx).await
    }

    async fn on_redraw_cards(
        &self,
        ctx: &mut GameContext<'_>,
        card_ids: Vec<u16>,
    ) -> Result<Vec<(String, ServerMessage)>, String> {
        self.classic.on_redraw_cards(ctx, card_ids).await
    }

    fn name(&self) -> &'static str {
        "chaos"
    }
}

/// Use Chaos Counter special
/// Returns the selected card and messages to send
/// card_id: The card ID selected by the client (client picks random card from hand)
pub fn use_chaos_counter(
    game: &mut Game,
    player_side: PlayerSide,
    card_id: u16,
) -> Result<(Card, u32, Vec<(String, ServerMessage)>), String> {
    // Check if chaos mode
    if !game.is_chaos_mode() {
        return Err("Not a chaos game".to_string());
    }

    // Check if player is counter (opponent has selected trait)
    let opponent_has_trait = game.get_opponent(player_side).selected_trait.is_some();
    if !opponent_has_trait {
        return Err("Chaos Counter can only be used when countering".to_string());
    }

    // Check uses remaining
    let chaos_state = game.get_chaos_state_mut(player_side)
        .ok_or("No chaos state")?;

    if chaos_state.chaos_counter_uses == 0 {
        return Err("No Chaos Counter uses remaining".to_string());
    }

    // Deduct use
    chaos_state.chaos_counter_uses -= 1;
    let user_uses_remaining = chaos_state.chaos_counter_uses;

    // Get opponent's remaining uses (they receive their own uses in the message)
    let opponent_uses_remaining = game.get_chaos_state(player_side.opposite())
        .map(|s| s.chaos_counter_uses)
        .unwrap_or(0);

    // Get the card specified by client from hand
    let player = game.get_player(player_side);
    let selected_card = player.hand.iter()
        .find(|c| c.id == card_id)
        .cloned()
        .ok_or("Card not in hand")?;

    // Get the trait being used (from opponent who selected first)
    let trait_used = game.get_opponent(player_side).selected_trait.clone()
        .ok_or("Opponent has no trait selected")?;

    // Calculate bonus value
    let base_value = selected_card.get_trait_value(&trait_used);
    let bonus = game.chaos_counter_bonus;
    let effective_value = std::cmp::min(base_value + bonus, 99);

    tracing::info!(
        "Chaos Counter used: player_side={:?}, card_id={}, trait={}, base_value={}, bonus={}, effective_value={}",
        player_side, card_id, trait_used, base_value, bonus, effective_value
    );

    // Store the active chaos counter bonus for battle resolution
    game.chaos_counter_active = Some((player_side, bonus));

    // Select the card for the player
    game.select_card(player_side, selected_card.id)?;

    let player_id = game.get_player(player_side).id.clone();
    let opponent_id = game.get_opponent(player_side).id.clone();

    // Create messages
    let messages = vec![
        (player_id.clone(), ServerMessage::SpecialUsed {
            special: "chaos_counter".to_string(),
            player: "player".to_string(),
            uses_remaining: user_uses_remaining,
            random_card: Some(selected_card.clone()),
            bonus: Some(bonus),
            destroyed_card: None,
            opponent_deck_count: None,
            new_card: None,
            given_card_id: None,
            received_card: None,
            lost_card_id: None,
        }),
        (opponent_id.clone(), ServerMessage::SpecialUsed {
            special: "chaos_counter".to_string(),
            player: "opponent".to_string(),
            uses_remaining: opponent_uses_remaining,
            random_card: Some(selected_card.clone()),
            bonus: Some(bonus),
            destroyed_card: None,
            opponent_deck_count: None,
            new_card: None,
            given_card_id: None,
            received_card: None,
            lost_card_id: None,
        }),
    ];

    Ok((selected_card, effective_value, messages))
}

/// Use Sabotage special - destroy random card from opponent's deck
pub fn use_sabotage(
    game: &mut Game,
    player_side: PlayerSide,
) -> Result<Vec<(String, ServerMessage)>, String> {
    // Check if chaos mode
    if !game.is_chaos_mode() {
        return Err("Not a chaos game".to_string());
    }

    // Check if it's player's turn (trait selector)
    if game.current_turn != player_side {
        return Err("Sabotage can only be used on your turn".to_string());
    }

    // Check uses remaining (read only first)
    let uses = game.get_chaos_state(player_side)
        .ok_or("No chaos state")?
        .sabotage_uses;

    if uses == 0 {
        return Err("No Sabotage uses remaining".to_string());
    }

    // Check opponent has cards in deck
    if game.get_player(player_side.opposite()).deck.is_empty() {
        return Err("Opponent has no cards in deck".to_string());
    }

    // Deduct use
    let chaos_state = game.get_chaos_state_mut(player_side)
        .ok_or("No chaos state")?;
    chaos_state.sabotage_uses -= 1;
    let user_uses_remaining = chaos_state.sabotage_uses;

    // Get opponent's remaining uses (they receive their own uses in the message)
    let opponent_uses_remaining = game.get_chaos_state(player_side.opposite())
        .map(|s| s.sabotage_uses)
        .unwrap_or(0);

    // Remove random card from opponent's deck
    let opponent_mut = game.get_player_mut(player_side.opposite());
    let mut rng = rand::thread_rng();
    let random_index = rng.gen_range(0..opponent_mut.deck.len());
    let destroyed_card = opponent_mut.deck.remove(random_index);
    let new_deck_count = opponent_mut.deck.len() as u32;

    let player_id = game.get_player(player_side).id.clone();
    let opponent_id = game.get_opponent(player_side).id.clone();

    // Create messages
    let messages = vec![
        // Player who used sabotage - doesn't see the card (shows card back animation)
        (player_id.clone(), ServerMessage::SpecialUsed {
            special: "sabotage".to_string(),
            player: "player".to_string(),
            uses_remaining: user_uses_remaining,
            random_card: None,
            bonus: None,
            destroyed_card: None,
            opponent_deck_count: Some(new_deck_count),
            new_card: None,
            given_card_id: None,
            received_card: None,
            lost_card_id: None,
        }),
        // Opponent (victim) - sees their actual card being destroyed
        (opponent_id.clone(), ServerMessage::SpecialUsed {
            special: "sabotage".to_string(),
            player: "opponent".to_string(),
            uses_remaining: opponent_uses_remaining,
            random_card: None,
            bonus: None,
            destroyed_card: Some(destroyed_card),
            opponent_deck_count: Some(new_deck_count),
            new_card: None,
            given_card_id: None,
            received_card: None,
            lost_card_id: None,
        }),
    ];

    Ok(messages)
}

/// Use Mind Swap special - swap a hand card with random opponent hand card
pub fn use_mind_swap(
    game: &mut Game,
    player_side: PlayerSide,
    card_id: u16,
) -> Result<Vec<(String, ServerMessage)>, String> {
    // Check if chaos mode
    if !game.is_chaos_mode() {
        return Err("Not a chaos game".to_string());
    }

    // Check if it's player's turn and trait selection phase
    if game.current_turn != player_side {
        return Err("Mind Swap can only be used on your turn".to_string());
    }

    // Check uses remaining
    let chaos_state = game.get_chaos_state_mut(player_side)
        .ok_or("No chaos state")?;

    if chaos_state.mind_swap_uses == 0 {
        return Err("No Mind Swap uses remaining".to_string());
    }

    // Check player has the card
    let player = game.get_player(player_side);
    let card_pos = player.hand.iter().position(|c| c.id == card_id)
        .ok_or("Card not in hand")?;

    // Check opponent has cards in hand
    let opponent = game.get_player(player_side.opposite());
    if opponent.hand.is_empty() {
        return Err("Opponent has no cards in hand".to_string());
    }

    // Deduct use
    let chaos_state = game.get_chaos_state_mut(player_side)
        .ok_or("No chaos state")?;
    chaos_state.mind_swap_uses -= 1;
    let user_uses_remaining = chaos_state.mind_swap_uses;

    // Get opponent's remaining uses (they receive their own uses in the message)
    let opponent_uses_remaining = game.get_chaos_state(player_side.opposite())
        .map(|s| s.mind_swap_uses)
        .unwrap_or(0);

    // Remove player's card
    let player_mut = game.get_player_mut(player_side);
    let given_card = player_mut.hand.remove(card_pos);

    // Select random card from opponent's hand
    let opponent_mut = game.get_player_mut(player_side.opposite());
    let mut rng = rand::thread_rng();
    let random_index = rng.gen_range(0..opponent_mut.hand.len());
    let stolen_card = opponent_mut.hand.remove(random_index);
    let lost_card_id = stolen_card.id;

    // Add cards to respective hands
    let player_mut = game.get_player_mut(player_side);
    player_mut.hand.push(stolen_card.clone());

    let opponent_mut = game.get_player_mut(player_side.opposite());
    opponent_mut.hand.push(given_card.clone());

    let player_id = game.get_player(player_side).id.clone();
    let opponent_id = game.get_opponent(player_side).id.clone();

    // Create messages
    let messages = vec![
        // Player who used mind swap
        (player_id.clone(), ServerMessage::SpecialUsed {
            special: "mind_swap".to_string(),
            player: "player".to_string(),
            uses_remaining: user_uses_remaining,
            random_card: None,
            bonus: None,
            destroyed_card: None,
            opponent_deck_count: None,
            new_card: Some(stolen_card.clone()),
            given_card_id: Some(card_id),
            received_card: None,
            lost_card_id: None,
        }),
        // Opponent
        (opponent_id.clone(), ServerMessage::SpecialUsed {
            special: "mind_swap".to_string(),
            player: "opponent".to_string(),
            uses_remaining: opponent_uses_remaining,
            random_card: None,
            bonus: None,
            destroyed_card: None,
            opponent_deck_count: None,
            new_card: None,
            given_card_id: None,
            received_card: Some(given_card),
            lost_card_id: Some(lost_card_id),
        }),
    ];

    Ok(messages)
}
