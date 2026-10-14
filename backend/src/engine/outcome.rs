use serde::Serialize;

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
