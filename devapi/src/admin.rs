//! Test-Admin: laufende Spiele (über das Backend), Spieler mit Login-Links, Kartenwerte, Historie.
//! Anmeldung mit den Admin-Konten des Arena-Backends (Recht „Test-Admin“), Wechsel zum Dev-Panel
//! und zurück per Einmal-Ticket. Ohne BACKEND_URL/ADMIN_TOKEN wie früher mit LOGIN_PASSWORD.
//! Ändernde Aufrufe brauchen zusätzlich `X-Admin: 1` – fremde Seiten können diesen Header nicht setzen.

use std::collections::BTreeMap;
use std::time::{Duration, Instant};

use axum::extract::{Path, Query, State};
use axum::http::{header, HeaderMap, StatusCode};
use axum::response::{Html, IntoResponse, Redirect, Response};
use axum::routing::{delete, get, post, put};
use axum::{Json, Router};
use rand::RngCore;
use rusqlite::{params, Connection};
use serde::Deserialize;
use serde_json::{json, Value};

use crate::{db_err, fail, image_url, require_login_password, AppState, CardDef, Shared, CARDS};

const PAGE: &str = include_str!("../admin.html");
const LOGIN_PAGE: &str = include_str!("../admin_login.html");
const COOKIE: &str = "pr0admin";
const SESSION_TTL: Duration = Duration::from_secs(12 * 3600);
/// So oft werden die Rechte beim Backend nachgeprüft (gesperrt/Recht entzogen wirkt spätestens dann)
const RECHECK: Duration = Duration::from_secs(60);
const STAT_UNITS: [&str; 6] = ["REP", "DIP", "AGG", "END", "TAC", "ACT"];
const STARTER_DECK_SIZE: i64 = 15;

pub fn routes() -> Router<Shared> {
    Router::new()
        .route("/admin", get(page))
        .route("/admin/login", get(login_page))
        .route("/admin/sso", get(sso))
        .route("/admin/api/login", post(login))
        .route("/admin/api/logout", post(logout))
        .route("/admin/api/me", get(me))
        .route("/admin/api/to-dev", post(to_dev))
        .route("/admin/api/games", get(games))
        .route("/admin/api/games/:id/end", post(end_game))
        .route("/admin/api/users", get(users).post(create_user))
        .route("/admin/api/users/:id", delete(delete_user))
        .route("/admin/api/users/:id/new-link", post(new_link))
        .route("/admin/api/cards", get(cards))
        .route("/admin/api/cards/reset", post(reset_cards))
        .route("/admin/api/cards/:id", put(update_card))
        .route("/admin/api/history", get(history).delete(reset_history))
        .route("/admin/api/history/:id", delete(delete_result))
}

pub struct AdminSession {
    username: String,
    created: Instant,
    checked: Instant,
}

/// Konten im Backend aktiv? Sonst gilt das alte LOGIN_PASSWORD
fn accounts_mode(s: &AppState) -> bool {
    s.cfg.backend_url.is_some() && s.cfg.admin_token.is_some()
}

fn session_id(headers: &HeaderMap) -> Option<String> {
    let cookies = headers.get(header::COOKIE)?.to_str().ok()?;
    cookies.split(';').find_map(|c| c.trim().strip_prefix(&format!("{COOKIE}=")).map(str::to_string))
}

fn can_testadmin(p: &Value) -> bool {
    p["superadmin"] == true || p["rights"].as_array().is_some_and(|r| r.iter().any(|x| x == "testadmin"))
}

/// Backend-Aufruf, der den Status durchreicht (für Login: 401/429 sollen beim Nutzer ankommen)
async fn backend_raw(s: &AppState, path: &str, body: Value) -> Result<(StatusCode, Value), Response> {
    let (Some(base), Some(token)) = (&s.cfg.backend_url, &s.cfg.admin_token) else {
        return Err(fail(StatusCode::SERVICE_UNAVAILABLE, "BACKEND_URL / ADMIN_TOKEN nicht gesetzt"));
    };
    let res = reqwest::Client::new()
        .post(format!("{}{path}", base.trim_end_matches('/')))
        .bearer_auth(token)
        .timeout(Duration::from_secs(10))
        .json(&body)
        .send()
        .await
        .map_err(|e| fail(StatusCode::BAD_GATEWAY, format!("Backend nicht erreichbar: {e}")))?;
    let status = StatusCode::from_u16(res.status().as_u16()).unwrap_or(StatusCode::BAD_GATEWAY);
    Ok((status, res.json().await.unwrap_or(Value::Null)))
}

/// Angemeldeter Admin (Name) – Rechte werden regelmäßig beim Backend nachgeprüft
async fn session_user(s: &AppState, headers: &HeaderMap) -> Option<String> {
    let sid = session_id(headers)?;
    let (username, due) = {
        let mut sessions = s.admin_sessions.lock().unwrap();
        sessions.retain(|_, v| v.created.elapsed() < SESSION_TTL);
        let v = sessions.get(&sid)?;
        (v.username.clone(), v.checked.elapsed() >= RECHECK)
    };
    if due {
        let ok = matches!(backend_raw(s, "/admin/accounts/principal", json!({ "username": username })).await,
            Ok((st, p)) if st.is_success() && can_testadmin(&p));
        let mut sessions = s.admin_sessions.lock().unwrap();
        if !ok {
            sessions.remove(&sid);
            return None;
        }
        if let Some(v) = sessions.get_mut(&sid) {
            v.checked = Instant::now();
        }
    }
    Some(username)
}

/// `Some(Antwort)` = abgewiesen
async fn guard(s: &AppState, headers: &HeaderMap, changes: bool) -> Option<Response> {
    if !accounts_mode(s) {
        if let Some(r) = require_login_password(s, headers) {
            return Some(r);
        }
    } else if session_user(s, headers).await.is_none() {
        return Some(fail(StatusCode::UNAUTHORIZED, "nicht angemeldet"));
    }
    let marked = headers.get("x-admin").and_then(|v| v.to_str().ok()) == Some("1");
    (changes && !marked).then(|| fail(StatusCode::FORBIDDEN, "X-Admin-Header fehlt"))
}

fn start_session(s: &AppState, username: &str, body: Response) -> Response {
    let sid = random_key() + &random_key();
    let now = Instant::now();
    s.admin_sessions.lock().unwrap().insert(sid.clone(), AdminSession { username: username.into(), created: now, checked: now });
    let mut res = body;
    let cookie = format!("{COOKIE}={sid}; Path=/admin; HttpOnly; Secure; SameSite=Lax; Max-Age={}", SESSION_TTL.as_secs());
    if let Ok(v) = cookie.parse() {
        res.headers_mut().insert(header::SET_COOKIE, v);
    }
    res
}

async fn login_page() -> Response {
    Html(LOGIN_PAGE).into_response()
}

#[derive(Deserialize)]
struct LoginReq {
    username: String,
    password: String,
}

async fn login(State(s): State<Shared>, Json(req): Json<LoginReq>) -> Response {
    if !accounts_mode(&s) {
        return fail(StatusCode::SERVICE_UNAVAILABLE, "Konten aus – Anmeldung mit LOGIN_PASSWORD (Browser-Dialog)");
    }
    match backend_raw(&s, "/admin/accounts/verify", json!({ "username": req.username, "password": req.password })).await {
        Ok((st, p)) if st.is_success() && can_testadmin(&p) => {
            let name = p["username"].as_str().unwrap_or("").to_string();
            tracing::info!("Test-Admin: {name} angemeldet");
            start_session(&s, &name, Json(json!({ "ok": true })).into_response())
        }
        Ok((st, _)) if st.is_success() => fail(StatusCode::FORBIDDEN, "Dein Konto hat kein Recht für den Test-Admin"),
        Ok((st, body)) => fail(st, body["error"].as_str().unwrap_or("Anmeldung fehlgeschlagen").to_string()),
        Err(r) => r,
    }
}

async fn logout(State(s): State<Shared>, headers: HeaderMap) -> Response {
    if let Some(sid) = session_id(&headers) {
        s.admin_sessions.lock().unwrap().remove(&sid);
    }
    let mut res = Json(json!({ "ok": true })).into_response();
    if let Ok(v) = format!("{COOKIE}=; Path=/admin; HttpOnly; Secure; SameSite=Lax; Max-Age=0").parse() {
        res.headers_mut().insert(header::SET_COOKIE, v);
    }
    res
}

async fn me(State(s): State<Shared>, headers: HeaderMap) -> Response {
    if let Some(r) = guard(&s, &headers, false).await {
        return r;
    }
    let username = session_user(&s, &headers).await;
    Json(json!({ "username": username, "accounts": accounts_mode(&s) })).into_response()
}

#[derive(Deserialize)]
struct TicketQuery {
    #[serde(default)]
    ticket: String,
}

/// Aus dem Dev-Panel herüberkommen: Ticket beim Backend einlösen, Sitzung starten
async fn sso(State(s): State<Shared>, Query(q): Query<TicketQuery>) -> Response {
    match backend_raw(&s, "/admin/sso/redeem", json!({ "ticket": q.ticket })).await {
        Ok((st, p)) if st.is_success() && can_testadmin(&p) => {
            let name = p["username"].as_str().unwrap_or("").to_string();
            start_session(&s, &name, Redirect::to("/admin").into_response())
        }
        _ => Redirect::to("/admin/login?abgelaufen").into_response(),
    }
}

/// Zum Dev-Panel wechseln: Ticket für den angemeldeten Admin ausstellen lassen
async fn to_dev(State(s): State<Shared>, headers: HeaderMap) -> Response {
    if let Some(r) = guard(&s, &headers, true).await {
        return r;
    }
    let Some(username) = session_user(&s, &headers).await else {
        return fail(StatusCode::BAD_REQUEST, "nur mit Admin-Konto");
    };
    match backend_raw(&s, "/admin/sso/issue", json!({ "username": username })).await {
        Ok((st, t)) if st.is_success() => {
            let url = format!("{}/dev/sso?ticket={}", s.cfg.frontend_url.trim_end_matches('/'), t["ticket"].as_str().unwrap_or(""));
            Json(json!({ "url": url })).into_response()
        }
        Ok((st, _)) => fail(st, "Ticket nicht ausgestellt"),
        Err(r) => r,
    }
}

fn random_key() -> String {
    let mut buf = [0u8; 16];
    rand::thread_rng().fill_bytes(&mut buf);
    buf.iter().map(|b| format!("{b:02x}")).collect()
}

/// Spalte `login_key` nachrüsten (ältere DBs) und jedem User ohne Link einen geben.
pub fn ensure_login_keys(db: &Connection) -> rusqlite::Result<()> {
    let has_column: bool =
        db.query_row("SELECT count(*) > 0 FROM pragma_table_info('users') WHERE name = 'login_key'", [], |r| r.get(0))?;
    if !has_column {
        db.execute_batch("ALTER TABLE users ADD COLUMN login_key TEXT;")?;
    }
    db.execute_batch("CREATE UNIQUE INDEX IF NOT EXISTS users_login_key ON users(login_key);")?;
    let missing: Vec<i64> = db
        .prepare("SELECT id FROM users WHERE login_key IS NULL")?
        .query_map([], |r| r.get(0))?
        .collect::<Result<_, _>>()?;
    for id in missing {
        db.execute("UPDATE users SET login_key = ?1 WHERE id = ?2", params![random_key(), id])?;
    }
    Ok(())
}

async fn page(State(s): State<Shared>, headers: HeaderMap) -> Response {
    if accounts_mode(&s) && session_user(&s, &headers).await.is_none() {
        return Redirect::to("/admin/login").into_response();
    }
    if let Some(r) = guard(&s, &headers, false).await {
        return r;
    }
    Html(PAGE).into_response()
}

// ==================== Spiele (Backend) ====================

async fn backend(s: &AppState, method: reqwest::Method, path: &str, body: Option<Value>) -> Result<Value, Response> {
    let (Some(base), Some(token)) = (&s.cfg.backend_url, &s.cfg.admin_token) else {
        return Err(fail(StatusCode::SERVICE_UNAVAILABLE, "BACKEND_URL / ADMIN_TOKEN nicht gesetzt"));
    };
    let mut req = reqwest::Client::new()
        .request(method, format!("{}{path}", base.trim_end_matches('/')))
        .bearer_auth(token)
        .timeout(Duration::from_secs(5));
    if let Some(body) = body {
        req = req.json(&body);
    }
    let res = req
        .send()
        .await
        .map_err(|e| fail(StatusCode::BAD_GATEWAY, format!("Backend nicht erreichbar: {e}")))?;
    let status = res.status();
    if !status.is_success() {
        return Err(fail(StatusCode::BAD_GATEWAY, format!("Backend antwortet {status}")));
    }
    Ok(res.json().await.unwrap_or(Value::Null))
}

async fn games(State(s): State<Shared>, headers: HeaderMap) -> Response {
    if let Some(r) = guard(&s, &headers, false).await {
        return r;
    }
    match backend(&s, reqwest::Method::GET, "/admin/games", None).await {
        Ok(v) => Json(v).into_response(),
        Err(r) => r,
    }
}

#[derive(Deserialize)]
struct EndGame {
    /// `abort` | `draw` | `win0` | `win1` – prüft das Backend
    result: String,
}

/// Spiel beenden: abbrechen, Unentschieden oder Sieg für einen Sitzplatz (zum Testen der Spielenden).
async fn end_game(State(s): State<Shared>, headers: HeaderMap, Path(id): Path<String>, Json(req): Json<EndGame>) -> Response {
    if let Some(r) = guard(&s, &headers, true).await {
        return r;
    }
    if !id.chars().all(|c| c.is_ascii_alphanumeric()) {
        return fail(StatusCode::BAD_REQUEST, "ungültige Spiel-ID");
    }
    match backend(&s, reqwest::Method::POST, &format!("/admin/games/{id}/end"), Some(json!(req.result))).await {
        Ok(_) => StatusCode::NO_CONTENT.into_response(),
        Err(r) => r,
    }
}

// ==================== Spieler ====================

async fn users(State(s): State<Shared>, headers: HeaderMap) -> Response {
    if let Some(r) = guard(&s, &headers, false).await {
        return r;
    }
    let db = s.db.lock().unwrap();
    let rows = db
        .prepare(
            "SELECT u.id, u.username, u.login_key, (SELECT count(*) FROM decks d WHERE d.user_id = u.id)
               FROM users u ORDER BY u.id",
        )
        .and_then(|mut st| {
            st.query_map([], |r| {
                Ok(json!({
                    "id": r.get::<_, i64>(0)?,
                    "name": r.get::<_, String>(1)?,
                    "link": format!("{}/l/{}", s.cfg.public_url, r.get::<_, String>(2)?),
                    "decks": r.get::<_, i64>(3)?,
                }))
            })?
            .collect::<Result<Vec<_>, _>>()
        });
    match rows {
        Ok(list) => Json(list).into_response(),
        Err(e) => db_err(e),
    }
}

#[derive(Deserialize)]
struct NewUser {
    name: String,
}

/// Neuer Spieler: besitzt jede Kartenvariante, bekommt ein Startdeck aus zufälligen Basiskarten.
async fn create_user(State(s): State<Shared>, headers: HeaderMap, Json(req): Json<NewUser>) -> Response {
    if let Some(r) = guard(&s, &headers, true).await {
        return r;
    }
    let name = req.name.trim();
    if name.is_empty() || name.chars().count() > 30 {
        return fail(StatusCode::BAD_REQUEST, "Name: 1–30 Zeichen");
    }
    let mut db = s.db.lock().unwrap();
    let result = (|| -> rusqlite::Result<Option<i64>> {
        let tx = db.transaction()?;
        let taken: bool = tx.query_row("SELECT count(*) > 0 FROM users WHERE username = ?1", [name], |r| r.get(0))?;
        if taken {
            return Ok(None);
        }
        let id: i64 = tx.query_row("SELECT max(2000, coalesce(max(id), 0) + 1) FROM users", [], |r| r.get(0))?;
        tx.execute(
            "INSERT INTO users (id, username, avatar, token, login_key) VALUES (?1, ?2, '', ?3, ?4)",
            params![id, name, format!("dev-user-token-{id}"), random_key()],
        )?;
        tx.execute("INSERT INTO user_cards (user_id, variant_id) SELECT ?1, id FROM card_variants", [id])?;
        tx.execute("INSERT INTO decks (user_id, name) VALUES (?1, 'Startdeck')", [id])?;
        let deck_id = tx.last_insert_rowid();
        tx.execute(
            "INSERT INTO deck_cards (deck_id, user_card_id)
             SELECT ?1, MIN(uc.id) FROM user_cards uc JOIN card_variants cv ON cv.id = uc.variant_id
              WHERE uc.user_id = ?2 GROUP BY cv.base_card_id ORDER BY random() LIMIT ?3",
            params![deck_id, id, STARTER_DECK_SIZE],
        )?;
        tx.commit()?;
        Ok(Some(id))
    })();
    match result {
        Ok(Some(id)) => (StatusCode::CREATED, Json(json!({ "id": id }))).into_response(),
        Ok(None) => fail(StatusCode::CONFLICT, "Name schon vergeben"),
        Err(e) => db_err(e),
    }
}

/// Neuer Login-Link – der alte funktioniert danach nicht mehr.
async fn new_link(State(s): State<Shared>, headers: HeaderMap, Path(id): Path<i64>) -> Response {
    if let Some(r) = guard(&s, &headers, true).await {
        return r;
    }
    let n = s.db.lock().unwrap().execute("UPDATE users SET login_key = ?1 WHERE id = ?2", params![random_key(), id]);
    match n {
        Ok(0) => fail(StatusCode::NOT_FOUND, "User nicht gefunden"),
        Ok(_) => StatusCode::NO_CONTENT.into_response(),
        Err(e) => db_err(e),
    }
}

/// Spieler mit Karten und Decks löschen. Seine Spielergebnisse bleiben in der Historie.
async fn delete_user(State(s): State<Shared>, headers: HeaderMap, Path(id): Path<i64>) -> Response {
    if let Some(r) = guard(&s, &headers, true).await {
        return r;
    }
    let mut db = s.db.lock().unwrap();
    let result = (|| -> rusqlite::Result<usize> {
        let tx = db.transaction()?;
        tx.execute("DELETE FROM deck_cards WHERE deck_id IN (SELECT id FROM decks WHERE user_id = ?1)", [id])?;
        tx.execute("DELETE FROM decks WHERE user_id = ?1", [id])?;
        tx.execute("DELETE FROM user_cards WHERE user_id = ?1", [id])?;
        let n = tx.execute("DELETE FROM users WHERE id = ?1", [id])?;
        tx.commit()?;
        Ok(n)
    })();
    match result {
        Ok(0) => fail(StatusCode::NOT_FOUND, "User nicht gefunden"),
        Ok(_) => {
            tracing::warn!("Admin: User {id} gelöscht");
            StatusCode::NO_CONTENT.into_response()
        }
        Err(e) => db_err(e),
    }
}

// ==================== Karten ====================

/// Alle Kartenwerte auf den Stand aus `cards.json` zurücksetzen (Basiskarte N = N-ter Eintrag, wie beim Befüllen).
async fn reset_cards(State(s): State<Shared>, headers: HeaderMap) -> Response {
    if let Some(r) = guard(&s, &headers, true).await {
        return r;
    }
    let defs: Vec<CardDef> = match serde_json::from_str(CARDS) {
        Ok(d) => d,
        Err(e) => return fail(StatusCode::INTERNAL_SERVER_ERROR, format!("cards.json: {e}")),
    };
    let mut db = s.db.lock().unwrap();
    let result = (|| -> rusqlite::Result<()> {
        let tx = db.transaction()?;
        for (i, card) in defs.iter().enumerate() {
            let c = &card.stats;
            for (unit, value) in [("REP", c.rep), ("DIP", c.dip), ("AGG", c.agg), ("END", c.end), ("TAC", c.tac), ("ACT", c.act)] {
                tx.execute(
                    "UPDATE base_card_stats SET value = ?1 WHERE base_card_id = ?2 AND unit = ?3",
                    params![value, i as i64 + 1, unit],
                )?;
            }
        }
        tx.commit()
    })();
    match result {
        Ok(()) => {
            tracing::warn!("Admin: Kartenwerte auf cards.json zurückgesetzt");
            StatusCode::NO_CONTENT.into_response()
        }
        Err(e) => db_err(e),
    }
}

async fn cards(State(s): State<Shared>, headers: HeaderMap) -> Response {
    if let Some(r) = guard(&s, &headers, false).await {
        return r;
    }
    let db = s.db.lock().unwrap();
    let base = db
        .prepare(
            "SELECT bc.id, bc.name, bc.card_set,
                    (SELECT image_path FROM card_variants cv WHERE cv.base_card_id = bc.id ORDER BY cv.id LIMIT 1)
               FROM base_cards bc ORDER BY bc.id",
        )
        .and_then(|mut st| {
            st.query_map([], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?, r.get::<_, String>(2)?, r.get::<_, String>(3)?)))?
                .collect::<Result<Vec<_>, _>>()
        });
    let base = match base {
        Ok(b) => b,
        Err(e) => return db_err(e),
    };
    let mut stats = match db.prepare("SELECT unit, value FROM base_card_stats WHERE base_card_id = ?1") {
        Ok(st) => st,
        Err(e) => return db_err(e),
    };
    let mut list = Vec::with_capacity(base.len());
    for (id, name, set, image) in base {
        let values: Result<BTreeMap<String, i64>, _> =
            stats.query_map([id], |r| Ok((r.get(0)?, r.get(1)?))).and_then(|rows| rows.collect());
        match values {
            Ok(values) => list.push(json!({
                "id": id, "name": name, "set": set,
                "image": image_url(&s.cfg, id, &image),
                "stats": values,
            })),
            Err(e) => return db_err(e),
        }
    }
    Json(list).into_response()
}

#[derive(Deserialize)]
struct CardUpdate {
    stats: BTreeMap<String, i64>,
}

/// Werte ändern – gilt ab dem nächsten Spiel (das Backend lädt die Decks beim Spielstart).
async fn update_card(State(s): State<Shared>, headers: HeaderMap, Path(id): Path<i64>, Json(req): Json<CardUpdate>) -> Response {
    if let Some(r) = guard(&s, &headers, true).await {
        return r;
    }
    if let Some((unit, _)) = req.stats.iter().find(|(u, v)| !STAT_UNITS.contains(&u.as_str()) || !(0..=99).contains(*v)) {
        return fail(StatusCode::BAD_REQUEST, format!("{unit}: nur REP/DIP/AGG/END/TAC/ACT mit 0–99"));
    }
    let mut db = s.db.lock().unwrap();
    let result = (|| -> rusqlite::Result<usize> {
        let tx = db.transaction()?;
        let mut n = 0;
        for (unit, value) in &req.stats {
            n += tx.execute(
                "UPDATE base_card_stats SET value = ?1 WHERE base_card_id = ?2 AND unit = ?3",
                params![value, id, unit],
            )?;
        }
        tx.commit()?;
        Ok(n)
    })();
    match result {
        Ok(0) => fail(StatusCode::NOT_FOUND, "Karte nicht gefunden"),
        Ok(_) => StatusCode::NO_CONTENT.into_response(),
        Err(e) => db_err(e),
    }
}

// ==================== Historie ====================

const HISTORY_LIMIT: i64 = 200;

/// Gespeicherte Ergebnisse, neueste zuerst. Kartennamen der Runden aus den Basiskarten.
async fn history(State(s): State<Shared>, headers: HeaderMap) -> Response {
    if let Some(r) = guard(&s, &headers, false).await {
        return r;
    }
    let db = s.db.lock().unwrap();
    let result = (|| -> rusqlite::Result<Value> {
        let count: i64 = db.query_row("SELECT count(*) FROM match_results", [], |r| r.get(0))?;
        let names: BTreeMap<i64, String> = db
            .prepare("SELECT id, name FROM base_cards")?
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?
            .collect::<Result<_, _>>()?;
        let card = |v: &Value| v.as_i64().and_then(|id| names.get(&id)).cloned().unwrap_or_else(|| format!("#{v}"));
        let rows: Vec<(i64, String, String)> = db
            .prepare("SELECT id, fought_at, payload FROM match_results ORDER BY id DESC LIMIT ?1")?
            .query_map([HISTORY_LIMIT], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?
            .collect::<Result<_, _>>()?;
        let results: Vec<Value> = rows
            .into_iter()
            .map(|(id, fought_at, payload)| {
                let p: Value = serde_json::from_str(&payload).unwrap_or(Value::Null);
                let rounds: Vec<Value> = p["raw_data"]
                    .as_array()
                    .map(|rs| {
                        rs.iter()
                            .map(|r| {
                                json!({
                                    "round": r["round_number"],
                                    "cards": [card(&r["player1_card_id"]), card(&r["player2_card_id"])],
                                    "attacker": r["trait_selector"],
                                    "stat": r["selected_trait"],
                                    "winner": r["winner"],
                                })
                            })
                            .collect()
                    })
                    .unwrap_or_default();
                json!({
                    "id": id,
                    "fought_at": fought_at,
                    "mode": p["gamemode"],
                    "pvp": p["pvp_flag"] == 1,
                    "winner": { "id": p["winner_id"], "name": p["winner_username"], "points": p["winner_points"] },
                    "loser": { "id": p["loser_id"], "name": p["loser_username"], "points": p["loser_points"] },
                    "rounds": rounds,
                })
            })
            .collect();
        Ok(json!({ "count": count, "results": results }))
    })();
    match result {
        Ok(v) => Json(v).into_response(),
        Err(e) => db_err(e),
    }
}

/// Einzelnes Ergebnis löschen (z.B. ein Testspiel, das die Bestenliste verfälscht).
async fn delete_result(State(s): State<Shared>, headers: HeaderMap, Path(id): Path<i64>) -> Response {
    if let Some(r) = guard(&s, &headers, true).await {
        return r;
    }
    match s.db.lock().unwrap().execute("DELETE FROM match_results WHERE id = ?1", [id]) {
        Ok(0) => fail(StatusCode::NOT_FOUND, "Ergebnis nicht gefunden"),
        Ok(_) => StatusCode::NO_CONTENT.into_response(),
        Err(e) => db_err(e),
    }
}

/// Alle Spielergebnisse löschen (Historie und Bestenliste beginnen neu).
async fn reset_history(State(s): State<Shared>, headers: HeaderMap) -> Response {
    if let Some(r) = guard(&s, &headers, true).await {
        return r;
    }
    match s.db.lock().unwrap().execute("DELETE FROM match_results", []) {
        Ok(n) => {
            tracing::warn!("Admin: Spielhistorie zurückgesetzt ({n} Einträge)");
            StatusCode::NO_CONTENT.into_response()
        }
        Err(e) => db_err(e),
    }
}
