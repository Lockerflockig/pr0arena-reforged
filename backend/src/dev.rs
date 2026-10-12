//! Dev-Panel unter `/dev`: Einstellungen (Balancing, Modi, Sets, Funktionen) im Browser ändern.
//! Zugang mit dem Admin-Token als Passwort (HTTP Basic, Benutzername egal) oder als Bearer-Token.
//! Ändernde Aufrufe brauchen zusätzlich `X-Admin: 1` – fremde Seiten können den Header nicht setzen.
//! Gespeichert wird in `OVERRIDES_FILE`; die Werte haben Vorrang vor settings.toml und pr0data.

use std::sync::Arc;

use axum::body::Bytes;
use axum::extract::{DefaultBodyLimit, Path, Query, State};
use axum::http::{header, HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::{delete, get, post, put};
use axum::{Json, Router};
use base64::Engine;
use serde::Deserialize;
use serde_json::{json, Value};

use crate::assets::{AssetError, MAX_FILE_BYTES, MUSIC_SLOTS, SFX_SLOTS};
use crate::{constant_time_eq, App};

const PAGE: &str = include_str!("dev_panel/index.html");
const SCRIPT: &str = include_str!("dev_panel/panel.js");
const STYLE: &str = include_str!("dev_panel/panel.css");

pub fn routes() -> Router<Arc<App>> {
    Router::new()
        .route("/dev", get(page))
        .route("/dev/panel.js", get(script))
        .route("/dev/panel.css", get(style))
        .route("/dev/api/settings", get(settings).put(save_settings))
        .route("/dev/api/settings/reload", post(reload_settings))
        .route("/dev/api/assets", get(assets))
        .route(
            "/dev/api/assets/upload",
            post(upload_asset).layer(DefaultBodyLimit::max(MAX_FILE_BYTES + 1024)),
        )
        .route("/dev/api/assets/files/:name", delete(delete_asset))
        .route("/dev/api/assets/manifest", put(save_manifest))
}

/// `Some(Antwort)` = abgewiesen
fn guard(app: &App, headers: &HeaderMap, changes: bool) -> Option<Response> {
    let token = app.admin_token.expose().as_bytes();
    let auth = headers.get(header::AUTHORIZATION).and_then(|v| v.to_str().ok()).unwrap_or("");
    let ok = if let Some(t) = auth.strip_prefix("Bearer ") {
        constant_time_eq(t.as_bytes(), token)
    } else if let Some(b) = auth.strip_prefix("Basic ") {
        base64::engine::general_purpose::STANDARD
            .decode(b.trim())
            .ok()
            .and_then(|raw| String::from_utf8(raw).ok())
            .and_then(|s| s.split_once(':').map(|(_, pw)| constant_time_eq(pw.as_bytes(), token)))
            .unwrap_or(false)
    } else {
        false
    };
    if !ok {
        return Some(
            (StatusCode::UNAUTHORIZED, [(header::WWW_AUTHENTICATE, "Basic realm=\"pr0arena dev\", charset=\"UTF-8\"")])
                .into_response(),
        );
    }
    let marked = headers.get("x-admin").and_then(|v| v.to_str().ok()) == Some("1");
    (changes && !marked).then(|| error(StatusCode::FORBIDDEN, "X-Admin-Header fehlt"))
}

fn error(status: StatusCode, msg: impl Into<String>) -> Response {
    (status, Json(json!({ "error": msg.into() }))).into_response()
}

fn asset(app: &App, headers: &HeaderMap, content_type: &'static str, body: &'static str) -> Response {
    if let Some(r) = guard(app, headers, false) {
        return r;
    }
    ([(header::CONTENT_TYPE, content_type), (header::CACHE_CONTROL, "no-cache")], body).into_response()
}

async fn page(State(app): State<Arc<App>>, headers: HeaderMap) -> Response {
    asset(&app, &headers, "text/html; charset=utf-8", PAGE)
}

async fn script(State(app): State<Arc<App>>, headers: HeaderMap) -> Response {
    asset(&app, &headers, "application/javascript; charset=utf-8", SCRIPT)
}

async fn style(State(app): State<Arc<App>>, headers: HeaderMap) -> Response {
    asset(&app, &headers, "text/css; charset=utf-8", STYLE)
}

fn settings_payload(app: &App) -> Response {
    let store = &app.hub.settings;
    let snap = store.get();
    let body = json!({
        "schema": schema(),
        "defaults": crate::settings::defaults(),
        "layers": store.layers(),
        "effective": snap.effective,
        "source": snap.source,
        "persistent": store.persistent(),
    });
    ([(header::CACHE_CONTROL, "no-store")], Json(body)).into_response()
}

async fn settings(State(app): State<Arc<App>>, headers: HeaderMap) -> Response {
    if let Some(r) = guard(&app, &headers, false) {
        return r;
    }
    settings_payload(&app)
}

/// Body: die vollständigen Dev-Panel-Einstellungen (ersetzt die bisherigen)
async fn save_settings(State(app): State<Arc<App>>, headers: HeaderMap, Json(overrides): Json<Value>) -> Response {
    if let Some(r) = guard(&app, &headers, true) {
        return r;
    }
    if let Err(e) = app.hub.settings.set_overrides(overrides) {
        return error(StatusCode::BAD_REQUEST, e.to_string());
    }
    app.hub.push_config();
    settings_payload(&app)
}

/// pr0data sofort neu abfragen statt auf das nächste Intervall zu warten
async fn reload_settings(State(app): State<Arc<App>>, headers: HeaderMap) -> Response {
    if let Some(r) = guard(&app, &headers, true) {
        return r;
    }
    if !app.hub.settings.refresh(app.hub.data.as_ref()).await {
        return error(StatusCode::BAD_GATEWAY, "pr0data nicht erreichbar oder Werte ungültig – siehe Server-Log");
    }
    app.hub.push_config();
    settings_payload(&app)
}

// ==================== Assets ====================

fn asset_error(e: AssetError) -> Response {
    let status = match e {
        AssetError::Disabled => StatusCode::SERVICE_UNAVAILABLE,
        AssetError::Invalid(_) => StatusCode::BAD_REQUEST,
        AssetError::NotFound(_) => StatusCode::NOT_FOUND,
        AssetError::Io(_) => StatusCode::INTERNAL_SERVER_ERROR,
    };
    error(status, e.to_string())
}

fn assets_payload(app: &App) -> Response {
    let store = &app.hub.assets;
    let files = match store.enabled().then(|| store.files()).transpose() {
        Ok(f) => f.unwrap_or_default(),
        Err(e) => return asset_error(e),
    };
    let slots = |list: &[(&str, &str)]| list.iter().map(|(id, label)| json!({ "id": id, "label": label })).collect::<Vec<_>>();
    let body = json!({
        "enabled": store.enabled(),
        "files": files,
        "manifest": store.manifest(),
        "slots": { "sfx": slots(SFX_SLOTS), "music": slots(MUSIC_SLOTS) },
        "max_file_mb": MAX_FILE_BYTES / 1024 / 1024,
    });
    ([(header::CACHE_CONTROL, "no-store")], Json(body)).into_response()
}

async fn assets(State(app): State<Arc<App>>, headers: HeaderMap) -> Response {
    if let Some(r) = guard(&app, &headers, false) {
        return r;
    }
    assets_payload(&app)
}

#[derive(Deserialize)]
struct UploadQuery {
    /// Ursprünglicher Dateiname (nur für den lesbaren Teil des neuen Namens)
    #[serde(default)]
    name: String,
}

/// Body: die Datei selbst (kein Multipart)
async fn upload_asset(State(app): State<Arc<App>>, headers: HeaderMap, Query(q): Query<UploadQuery>, body: Bytes) -> Response {
    if let Some(r) = guard(&app, &headers, true) {
        return r;
    }
    let hub = app.hub.clone();
    match tokio::task::spawn_blocking(move || hub.assets.upload(&q.name, &body)).await {
        Ok(Ok(file)) => (StatusCode::CREATED, Json(file)).into_response(),
        Ok(Err(e)) => asset_error(e),
        Err(_) => error(StatusCode::INTERNAL_SERVER_ERROR, "Speichern abgebrochen"),
    }
}

async fn delete_asset(State(app): State<Arc<App>>, headers: HeaderMap, Path(name): Path<String>) -> Response {
    if let Some(r) = guard(&app, &headers, true) {
        return r;
    }
    if let Err(e) = app.hub.assets.delete(&name) {
        return asset_error(e);
    }
    app.hub.push_config();
    assets_payload(&app)
}

/// Body: die vollständige Zuordnung (`sfx`, `music`, `background`)
async fn save_manifest(State(app): State<Arc<App>>, headers: HeaderMap, Json(manifest): Json<Value>) -> Response {
    if let Some(r) = guard(&app, &headers, true) {
        return r;
    }
    if let Err(e) = app.hub.assets.save_manifest(manifest) {
        return asset_error(e);
    }
    tracing::warn!("Dev-Panel: Asset-Zuordnung geändert");
    app.hub.push_config();
    assets_payload(&app)
}

/// Beschreibung der Felder für das Formular. `path` = Pfad im Format von settings.toml.
fn schema() -> Value {
    let when = json!([["attack", "beim Angriff"], ["defend", "beim Kontern"], ["both", "Angriff und Kontern"]]);
    let condition = json!([["always", "immer"], ["behind", "nur wer hinten liegt"], ["not_leading", "nur wer nicht führt"]]);
    let int = |path: &str, label: &str, min: u32, max: u32| json!({ "path": path, "label": label, "type": "int", "min": min, "max": max });
    let bool_ = |path: &str, label: &str| json!({ "path": path, "label": label, "type": "bool" });
    let choice = |path: &str, label: &str, options: &Value| json!({ "path": path, "label": label, "type": "enum", "options": options });
    let c = "modes.chaos";
    json!([
        { "title": "Allgemein", "fields": [bool_("bots.enabled", "KI-Gegner")] },
        { "title": "Funktionen", "hint": "für alle Spieler; wirkt sofort", "fields": [
            bool_("features.leaderboard", "Bestenliste in der Lobby"),
            bool_("features.patchnotes", "Patchnotes in der Lobby"),
            bool_("features.stat_overlay", "Werte-Overlay auf Karten (Test)"),
            bool_("features.screen_transitions", "Übergänge Lobby ↔ Spiel (Warp)"),
            bool_("features.end_effects", "Effekte am Spielende"),
            bool_("features.touch_preview", "Handy: Kartenvorschau beim Halten"),
        ]},
        { "title": "Kartensets", "hint": "aus = Karten können nicht ins Deck und fallen beim Spielstart heraus", "fields": [
            bool_("sets.classic", "Classic"),
            bool_("sets.allstars", "Allstars"),
            bool_("sets.u1l", "U1L"),
            bool_("sets.u6heroes", "U6 Heroes"),
            bool_("sets.unbreakable_bonds", "Unbreakable Bonds"),
        ]},
        { "title": "Classic", "fields": [
            bool_("modes.classic.enabled", "aktiv"),
            int("modes.classic.max_score", "Punkte zum Sieg", 1, 50),
            int("modes.classic.hand_size", "Handkarten", 1, 10),
        ]},
        { "title": "Supertrumpf", "fields": [
            bool_("modes.supertrumpf.enabled", "aktiv"),
            int("modes.supertrumpf.max_rounds", "Rundenlimit", 1, 500),
        ]},
        { "title": "Adventure", "hint": "gilt für neue Spiele", "fields": [
            bool_(&format!("{c}.enabled"), "aktiv"),
            int(&format!("{c}.max_score"), "Punkte zum Sieg", 1, 50),
            int(&format!("{c}.hand_size"), "Handkarten", 1, 10),
            int(&format!("{c}.start_energy"), "Start-Energie", 0, 20),
            int(&format!("{c}.max_energy"), "Max. Energie", 1, 20),
            int(&format!("{c}.energy_per_point_conceded"), "Energie pro kassiertem Punkt", 0, 10),
            int(&format!("{c}.scan_cost"), "Scan: Kosten", 0, 20),
            choice(&format!("{c}.scan_condition"), "Scan: erlaubt", &condition),
            int(&format!("{c}.overload_cost"), "Rapidfire: Kosten", 0, 20),
            int(&format!("{c}.overload_bonus"), "Rapidfire: Bonus", 0, 99),
            choice(&format!("{c}.overload_when"), "Rapidfire: wann", &when),
            choice(&format!("{c}.overload_condition"), "Rapidfire: erlaubt", &condition),
            int(&format!("{c}.shield_cost"), "Schild: Kosten", 0, 20),
            choice(&format!("{c}.shield_when"), "Schild: wann", &when),
            choice(&format!("{c}.shield_condition"), "Schild: erlaubt", &condition),
        ]},
    ])
}
