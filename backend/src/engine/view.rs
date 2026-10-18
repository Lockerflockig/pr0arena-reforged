use serde::Serialize;

use super::action::AllowedAction;
use super::card::Card;
use super::outcome::Outcome;
use super::seat::Seat;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, ts_rs::TS)]
#[serde(rename_all = "snake_case")]
pub enum Phase {
    /// Starthand tauschen
    Mulligan,
    /// Spieler am Zug wählt Karte/Eigenschaft
    Attack,
    /// Gegner kontert
    Defend,
    /// Stechen (Draft): beide wählen geheim eine Karte, die Eigenschaft wird ausgelost
    Duel,
    Finished,
}

/// Für wen eine View gebaut wird.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Viewer {
    Player(Seat),
    Spectator,
}

impl Viewer {
    /// Darf dieser Betrachter die verdeckten Karten von `owner` sehen?
    pub fn may_see_hand_of(self, owner: Seat) -> bool {
        match self {
            Viewer::Player(seat) => seat == owner,
            // Entscheidung A: Zuschauer sehen alles. Eine spätere Spieler-Einstellung
            // „Karten vor Zuschauern verbergen“ greift genau hier.
            Viewer::Spectator => true,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, ts_rs::TS)]
pub struct PlayerView {
    /// `None` = verdeckt, dann gilt nur `hand_count`
    pub hand: Option<Vec<Card>>,
    pub hand_count: usize,
    pub deck_count: usize,
    pub score: u32,
    /// Offen ausgespielte Karte dieser Runde
    pub played: Option<Card>,
    /// Spieler hat in der aktuellen Phase nichts mehr zu tun (z.B. Mulligan fertig)
    pub done: bool,
}

/// Eintrag im Rundenprotokoll (öffentlich).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ts_rs::TS)]
pub struct RoundRecord {
    pub round: u32,
    pub attacker: Seat,
    pub stat: String,
    /// `base_card_id` der beiden Karten, nach Sitzplatz
    pub base_card_ids: [u32; 2],
    pub values: [u32; 2],
    pub winner: Option<Seat>,
    /// Gewinner bekam keinen Punkt (z.B. Chaos-Schild)
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    #[ts(optional, as = "Option<bool>")]
    pub blocked: bool,
}

/// Komplette Sicht eines Teilnehmers auf das Spiel. Enthält niemals Karten,
/// die der Betrachter nicht sehen darf.
#[derive(Debug, Clone, PartialEq, Serialize, ts_rs::TS)]
pub struct GameView {
    pub mode: String,
    pub phase: Phase,
    pub round: u32,
    pub turn: Seat,
    /// Eigener Sitzplatz; `None` für Zuschauer
    pub you: Option<Seat>,
    pub players: [PlayerView; 2],
    /// Eigenschaft, die in dieser Runde angesagt wurde
    pub stat: Option<String>,
    pub allowed: Vec<AllowedAction>,
    pub log: Vec<RoundRecord>,
    pub outcome: Option<Outcome>,
    /// Modusspezifische Zusatzinfos (öffentlich)
    #[ts(type = "Record<string, unknown>")]
    pub extra: serde_json::Value,
}
