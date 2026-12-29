//! Einfacher Bot. Er bekommt dieselbe gefilterte View wie ein menschlicher Spieler
//! und kann daher nicht schummeln. Funktioniert in jedem Modus, der die
//! Standard-Aktionen verwendet; Chaos-Fähigkeiten nutzt er, wenn sie angeboten werden.
//!
//! Ausnahme zum Testen: Mit `bots.cheat` (Dev-Panel) bekommt die KI `cheat_view` – zusätzlich
//! die Gegnerhand und die nächsten Karten beider Decks. Spieler mit verpasstem Zug schummeln nie.

use std::collections::HashMap;

use serde_json::Value;

use crate::api::types::GameResult;
use crate::engine::{Action, AllowedAction, Card, Game, GameView, Seat, Viewer};

/// Unter diesem Bestwert wird eine Karte beim Mulligan getauscht.
const MULLIGAN_THRESHOLD: u32 = 45;
// Chaos (Rapidfire nur Angriff, Schild nur Konter):
// - Scan, wenn danach noch Rapidfire bezahlbar ist (oder die Energie voll ist)
// - Rapidfire im Angriff, wenn man hinten liegt, die Energie voll ist oder danach noch ein Schild bezahlbar bleibt
// - Schild nur, wenn der Punkt zählt (Matchball, Gegner führt) oder die Energie sonst verfällt

const SCAN: &str = "scan";
const OVERLOAD: &str = "overload";
const SHIELD: &str = "shield";

fn num(v: &Value) -> u32 {
    v.as_u64().unwrap_or(0) as u32
}

/// Wie viele kommende Deckkarten die schummelnde KI sieht
const CHEAT_PEEK: usize = 3;

/// Sicht der schummelnden Test-KI: eigene Sicht plus Gegnerhand und die nächsten Karten beider Decks
pub fn cheat_view(game: &dyn Game, seat: Seat) -> GameView {
    let mut view = game.view(Viewer::Player(seat));
    let opp = seat.other();
    view.players[opp.index()].hand = game.view(Viewer::Spectator).players[opp.index()].hand.clone();
    if !view.extra.is_object() {
        view.extra = Value::Object(Default::default());
    }
    view.extra["cheat"] = Value::Bool(true);
    view.extra["opp_next"] = serde_json::to_value(game.peek_deck(opp, CHEAT_PEEK)).unwrap_or_default();
    view.extra["my_next"] = serde_json::to_value(game.peek_deck(seat, CHEAT_PEEK)).unwrap_or_default();
    view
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
    let cost = |a: &str| num(&view.extra["costs"][a]);
    let full = max_energy > 0 && energy >= max_energy;
    let has = |list: &[String], a: &str| list.iter().any(|x| x == a);
    let (my_score, opp_score) = (view.players[me.index()].score, view.players[opp.index()].score);
    let max_score = num(&view.extra["max_score"]);

    let can_scan = view.allowed.iter().any(|a| matches!(a, AllowedAction::Special { name } if name == SCAN));
    if can_scan && opp_hand.is_none() && (full || energy >= cost(SCAN) + cost(OVERLOAD)) {
        return Some(Action::Special { name: SCAN.into() });
    }

    let main = view.allowed.iter().find(|a| !matches!(a, AllowedAction::Special { .. })).or(view.allowed.first())?;

    match main {
        AllowedAction::Mulligan { card_ids } => Some(Action::Mulligan {
            card_ids: card_ids.iter().copied().filter(|id| find(*id).is_some_and(|c| best_stat(c).1 < MULLIGAN_THRESHOLD)).collect(),
        }),

        AllowedAction::Attack { card_ids, abilities } => {
            let cards: Vec<&Card> = card_ids.iter().filter_map(|id| find(*id)).collect();
            match opp_hand {
                // Gegnerhand bekannt: Karte + Eigenschaft mit dem größten Vorsprung
                Some(oh) => {
                    let options: Vec<(&Card, String, u32, u32)> = cards
                        .iter()
                        .flat_map(|c| c.stats.iter().map(move |s| (*c, s)))
                        .map(|(c, s)| {
                            let best_opp = oh.iter().map(|o| o.stat(&s.name).unwrap_or(0)).max().unwrap_or(0);
                            (c, s.name.clone(), s.value, best_opp)
                        })
                        .collect();
                    // Schummel-KI: sicherer Sieg mit der schwächsten Karte, die reicht (starke Karten aufheben)
                    let cheat_pick = (view.extra["cheat"] == true)
                        .then(|| {
                            options
                                .iter()
                                .filter(|(_, _, v, o)| v > o)
                                .min_by_key(|(c, _, v, o)| (best_stat(c).1, -(*v as i64 - *o as i64)))
                        })
                        .flatten();
                    let (card, stat, value, best_opp) =
                        cheat_pick.or_else(|| options.iter().max_by_key(|(_, _, v, o)| *v as i64 - *o as i64)).cloned()?;
                    // Rapidfire nur, wenn es aus einem Unentschieden/einer Niederlage einen Sieg macht –
                    // mit Obergrenze 99 (99 gegen 99 bleibt auch mit Bonus unentschieden)
                    let boosted = (value + bonus).min(99);
                    let ability = (value <= best_opp && boosted > best_opp && has(abilities, OVERLOAD)).then(|| OVERLOAD.to_string());
                    Some(Action::Attack { card_id: card.id, stat, ability })
                }
                // Sonst: stärkste Eigenschaft der stärksten Karte
                None => {
                    let card = cards.into_iter().max_by_key(|c| best_stat(c).1)?;
                    let (stat, value) = best_stat(card);
                    let keeps_shield = energy >= cost(OVERLOAD) + cost(SHIELD);
                    let ability = (has(abilities, OVERLOAD) && value < 99 && (my_score < opp_score || full || keeps_shield))
                        .then(|| OVERLOAD.to_string());
                    Some(Action::Attack { card_id: card.id, stat, ability })
                }
            }
        }

        // Knappster Sieg; sonst schwächste Karte opfern, mit Schild, wenn der Punkt zählt
        // Stechen (Eigenschaft wird erst danach ausgelost): Karte mit dem besten Durchschnitt
        AllowedAction::Defend { card_ids, .. } if view.stat.is_none() => {
            let avg = |c: &Card| c.stats.iter().map(|s| s.value).sum::<u32>() * 100 / c.stats.len().max(1) as u32;
            let card = card_ids.iter().filter_map(|id| find(*id)).max_by_key(|c| avg(c))?;
            Some(Action::Defend { card_id: card.id, ability: None })
        }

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
            let weakest = candidates.iter().min_by_key(|c| value(c))?;
            let point_matters = opp_score + 1 >= max_score || opp_score > my_score;
            let ability = (has(abilities, SHIELD) && (point_matters || full)).then(|| SHIELD.to_string());
            Some(Action::Defend { card_id: weakest.id, ability })
        }

        AllowedAction::ChooseStat { stats } => {
            let card = hand.first()?;
            // Karte des Gegners bekannt (nur Schummel-KI): größter Vorsprung statt höchster Wert
            let stat = match opp_hand.and_then(|h| h.first()) {
                Some(o) => stats.iter().max_by_key(|s| card.stat(s).unwrap_or(0) as i64 - o.stat(s).unwrap_or(0) as i64)?,
                None => stats.iter().max_by_key(|s| card.stat(s).unwrap_or(0))?,
            };
            Some(Action::ChooseStat { stat: stat.clone() })
        }

        AllowedAction::Special { name } => Some(Action::Special { name: name.clone() }),
    }
}

fn best_stat(card: &Card) -> (String, u32) {
    card.stats.iter().max_by_key(|s| s.value).map(|s| (s.name.clone(), s.value)).unwrap_or_default()
}

// ==================== Deckwahl der KI ====================

/// Aus so vielen der erfolgreichsten Decks wählt die KI zufällig.
pub const TOP_DECKS: usize = 5;
/// Ab so vielen Spielen zählt die Siegquote; Decks mit weniger Spielen kommen danach.
pub const MIN_GAMES: u32 = 5;

#[derive(Debug, Clone, PartialEq)]
pub struct DeckStats {
    pub deck_id: i64,
    pub owner_id: i64,
    pub owner_name: String,
    pub owner_avatar: String,
    pub wins: u32,
    pub losses: u32,
}

impl DeckStats {
    fn win_rate(&self) -> f64 {
        self.wins as f64 / (self.wins + self.losses).max(1) as f64
    }
}

/// Alle Decks aus der Historie, das erfolgreichste zuerst: Decks mit mindestens
/// `MIN_GAMES` Spielen nach Siegquote, dann nach Anzahl Siege.
pub fn rank_decks(results: &[GameResult]) -> Vec<DeckStats> {
    let mut by_deck: HashMap<i64, DeckStats> = HashMap::new();
    for r in results {
        let sides = [
            (r.winner_deck_id, r.winner_id, &r.winner_username, &r.winner_avatar, true),
            (r.loser_deck_id, r.loser_id, &r.loser_username, &r.loser_avatar, false),
        ];
        for (deck_id, owner_id, name, avatar, won) in sides {
            // Alte Einträge ohne Deck-ID überspringen
            if deck_id <= 0 {
                continue;
            }
            let s = by_deck.entry(deck_id).or_insert_with(|| DeckStats {
                deck_id,
                owner_id,
                owner_name: String::new(),
                owner_avatar: String::new(),
                wins: 0,
                losses: 0,
            });
            // Neuere Einträge haben den aktuelleren Namen/Avatar
            if let Some(n) = name.as_ref().filter(|n| !n.is_empty()) {
                s.owner_name = n.clone();
            }
            if let Some(a) = avatar.as_ref() {
                s.owner_avatar = a.clone();
            }
            if won {
                s.wins += 1;
            } else {
                s.losses += 1;
            }
        }
    }
    let mut ranked: Vec<DeckStats> = by_deck.into_values().collect();
    ranked.sort_by(|a, b| {
        let qualified = |d: &DeckStats| d.wins + d.losses >= MIN_GAMES;
        qualified(b)
            .cmp(&qualified(a))
            .then(b.win_rate().total_cmp(&a.win_rate()))
            .then(b.wins.cmp(&a.wins))
            .then(a.deck_id.cmp(&b.deck_id))
    });
    ranked
}

/// Die Top-Decks, die gegen `opponent` antreten dürfen (nicht seine eigenen).
pub fn top_decks_against(ranked: &[DeckStats], opponent: i64) -> Vec<&DeckStats> {
    ranked.iter().filter(|d| d.owner_id != opponent && !d.owner_name.is_empty()).take(TOP_DECKS).collect()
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
                            game.apply(seat, action.clone()).unwrap_or_else(|e| panic!("{}: Bot-Aktion {action:?} ungültig: {e}", info.id));
                            acted = true;
                            break;
                        }
                    }
                    assert!(acted, "{}: kein Bot konnte handeln", info.id);
                }
            }
        }
    }

    /// Bot-Spiel bis zum Ende; `cheater` sieht Gegnerhand und Deck (`cheat_view`). Gibt den Sieger zurück.
    fn play(game: &mut Box<dyn crate::engine::Game>, cheater: Option<Seat>) -> Option<Seat> {
        let mut steps = 0;
        while game.outcome().is_none() {
            steps += 1;
            assert!(steps < 1_000, "Bot-Spiel endet nicht");
            let mut acted = false;
            for seat in Seat::BOTH {
                let view = if cheater == Some(seat) { cheat_view(game.as_ref(), seat) } else { game.view(Viewer::Player(seat)) };
                if let Some(action) = choose(&view) {
                    game.apply(seat, action.clone()).unwrap_or_else(|e| panic!("Bot-Aktion {action:?} ungültig: {e}"));
                    acted = true;
                    break;
                }
            }
            assert!(acted, "kein Bot konnte handeln");
        }
        game.outcome().unwrap().winner
    }

    /// Die Schummel-KI macht nur gültige Züge und bringt jedes Spiel zu Ende.
    #[test]
    fn cheating_bot_plays_valid_games() {
        let reg = Registry::from_config(&Default::default()).unwrap();
        for info in reg.list() {
            for seed in 0..30 {
                let mut game = reg.get(info.id).unwrap().create([deck(15, 3), deck(15, 4)], seed).unwrap();
                play(&mut game, Some(if seed % 2 == 0 { Seat::One } else { Seat::Two }));
            }
        }
    }

    /// Echte Kartenwerte aus `devapi/cards.json` (Karten mit Werten > 0), für realistischere Berichte
    fn real_cards() -> Vec<crate::engine::CardTemplate> {
        let all: Vec<Value> = serde_json::from_str(include_str!("../../devapi/cards.json")).unwrap();
        all.iter()
            .enumerate()
            .filter_map(|(i, c)| {
                let stats: Vec<crate::engine::Stat> = c["stats"]
                    .as_object()?
                    .iter()
                    .map(|(k, v)| crate::engine::Stat { name: k.clone(), value: v.as_u64().unwrap_or(0) as u32 })
                    .collect();
                stats.iter().any(|s| s.value > 0).then(|| crate::engine::CardTemplate {
                    base_card_id: i as u32 + 1,
                    name: c["name"].as_str().unwrap_or("?").to_string(),
                    image_url: String::new(),
                    stats,
                    set: None,
                })
            })
            .collect()
    }

    /// Wie stark ist die Schummel-KI? Je Modus gleiche Decks, Schummler abwechselnd auf beiden Plätzen:
    /// `BALANCE_N=10000 cargo test --release --lib cheat_report -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn cheat_report() {
        let n: u64 = std::env::var("BALANCE_N").ok().and_then(|v| v.parse().ok()).unwrap_or(10_000);
        let reg = Registry::from_config(&Default::default()).unwrap();
        let pool = real_cards();
        println!("{n} Partien je Modus (gleiche Decks aus echten Karten; Schummler abwechselnd Startspieler/Nachzügler)");
        for info in reg.list() {
            let (mut fair_wins, mut fair_decided) = (0u32, 0u32);
            let (mut cheat_wins, mut cheat_losses, mut draws) = (0u32, 0u32, 0u32);
            for seed in 0..n {
                // 20 zufällige echte Karten pro Partie (reproduzierbar über den Seed)
                let d: Vec<_> = (0..20u64).map(|k| pool[((seed * 7919 + k * 104_729) % pool.len() as u64) as usize].clone()).collect();
                // Vergleich: fair gegen fair (Platz Eins)
                let mut g = reg.get(info.id).unwrap().create([d.clone(), d.clone()], seed).unwrap();
                if let Some(w) = play(&mut g, None) {
                    fair_decided += 1;
                    fair_wins += (w == Seat::One) as u32;
                }
                let cheater = if seed % 2 == 0 { Seat::One } else { Seat::Two };
                let mut g = reg.get(info.id).unwrap().create([d.clone(), d], seed).unwrap();
                match play(&mut g, Some(cheater)) {
                    Some(w) if w == cheater => cheat_wins += 1,
                    Some(_) => cheat_losses += 1,
                    None => draws += 1,
                }
            }
            let pct = |a: u32, b: u32| 100.0 * a as f64 / b.max(1) as f64;
            println!(
                "{:12} fair: Platz Eins {:5.1}% | Schummel-KI gewinnt {:5.1}% der entschiedenen Spiele ({cheat_wins}:{cheat_losses}, {draws} unentschieden)",
                info.id,
                pct(fair_wins, fair_decided),
                pct(cheat_wins, cheat_wins + cheat_losses),
            );
        }
    }

    fn result(winner: (i64, i64), loser: (i64, i64)) -> GameResult {
        GameResult {
            id: None,
            winner_id: winner.0,
            winner_username: Some(format!("u{}", winner.0)),
            winner_avatar: None,
            loser_id: loser.0,
            loser_username: Some(format!("u{}", loser.0)),
            loser_avatar: None,
            winner_points: 5,
            loser_points: 1,
            fought_at: None,
            winner_deck_id: winner.1,
            loser_deck_id: loser.1,
            gamemode: "classic".into(),
            pvp_flag: 1,
            human_id: None,
            player1_id: None,
            player2_id: None,
            data: None,
        }
    }

    #[test]
    fn decks_ranked_by_win_rate_then_wins() {
        // (User, Deck)
        let (a, b, c, d) = ((1, 10), (2, 20), (3, 30), (4, 40));
        let mut results = Vec::new();
        // Deck 10: 5:1, Deck 20: 4:4, Deck 30: 2:0 (zu wenige Spiele), Deck 40 verliert nur
        results.extend((0..5).map(|_| result(a, d)));
        results.push(result(b, a));
        results.extend((0..3).map(|_| result(b, d)));
        results.extend((0..4).map(|_| result(d, b)));
        results.extend((0..2).map(|_| result(c, d)));
        // Altlast ohne Deck-ID
        results.push(result((5, 0), d));

        let ranked = rank_decks(&results);
        let ids: Vec<i64> = ranked.iter().map(|d| d.deck_id).collect();
        assert_eq!(ids, vec![10, 20, 40, 30]);
        assert_eq!((ranked[0].wins, ranked[0].losses, ranked[0].owner_name.as_str()), (5, 1, "u1"));

        // Eigene Decks spielt die KI nie gegen einen
        let against_a: Vec<i64> = top_decks_against(&ranked, 1).iter().map(|d| d.deck_id).collect();
        assert_eq!(against_a, vec![20, 40, 30]);
    }

    #[test]
    fn at_most_five_top_decks() {
        let results: Vec<GameResult> = (1..=8).map(|i| result((i, i * 10), (100, 1000))).collect();
        assert_eq!(top_decks_against(&rank_decks(&results), 0).len(), TOP_DECKS);
    }
}
