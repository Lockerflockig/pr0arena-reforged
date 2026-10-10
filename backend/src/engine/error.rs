use thiserror::Error;

/// Regelverstoß – die Meldung geht direkt an den Spieler.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum RuleError {
    #[error("Das Spiel ist bereits beendet")]
    GameOver,
    #[error("Du bist nicht am Zug")]
    NotYourTurn,
    #[error("Diese Aktion ist gerade nicht erlaubt")]
    ActionNotAllowed,
    #[error("Diese Karte hast du nicht auf der Hand")]
    CardNotInHand,
    #[error("Die Karte hat die Eigenschaft „{0}“ nicht")]
    UnknownStat(String),
    #[error("Karte doppelt ausgewählt")]
    DuplicateCard,
    #[error("Unbekannte Fähigkeit „{0}“")]
    UnknownAbility(String),
    #[error("Nicht genug Energie")]
    NotEnoughEnergy,
    #[error("Diese Fähigkeit hast du in dieser Runde schon eingesetzt")]
    AlreadyUsed,
}

#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum SetupError {
    #[error("Deck von Spieler {0} ist leer")]
    EmptyDeck(usize),
    #[error("Ungültige Modus-Konfiguration: {0}")]
    InvalidConfig(String),
}
