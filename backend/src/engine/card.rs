use serde::{Deserialize, Serialize};

/// Instanz-ID einer Karte innerhalb eines Spiels.
/// Wird pro Spiel zufällig vergeben und verrät daher nichts über die Deck-Reihenfolge.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize, ts_rs::TS)]
#[serde(transparent)]
pub struct CardId(pub u32);

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
pub struct Stat {
    pub name: String,
    pub value: u32,
}

/// Karte im Spiel.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
pub struct Card {
    pub id: CardId,
    pub base_card_id: u32,
    pub name: String,
    pub image_url: String,
    pub stats: Vec<Stat>,
}

impl Card {
    pub fn stat(&self, name: &str) -> Option<u32> {
        self.stats.iter().find(|s| s.name == name).map(|s| s.value)
    }

    pub fn has_stat(&self, name: &str) -> bool {
        self.stat(name).is_some()
    }
}

/// Karte, wie sie aus der API kommt – noch ohne Spiel-ID.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CardTemplate {
    pub base_card_id: u32,
    pub name: String,
    pub image_url: String,
    pub stats: Vec<Stat>,
    /// Kartenset (nur fürs Ein-/Ausschalten von Sets, im Spiel ohne Bedeutung)
    pub set: Option<String>,
}

impl CardTemplate {
    pub fn into_card(self, id: CardId) -> Card {
        Card {
            id,
            base_card_id: self.base_card_id,
            name: self.name,
            image_url: self.image_url,
            stats: self.stats,
        }
    }
}
