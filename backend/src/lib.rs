pub mod accounts;
pub mod api;
pub mod assets;
pub mod auth;
pub mod avatars;
pub mod boosters;
pub mod bot_names;
pub mod bots;
pub mod card_layouts;
pub mod card_repo;
pub mod cardbacks;
pub mod cards;
pub mod changelog;
pub mod config;
pub mod data;
pub mod deck_store;
pub mod decks;
pub mod dev;
pub mod draft;
pub mod draft_session;
pub mod engine;
pub mod game;
pub mod gdpr;
pub mod hashing;
pub mod hub;
pub mod integrity;
pub mod leaderboard;
pub mod modes;
pub mod net;
pub mod patchnotes;
pub mod player_accounts;
pub mod prefs;
pub mod results;
pub mod session;
pub mod settings;
pub mod tickets;
pub mod tournament;
pub mod user_error;

use std::sync::Arc;

use axum::extract::{Path, State};
use axum::http::{HeaderMap, HeaderValue, StatusCode, header};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};

use tower_http::services::ServeDir;
use tower_http::set_header::SetResponseHeaderLayer;

use crate::auth::JwtValidator;
use crate::config::Secret;
use crate::hub::Hub;
use crate::session::SessionSigner;

/// Gemeinsamer Zustand für alle Routen.
pub struct App {
    pub hub: Arc<Hub>,
    pub jwt: JwtValidator,
    pub sessions: SessionSigner,
    pub admin_token: Secret,
    /// pr0data holt damit Ergebnisse ab; `None` → Export aus
    pub export_api_key: Option<Secret>,
}

pub fn router(app: Arc<App>) -> Router {
    let dev = if app.hub.cfg.dev_panel { dev::routes() } else { Router::new() };
    // Live-Assets: Namen enthalten einen Zufallsteil und ändern sich nie → dauerhaft cachebar
    let live = match app.hub.assets.files_dir() {
        Some(dir) => Router::new()
            .nest_service("/live/files", ServeDir::new(dir))
            .layer(SetResponseHeaderLayer::overriding(
                header::CACHE_CONTROL,
                HeaderValue::from_static("public, max-age=31536000, immutable"),
            ))
            .layer(SetResponseHeaderLayer::overriding(header::X_CONTENT_TYPE_OPTIONS, HeaderValue::from_static("nosniff"))),
        None => Router::new(),
    };
    // Kartenbilder aus dem Karten-Repo (eigene Konten)
    let cards = match app.hub.cfg.cards_dir.as_deref() {
        Some(dir) => Router::new()
            .nest_service("/cards", ServeDir::new(dir))
            .layer(SetResponseHeaderLayer::overriding(header::CACHE_CONTROL, HeaderValue::from_static("public, max-age=86400")))
            .layer(SetResponseHeaderLayer::overriding(header::X_CONTENT_TYPE_OPTIONS, HeaderValue::from_static("nosniff"))),
        None => Router::new(),
    };
    // eigene Profilbilder: Namen enthalten einen Zufallsteil → dauerhaft cachebar
    let avatars = match app.hub.cfg.data_dir.as_deref().filter(|d| !d.is_empty()) {
        Some(d) => Router::new()
            .nest_service("/avatars", ServeDir::new(std::path::Path::new(d).join("avatars")))
            .layer(SetResponseHeaderLayer::overriding(
                header::CACHE_CONTROL,
                HeaderValue::from_static("public, max-age=31536000, immutable"),
            ))
            .layer(SetResponseHeaderLayer::overriding(header::X_CONTENT_TYPE_OPTIONS, HeaderValue::from_static("nosniff"))),
        None => Router::new(),
    };
    Router::new()
        .route("/ws", get(net::ws::handler))
        .route("/health", get(|| async { "OK" }))
        .route("/admin/status", get(admin_status))
        .route("/admin/games", get(admin_games))
        .route("/admin/games/:game_id/end", post(admin_end))
        // für den Test-Admin der devapi (Konten liegen hier); nur mit Admin-Token, von außen nicht erreichbar
        .route("/admin/accounts/verify", post(dev::backend_verify))
        .route("/admin/accounts/principal", post(dev::backend_principal))
        .route("/admin/sso/redeem", post(dev::backend_redeem))
        .route("/admin/sso/issue", post(dev::backend_issue))
        .merge(dev)
        .merge(live)
        .merge(cards)
        .merge(avatars)
        .route("/live/patchnotes.json", get(live_patchnotes))
        .route("/live/card-layouts.json", get(live_card_layouts))
        .route("/live/login.json", get(live_login))
        .route("/api/export/matchresults", get(export_matchresults))
        .with_state(app)
}

#[derive(serde::Deserialize)]
struct ExportQuery {
    #[serde(default)]
    after_id: i64,
    limit: Option<usize>,
}

/// Ergebnisse für pr0data: aufsteigend nach `id` ab `after_id`, `Authorization: Bearer <EXPORT_API_KEY>`.
/// pr0data merkt sich `next_after_id` und holt beim nächsten Mal nur Neues.
async fn export_matchresults(
    State(app): State<Arc<App>>,
    headers: HeaderMap,
    axum::extract::Query(q): axum::extract::Query<ExportQuery>,
) -> Response {
    let Some(key) = &app.export_api_key else {
        return (StatusCode::NOT_FOUND, "Export nicht eingerichtet").into_response();
    };
    let given = headers.get(header::AUTHORIZATION).and_then(|v| v.to_str().ok()).and_then(|v| v.strip_prefix("Bearer "));
    if !given.is_some_and(|g| constant_time_eq(g.as_bytes(), key.expose().as_bytes())) {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    let limit = q.limit.unwrap_or(500).clamp(1, 1000);
    match app.hub.results.after(q.after_id, limit) {
        Ok(results) => {
            let next = results.last().and_then(|r| r.id).unwrap_or(q.after_id);
            let more = results.len() == limit;
            Json(serde_json::json!({ "ok": true, "data": { "results": results, "next_after_id": next, "more": more }, "error": null }))
                .into_response()
        }
        Err(e) => {
            tracing::error!("Export: Ergebnisse nicht lesbar: {e}");
            StatusCode::INTERNAL_SERVER_ERROR.into_response()
        }
    }
}

/// Im Dev-Panel veröffentlichte Patchnotes (die Lobby ergänzt sie um die eingebauten)
async fn live_patchnotes(State(app): State<Arc<App>>) -> Response {
    ([(header::CACHE_CONTROL, "no-cache")], Json(app.hub.patchnotes.get())).into_response()
}

/// Für die Login-Seite (vor der Anmeldung): Registrieren und Anmelden erlaubt?
async fn live_login(State(app): State<Arc<App>>) -> Response {
    let body = serde_json::json!({ "signups": app.hub.feature("signups"), "logins": app.hub.feature("logins") });
    ([(header::CACHE_CONTROL, "no-store")], Json(body)).into_response()
}

/// Im Dev-Panel aufgezogene Wertfelder (das Frontend prüft sie vor den eingebauten)
async fn live_card_layouts(State(app): State<Arc<App>>) -> Response {
    ([(header::CACHE_CONTROL, "no-cache")], Json(app.hub.card_layouts.public())).into_response()
}

/// Admin-Zugriff nur mit `Authorization: Bearer <ADMIN_TOKEN>`.
fn is_admin(app: &App, headers: &HeaderMap) -> bool {
    headers
        .get("authorization")
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.strip_prefix("Bearer "))
        .is_some_and(|t| constant_time_eq(t.as_bytes(), app.admin_token.expose().as_bytes()))
}

pub(crate) fn constant_time_eq(a: &[u8], b: &[u8]) -> bool {
    a.len() == b.len() && a.iter().zip(b).fold(0u8, |acc, (x, y)| acc | (x ^ y)) == 0
}

async fn admin_status(State(app): State<Arc<App>>, headers: HeaderMap) -> Response {
    if !is_admin(&app, &headers) {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    let snapshot = app.hub.settings.get();
    Json(serde_json::json!({
        "games": app.hub.game_count(),
        "modes": snapshot.modes(),
        "bots_enabled": snapshot.bots_enabled,
        "settings_source": snapshot.source,
    }))
    .into_response()
}

async fn admin_games(State(app): State<Arc<App>>, headers: HeaderMap) -> Response {
    if !is_admin(&app, &headers) {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    Json(app.hub.games()).into_response()
}

async fn admin_end(
    State(app): State<Arc<App>>,
    headers: HeaderMap,
    Path(game_id): Path<String>,
    Json(result): Json<crate::engine::AdminResult>,
) -> Response {
    if !is_admin(&app, &headers) {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    if app.hub.end_game(&game_id, result.outcome()) {
        StatusCode::NO_CONTENT.into_response()
    } else {
        StatusCode::NOT_FOUND.into_response()
    }
}
