//! Fehler für den Spieler: stabiler Code, den das Frontend in die Sprache des Spielers übersetzt,
//! plus deutscher Text (Rückfall für alte Clients, Logs, Tests). Platzhalter wie Kartennamen als Parameter.

use std::collections::BTreeMap;
use std::fmt;

use serde::Serialize;

use crate::engine::{RuleError, SetupError};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, ts_rs::TS)]
pub struct UserError {
    pub code: &'static str,
    pub message: String,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    #[ts(optional, as = "Option<BTreeMap<String, String>>")]
    pub params: BTreeMap<&'static str, String>,
    /// Ursache, z.B. warum ein Spiel nicht starten konnte
    #[serde(skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub cause: Option<Box<UserError>>,
}

impl UserError {
    pub fn new(code: &'static str, message: impl Into<String>) -> Self {
        Self { code, message: message.into(), params: BTreeMap::new(), cause: None }
    }

    pub fn with(mut self, key: &'static str, value: impl ToString) -> Self {
        self.params.insert(key, value.to_string());
        self
    }

    pub fn because(mut self, cause: UserError) -> Self {
        self.message = format!("{}: {}", self.message, cause.message);
        self.cause = Some(Box::new(cause));
        self
    }
}

impl fmt::Display for UserError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.message)
    }
}

impl From<RuleError> for UserError {
    fn from(e: RuleError) -> Self {
        let message = e.to_string();
        match e {
            RuleError::GameOver => Self::new("game_over", message),
            RuleError::NotYourTurn => Self::new("not_your_turn", message),
            RuleError::ActionNotAllowed => Self::new("action_not_allowed", message),
            RuleError::CardNotInHand => Self::new("card_not_in_hand", message),
            RuleError::UnknownStat(s) => Self::new("unknown_stat", message).with("stat", s),
            RuleError::DuplicateCard => Self::new("duplicate_card", message),
            RuleError::UnknownAbility(a) => Self::new("unknown_ability", message).with("ability", a),
            RuleError::NotEnoughEnergy => Self::new("not_enough_energy", message),
            RuleError::AlreadyUsed => Self::new("ability_already_used", message),
        }
    }
}

impl From<SetupError> for UserError {
    fn from(e: SetupError) -> Self {
        let message = e.to_string();
        match e {
            SetupError::EmptyDeck(p) => Self::new("empty_deck", message).with("player", p),
            SetupError::InvalidConfig(d) => Self::new("invalid_mode_config", message).with("detail", d),
        }
    }
}
