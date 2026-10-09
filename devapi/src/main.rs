//! Nachbau der pr0data-API (tcg.pr0data.com) mit Dummy-Daten aus SQLite.
//! NUR für Entwicklung und Tests – niemals als Ersatz für pr0data in Produktion.
//!
//! - `/`: Login-Seite – Dummy-User wählen, JWT wird ausgestellt und ans Frontend
//!   weitergeleitet (`?userToken=...`), wie bei pr0data. Optional per Passwort geschützt.
//! - `/api/...`: die Endpunkte, die der Arena-Server benutzt (inkl. `getsettings`)
//! - `/images/card/N.svg`: generierte Platzhalterbilder
//! - `/health`: Healthcheck

// Fehler sind hier direkt HTTP-Antworten (`Result<Response, Response>` mit `?`) – bewusst so,
// für ein Testwerkzeug ist die Größe der Fehlervariante egal.
#![allow(clippy::result_large_err)]

use std::sync::{Arc, Mutex};

use axum::extract::{Path, Query, State};
use axum::http::{header, HeaderMap, StatusCode};
use axum::response::{Html, IntoResponse, Redirect, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

const SEED: &str = include_str!("../seed.sql");

struct Config {
    port: u16,
    /// Wie der Browser die devapi erreicht (für Bild-URLs)
    public_url: String,
    /// `iss`/`aud` im JWT – muss der `API_BASE_URL` des Arena-Servers entsprechen
    issuer: String,
    frontend_url: String,
    db_path: String,
    jwt_secret: String,
    arena_key: String,
    /// Optional: Passwort für die Dummy-Login-Seite (Pflicht, wenn die devapi öffentlich erreichbar ist)
    login_password: Option<String>,
}

impl Config {
    fn from_env() -> Self {
        let var = |k: &str, d: &str| std::env::var(k).unwrap_or_else(|_| d.to_string());
        let public_url = var("PUBLIC_URL", "http://localhost:8090");
        Self {
            port: var("PORT", "8090").parse().expect("PORT muss eine Zahl sein"),
            issuer: var("ISSUER", &public_url),
            public_url,
            frontend_url: var("FRONTEND_URL", "http://localhost:5173"),
            db_path: var("DB_PATH", ":memory:"),
            jwt_secret: secret("JWT_SECRET"),
            arena_key: secret("ARENA_KEY"),
            login_password: optional_secret("LOGIN_PASSWORD"),
        }
    }
}

/// Wie `secret`, aber optional (nicht gesetzt → `None`).
fn optional_secret(name: &str) -> Option<String> {
    let set = std::env::var(format!("{name}_FILE")).is_ok() || std::env::var(name).is_ok();
    set.then(|| secret(name)).filter(|v| !v.is_empty())
}

/// Basic Auth für die Login-Seite: jeder Benutzername, Passwort = LOGIN_PASSWORD.
/// `Some(Antwort)` = abgewiesen
fn require_login_password(state: &AppState, headers: &HeaderMap) -> Option<Response> {
    use base64::Engine;
    let Some(expected) = &state.cfg.login_password else { return None };
    let given = headers
        .get(header::AUTHORIZATION)
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.strip_prefix("Basic "))
        .and_then(|b| base64::engine::general_purpose::STANDARD.decode(b).ok())
        .and_then(|b| String::from_utf8(b).ok())
        .and_then(|s| s.split_once(':').map(|(_, pw)| pw.to_string()));
    let ok = given.is_some_and(|pw| {
        let (a, b) = (pw.as_bytes(), expected.as_bytes());
        a.len() == b.len() && a.iter().zip(b).fold(0u8, |acc, (x, y)| acc | (x ^ y)) == 0
    });
    if ok {
        None
    } else {
        Some((
            StatusCode::UNAUTHORIZED,
            [(header::WWW_AUTHENTICATE, "Basic realm=\"pr0arena devapi\"")],
            "Passwort nötig",
        )
            .into_response())
    }
}

/// Liest ein Secret aus `<NAME>_FILE` (Docker Secret) oder `<NAME>`.
fn secret(name: &str) -> String {
    if let Ok(path) = std::env::var(format!("{name}_FILE")) {
        return std::fs::read_to_string(&path)
            .unwrap_or_else(|e| panic!("{name}_FILE ({path}) nicht lesbar: {e}"))
            .trim()
            .to_string();
    }
    std::env::var(name).unwrap_or_else(|_| panic!("{name} oder {name}_FILE muss gesetzt sein"))
}

struct AppState {
    cfg: Config,
    db: Mutex<Connection>,
}

type Shared = Arc<AppState>;

#[tokio::main]
async fn main() {
    tracing_subscriber::fmt()
        .with_env_filter(std::env::var("RUST_LOG").unwrap_or_else(|_| "info".into()))
        .init();

    let cfg = Config::from_env();
    let db = Connection::open(&cfg.db_path).expect("DB öffnen");
    db.execute_batch("PRAGMA foreign_keys = ON;").unwrap();
    let empty: bool = db
        .query_row("SELECT count(*) = 0 FROM sqlite_master WHERE name = 'users'", [], |r| r.get(0))
        .unwrap();
    if empty {
        db.execute_batch(SEED).expect("seed.sql einspielen");
        tracing::info!("Dummy-Daten eingespielt ({})", cfg.db_path);
    }

    let addr = format!("0.0.0.0:{}", cfg.port);
    tracing::warn!("devapi läuft auf {addr} – NUR für Entwicklung/Tests!");
    if cfg.login_password.is_none() {
        tracing::warn!("Login-Seite ohne Passwort – nicht öffentlich betreiben (LOGIN_PASSWORD_FILE setzen)");
    }
    let state = Arc::new(AppState { cfg, db: Mutex::new(db) });

    let app = Router::new()
        .route("/", get(login_page))
        .route("/health", get(|| async { "OK" }))
        .route("/login/:user_id", get(login))
        .route("/images/card/:file", get(card_image))
        .route("/api/getsettings", get(get_settings))
        .route("/api/getuserprofile", get(get_user_profile))
        .route("/api/getuserdecks", get(get_user_decks))
        .route("/api/getdeckcards", get(get_deck_cards))
        .route("/api/getrandomdeck", get(get_random_deck))
        .route("/api/getusercards", get(get_user_cards))
        .route("/api/getmatchresults", get(get_match_results))
        .route("/api/savematchresult", post(save_match_result))
        .route("/api/saveuserdeck", post(save_user_deck))
        .route("/api/deletedeck", post(delete_deck))
        .with_state(state);

    let listener = tokio::net::TcpListener::bind(&addr).await.unwrap();
    axum::serve(listener, app).await.unwrap();
}

// ==================== Antworten im pr0data-Format ====================

fn ok<T: Serialize>(function: &str, data: T) -> Response {
    Json(json!({ "ok": true, "function": function, "data": data, "error": null })).into_response()
}

fn fail(status: StatusCode, msg: impl Into<String>) -> Response {
    let msg = msg.into();
    (status, Json(json!({ "ok": false, "function": "", "data": null, "error": msg }))).into_response()
}

type ApiResult = Result<Response, Response>;

fn db_err(e: rusqlite::Error) -> Response {
    tracing::error!("DB-Fehler: {e}");
    fail(StatusCode::INTERNAL_SERVER_ERROR, format!("DB-Fehler: {e}"))
}

/// Server-Key prüfen (`X-ARENA-KEY`), wie pr0data es für den Arena-Server verlangt.
fn require_server_key(state: &AppState, headers: &HeaderMap) -> Result<(), Response> {
    match headers.get("X-ARENA-KEY").and_then(|v| v.to_str().ok()) {
        Some(k) if k == state.cfg.arena_key => Ok(()),
        Some(_) => Err(fail(StatusCode::FORBIDDEN, "invalid key")),
        None => Err(fail(StatusCode::UNAUTHORIZED, "missing X-ARENA-KEY")),
    }
}

// ==================== Login (Ersatz für den pr0data-Login) ====================

async fn login_page(State(s): State<Shared>, headers: HeaderMap) -> Response {
    if let Some(r) = require_login_password(&s, &headers) {
        return r;
    }
    let db = s.db.lock().unwrap();
    let mut stmt = db.prepare("SELECT id, username FROM users ORDER BY id").unwrap();
    let users: Vec<(i64, String)> = stmt
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))
        .unwrap()
        .filter_map(Result::ok)
        .collect();
    let buttons: String = users
        .iter()
        .map(|(id, name)| format!(r#"<a class="btn" href="/login/{id}">{}</a>"#, escape_html(name)))
        .collect();
    Html(format!(
        r#"<!doctype html><meta charset="utf-8"><title>pr0arena devapi</title>
<style>body{{font-family:sans-serif;background:#161618;color:#f2f5f4;display:grid;place-items:center;height:100vh;margin:0}}
.btn{{display:block;margin:.6rem 0;padding:.8rem 1.4rem;background:#ee4d2e;color:#fff;text-decoration:none;border-radius:6px;text-align:center}}
small{{color:#888}}</style>
<main><h1>Dummy-Login</h1><p>Als welcher User spielen?</p>{buttons}
<small>Nur für Entwicklung · Weiterleitung nach {}</small></main>"#,
        escape_html(&s.cfg.frontend_url)
    ))
    .into_response()
}

fn escape_html(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

#[derive(Serialize)]
struct JwtUser {
    user_id: i64,
    username: String,
    avatar: String,
    token: String,
}

#[derive(Serialize)]
struct Claims {
    user: JwtUser,
    roles: Vec<String>,
    iss: String,
    aud: String,
    iat: i64,
    nbf: i64,
    exp: i64,
}

async fn login(State(s): State<Shared>, Path(user_id): Path<i64>, headers: HeaderMap) -> Response {
    if let Some(r) = require_login_password(&s, &headers) {
        return r;
    }
    let user = {
        let db = s.db.lock().unwrap();
        db.query_row(
            "SELECT id, username, avatar, token FROM users WHERE id = ?1",
            [user_id],
            |r| Ok(JwtUser { user_id: r.get(0)?, username: r.get(1)?, avatar: r.get(2)?, token: r.get(3)? }),
        )
        .optional()
    };
    let user = match user {
        Ok(Some(u)) => u,
        Ok(None) => return (StatusCode::NOT_FOUND, "User nicht gefunden").into_response(),
        Err(e) => return db_err(e),
    };

    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_secs() as i64;
    let claims = Claims {
        user,
        roles: vec!["user".into()],
        iss: s.cfg.issuer.clone(),
        aud: s.cfg.issuer.clone(),
        iat: now,
        nbf: now,
        exp: now + 24 * 3600,
    };
    let token = jsonwebtoken::encode(
        &jsonwebtoken::Header::default(),
        &claims,
        &jsonwebtoken::EncodingKey::from_secret(s.cfg.jwt_secret.as_bytes()),
    )
    .expect("JWT signieren");

    Redirect::to(&format!("{}/?userToken={token}", s.cfg.frontend_url)).into_response()
}

// ==================== Bilder ====================

async fn card_image(State(s): State<Shared>, Path(file): Path<String>) -> Response {
    let Some(id) = file.strip_suffix(".svg").and_then(|n| n.parse::<i64>().ok()) else {
        return StatusCode::NOT_FOUND.into_response();
    };
    let name: Option<String> = s
        .db
        .lock()
        .unwrap()
        .query_row("SELECT name FROM base_cards WHERE id = ?1", [id], |r| r.get(0))
        .optional()
        .ok()
        .flatten();
    let Some(name) = name else { return StatusCode::NOT_FOUND.into_response() };

    let hue = (id * 47) % 360;
    let svg = format!(
        r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 300 420">
<defs><linearGradient id="g" x1="0" y1="0" x2="1" y2="1">
<stop offset="0" stop-color="hsl({hue},60%,45%)"/><stop offset="1" stop-color="hsl({hue},60%,20%)"/></linearGradient></defs>
<rect width="300" height="420" rx="18" fill="url(#g)"/>
<circle cx="150" cy="170" r="80" fill="rgba(255,255,255,.15)"/>
<text x="150" y="195" font-family="sans-serif" font-size="72" text-anchor="middle" fill="#fff">#{id}</text>
<text x="150" y="360" font-family="sans-serif" font-size="22" text-anchor="middle" fill="#fff">{name}</text>
</svg>"##,
        name = name.replace('&', "&amp;").replace('<', "&lt;")
    );
    ([(header::CONTENT_TYPE, "image/svg+xml")], svg).into_response()
}

// ==================== API ====================

#[derive(Deserialize)]
struct UserIdQuery {
    user_id: Option<i64>,
}

#[derive(Deserialize)]
struct DeckIdQuery {
    deck_id: i64,
}

async fn get_settings(State(s): State<Shared>, headers: HeaderMap) -> ApiResult {
    require_server_key(&s, &headers)?;
    let db = s.db.lock().unwrap();
    let payload: String = db.query_row("SELECT payload FROM settings WHERE id = 1", [], |r| r.get(0)).map_err(db_err)?;
    let settings: Value = serde_json::from_str(&payload)
        .map_err(|e| fail(StatusCode::INTERNAL_SERVER_ERROR, format!("settings kein gültiges JSON: {e}")))?;
    Ok(ok("getsettings", settings))
}

/// Mit Server-Key + `?user_id=` oder mit User-Token im `X-ARENA-KEY`.
async fn get_user_profile(State(s): State<Shared>, headers: HeaderMap, Query(q): Query<UserIdQuery>) -> ApiResult {
    let key = headers.get("X-ARENA-KEY").and_then(|v| v.to_str().ok()).unwrap_or_default();
    let db = s.db.lock().unwrap();
    let user_id: Option<i64> = if key == s.cfg.arena_key {
        q.user_id
    } else {
        db.query_row("SELECT id FROM users WHERE token = ?1", [key], |r| r.get(0)).optional().map_err(db_err)?
    };
    let Some(user_id) = user_id else { return Err(fail(StatusCode::UNAUTHORIZED, "unknown user")) };

    let profile = db
        .query_row("SELECT id, username, avatar FROM users WHERE id = ?1", [user_id], |r| {
            Ok(json!({ "id": r.get::<_, i64>(0)?, "username": r.get::<_, String>(1)?,
                        "avatar": r.get::<_, String>(2)?, "locale": "de" }))
        })
        .optional()
        .map_err(db_err)?
        .ok_or_else(|| fail(StatusCode::NOT_FOUND, "user not found"))?;
    let mut profile = profile;
    profile["decks"] = decks_of(&db, user_id).map_err(db_err)?;
    Ok(ok("getuserprofile", profile))
}

fn decks_of(db: &Connection, user_id: i64) -> rusqlite::Result<Value> {
    let mut stmt = db.prepare("SELECT id, name, created_at FROM decks WHERE user_id = ?1 ORDER BY id")?;
    let decks: Vec<Value> = stmt
        .query_map([user_id], |r| {
            Ok(json!({ "id": r.get::<_, i64>(0)?, "name": r.get::<_, String>(1)?, "created_at": r.get::<_, String>(2)? }))
        })?
        .collect::<Result<_, _>>()?;
    Ok(Value::Array(decks))
}

async fn get_user_decks(State(s): State<Shared>, headers: HeaderMap, Query(q): Query<UserIdQuery>) -> ApiResult {
    require_server_key(&s, &headers)?;
    let user_id = q.user_id.ok_or_else(|| fail(StatusCode::BAD_REQUEST, "user_id fehlt"))?;
    let db = s.db.lock().unwrap();
    Ok(ok("getuserdecks", decks_of(&db, user_id).map_err(db_err)?))
}

/// Karten eines Decks im pr0data-Format (`combat_values` mit Werten als String).
fn deck_cards(db: &Connection, public_url: &str, deck_id: i64) -> rusqlite::Result<Vec<Value>> {
    let mut stmt = db.prepare(
        "SELECT uc.id, bc.id, bc.name, bc.image_url
           FROM deck_cards dc
           JOIN user_cards uc ON uc.id = dc.user_card_id
           JOIN base_cards bc ON bc.id = uc.base_card_id
          WHERE dc.deck_id = ?1 ORDER BY uc.id",
    )?;
    let rows: Vec<(i64, i64, String, String)> = stmt
        .query_map([deck_id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))?
        .collect::<Result<_, _>>()?;

    let mut stats = db.prepare("SELECT unit, value FROM base_card_stats WHERE base_card_id = ?1 ORDER BY rowid")?;
    rows.into_iter()
        .map(|(id, base_id, name, image)| {
            let combat_values: Vec<Value> = stats
                .query_map([base_id], |r| {
                    Ok(json!({ "unit": r.get::<_, String>(0)?, "value": r.get::<_, i64>(1)?.to_string() }))
                })?
                .collect::<Result<_, _>>()?;
            Ok(json!({ "id": id, "card_name": name, "base_card_id": base_id,
                       "image_url": format!("{public_url}{image}"), "combat_values": combat_values }))
        })
        .collect()
}

async fn get_deck_cards(State(s): State<Shared>, headers: HeaderMap, Query(q): Query<DeckIdQuery>) -> ApiResult {
    require_server_key(&s, &headers)?;
    let db = s.db.lock().unwrap();
    Ok(ok("getdeckcards", deck_cards(&db, &s.cfg.public_url, q.deck_id).map_err(db_err)?))
}

/// Zufälliges Deck eines **anderen** Users (für KI-Gegner).
async fn get_random_deck(State(s): State<Shared>, headers: HeaderMap, Query(q): Query<UserIdQuery>) -> ApiResult {
    require_server_key(&s, &headers)?;
    let db = s.db.lock().unwrap();
    let deck = db
        .query_row(
            "SELECT d.id, d.user_id, d.name, d.created_at, u.username, u.avatar
               FROM decks d JOIN users u ON u.id = d.user_id
              WHERE d.user_id != ?1 AND EXISTS (SELECT 1 FROM deck_cards WHERE deck_id = d.id)
              ORDER BY random() LIMIT 1",
            [q.user_id.unwrap_or(0)],
            |r| {
                Ok(json!({ "id": r.get::<_, i64>(0)?, "user_id": r.get::<_, i64>(1)?, "name": r.get::<_, String>(2)?,
                    "created_at": r.get::<_, String>(3)?,
                    "user": { "id": r.get::<_, i64>(1)?, "username": r.get::<_, String>(4)?, "avatar": r.get::<_, String>(5)? } }))
            },
        )
        .optional()
        .map_err(db_err)?
        .ok_or_else(|| fail(StatusCode::NOT_FOUND, "kein Deck gefunden"))?;
    Ok(ok("getrandomdeck", deck))
}

async fn get_user_cards(State(s): State<Shared>, headers: HeaderMap, Query(q): Query<UserIdQuery>) -> ApiResult {
    require_server_key(&s, &headers)?;
    let user_id = q.user_id.ok_or_else(|| fail(StatusCode::BAD_REQUEST, "user_id fehlt"))?;
    let db = s.db.lock().unwrap();
    let mut stmt = db
        .prepare(
            "SELECT uc.id, bc.name, bc.id, bc.image_url FROM user_cards uc
               JOIN base_cards bc ON bc.id = uc.base_card_id WHERE uc.user_id = ?1 ORDER BY uc.id",
        )
        .map_err(db_err)?;
    let cards: Vec<Value> = stmt
        .query_map([user_id], |r| {
            Ok(json!({ "id": r.get::<_, i64>(0)?, "name": r.get::<_, String>(1)?, "internal_name": null,
                       "base_card_id": r.get::<_, i64>(2)?,
                       "thumbnail_url": format!("{}{}", s.cfg.public_url, r.get::<_, String>(3)?) }))
        })
        .map_err(db_err)?
        .collect::<Result<_, _>>()
        .map_err(db_err)?;
    Ok(ok("getusercards", cards))
}

async fn get_match_results(State(s): State<Shared>, headers: HeaderMap) -> ApiResult {
    require_server_key(&s, &headers)?;
    let db = s.db.lock().unwrap();
    let mut stmt = db.prepare("SELECT id, fought_at, payload FROM match_results ORDER BY id").map_err(db_err)?;
    let results: Vec<Value> = stmt
        .query_map([], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?, r.get::<_, String>(2)?)))
        .map_err(db_err)?
        .filter_map(Result::ok)
        .filter_map(|(id, fought_at, payload)| {
            let mut v: Value = serde_json::from_str(&payload).ok()?;
            v["id"] = json!(id);
            v["fought_at"] = json!(fought_at);
            Some(v)
        })
        .collect();
    Ok(ok("getmatchresults", results))
}

async fn save_match_result(State(s): State<Shared>, headers: HeaderMap, Json(body): Json<Value>) -> ApiResult {
    require_server_key(&s, &headers)?;
    for field in ["winner_id", "loser_id"] {
        if !body.get(field).is_some_and(Value::is_i64) {
            return Err(fail(StatusCode::BAD_REQUEST, format!("{field} fehlt")));
        }
    }
    let db = s.db.lock().unwrap();
    db.execute("INSERT INTO match_results (payload) VALUES (?1)", [body.to_string()]).map_err(db_err)?;
    tracing::info!("Match-Ergebnis gespeichert: {body}");
    Ok(Json(json!({ "ok": true, "error": null })).into_response())
}

#[derive(Deserialize)]
struct SaveDeck {
    user_id: i64,
    name: String,
    cards: Vec<i64>,
    deck_id: Option<i64>,
}

async fn save_user_deck(State(s): State<Shared>, headers: HeaderMap, Json(req): Json<SaveDeck>) -> ApiResult {
    require_server_key(&s, &headers)?;
    let mut db = s.db.lock().unwrap();
    let tx = db.transaction().map_err(db_err)?;

    for card in &req.cards {
        let owned: bool = tx
            .query_row("SELECT count(*) > 0 FROM user_cards WHERE id = ?1 AND user_id = ?2", params![card, req.user_id], |r| r.get(0))
            .map_err(db_err)?;
        if !owned {
            return Err(fail(StatusCode::BAD_REQUEST, format!("Karte {card} gehört nicht User {}", req.user_id)));
        }
    }

    let deck_id = match req.deck_id {
        Some(id) => {
            let n = tx
                .execute("UPDATE decks SET name = ?1 WHERE id = ?2 AND user_id = ?3", params![req.name, id, req.user_id])
                .map_err(db_err)?;
            if n == 0 {
                return Err(fail(StatusCode::NOT_FOUND, "Deck nicht gefunden"));
            }
            tx.execute("DELETE FROM deck_cards WHERE deck_id = ?1", [id]).map_err(db_err)?;
            id
        }
        None => {
            tx.execute("INSERT INTO decks (user_id, name) VALUES (?1, ?2)", params![req.user_id, req.name]).map_err(db_err)?;
            tx.last_insert_rowid()
        }
    };
    for card in &req.cards {
        tx.execute("INSERT OR IGNORE INTO deck_cards (deck_id, user_card_id) VALUES (?1, ?2)", params![deck_id, card])
            .map_err(db_err)?;
    }
    tx.commit().map_err(db_err)?;
    Ok(ok("saveuserdeck", json!({ "status": "ok", "deck_id": deck_id })))
}

#[derive(Deserialize)]
struct DeleteDeck {
    deck_id: i64,
}

async fn delete_deck(State(s): State<Shared>, headers: HeaderMap, Json(req): Json<DeleteDeck>) -> ApiResult {
    require_server_key(&s, &headers)?;
    let db = s.db.lock().unwrap();
    let n = db.execute("DELETE FROM decks WHERE id = ?1", [req.deck_id]).map_err(db_err)?;
    if n == 0 {
        return Err(fail(StatusCode::NOT_FOUND, "Deck nicht gefunden"));
    }
    Ok(ok("deletedeck", Value::Null))
}
