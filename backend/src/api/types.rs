//! Datenformate der pr0data-API (tcg.pr0data.com).

use serde::{Deserialize, Serialize};

/// Hülle um jede pr0data-Antwort.
#[derive(Debug, Deserialize)]
pub struct ApiResponse<T> {
    pub ok: bool,
    // Option-Felder dürfen fehlen (serde setzt dann None)
    pub data: Option<T>,
    pub error: Option<String>,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct ApiCombatValue {
    pub unit: String,
    /// pr0data liefert Werte als String, manchmal als Zahl
    pub value: serde_json::Value,
}

#[derive(Debug, Clone, Deserialize)]
pub struct ApiCard {
    pub id: i64,
    pub card_name: String,
    pub base_card_id: i64,
    pub image_url: String,
    #[serde(default)]
    pub combat_values: Vec<ApiCombatValue>,
    /// Kartenset (z.B. `classic`, `u6heroes`); fehlt es, gilt die Karte als immer aktiv
    #[serde(default)]
    pub card_set: Option<String>,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct UserDeckInfo {
    pub id: i64,
    pub name: String,
    #[serde(default)]
    pub created_at: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct RandomDeckUser {
    pub id: i64,
    pub username: String,
    #[serde(default)]
    pub avatar: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct RandomDeckInfo {
    pub id: i64,
    /// Deckname (fehlt er in der Antwort, bleibt er leer)
    #[serde(default)]
    pub name: String,
    pub user: RandomDeckUser,
}

/// Rundenprotokoll im bisherigen pr0data-Format.
#[derive(Debug, Clone, Deserialize, Serialize, ts_rs::TS)]
pub struct RoundLog {
    pub round_number: u64,
    pub player1_card_id: u32,
    pub player2_card_id: u32,
    /// "player1" | "player2"
    pub trait_selector: String,
    pub selected_trait: String,
    /// "player1" | "player2" | "draw"
    pub winner: String,
}

/// Spielergebnis – wird an pr0data gemeldet und von dort als Historie geladen.
#[derive(Debug, Clone, Deserialize, Serialize, ts_rs::TS)]
pub struct GameResult {
    #[serde(skip_serializing_if = "Option::is_none", default)]
    #[ts(optional)]
    pub id: Option<i64>,
    pub winner_id: i64,
    #[serde(skip_serializing_if = "Option::is_none", default)]
    #[ts(optional)]
    pub winner_username: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none", default)]
    #[ts(optional)]
    pub winner_avatar: Option<String>,
    pub loser_id: i64,
    #[serde(skip_serializing_if = "Option::is_none", default)]
    #[ts(optional)]
    pub loser_username: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none", default)]
    #[ts(optional)]
    pub loser_avatar: Option<String>,
    #[serde(default)]
    pub winner_points: u32,
    #[serde(default)]
    pub loser_points: u32,
    #[serde(skip_serializing_if = "Option::is_none", default)]
    #[ts(optional)]
    pub fought_at: Option<String>,
    #[serde(default)]
    pub winner_deck_id: i64,
    #[serde(default)]
    pub loser_deck_id: i64,
    #[serde(default)]
    pub gamemode: String,
    /// 1 = PvP, 0 = gegen KI
    #[serde(default)]
    pub pvp_flag: u8,
    /// Bei KI-Spielen: ID des menschlichen Spielers
    #[serde(skip_serializing_if = "Option::is_none", default)]
    #[ts(optional)]
    pub human_id: Option<i64>,
    #[serde(rename(serialize = "raw_data"), alias = "raw_data", skip_serializing_if = "Option::is_none", default)]
    #[ts(rename = "raw_data", optional)]
    pub data: Option<Vec<RoundLog>>,
}

// ==================== Deck-Editor (Phase 7) ====================

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct UserCard {
    pub id: i64,
    pub name: String,
    #[serde(default)]
    pub internal_name: Option<String>,
    pub base_card_id: i64,
    pub thumbnail_url: String,
    #[serde(default)]
    pub card_set: Option<String>,
    /// Aktuelle Werte (falls pr0data sie mitliefert) – für die Anzeige im Deck-Editor
    #[serde(default)]
    pub combat_values: Vec<ApiCombatValue>,
}

#[derive(Debug, Clone, Serialize)]
pub struct SaveDeckRequest {
    pub user_id: i64,
    pub name: String,
    pub cards: Vec<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub deck_id: Option<i64>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct SaveDeckResponse {
    #[serde(default)]
    pub status: String,
    pub deck_id: i64,
}
