use axum::{routing::{get, post}, Router};
use tower_http::cors::{Any, CorsLayer};
use tower_http::services::ServeDir;
use tracing_subscriber::{layer::SubscriberExt, util::SubscriberInitExt};
use std::sync::Arc;

#[cfg(unix)]
use tokio::signal::unix::{signal, SignalKind};

use pr0_arena_wss::{
    config::Config,
    handlers,
    AppState,
};

#[tokio::main]
async fn main() {
    // .env Datei laden (falls vorhanden)
    dotenvy::dotenv().ok();

    // Logging initialisieren
    tracing_subscriber::registry()
        .with(tracing_subscriber::EnvFilter::new(
            std::env::var("RUST_LOG").unwrap_or_else(|_| "info".into()),
        ))
        .with(tracing_subscriber::fmt::layer())
        .init();

    let config = Config::default();
    let state = Arc::new(AppState::new(config.clone()).await);

    // Load combat settings from API at startup
    tracing::info!("Loading combat settings from API...");
    state.load_combat_settings().await;

    // Periodic config refresh (every 5 minutes)
    {
        let state_for_refresh = state.clone();
        tokio::spawn(async move {
            let mut interval = tokio::time::interval(std::time::Duration::from_secs(5 * 60));
            interval.tick().await; // Skip first immediate tick
            loop {
                interval.tick().await;
                tracing::info!("Periodic refresh: reloading combat settings from API...");
                state_for_refresh.refresh_combat_settings().await;
            }
        });
        tracing::info!("Periodic config refresh enabled (every 5 minutes)");
    }

    // Setup SIGHUP handler for settings refresh (Unix only)
    #[cfg(unix)]
    {
        let state_for_signal = state.clone();
        tokio::spawn(async move {
            let mut sighup = signal(SignalKind::hangup())
                .expect("Failed to setup SIGHUP handler");

            loop {
                sighup.recv().await;
                tracing::info!("Received SIGHUP - refreshing combat settings...");
                state_for_signal.refresh_combat_settings().await;
                tracing::info!("Combat settings refreshed via SIGHUP");
            }
        });
        tracing::info!("SIGHUP handler registered - use 'kill -HUP <pid>' to refresh settings");
    }

    let cors = CorsLayer::new()
        .allow_origin(Any)
        .allow_methods(Any)
        .allow_headers(Any);

    let app = Router::new()
        .route("/ws", get(handlers::websocket::ws_handler))
        .route("/health", get(health_check))
        // Admin API endpoints
        .route("/admin/status", get(handlers::admin::get_status))
        .route("/admin/games", get(handlers::admin::list_games))
        .route("/admin/games/:game_id/terminate", post(handlers::admin::terminate_game))
        .route("/admin/config/reload", post(handlers::admin::reload_config))
        .nest_service("/static", ServeDir::new("static"))
        .layer(cors)
        .with_state(state);

    let listener = tokio::net::TcpListener::bind(config.address())
        .await
        .expect("Failed to bind");

    tracing::info!("Server läuft auf http://{}", config.address());

    axum::serve(listener, app)
        .await
        .expect("Server error");
}

async fn health_check() -> &'static str {
    "OK"
}