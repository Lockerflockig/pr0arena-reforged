//! Key strategies:
//! - When playing: Choose card+trait where opponent is least likely to win
//! - When countering: Smallest winning margin OR sacrifice lowest-max card
//! - Card counting: Track opponent's played cards to improve predictions

use crate::models::card::Card;
use std::collections::HashSet;

/// Card database entry - load from JSON or define inline
#[derive(Clone)]
pub struct CardStats {
    pub id: u16,
    pub values: [u8; 6],  // [REP, DIP, AGG, END, TAC, ACT]
}

impl CardStats {
    pub fn max_value(&self) -> u8 {
        *self.values.iter().max().unwrap_or(&0)
    }
}

/// All 26 cards in the game - can be loaded from JSON
pub static CARD_DATABASE: &[CardStats] = &[
    // Tier S+
    CardStats { id: 16,  values: [99, 95, 99, 72, 99, 98] },  // DMANROLF
    // Tier S
    CardStats { id: 41,  values: [98, 98, 92, 72, 94, 96] },  // Cornag
    CardStats { id: 215, values: [93, 92, 90, 89, 92, 99] },  // schealla
    CardStats { id: 18,  values: [92, 90, 87, 96, 95, 92] },  // Ballermann
    CardStats { id: 8,   values: [99, 85, 95, 95, 85, 75] },  // Bob
    CardStats { id: 9,   values: [93, 67, 93, 78, 95, 99] },  // Coinflip
    CardStats { id: 27,  values: [98, 65, 99, 63, 90, 99] },  // Calyahua
    // Tier A
    CardStats { id: 19,  values: [96, 90, 98, 80, 93, 95] },  // Messias
    CardStats { id: 11,  values: [93, 98, 93, 68, 90, 94] },  // DerOffz
    CardStats { id: 21,  values: [87, 80, 95, 76, 94, 98] },  // S2PID
    CardStats { id: 22,  values: [95, 88, 96, 59, 96, 95] },  // Nero
    CardStats { id: 23,  values: [92, 80, 70, 90, 93, 97] },  // Mijhitar
    CardStats { id: 24,  values: [90, 90, 74, 93, 91, 89] },  // Timo_KA
    // Tier B
    CardStats { id: 12,  values: [85, 60, 89, 91, 75, 95] },  // SirCumalot
    CardStats { id: 322, values: [90, 93, 70, 85, 89, 85] },  // unnamed_1
    CardStats { id: 7,   values: [90, 80, 91, 50, 92, 89] },  // Matze
    CardStats { id: 20,  values: [86, 84, 50, 90, 91, 89] },  // Cheesus
    CardStats { id: 42,  values: [89, 80, 70, 76, 89, 86] },  // Hyman
    // Tier C
    CardStats { id: 17,  values: [86, 67, 80, 79, 80, 85] },  // Greathful Death
    CardStats { id: 15,  values: [88, 82, 71, 84, 82, 60] },  // Hackbrett
    CardStats { id: 10,  values: [83, 78, 75, 73, 76, 78] },  // Lausor
    // Tier D
    CardStats { id: 26,  values: [83, 65, 70, 55, 80, 84] },  // Marvin
    CardStats { id: 14,  values: [88, 80, 30, 85, 86, 60] },  // Reflexrecon
    CardStats { id: 13,  values: [74, 65, 68, 82, 70, 65] },  // BonzaiBoy
    CardStats { id: 28,  values: [82, 61, 50, 64, 82, 80] },  // Bananenfürst
    CardStats { id: 25,  values: [84, 65, 30, 88, 75, 60] },  // Captain Mrgl
];

/// Trait name to index mapping
pub fn trait_to_index(trait_name: &str) -> Option<usize> {
    match trait_name.to_lowercase().as_str() {
        "reputation" | "rep" => Some(0),
        "diplomatie" | "dip" => Some(1),
        "aggression" | "agg" => Some(2),
        "endurance" | "end" => Some(3),
        "taktik" | "tac" => Some(4),
        "aktivität" | "aktivitat" | "act" => Some(5),
        _ => None,
    }
}

/// AI Strategy with card counting
pub struct AiStrategy {
    /// Cards the opponent has already played
    opponent_played: HashSet<u16>,
}

impl Default for AiStrategy {
    fn default() -> Self {
        Self::new()
    }
}

impl AiStrategy {
    pub fn new() -> Self {
        Self {
            opponent_played: HashSet::new(),
        }
    }

    /// Reset for new game
    pub fn reset(&mut self) {
        self.opponent_played.clear();
    }

    /// Record that opponent played a card
    pub fn record_opponent_play(&mut self, card_id: u16) {
        self.opponent_played.insert(card_id);
    }

    /// Get cards opponent might still have
    fn possible_opponent_cards(&self) -> Vec<&'static CardStats> {
        CARD_DATABASE
            .iter()
            .filter(|c| !self.opponent_played.contains(&c.id))
            .collect()
    }

    /// Calculate probability opponent can beat our value for a trait
    fn threat_probability(&self, our_value: u32, trait_idx: usize) -> f64 {
        let possible = self.possible_opponent_cards();
        if possible.is_empty() {
            return 0.0;
        }

        let threats = possible
            .iter()
            .filter(|c| c.values[trait_idx] as u32 > our_value)
            .count();

        threats as f64 / possible.len() as f64
    }

    /// Select the best card and trait when playing first
    /// Strategy: Maximize value while minimizing opponent's chance to beat us
    pub fn select_card_and_trait(&self, hand: &[Card]) -> Option<(Card, String)> {
        if hand.is_empty() {
            return None;
        }

        let mut best_card: Option<&Card> = None;
        let mut best_trait: Option<String> = None;
        let mut best_score: f64 = f64::MIN;

        for card in hand {
            for cv in &card.combat_values {
                let value = cv.value.parse::<u32>().unwrap_or(0);
                let trait_idx = trait_to_index(&cv.unit).unwrap_or(0);

                // Calculate threat probability
                let threat_prob = self.threat_probability(value, trait_idx);

                // Score = value × (1 - threat_probability)
                // High value + low threat = high score
                let score = value as f64 * (1.0 - threat_prob);

                // Bonus for very high values (90+) - they're safer
                let high_value_bonus = if value >= 90 { 10.0 } else { 0.0 };

                let final_score = score + high_value_bonus;

                if final_score > best_score {
                    best_score = final_score;
                    best_card = Some(card);
                    best_trait = Some(cv.unit.clone());
                }
            }
        }

        best_card.map(|card| (card.clone(), best_trait.unwrap_or_default()))
    }
    /// Select the best counter card when AI is responding to opponent's play
    /// Strategy:
    /// 1. If we can win: use the weakest card that still wins (save strong cards)
    /// 2. If we can't win: sacrifice the weakest card overall
    pub fn select_counter_card_simple(hand: &[Card], opponent_value: u32, trait_name: &str) -> Option<Card> {
        if hand.is_empty() {
            return None;
        }

        // Find all cards that can win
        let mut winning_cards: Vec<(&Card, u32)> = hand
            .iter()
            .filter_map(|card| {
                let value = card.get_trait_value(trait_name);
                if value > opponent_value {
                    Some((card, value))
                } else {
                    None
                }
            })
            .collect();

        if !winning_cards.is_empty() {
            // Sort by value ascending - pick the weakest winner
            winning_cards.sort_by_key(|(_, value)| *value);
            return Some(winning_cards[0].0.clone());
        }

        // Can't win - sacrifice the weakest card (by total combat value)
        let weakest = hand
            .iter()
            .min_by_key(|card| Self::total_card_value(card));

        weakest.cloned()
    }
    pub fn select_card_and_trait_simple(hand: &[Card]) -> Option<(Card, String)> {
        if hand.is_empty() {
            return None;
        }

        let mut best_card: Option<&Card> = None;
        let mut best_trait: Option<String> = None;
        let mut best_value: u32 = 0;

        for card in hand {
            for combat_value in &card.combat_values {
                let value = combat_value.value.parse::<u32>().unwrap_or(0);
                if value > best_value {
                    best_value = value;
                    best_card = Some(card);
                    best_trait = Some(combat_value.unit.clone());
                }
            }
        }

        best_card.map(|card| (card.clone(), best_trait.unwrap_or_default()))
    }

    /// Select the best counter card
    /// Strategy:
    /// 1. If we can win: use card with SMALLEST winning margin (save strong cards)
    /// 2. If we can't win: sacrifice card with LOWEST max trait value
    pub fn select_counter_card(&self, hand: &[Card], opponent_value: u32, trait_name: &str) -> Option<Card> {
        if hand.is_empty() {
            return None;
        }

        // Find all cards that can win
        let mut winning_cards: Vec<(&Card, u32)> = hand
            .iter()
            .filter_map(|card| {
                let value = card.get_trait_value(trait_name);
                if value > opponent_value {
                    Some((card, value))
                } else {
                    None
                }
            })
            .collect();

        if !winning_cards.is_empty() {
            // Pick the card with SMALLEST winning margin
            winning_cards.sort_by_key(|(_, value)| *value);
            return Some(winning_cards[0].0.clone());
        }

        // Can't win - sacrifice the card with LOWEST MAX trait value
        // Tiebreaker: if max is equal, compare 2nd highest, then 3rd, etc.
        let weakest = hand
            .iter()
            .min_by(|a, b| Self::compare_cards_for_sacrifice(a, b));

        weakest.cloned()
    }

    /// Compare two cards for sacrifice priority
    /// Returns Ordering based on sorted trait values (ascending = weaker = sacrifice first)
    fn compare_cards_for_sacrifice(a: &Card, b: &Card) -> std::cmp::Ordering {
        let a_values = Self::sorted_trait_values(a);
        let b_values = Self::sorted_trait_values(b);

        // Compare from highest to lowest
        for (av, bv) in a_values.iter().zip(b_values.iter()) {
            match av.cmp(bv) {
                std::cmp::Ordering::Equal => continue,
                other => return other,
            }
        }
        std::cmp::Ordering::Equal
    }

    /// Get trait values sorted descending (highest first)
    fn sorted_trait_values(card: &Card) -> Vec<u32> {
        let mut values: Vec<u32> = card.combat_values
            .iter()
            .filter_map(|cv| cv.value.parse::<u32>().ok())
            .collect();
        values.sort_by(|a, b| b.cmp(a));  // Descending
        values
    }

    /// Get the maximum trait value of a card (its "ceiling")
    fn max_trait_value(card: &Card) -> u32 {
        card.combat_values
            .iter()
            .filter_map(|cv| cv.value.parse::<u32>().ok())
            .max()
            .unwrap_or(0)
    }

    /// Get the total combat value of a card
    fn total_card_value(card: &Card) -> u32 {
        card.combat_values
            .iter()
            .filter_map(|cv| cv.value.parse::<u32>().ok())
            .sum()
    }

    /// Select cards to redraw during redraw phase
    /// Strategy: Redraw cards with low max values (they can't win rounds)
    pub fn select_cards_to_redraw(&self, hand: &[Card], max_redraws: usize) -> Vec<u16> {
        if hand.is_empty() || max_redraws == 0 {
            return vec![];
        }

        // Sort by max trait value (ascending = weakest first)
        let mut cards_with_max: Vec<(&Card, u32)> = hand
            .iter()
            .map(|card| (card, Self::max_trait_value(card)))
            .collect();

        cards_with_max.sort_by_key(|(_, max)| *max);

        // Redraw cards with max value below 80 (they rarely win)
        cards_with_max
            .iter()
            .filter(|(_, max)| *max < 80)
            .take(max_redraws)
            .map(|(card, _)| card.id)
            .collect()
    }
}