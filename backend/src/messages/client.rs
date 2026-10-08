use serde::{Deserialize, Serialize};

#[derive(Debug, Deserialize, Serialize)]
#[serde(tag = "type")]
pub enum ClientMessage {
    /// First message from client - authenticate with JWT
    #[serde(rename = "authenticate")]
    Authenticate {
        /// JWT token containing user info and credentials
        token: String,
    },
    #[serde(rename = "queue_join")]
    JoinQueue {
        /// Session token received from connected message
        session_token: String,
        deck_id: i32,
        #[serde(default = "default_game_mode")]
        game_mode: String,
    },
    #[serde(rename = "queue_leave")]
    LeaveQueue {
        /// Session token received from connected message
        session_token: String,
    },
    #[serde(rename = "select_card")]
    SelectCard {
        /// Session token received from connected message
        session_token: String,
        card_id: u16,
    },
    #[serde(rename = "select_trait")]
    SelectTrait {
        /// Session token received from connected message
        session_token: String,
        /// The trait unit name (e.g., "Reputation", "Diplomatie")
        #[serde(rename = "trait")]
        trait_type: String,
    },
    #[serde(rename = "player_ready")]
    RoundReady {
        /// Session token received from connected message
        session_token: String,
    },
    /// Request to reconnect and get current game state
    #[serde(rename = "reconnect")]
    Reconnect {
        /// Session token received from connected message
        session_token: String,
        /// JWT token as fallback if session_token is invalid/expired
        #[serde(skip_serializing_if = "Option::is_none")]
        user_token: Option<String>,
    },
    /// Claim victory when opponent has been disconnected for too long
    #[serde(rename = "claim_victory")]
    ClaimVictory {
        /// Session token received from connected message
        session_token: String,
    },
    /// Request to refresh user decks from API
    #[serde(rename = "refresh_decks")]
    RefreshDecks {
        /// Session token received from connected message
        session_token: String,
    },
    /// Submit redraw request during redraw phase
    #[serde(rename = "redraw_cards")]
    RedrawCards {
        /// Session token received from connected message
        session_token: String,
        /// IDs of cards to redraw (can be empty if keeping all cards)
        card_ids: Vec<u16>,
    },
    /// Join a game as a spectator
    #[serde(rename = "spectate_join")]
    SpectateJoin {
        /// Session token received from connected message
        session_token: String,
        /// ID of the game to spectate
        game_id: String,
    },
    /// Leave spectator mode
    #[serde(rename = "spectate_leave")]
    SpectateLeave {
        /// Session token received from connected message
        session_token: String,
    },
    /// Use a chaos mode special ability
    #[serde(rename = "use_special")]
    UseSpecial {
        /// Session token received from connected message
        session_token: String,
        /// Which special to use: "chaos_counter", "sabotage", or "mind_swap"
        special: String,
        /// Card ID for mind_swap (which card to give away)
        #[serde(skip_serializing_if = "Option::is_none")]
        card_id: Option<u16>,
    },
    
    /// get match history for user
    #[serde(rename = "get_history")]
    GetHistory {
        session_token: String,
        user_id: i64,
    },

    // ==================== DECK EDITOR MESSAGES ====================

    /// Get all cards owned by the user
    #[serde(rename = "get_user_cards")]
    GetUserCards {
        session_token: String,
    },

    /// Save a deck (create new or update existing)
    #[serde(rename = "save_deck")]
    SaveDeck {
        session_token: String,
        /// Deck name
        name: String,
        /// List of card IDs in the deck
        cards: Vec<u32>,
        /// Optional deck_id - if provided, updates existing deck; if None, creates new
        #[serde(skip_serializing_if = "Option::is_none")]
        deck_id: Option<i32>,
    },

    /// Delete a deck
    #[serde(rename = "delete_deck")]
    DeleteDeck {
        session_token: String,
        deck_id: i32,
    },

    /// Get cards in a specific deck
    #[serde(rename = "get_deck_cards")]
    GetDeckCards {
        session_token: String,
        deck_id: i32,
    },
}

fn default_game_mode() -> String {
    "classic".to_string()
}
