//! Einfacher Bot. Er bekommt dieselbe gefilterte View wie ein menschlicher Spieler
//! und kann daher nicht schummeln. Funktioniert in jedem Modus, der die
//! Standard-Aktionen verwendet; Chaos-Fähigkeiten nutzt er, wenn sie angeboten werden.

use serde_json::Value;

use crate::engine::{Action, AllowedAction, Card, GameView};

/// Unter diesem Bestwert wird eine Karte beim Mulligan getauscht.
const MULLIGAN_THRESHOLD: u32 = 45;
// Chaos: Energie zuerst für Überladung/Schild aufheben – Scan nur bei voller Energie (siehe `choose`)

const SCAN: &str = "scan";
const OVERLOAD: &str = "overload";
const SHIELD: &str = "shield";
const EXPEDITION: &str = "expedition";

fn num(v: &Value) -> u32 {
    v.as_u64().unwrap_or(0) as u32
}

pub fn choose(view: &GameView) -> Option<Action> {
    let me = view.you?;
    let opp = me.other();
    let hand = view.players[me.index()].hand.as_deref().unwrap_or(&[]);
    // Nur sichtbar, wenn der Modus es erlaubt (Chaos-Scan)
    let opp_hand = view.players[opp.index()].hand.as_deref();
    let find = |id| hand.iter().find(|c: &&Card| c.id == id);

    let energy = num(&view.extra["energy"][me.index()]);
    let max_energy = num(&view.extra["max_energy"]);
    let bonus = num(&view.extra["overload_bonus"]);
    let has = |list: &[String], a: &str| list.iter().any(|x| x == a);

    // Chaos-Expedition: Glücksspiel – lohnt sich vor allem im Rückstand
    let behind = view.players[me.index()].score < view.players[opp.index()].score;
    let can_expedition = view.allowed.iter().any(|a| matches!(a, AllowedAction::Special { name } if name == EXPEDITION));
    if can_expedition && behind {
        return Some(Action::Special { name: EXPEDITION.into() });
    }

    let can_scan = view.allowed.iter().any(|a| matches!(a, AllowedAction::Special { name } if name == SCAN));
    if can_scan && max_energy > 0 && energy >= max_energy && opp_hand.is_none() {
        return Some(Action::Special { name: SCAN.into() });
    }

    let main = view
        .allowed
        .iter()
        .find(|a| !matches!(a, AllowedAction::Special { .. }))
        .or(view.allowed.first())?;

    match main {
        AllowedAction::Mulligan { card_ids } => Some(Action::Mulligan {
            card_ids: card_ids
                .iter()
                .copied()
                .filter(|id| find(*id).is_some_and(|c| best_stat(c).1 < MULLIGAN_THRESHOLD))
                .collect(),
        }),

        AllowedAction::Attack { card_ids, abilities } => {
            let cards: Vec<&Card> = card_ids.iter().filter_map(|id| find(*id)).collect();
            match opp_hand {
                // Gegnerhand bekannt: Karte + Eigenschaft mit dem größten Vorsprung
                Some(oh) => {
                    let (card, stat, margin) = cards
                        .iter()
                        .flat_map(|c| c.stats.iter().map(move |s| (*c, s)))
                        .map(|(c, s)| {
                            let best_opp = oh.iter().map(|o| o.stat(&s.name).unwrap_or(0)).max().unwrap_or(0);
                            (c, s.name.clone(), s.value as i64 - best_opp as i64)
                        })
                        .max_by_key(|(_, _, m)| *m)?;
                    let ability = if margin <= 0 && margin + bonus as i64 > 0 && has(abilities, OVERLOAD) {
                        Some(OVERLOAD.to_string())
                    } else if margin <= 0 && has(abilities, SHIELD) {
                        Some(SHIELD.to_string())
                    } else {
                        None
                    };
                    Some(Action::Attack { card_id: card.id, stat, ability })
                }
                // Sonst: stärkste Eigenschaft der stärksten Karte
                None => {
                    let card = cards.into_iter().max_by_key(|c| best_stat(c).1)?;
                    // Volle Energie nicht verfallen lassen
                    let ability = (energy >= max_energy && max_energy > 0 && has(abilities, OVERLOAD)).then(|| OVERLOAD.to_string());
                    Some(Action::Attack { card_id: card.id, stat: best_stat(card).0, ability })
                }
            }
        }

        // Knappster Sieg; sonst Überladung, Schild oder schwächste Karte opfern
        AllowedAction::Defend { card_ids, abilities } => {
            let stat = view.stat.as_deref()?;
            let attacker = view.players[opp.index()].played.as_ref()?;
            let attacker_overloaded = view.extra["used"][opp.index()] == OVERLOAD;
            let to_beat = attacker.stat(stat).unwrap_or(0) + if attacker_overloaded { bonus } else { 0 };
            let to_beat = to_beat.min(99);
            let value = |c: &Card| c.stat(stat).unwrap_or(0);
            let candidates: Vec<&Card> = card_ids.iter().filter_map(|id| find(*id)).collect();

            if let Some(c) = candidates.iter().filter(|c| value(c) > to_beat).min_by_key(|c| value(c)) {
                return Some(Action::Defend { card_id: c.id, ability: None });
            }
            if has(abilities, OVERLOAD)
                && let Some(c) = candidates.iter().filter(|c| (value(c) + bonus).min(99) > to_beat).min_by_key(|c| value(c))
            {
                return Some(Action::Defend { card_id: c.id, ability: Some(OVERLOAD.into()) });
            }
            let weakest = candidates.iter().min_by_key(|c| value(c))?;
            let ability = has(abilities, SHIELD).then(|| SHIELD.to_string());
            Some(Action::Defend { card_id: weakest.id, ability })
        }

        AllowedAction::ChooseStat { stats } => {
            let card = hand.first()?;
            let stat = stats.iter().max_by_key(|s| card.stat(s).unwrap_or(0))?;
            Some(Action::ChooseStat { stat: stat.clone() })
        }

        AllowedAction::Special { name } => Some(Action::Special { name: name.clone() }),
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
                            game.apply(seat, action.clone())
                                .unwrap_or_else(|e| panic!("{}: Bot-Aktion {action:?} ungültig: {e}", info.id));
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
