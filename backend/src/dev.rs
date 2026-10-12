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
        .route("/dev/api/changelog", get(changelog))
        .route("/dev/api/patchnotes", get(patchnotes).put(save_patchnotes))
}

/// Name aus dem Panel (`X-Admin-Name`, URL-kodiert) – für das Änderungsprotokoll
fn who(headers: &HeaderMap) -> String {
    let raw = headers.get("x-admin-name").and_then(|v| v.to_str().ok()).unwrap_or("");
    let decoded = percent_decode(raw);
    let name: String = decoded.trim().chars().filter(|c| !c.is_control()).take(40).collect();
    if name.is_empty() { "Admin".into() } else { name }
}

fn percent_decode(s: &str) -> String {
    let bytes = s.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        let hex = bytes.get(i + 1..i + 3).and_then(|h| std::str::from_utf8(h).ok());
        if let (b'%', Some(Ok(b))) = (bytes[i], hex.map(|h| u8::from_str_radix(h, 16))) {
            out.push(b);
            i += 3;
            continue;
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// Alle Blätter, die sich zwischen `old` und `new` unterscheiden: (Pfad, alt, neu)
fn leaf_changes(old: &Value, new: &Value, prefix: &str, out: &mut Vec<(String, Value, Value)>) {
    match (old, new) {
        (Value::Object(a), Value::Object(b)) => {
            let mut keys: Vec<&String> = a.keys().chain(b.keys()).collect();
            keys.sort();
            keys.dedup();
            for k in keys {
                let path = if prefix.is_empty() { k.clone() } else { format!("{prefix}.{k}") };
                leaf_changes(a.get(k).unwrap_or(&Value::Null), b.get(k).unwrap_or(&Value::Null), &path, out);
            }
        }
        (a, b) if a != b => out.push((prefix.to_string(), a.clone(), b.clone())),
        _ => {}
    }
}

/// Lesbare Zeilen für geänderte Einstellungen, z.B. „Adventure · Rapidfire: Bonus: 10 → 15“
fn settings_lines(old: &Value, new: &Value) -> (Vec<String>, Value) {
    let mut changes = Vec::new();
    leaf_changes(old, new, "", &mut changes);
    let schema = schema();
    let field = |path: &str| {
        schema.as_array().into_iter().flatten().find_map(|g| {
            g["fields"].as_array()?.iter().find(|f| f["path"] == path).map(|f| (g["title"].as_str().unwrap_or(""), f))
        })
    };
    let show = |f: Option<&Value>, v: &Value| -> String {
        match (f.map(|f| f["type"].as_str().unwrap_or("")), v) {
            (_, Value::Null) => "Standard".into(),
            (_, Value::Bool(b)) => if *b { "an" } else { "aus" }.into(),
            (Some("enum"), Value::String(s)) => f
                .and_then(|f| f["options"].as_array()?.iter().find(|o| o[0] == s.as_str()))
                .and_then(|o| o[1].as_str())
                .unwrap_or(s)
                .into(),
            (_, Value::String(s)) => s.clone(),
            (_, other) => other.to_string(),
        }
    };
    let mut lines = Vec::new();
    let mut details = Vec::new();
    for (path, from, to) in changes {
        let f = field(&path);
        let label = match f {
            Some((group, f)) => format!("{group} · {}", f["label"].as_str().unwrap_or(&path)),
            None => path.clone(),
        };
        lines.push(format!("{label}: {} → {}", show(f.map(|x| x.1), &from), show(f.map(|x| x.1), &to)));
        details.push(json!({ "path": path, "from": from, "to": to }));
    }
    (lines, Value::Array(details))
}

/// Lesbare Zeilen für eine geänderte Asset-Zuordnung
fn manifest_lines(old: &Value, new: &Value) -> Vec<String> {
    let mut lines = Vec::new();
    let file = |v: &Value| v.as_str().map(str::to_string);
    for (slot, label) in SFX_SLOTS {
        let (a, b) = (file(&old["sfx"][slot]), file(&new["sfx"][slot]));
        if a != b {
            lines.push(match b {
                Some(f) => format!("Soundeffekt „{label}“: neuer Sound ({f})"),
                None => format!("Soundeffekt „{label}“: wieder eingebaut"),
            });
        }
    }
    for (slot, label) in MUSIC_SLOTS {
        let (a, b) = (&old["music"][slot], &new["music"][slot]);
        if a != b {
            let n = b.as_array().map_or(0, Vec::len);
            lines.push(if n == 0 {
                format!("Musik {label}: wieder eingebaute Playlist")
            } else {
                format!("Musik {label}: Playlist geändert ({n} Titel)")
            });
        }
    }
    let (a, b) = (&old["background"], &new["background"]);
    if a["file"] != b["file"] {
        lines.push(if b.is_null() { "Hintergrund: wieder Sternenhimmel".into() } else { "Hintergrund: neues Bild".into() });
    } else if a["dim"] != b["dim"] && !b.is_null() {
        lines.push(format!("Hintergrund: Abdunkeln {} %", (b["dim"].as_f64().unwrap_or(0.0) * 100.0).round()));
    }
    lines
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
    let before = app.hub.settings.get().effective.clone();
    let after = match app.hub.settings.set_overrides(overrides) {
        Ok(snap) => snap.effective.clone(),
        Err(e) => return error(StatusCode::BAD_REQUEST, e.to_string()),
    };
    let (lines, details) = settings_lines(&before, &after);
    app.hub.changelog.record(&who(&headers), "settings", lines, details);
    app.hub.push_config();
    settings_payload(&app)
}

/// pr0data sofort neu abfragen statt auf das nächste Intervall zu warten
async fn reload_settings(State(app): State<Arc<App>>, headers: HeaderMap) -> Response {
    if let Some(r) = guard(&app, &headers, true) {
        return r;
    }
    let before = app.hub.settings.get().effective.clone();
    if !app.hub.settings.refresh(app.hub.data.as_ref()).await {
        return error(StatusCode::BAD_GATEWAY, "pr0data nicht erreichbar oder Werte ungültig – siehe Server-Log");
    }
    let (lines, details) = settings_lines(&before, &app.hub.settings.get().effective);
    app.hub.changelog.record(&who(&headers), "pr0data", lines, details);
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
        Ok(Ok(file)) => {
            let line = format!("Datei hochgeladen: {} ({} KB)", file.name, file.size / 1024);
            app.hub.changelog.record(&who(&headers), "assets", vec![line], json!({ "file": file.name }));
            (StatusCode::CREATED, Json(file)).into_response()
        }
        Ok(Err(e)) => asset_error(e),
        Err(_) => error(StatusCode::INTERNAL_SERVER_ERROR, "Speichern abgebrochen"),
    }
}

async fn delete_asset(State(app): State<Arc<App>>, headers: HeaderMap, Path(name): Path<String>) -> Response {
    if let Some(r) = guard(&app, &headers, true) {
        return r;
    }
    let before = app.hub.assets.manifest();
    if let Err(e) = app.hub.assets.delete(&name) {
        return asset_error(e);
    }
    let mut lines = vec![format!("Datei gelöscht: {name}")];
    lines.extend(manifest_lines(&before, &app.hub.assets.manifest()));
    app.hub.changelog.record(&who(&headers), "assets", lines, json!({ "file": name }));
    app.hub.push_config();
    assets_payload(&app)
}

/// Body: die vollständige Zuordnung (`sfx`, `music`, `background`)
async fn save_manifest(State(app): State<Arc<App>>, headers: HeaderMap, Json(manifest): Json<Value>) -> Response {
    if let Some(r) = guard(&app, &headers, true) {
        return r;
    }
    let before = app.hub.assets.manifest();
    if let Err(e) = app.hub.assets.save_manifest(manifest) {
        return asset_error(e);
    }
    let after = app.hub.assets.manifest();
    app.hub.changelog.record(&who(&headers), "assets", manifest_lines(&before, &after), json!({ "before": before, "after": after }));
    tracing::warn!("Dev-Panel: Asset-Zuordnung geändert");
    app.hub.push_config();
    assets_payload(&app)
}

// ==================== Änderungsprotokoll & Patchnotes ====================

async fn changelog(State(app): State<Arc<App>>, headers: HeaderMap) -> Response {
    if let Some(r) = guard(&app, &headers, false) {
        return r;
    }
    let body = json!({ "entries": app.hub.changelog.list(500), "persistent": app.hub.changelog.persistent() });
    ([(header::CACHE_CONTROL, "no-store")], Json(body)).into_response()
}

async fn patchnotes(State(app): State<Arc<App>>, headers: HeaderMap) -> Response {
    if let Some(r) = guard(&app, &headers, false) {
        return r;
    }
    ([(header::CACHE_CONTROL, "no-store")], Json(app.hub.patchnotes.get())).into_response()
}

/// Body: die vollständige Liste der veröffentlichten Patchnotes
async fn save_patchnotes(State(app): State<Arc<App>>, headers: HeaderMap, Json(list): Json<Value>) -> Response {
    if let Some(r) = guard(&app, &headers, true) {
        return r;
    }
    let before = app.hub.patchnotes.get();
    if let Err(e) = app.hub.patchnotes.set(list.clone()) {
        return error(StatusCode::BAD_REQUEST, e);
    }
    let titles = |v: &Value| -> Vec<String> {
        v.as_array().into_iter().flatten().map(|n| format!("{} ({})", n["title"].as_str().unwrap_or(""), n["date"].as_str().unwrap_or(""))).collect()
    };
    let (old, new) = (titles(&before), titles(&list));
    let mut lines: Vec<String> = new.iter().filter(|t| !old.contains(t)).map(|t| format!("Patchnotes veröffentlicht: {t}")).collect();
    lines.extend(old.iter().filter(|t| !new.contains(t)).map(|t| format!("Patchnotes entfernt: {t}")));
    if lines.is_empty() && before != list {
        lines.push("Patchnotes bearbeitet".into());
    }
    app.hub.changelog.record(&who(&headers), "patchnotes", lines, json!({}));
    ([(header::CACHE_CONTROL, "no-store")], Json(app.hub.patchnotes.get())).into_response()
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn readable_lines_for_settings_and_assets() {
        let old = crate::settings::defaults();
        let mut new = old.clone();
        new["modes"]["chaos"]["overload_bonus"] = 15.into();
        new["modes"]["chaos"]["overload_when"] = "both".into();
        new["features"]["leaderboard"] = false.into();
        let (lines, details) = settings_lines(&old, &new);
        assert!(lines.contains(&"Adventure · Rapidfire: Bonus: 10 → 15".to_string()), "{lines:?}");
        assert!(lines.contains(&"Adventure · Rapidfire: wann: beim Angriff → Angriff und Kontern".to_string()), "{lines:?}");
        assert!(lines.contains(&"Funktionen · Bestenliste in der Lobby: an → aus".to_string()), "{lines:?}");
        assert_eq!(details.as_array().unwrap().len(), 3);

        let before = json!({});
        let after = json!({ "sfx": { "win": "sieg-abc123.mp3" }, "background": { "file": "bg-abc123.png", "dim": 0.5 } });
        let lines = manifest_lines(&before, &after);
        assert_eq!(lines, ["Soundeffekt „Sieg“: neuer Sound (sieg-abc123.mp3)", "Hintergrund: neues Bild"]);
    }

    #[test]
    fn name_header_is_decoded() {
        assert_eq!(percent_decode("J%C3%BCrgen"), "Jürgen");
        assert_eq!(percent_decode("100%"), "100%");
        assert_eq!(percent_decode("%zz"), "%zz");
    }
}
