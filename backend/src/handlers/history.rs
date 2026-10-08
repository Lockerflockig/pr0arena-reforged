use std::sync::{Arc};
use tokio::sync::{mpsc, RwLock};
use crate::api::GameResult;
use crate::messages::server::ServerMessage;

pub async fn get_personal_history(
    history: Arc<RwLock<Vec<GameResult>>>,
    player_id: i64,
    tx: &mpsc::UnboundedSender<ServerMessage>,
) {
    tracing::debug!("=== GET PERSONAL HISTORY for player {} ===", player_id);
    let hist = history.read().await;
    tracing::debug!("Total matches in internal history: {}", hist.len());

    let player_games: Vec<GameResult> = hist.iter()
        .filter(|r| {
            let in_game = r.winner_id == player_id || r.loser_id == player_id;
            let was_bot = r.human_id == Some(player_id);
            let include = in_game && !was_bot;
            tracing::debug!(
                "  Filter check: id={:?} winner={} loser={} human_id={:?} => in_game={} was_bot={} include={}",
                r.id, r.winner_id, r.loser_id, r.human_id, in_game, was_bot, include
            );
            include
        })
        .cloned()
        .collect();

    tracing::info!("Returning {} matches to player {}", player_games.len(), player_id);
    for (i, game) in player_games.iter().enumerate() {
        let is_winner = game.winner_id == player_id;
        let opponent_id = if is_winner { game.loser_id } else { game.winner_id };
        let opponent_name = if is_winner { &game.loser_username } else { &game.winner_username };
        let opponent_avatar = if is_winner { &game.loser_avatar } else { &game.winner_avatar };

        tracing::debug!(
            "  [{}] id={:?} is_winner={} opponent={}({:?}) avatar={:?} score={}:{} mode={}",
            i,
            game.id,
            is_winner,
            opponent_id,
            opponent_name,
            opponent_avatar,
            game.winner_points,
            game.loser_points,
            game.gamemode
        );

        // Log round data content
        if let Some(ref rounds) = game.data {
            tracing::debug!("       rounds_count={}", rounds.len());
            for (r_idx, round) in rounds.iter().enumerate() {
                tracing::debug!("       round[{}]: {:?}", r_idx, round);
            }
        } else {
            tracing::debug!("       rounds_count=None (no round data)");
        }
    }

    let _ = tx.send(ServerMessage::MatchHistory {
        matches: player_games
    });
}