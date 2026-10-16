//! Reine Spiellogik: kein Netzwerk, keine API, keine Uhr.
//! Alles hier ist deterministisch (Seed) und per Unit-Test prüfbar.

pub mod action;
pub mod card;
pub mod error;
pub mod event;
pub mod game;
pub mod outcome;
pub mod seat;
pub mod table;
pub mod view;

#[cfg(test)]
pub mod testutil;

pub use action::{Action, AllowedAction};
pub use card::{Card, CardId, CardTemplate, Stat};
pub use error::{RuleError, SetupError};
pub use event::Event;
pub use game::{Game, GameMode, ModeInfo};
pub use outcome::{AdminResult, EndReason, Outcome};
pub use seat::Seat;
pub use view::{GameView, Phase, PlayerView, RoundRecord, Viewer};
