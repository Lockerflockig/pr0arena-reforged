use std::sync::Arc;
use std::time::Duration;

use pr0_arena::api::Pr0DataClient;
use pr0_arena::auth::JwtValidator;
use pr0_arena::card_repo::CardRepo;
use pr0_arena::config::{Config, Secrets};
use pr0_arena::data::{Combined, DataSource, Pr0Data};
use pr0_arena::hub::Hub;
use pr0_arena::session::SessionSigner;
use pr0_arena::settings::SettingsStore;
use pr0_arena::{App, router};

fn fail(msg: impl std::fmt::Display) -> ! {
    eprintln!("Start abgebrochen: {msg}");
    std::process::exit(1);
}

/// `pr0_arena healthcheck` – für Docker-HEALTHCHECK (das Image hat kein curl).
async fn healthcheck() -> ! {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    let port = std::env::var("PORT").unwrap_or_else(|_| "8080".into());
    let check = async {
        let mut s = tokio::net::TcpStream::connect(format!("127.0.0.1:{port}")).await.ok()?;
        s.write_all(b"GET /health HTTP/1.0\r\nHost: localhost\r\n\r\n").await.ok()?;
        let mut buf = [0u8; 32];
        let n = s.read(&mut buf).await.ok()?;
        String::from_utf8_lossy(&buf[..n]).contains(" 200 ").then_some(())
    };
    match tokio::time::timeout(Duration::from_secs(3), check).await {
        Ok(Some(())) => std::process::exit(0),
        _ => std::process::exit(1),
    }
}

#[tokio::main]
async fn main() {
    if std::env::args().nth(1).as_deref() == Some("healthcheck") {
        healthcheck().await;
    }

    // .env nur für nicht geheime Werte und *_FILE-Pfade (lokale Entwicklung)
    dotenvy::dotenv().ok();
    tracing_subscriber::fmt().with_env_filter(std::env::var("RUST_LOG").unwrap_or_else(|_| "info".into())).init();

    let mut cfg = Config::from_env().unwrap_or_else(|e| fail(e));
    let secrets = Secrets::from_files().unwrap_or_else(|e| fail(e));
    let settings_file = std::env::var("SETTINGS_FILE").unwrap_or_else(|_| "settings.toml".into());
    let mut settings = SettingsStore::new(Some(&settings_file)).unwrap_or_else(|e| fail(e));
    // Dev-Panel: Änderungen überleben Neustarts nur mit dieser Datei (in einem Volume)
    match std::env::var("OVERRIDES_FILE") {
        Ok(path) if !path.is_empty() => settings = settings.with_overrides_file(&path),
        _ => tracing::warn!("OVERRIDES_FILE nicht gesetzt – Änderungen im Dev-Panel gelten nur bis zum Neustart"),
    }
    let settings = Arc::new(settings);

    let pr0data: Arc<dyn DataSource> = Arc::new(Pr0Data::new(
        Pr0DataClient::new(cfg.api_base_url.clone(), secrets.pr0data_api_key.clone()),
        cfg.data_dir.as_deref().filter(|d| !d.is_empty()).map(|d| std::path::Path::new(d).join("pr0data_cards.json")),
    ));
    // Kartenkatalog; ohne lesbares cards.json läuft der Server trotzdem – nur eben ohne Katalog und eigene Konten
    let own = match cfg.cards_dir.as_deref() {
        Some(dir) => {
            match CardRepo::open(std::path::Path::new(dir), cfg.data_dir.as_deref().filter(|d| !d.is_empty()).map(std::path::Path::new)) {
                Ok(repo) => {
                    tracing::info!("Karten-Repo {dir}: {} Karten-Versionen", repo.len());
                    Some(Arc::new(repo))
                }
                Err(e) => {
                    tracing::error!("{e} – kein Kartenkatalog");
                    None
                }
            }
        }
        None => {
            tracing::info!("CARDS_DIR nicht gesetzt – kein Kartenkatalog");
            None
        }
    };
    if own.is_none() {
        cfg.cards_dir = None;
    }
    if cfg.own_accounts() {
        tracing::info!("Eigene Konten (Name + Passwort) an");
    } else if cfg.own_login {
        tracing::warn!("OWN_LOGIN=1, aber kein Kartenkatalog (CARDS_DIR) – eigene Konten aus, nur pr0data-Login");
    } else {
        tracing::info!("Eigene Konten aus – nur pr0data-Login");
    }
    let data: Arc<dyn DataSource> = Arc::new(Combined { pr0data, own: own.clone() });

    let hub = Hub::new(data.clone(), settings.clone(), cfg.clone());
    if let Some(repo) = own {
        let _ = hub.card_repo.set(repo);
    }
    // IP-/Geräte-Hashes über Neustarts vergleichbar halten (Schlüssel liegt nicht in der DB)
    hub.integrity.set_key(secrets.jwt_secret.expose().as_bytes());
    {
        let hub = hub.clone();
        tokio::spawn(async move {
            let mut tick = tokio::time::interval(Duration::from_secs(24 * 3600));
            loop {
                tick.tick().await;
                match hub.integrity.purge_old() {
                    Ok(n) if n > 0 => tracing::info!("{n} alte Verbindungsspuren gelöscht"),
                    Ok(_) => {}
                    Err(e) => tracing::warn!("Alte Verbindungsspuren nicht gelöscht: {e}"),
                }
            }
        });
    }
    // Kartenkatalog einmal beim Start holen; klappt es nicht, im Hintergrund weiter versuchen (bis dahin gilt die Kopie)
    if let Err(e) = hub.refresh_cards().await {
        tracing::warn!("Kartenkatalog von pr0data nicht ladbar: {e} – neuer Versuch folgt");
        let hub = hub.clone();
        tokio::spawn(async move {
            let mut wait = Duration::from_secs(5);
            loop {
                tokio::time::sleep(wait).await;
                match hub.refresh_cards().await {
                    Ok(_) => break,
                    Err(e) => tracing::warn!("Kartenkatalog von pr0data nicht ladbar: {e}"),
                }
                wait = (wait * 2).min(Duration::from_secs(15 * 60));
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
    let sessions = SessionSigner::new(&secrets.jwt_secret);
    let app = Arc::new(App { hub: hub.clone(), jwt, sessions, admin_token: secrets.admin_token });

    let listener =
        tokio::net::TcpListener::bind(cfg.address()).await.unwrap_or_else(|e| fail(format!("{} nicht verfügbar: {e}", cfg.address())));
    tracing::info!("Arena-Server läuft auf {} (pr0data: {})", cfg.address(), cfg.api_base_url);

    axum::serve(listener, router(app).into_make_service_with_connect_info::<std::net::SocketAddr>())
        .with_graceful_shutdown(async move {
            shutdown_signal().await;
            // Laufende Spiele sauber beenden und alle informieren, kurz Zeit zum Zustellen lassen
            hub.shutdown(pr0_arena::user_error::UserError::new(
                "server_restarting",
                "Der Server startet neu – gleich geht es weiter. Laufende Spiele wurden abgebrochen.",
            ));
            tokio::time::sleep(Duration::from_millis(800)).await;
        })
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
