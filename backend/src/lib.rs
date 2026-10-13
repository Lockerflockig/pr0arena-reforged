pub mod accounts;
pub mod api;
pub mod assets;
pub mod auth;
pub mod bots;
pub mod cards;
pub mod changelog;
pub mod config;
pub mod data;
pub mod decks;
pub mod dev;
pub mod engine;
pub mod game;
pub mod hub;
pub mod leaderboard;
pub mod modes;
pub mod net;
pub mod patchnotes;
pub mod session;
pub mod settings;
pub mod user_error;

use std::sync::Arc;

use axum::extract::{Path, State};
use axum::http::{header, HeaderMap, HeaderValue, StatusCode};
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
        .route("/live/patchnotes.json", get(live_patchnotes))
        .with_state(app)
}

/// Im Dev-Panel veröffentlichte Patchnotes (die Lobby ergänzt sie um die eingebauten)
async fn live_patchnotes(State(app): State<Arc<App>>) -> Response {
    ([(header::CACHE_CONTROL, "no-cache")], Json(app.hub.patchnotes.get())).into_response()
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

#[derive(serde::Deserialize)]
#[serde(rename_all = "snake_case")]
enum AdminEnd {
    /// ohne Wertung
    Abort,
    /// Unentschieden (wird wie jedes Unentschieden nicht gemeldet)
    Draw,
    /// Sieg für Sitzplatz 0 bzw. 1 (wird gemeldet)
    Win0,
    Win1,
}

async fn admin_end(
    State(app): State<Arc<App>>,
    headers: HeaderMap,
    Path(game_id): Path<String>,
    Json(result): Json<AdminEnd>,
) -> Response {
    use crate::engine::{EndReason, Outcome, Seat};
    if !is_admin(&app, &headers) {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    let outcome = match result {
        AdminEnd::Abort => Outcome::draw(EndReason::Aborted),
        AdminEnd::Draw => Outcome::draw(EndReason::Admin),
        AdminEnd::Win0 => Outcome::win(Seat::One, EndReason::Admin),
        AdminEnd::Win1 => Outcome::win(Seat::Two, EndReason::Admin),
    };
    if app.hub.end_game(&game_id, outcome) {
        StatusCode::NO_CONTENT.into_response()
    } else {
        StatusCode::NOT_FOUND.into_response()
    }
}
