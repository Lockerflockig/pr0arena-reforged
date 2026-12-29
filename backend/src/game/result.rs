//! Spielergebnis → pr0data-Format (`savematchresult`).

use crate::api::types::{GameResult, RoundLog};
use crate::engine::{EndReason, Outcome, RoundRecord, Seat};

use super::actor::Participant;

fn side_name(seat: Seat) -> String {
    match seat {
        Seat::One => "player1".into(),
        Seat::Two => "player2".into(),
    }
}

/// `None` = nicht melden (Unentschieden oder abgebrochen – wie bisher).
pub fn build(mode: &str, players: &[Participant; 2], outcome: &Outcome, scores: [u32; 2], log: &[RoundRecord]) -> Option<GameResult> {
    let winner = outcome.winner?;
    if outcome.reason == EndReason::Aborted {
        return None;
    }
    let loser = winner.other();
    let (w, l) = (&players[winner.index()], &players[loser.index()]);

    let human_id = match players {
        [Participant::Human { user_id, .. }, Participant::Bot { .. }] | [Participant::Bot { .. }, Participant::Human { user_id, .. }] => {
            Some(*user_id)
        }
        _ => None,
    };

    Some(GameResult {
        id: None,
        winner_id: w.user_id(),
        winner_username: Some(w.name().to_string()),
        winner_avatar: Some(w.avatar().to_string()),
        loser_id: l.user_id(),
        loser_username: Some(l.name().to_string()),
        loser_avatar: Some(l.avatar().to_string()),
        winner_points: scores[winner.index()],
        loser_points: scores[loser.index()],
        fought_at: None,
        winner_deck_id: w.deck_id(),
        loser_deck_id: l.deck_id(),
        // Kompatibel zur bisherigen pr0data-Historie: Classic gegen KI hieß „ai“
        gamemode: match (human_id.is_some(), mode) {
            (true, "classic") => "ai".to_string(),
            (true, other) => format!("{other}_ai"),
            (false, other) => other.to_string(),
        },
        pvp_flag: if human_id.is_some() { 0 } else { 1 },
        human_id,
        player1_id: Some(players[0].user_id()),
        player2_id: Some(players[1].user_id()),
        data: Some(
            log.iter()
                .map(|r| RoundLog {
                    round_number: r.round as u64,
                    player1_card_id: r.base_card_ids[0],
                    player2_card_id: r.base_card_ids[1],
                    trait_selector: side_name(r.attacker),
                    selected_trait: r.stat.clone(),
                    winner: r.winner.map(side_name).unwrap_or_else(|| "draw".into()),
                })
                .collect(),
        ),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn human(id: i64) -> Participant {
        Participant::Human {
            user_id: id,
            name: format!("u{id}"),
            avatar: String::new(),
            deck_id: id * 10,
            deck_name: String::new(),
            hide_hand: false,
            card_back: None,
        }
    }

    #[test]
    fn pvp_result() {
        let r = build("classic", &[human(1), human(2)], &Outcome::win(Seat::Two, EndReason::ScoreReached), [2, 5], &[]).unwrap();
        assert_eq!((r.winner_id, r.loser_id, r.winner_points, r.loser_points), (2, 1, 5, 2));
        assert_eq!((r.winner_deck_id, r.pvp_flag, r.human_id), (20, 1, None));
        assert_eq!((r.player1_id, r.player2_id), (Some(1), Some(2)), "Sitzreihenfolge, nicht Gewinner zuerst");
    }

    #[test]
    fn bot_result_marks_human() {
        let bot = Participant::Bot {
            owner_id: 9,
            name: "b".into(),
            avatar: String::new(),
            deck_id: 90,
            deck_name: String::new(),
            display: "KI".into(),
        };
        let r = build("classic", &[human(1), bot], &Outcome::win(Seat::One, EndReason::Forfeit), [1, 0], &[]).unwrap();
        assert_eq!((r.pvp_flag, r.human_id, r.loser_id), (0, Some(1), 9));
        assert_eq!((r.player1_id, r.player2_id), (Some(1), Some(9)), "KI = Besitzer des Decks");
        assert_eq!(r.gamemode, "ai", "Classic gegen KI wie bisher");
        let bot = Participant::Bot {
            owner_id: 9,
            name: "b".into(),
            avatar: String::new(),
            deck_id: 90,
            deck_name: String::new(),
            display: "KI".into(),
        };
        let r = build("supertrumpf", &[human(1), bot], &Outcome::win(Seat::One, EndReason::Forfeit), [1, 0], &[]).unwrap();
        assert_eq!(r.gamemode, "supertrumpf_ai");
    }

    #[test]
    fn draws_and_aborts_are_not_reported() {
        let p = [human(1), human(2)];
        assert!(build("classic", &p, &Outcome::draw(EndReason::OutOfCards), [3, 3], &[]).is_none());
        assert!(build("classic", &p, &Outcome { winner: Some(Seat::One), reason: EndReason::Aborted }, [0, 0], &[]).is_none());
    }
}
