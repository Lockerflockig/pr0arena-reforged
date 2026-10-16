use serde::{Deserialize, Serialize};

use super::seat::Seat;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, ts_rs::TS)]
#[serde(rename_all = "snake_case")]
pub enum EndReason {
    /// Punktelimit erreicht
    ScoreReached,
    /// Ein Spieler hat keine Karten mehr
    OutOfCards,
    /// Rundenlimit erreicht
    RoundLimit,
    /// Spieler hat aufgegeben
    Forfeit,
    /// Spieler war zu lange getrennt
    Disconnect,
    /// Spieler hat zu lange nichts getan
    Inactivity,
    /// Spiel wurde abgebrochen (Admin, Serverfehler) – ohne Wertung
    Aborted,
    /// Vom Admin mit Ergebnis beendet (Testserver) – ein Sieg wird gewertet
    Admin,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, ts_rs::TS)]
pub struct Outcome {
    /// `None` = Unentschieden bzw. keine Wertung
    pub winner: Option<Seat>,
    pub reason: EndReason,
}

/// Spielende von Hand (Admin-API und Dev-Panel)
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AdminResult {
    /// ohne Wertung
    Abort,
    /// Unentschieden (wird wie jedes Unentschieden nicht gemeldet)
    Draw,
    /// Sieg für Sitzplatz 0 bzw. 1 (wird gewertet)
    Win0,
    Win1,
}

impl AdminResult {
    pub fn outcome(self) -> Outcome {
        match self {
            AdminResult::Abort => Outcome::draw(EndReason::Aborted),
            AdminResult::Draw => Outcome::draw(EndReason::Admin),
            AdminResult::Win0 => Outcome::win(Seat::One, EndReason::Admin),
            AdminResult::Win1 => Outcome::win(Seat::Two, EndReason::Admin),
        }
    }

    /// Fürs Änderungsprotokoll
    pub fn label(self) -> &'static str {
        match self {
            AdminResult::Abort => "abgebrochen (ohne Wertung)",
            AdminResult::Draw => "Unentschieden",
            AdminResult::Win0 => "Sieg für Platz 1",
            AdminResult::Win1 => "Sieg für Platz 2",
        }
    }
}

impl Outcome {
    pub fn win(seat: Seat, reason: EndReason) -> Self {
        Self { winner: Some(seat), reason }
    }

    pub fn draw(reason: EndReason) -> Self {
        Self { winner: None, reason }
    }

    /// Ergebnis nach Punkten; Gleichstand = Unentschieden
    pub fn by_score(scores: [u32; 2], reason: EndReason) -> Self {
        use std::cmp::Ordering::*;
        match scores[0].cmp(&scores[1]) {
            Greater => Self::win(Seat::One, reason),
            Less => Self::win(Seat::Two, reason),
            Equal => Self::draw(reason),
        }
    }
}
