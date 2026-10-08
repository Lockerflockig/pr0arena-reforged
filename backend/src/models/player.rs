use crate::models::card::Card;
use rand::seq::SliceRandom;

#[derive(Debug, Clone)]
pub struct Player {
    pub id: String,
    pub name: String,
    /// Avatar URL
    pub avatar: Option<String>,
    pub hand: Vec<Card>,
    pub deck: Vec<Card>,
    pub deck_id: i32,
    pub score: u32,
    pub selected_card: Option<Card>,
    /// Selected trait (unit name from combat_values, e.g., "Reputation")
    pub selected_trait: Option<String>,
    /// True if player was auto-played (timer expired), reduces next timer to 10 seconds
    pub auto_played: bool,
}

impl Player {
    pub fn new(id: String, name: String, avatar: Option<String>, deck: Vec<Card>, deck_id: i32) -> Self {
        Self {
            id,
            name,
            avatar,
            hand: Vec::new(),
            deck,
            deck_id,
            score: 0,
            selected_card: None,
            selected_trait: None,
            auto_played: false,
        }
    }

    pub fn draw_card(&mut self) -> Option<Card> {
        self.deck.pop().map(|card| {
            self.hand.push(card.clone());
            card
        })
    }

    pub fn draw_initial_hand(&mut self, count: usize) {
        for _ in 0..count {
            self.draw_card();
        }
    }

    pub fn remove_card_from_hand(&mut self, card_id: u16) {
      
        if let Some(pos) = self.hand.iter().position(|c| c.id == card_id) {
            self.hand.remove(pos);
        }
    }

    pub fn has_selected(&self) -> bool {
        self.selected_card.is_some()
    }

    pub fn clear_selection(&mut self) {
        self.selected_card = None;
        self.selected_trait = None;
    }

    pub fn hand_count(&self) -> u32 {
        self.hand.len() as u32
    }

    pub fn deck_count(&self) -> u32 {
        self.deck.len() as u32
    }

    /// Redraw specified cards: remove from hand, shuffle back into deck, draw new ones
    /// Returns the new cards drawn (maybe fewer than discarded if deck is small)
    pub fn redraw_cards(&mut self, card_ids: &[u16]) -> Vec<Card> {
        if card_ids.is_empty() {
            return Vec::new();
        }

        // Remove specified cards from hand and collect them
        let mut discarded: Vec<Card> = Vec::new();
        for card_id in card_ids {
            if let Some(pos) = self.hand.iter().position(|c| c.id == *card_id) {
                discarded.push(self.hand.remove(pos));
            }
        }

        // Shuffle discarded cards back into deck
        self.deck.extend(discarded.clone());
        let mut rng = rand::thread_rng();
        self.deck.shuffle(&mut rng);

        // Draw same number of new cards (or as many as available)
        let count_to_draw = discarded.len();
        let mut new_cards: Vec<Card> = Vec::new();
        for _ in 0..count_to_draw {
            if let Some(card) = self.draw_card() {
                new_cards.push(card);
            }
        }

        new_cards
    }
}
