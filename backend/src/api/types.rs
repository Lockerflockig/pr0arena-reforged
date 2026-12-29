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
    /// Wer in den Runden `player1` ist; bei der KI der Besitzer des Decks (wie `winner_id`/`loser_id`).
    /// Fehlt bei älteren Spielen.
    #[serde(skip_serializing_if = "Option::is_none", default)]
    #[ts(optional)]
    pub player1_id: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none", default)]
    #[ts(optional)]
    pub player2_id: Option<i64>,
    #[serde(rename(serialize = "raw_data"), alias = "raw_data", skip_serializing_if = "Option::is_none", default)]
    #[ts(rename = "raw_data", optional)]
    pub data: Option<Vec<RoundLog>>,
}

// ==================== Deck-Editor (Phase 7) ====================

/// Karte aus `getcards` (Katalog, eine je Variante) im Format von `Card` (pr0data): `id`, `card_name`, `base_card_id`, `image_url`,
/// `combat_values` (Name → Wert). Die neueren Feldnamen (`name`, `thumbnail_url`) und `internal_name`/`card_set`
/// werden ebenfalls gelesen; fehlen Set und Edition, leitet `data.rs` sie aus dem Bildpfad ab.
#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct ApiCard {
    pub id: i64,
    #[serde(alias = "card_name")]
    pub name: String,
    #[serde(default)]
    pub internal_name: Option<String>,
    pub base_card_id: i64,
    #[serde(alias = "image_url")]
    pub thumbnail_url: String,
    #[serde(default)]
    pub card_set: Option<String>,
    #[serde(default)]
    pub combat_values: Vec<ApiCombatValue>,
}

/// Karte in `getusercards`: `{ "id": 5001 }` oder nur `5001`. Mit `image_url`, wenn der Spieler ein eigenes Bild
/// dieser Karte hat (signierte Karten haben dieselbe ID wie das Original).
#[derive(Debug, Clone, Deserialize)]
#[serde(untagged)]
pub enum OwnedRef {
    Id(i64),
    Card {
        id: i64,
        #[serde(default)]
        image_url: Option<String>,
    },
}

impl OwnedRef {
    pub fn into_parts(self) -> (i64, Option<String>) {
        match self {
            OwnedRef::Id(id) => (id, None),
            OwnedRef::Card { id, image_url } => (id, image_url.filter(|u| !u.trim().is_empty())),
        }
    }
}

/// `data` von `getcards` (Karten) und `getusercards` (Karten des Spielers): direkt die Liste oder `{ cards: [...] }`
#[derive(Debug, Deserialize)]
#[serde(untagged)]
pub enum CardList<T> {
    List(Vec<T>),
    Wrapped { cards: Vec<T> },
}

impl<T> CardList<T> {
    pub fn into_vec(self) -> Vec<T> {
        match self {
            CardList::List(v) | CardList::Wrapped { cards: v } => v,
        }
    }
}
