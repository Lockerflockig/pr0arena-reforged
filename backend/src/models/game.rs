use serde::{Deserialize, Serialize};
use rand::Rng;
use crate::models::card::Card;
use crate::models::player::Player;

/// Chaos mode special ability state for a player
#[derive(Debug, Clone, Default)]
pub struct ChaosState {
    /// Remaining Chaos Counter uses
    pub chaos_counter_uses: u32,
    /// Remaining Sabotage uses
    pub sabotage_uses: u32,
    /// Remaining Mind Swap uses
    pub mind_swap_uses: u32,
}

impl ChaosState {
    pub fn new(chaos_counter: u32, sabotage: u32, mind_swap: u32) -> Self {
        Self {
            chaos_counter_uses: chaos_counter,
            sabotage_uses: sabotage,
            mind_swap_uses: mind_swap,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum GamePhase {
    WaitingForOpponent,
    Redrawing,
    SelectCard,
    SelectTrait,
    OpponentSelecting,
    CardsPlayed,
    Battle,
    Drawing,
    GameEnd,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum PlayerSide {
    Player1,
    Player2,
}

/// Result of checking if the game has ended
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum GameEndResult {
    /// One player won
    Winner(PlayerSide),
    /// Both players have the same score when no cards remain - both win
    Draw,
}

impl PlayerSide {
    pub fn opposite(&self) -> Self {
        match self {
            PlayerSide::Player1 => PlayerSide::Player2,
            PlayerSide::Player2 => PlayerSide::Player1,
        }
    }
}

/// Log entry for a single round
#[derive(Debug, Clone,Deserialize, Serialize)]
pub struct RoundLog {
    pub round_number: u64,
    pub player1_card_id: u16,
    pub player2_card_id: u16,
    /// Which player selected the trait: "player1" or "player2"
    pub trait_selector: String,
    pub selected_trait: String,
    /// "player1", "player2", or "draw"
    pub winner: String,
}

#[derive(Clone)]
pub struct BattleResult {
    pub winner: PlayerSide,
    pub player1_card: Card,
    pub player2_card: Card,
    /// Trait unit name (e.g., "Reputation")
    pub trait_used: String,
    pub player1_value: u32,
    pub player2_value: u32,
}

#[derive(Clone)]
pub struct Game {
    pub id: String,
    pub player1: Player,
    pub player2: Player,
    pub phase: GamePhase,
    pub current_turn: PlayerSide,
    pub max_score: u32,
    pub turn_time_limit: u32,
    /// Message sequence number for ensuring proper ordering
    pub sequence: u64,
    /// Current round number (incremented after each battle)
    pub round_number: u64,
    /// Flag to prevent any actions after game has ended
    pub game_ended: bool,
    /// Game mode (e.g., "classic", "chaos")
    pub gamemode: String,
    /// Track which players have completed their redraw (player1, player2)
    pub redraw_complete: (bool, bool),
    /// Log of all rounds played
    pub rounds_log: Vec<RoundLog>,
    /// Chaos mode state for player 1 (None if not chaos mode)
    pub player1_chaos: Option<ChaosState>,
    /// Chaos mode state for player 2 (None if not chaos mode)
    pub player2_chaos: Option<ChaosState>,
    /// Chaos counter bonus value (loaded from settings)
    pub chaos_counter_bonus: u32,
    /// Active chaos counter for current round: (player_side, bonus_amount)
    /// Cleared after battle resolution
    pub chaos_counter_active: Option<(PlayerSide, u32)>,
}

impl Game {
    pub fn new(id: String, player1: Player, player2: Player, max_score: u32, turn_time_limit: u32, gamemode: String) -> Self {
        // Randomly select starting player
        let starting_player = if rand::thread_rng().gen_bool(0.5) {
            PlayerSide::Player1
        } else {
            PlayerSide::Player2
        };

        Self {
            id,
            player1,
            player2,
            phase: GamePhase::Redrawing,
            current_turn: starting_player,
            max_score,
            turn_time_limit,
            sequence: 0,
            round_number: 1,
            game_ended: false,
            gamemode,
            redraw_complete: (false, false),
            rounds_log: Vec::new(),
            player1_chaos: None,
            player2_chaos: None,
            chaos_counter_bonus: 0,
            chaos_counter_active: None,
        }
    }

    /// Create a new chaos mode game with special uses initialized
    pub fn new_chaos(
        id: String,
        player1: Player,
        player2: Player,
        max_score: u32,
        turn_time_limit: u32,
        chaos_counter_uses: u32,
        sabotage_uses: u32,
        mind_swap_uses: u32,
        chaos_counter_bonus: u32,
    ) -> Self {
        // Randomly select starting player
        let starting_player = if rand::thread_rng().gen_bool(0.5) {
            PlayerSide::Player1
        } else {
            PlayerSide::Player2
        };

        Self {
            id,
            player1,
            player2,
            phase: GamePhase::Redrawing,
            current_turn: starting_player,
            max_score,
            turn_time_limit,
            sequence: 0,
            round_number: 1,
            game_ended: false,
            gamemode: "chaos".to_string(),
            redraw_complete: (false, false),
            rounds_log: Vec::new(),
            player1_chaos: Some(ChaosState::new(chaos_counter_uses, sabotage_uses, mind_swap_uses)),
            player2_chaos: Some(ChaosState::new(chaos_counter_uses, sabotage_uses, mind_swap_uses)),
            chaos_counter_bonus,
            chaos_counter_active: None,
        }
    }

    /// Get chaos state for a player side
    pub fn get_chaos_state(&self, side: PlayerSide) -> Option<&ChaosState> {
        match side {
            PlayerSide::Player1 => self.player1_chaos.as_ref(),
            PlayerSide::Player2 => self.player2_chaos.as_ref(),
        }
    }

    /// Get mutable chaos state for a player side
    pub fn get_chaos_state_mut(&mut self, side: PlayerSide) -> Option<&mut ChaosState> {
        match side {
            PlayerSide::Player1 => self.player1_chaos.as_mut(),
            PlayerSide::Player2 => self.player2_chaos.as_mut(),
        }
    }

    /// Check if this is a chaos mode game
    pub fn is_chaos_mode(&self) -> bool {
        self.gamemode == "chaos"
    }

    /// Increment and return the next sequence number
    pub fn next_sequence(&mut self) -> u64 {
        self.sequence += 1;
        self.sequence
    }

    pub fn get_player(&self, side: PlayerSide) -> &Player {
        match side {
            PlayerSide::Player1 => &self.player1,
            PlayerSide::Player2 => &self.player2,
        }
    }

    pub fn get_player_mut(&mut self, side: PlayerSide) -> &mut Player {
        match side {
            PlayerSide::Player1 => &mut self.player1,
            PlayerSide::Player2 => &mut self.player2,
        }
    }

    pub fn get_opponent(&self, side: PlayerSide) -> &Player {
        self.get_player(side.opposite())
    }

    /// Select a card (idempotent - returns Ok(false) if already selected)
    pub fn select_card(&mut self, side: PlayerSide, card_id: u16) -> Result<bool, String> {
        let player = self.get_player_mut(side);

        // Check if already selected (idempotency)
        if let Some(ref selected) = player.selected_card {
            if selected.id == card_id {
                return Ok(false); // Already selected, no-op
            } else {
                return Err("Andere Karte bereits ausgewählt".to_string());
            }
        }

        let card = player.hand.iter()
            .find(|c| c.id == card_id)
            .cloned()
            .ok_or("Karte nicht in der Hand")?;

        player.selected_card = Some(card);
        Ok(true) // Actually changed
    }

    /// Select trait by unit name (e.g., "Reputation", "Diplomatie")
    /// Returns Ok(false) if already selected (idempotent)
    pub fn select_trait(&mut self, side: PlayerSide, trait_name: String) -> Result<bool, String> {
        let player = self.get_player_mut(side);

        if player.selected_card.is_none() {
            return Err("Zuerst eine Karte auswählen".to_string());
        }

        // Check if already selected (idempotency)
        if let Some(ref selected) = player.selected_trait {
            if selected == &trait_name {
                return Ok(false); // Already selected, no-op
            } else {
                return Err("Anderes Trait bereits ausgewählt".to_string());
            }
        }

        player.selected_trait = Some(trait_name);
        Ok(true) // Actually changed
    }

    pub fn both_players_ready(&self) -> bool {
        // Both players must have selected a card, and one player must have selected a trait
        // (the first player selects card+trait, counter-selector only selects card)
        self.player1.selected_card.is_some()
            && self.player2.selected_card.is_some()
            && (self.player1.selected_trait.is_some() || self.player2.selected_trait.is_some())
    }

    pub fn resolve_battle(&mut self) -> Option<BattleResult> {
        let p1_card = self.player1.selected_card.clone()?;
        let p2_card = self.player2.selected_card.clone()?;
        // Use trait from whichever player selected it (the first player)
        let trait_used = self.player1.selected_trait.clone()
            .or_else(|| self.player2.selected_trait.clone())?;

        // Determine who selected the trait
        let trait_selector = if self.player1.selected_trait.is_some() {
            "player1".to_string()
        } else {
            "player2".to_string()
        };

        // Get base trait values
        let mut p1_value = p1_card.get_trait_value(&trait_used);
        let mut p2_value = p2_card.get_trait_value(&trait_used);

        tracing::debug!(
            "resolve_battle: trait={}, p1_base={}, p2_base={}, chaos_counter_active={:?}",
            trait_used, p1_value, p2_value, self.chaos_counter_active
        );

        // Apply chaos counter bonus if active
        if let Some((player_side, bonus)) = self.chaos_counter_active.take() {
            tracing::info!(
                "Applying chaos counter bonus: player_side={:?}, bonus={}, before: p1={}, p2={}",
                player_side, bonus, p1_value, p2_value
            );
            match player_side {
                PlayerSide::Player1 => {
                    p1_value = std::cmp::min(p1_value + bonus, 99);
                }
                PlayerSide::Player2 => {
                    p2_value = std::cmp::min(p2_value + bonus, 99);
                }
            }
            tracing::info!("After chaos counter: p1={}, p2={}", p1_value, p2_value);
        }

        // Determine winner and award points
        let (winner, winner_str) = if p1_value > p2_value {
            self.player1.score += 1;
            (PlayerSide::Player1, "player1".to_string())
        } else if p2_value > p1_value {
            self.player2.score += 1;
            (PlayerSide::Player2, "player2".to_string())
        } else {
            // Draw: no points awarded
            (PlayerSide::Player1, "draw".to_string()) // PlayerSide doesn't matter for draws
        };

        // Log the round
        self.rounds_log.push(RoundLog {
            round_number: self.round_number,
            player1_card_id: p1_card.base_card_id,
            player2_card_id: p2_card.base_card_id,
            trait_selector,
            selected_trait: trait_used.clone(),
            winner: winner_str,
        });

        // Karten aus Hand entfernen
        self.player1.remove_card_from_hand(p1_card.id);
        self.player2.remove_card_from_hand(p2_card.id);

        // Clear selections
        self.player1.clear_selection();
        self.player2.clear_selection();

        // Increment round number for next round
        self.round_number += 1;

        Some(BattleResult {
            winner,
            player1_card: p1_card,
            player2_card: p2_card,
            trait_used,
            player1_value: p1_value,
            player2_value: p2_value,
        })
    }

    pub fn check_game_end(&self) -> Option<GameEndResult> {
        // Check if someone reached max score (highest priority)
        if self.player1.score >= self.max_score {
            return Some(GameEndResult::Winner(PlayerSide::Player1));
        }
        if self.player2.score >= self.max_score {
            return Some(GameEndResult::Winner(PlayerSide::Player2));
        }

        // Check if no cards remain (hand empty + deck empty for either player)
        let p1_has_cards = !self.player1.hand.is_empty() || self.player1.deck_count() > 0;
        let p2_has_cards = !self.player2.hand.is_empty() || self.player2.deck_count() > 0;

        if !p1_has_cards || !p2_has_cards {
            // At least one player cannot play anymore - game ends
            if self.player1.score > self.player2.score {
                return Some(GameEndResult::Winner(PlayerSide::Player1));
            } else if self.player2.score > self.player1.score {
                return Some(GameEndResult::Winner(PlayerSide::Player2));
            } else {
                // Scores are equal - both win (draw)
                return Some(GameEndResult::Draw);
            }
        }

        // If game was marked as ended but we didn't find a reason above,
        // this shouldn't happen but return draw as fallback
        if self.game_ended {
            tracing::warn!("Game {} marked as ended but no end condition found, returning draw", self.id);
            return Some(GameEndResult::Draw);
        }

        None
    }

    /// Mark the game as ended (prevents any further actions)
    pub fn mark_game_ended(&mut self) {
        self.game_ended = true;
    }

    pub fn draw_cards(&mut self) -> (Option<Card>, Option<Card>) {
        (self.player1.draw_card(), self.player2.draw_card())
    }

    pub fn switch_turn(&mut self) {
        self.current_turn = self.current_turn.opposite();
    }

    /// Mark a player's redraw as complete
    pub fn mark_redraw_complete(&mut self, side: PlayerSide) {
        match side {
            PlayerSide::Player1 => self.redraw_complete.0 = true,
            PlayerSide::Player2 => self.redraw_complete.1 = true,
        }
    }

    /// Check if both players have completed their redraw
    pub fn both_redraws_complete(&self) -> bool {
        self.redraw_complete.0 && self.redraw_complete.1
    }

    /// Transition from redraw phase to normal game
    pub fn finish_redraw_phase(&mut self) {
        self.phase = GamePhase::SelectCard;
    }
}
