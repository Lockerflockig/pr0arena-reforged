use serde::Serialize;

use super::action::Action;
use super::card::{Card, CardTemplate};
use super::error::{RuleError, SetupError};
use super::event::Event;
use super::outcome::Outcome;
use super::seat::Seat;
use super::view::{GameView, RoundRecord, Viewer};

/// Ein laufendes Spiel eines bestimmten Modus. Rein synchron, kein IO –
/// Netzwerk, Timer und API-Aufrufe erledigt der GameActor drumherum.
pub trait Game: Send {
    /// Führt eine Spieleraktion aus. Bei `Err` bleibt der Zustand unverändert.
    fn apply(&mut self, seat: Seat, action: Action) -> Result<Vec<Event>, RuleError>;

    /// Sicht eines Teilnehmers – enthält nur, was dieser sehen darf.
    fn view(&self, viewer: Viewer) -> GameView;

    /// Ergebnis, sobald das Spiel beendet ist.
    fn outcome(&self) -> Option<Outcome>;

    /// Erzwingt ein Spielende (Aufgabe, Disconnect, Admin). Ist das Spiel schon
    /// beendet, passiert nichts.
    fn finish(&mut self, outcome: Outcome) -> Vec<Event>;

    /// Punktestand für die Ergebnismeldung.
    fn scores(&self) -> [u32; 2];

    fn log(&self) -> &[RoundRecord];

    /// Dev-Panel: laufendes Teilspiel sofort ins Stechen schicken. Nur Serien können das.
    fn force_tiebreak(&mut self) -> bool {
        false
    }

    /// Die nächsten `n` Karten im Deck von `seat`. Nur für die schummelnde Test-KI
    /// (`bots.cheat`), geht nie an einen Client.
    fn peek_deck(&self, _seat: Seat, _n: usize) -> Vec<Card> {
        Vec::new()
    }
}

/// Beschreibung eines Modus für die Lobby.
#[derive(Debug, Clone, Serialize, ts_rs::TS)]
pub struct ModeInfo {
    pub id: &'static str,
    pub name: &'static str,
    pub description: &'static str,
}

/// Ein Spielmodus erzeugt neue Spiele. Implementierungen liegen in `crate::modes`.
pub trait GameMode: Send + Sync {
    fn info(&self) -> ModeInfo;

    fn create(&self, decks: [Vec<CardTemplate>; 2], seed: u64) -> Result<Box<dyn Game>, SetupError>;

    /// Wie `create`, aber `starter` fängt an (Serie: Verlierer des letzten Spiels). `None` = Los.
    /// Modi ohne eigene Umsetzung losen weiter aus.
    fn create_starting(&self, decks: [Vec<CardTemplate>; 2], seed: u64, starter: Option<Seat>) -> Result<Box<dyn Game>, SetupError> {
        let _ = starter;
        self.create(decks, seed)
    }
}
