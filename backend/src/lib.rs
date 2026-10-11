pub mod api;
pub mod auth;
pub mod bots;
pub mod config;
pub mod data;
pub mod decks;
pub mod engine;
pub mod game;
pub mod hub;
pub mod leaderboard;
pub mod modes;
pub mod net;
pub mod session;
pub mod settings;

use std::sync::Arc;

use axum::extract::{Path, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};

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
    Router::new()
        .route("/ws", get(net::ws::handler))
        .route("/health", get(|| async { "OK" }))
        .route("/admin/status", get(admin_status))
        .route("/admin/games", get(admin_games))
        .route("/admin/games/:game_id/abort", post(admin_abort))
        .with_state(app)
}

/// Admin-Zugriff nur mit `Authorization: Bearer <ADMIN_TOKEN>`.
fn is_admin(app: &App, headers: &HeaderMap) -> bool {
    headers
        .get("authorization")
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.strip_prefix("Bearer "))
        .is_some_and(|t| constant_time_eq(t.as_bytes(), app.admin_token.expose().as_bytes()))
}

fn constant_time_eq(a: &[u8], b: &[u8]) -> bool {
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

async fn admin_abort(State(app): State<Arc<App>>, headers: HeaderMap, Path(game_id): Path<String>) -> Response {
    if !is_admin(&app, &headers) {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    if app.hub.abort_game(&game_id) {
        StatusCode::NO_CONTENT.into_response()
    } else {
        StatusCode::NOT_FOUND.into_response()
    }
}
