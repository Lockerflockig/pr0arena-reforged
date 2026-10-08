use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct CombatValues {
    pub unit: String,
    pub value: String,
}
#[derive(Debug, Clone, Deserialize)]
pub struct Deck {
    pub data: Vec<Card>,
}
#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct Card {
    pub id: u16,
    pub card_name: String,
    pub base_card_id: u16,
    pub image_url: String,
    pub combat_values: Vec<CombatValues>,
}

impl Card {
    /// Get trait value by unit name (e.g., "Reputation", "Diplomatie")
    pub fn get_trait_value(&self, unit_name: &str) -> u32 {
        for combat_value in &self.combat_values {
            if combat_value.unit == unit_name {
                return combat_value.value.parse::<u32>().unwrap_or(0);
            }
        }
        0
    }
}
