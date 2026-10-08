//! Einfacher Bot. Er bekommt dieselbe gefilterte View wie ein menschlicher Spieler
//! und kann daher nicht schummeln. Funktioniert in jedem Modus, der die
//! Standard-Aktionen verwendet.

use crate::engine::{Action, AllowedAction, Card, GameView};

/// Unter diesem Bestwert wird eine Karte beim Mulligan getauscht.
const MULLIGAN_THRESHOLD: u32 = 45;

pub fn choose(view: &GameView) -> Option<Action> {
    let me = view.you?;
    let hand = view.players[me.index()].hand.as_deref().unwrap_or(&[]);
    let find = |id| hand.iter().find(|c: &&Card| c.id == id);

    match view.allowed.first()? {
        AllowedAction::Mulligan { card_ids } => Some(Action::Mulligan {
            card_ids: card_ids
                .iter()
                .copied()
                .filter(|id| find(*id).is_some_and(|c| best_stat(c).1 < MULLIGAN_THRESHOLD))
                .collect(),
        }),

        // Stärkste Eigenschaft der stärksten Karte
        AllowedAction::Attack { card_ids } => {
            let card = card_ids.iter().filter_map(|id| find(*id)).max_by_key(|c| best_stat(c).1)?;
            Some(Action::Attack { card_id: card.id, stat: best_stat(card).0 })
        }

        // Knappster Sieg; sonst die schwächste Karte opfern
        AllowedAction::Defend { card_ids } => {
            let stat = view.stat.as_deref()?;
            let attacker = view.players[me.other().index()].played.as_ref()?;
            let to_beat = attacker.stat(stat).unwrap_or(0);
            let value = |c: &Card| c.stat(stat).unwrap_or(0);
            let candidates: Vec<&Card> = card_ids.iter().filter_map(|id| find(*id)).collect();
            let card = candidates
                .iter()
                .filter(|c| value(c) > to_beat)
                .min_by_key(|c| value(c))
                .or_else(|| candidates.iter().min_by_key(|c| value(c)))?;
            Some(Action::Defend { card_id: card.id })
        }

        AllowedAction::ChooseStat { stats } => {
            let card = hand.first()?;
            let stat = stats.iter().max_by_key(|s| card.stat(s).unwrap_or(0))?;
            Some(Action::ChooseStat { stat: stat.clone() })
        }
    }
}

fn best_stat(card: &Card) -> (String, u32) {
    card.stats
        .iter()
        .max_by_key(|s| s.value)
        .map(|s| (s.name.clone(), s.value))
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::testutil::deck;
    use crate::engine::{Seat, Viewer};
    use crate::modes::Registry;

    /// Bot gegen Bot muss in jedem Modus jedes Spiel zu Ende bringen.
    #[test]
    fn bot_vs_bot_finishes_every_mode() {
        let reg = Registry::from_config(&Default::default()).unwrap();
        for info in reg.list() {
            for seed in 0..50 {
                let mut game = reg.get(info.id).unwrap().create([deck(15, 3), deck(15, 4)], seed).unwrap();
                let mut steps = 0;
                while game.outcome().is_none() {
                    steps += 1;
                    assert!(steps < 1_000, "{}: Bot-Spiel {seed} endet nicht", info.id);
                    let mut acted = false;
                    for seat in Seat::BOTH {
                        if let Some(action) = choose(&game.view(Viewer::Player(seat))) {
                            game.apply(seat, action).unwrap_or_else(|e| panic!("{}: Bot-Aktion ungültig: {e}", info.id));
                            acted = true;
                            break;
                        }
                    }
                    assert!(acted, "{}: kein Bot konnte handeln", info.id);
                }
            }
        }
    }
}
