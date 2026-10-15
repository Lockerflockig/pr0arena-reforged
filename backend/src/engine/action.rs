use serde::{Deserialize, Serialize};

use super::card::CardId;

/// Aktion eines Spielers. Jeder Modus akzeptiert nur die Varianten, die er kennt;
/// alles andere wird mit `RuleError::ActionNotAllowed` abgelehnt.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Action {
    /// Karten zu Spielbeginn zurücklegen und neu ziehen (leer = alle behalten)
    Mulligan { card_ids: Vec<CardId> },
    /// Karte ausspielen und Eigenschaft festlegen (Spieler am Zug).
    /// `ability`: optionale Fähigkeit, die mit dem Angriff eingesetzt wird (modusabhängig)
    Attack {
        card_id: CardId,
        stat: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[ts(optional)]
        ability: Option<String>,
    },
    /// Mit einer Karte kontern (Gegner des Spielers am Zug)
    Defend {
        card_id: CardId,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[ts(optional)]
        ability: Option<String>,
    },
    /// Nur Eigenschaft wählen, Karte ist vorgegeben (Supertrumpf)
    ChooseStat { stat: String },
    /// Eigenständige Spezialaktion eines Modus (z.B. Chaos: „scan“)
    Special { name: String },
}

/// Was ein Spieler im Moment tun darf. Das Frontend zeigt nur diese Optionen an.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ts_rs::TS)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum AllowedAction {
    Mulligan {
        card_ids: Vec<CardId>,
    },
    Attack {
        card_ids: Vec<CardId>,
        /// Fähigkeiten, die mit dem Angriff gerade einsetzbar sind
        #[serde(skip_serializing_if = "Vec::is_empty")]
        #[ts(optional, as = "Option<Vec<String>>")]
        abilities: Vec<String>,
    },
    Defend {
        card_ids: Vec<CardId>,
        #[serde(skip_serializing_if = "Vec::is_empty")]
        #[ts(optional, as = "Option<Vec<String>>")]
        abilities: Vec<String>,
    },
    ChooseStat {
        stats: Vec<String>,
    },
    Special {
        name: String,
    },
}
