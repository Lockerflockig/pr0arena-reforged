//! Hilfsfunktionen für Tests.

use rand::Rng;
use rand::seq::{IteratorRandom, SliceRandom};

use super::{Action, AllowedAction, CardTemplate, GameView, Stat};

pub const STATS: usize = 3;

pub fn stat_name(i: usize) -> String {
    format!("Stat{i}")
}

/// Karte, bei der alle Eigenschaften denselben Wert haben.
pub fn card(base_card_id: u32, value: u32) -> CardTemplate {
    CardTemplate {
        base_card_id,
        name: format!("Karte {base_card_id}"),
        image_url: String::new(),
        stats: (0..STATS).map(|i| Stat { name: stat_name(i), value }).collect(),
        set: None,
    }
}

/// Deck mit unterschiedlichen, reproduzierbaren Werten.
pub fn deck(n: u32, salt: u32) -> Vec<CardTemplate> {
    (0..n)
        .map(|i| {
            let mut c = card(salt * 1000 + i, 0);
            for (k, s) in c.stats.iter_mut().enumerate() {
                s.value = (i * 37 + salt * 11 + k as u32 * 23) % 100;
            }
            c
        })
        .collect()
}

/// Mal eine Fähigkeit, mal keine
fn maybe(abilities: &[String], rng: &mut impl Rng) -> Option<String> {
    if rng.gen_bool(0.5) { abilities.choose(rng).cloned() } else { None }
}

/// Wählt eine zufällige erlaubte Aktion – nur auf Basis der eigenen View
/// (so wie es ein Client oder Bot auch müsste).
pub fn random_action(view: &GameView, rng: &mut impl Rng) -> Option<Action> {
    let me = view.you?;
    let hand = view.players[me.index()].hand.as_ref()?;
    match view.allowed.choose(rng)? {
        AllowedAction::Mulligan { card_ids } => {
            let n = rng.gen_range(0..=card_ids.len());
            Some(Action::Mulligan { card_ids: card_ids.choose_multiple(rng, n).copied().collect() })
        }
        AllowedAction::Attack { card_ids, abilities } => {
            let id = *card_ids.choose(rng)?;
            let card = hand.iter().find(|c| c.id == id)?;
            let stat = card.stats.iter().choose(rng)?.name.clone();
            Some(Action::Attack { card_id: id, stat, ability: maybe(abilities, rng) })
        }
        AllowedAction::Defend { card_ids, abilities } => {
            Some(Action::Defend { card_id: *card_ids.choose(rng)?, ability: maybe(abilities, rng) })
        }
        AllowedAction::ChooseStat { stats } => Some(Action::ChooseStat { stat: stats.choose(rng)?.clone() }),
        AllowedAction::Special { name } => Some(Action::Special { name: name.clone() }),
    }
}
