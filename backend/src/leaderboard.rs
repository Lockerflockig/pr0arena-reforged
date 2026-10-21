//! Bestenliste aus der Spielhistorie – zwei Ranglisten: gegen Menschen (PvP) und gegen die KI. Platz 1 (Meilenstein)
//! zählt nur gegen Menschen.

use std::collections::HashMap;

use serde::Serialize;

use crate::api::types::GameResult;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, ts_rs::TS)]
pub struct LeaderboardEntry {
    pub user_id: i64,
    pub name: String,
    pub wins: u32,
    pub wins_vs_ai: u32,
    pub wins_vs_human: u32,
    pub games: u32,
    pub games_vs_ai: u32,
    pub games_vs_human: u32,
}

/// Die beiden Ranglisten, jeweils nur mit Spielern, die in dieser Art schon gespielt haben
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Rankings {
    pub pvp: Vec<LeaderboardEntry>,
    pub ai: Vec<LeaderboardEntry>,
}

/// Mehr Siege vorn; bei Gleichstand weniger Spiele (bessere Quote), dann der Name
pub fn rankings(all: &[LeaderboardEntry]) -> Rankings {
    let rank = |games: fn(&LeaderboardEntry) -> u32, wins: fn(&LeaderboardEntry) -> u32| {
        let mut list: Vec<_> = all.iter().filter(|e| games(e) > 0).cloned().collect();
        list.sort_by(|a, b| wins(b).cmp(&wins(a)).then(games(a).cmp(&games(b))).then(a.name.cmp(&b.name)));
        list
    };
    Rankings { pvp: rank(|e| e.games_vs_human, |e| e.wins_vs_human), ai: rank(|e| e.games_vs_ai, |e| e.wins_vs_ai) }
}

/// Eintrag holen bzw. anlegen und ein gespieltes Spiel zählen
fn count_game<'a>(by_user: &'a mut HashMap<i64, LeaderboardEntry>, id: i64, name: &Option<String>) -> &'a mut LeaderboardEntry {
    let e = by_user.entry(id).or_insert_with(|| LeaderboardEntry {
        user_id: id,
        name: String::new(),
        wins: 0,
        wins_vs_ai: 0,
        wins_vs_human: 0,
        games: 0,
        games_vs_ai: 0,
        games_vs_human: 0,
    });
    if let Some(n) = name.as_ref().filter(|n| !n.is_empty()) {
        e.name = n.clone();
    }
    e.games += 1;
    e
}

/// KI-Spiele zählen nur für den menschlichen Spieler (die KI tritt unter der ID des Deck-Besitzers an).
pub fn compute(results: &[GameResult]) -> Vec<LeaderboardEntry> {
    let mut by_user: HashMap<i64, LeaderboardEntry> = HashMap::new();
    for r in results {
        if r.pvp_flag == 0 {
            let Some(human) = r.human_id else { continue };
            let won = r.winner_id == human;
            let name = if won { &r.winner_username } else { &r.loser_username };
            let e = count_game(&mut by_user, human, name);
            e.games_vs_ai += 1;
            if won {
                e.wins += 1;
                e.wins_vs_ai += 1;
            }
        } else {
            let w = count_game(&mut by_user, r.winner_id, &r.winner_username);
            w.wins += 1;
            w.wins_vs_human += 1;
            w.games_vs_human += 1;
            count_game(&mut by_user, r.loser_id, &r.loser_username).games_vs_human += 1;
        }
    }

    // gelöschte Spieler (anonymisierte Spiele) stehen nicht in der Bestenliste
    let mut list: Vec<_> = by_user.into_values().filter(|e| e.user_id != crate::gdpr::DELETED_ID).collect();
    list.sort_by(|a, b| b.wins.cmp(&a.wins).then(b.wins_vs_human.cmp(&a.wins_vs_human)).then(a.name.cmp(&b.name)));
    list
}

#[cfg(test)]
mod tests {
    use super::*;

    fn result(winner: i64, loser: i64, human: Option<i64>) -> GameResult {
        serde_json::from_value(serde_json::json!({
            "winner_id": winner, "winner_username": format!("u{winner}"),
            "loser_id": loser, "loser_username": format!("u{loser}"),
            "pvp_flag": if human.is_some() { 0 } else { 1 },
            "human_id": human,
        }))
        .unwrap()
    }

    #[test]
    fn counts_pvp_and_ai_wins_separately() {
        let results = [
            result(1, 2, None),    // 1 schlägt 2
            result(1, 9, Some(1)), // 1 schlägt die KI (Deck von 9)
            result(9, 2, Some(2)), // KI (Deck von 9) schlägt 2
            result(2, 1, None),    // 2 schlägt 1
        ];
        let board = compute(&results);
        let get = |id| board.iter().find(|e| e.user_id == id).unwrap().clone();

        let one = get(1);
        assert_eq!((one.wins, one.wins_vs_ai, one.wins_vs_human, one.games), (2, 1, 1, 3));
        let two = get(2);
        assert_eq!((two.wins, two.wins_vs_ai, two.wins_vs_human, two.games), (1, 0, 1, 3));
        assert!(board.iter().all(|e| e.user_id != 9), "KI-Besitzer bekommt keine KI-Spiele angerechnet");
        assert_eq!(board[0].user_id, 1, "sortiert nach Siegen");
        assert_eq!((one.games_vs_human, one.games_vs_ai, two.games_vs_human, two.games_vs_ai), (2, 1, 2, 1));
    }

    #[test]
    fn separate_rankings_for_pvp_and_ai() {
        let results = [
            result(1, 2, None),    // PvP: 1 schlägt 2
            result(3, 9, Some(3)), // KI: 3 gewinnt zweimal
            result(3, 9, Some(3)),
            result(4, 2, None), // PvP: 4 schlägt 2 – gleich viele PvP-Siege wie 1, aber 1 hat …
            result(1, 9, Some(1)),
            result(2, 4, None), // … und 4 hat ein Spiel mehr
        ];
        let r = rankings(&compute(&results));
        let ids = |l: &[LeaderboardEntry]| l.iter().map(|e| e.user_id).collect::<Vec<_>>();
        assert_eq!(ids(&r.pvp), [1, 4, 2], "Siege, dann weniger Spiele; KI-Siege zählen hier nicht");
        assert_eq!(ids(&r.ai), [3, 1], "nur wer gegen die KI gespielt hat");
    }
}
