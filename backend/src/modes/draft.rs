//! Draft: Classic-Regeln mit gedrafteten Decks, als Serie „Best of N“ in einem Spiel (PLAN.md Abschnitt 6).
//! Serie, Stechen und Zwischenstand: `series.rs`. Hier nur die Einstellungen der Draft-Regeln.
//!
//! Die Decks kommen aus dem Draft (`crate::draft`), nicht aus der Deck-DB.

use std::sync::Arc;

use serde::{Deserialize, Serialize};

use super::series::Series;
use crate::engine::{CardTemplate, Game, GameMode, ModeInfo, SetupError};

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields, default)]
pub struct DraftConfig {
    /// Punkte zum Sieg eines Teilspiels (bei 8 Karten endet „bis 5“ meist durch leere Hände)
    pub max_score: u32,
    pub hand_size: usize,
    pub second_player_extra_cards: usize,
    /// Teilspiele einer Serie (ungerade); gilt für 1 gegen 1 aus der Lobby
    pub best_of: u32,
}

impl Default for DraftConfig {
    fn default() -> Self {
        Self { max_score: 3, hand_size: 3, second_player_extra_cards: 1, best_of: 3 }
    }
}

impl DraftConfig {
    /// Classic mit den Werten des Drafts (Punkte, Handkarten, 2. Spieler)
    pub fn classic(&self) -> Result<Arc<dyn GameMode>, SetupError> {
        super::classic::build(&serde_json::json!({
            "max_score": self.max_score,
            "hand_size": self.hand_size,
            "second_player_extra_cards": self.second_player_extra_cards,
        }))
    }
}

pub fn build(cfg: &serde_json::Value) -> Result<Arc<dyn GameMode>, SetupError> {
    let cfg: DraftConfig = serde_json::from_value(cfg.clone()).map_err(|e| SetupError::InvalidConfig(format!("draft: {e}")))?;
    if cfg.max_score == 0 || cfg.hand_size == 0 {
        return Err(SetupError::InvalidConfig("draft: max_score und hand_size müssen > 0 sein".into()));
    }
    if cfg.best_of == 0 || cfg.best_of.is_multiple_of(2) {
        return Err(SetupError::InvalidConfig("draft: best_of muss ungerade sein (1, 3, 5 …)".into()));
    }
    Ok(Arc::new(Draft { cfg }))
}

pub struct Draft {
    cfg: DraftConfig,
}

/// Draft-Modus mit eigenem „Best of“ (Turnier: KO-Runden und Finale)
pub fn with_best_of(mut cfg: DraftConfig, best_of: u32) -> Arc<dyn GameMode> {
    cfg.best_of = best_of.max(1);
    Arc::new(Draft { cfg })
}

impl Draft {
    pub fn config(&self) -> &DraftConfig {
        &self.cfg
    }
}

impl GameMode for Draft {
    fn info(&self) -> ModeInfo {
        ModeInfo {
            id: "draft",
            name: "Draft",
            description: "Deck aus je drei gleich starken Karten zusammenstellen, dann Classic – wer zuerst die Serie gewinnt.",
        }
    }

    fn create(&self, decks: [Vec<CardTemplate>; 2], seed: u64) -> Result<Box<dyn Game>, SetupError> {
        Ok(Box::new(Series::new(self.cfg.classic()?, Some("draft"), decks, self.cfg.best_of, seed)?))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn config_rejects_even_best_of() {
        assert!(build(&json!({ "best_of": 2 })).is_err());
        assert!(build(&json!({ "best_of": 5, "max_score": 3 })).is_ok());
    }

    #[test]
    fn draft_view_says_draft() {
        use crate::engine::Viewer;
        use crate::engine::testutil::deck;
        let g = build(&json!({})).unwrap().create([deck(8, 1), deck(8, 2)], 1).unwrap();
        let v = g.view(Viewer::Spectator);
        assert_eq!(v.mode, "draft");
        assert_eq!(v.extra["max_score"], 3);
        assert_eq!(v.extra["series"]["best_of"], 3);
    }
}
