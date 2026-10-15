use serde::Serialize;

use super::card::Card;
use super::outcome::Outcome;
use super::seat::Seat;

/// Ereignisse dienen nur der Animation im Frontend – die Wahrheit steht in der View.
///
/// Regel: Events gehen unverändert an alle Teilnehmer und dürfen daher
/// **nur öffentliche Informationen** enthalten (keine verdeckten Karten).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ts_rs::TS)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Event {
    Mulliganed {
        seat: Seat,
        count: usize,
    },
    TurnStarted {
        seat: Seat,
        round: u32,
    },
    /// Angreifer hat Karte + Eigenschaft gewählt; die Karte ist ab jetzt offen
    Attacked {
        seat: Seat,
        card: Card,
        stat: String,
    },
    /// Kampf aufgelöst; `cards` und `values` sind nach Sitzplatz indiziert.
    /// `values` enthalten bereits alle Boni.
    Battle {
        attacker: Seat,
        stat: String,
        cards: [Card; 2],
        values: [u32; 2],
        winner: Option<Seat>,
        /// Gewinner bekommt keinen Punkt (z.B. Chaos-Schild)
        #[serde(skip_serializing_if = "std::ops::Not::not")]
        #[ts(optional, as = "Option<bool>")]
        blocked: bool,
    },
    /// Fähigkeit eingesetzt (z.B. Chaos: overload, shield, scan)
    AbilityUsed {
        seat: Seat,
        ability: String,
    },
    CardsDrawn {
        seat: Seat,
        count: usize,
    },
    GameOver {
        outcome: Outcome,
    },
}
