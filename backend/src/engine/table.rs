//! Gemeinsame Bausteine für alle Modi: Karten, Hand, Deck, Punkte, Zug, Protokoll.
//! Ein Modus hält einen `Table` und ergänzt nur seine eigenen Regeln.

use std::collections::{HashSet, VecDeque};

use rand::rngs::StdRng;
use rand::seq::SliceRandom;
use rand::{Rng, SeedableRng};

use super::card::{Card, CardId, CardTemplate};
use super::error::{RuleError, SetupError};
use super::event::Event;
use super::outcome::Outcome;
use super::seat::Seat;
use super::view::{Phase, PlayerView, RoundRecord, Viewer};

#[derive(Debug, Clone, Default)]
pub struct Side {
    pub hand: Vec<Card>,
    /// Vorne = oberste Karte
    pub deck: VecDeque<Card>,
    pub score: u32,
    pub played: Option<Card>,
    pub done: bool,
}

#[derive(Debug, Clone)]
pub struct Table {
    pub sides: [Side; 2],
    pub phase: Phase,
    pub turn: Seat,
    pub round: u32,
    pub stat: Option<String>,
    pub log: Vec<RoundRecord>,
    pub outcome: Option<Outcome>,
    pub rng: StdRng,
}

impl Table {
    /// Vergibt zufällige Karten-IDs, mischt beide Decks und lost den Startspieler aus.
    pub fn new(decks: [Vec<CardTemplate>; 2], seed: u64, phase: Phase) -> Result<Self, SetupError> {
        for (i, deck) in decks.iter().enumerate() {
            if deck.is_empty() {
                return Err(SetupError::EmptyDeck(i));
            }
        }

        let mut rng = StdRng::seed_from_u64(seed);
        let mut used = HashSet::new();
        let [d1, d2] = decks;
        let mut sides = [Side::default(), Side::default()];

        for (side, deck) in sides.iter_mut().zip([d1, d2]) {
            let mut cards: Vec<Card> = deck
                .into_iter()
                .map(|t| {
                    let id = loop {
                        let id = CardId(rng.r#gen());
                        if used.insert(id) {
                            break id;
                        }
                    };
                    t.into_card(id)
                })
                .collect();
            cards.shuffle(&mut rng);
            side.deck = cards.into();
        }

        let turn = if rng.gen_bool(0.5) { Seat::One } else { Seat::Two };

        Ok(Self {
            sides,
            phase,
            turn,
            round: 1,
            stat: None,
            log: Vec::new(),
            outcome: None,
            rng,
        })
    }

    pub fn side(&self, seat: Seat) -> &Side {
        &self.sides[seat.index()]
    }

    pub fn side_mut(&mut self, seat: Seat) -> &mut Side {
        &mut self.sides[seat.index()]
    }

    pub fn scores(&self) -> [u32; 2] {
        [self.sides[0].score, self.sides[1].score]
    }

    pub fn ensure_running(&self) -> Result<(), RuleError> {
        if self.outcome.is_some() {
            Err(RuleError::GameOver)
        } else {
            Ok(())
        }
    }

    pub fn ensure_phase(&self, phase: Phase) -> Result<(), RuleError> {
        if self.phase != phase {
            Err(RuleError::ActionNotAllowed)
        } else {
            Ok(())
        }
    }

    pub fn ensure_turn(&self, seat: Seat) -> Result<(), RuleError> {
        if self.turn != seat {
            Err(RuleError::NotYourTurn)
        } else {
            Ok(())
        }
    }

    pub fn hand_contains(&self, seat: Seat, id: CardId) -> bool {
        self.side(seat).hand.iter().any(|c| c.id == id)
    }

    pub fn card_in_hand(&self, seat: Seat, id: CardId) -> Result<&Card, RuleError> {
        self.side(seat)
            .hand
            .iter()
            .find(|c| c.id == id)
            .ok_or(RuleError::CardNotInHand)
    }

    pub fn take_from_hand(&mut self, seat: Seat, id: CardId) -> Result<Card, RuleError> {
        let hand = &mut self.side_mut(seat).hand;
        let pos = hand.iter().position(|c| c.id == id).ok_or(RuleError::CardNotInHand)?;
        Ok(hand.remove(pos))
    }

    /// Zieht bis zu `n` Karten; gibt die tatsächliche Anzahl zurück.
    pub fn draw(&mut self, seat: Seat, n: usize) -> usize {
        let side = self.side_mut(seat);
        let mut drawn = 0;
        while drawn < n {
            match side.deck.pop_front() {
                Some(card) => {
                    side.hand.push(card);
                    drawn += 1;
                }
                None => break,
            }
        }
        drawn
    }

    /// Zieht für beide Spieler und erzeugt die passenden Events.
    pub fn draw_both(&mut self, n: usize, events: &mut Vec<Event>) {
        for seat in Seat::BOTH {
            let count = self.draw(seat, n);
            if count > 0 {
                events.push(Event::CardsDrawn { seat, count });
            }
        }
    }

    pub fn shuffle_deck(&mut self, seat: Seat) {
        let Table { sides, rng, .. } = self;
        sides[seat.index()].deck.make_contiguous().shuffle(rng);
    }

    pub fn has_cards(&self, seat: Seat) -> bool {
        let side = self.side(seat);
        !side.hand.is_empty() || !side.deck.is_empty()
    }

    pub fn start_turn(&mut self, seat: Seat, events: &mut Vec<Event>) {
        self.turn = seat;
        self.phase = Phase::Attack;
        self.stat = None;
        events.push(Event::TurnStarted { seat, round: self.round });
    }

    /// Beendet das Spiel. Weitere Aufrufe ändern nichts (erstes Ergebnis gilt).
    pub fn finish(&mut self, outcome: Outcome) -> Vec<Event> {
        if self.outcome.is_some() {
            return Vec::new();
        }
        self.outcome = Some(outcome);
        self.phase = Phase::Finished;
        vec![Event::GameOver { outcome }]
    }

    pub fn player_view(&self, seat: Seat, viewer: Viewer) -> PlayerView {
        let side = self.side(seat);
        PlayerView {
            hand: viewer.may_see_hand_of(seat).then(|| side.hand.clone()),
            hand_count: side.hand.len(),
            deck_count: side.deck.len(),
            score: side.score,
            played: side.played.clone(),
            done: side.done,
        }
    }

    pub fn player_views(&self, viewer: Viewer) -> [PlayerView; 2] {
        [self.player_view(Seat::One, viewer), self.player_view(Seat::Two, viewer)]
    }

    /// Gesamtzahl aller Karten im Spiel (für Tests: es darf keine verloren gehen).
    #[cfg(test)]
    pub fn card_count(&self) -> usize {
        self.sides
            .iter()
            .map(|s| s.hand.len() + s.deck.len() + s.played.iter().count())
            .sum()
    }
}

/// Vergleicht zwei Werte; `None` = Gleichstand.
pub fn compare(values: [u32; 2]) -> Option<Seat> {
    use std::cmp::Ordering::*;
    match values[0].cmp(&values[1]) {
        Greater => Some(Seat::One),
        Less => Some(Seat::Two),
        Equal => None,
    }
}
