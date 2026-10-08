use serde::{Deserialize, Serialize};
use crate::models::card::Card;
use crate::models::game::RoundLog;

/// Generic API response wrapper
#[derive(Debug, Deserialize, Serialize, Clone)]
pub struct ApiResponse<T> {
    pub ok: bool,
    pub function: String,
    pub data: Option<T>,
    pub error: Option<String>,
}

/// Game settings from API
#[derive(Debug, Deserialize, Serialize, Clone)]
pub struct GameSettings {
    pub sitename: String,
    pub logo: String,
    pub combat_settings: CombatSettings,
}

/// Chaos mode specific settings
#[derive(Debug, Deserialize, Serialize, Clone)]
pub struct ChaosModeSettings {
    /// Number of Chaos Counter uses per game
    #[serde(default = "default_chaos_counter_uses")]
    pub chaos_counter_uses: u32,
    /// Bonus added to trait value when using Chaos Counter (max result: 99)
    #[serde(default = "default_chaos_counter_bonus")]
    pub chaos_counter_bonus: u32,
    /// Number of Sabotage uses per game
    #[serde(default = "default_sabotage_uses")]
    pub sabotage_uses: u32,
    /// Number of Mind Swap uses per game
    #[serde(default = "default_mind_swap_uses")]
    pub mind_swap_uses: u32,
}

impl Default for ChaosModeSettings {
    fn default() -> Self {
        Self {
            chaos_counter_uses: default_chaos_counter_uses(),
            chaos_counter_bonus: default_chaos_counter_bonus(),
            sabotage_uses: default_sabotage_uses(),
            mind_swap_uses: default_mind_swap_uses(),
        }
    }
}

fn default_chaos_counter_uses() -> u32 { 2 }
fn default_chaos_counter_bonus() -> u32 { 10 }
fn default_sabotage_uses() -> u32 { 1 }
fn default_mind_swap_uses() -> u32 { 1 }

/// Enabled game modes configuration
#[derive(Debug, Deserialize, Serialize, Clone)]
pub struct EnabledGameModes {
    #[serde(default = "default_true")]
    pub classic: bool,
    #[serde(default = "default_true")]
    pub ai: bool,
    #[serde(default)]
    pub chaos: bool,
}

impl Default for EnabledGameModes {
    fn default() -> Self {
        Self {
            classic: true,
            ai: true,
            chaos: false,
        }
    }
}

fn default_true() -> bool { true }

/// Combat settings
#[derive(Debug, Deserialize, Serialize, Clone)]
pub struct CombatSettings {
    pub max_score: u32,
    pub initial_hand_size: u32,
    pub turn_time_limit: u32,
    /// Chaos mode specific settings
    #[serde(default)]
    pub chaos: ChaosModeSettings,
    /// Which game modes are enabled
    #[serde(default)]
    pub enabled_modes: EnabledGameModes,
}

/// Card data from API
#[derive(Debug, Deserialize, Serialize, Clone)]
pub struct CardData {
    pub cards: Vec<Card>,
}

/// User deck from API
#[derive(Debug, Deserialize, Serialize, Clone)]
pub struct UserDeck {
    pub deck_id: u32,
    pub user_id: String,
    pub cards: Vec<Card>,
}

/// Proto card from API (minimal card data without stats)
#[derive(Debug, Deserialize, Serialize, Clone)]
pub struct ProtoCard {
    pub base_card_id: i32,
    pub card_name: String,
    pub id: i32,
    pub image_url: String,
}

/// Deck cards response from get deck cards endpoint
#[derive(Debug, Deserialize, Serialize, Clone)]
pub struct DeckCardsResponse {
    pub data: Vec<ProtoCard>,
}

/// User deck info from API
#[derive(Debug, Deserialize, Serialize, Clone)]
pub struct UserDeckInfo {
    pub id: i32,
    pub name: String,
    pub created_at: String,
}

/// User profile from API
#[derive(Debug, Deserialize, Serialize, Clone)]
pub struct UserProfile {
    pub id: i32,
    pub username: String,
    pub avatar: String,
    #[serde(default)]
    pub locale: String,
    #[serde(default)]
    pub decks: Vec<UserDeckInfo>,
}

#[derive(Debug, Deserialize, Serialize, Clone)]
pub struct MatchHistory {
    pub data: Vec<GameResult>,
}
/// Game result to submit/get to/from API when game ends or to load base history on server start
#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct GameResult {
    /// only needed for deserializing
    #[serde(skip_serializing_if = "Option::is_none")]
    pub id: Option<i64>,
    pub winner_id: i64,
    /// Winner username - set when creating result, also from API
    #[serde(skip_serializing_if = "Option::is_none")]
    pub winner_username: Option<String>,
    /// Winner avatar URL
    #[serde(skip_serializing_if = "Option::is_none")]
    pub winner_avatar: Option<String>,
    pub loser_id: i64,
    /// Loser username - set when creating result, also from API
    #[serde(skip_serializing_if = "Option::is_none")]
    pub loser_username: Option<String>,
    /// Loser avatar URL
    #[serde(skip_serializing_if = "Option::is_none")]
    pub loser_avatar: Option<String>,
    #[serde(default)]
    pub winner_points: u32,
    #[serde(default)]
    pub loser_points: u32,
    /// only needed for deserializing
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fought_at: Option<String>,
    #[serde(default)]
    pub winner_deck_id: i32,
    #[serde(default)]
    pub loser_deck_id: i32,
    #[serde(default)]
    pub gamemode: String,
    #[serde(default)]
    pub pvp_flag: u8,
    /// Human player ID for AI games
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub human_id: Option<i64>,
    /// Round log data - serialized as "raw_data" for PHP backend
    /// Accepts both "data" and "raw_data" when deserializing (alias)
    #[serde(
        rename(serialize = "raw_data"),
        alias = "raw_data",
        skip_serializing_if = "Option::is_none",
        default)]
    pub data: Option<Vec<RoundLog>>,
}

/// Response from game result submission
#[derive(Debug, Deserialize, Clone)]
pub struct GameResultResponse {
    pub ok: bool,
    #[serde(default)]
    pub error: Option<String>,
}

/// User info embedded in random deck response
#[derive(Debug, Deserialize, Serialize, Clone)]
pub struct RandomDeckUser {
    pub id: i64,
    pub username: String,
    pub avatar: String,
}

/// Random deck info from get random deck endpoint
#[derive(Debug, Deserialize, Serialize, Clone)]
pub struct RandomDeckInfo {
    pub id: i32,
    pub user_id: i64,
    pub name: String,
    pub created_at: String,
    pub user: RandomDeckUser,
}

// ==================== DECK EDITOR TYPES ====================

/// User card from getusercards endpoint
#[derive(Debug, Deserialize, Serialize, Clone)]
pub struct UserCard {
    pub id: u32,
    pub name: String,
    #[serde(default)]
    pub internal_name: Option<String>,
    pub base_card_id: u32,
    pub thumbnail_url: String,
}

/// Request body for saveuserdeck endpoint
#[derive(Debug, Serialize, Clone)]
pub struct SaveDeckRequest {
    pub user_id: i64,
    pub name: String,
    pub cards: Vec<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub deck_id: Option<i32>,
}

/// Response from saveuserdeck endpoint
#[derive(Debug, Deserialize, Clone)]
pub struct SaveDeckResponse {
    pub status: String,
    pub deck_id: i32,
}

/// Request body for deletedeck endpoint
#[derive(Debug, Serialize, Clone)]
pub struct DeleteDeckRequest {
    pub deck_id: i32,
}
