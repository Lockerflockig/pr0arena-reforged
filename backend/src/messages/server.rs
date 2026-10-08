use serde::Serialize;
use crate::api::GameResult;
use crate::models::card::Card;
use crate::models::game::GamePhase;

/// User card info for deck editor
#[derive(Debug, Serialize, Clone)]
pub struct UserCardInfo {
    pub id: u32,
    pub name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub internal_name: Option<String>,
    pub base_card_id: u32,
    pub thumbnail_url: String,
}

/// Card info within a deck
#[derive(Debug, Serialize, Clone)]
pub struct DeckCardInfo {
    pub id: u32,
    pub name: String,
    pub base_card_id: u32,
    pub image_url: String,
}

/// Information about a running game for spectators
#[derive(Debug, Serialize, Clone)]
pub struct GameInfo {
    pub game_id: String,
    pub player1_name: String,
    pub player2_name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub player1_avatar: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub player2_avatar: Option<String>,
    pub game_mode: String,
    pub spectator_count: u32,
}

/// Player info visible to spectators (full visibility)
#[derive(Debug, Serialize, Clone)]
pub struct SpectatorPlayerInfo {
    pub name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub avatar: Option<String>,
    pub hand: Vec<Card>,
    pub deck_count: u32,
    pub score: u32,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub selected_card: Option<Card>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub selected_trait: Option<String>,
}

/// Battle result for spectators
#[derive(Debug, Serialize, Clone)]
pub struct SpectatorBattleResult {
    /// "player1" | "player2" | "draw"
    pub winner: String,
    #[serde(rename = "trait")]
    pub trait_used: String,
    pub player1_value: u32,
    pub player2_value: u32,
}

/// Deck info sent to client
#[derive(Debug, Serialize, Clone)]
pub struct DeckInfo {
    pub id: i32,
    pub name: String,
}

/// Available game mode info
#[derive(Debug, Serialize, Clone)]
pub struct GameModeInfo {
    pub id: String,
    pub name: String,
    pub description: String,
}

/// Player info in queue
#[derive(Debug, Serialize, Clone)]
pub struct QueuePlayerInfo {
    pub player_id: String,
    pub username: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub avatar: Option<String>,
    pub game_mode: String,
}

/// Chaos mode special uses state
#[derive(Debug, Serialize, Clone)]
pub struct ChaosUsesInfo {
    pub chaos_counter_uses: u32,
    pub sabotage_uses: u32,
    pub mind_swap_uses: u32,
}

#[derive(Debug, Serialize, Clone)]
#[serde(tag = "type")]
pub enum ServerMessage {
    #[serde(rename = "connected")]
    Connected {
        player_id: String,
        username: String,
        avatar: String,
        decks: Vec<DeckInfo>,
        game_modes: Vec<GameModeInfo>,
        /// Unique session token for this connection - must be sent with all subsequent messages
        session_token: String,
    },
    /// Sent on reconnect to sync client with full game state
    #[serde(rename = "game_state")]
    GameState {
        game_id: String,
        game_mode: String,
        opponent_name: String,
        your_hand: Vec<Card>,
        your_deck_count: u32,
        opponent_card_count: u32,
        opponent_deck_count: u32,
        player_avatar: Option<String>,
        opponent_avatar: Option<String>,
        phase: GamePhase,
        player_score: u32,
        opponent_score: u32,
        /// Card you have played this round (if any)
        your_played_card: Option<Card>,
        /// Whether opponent has played a card this round
        opponent_has_played: bool,
        /// Card opponent has played this round (visible when you need to counter)
        #[serde(skip_serializing_if = "Option::is_none")]
        opponent_played_card: Option<Card>,
        /// The trait selected this round (if any)
        selected_trait: Option<String>,
        /// Whose turn it is: "player" or "opponent"
        current_turn: String,
        /// Whether the opponent is currently disconnected
        opponent_disconnected: bool,
        /// Chaos mode: your special uses (only present in chaos mode)
        #[serde(skip_serializing_if = "Option::is_none")]
        your_chaos_uses: Option<ChaosUsesInfo>,
        /// Chaos mode: opponent's special uses (only present in chaos mode)
        #[serde(skip_serializing_if = "Option::is_none")]
        opponent_chaos_uses: Option<ChaosUsesInfo>,
        /// Chaos mode: bonus applied to chaos counter
        #[serde(skip_serializing_if = "Option::is_none")]
        chaos_counter_bonus: Option<u32>,
        /// Chaos mode: your chaos_counter uses (flat field for client compatibility)
        #[serde(skip_serializing_if = "Option::is_none")]
        chaos_counter_uses: Option<u32>,
        /// Chaos mode: your sabotage uses (flat field for client compatibility)
        #[serde(skip_serializing_if = "Option::is_none")]
        sabotage_uses: Option<u32>,
        /// Chaos mode: your mind_swap uses (flat field for client compatibility)
        #[serde(skip_serializing_if = "Option::is_none")]
        mind_swap_uses: Option<u32>,
    },
    #[serde(rename = "queue_joined")]
    QueueJoined,
    /// Current queue status with all players waiting
    #[serde(rename = "queue_status")]
    QueueStatus {
        players: Vec<QueuePlayerInfo>,
    },
    #[serde(rename = "match_found")]
    MatchFound {
        game_id: String,
        opponent_id: String,
    },
    #[serde(rename = "game_start")]
    GameStart {
        game_id: String,
        game_mode: String,
        opponent_name: String,
        your_hand: Vec<Card>,
        your_deck_count: u32,
        opponent_card_count: u32,
        opponent_deck_count: u32,
        starting_player: String, // "player" or "opponent"
        #[serde(skip_serializing_if = "Option::is_none")]
        player_avatar: Option<String>,
        #[serde(skip_serializing_if = "Option::is_none")]
        opponent_avatar: Option<String>,
        /// Chaos mode: your special uses (only present in chaos mode)
        #[serde(skip_serializing_if = "Option::is_none")]
        your_chaos_uses: Option<ChaosUsesInfo>,
        /// Chaos mode: opponent's special uses (only present in chaos mode)
        #[serde(skip_serializing_if = "Option::is_none")]
        opponent_chaos_uses: Option<ChaosUsesInfo>,
        /// Chaos mode: bonus applied to chaos counter
        #[serde(skip_serializing_if = "Option::is_none")]
        chaos_counter_bonus: Option<u32>,
        /// Chaos mode: initial chaos_counter uses (flat field for client compatibility)
        #[serde(skip_serializing_if = "Option::is_none")]
        chaos_counter_uses: Option<u32>,
        /// Chaos mode: initial sabotage uses (flat field for client compatibility)
        #[serde(skip_serializing_if = "Option::is_none")]
        sabotage_uses: Option<u32>,
        /// Chaos mode: initial mind_swap uses (flat field for client compatibility)
        #[serde(skip_serializing_if = "Option::is_none")]
        mind_swap_uses: Option<u32>,
    },
    #[serde(rename = "phase_change")]
    PhaseChange {
        phase: GamePhase,
    },
    #[serde(rename = "timer_started")]
    TimerStarted {
        duration: u32, // seconds
        is_your_turn: bool, // true if this player needs to act
    },
    #[serde(rename = "card_played")]
    CardPlayed {
        player: String, // "player" or "opponent"
        card: Option<Card>,
        card_index: Option<u32>,
        /// Trait unit name (e.g., "Reputation")
        #[serde(rename = "trait")]
        trait_selected: Option<String>,
    },
    #[serde(rename = "battle_result")]
    BattleResult {
        winner: String, // "player", "opponent", or "draw"
        player_card: Card,
        opponent_card: Card,
        /// Trait unit name used for battle
        #[serde(rename = "trait")]
        trait_used: String,
        player_value: u32,
        opponent_value: u32,
        player_score: u32,
        opponent_score: u32,
        /// Who selects next: "player" or "opponent" (from receiver's perspective)
        #[serde(skip_serializing_if = "Option::is_none")]
        next_turn: Option<String>,
    },
    #[serde(rename = "draw_card")]
    DrawCard {
        card: Card,
        your_deck_count: u32,
        opponent_card_count: u32,
        opponent_deck_count: u32,
    },
    #[serde(rename = "game_end")]
    GameEnd {
        winner: String, // "player", "opponent", or "draw"
        player_score: u32,
        opponent_score: u32,
    },
    #[serde(rename = "error")]
    Error { message: String },
    /// Batch of messages to ensure atomic delivery and ordering
    #[serde(rename = "batch")]
    Batch {
        /// Sequence number for message ordering
        sequence: u64,
        /// List of messages in this batch
        messages: Vec<ServerMessage>,
    },
    /// Sent to notify that opponent has disconnected
    #[serde(rename = "opponent_disconnected")]
    OpponentDisconnected {
        /// Seconds until opponent can reconnect (countdown)
        reconnect_timeout: u32,
        /// Seconds until claim_victory becomes available
        claim_victory_available_in: u32,
    },
    /// Sent to notify that opponent has reconnected
    #[serde(rename = "opponent_reconnected")]
    OpponentReconnected,
    /// Sent when claim_victory becomes available
    #[serde(rename = "claim_victory_available")]
    ClaimVictoryAvailable,
    /// Response to successful claim_victory
    #[serde(rename = "victory_claimed")]
    VictoryClaimed {
        reason: String,
    },
    /// Sent to the disconnected player when they lose by timeout/claim
    #[serde(rename = "defeat_by_disconnect")]
    DefeatByDisconnect {
        reason: String,
    },
    /// Sent when a game is terminated by an administrator
    #[serde(rename = "game_terminated")]
    GameTerminated {
        reason: String,
    },
    /// Response to refresh_decks request with updated deck list
    #[serde(rename = "decks_refreshed")]
    DecksRefreshed {
        decks: Vec<DeckInfo>,
    },
    /// Response to redraw_cards request with new cards drawn
    #[serde(rename = "redraw_complete")]
    RedrawComplete {
        /// New cards drawn (same count as cards discarded)
        new_cards: Vec<Card>,
        /// Updated deck count after redraw
        your_deck_count: u32,
    },
    /// List of all running games (sent on connect and when list changes)
    #[serde(rename = "games_list")]
    GamesList {
        games: Vec<GameInfo>,
    },
    /// A new game was added (sent when a game starts)
    #[serde(rename = "game_added")]
    GameAdded {
        game: GameInfo,
    },
    /// A game was removed (sent when a game ends)
    #[serde(rename = "game_removed")]
    GameRemoved {
        game_id: String,
    },
    /// Full game state for spectators (sent when joining as spectator)
    #[serde(rename = "spectate_state")]
    SpectateState {
        game_id: String,
        game_mode: String,
        phase: GamePhase,
        current_turn: String,
        player1: SpectatorPlayerInfo,
        player2: SpectatorPlayerInfo,
    },
    /// Game state update for spectators (delta updates)
    #[serde(rename = "spectate_update")]
    SpectateUpdate {
        #[serde(skip_serializing_if = "Option::is_none")]
        player1_hand: Option<Vec<Card>>,
        #[serde(skip_serializing_if = "Option::is_none")]
        player2_hand: Option<Vec<Card>>,
        #[serde(skip_serializing_if = "Option::is_none")]
        player1_deck_count: Option<u32>,
        #[serde(skip_serializing_if = "Option::is_none")]
        player2_deck_count: Option<u32>,
        #[serde(skip_serializing_if = "Option::is_none")]
        player1_selected_card: Option<Card>,
        #[serde(skip_serializing_if = "Option::is_none")]
        player2_selected_card: Option<Card>,
        #[serde(skip_serializing_if = "Option::is_none")]
        player1_selected_trait: Option<String>,
        #[serde(skip_serializing_if = "Option::is_none")]
        player2_selected_trait: Option<String>,
        #[serde(skip_serializing_if = "Option::is_none")]
        phase: Option<GamePhase>,
        #[serde(skip_serializing_if = "Option::is_none")]
        player1_score: Option<u32>,
        #[serde(skip_serializing_if = "Option::is_none")]
        player2_score: Option<u32>,
        #[serde(skip_serializing_if = "Option::is_none")]
        current_turn: Option<String>,
        #[serde(skip_serializing_if = "Option::is_none")]
        battle_result: Option<SpectatorBattleResult>,
    },
    /// Spectator left/kicked from game
    #[serde(rename = "spectate_left")]
    SpectateLeft {
        #[serde(skip_serializing_if = "Option::is_none")]
        reason: Option<String>,
    },
    /// Chaos mode: special ability was used
    #[serde(rename = "special_used")]
    SpecialUsed {
        /// Which special was used: "chaos_counter", "sabotage", or "mind_swap"
        special: String,
        /// Who used it: "player" or "opponent"
        player: String,
        /// Remaining uses for this special
        uses_remaining: u32,
        /// Chaos Counter: the random card that was selected
        #[serde(skip_serializing_if = "Option::is_none")]
        random_card: Option<Card>,
        /// Chaos Counter: the bonus applied to the trait value
        #[serde(skip_serializing_if = "Option::is_none")]
        bonus: Option<u32>,
        /// Sabotage: the card that was destroyed (only visible to opponent)
        #[serde(skip_serializing_if = "Option::is_none")]
        destroyed_card: Option<Card>,
        /// Updated opponent deck count after sabotage
        #[serde(skip_serializing_if = "Option::is_none")]
        opponent_deck_count: Option<u32>,
        /// Mind Swap: the new card received from opponent
        #[serde(skip_serializing_if = "Option::is_none")]
        new_card: Option<Card>,
        /// Mind Swap: the ID of the card given away
        #[serde(skip_serializing_if = "Option::is_none")]
        given_card_id: Option<u16>,
        /// Mind Swap: the card received by opponent (shown to opponent)
        #[serde(skip_serializing_if = "Option::is_none")]
        received_card: Option<Card>,
        /// Mind Swap: the ID of the card lost by opponent (shown to opponent)
        #[serde(skip_serializing_if = "Option::is_none")]
        lost_card_id: Option<u16>,
    },
    /// Spectator notification: special ability was used
    #[serde(rename = "spectate_special_used")]
    SpectateSpecialUsed {
        /// Which special was used: "chaos_counter", "sabotage", or "mind_swap"
        special: String,
        /// Who used it: "player1" or "player2"
        player: String,
        /// The card involved (chaos_counter: selected card, mind_swap: swapped cards)
        #[serde(skip_serializing_if = "Option::is_none")]
        card: Option<Card>,
        /// Chaos Counter: the bonus applied
        #[serde(skip_serializing_if = "Option::is_none")]
        bonus: Option<u32>,
        /// Sabotage: the card that was destroyed
        #[serde(skip_serializing_if = "Option::is_none")]
        destroyed_card: Option<Card>,
    },

    /// Send a full Match-history for requesting player
    #[serde(rename = "match_history")]
    MatchHistory {
        matches: Vec<GameResult>,
    },

    // ==================== DECK EDITOR MESSAGES ====================

    /// Response with all cards owned by the user
    #[serde(rename = "user_cards")]
    UserCards {
        cards: Vec<UserCardInfo>,
    },

    /// Response when a deck is saved successfully
    #[serde(rename = "deck_saved")]
    DeckSaved {
        deck_id: i32,
        name: String,
    },

    /// Response when a deck is deleted successfully
    #[serde(rename = "deck_deleted")]
    DeckDeleted {
        deck_id: i32,
    },

    /// Response with cards in a specific deck
    #[serde(rename = "deck_cards")]
    DeckCards {
        deck_id: i32,
        cards: Vec<DeckCardInfo>,
    },
}
