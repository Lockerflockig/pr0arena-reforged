use serde::{Deserialize, Serialize};

use super::card::CardId;

/// Aktion eines Spielers. Jeder Modus akzeptiert nur die Varianten, die er kennt;
/// alles andere wird mit `RuleError::ActionNotAllowed` abgelehnt.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Action {
    /// Karten zu Spielbeginn zurücklegen und neu ziehen (leer = alle behalten)
    Mulligan { card_ids: Vec<CardId> },
    /// Karte ausspielen und Eigenschaft festlegen (Spieler am Zug)
    Attack { card_id: CardId, stat: String },
    /// Mit einer Karte kontern (Gegner des Spielers am Zug)
    Defend { card_id: CardId },
    /// Nur Eigenschaft wählen, Karte ist vorgegeben (Supertrumpf)
    ChooseStat { stat: String },
}

/// Was ein Spieler im Moment tun darf. Das Frontend zeigt nur diese Optionen an.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum AllowedAction {
    Mulligan { card_ids: Vec<CardId> },
    Attack { card_ids: Vec<CardId> },
    Defend { card_ids: Vec<CardId> },
    ChooseStat { stats: Vec<String> },
}
