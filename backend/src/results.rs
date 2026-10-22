//! Spielergebnisse in eigener SQLite-Datenbank (`DATA_DIR/results.sqlite`, ohne `DATA_DIR` im Speicher).
//! Quelle für Historie, Bestenliste und die KI-Deckwahl. pr0data bekommt nichts mehr gemeldet,
//! sondern holt die Ergebnisse über `/api/export/matchresults` ab.
//!
//! Gespeichert wird das `GameResult` als JSON (Format wie früher bei pr0data) plus einige
//! Spalten für Abfragen pro User. Zugriffe sind kurz und laufen unter einem Mutex.

use std::path::Path;
use std::sync::Mutex;

use rusqlite::{Connection, OptionalExtension, params};

use crate::api::types::GameResult;

/// Spalten, die zusätzlich zum JSON gespeichert werden (für Abfragen)
const SCHEMA: &str = "
CREATE TABLE IF NOT EXISTS match_results (
    id             INTEGER PRIMARY KEY AUTOINCREMENT,
    fought_at      TEXT NOT NULL DEFAULT (strftime('%Y-%m-%d %H:%M:%S', 'now')),
    payload        TEXT NOT NULL,
    winner_id      INTEGER NOT NULL,
    loser_id       INTEGER NOT NULL,
    pvp_flag       INTEGER NOT NULL,
    human_id       INTEGER
);
CREATE INDEX IF NOT EXISTS mr_winner ON match_results (winner_id);
CREATE INDEX IF NOT EXISTS mr_loser ON match_results (loser_id);
CREATE INDEX IF NOT EXISTS mr_human ON match_results (human_id);
-- Neu begonnen: Bestenliste zählt nur Spiele nach `leaderboard_since` (ID), der Turnierverlauf zeigt nur Turniere
-- nach `tournaments_since` (rowid) – gespeichert bleibt alles
CREATE TABLE IF NOT EXISTS meta (key TEXT PRIMARY KEY, value TEXT NOT NULL);
CREATE TABLE IF NOT EXISTS tournament_results (
    id           TEXT PRIMARY KEY,
    finished_at  TEXT NOT NULL DEFAULT (strftime('%Y-%m-%d %H:%M:%S', 'now')),
    payload      TEXT NOT NULL
);
";

pub struct ResultStore {
    db: Mutex<Connection>,
}

impl ResultStore {
    /// `path = None` → nur im Speicher (Tests, Entwicklung ohne `DATA_DIR`)
    pub fn open(path: Option<&Path>) -> rusqlite::Result<Self> {
        let db = match path {
            Some(p) => Connection::open(p)?,
            None => Connection::open_in_memory()?,
        };
        db.execute_batch(SCHEMA)?;
        Ok(Self { db: Mutex::new(db) })
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, Connection> {
        self.db.lock().expect("Ergebnis-DB vergiftet")
    }

    /// Neu-Beginn-Marke (`leaderboard_since`, `tournaments_since`): (letzte nicht mehr gezeigte Zeile, Zeitpunkt UTC)
    fn cutoff_in(db: &Connection, key: &str) -> Option<(i64, String)> {
        let stored: Option<String> =
            db.query_row("SELECT value FROM meta WHERE key = ?1", [key], |r| r.get(0)).optional().unwrap_or_else(|e| {
                tracing::warn!("Neustart „{key}“ nicht lesbar: {e}");
                None
            });
        let v: serde_json::Value = serde_json::from_str(&stored?).ok()?;
        Some((v["id"].as_i64()?, v["at"].as_str()?.to_string()))
    }

    /// Marke auf die letzte Zeile setzen (`last_sql` liefert deren ID bzw. rowid)
    fn set_cutoff(&self, key: &str, last_sql: &str) -> rusqlite::Result<(i64, String)> {
        let db = self.lock();
        let (id, at): (i64, String) =
            db.query_row(&format!("SELECT COALESCE(({last_sql}), 0), strftime('%Y-%m-%d %H:%M:%S', 'now')"), [], |r| {
                Ok((r.get(0)?, r.get(1)?))
            })?;
        db.execute(
            "INSERT INTO meta (key, value) VALUES (?1, ?2) ON CONFLICT(key) DO UPDATE SET value = excluded.value",
            params![key, serde_json::json!({ "id": id, "at": at }).to_string()],
        )?;
        Ok((id, at))
    }

    fn clear_cutoff(&self, key: &str) -> rusqlite::Result<bool> {
        Ok(self.lock().execute("DELETE FROM meta WHERE key = ?1", [key])? > 0)
    }

    fn since_in(db: &Connection) -> Option<(i64, String)> {
        Self::cutoff_in(db, "leaderboard_since")
    }

    /// Bestenliste zählt ab hier neu: (letzte nicht mehr gezählte Spiel-ID, Zeitpunkt UTC); `None` = alle Spiele
    pub fn leaderboard_since(&self) -> Option<(i64, String)> {
        Self::since_in(&self.lock())
    }

    /// Bestenliste neu beginnen: bisherige Spiele zählen nicht mehr (bleiben in der Historie)
    pub fn reset_leaderboard(&self) -> rusqlite::Result<(i64, String)> {
        self.set_cutoff("leaderboard_since", "SELECT MAX(id) FROM match_results")
    }

    /// Wieder alle Spiele zählen
    pub fn clear_leaderboard_reset(&self) -> rusqlite::Result<bool> {
        self.clear_cutoff("leaderboard_since")
    }

    /// Turnierverlauf zeigt ab hier neu: (letzte nicht mehr gezeigte rowid, Zeitpunkt UTC); `None` = alle
    pub fn tournaments_since(&self) -> Option<(i64, String)> {
        Self::cutoff_in(&self.lock(), "tournaments_since")
    }

    /// Turnierverlauf neu beginnen: bisherige Turniere erscheinen nicht mehr (bleiben gespeichert)
    pub fn reset_tournament_history(&self) -> rusqlite::Result<(i64, String)> {
        self.set_cutoff("tournaments_since", "SELECT MAX(rowid) FROM tournament_results")
    }

    /// Wieder alle Turniere zeigen
    pub fn clear_tournament_history_reset(&self) -> rusqlite::Result<bool> {
        self.clear_cutoff("tournaments_since")
    }

    /// Turniere, die der Verlauf gerade zeigt
    pub fn tournament_history_count(&self) -> rusqlite::Result<u32> {
        let db = self.lock();
        let since = Self::cutoff_in(&db, "tournaments_since").map_or(0, |(id, _)| id);
        db.query_row("SELECT count(*) FROM tournament_results WHERE rowid > ?1", [since], |r| r.get(0))
    }

    /// Zahlen eines Spielers seit dem Neustart der Bestenliste, gezählt wie `leaderboard::compute` (KI-Spiele nur für
    /// den Menschen): (Spiele, Siege, Siege gegen Menschen, Siege gegen die KI)
    pub fn player_stats(&self, user_id: i64) -> rusqlite::Result<(u32, u32, u32, u32)> {
        let db = self.lock();
        let since = Self::since_in(&db).map_or(0, |(id, _)| id);
        db.query_row(
            "SELECT count(*),
                    coalesce(sum(winner_id = ?1), 0),
                    coalesce(sum(pvp_flag != 0 AND winner_id = ?1), 0),
                    coalesce(sum(pvp_flag = 0 AND winner_id = ?1), 0)
               FROM match_results
              WHERE id > ?2 AND ((pvp_flag != 0 AND (winner_id = ?1 OR loser_id = ?1)) OR (pvp_flag = 0 AND human_id = ?1))",
            params![user_id, since],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
        )
    }

    /// Spiele, die für die Bestenliste (und die Profil-Statistik) zählen
    pub fn leaderboard_results(&self) -> rusqlite::Result<Vec<GameResult>> {
        let since = self.leaderboard_since().map_or(0, |(id, _)| id);
        self.rows("SELECT id, fought_at, payload FROM match_results WHERE id > ?1 ORDER BY id", [since])
    }

    pub fn is_empty(&self) -> rusqlite::Result<bool> {
        self.lock().query_row("SELECT count(*) = 0 FROM match_results", [], |r| r.get(0))
    }

    /// Speichert ein Ergebnis; gibt die neue ID zurück. `fought_at` aus dem Ergebnis bleibt
    /// erhalten (Übernahme aus pr0data), sonst „jetzt“.
    pub fn insert(&self, r: &GameResult) -> rusqlite::Result<i64> {
        let mut stored = r.clone();
        stored.id = None;
        let fought_at = stored.fought_at.take();
        let payload = serde_json::to_string(&stored).expect("GameResult serialisierbar");
        let db = self.lock();
        db.execute(
            "INSERT INTO match_results (fought_at, payload, winner_id, loser_id, pvp_flag, human_id)
             VALUES (coalesce(?1, strftime('%Y-%m-%d %H:%M:%S', 'now')), ?2, ?3, ?4, ?5, ?6)",
            params![fought_at, payload, r.winner_id, r.loser_id, r.pvp_flag, r.human_id],
        )?;
        Ok(db.last_insert_rowid())
    }

    fn rows(&self, sql: &str, p: impl rusqlite::Params) -> rusqlite::Result<Vec<GameResult>> {
        let db = self.lock();
        let mut stmt = db.prepare(sql)?;
        let rows = stmt.query_map(p, |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?, r.get::<_, String>(2)?)))?;
        let mut out = Vec::new();
        for row in rows {
            let (id, fought_at, payload) = row?;
            match serde_json::from_str::<GameResult>(&payload) {
                Ok(mut g) => {
                    g.id = Some(id);
                    g.fought_at = Some(fought_at);
                    out.push(g);
                }
                Err(e) => tracing::warn!("Ergebnis {id} nicht lesbar: {e}"),
            }
        }
        Ok(out)
    }

    /// Je Spieler: letztes gewertetes Spiel und Anzahl (PvP beide Seiten, gegen die KI nur der Mensch)
    pub fn last_games(&self) -> rusqlite::Result<std::collections::HashMap<i64, (String, u32)>> {
        let db = self.lock();
        let mut stmt = db.prepare(
            "SELECT id, max(at), count(*) FROM (
                 SELECT winner_id AS id, fought_at AS at FROM match_results WHERE pvp_flag = 1
                 UNION ALL SELECT loser_id, fought_at FROM match_results WHERE pvp_flag = 1
                 UNION ALL SELECT human_id, fought_at FROM match_results WHERE pvp_flag = 0 AND human_id IS NOT NULL
             ) GROUP BY id",
        )?;
        let rows = stmt.query_map([], |r| Ok((r.get::<_, i64>(0)?, (r.get::<_, String>(1)?, r.get::<_, u32>(2)?))))?;
        rows.collect()
    }

    pub fn insert_tournament(&self, t: &crate::tournament::TournamentView) -> rusqlite::Result<()> {
        let payload = serde_json::to_string(t).expect("TournamentView serialisierbar");
        self.lock().execute("INSERT OR REPLACE INTO tournament_results (id, payload) VALUES (?1, ?2)", params![t.id, payload])?;
        Ok(())
    }

    /// Beendete Turniere, neueste zuerst (seit dem Neubeginn des Verlaufs)
    pub fn tournament_history(&self, limit: usize) -> rusqlite::Result<Vec<crate::tournament::TournamentRecord>> {
        let db = self.lock();
        let since = Self::cutoff_in(&db, "tournaments_since").map_or(0, |(id, _)| id);
        let mut stmt = db.prepare(
            "SELECT finished_at, payload FROM tournament_results WHERE rowid > ?2 ORDER BY finished_at DESC, rowid DESC LIMIT ?1",
        )?;
        let rows = stmt.query_map(params![limit as i64, since], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))?;
        let mut out = Vec::new();
        for row in rows {
            let (finished_at, payload) = row?;
            match serde_json::from_str(&payload) {
                Ok(tournament) => out.push(crate::tournament::TournamentRecord { finished_at, tournament }),
                Err(e) => tracing::warn!("Turnier im Verlauf nicht lesbar: {e}"),
            }
        }
        Ok(out)
    }

    /// Spieler gelöscht (DSGVO): Spiele gegen die KI weg; PvP-Spiele und Spiele, in denen die KI sein Deck spielte,
    /// und Turniere bleiben – mit „Gelöschter Spieler“ statt Name, Bild und Deck (Gegner behalten ihre Historie).
    /// Gibt (gelöschte Spiele, anonymisierte Spiele, anonymisierte Turniere) zurück.
    pub fn forget_player(&self, user_id: i64) -> rusqlite::Result<(usize, usize, usize)> {
        use crate::gdpr::{DELETED_ID, DELETED_NAME};
        let mut db = self.lock();
        let tx = db.transaction()?;
        let deleted = tx.execute("DELETE FROM match_results WHERE pvp_flag = 0 AND human_id = ?1", [user_id])?;
        let rows: Vec<(i64, String)> = {
            let mut stmt = tx.prepare("SELECT id, payload FROM match_results WHERE winner_id = ?1 OR loser_id = ?1")?;
            let rows = stmt.query_map([user_id], |r| Ok((r.get(0)?, r.get(1)?)))?;
            rows.collect::<rusqlite::Result<_>>()?
        };
        let mut games = 0;
        for (id, payload) in rows {
            let Ok(mut g) = serde_json::from_str::<GameResult>(&payload) else { continue };
            if g.winner_id == user_id {
                (g.winner_id, g.winner_username, g.winner_avatar, g.winner_deck_id) = (DELETED_ID, Some(DELETED_NAME.into()), None, 0);
            }
            if g.loser_id == user_id {
                (g.loser_id, g.loser_username, g.loser_avatar, g.loser_deck_id) = (DELETED_ID, Some(DELETED_NAME.into()), None, 0);
            }
            let payload = serde_json::to_string(&g).expect("GameResult serialisierbar");
            tx.execute(
                "UPDATE match_results SET payload = ?2, winner_id = ?3, loser_id = ?4 WHERE id = ?1",
                params![id, payload, g.winner_id, g.loser_id],
            )?;
            games += 1;
        }
        let tournaments: Vec<(String, String)> = {
            let mut stmt = tx.prepare("SELECT id, payload FROM tournament_results")?;
            let rows = stmt.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?;
            rows.collect::<rusqlite::Result<_>>()?
        };
        let mut changed = 0;
        for (id, payload) in tournaments {
            let Ok(mut t) = serde_json::from_str::<serde_json::Value>(&payload) else { continue };
            let mut hit = false;
            if let Some(players) = t["players"].as_array_mut() {
                for p in players.iter_mut().filter(|p| p["user_id"] == user_id) {
                    p["user_id"] = DELETED_ID.into();
                    p["name"] = DELETED_NAME.into();
                    p["avatar"] = "".into();
                    p["deck"] = serde_json::Value::Null;
                    hit = true;
                }
            }
            if t["host_id"] == user_id {
                t["host_id"] = DELETED_ID.into();
                t["host"] = DELETED_NAME.into();
                t["name"] = format!("Turnier von {DELETED_NAME}").into();
                hit = true;
            }
            if hit {
                tx.execute("UPDATE tournament_results SET payload = ?2 WHERE id = ?1", params![id, t.to_string()])?;
                changed += 1;
            }
        }
        tx.commit()?;
        Ok((deleted, games, changed))
    }

    /// Neuer Anzeigename (eigene Konten): in allen Spielen und Turnieren des Spielers. Gibt die Anzahl Spiele zurück.
    pub fn rename_player(&self, user_id: i64, name: &str) -> rusqlite::Result<usize> {
        let mut db = self.lock();
        let tx = db.transaction()?;
        let rows: Vec<(i64, String)> = {
            let mut stmt = tx.prepare("SELECT id, payload FROM match_results WHERE winner_id = ?1 OR loser_id = ?1")?;
            let rows = stmt.query_map([user_id], |r| Ok((r.get(0)?, r.get(1)?)))?;
            rows.collect::<rusqlite::Result<_>>()?
        };
        let mut games = 0;
        for (id, payload) in rows {
            let Ok(mut g) = serde_json::from_str::<GameResult>(&payload) else { continue };
            if g.winner_id == user_id {
                g.winner_username = Some(name.into());
            }
            if g.loser_id == user_id {
                g.loser_username = Some(name.into());
            }
            tx.execute(
                "UPDATE match_results SET payload = ?2 WHERE id = ?1",
                params![id, serde_json::to_string(&g).expect("GameResult serialisierbar")],
            )?;
            games += 1;
        }
        let tournaments: Vec<(String, String)> = {
            let mut stmt = tx.prepare("SELECT id, payload FROM tournament_results")?;
            let rows = stmt.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?;
            rows.collect::<rusqlite::Result<_>>()?
        };
        for (id, payload) in tournaments {
            let Ok(mut t) = serde_json::from_str::<serde_json::Value>(&payload) else { continue };
            let mut hit = false;
            if let Some(players) = t["players"].as_array_mut() {
                for p in players.iter_mut().filter(|p| p["user_id"] == user_id) {
                    p["name"] = name.into();
                    hit = true;
                }
            }
            if t["host_id"] == user_id {
                // Standardname „Turnier von …“ mitziehen, eigene Turniernamen bleiben
                if t["host"].as_str().is_some_and(|old| t["name"] == format!("Turnier von {old}").as_str()) {
                    t["name"] = format!("Turnier von {name}").into();
                }
                t["host"] = name.into();
                hit = true;
            }
            if hit {
                tx.execute("UPDATE tournament_results SET payload = ?2 WHERE id = ?1", params![id, t.to_string()])?;
            }
        }
        tx.commit()?;
        Ok(games)
    }

    /// Alle Ergebnisse, älteste zuerst (Bestenliste, KI-Deckwahl)
    pub fn all(&self) -> rusqlite::Result<Vec<GameResult>> {
        self.rows("SELECT id, fought_at, payload FROM match_results ORDER BY id", [])
    }

    /// Spiele eines Users, neueste zuerst. KI-Spiele nur als menschlicher Spieler –
    /// nicht, wenn die KI sein Deck gespielt hat.
    pub fn history(&self, user_id: i64, limit: usize) -> rusqlite::Result<Vec<GameResult>> {
        self.rows(
            "SELECT id, fought_at, payload FROM match_results
              WHERE (pvp_flag = 0 AND human_id = ?1) OR (pvp_flag != 0 AND (winner_id = ?1 OR loser_id = ?1))
              ORDER BY id DESC LIMIT ?2",
            params![user_id, limit as i64],
        )
    }

    /// PvP-Spiele zwischen zwei Konten in den letzten `hours` Stunden (Verdacht „auffällig oft“)
    pub fn pvp_count_between(&self, a: i64, b: i64, hours: u32) -> rusqlite::Result<u32> {
        self.lock().query_row(
            &format!(
                "SELECT count(*) FROM match_results WHERE pvp_flag != 0
                   AND ((winner_id = ?1 AND loser_id = ?2) OR (winner_id = ?2 AND loser_id = ?1))
                   AND fought_at > strftime('%Y-%m-%d %H:%M:%S', 'now', '-{hours} hours')"
            ),
            params![a, b],
            |r| r.get(0),
        )
    }

    /// Spitze der PvP-Rangliste ohne die JSON-Daten zu lesen: (ID, Siege gegen Menschen), höchstens zwei.
    /// `excluded`: markierte Konten. Bei Gleichstand entscheidet der Aufrufer über die ganze Rangliste.
    pub fn top_winners(&self, excluded: &[i64]) -> rusqlite::Result<Vec<(i64, u32)>> {
        let list = excluded.iter().map(|id| id.to_string()).collect::<Vec<_>>().join(",");
        let filter = if list.is_empty() { String::new() } else { format!("AND winner_id NOT IN ({list})") };
        let db = self.lock();
        let since = Self::since_in(&db).map_or(0, |(id, _)| id);
        let mut stmt = db.prepare(&format!(
            "SELECT winner_id, count(*) AS w FROM match_results
              WHERE pvp_flag != 0 AND winner_id != 0 AND id > ?1 {filter}
              GROUP BY winner_id ORDER BY w DESC LIMIT 2"
        ))?;
        let rows = stmt.query_map([since], |r| Ok((r.get(0)?, r.get(1)?)))?;
        rows.collect()
    }

    /// Für den Export an pr0data: Ergebnisse mit `id > after_id`, aufsteigend
    pub fn after(&self, after_id: i64, limit: usize) -> rusqlite::Result<Vec<GameResult>> {
        self.rows("SELECT id, fought_at, payload FROM match_results WHERE id > ?1 ORDER BY id LIMIT ?2", params![after_id, limit as i64])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn result(winner: i64, loser: i64, pvp: u8, human: Option<i64>) -> GameResult {
        GameResult {
            id: None,
            winner_id: winner,
            winner_username: Some(format!("u{winner}")),
            winner_avatar: None,
            loser_id: loser,
            loser_username: Some(format!("u{loser}")),
            loser_avatar: None,
            winner_points: 5,
            loser_points: 1,
            fought_at: None,
            winner_deck_id: winner * 10,
            loser_deck_id: loser * 10,
            gamemode: "classic".into(),
            pvp_flag: pvp,
            human_id: human,
            data: None,
        }
    }

    #[test]
    fn history_contains_only_own_games_newest_first() {
        let s = ResultStore::open(None).unwrap();
        s.insert(&result(1, 2, 1, None)).unwrap(); // PvP 1 gegen 2
        s.insert(&result(1, 99, 0, Some(1))).unwrap(); // 1 gegen KI
        s.insert(&result(2, 1, 0, Some(2))).unwrap(); // 2 gegen KI mit Deck von 1
        let ids: Vec<i64> = s.history(1, 50).unwrap().iter().map(|r| r.id.unwrap()).collect();
        assert_eq!(ids, vec![2, 1]);
        assert_eq!(s.history(1, 1).unwrap().len(), 1, "Limit");
        let all = s.all().unwrap();
        assert_eq!(all.len(), 3);
        assert!(all[0].fought_at.is_some(), "Zeitpunkt gesetzt");
        assert_eq!(all[2].winner_deck_id, 20, "JSON vollständig");
    }

    #[test]
    fn export_pages_by_id() {
        let s = ResultStore::open(None).unwrap();
        for i in 0..5 {
            s.insert(&result(i, 100, 1, None)).unwrap();
        }
        let page = s.after(0, 2).unwrap();
        assert_eq!(page.iter().map(|r| r.id.unwrap()).collect::<Vec<_>>(), vec![1, 2]);
        let rest = s.after(2, 10).unwrap();
        assert_eq!(rest.len(), 3);
        assert!(s.after(5, 10).unwrap().is_empty());
    }

    #[test]
    fn top_winners_match_the_leaderboard() {
        let s = ResultStore::open(None).unwrap();
        // 1 schlägt 2 zweimal (PvP), 3 gewinnt einmal gegen die KI (Deck von 9), die KI mit Deck von 9 schlägt 1
        s.insert(&result(1, 2, 1, None)).unwrap();
        s.insert(&result(1, 2, 1, None)).unwrap();
        s.insert(&result(3, 9, 0, Some(3))).unwrap();
        s.insert(&result(9, 1, 0, Some(1))).unwrap();
        let top = s.top_winners(&[]).unwrap();
        assert_eq!(top, [(1, 2)], "nur Siege gegen Menschen – der KI-Sieg von 3 zählt hier nicht");
        let board = crate::leaderboard::compute(&s.all().unwrap());
        let pvp = crate::leaderboard::rankings(&board).pvp;
        assert_eq!(pvp[0].user_id, top[0].0);
        // Profil-Zahlen per SQL wie die Bestenliste
        for e in &board {
            assert_eq!(s.player_stats(e.user_id).unwrap(), (e.games, e.wins, e.wins_vs_human, e.wins_vs_ai), "Spieler {}", e.user_id);
        }
        assert_eq!(s.player_stats(9).unwrap(), (0, 0, 0, 0), "KI-Deckbesitzer bekommt nichts angerechnet");
        assert_eq!(s.top_winners(&[2]).unwrap()[0], (1, 2), "Siege gegen markierte Konten zählen");
        assert!(s.top_winners(&[1]).unwrap().is_empty(), "markierte Konten stehen nicht oben");
    }

    #[test]
    fn tournament_history_can_start_over_and_undo() {
        let s = ResultStore::open(None).unwrap();
        let t = |id: &str| -> crate::tournament::TournamentView {
            serde_json::from_value(serde_json::json!({
                "id": id, "name": format!("Turnier {id}"), "host": "A", "host_id": 1, "status": "finished", "players": [],
                "max_players": 4, "sizes": [2, 4], "draft_once": true, "rules": "draft", "own_decks": false, "rounds": [],
                "pot": 0, "best_of_two": 1, "best_of_rounds": 1, "best_of_final": 1, "opened_at": 0
            }))
            .unwrap()
        };
        let ids = |s: &ResultStore| s.tournament_history(10).unwrap().into_iter().map(|r| r.tournament.id).collect::<Vec<_>>();
        s.insert_tournament(&t("alt")).unwrap();
        assert_eq!(ids(&s), ["alt"]);
        s.reset_tournament_history().unwrap();
        assert!(ids(&s).is_empty(), "nach dem Neubeginn nichts Altes");
        assert_eq!(s.tournament_history_count().unwrap(), 0);
        s.insert_tournament(&t("neu")).unwrap();
        assert_eq!(ids(&s), ["neu"]);
        assert!(s.tournaments_since().is_some() && s.leaderboard_since().is_none(), "Bestenliste unberührt");
        assert!(s.clear_tournament_history_reset().unwrap());
        assert_eq!(s.tournament_history_count().unwrap(), 2, "rückgängig: wieder alle");
    }

    #[test]
    fn survives_reopen_from_file() {
        let path = std::env::temp_dir().join(format!("pr0arena-results-test-{}.sqlite", std::process::id()));
        {
            let s = ResultStore::open(Some(&path)).unwrap();
            s.insert(&result(1, 2, 1, None)).unwrap();
        }
        let s = ResultStore::open(Some(&path)).unwrap();
        assert_eq!(s.all().unwrap().len(), 1);
        drop(s);
        let _ = std::fs::remove_file(&path);
    }
}
