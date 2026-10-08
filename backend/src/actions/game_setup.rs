use std::sync::Arc;
use crate::api::{CombatSettings, Pr0GameApiClient};
use crate::messages::server::{ChaosUsesInfo, ServerMessage};
use crate::models::game::{Game, PlayerSide};
use crate::models::player::Player;
use rand::seq::SliceRandom;
use crate::models::card::Card;

/// Load deck by ID, fallback to random deck if empty/invalid
async fn load_deck(api_client: &Arc<Pr0GameApiClient>, id: i32) -> Option<Vec<Card>> {
    // For invalid deck IDs, go directly to random deck
    if id <= 0 {
        tracing::info!("Invalid deck_id {}, loading random deck", id);
        return load_random_deck_cards(api_client).await;
    }

    match api_client.get_deck_cards(id).await {
        Ok(deck) if !deck.is_empty() => {
            tracing::info!("loaded Deck {} successfully ({} cards)", id, deck.len());
            Some(deck)
        }
        Ok(_) => {
            tracing::warn!("Deck {} is empty, trying random deck", id);
            load_random_deck_cards(api_client).await
        }
        Err(e) => {
            tracing::warn!("failed to load Deck {}: {}", id, e);
            load_random_deck_cards(api_client).await
        }
    }
}

/// Load random deck cards (without user info)
async fn load_random_deck_cards(api_client: &Arc<Pr0GameApiClient>) -> Option<Vec<Card>> {
    match api_client.get_random_deck_with_cards(None).await {
        Ok((info, cards)) if !cards.is_empty() => {
            tracing::info!("loaded random Deck {} from {} ({} cards)",
                info.id, info.user.username, cards.len());
            Some(cards)
        }
        Ok((info, _)) => {
            tracing::warn!("random deck {} from {} is empty", info.id, info.user.username);
            None
        }
        Err(e) => {
            tracing::warn!("failed to load random Deck: {}", e);
            None
        }
    }
}

/// Load random deck with full info (for AI games)
/// Returns (deck_id, cards, user_id, username, avatar_url)
/// Pass user_id to exclude their own decks from the random selection
pub async fn load_random_deck_for_ai(api_client: &Arc<Pr0GameApiClient>, user_id: Option<i32>) -> Option<(i32, Vec<Card>, i64, String, String)> {
    match api_client.get_random_deck_with_cards(user_id).await {
        Ok((info, cards)) if !cards.is_empty() => {
            tracing::info!("loaded AI deck {} from {} (user_id: {}, {} cards)",
                info.id, info.user.username, info.user.id, cards.len());
            Some((info.id, cards, info.user.id, info.user.username, info.user.avatar))
        }
        Ok((info, _)) => {
            tracing::warn!("random deck {} for AI is empty", info.id);
            None
        }
        Err(e) => {
            tracing::warn!("failed to load random Deck for AI: {}", e);
            None
        }
    }
}
/// Creates initial game state and game_start messages for both players
pub async fn create_game(
    api_client: &Arc<Pr0GameApiClient>,
    game_id: String,
    player1_id: String,
    player1_name: String,
    player1_deck_id: i32,
    player2_id: String,
    player2_name: String,
    player2_deck_id: i32,
    combat_settings: &CombatSettings,
    player1_avatar: Option<String>,
    player2_avatar: Option<String>,
    gamemode: String,
) -> Result<(Game, ServerMessage, ServerMessage), String> {
    tracing::info!("Creating game {} for {} (deck {}) vs {} (deck {})",
        game_id, player1_id, player1_deck_id, player2_id, player2_deck_id);

    // load decks
    let Some(mut deck1) = load_deck(api_client, player1_deck_id).await else {
        tracing::warn!("unable to load any Decks");
        return Err("Failed to load deck for player 1".to_string());
    };

    let Some(mut deck2) = load_deck(api_client, player2_deck_id).await else {
        tracing::warn!("unable to load any Decks");
        return Err("Failed to load deck for player 2".to_string());
    };

    deck1.shuffle(&mut rand::thread_rng());
    deck2.shuffle(&mut rand::thread_rng());

    // Create players
    let mut player1 = Player::new(player1_id.clone(), player1_name, player1_avatar.clone(), deck1, player1_deck_id);
    let mut player2 = Player::new(player2_id.clone(), player2_name, player2_avatar.clone(), deck2, player2_deck_id);

    // Draw initial hands
    player1.draw_initial_hand(combat_settings.initial_hand_size as usize);
    player2.draw_initial_hand(combat_settings.initial_hand_size as usize);

    // Create game (chaos or classic)
    let (game, p1_chaos_uses, p2_chaos_uses, chaos_bonus) = if gamemode == "chaos" {
        let chaos = &combat_settings.chaos;
        let game = Game::new_chaos(
            game_id.clone(),
            player1.clone(),
            player2.clone(),
            combat_settings.max_score,
            combat_settings.turn_time_limit,
            chaos.chaos_counter_uses,
            chaos.sabotage_uses,
            chaos.mind_swap_uses,
            chaos.chaos_counter_bonus,
        );
        let p1_uses = Some(ChaosUsesInfo {
            chaos_counter_uses: chaos.chaos_counter_uses,
            sabotage_uses: chaos.sabotage_uses,
            mind_swap_uses: chaos.mind_swap_uses,
        });
        let p2_uses = Some(ChaosUsesInfo {
            chaos_counter_uses: chaos.chaos_counter_uses,
            sabotage_uses: chaos.sabotage_uses,
            mind_swap_uses: chaos.mind_swap_uses,
        });
        (game, p1_uses, p2_uses, Some(chaos.chaos_counter_bonus))
    } else {
        let game = Game::new(
            game_id.clone(),
            player1.clone(),
            player2.clone(),
            combat_settings.max_score,
            combat_settings.turn_time_limit,
            gamemode.clone(),
        );
        (game, None, None, None)
    };

    // Extract flat chaos uses for client compatibility
    let (chaos_counter_uses, sabotage_uses_flat, mind_swap_uses_flat) = if let Some(ref uses) = p1_chaos_uses {
        (Some(uses.chaos_counter_uses), Some(uses.sabotage_uses), Some(uses.mind_swap_uses))
    } else {
        (None, None, None)
    };

    // Determine starting_player strings based on randomly selected current_turn
    let (p1_starting, p2_starting) = match game.current_turn {
        PlayerSide::Player1 => ("player".to_string(), "opponent".to_string()),
        PlayerSide::Player2 => ("opponent".to_string(), "player".to_string()),
    };

    tracing::info!("Game {} starting player: {:?}", game_id, game.current_turn);

    // Create game_start messages for both players
    let msg_player1 = ServerMessage::GameStart {
        game_id: game_id.clone(),
        game_mode: game.gamemode.clone(),
        opponent_name: player2.name.clone(),
        your_hand: player1.hand.clone(),
        your_deck_count: player1.deck_count(),
        opponent_card_count: player2.hand_count(),
        opponent_deck_count: player2.deck_count(),
        starting_player: p1_starting,
        player_avatar: player1_avatar.clone(),
        opponent_avatar: player2_avatar.clone(),
        your_chaos_uses: p1_chaos_uses.clone(),
        opponent_chaos_uses: p2_chaos_uses.clone(),
        chaos_counter_bonus: chaos_bonus,
        chaos_counter_uses,
        sabotage_uses: sabotage_uses_flat,
        mind_swap_uses: mind_swap_uses_flat,
    };

    let msg_player2 = ServerMessage::GameStart {
        game_id: game_id.clone(),
        game_mode: game.gamemode.clone(),
        opponent_name: player1.name.clone(),
        your_hand: player2.hand.clone(),
        your_deck_count: player2.deck_count(),
        opponent_card_count: player1.hand_count(),
        opponent_deck_count: player1.deck_count(),
        starting_player: p2_starting,
        player_avatar: player2_avatar,
        opponent_avatar: player1_avatar,
        your_chaos_uses: p2_chaos_uses,
        opponent_chaos_uses: p1_chaos_uses,
        chaos_counter_bonus: chaos_bonus,
        chaos_counter_uses,
        sabotage_uses: sabotage_uses_flat,
        mind_swap_uses: mind_swap_uses_flat,
    };

    tracing::info!("Game {} ({}) created successfully", game_id, game.gamemode);
    Ok((game, msg_player1, msg_player2))
}

/// Creates AI game with pre-loaded AI deck
/// Returns (Game, player_message) - no message for AI
pub async fn create_ai_game(
    api_client: &Arc<Pr0GameApiClient>,
    game_id: String,
    player_id: String,
    player_name: String,
    player_deck_id: i32,
    ai_id: String,
    ai_name: String,
    ai_deck_id: i32,
    ai_deck: Vec<Card>,
    combat_settings: &CombatSettings,
    player_avatar: Option<String>,
    ai_avatar: Option<String>,
) -> Result<(Game, ServerMessage), String> {
    tracing::info!("Creating AI game {} for {} vs AI '{}'",
        game_id, player_name, ai_name);

    // Load player deck
    let Some(mut player_deck) = load_deck(api_client, player_deck_id).await else {
        return Err("Failed to load deck for player".to_string());
    };

    player_deck.shuffle(&mut rand::thread_rng());
    let mut ai_deck = ai_deck;
    ai_deck.shuffle(&mut rand::thread_rng());

    // Create players
    let mut player = Player::new(player_id.clone(), player_name, player_avatar.clone(), player_deck, player_deck_id);
    let mut ai_player = Player::new(ai_id.clone(), ai_name.clone(), ai_avatar.clone(), ai_deck, ai_deck_id);

    // Draw initial hands
    player.draw_initial_hand(combat_settings.initial_hand_size as usize);
    ai_player.draw_initial_hand(combat_settings.initial_hand_size as usize);

    // Create game
    let game = Game::new(
        game_id.clone(),
        player.clone(),
        ai_player.clone(),
        combat_settings.max_score,
        combat_settings.turn_time_limit,
        "ai".to_string(),
    );

    // Determine starting_player string based on randomly selected current_turn
    // Player is Player1, AI is Player2
    let starting_player_str = match game.current_turn {
        PlayerSide::Player1 => "player".to_string(),
        PlayerSide::Player2 => "opponent".to_string(),
    };

    tracing::info!("AI Game {} starting player: {:?}", game_id, game.current_turn);

    // Create game_start message for player only
    let msg_player = ServerMessage::GameStart {
        game_id: game_id.clone(),
        game_mode: "ai".to_string(),
        opponent_name: ai_name,
        your_hand: player.hand.clone(),
        your_deck_count: player.deck_count(),
        opponent_card_count: ai_player.hand_count(),
        opponent_deck_count: ai_player.deck_count(),
        starting_player: starting_player_str,
        player_avatar,
        opponent_avatar: ai_avatar,
        your_chaos_uses: None,
        opponent_chaos_uses: None,
        chaos_counter_bonus: None,
        chaos_counter_uses: None,
        sabotage_uses: None,
        mind_swap_uses: None,
    };

    tracing::info!("AI Game {} created successfully", game_id);
    Ok((game, msg_player))
}
