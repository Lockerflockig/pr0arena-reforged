use std::sync::Arc;
use std::time::Duration;

use pr0_arena::api::Pr0DataClient;
use pr0_arena::auth::JwtValidator;
use pr0_arena::config::{Config, Secrets};
use pr0_arena::data::{DataSource, Pr0Data};
use pr0_arena::hub::Hub;
use pr0_arena::settings::SettingsStore;
use pr0_arena::{router, App};

fn fail(msg: impl std::fmt::Display) -> ! {
    eprintln!("Start abgebrochen: {msg}");
    std::process::exit(1);
}

#[tokio::main]
async fn main() {
    // .env nur für nicht geheime Werte und *_FILE-Pfade (lokale Entwicklung)
    dotenvy::dotenv().ok();
    tracing_subscriber::fmt()
        .with_env_filter(std::env::var("RUST_LOG").unwrap_or_else(|_| "info".into()))
        .init();

    let cfg = Config::from_env().unwrap_or_else(|e| fail(e));
    let secrets = Secrets::from_files().unwrap_or_else(|e| fail(e));
    let settings_file = std::env::var("SETTINGS_FILE").unwrap_or_else(|_| "settings.toml".into());
    let settings = Arc::new(SettingsStore::new(Some(&settings_file)).unwrap_or_else(|e| fail(e)));

    let data: Arc<dyn DataSource> =
        Arc::new(Pr0Data::new(Pr0DataClient::new(cfg.api_base_url.clone(), secrets.pr0data_api_key.clone())));
    settings.refresh(data.as_ref()).await;

    let hub = Hub::new(data.clone(), settings.clone(), cfg.clone());

    // Einstellungen regelmäßig von pr0data neu laden
    {
        let (settings, data, every) = (settings.clone(), data.clone(), cfg.settings_refresh);
        tokio::spawn(async move {
            let mut tick = tokio::time::interval(every);
            tick.tick().await;
            loop {
                tick.tick().await;
                settings.refresh(data.as_ref()).await;
            }
        });
    }
    // Abgelaufene Sessions aufräumen
    {
        let hub = hub.clone();
        tokio::spawn(async move {
            let mut tick = tokio::time::interval(Duration::from_secs(60));
            loop {
                tick.tick().await;
                hub.cleanup();
            }
        });
    }

    // pr0data stellt die JWTs aus: iss = aud = API-Basis-URL
    let jwt = JwtValidator::new(secrets.jwt_secret.expose(), cfg.api_base_url.clone(), cfg.api_base_url.clone());
    let app = Arc::new(App { hub, jwt, admin_token: secrets.admin_token });

    let listener = tokio::net::TcpListener::bind(cfg.address())
        .await
        .unwrap_or_else(|e| fail(format!("{} nicht verfügbar: {e}", cfg.address())));
    tracing::info!("Arena-Server läuft auf {} (pr0data: {})", cfg.address(), cfg.api_base_url);

    axum::serve(listener, router(app))
        .with_graceful_shutdown(shutdown_signal())
        .await
        .unwrap_or_else(|e| fail(e));
}

async fn shutdown_signal() {
    let ctrl_c = async {
        let _ = tokio::signal::ctrl_c().await;
    };
    #[cfg(unix)]
    let term = async {
        if let Ok(mut s) = tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate()) {
            s.recv().await;
        }
    };
    #[cfg(not(unix))]
    let term = std::future::pending::<()>();
    tokio::select! { _ = ctrl_c => {}, _ = term => {} }
    tracing::info!("Server wird beendet");
}
