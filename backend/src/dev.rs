//! Dev-Panel unter `/dev`: Einstellungen, Assets, Protokoll, Patchnotes und Admin-Konten.
//! Anmeldung mit Admin-Konto (Login-Seite, Sitzungs-Cookie) oder per Bearer-Token (Skripte).
//! Rechte je Bereich, siehe `accounts.rs`. Ändernde Aufrufe brauchen zusätzlich `X-Admin: 1` –
//! fremde Seiten können den Header nicht setzen.

use std::sync::Arc;

use axum::body::Bytes;
use axum::extract::{DefaultBodyLimit, Path, Query, State};
use axum::http::{HeaderMap, StatusCode, header};
use axum::response::{IntoResponse, Redirect, Response};
use axum::routing::{delete, get, post, put};
use axum::{Json, Router};
use serde::Deserialize;
use serde_json::{Value, json};

use crate::accounts::{AccountError, AccountUpdate, Principal, RIGHTS, TOKEN_USER};
use crate::assets::{AssetError, MAX_FILE_BYTES, MUSIC_SLOTS, SFX_SLOTS};
use crate::{App, constant_time_eq};

const PAGE: &str = include_str!("dev_panel/index.html");
const SCRIPT: &str = include_str!("dev_panel/panel.js");
const STYLE: &str = include_str!("dev_panel/panel.css");
const LOGIN_PAGE: &str = include_str!("dev_panel/login.html");
const LOGIN_SCRIPT: &str = include_str!("dev_panel/login.js");
const COOKIE: &str = "pr0dev";

pub fn routes() -> Router<Arc<App>> {
    Router::new()
        .route("/dev", get(page))
        .route("/dev/panel.js", get(script))
        .route("/dev/panel.css", get(style))
        .route("/dev/login", get(login_page))
        .route("/dev/login.js", get(login_script))
        .route("/dev/sso", get(sso))
        .route("/dev/api/login", post(login))
        .route("/dev/api/logout", post(logout))
        .route("/dev/api/me", get(me))
        .route("/dev/api/me/password", put(change_password))
        .route("/dev/api/handoff", post(handoff))
        .route("/dev/api/accounts", get(accounts).post(create_account))
        .route("/dev/api/accounts/:name", put(update_account).delete(delete_account))
        .route("/dev/api/settings", get(settings).put(save_settings))
        .route("/dev/api/assets", get(assets))
        .route("/dev/api/assets/upload", post(upload_asset).layer(DefaultBodyLimit::max(MAX_FILE_BYTES + 1024)))
        .route("/dev/api/assets/files/:name", delete(delete_asset))
        .route("/dev/api/assets/manifest", put(save_manifest))
        .route("/dev/api/cards", get(cards_list))
        .route("/dev/api/cards/reset", post(cards_reset))
        .route("/dev/api/cardrepo", get(cardrepo_overview))
        .route("/dev/api/cardrepo/reload", post(cardrepo_reload))
        .route("/dev/api/cardrepo/assign", post(cardrepo_assign))
        .route("/dev/api/cardrepo/cards/:id/versions/:version", delete(cardrepo_remove_version))
        .route("/dev/api/cards/:id", put(card_set))
        .route("/dev/api/cards/:id/enabled", put(card_enable))
        .route("/dev/api/draft/ratings", get(draft_ratings))
        .route("/dev/api/draft/ratings/:id", put(draft_rating_set))
        .route("/dev/api/export", get(export))
        .route("/dev/api/import", post(import).layer(DefaultBodyLimit::max(4 * 1024 * 1024)))
        .route("/dev/api/changelog", get(changelog))
        .route("/dev/api/patchnotes", get(patchnotes).put(save_patchnotes))
        .route("/dev/api/card-layouts", get(card_layouts_list))
        .route("/dev/api/card-layouts/:id", put(card_layout_save).delete(card_layout_delete))
        .route("/dev/api/tickets", get(tickets_list))
        .route("/dev/api/integrity", get(integrity_overview))
        .route("/dev/api/tournaments", get(tournaments_list))
        .route("/dev/api/tournaments/:id/cancel", post(tournament_cancel))
        .route("/dev/api/games", get(games_list))
        .route("/dev/api/games/:id/end", post(game_end))
        .route("/dev/api/games/:id/tiebreak", post(game_tiebreak))
        .route("/dev/api/players", get(players_list))
        .route("/dev/api/players/:id/reset-password", post(player_reset_password))
        .route("/dev/api/players/:id/export", get(player_export))
        .route(
            "/dev/api/players/:id/avatar",
            delete(player_remove_avatar).put(player_set_avatar).layer(DefaultBodyLimit::max(crate::avatars::MAX_UPLOAD + 1024)),
        )
        .route("/dev/api/players/:id/avatar-lock", post(player_lock_avatar))
        .route("/dev/api/players/:id", delete(player_delete))
        .route("/dev/api/players/:id/nick-reset", post(player_reset_nick))
        .route("/dev/api/players/:id/nick", put(player_set_nick))
        .route("/dev/api/players/:id/nick-lock", post(player_lock_nick))
        .route("/dev/api/leaderboard", get(leaderboard_info))
        .route("/dev/api/leaderboard/reset", post(leaderboard_reset).delete(leaderboard_unreset))
        .route("/dev/api/tournament-history", get(tournament_history_info))
        .route("/dev/api/tournament-history/reset", post(tournament_history_reset).delete(tournament_history_unreset))
        .route("/dev/api/integrity/suspicions/:id", put(integrity_review))
        .route("/dev/api/integrity/flags", post(integrity_flag))
        .route("/dev/api/integrity/flags/:user_id", delete(integrity_unflag))
        .route("/dev/api/integrity/links/:user_id", get(integrity_links))
        .route("/dev/api/cardbacks", get(cardbacks_overview))
        .route("/dev/api/cardbacks/rules", put(cardbacks_rules))
        .route("/dev/api/cardbacks/emote-slots", put(cardbacks_emote_slots))
        .route("/dev/api/cardbacks/catalog/:id", put(cardbacks_upsert).delete(cardbacks_delete))
        .route("/dev/api/cardbacks/players/:user_id", get(cardbacks_player))
        .route("/dev/api/cardbacks/players/:user_id/grant", post(cardbacks_grant))
        .route("/dev/api/cardbacks/players/:user_id/revoke", post(cardbacks_revoke))
        .route("/dev/api/cardbacks/players/:user_id/coins", post(cardbacks_coins))
        .route("/dev/api/boosters", get(boosters_overview))
        .route("/dev/api/boosters/packs/:id", put(boosters_upsert).delete(boosters_delete))
        .route("/dev/api/boosters/upgrade", put(boosters_upgrade_rules))
        .route("/dev/api/boosters/odds", put(boosters_odds))
        .route("/dev/api/boosters/players/:user_id/grant", post(boosters_grant))
        .route("/dev/api/tickets/:id", put(ticket_update))
        .route("/dev/api/tickets/images/:file", get(ticket_image))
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
        schema
            .as_array()
            .into_iter()
            .flatten()
            .find_map(|g| g["fields"].as_array()?.iter().find(|f| f["path"] == path).map(|f| (g["title"].as_str().unwrap_or(""), f)))
    };
    let show = |f: Option<&Value>, v: &Value| -> String {
        match (f.map(|f| f["type"].as_str().unwrap_or("")), v) {
            (_, Value::Null) => "Standard".into(),
            (_, Value::Bool(b)) => if *b { "an" } else { "aus" }.into(),
            (Some("enum"), Value::String(s)) => {
                f.and_then(|f| f["options"].as_array()?.iter().find(|o| o[0] == s.as_str())).and_then(|o| o[1].as_str()).unwrap_or(s).into()
            }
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

/// Was ein Aufruf braucht
#[derive(Clone, Copy)]
enum Need {
    /// angemeldet
    Login,
    /// Recht für einen Bereich (ändern)
    Right(&'static str),
    /// Konten verwalten
    Super,
}

fn session_id(headers: &HeaderMap) -> Option<String> {
    let cookies = headers.get(header::COOKIE)?.to_str().ok()?;
    cookies.split(';').find_map(|c| c.trim().strip_prefix(&format!("{COOKIE}=")).map(str::to_string))
}

fn principal(app: &App, headers: &HeaderMap) -> Option<Principal> {
    let auth = headers.get(header::AUTHORIZATION).and_then(|v| v.to_str().ok()).unwrap_or("");
    if let Some(t) = auth.strip_prefix("Bearer ") {
        return constant_time_eq(t.as_bytes(), app.admin_token.expose().as_bytes())
            .then(|| app.hub.accounts.principal(TOKEN_USER))
            .flatten();
    }
    app.hub.accounts.session(&session_id(headers)?)
}

/// Angemeldeter Admin mit dem nötigen Recht – sonst die passende Fehlerantwort
// Response als Err ist groß, wird aber sofort zurückgegeben – Boxen brächte nichts
#[allow(clippy::result_large_err)]
fn guard(app: &App, headers: &HeaderMap, need: Need) -> Result<Principal, Response> {
    let Some(me) = principal(app, headers) else {
        return Err(error(StatusCode::UNAUTHORIZED, "nicht angemeldet"));
    };
    let allowed = match need {
        Need::Login => true,
        Need::Right(r) => me.can(r),
        Need::Super => me.superadmin,
    };
    if !allowed {
        return Err(error(StatusCode::FORBIDDEN, "dafür fehlt dir das Recht"));
    }
    // auch beim Lesen: Antworten enthalten Konten und Einstellungen, fremde Seiten sollen nichts auslösen
    let marked = headers.get("x-admin").and_then(|v| v.to_str().ok()) == Some("1");
    if !marked {
        return Err(error(StatusCode::FORBIDDEN, "X-Admin-Header fehlt"));
    }
    Ok(me)
}

fn error(status: StatusCode, msg: impl Into<String>) -> Response {
    (status, Json(json!({ "error": msg.into() }))).into_response()
}

fn asset(content_type: &'static str, body: &'static str) -> Response {
    ([(header::CONTENT_TYPE, content_type), (header::CACHE_CONTROL, "no-cache")], body).into_response()
}

async fn page(State(app): State<Arc<App>>, headers: HeaderMap) -> Response {
    if principal(&app, &headers).is_none() {
        return Redirect::to("/dev/login").into_response();
    }
    asset("text/html; charset=utf-8", PAGE)
}

async fn script() -> Response {
    asset("application/javascript; charset=utf-8", SCRIPT)
}

async fn style() -> Response {
    asset("text/css; charset=utf-8", STYLE)
}

async fn login_page() -> Response {
    asset("text/html; charset=utf-8", LOGIN_PAGE)
}

async fn login_script() -> Response {
    asset("application/javascript; charset=utf-8", LOGIN_SCRIPT)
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
    let _me = match guard(&app, &headers, Need::Login) {
        Ok(p) => p,
        Err(r) => return r,
    };
    settings_payload(&app)
}

/// Body: die vollständigen Dev-Panel-Einstellungen (ersetzt die bisherigen)
async fn save_settings(State(app): State<Arc<App>>, headers: HeaderMap, Json(overrides): Json<Value>) -> Response {
    let me = match guard(&app, &headers, Need::Right("settings")) {
        Ok(p) => p,
        Err(r) => return r,
    };
    let before = app.hub.settings.get().effective.clone();
    let after = match app.hub.settings.set_overrides(overrides) {
        Ok(snap) => snap.effective.clone(),
        Err(e) => return error(StatusCode::BAD_REQUEST, e.to_string()),
    };
    let (lines, details) = settings_lines(&before, &after);
    app.hub.changelog.record(&me.username, "settings", lines, details);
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
    let _me = match guard(&app, &headers, Need::Login) {
        Ok(p) => p,
        Err(r) => return r,
    };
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
    let me = match guard(&app, &headers, Need::Right("assets")) {
        Ok(p) => p,
        Err(r) => return r,
    };
    let hub = app.hub.clone();
    match tokio::task::spawn_blocking(move || hub.assets.upload(&q.name, &body)).await {
        Ok(Ok(file)) => {
            let line = format!("Datei hochgeladen: {} ({} KB)", file.name, file.size / 1024);
            app.hub.changelog.record(&me.username, "assets", vec![line], json!({ "file": file.name }));
            (StatusCode::CREATED, Json(file)).into_response()
        }
        Ok(Err(e)) => asset_error(e),
        Err(_) => error(StatusCode::INTERNAL_SERVER_ERROR, "Speichern abgebrochen"),
    }
}

async fn delete_asset(State(app): State<Arc<App>>, headers: HeaderMap, Path(name): Path<String>) -> Response {
    let me = match guard(&app, &headers, Need::Right("assets")) {
        Ok(p) => p,
        Err(r) => return r,
    };
    let before = app.hub.assets.manifest();
    if let Err(e) = app.hub.assets.delete(&name) {
        return asset_error(e);
    }
    let mut lines = vec![format!("Datei gelöscht: {name}")];
    lines.extend(manifest_lines(&before, &app.hub.assets.manifest()));
    app.hub.changelog.record(&me.username, "assets", lines, json!({ "file": name }));
    app.hub.push_config();
    assets_payload(&app)
}

/// Body: die vollständige Zuordnung (`sfx`, `music`, `background`)
async fn save_manifest(State(app): State<Arc<App>>, headers: HeaderMap, Json(manifest): Json<Value>) -> Response {
    let me = match guard(&app, &headers, Need::Right("assets")) {
        Ok(p) => p,
        Err(r) => return r,
    };
    let before = app.hub.assets.manifest();
    if let Err(e) = app.hub.assets.save_manifest(manifest) {
        return asset_error(e);
    }
    let after = app.hub.assets.manifest();
    app.hub.changelog.record(&me.username, "assets", manifest_lines(&before, &after), json!({ "before": before, "after": after }));
    tracing::warn!("Dev-Panel: Asset-Zuordnung geändert");
    app.hub.push_config();
    assets_payload(&app)
}

// ==================== Anmeldung & Konten ====================

fn account_error(e: AccountError) -> Response {
    let status = match e {
        AccountError::BadLogin => StatusCode::UNAUTHORIZED,
        AccountError::Locked => StatusCode::TOO_MANY_REQUESTS,
        AccountError::Invalid(_) => StatusCode::BAD_REQUEST,
        AccountError::NotFound(_) => StatusCode::NOT_FOUND,
        AccountError::Io(_) => StatusCode::INTERNAL_SERVER_ERROR,
    };
    error(status, e.to_string())
}

fn session_cookie(id: &str, max_age: u64) -> String {
    format!("{COOKIE}={id}; Path=/dev; HttpOnly; Secure; SameSite=Lax; Max-Age={max_age}")
}

fn with_session(app: &App, username: &str, body: Response) -> Response {
    let id = app.hub.accounts.start_session(username);
    let mut res = body;
    if let Ok(v) = session_cookie(&id, 12 * 3600).parse() {
        res.headers_mut().insert(header::SET_COOKIE, v);
    }
    res
}

fn rights_text(rights: &std::collections::BTreeSet<String>, superadmin: bool) -> String {
    if superadmin {
        return "Superadmin".into();
    }
    let names: Vec<&str> = RIGHTS.iter().filter(|(k, _)| rights.contains(*k)).map(|(_, l)| *l).collect();
    if names.is_empty() { "keine Rechte".into() } else { names.join(", ") }
}

#[derive(Deserialize)]
pub struct LoginReq {
    username: String,
    password: String,
}

async fn login(
    State(app): State<Arc<App>>,
    peer: Option<axum::extract::ConnectInfo<std::net::SocketAddr>>,
    headers: HeaderMap,
    Json(req): Json<LoginReq>,
) -> Response {
    let hub = app.hub.clone();
    let token = app.admin_token.expose().to_string();
    let ip = crate::net::ws::client_ip(&headers, peer.map(|axum::extract::ConnectInfo(p)| p));
    let result = crate::hashing::run(move || hub.accounts.verify(req.username.trim(), &req.password, &token, ip.as_deref())).await;
    match result {
        Ok(Ok(p)) => {
            tracing::info!("Dev-Panel: {} angemeldet", p.username);
            with_session(&app, &p.username, Json(json!({ "ok": true })).into_response())
        }
        Ok(Err(e)) => account_error(e),
        Err(crate::hashing::HashError::Busy) => busy(),
        Err(_) => error(StatusCode::INTERNAL_SERVER_ERROR, "Anmeldung abgebrochen"),
    }
}

/// Zu viele Passwort-Prüfungen gleichzeitig
fn busy() -> Response {
    error(StatusCode::TOO_MANY_REQUESTS, crate::hashing::busy_message())
}

async fn logout(State(app): State<Arc<App>>, headers: HeaderMap) -> Response {
    if let Some(id) = session_id(&headers) {
        app.hub.accounts.end_session(&id);
    }
    let mut res = Json(json!({ "ok": true })).into_response();
    if let Ok(v) = session_cookie("", 0).parse() {
        res.headers_mut().insert(header::SET_COOKIE, v);
    }
    res
}

async fn me(State(app): State<Arc<App>>, headers: HeaderMap) -> Response {
    let me = match guard(&app, &headers, Need::Login) {
        Ok(p) => p,
        Err(r) => return r,
    };
    let rights: Vec<Value> = RIGHTS.iter().map(|(id, label)| json!({ "id": id, "label": label })).collect();
    let body = json!({
        "username": me.username,
        "superadmin": me.superadmin,
        "rights": RIGHTS.iter().filter(|(r, _)| me.can(r)).map(|(r, _)| r).collect::<Vec<_>>(),
        "all_rights": rights,
        "token_login": me.username == TOKEN_USER,
        "testadmin": app.hub.cfg.testadmin_url.is_some() && me.can("testadmin"),
        "accounts_persistent": app.hub.accounts.persistent(),
    });
    ([(header::CACHE_CONTROL, "no-store")], Json(body)).into_response()
}

#[derive(Deserialize)]
struct PasswordChange {
    old: String,
    new: String,
}

async fn change_password(State(app): State<Arc<App>>, headers: HeaderMap, Json(req): Json<PasswordChange>) -> Response {
    // eigenes Passwort darf jedes Konto ändern
    let me = match guard(&app, &headers, Need::Login) {
        Ok(p) => p,
        Err(r) => return r,
    };
    if me.username == TOKEN_USER {
        return error(StatusCode::BAD_REQUEST, "Der Notzugang hat kein eigenes Passwort (Admin-Token)");
    }
    let (hub, token, name) = (app.hub.clone(), app.admin_token.expose().to_string(), me.username.clone());
    let result = crate::hashing::run(move || {
        hub.accounts.verify(&name, &req.old, &token, None)?;
        hub.accounts.update(&name, AccountUpdate { password: Some(req.new), ..Default::default() })
    })
    .await;
    match result {
        Ok(Ok(())) => {
            app.hub.changelog.record(&me.username, "accounts", vec![format!("Konto {}: Passwort geändert", me.username)], json!({}));
            Json(json!({ "ok": true })).into_response()
        }
        Ok(Err(AccountError::BadLogin)) => error(StatusCode::BAD_REQUEST, "altes Passwort falsch"),
        Ok(Err(e)) => account_error(e),
        Err(crate::hashing::HashError::Busy) => busy(),
        Err(_) => error(StatusCode::INTERNAL_SERVER_ERROR, "abgebrochen"),
    }
}

/// Zum Test-Admin (devapi) wechseln: Einmal-Ticket, die devapi löst es beim Backend ein
async fn handoff(State(app): State<Arc<App>>, headers: HeaderMap) -> Response {
    let me = match guard(&app, &headers, Need::Right("testadmin")) {
        Ok(p) => p,
        Err(r) => return r,
    };
    let Some(base) = &app.hub.cfg.testadmin_url else {
        return error(StatusCode::SERVICE_UNAVAILABLE, "TESTADMIN_URL nicht gesetzt");
    };
    match app.hub.accounts.issue_ticket(&me.username) {
        Some(t) => Json(json!({ "url": format!("{}/sso?ticket={t}", base.trim_end_matches('/')) })).into_response(),
        None => error(StatusCode::FORBIDDEN, "Konto nicht mehr aktiv"),
    }
}

#[derive(Deserialize)]
struct TicketQuery {
    #[serde(default)]
    ticket: String,
}

/// Aus dem Test-Admin herüberkommen: Ticket einlösen, Sitzung starten
async fn sso(State(app): State<Arc<App>>, Query(q): Query<TicketQuery>) -> Response {
    match app.hub.accounts.redeem_ticket(&q.ticket) {
        Some(p) => with_session(&app, &p.username, Redirect::to("/dev").into_response()),
        None => Redirect::to("/dev/login?abgelaufen").into_response(),
    }
}

async fn accounts(State(app): State<Arc<App>>, headers: HeaderMap) -> Response {
    if let Err(r) = guard(&app, &headers, Need::Super) {
        return r;
    }
    ([(header::CACHE_CONTROL, "no-store")], Json(json!({ "accounts": app.hub.accounts.view() }))).into_response()
}

#[derive(Deserialize)]
struct NewAccount {
    username: String,
    password: String,
    #[serde(default)]
    rights: std::collections::BTreeSet<String>,
    #[serde(default)]
    superadmin: bool,
}

async fn create_account(State(app): State<Arc<App>>, headers: HeaderMap, Json(req): Json<NewAccount>) -> Response {
    let me = match guard(&app, &headers, Need::Super) {
        Ok(p) => p,
        Err(r) => return r,
    };
    let hub = app.hub.clone();
    let line = format!("Konto angelegt: {} ({})", req.username.trim(), rights_text(&req.rights, req.superadmin));
    let result = crate::hashing::run(move || hub.accounts.create(&req.username, &req.password, req.rights, req.superadmin)).await;
    match result {
        Ok(Ok(())) => {
            app.hub.changelog.record(&me.username, "accounts", vec![line], json!({}));
            (StatusCode::CREATED, Json(json!({ "accounts": app.hub.accounts.view() }))).into_response()
        }
        Ok(Err(e)) => account_error(e),
        Err(crate::hashing::HashError::Busy) => busy(),
        Err(_) => error(StatusCode::INTERNAL_SERVER_ERROR, "abgebrochen"),
    }
}

async fn update_account(
    State(app): State<Arc<App>>,
    headers: HeaderMap,
    Path(name): Path<String>,
    Json(upd): Json<AccountUpdate>,
) -> Response {
    let me = match guard(&app, &headers, Need::Super) {
        Ok(p) => p,
        Err(r) => return r,
    };
    if name == me.username && (upd.superadmin == Some(false) || upd.disabled == Some(true)) {
        return error(StatusCode::BAD_REQUEST, "Dich selbst kannst du nicht sperren oder herabstufen");
    }
    let mut lines = Vec::new();
    if upd.password.is_some() {
        lines.push(format!("Konto {name}: Passwort neu gesetzt"));
    }
    if upd.rights.is_some() || upd.superadmin.is_some() {
        let before = app.hub.accounts.principal(&name);
        let rights = upd.rights.clone().or(before.as_ref().map(|p| p.rights.clone())).unwrap_or_default();
        let sup = upd.superadmin.or(before.map(|p| p.superadmin)).unwrap_or(false);
        lines.push(format!("Konto {name}: Rechte → {}", rights_text(&rights, sup)));
    }
    match upd.disabled {
        Some(true) => lines.push(format!("Konto {name}: gesperrt")),
        Some(false) => lines.push(format!("Konto {name}: entsperrt")),
        None => {}
    }
    let (hub, n) = (app.hub.clone(), name.clone());
    match tokio::task::spawn_blocking(move || hub.accounts.update(&n, upd)).await {
        Ok(Ok(())) => {
            app.hub.changelog.record(&me.username, "accounts", lines, json!({}));
            Json(json!({ "accounts": app.hub.accounts.view() })).into_response()
        }
        Ok(Err(e)) => account_error(e),
        Err(_) => error(StatusCode::INTERNAL_SERVER_ERROR, "abgebrochen"),
    }
}

async fn delete_account(State(app): State<Arc<App>>, headers: HeaderMap, Path(name): Path<String>) -> Response {
    let me = match guard(&app, &headers, Need::Super) {
        Ok(p) => p,
        Err(r) => return r,
    };
    if name == me.username {
        return error(StatusCode::BAD_REQUEST, "Dich selbst kannst du nicht löschen");
    }
    match app.hub.accounts.delete(&name) {
        Ok(()) => {
            app.hub.changelog.record(&me.username, "accounts", vec![format!("Konto gelöscht: {name}")], json!({}));
            Json(json!({ "accounts": app.hub.accounts.view() })).into_response()
        }
        Err(e) => account_error(e),
    }
}

// ==================== Für die devapi (Test-Admin), nur mit Admin-Token ====================

fn bearer_ok(app: &App, headers: &HeaderMap) -> bool {
    headers
        .get(header::AUTHORIZATION)
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.strip_prefix("Bearer "))
        .is_some_and(|t| constant_time_eq(t.as_bytes(), app.admin_token.expose().as_bytes()))
}

/// Login im Test-Admin prüfen (die devapi hat keine eigenen Konten)
pub async fn backend_verify(State(app): State<Arc<App>>, headers: HeaderMap, Json(req): Json<LoginReq>) -> Response {
    if !bearer_ok(&app, &headers) {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    let hub = app.hub.clone();
    let token = app.admin_token.expose().to_string();
    // Anfragen kommen über die devapi – deren Anfrager-IP kennen wir nicht, Sperre gilt dann je Name
    match crate::hashing::run(move || hub.accounts.verify(req.username.trim(), &req.password, &token, Some("testadmin"))).await {
        Ok(Ok(p)) => Json(p).into_response(),
        Ok(Err(e)) => account_error(e),
        Err(crate::hashing::HashError::Busy) => busy(),
        Err(_) => StatusCode::INTERNAL_SERVER_ERROR.into_response(),
    }
}

#[derive(Deserialize)]
pub struct TicketReq {
    #[serde(default)]
    ticket: String,
    #[serde(default)]
    username: String,
}

/// Vom Dev-Panel ausgestelltes Ticket einlösen (Wechsel Dev-Panel → Test-Admin)
pub async fn backend_redeem(State(app): State<Arc<App>>, headers: HeaderMap, Json(req): Json<TicketReq>) -> Response {
    if !bearer_ok(&app, &headers) {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    match app.hub.accounts.redeem_ticket(&req.ticket) {
        Some(p) => Json(p).into_response(),
        None => error(StatusCode::NOT_FOUND, "Ticket ungültig oder abgelaufen"),
    }
}

/// Ticket für einen im Test-Admin angemeldeten Admin ausstellen (Wechsel Test-Admin → Dev-Panel)
pub async fn backend_issue(State(app): State<Arc<App>>, headers: HeaderMap, Json(req): Json<TicketReq>) -> Response {
    if !bearer_ok(&app, &headers) {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    match app.hub.accounts.issue_ticket(&req.username) {
        Some(t) => Json(json!({ "ticket": t })).into_response(),
        None => error(StatusCode::NOT_FOUND, "Konto nicht aktiv"),
    }
}

/// Aktuelle Rechte eines Kontos (die devapi prüft damit ihre Sitzungen nach)
pub async fn backend_principal(State(app): State<Arc<App>>, headers: HeaderMap, Json(req): Json<TicketReq>) -> Response {
    if !bearer_ok(&app, &headers) {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    match app.hub.accounts.principal(&req.username) {
        Some(p) => Json(p).into_response(),
        None => error(StatusCode::NOT_FOUND, "Konto nicht aktiv"),
    }
}

// ==================== Kartenwerte ====================

async fn cards_list(State(app): State<Arc<App>>, headers: HeaderMap) -> Response {
    if let Err(r) = guard(&app, &headers, Need::Login) {
        return r;
    }
    ([(header::CACHE_CONTROL, "no-store")], Json(app.hub.cards.view())).into_response()
}

#[derive(Deserialize)]
struct CardStats {
    /// alle Werte der Karte; gleich pr0data = kein eigener Wert
    stats: std::collections::BTreeMap<String, u32>,
}

/// Eigene Werte einer Karte – gelten ab dem nächsten Spiel und beim nächsten Öffnen des Deck-Editors
async fn card_set(State(app): State<Arc<App>>, headers: HeaderMap, Path(id): Path<i64>, Json(req): Json<CardStats>) -> Response {
    let me = match guard(&app, &headers, Need::Right("settings")) {
        Ok(p) => p,
        Err(r) => return r,
    };
    match app.hub.cards.set(id, req.stats) {
        Ok(lines) => {
            app.hub.changelog.record(&me.username, "cards", lines, json!({ "card": id }));
            Json(app.hub.cards.view()).into_response()
        }
        Err(e) => error(StatusCode::BAD_REQUEST, e),
    }
}

#[derive(Deserialize)]
struct CardEnabled {
    enabled: bool,
}

/// Karte ein- oder ausschalten (alle Versionen): ausgeschaltet kann sie nicht ins Deck, Decks mit ihr spielen
/// nicht, die KI, der Draft und Booster lassen sie weg
async fn card_enable(State(app): State<Arc<App>>, headers: HeaderMap, Path(id): Path<i64>, Json(req): Json<CardEnabled>) -> Response {
    let me = match guard(&app, &headers, Need::Right("settings")) {
        Ok(p) => p,
        Err(r) => return r,
    };
    match app.hub.cards.set_enabled(id, req.enabled) {
        Ok(line) => {
            if let Some(line) = line {
                app.hub.changelog.record(&me.username, "cards", vec![line], json!({ "card": id, "enabled": req.enabled }));
            }
            Json(app.hub.cards.view()).into_response()
        }
        Err(e) => error(StatusCode::BAD_REQUEST, e),
    }
}

// ==================== Turniere ====================

async fn tournaments_list(State(app): State<Arc<App>>, headers: HeaderMap) -> Response {
    if let Err(r) = guard(&app, &headers, Need::Right("games")) {
        return r;
    }
    let crate::net::protocol::ServerMsg::Tournaments { tournaments } = app.hub.tournaments() else { unreachable!("immer Turnierliste") };
    ([(header::CACHE_CONTROL, "no-store")], Json(json!({ "tournaments": tournaments }))).into_response()
}

async fn tournament_cancel(State(app): State<Arc<App>>, headers: HeaderMap, Path(id): Path<String>) -> Response {
    let me = match guard(&app, &headers, Need::Right("games")) {
        Ok(p) => p,
        Err(r) => return r,
    };
    if !app.hub.tournament_cancel(&id) {
        return error(StatusCode::NOT_FOUND, "Turnier nicht gefunden");
    }
    app.hub.changelog.record(&me.username, "games", vec![format!("Turnier {id} abgebrochen")], json!({ "tournament": id }));
    Json(json!({ "ok": true })).into_response()
}

// ==================== Draft: Kartenbewertung ====================

fn draft_view(app: &App) -> Value {
    let s = crate::draft::RatingSettings::from_settings(&app.hub.settings.get().effective["draft"]);
    let cards = crate::draft::rate(&crate::draft::pool(&app.hub), s, &app.hub.draft.overrides());
    let tiers: Vec<Value> = (1..=s.tiers)
        .map(|t| {
            let of: Vec<u32> = cards.iter().filter(|c| c.tier == t).map(|c| c.rating).collect();
            json!({ "tier": t, "count": of.len(), "min": of.iter().min(), "max": of.iter().max() })
        })
        .collect();
    json!({ "settings": s, "tiers": tiers, "cards": cards })
}

/// Bewertung und Stufe jeder Karte im aktiven Pool
async fn draft_ratings(State(app): State<Arc<App>>, headers: HeaderMap) -> Response {
    if let Err(r) = guard(&app, &headers, Need::Right("settings")) {
        return r;
    }
    let a = app.clone();
    match tokio::task::spawn_blocking(move || draft_view(&a)).await {
        Ok(v) => ([(header::CACHE_CONTROL, "no-store")], Json(v)).into_response(),
        Err(_) => error(StatusCode::INTERNAL_SERVER_ERROR, "Bewertung fehlgeschlagen"),
    }
}

#[derive(Deserialize)]
struct DraftRating {
    /// `null` = wieder berechnen
    rating: Option<u32>,
}

/// Bewertung einer Karte überschreiben oder zurücksetzen
async fn draft_rating_set(State(app): State<Arc<App>>, headers: HeaderMap, Path(id): Path<i64>, Json(req): Json<DraftRating>) -> Response {
    let me = match guard(&app, &headers, Need::Right("settings")) {
        Ok(p) => p,
        Err(r) => return r,
    };
    let name = crate::draft::pool(&app.hub).into_iter().find(|c| c.id == id).map(|c| c.name);
    let Some(name) = name else { return error(StatusCode::NOT_FOUND, "Karte nicht im Draft-Pool") };
    match app.hub.draft.set(id, req.rating) {
        Ok(before) => {
            let show = |r: Option<u32>| r.map_or_else(|| "berechnet".to_string(), |r| r.to_string());
            let line = format!("Draft-Bewertung {name}: {} → {}", show(before), show(req.rating));
            app.hub.changelog.record(&me.username, "cards", vec![line], json!({ "card": id, "rating": req.rating }));
            let a = app.clone();
            Json(tokio::task::spawn_blocking(move || draft_view(&a)).await.unwrap_or_default()).into_response()
        }
        Err(e) => error(StatusCode::BAD_REQUEST, e),
    }
}

// ==================== Kartenkatalog (Karten-Repo, eigene Konten) ====================

#[allow(clippy::result_large_err)]
fn card_repo(app: &App) -> Result<Arc<crate::card_repo::CardRepo>, Response> {
    app.hub.card_repo.get().cloned().ok_or_else(|| error(StatusCode::SERVICE_UNAVAILABLE, "Kein Karten-Repo (CARDS_DIR fehlt)"))
}

/// Alle Karten mit Versionen und die Bilder im Repo, die noch keiner Karte zugeordnet sind
async fn cardrepo_overview(State(app): State<Arc<App>>, headers: HeaderMap) -> Response {
    if let Err(r) = guard(&app, &headers, Need::Right("settings")) {
        return r;
    }
    let repo = match card_repo(&app) {
        Ok(r) => r,
        Err(r) => return r,
    };
    let (cards, uncategorized) = tokio::task::spawn_blocking(move || (repo.defs(), repo.uncategorized())).await.unwrap_or_default();
    let sets: std::collections::BTreeSet<&str> = cards.iter().map(|c| c.set.as_str()).collect();
    let list: Vec<Value> =
        cards.iter().map(|c| json!({ "id": c.id, "name": c.name, "set": c.set, "stats": c.stats, "versions": c.versions })).collect();
    let body = json!({
        "cards": list,
        "uncategorized": uncategorized,
        "versions": crate::card_repo::VERSIONS,
        "stats": crate::card_repo::STATS,
        "sets": sets,
    });
    ([(header::CACHE_CONTROL, "no-store")], Json(body)).into_response()
}

async fn cardrepo_reload(State(app): State<Arc<App>>, headers: HeaderMap) -> Response {
    let me = match guard(&app, &headers, Need::Right("settings")) {
        Ok(p) => p,
        Err(r) => return r,
    };
    let repo = match card_repo(&app) {
        Ok(r) => r,
        Err(r) => return r,
    };
    match tokio::task::spawn_blocking(move || repo.reload()).await {
        Ok(Ok(n)) => {
            app.hub.changelog.record(&me.username, "cards", vec![format!("Kartenliste neu geladen ({n} Versionen)")], json!({}));
            Json(json!({ "ok": true, "versions": n })).into_response()
        }
        Ok(Err(e)) => error(StatusCode::BAD_REQUEST, e),
        Err(_) => error(StatusCode::INTERNAL_SERVER_ERROR, "abgebrochen"),
    }
}

#[derive(Deserialize)]
struct AssignReq {
    path: String,
    version: String,
    /// bestehende Karte – oder `new_card` für eine neue
    card_id: Option<i64>,
    new_card: Option<crate::card_repo::NewCard>,
}

/// Bild aus dem Repo einordnen: neue Version einer Karte oder neue Karte
async fn cardrepo_assign(State(app): State<Arc<App>>, headers: HeaderMap, Json(req): Json<AssignReq>) -> Response {
    let me = match guard(&app, &headers, Need::Right("settings")) {
        Ok(p) => p,
        Err(r) => return r,
    };
    let repo = match card_repo(&app) {
        Ok(r) => r,
        Err(r) => return r,
    };
    let path = req.path.clone();
    let result = tokio::task::spawn_blocking(move || match (req.card_id, &req.new_card) {
        (Some(id), None) => repo.add_version(id, &req.version, &req.path).map(|name| format!("{name}: {} = {}", req.version, req.path)),
        (None, Some(card)) => repo
            .add_card(card, &req.version, &req.path)
            .map(|id| format!("neue Karte {} ({}, ID {id}) mit {}", card.name.trim(), card.set, req.path)),
        _ => Err("Entweder eine bestehende Karte oder eine neue angeben".into()),
    })
    .await;
    match result {
        Ok(Ok(line)) => {
            app.hub.changelog.record(&me.username, "cards", vec![format!("Karte eingeordnet – {line}")], json!({ "path": path }));
            Json(json!({ "ok": true })).into_response()
        }
        Ok(Err(e)) => error(StatusCode::BAD_REQUEST, e),
        Err(_) => error(StatusCode::INTERNAL_SERVER_ERROR, "abgebrochen"),
    }
}

async fn cardrepo_remove_version(State(app): State<Arc<App>>, headers: HeaderMap, Path((id, version)): Path<(i64, String)>) -> Response {
    let me = match guard(&app, &headers, Need::Right("settings")) {
        Ok(p) => p,
        Err(r) => return r,
    };
    let repo = match card_repo(&app) {
        Ok(r) => r,
        Err(r) => return r,
    };
    let v = version.clone();
    match tokio::task::spawn_blocking(move || repo.remove_version(id, &v)).await {
        Ok(Ok(name)) => {
            app.hub.changelog.record(&me.username, "cards", vec![format!("Zuordnung entfernt: {name} {version}")], json!({ "id": id }));
            Json(json!({ "ok": true })).into_response()
        }
        Ok(Err(e)) => error(StatusCode::BAD_REQUEST, e),
        Err(_) => error(StatusCode::INTERNAL_SERVER_ERROR, "abgebrochen"),
    }
}

async fn cards_reset(State(app): State<Arc<App>>, headers: HeaderMap) -> Response {
    let me = match guard(&app, &headers, Need::Right("settings")) {
        Ok(p) => p,
        Err(r) => return r,
    };
    let n = app.hub.cards.reset();
    if n > 0 {
        app.hub.changelog.record(&me.username, "cards", vec![format!("Alle Kartenwerte zurück auf pr0data ({n} Karten)")], json!({}));
    }
    Json(app.hub.cards.view()).into_response()
}

// ==================== Kartenlayouts (Klick-Werkzeug) ====================

async fn card_layouts_list(State(app): State<Arc<App>>, headers: HeaderMap) -> Response {
    if let Err(r) = guard(&app, &headers, Need::Right("settings")) {
        return r;
    }
    // bekannte Kartenbilder als Vorschläge (eine Edition je Karte – andere Bilder per URL)
    let images: Vec<Value> = app.hub.cards.view()["cards"]
        .as_array()
        .map(|cards| cards.iter().map(|c| json!({ "name": c["name"], "image": c["image"], "set": c["set"] })).collect())
        .unwrap_or_default();
    let body = json!({ "layouts": app.hub.card_layouts.list(), "images": images, "stats": crate::card_layouts::STATS });
    ([(header::CACHE_CONTROL, "no-store")], Json(body)).into_response()
}

async fn card_layout_save(
    State(app): State<Arc<App>>,
    headers: HeaderMap,
    Path(id): Path<String>,
    Json(l): Json<crate::card_layouts::CardLayoutDef>,
) -> Response {
    let me = match guard(&app, &headers, Need::Right("settings")) {
        Ok(p) => p,
        Err(r) => return r,
    };
    if l.id != id {
        return error(StatusCode::BAD_REQUEST, "ID passt nicht zur Adresse");
    }
    let (name, pattern) = (l.name.clone(), l.pattern.clone());
    match app.hub.card_layouts.upsert(l, &me.username) {
        Ok(old) => {
            let what = if old.is_some() { "geändert" } else { "neu" };
            app.hub.changelog.record(
                &me.username,
                "card_layouts",
                vec![format!("Kartenlayout {what}: {name} ({pattern})")],
                json!({ "id": id }),
            );
            Json(json!({ "ok": true })).into_response()
        }
        Err(e) => error(StatusCode::BAD_REQUEST, e),
    }
}

async fn card_layout_delete(State(app): State<Arc<App>>, headers: HeaderMap, Path(id): Path<String>) -> Response {
    let me = match guard(&app, &headers, Need::Right("settings")) {
        Ok(p) => p,
        Err(r) => return r,
    };
    match app.hub.card_layouts.delete(&id) {
        Ok(true) => {
            app.hub.changelog.record(&me.username, "card_layouts", vec![format!("Kartenlayout gelöscht: {id}")], json!({ "id": id }));
            Json(json!({ "ok": true })).into_response()
        }
        Ok(false) => error(StatusCode::NOT_FOUND, "Layout gibt es nicht"),
        Err(e) => error(StatusCode::INTERNAL_SERVER_ERROR, e),
    }
}

// ==================== Export & Import ====================

const EXPORT_FORMAT: &str = "pr0arena-dev-export";
/// Bereiche (Spielmechaniken, Kartenbalancing, Patchnotes) mit dem Recht, das zum Importieren nötig ist.
/// Exportieren darf jedes Konto. Assets laufen über die Server-Backups.
const SECTIONS: &[(&str, &str)] =
    &[("settings", "settings"), ("cards", "settings"), ("card_layouts", "settings"), ("patchnotes", "patchnotes")];

#[derive(Deserialize)]
struct ExportQuery {
    /// kommagetrennt; leer = alle
    #[serde(default)]
    sections: String,
}

fn wanted(list: &str) -> Vec<&'static str> {
    SECTIONS.iter().map(|(s, _)| *s).filter(|s| list.is_empty() || list.split(',').any(|w| w.trim() == *s)).collect()
}

async fn export(State(app): State<Arc<App>>, headers: HeaderMap, Query(q): Query<ExportQuery>) -> Response {
    let me = match guard(&app, &headers, Need::Login) {
        Ok(p) => p,
        Err(r) => return r,
    };
    let mut sections = serde_json::Map::new();
    for s in wanted(&q.sections) {
        let v = match s {
            "settings" => app.hub.settings.overrides(),
            "cards" => app.hub.cards.export(),
            "card_layouts" => serde_json::to_value(app.hub.card_layouts.list()).unwrap_or_default(),
            _ => app.hub.patchnotes.get(),
        };
        sections.insert(s.into(), v);
    }
    let at = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis() as u64).unwrap_or(0);
    let body = json!({ "format": EXPORT_FORMAT, "version": 1, "exported_at": at, "exported_by": me.username, "sections": sections });
    tracing::info!("Dev-Panel: Export durch {} ({})", me.username, sections.keys().cloned().collect::<Vec<_>>().join(", "));
    ([(header::CACHE_CONTROL, "no-store")], Json(body)).into_response()
}

#[derive(Deserialize)]
struct ImportReq {
    /// Inhalt der Export-Datei
    data: Value,
    /// zu übernehmende Bereiche
    #[serde(default)]
    sections: Vec<String>,
    /// false = nur Vorschau
    #[serde(default)]
    apply: bool,
}

/// Vorschau bzw. Übernahme eines Bereichs: (Änderungen, Hinweise)
fn import_section(app: &App, section: &str, data: &Value, apply: bool) -> Result<(Vec<String>, Vec<String>), String> {
    match section {
        "settings" => {
            let before = app.hub.settings.get().effective.clone();
            let after = app.hub.settings.preview_overrides(data).map_err(|e| e.to_string())?;
            if apply {
                app.hub.settings.set_overrides(data.clone()).map_err(|e| e.to_string())?;
            }
            Ok((settings_lines(&before, &after).0, Vec::new()))
        }
        "cards" => app.hub.cards.import(data, apply),
        "card_layouts" => {
            let list: Vec<crate::card_layouts::CardLayoutDef> =
                serde_json::from_value(data.clone()).map_err(|e| format!("Kartenlayouts: {e}"))?;
            for l in &list {
                crate::card_layouts::validate(l).map_err(|e| format!("Kartenlayout {}: {e}", l.id))?;
            }
            let before = app.hub.card_layouts.list();
            let lines = if before == list { Vec::new() } else { vec![format!("Kartenlayouts: {} (bisher {})", list.len(), before.len())] };
            if apply {
                app.hub.card_layouts.replace(list)?;
            }
            Ok((lines, Vec::new()))
        }
        _ => {
            crate::patchnotes::validate(data)?;
            let before = app.hub.patchnotes.get();
            let count = |v: &Value| v.as_array().map_or(0, Vec::len);
            let lines = if &before == data {
                Vec::new()
            } else {
                vec![format!("Patchnotes: {} Einträge (bisher {})", count(data), count(&before))]
            };
            if apply {
                app.hub.patchnotes.set(data.clone())?;
            }
            Ok((lines, Vec::new()))
        }
    }
}

/// Export-Datei prüfen (Vorschau) oder ausgewählte Bereiche übernehmen. Jeder Bereich braucht sein Recht.
async fn import(State(app): State<Arc<App>>, headers: HeaderMap, Json(req): Json<ImportReq>) -> Response {
    let me = match guard(&app, &headers, Need::Login) {
        Ok(p) => p,
        Err(r) => return r,
    };
    if req.data["format"] != EXPORT_FORMAT {
        return error(StatusCode::BAD_REQUEST, "keine Export-Datei des Dev-Panels");
    }
    if req.data["version"] != 1 {
        return error(StatusCode::BAD_REQUEST, "unbekannte Version der Export-Datei");
    }
    let mut result = serde_json::Map::new();
    let mut changed_config = false;
    for (section, right) in SECTIONS {
        let Some(data) = req.data["sections"].get(*section) else { continue };
        let selected = req.sections.iter().any(|s| s == section);
        let entry = if !me.can(right) {
            json!({ "ok": false, "error": "dafür fehlt dir das Recht" })
        } else {
            match import_section(&app, section, data, req.apply && selected) {
                Ok((lines, notes)) => {
                    if req.apply && selected && !lines.is_empty() {
                        let from = req.data["exported_by"].as_str().unwrap_or("?");
                        let logged = lines.iter().map(|l| format!("Import ({from}): {l}")).collect();
                        app.hub.changelog.record(&me.username, section, logged, json!({ "import": true }));
                        changed_config |= *section == "settings";
                    }
                    json!({ "ok": true, "lines": lines, "notes": notes, "applied": req.apply && selected })
                }
                Err(e) => json!({ "ok": false, "error": e }),
            }
        };
        result.insert(section.to_string(), entry);
    }
    if changed_config {
        app.hub.push_config();
    }
    Json(json!({
        "exported_by": req.data["exported_by"],
        "exported_at": req.data["exported_at"],
        "sections": result,
    }))
    .into_response()
}

// ==================== Laufende Spiele, Spielerliste ====================

async fn games_list(State(app): State<Arc<App>>, headers: HeaderMap) -> Response {
    if let Err(r) = guard(&app, &headers, Need::Right("games")) {
        return r;
    }
    ([(header::CACHE_CONTROL, "no-store")], Json(json!({ "games": app.hub.admin_games() }))).into_response()
}

#[derive(Deserialize)]
struct GameEndReq {
    result: crate::engine::AdminResult,
    /// Grund für die Spieler (z.B. „Multi-Account“); leer = keiner
    #[serde(default)]
    reason: String,
}

/// Höchstlänge des Grundes beim Beenden eines Spiels
const END_REASON_CHARS: usize = 200;

async fn game_end(State(app): State<Arc<App>>, headers: HeaderMap, Path(id): Path<String>, Json(req): Json<GameEndReq>) -> Response {
    let me = match guard(&app, &headers, Need::Right("games")) {
        Ok(p) => p,
        Err(r) => return r,
    };
    let reason: String = req.reason.trim().chars().take(END_REASON_CHARS).collect();
    if !app.hub.end_game_by_admin(&id, req.result.outcome(), &reason) {
        return error(StatusCode::NOT_FOUND, "Dieses Spiel läuft nicht mehr");
    }
    let line = if reason.is_empty() {
        format!("Spiel {id} beendet: {}", req.result.label())
    } else {
        format!("Spiel {id} beendet: {} – Grund: {reason}", req.result.label())
    };
    app.hub.changelog.record(&me.username, "games", vec![line], json!({ "game_id": id }));
    Json(json!({ "ok": true })).into_response()
}

async fn game_tiebreak(State(app): State<Arc<App>>, headers: HeaderMap, Path(id): Path<String>) -> Response {
    let me = match guard(&app, &headers, Need::Right("games")) {
        Ok(p) => p,
        Err(r) => return r,
    };
    match app.hub.force_tiebreak(&id).await {
        None => error(StatusCode::NOT_FOUND, "Dieses Spiel läuft nicht mehr"),
        Some(false) => error(StatusCode::CONFLICT, "Nur in Serien (Best of) und nicht schon im Tiebreaker"),
        Some(true) => {
            app.hub.changelog.record(&me.username, "games", vec![format!("Spiel {id}: Tiebreaker erzwungen")], json!({ "game_id": id }));
            Json(json!({ "ok": true })).into_response()
        }
    }
}

/// Alle, die die Arena benutzt haben: Spielerliste, dazu Namen aus der Integritätsprüfung (ältere Konten),
/// letzte Spiele, Markierung, Online-Status
async fn players_list(State(app): State<Arc<App>>, headers: HeaderMap) -> Response {
    let me = match guard(&app, &headers, Need::Right("games")) {
        Ok(p) => p,
        Err(r) => return r,
    };
    // Markierungen nur mit Recht „Integrität“, Dunkle Materie nur mit Recht „Shop“
    let (flags, coins) = (me.can("integrity"), me.can("cardbacks"));
    // mehrere SQLite-Abfragen – nicht auf dem Async-Thread
    let hub = app.hub.clone();
    match tokio::task::spawn_blocking(move || player_rows(&hub, flags, coins)).await {
        Ok(list) => ([(header::CACHE_CONTROL, "no-store")], Json(json!({ "players": list }))).into_response(),
        Err(_) => error(StatusCode::INTERNAL_SERVER_ERROR, "Spielerliste abgebrochen"),
    }
}

/// Anzeigenamen eines eigenen Kontos zurücksetzen (z.B. anstößig): Der Spieler wählt beim nächsten Verbinden einen
/// neuen; ist er online, wird er dafür kurz getrennt.
async fn player_reset_nick(State(app): State<Arc<App>>, headers: HeaderMap, Path(id): Path<i64>) -> Response {
    let me = match guard(&app, &headers, Need::Right("games")) {
        Ok(p) => p,
        Err(r) => return r,
    };
    if !crate::player_accounts::is_own(id) {
        return error(StatusCode::BAD_REQUEST, "Nur eigene Konten haben einen Anzeigenamen");
    }
    let old = app.hub.player_accounts.nick(id);
    match app.hub.reset_nick(id) {
        Ok(true) => {
            let line = format!("Anzeigename zurückgesetzt: {} ({id})", old.unwrap_or_default());
            app.hub.changelog.record(&me.username, "games", vec![line], json!({ "user_id": id }));
            Json(json!({ "ok": true })).into_response()
        }
        Ok(false) => error(StatusCode::BAD_REQUEST, "Dieses Konto hat keinen Anzeigenamen"),
        Err(e) if e.code == "player_busy" => error(StatusCode::CONFLICT, e.message),
        Err(e) => error(StatusCode::INTERNAL_SERVER_ERROR, e.message),
    }
}

#[derive(Deserialize)]
struct SetNickReq {
    nick: String,
    #[serde(default)]
    lock: bool,
}

/// Anzeigenamen setzen (z.B. nach unpassenden Namen), auf Wunsch gesperrt – der Spieler kann ihn dann nicht ändern
async fn player_set_nick(State(app): State<Arc<App>>, headers: HeaderMap, Path(id): Path<i64>, Json(r): Json<SetNickReq>) -> Response {
    let me = match guard(&app, &headers, Need::Right("games")) {
        Ok(p) => p,
        Err(r) => return r,
    };
    let (hub, admin) = (app.hub.clone(), me.username.clone());
    let lock = r.lock;
    match tokio::task::spawn_blocking(move || hub.admin_set_nick(id, &r.nick, lock.then_some(admin.as_str()))).await {
        Ok(Ok(nick)) => {
            let line = format!("Anzeigename gesetzt{}: {nick} ({id})", if lock { " und gesperrt" } else { "" });
            app.hub.changelog.record(&me.username, "games", vec![line], json!({ "user_id": id }));
            Json(json!({ "ok": true, "nick": nick })).into_response()
        }
        Ok(Err(e)) if e.code == "player_busy" => error(StatusCode::CONFLICT, e.message),
        Ok(Err(e)) => error(StatusCode::BAD_REQUEST, e.message),
        Err(_) => error(StatusCode::INTERNAL_SERVER_ERROR, "abgebrochen"),
    }
}

/// Anzeigenamen sperren oder freigeben
async fn player_lock_nick(State(app): State<Arc<App>>, headers: HeaderMap, Path(id): Path<i64>, Json(r): Json<LockReq>) -> Response {
    let me = match guard(&app, &headers, Need::Right("games")) {
        Ok(p) => p,
        Err(r) => return r,
    };
    match app.hub.lock_nick(id, r.locked.then_some(me.username.as_str())) {
        Ok(true) => {
            let line = format!("Anzeigename {}: {id}", if r.locked { "gesperrt" } else { "freigegeben" });
            app.hub.changelog.record(&me.username, "games", vec![line], json!({ "user_id": id }));
            Json(json!({ "ok": true })).into_response()
        }
        Ok(false) => error(StatusCode::BAD_REQUEST, "Dieses Konto hat keinen Anzeigenamen"),
        Err(e) => error(StatusCode::INTERNAL_SERVER_ERROR, e.message),
    }
}

/// Passwort eines eigenen Kontos zurücksetzen: neues Einmal-Passwort (wird nur hier einmal angezeigt),
/// alte Sitzungen gelten nicht mehr
async fn player_reset_password(State(app): State<Arc<App>>, headers: HeaderMap, Path(id): Path<i64>) -> Response {
    let me = match guard(&app, &headers, Need::Right("games")) {
        Ok(p) => p,
        Err(r) => return r,
    };
    if !crate::player_accounts::is_own(id) {
        return error(StatusCode::BAD_REQUEST, "Nur eigene Konten – pr0data-Konten haben hier kein Passwort");
    }
    let hub = app.hub.clone();
    match crate::hashing::run(move || hub.player_accounts.reset_password(id)).await {
        Ok(Ok((name, password))) => {
            app.hub.changelog.record(
                &me.username,
                "games",
                vec![format!("Passwort zurückgesetzt: {name} ({id})")],
                json!({ "user_id": id }),
            );
            ([(header::CACHE_CONTROL, "no-store")], Json(json!({ "name": name, "password": password }))).into_response()
        }
        Ok(Err(crate::player_accounts::PlayerAccountError::Unknown)) => error(StatusCode::NOT_FOUND, "Konto gibt es nicht"),
        Ok(Err(e)) => error(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()),
        Err(_) => error(StatusCode::INTERNAL_SERVER_ERROR, "abgebrochen"),
    }
}

/// Eigenes Profilbild eines Spielers entfernen (z.B. unpassend); er bekommt wieder das ursprüngliche
/// Alle Daten eines Spielers löschen (Art. 17 DSGVO) – nur Superadmins, nicht rückgängig zu machen
async fn player_delete(State(app): State<Arc<App>>, headers: HeaderMap, Path(id): Path<i64>) -> Response {
    let me = match guard(&app, &headers, Need::Super) {
        Ok(p) => p,
        Err(r) => return r,
    };
    match crate::gdpr::delete_player(&app.hub, id) {
        Ok(report) => {
            // ohne Namen: das Protokoll soll keine Daten des gelöschten Spielers behalten
            app.hub.changelog.record(&me.username, "games", vec![format!("Spielerdaten gelöscht: #{id}")], report.clone());
            Json(report).into_response()
        }
        Err(e) if e.code == "player_busy" => error(StatusCode::CONFLICT, e.message),
        Err(e) => error(StatusCode::BAD_REQUEST, e.message),
    }
}

/// Profilbild für einen Spieler setzen (Body: die Bilddatei); sperrt es zugleich
fn tournament_history_body(app: &App) -> Value {
    let since = app.hub.results.tournaments_since().map(|(id, at)| json!({ "id": id, "at": at }));
    json!({ "since": since, "counted": app.hub.results.tournament_history_count().unwrap_or(0) })
}

/// Turnierverlauf: seit wann er zeigt und wie viele Turniere das sind
async fn tournament_history_info(State(app): State<Arc<App>>, headers: HeaderMap) -> Response {
    if let Err(r) = guard(&app, &headers, Need::Right("games")) {
        return r;
    }
    ([(header::CACHE_CONTROL, "no-store")], Json(tournament_history_body(&app))).into_response()
}

/// Turnierverlauf neu beginnen (gespeichert bleibt alles, rückgängig mit DELETE); beendete Turniere verschwinden
/// auch aus der Lobby
async fn tournament_history_reset(State(app): State<Arc<App>>, headers: HeaderMap) -> Response {
    let me = match guard(&app, &headers, Need::Right("games")) {
        Ok(p) => p,
        Err(r) => return r,
    };
    match app.hub.results.reset_tournament_history() {
        Ok(_) => {
            let removed = app.hub.clear_finished_tournaments();
            app.hub.changelog.record(
                &me.username,
                "games",
                vec![format!("Turnierverlauf neu begonnen ({removed} beendete aus der Lobby genommen)")],
                json!({}),
            );
            Json(tournament_history_body(&app)).into_response()
        }
        Err(e) => error(StatusCode::INTERNAL_SERVER_ERROR, format!("nicht gespeichert: {e}")),
    }
}

/// Neustart des Turnierverlaufs aufheben: wieder alle Turniere zeigen
async fn tournament_history_unreset(State(app): State<Arc<App>>, headers: HeaderMap) -> Response {
    let me = match guard(&app, &headers, Need::Right("games")) {
        Ok(p) => p,
        Err(r) => return r,
    };
    match app.hub.results.clear_tournament_history_reset() {
        Ok(_) => {
            app.hub.changelog.record(&me.username, "games", vec!["Turnierverlauf zeigt wieder alle Turniere".into()], json!({}));
            Json(tournament_history_body(&app)).into_response()
        }
        Err(e) => error(StatusCode::INTERNAL_SERVER_ERROR, format!("nicht gespeichert: {e}")),
    }
}

/// Bestenliste: seit wann sie zählt und wie viele Spiele das sind
async fn leaderboard_info(State(app): State<Arc<App>>, headers: HeaderMap) -> Response {
    if let Err(r) = guard(&app, &headers, Need::Right("games")) {
        return r;
    }
    let counted = app.hub.results.leaderboard_results().map(|r| r.len()).unwrap_or(0);
    let since = app.hub.results.leaderboard_since().map(|(id, at)| json!({ "id": id, "at": at }));
    ([(header::CACHE_CONTROL, "no-store")], Json(json!({ "since": since, "counted": counted }))).into_response()
}

/// Bestenliste neu beginnen (die Spielhistorie bleibt, rückgängig mit DELETE)
async fn leaderboard_reset(State(app): State<Arc<App>>, headers: HeaderMap) -> Response {
    let me = match guard(&app, &headers, Need::Right("games")) {
        Ok(p) => p,
        Err(r) => return r,
    };
    match app.hub.results.reset_leaderboard() {
        Ok((id, at)) => {
            app.hub.leaderboard_changed();
            app.hub.changelog.record(
                &me.username,
                "games",
                vec![format!("Bestenliste zurückgesetzt (zählt ab Spiel #{})", id + 1)],
                json!({ "since": id }),
            );
            Json(json!({ "since": { "id": id, "at": at }, "counted": 0 })).into_response()
        }
        Err(e) => error(StatusCode::INTERNAL_SERVER_ERROR, format!("nicht gespeichert: {e}")),
    }
}

/// Neustart der Bestenliste aufheben: wieder alle Spiele zählen
async fn leaderboard_unreset(State(app): State<Arc<App>>, headers: HeaderMap) -> Response {
    let me = match guard(&app, &headers, Need::Right("games")) {
        Ok(p) => p,
        Err(r) => return r,
    };
    match app.hub.results.clear_leaderboard_reset() {
        Ok(_) => {
            app.hub.leaderboard_changed();
            app.hub.changelog.record(&me.username, "games", vec!["Bestenliste zählt wieder alle Spiele".into()], json!({}));
            let counted = app.hub.results.leaderboard_results().map(|r| r.len()).unwrap_or(0);
            Json(json!({ "since": null, "counted": counted })).into_response()
        }
        Err(e) => error(StatusCode::INTERNAL_SERVER_ERROR, format!("nicht gespeichert: {e}")),
    }
}

async fn player_set_avatar(State(app): State<Arc<App>>, headers: HeaderMap, Path(id): Path<i64>, body: Bytes) -> Response {
    let me = match guard(&app, &headers, Need::Right("games")) {
        Ok(p) => p,
        Err(r) => return r,
    };
    let (hub, admin) = (app.hub.clone(), me.username.clone());
    match tokio::task::spawn_blocking(move || crate::avatars::set_by_admin(&hub, id, &body, &admin)).await {
        Ok(Ok(url)) => {
            app.hub.changelog.record(
                &me.username,
                "games",
                vec![format!("Profilbild gesetzt und gesperrt: {id}")],
                json!({ "user_id": id }),
            );
            Json(json!({ "ok": true, "avatar": url })).into_response()
        }
        Ok(Err(e)) => error(StatusCode::BAD_REQUEST, e.to_string()),
        Err(_) => error(StatusCode::INTERNAL_SERVER_ERROR, "abgebrochen"),
    }
}

#[derive(Deserialize)]
struct LockReq {
    locked: bool,
}

/// Profilbild sperren (der Spieler kann es nicht mehr ändern) oder wieder freigeben
async fn player_lock_avatar(State(app): State<Arc<App>>, headers: HeaderMap, Path(id): Path<i64>, Json(r): Json<LockReq>) -> Response {
    let me = match guard(&app, &headers, Need::Right("games")) {
        Ok(p) => p,
        Err(r) => return r,
    };
    match crate::avatars::set_lock(&app.hub, id, r.locked.then_some(me.username.as_str())) {
        Ok(()) => {
            let line = format!("Profilbild {}: {id}", if r.locked { "gesperrt" } else { "freigegeben" });
            app.hub.changelog.record(&me.username, "games", vec![line], json!({ "user_id": id }));
            Json(json!({ "ok": true })).into_response()
        }
        Err(e) => error(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()),
    }
}

async fn player_remove_avatar(State(app): State<Arc<App>>, headers: HeaderMap, Path(id): Path<i64>) -> Response {
    let me = match guard(&app, &headers, Need::Right("games")) {
        Ok(p) => p,
        Err(r) => return r,
    };
    match crate::avatars::remove(&app.hub, id) {
        Ok(true) => {
            app.hub.changelog.record(&me.username, "games", vec![format!("Profilbild entfernt: {id}")], json!({ "user_id": id }));
            Json(json!({ "ok": true })).into_response()
        }
        Ok(false) => error(StatusCode::NOT_FOUND, "Kein eigenes Profilbild"),
        Err(e) => error(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()),
    }
}

/// Datenauskunft (Art. 15/20 DSGVO): alles, was zu einem Spieler gespeichert ist, als JSON.
/// Daten anderer Spieler (Namen in Verdachtsfällen) und interne Notizen bleiben draußen.
async fn player_export(State(app): State<Arc<App>>, headers: HeaderMap, Path(id): Path<i64>) -> Response {
    let me = match guard(&app, &headers, Need::Right("games")) {
        Ok(p) => p,
        Err(r) => return r,
    };
    let hub = app.hub.clone();
    let Ok(data) = tokio::task::spawn_blocking(move || crate::gdpr::player_data(&hub, id)).await else {
        return error(StatusCode::INTERNAL_SERVER_ERROR, "abgebrochen");
    };
    app.hub.changelog.record(&me.username, "games", vec![format!("Datenauskunft erstellt: {id}")], json!({ "user_id": id }));
    ([(header::CACHE_CONTROL, "no-store")], Json(data)).into_response()
}

/// Zeilen der Spielerliste, zuletzt gesehene zuerst
/// `with_flags` / `with_coins`: Markierungen bzw. Dunkle Materie mitliefern (je nach Recht)
fn player_rows(hub: &crate::hub::Hub, with_flags: bool, with_coins: bool) -> Vec<Value> {
    let mut players: std::collections::HashMap<i64, Value> = std::collections::HashMap::new();
    for (id, name, last_seen) in hub.integrity.known_users().unwrap_or_default() {
        players.insert(id, json!({ "user_id": id, "name": name, "first_seen": null, "last_seen": last_seen }));
    }
    for p in hub.prefs.seen().unwrap_or_default() {
        players.insert(p.user_id, json!({ "user_id": p.user_id, "name": p.name, "first_seen": p.first_seen, "last_seen": p.last_seen }));
    }
    let games = hub.results.last_games().unwrap_or_default();
    let flags: std::collections::HashMap<i64, String> = if with_flags {
        hub.integrity.flags().unwrap_or_default().into_iter().map(|f| (f.user_id, f.reason)).collect()
    } else {
        Default::default()
    };
    let online = hub.online();
    let coins = if with_coins { hub.cardbacks.all_coins().unwrap_or_default() } else { Default::default() };
    let mut list: Vec<Value> = players
        .into_values()
        .map(|mut p| {
            let id = p["user_id"].as_i64().unwrap_or_default();
            let (last_game, count) = games.get(&id).cloned().map_or((Value::Null, 0), |(at, n)| (json!(at), n));
            p["last_game"] = last_game;
            p["games"] = json!(count);
            if with_flags {
                p["flagged"] = json!(flags.get(&id));
            }
            p["online"] = json!(online.contains_key(&id));
            p["in_game"] = json!(online.get(&id).cloned().flatten());
            if with_coins {
                p["coins"] = json!(coins.get(&id).copied().unwrap_or(0));
            }
            p["own_account"] = json!(crate::player_accounts::is_own(id));
            if crate::player_accounts::is_own(id) {
                p["login"] = json!(hub.player_accounts.info(id).map(|(name, _, _)| name));
                p["nick"] = json!(hub.player_accounts.nick(id));
                p["nick_locked"] = json!(hub.player_accounts.nick_lock(id).map(|(by, at)| json!({ "by": by, "at": at })));
            }
            p["avatar"] = json!(crate::avatars::url_of(hub, id));
            p["avatar_locked"] = json!(hub.prefs.avatar_lock(id).map(|(by, at)| json!({ "by": by, "at": at })));
            p
        })
        .collect();
    // „YYYY-MM-DD HH:MM:SS“ sortiert als Text richtig
    list.sort_by(|a, b| b["last_seen"].as_str().cmp(&a["last_seen"].as_str()));
    list
}

// ==================== Tickets (Meldungen von Spielern) ====================

#[derive(Deserialize)]
struct ReportQuery {
    /// open | in_progress | closed; fehlt → alle
    status: Option<crate::tickets::TicketStatus>,
}

/// Screenshot einer Meldung (nur mit Recht „Tickets“)
async fn ticket_image(State(app): State<Arc<App>>, headers: HeaderMap, Path(file): Path<String>) -> Response {
    if let Err(r) = guard(&app, &headers, Need::Right("tickets")) {
        return r;
    }
    let Some(path) = app.hub.tickets.image_path(&file) else { return error(StatusCode::NOT_FOUND, "Gibt es nicht") };
    let mime = match file.rsplit('.').next() {
        Some("png") => "image/png",
        Some("webp") => "image/webp",
        _ => "image/jpeg",
    };
    match tokio::fs::read(&path).await {
        Ok(bytes) => ([(header::CONTENT_TYPE, mime), (header::CACHE_CONTROL, "private, no-store")], bytes).into_response(),
        Err(_) => error(StatusCode::NOT_FOUND, "Gibt es nicht"),
    }
}

async fn tickets_list(State(app): State<Arc<App>>, headers: HeaderMap, Query(q): Query<ReportQuery>) -> Response {
    if let Err(r) = guard(&app, &headers, Need::Right("tickets")) {
        return r;
    }
    match (app.hub.tickets.list(q.status, 500), app.hub.tickets.open_count()) {
        (Ok(tickets), Ok(open)) => {
            let body =
                json!({ "tickets": tickets, "open": open, "persistent": app.hub.cfg.data_dir.as_deref().is_some_and(|d| !d.is_empty()) });
            ([(header::CACHE_CONTROL, "no-store")], Json(body)).into_response()
        }
        (Err(e), _) | (_, Err(e)) => error(StatusCode::INTERNAL_SERVER_ERROR, format!("Tickets nicht lesbar: {e}")),
    }
}

#[derive(Deserialize)]
struct ReportUpdate {
    status: crate::tickets::TicketStatus,
    #[serde(default)]
    note: String,
    /// Antwort an den Spieler (sieht er unter „Meine Meldungen“)
    #[serde(default)]
    reply: String,
}

async fn ticket_update(State(app): State<Arc<App>>, headers: HeaderMap, Path(id): Path<i64>, Json(u): Json<ReportUpdate>) -> Response {
    let me = match guard(&app, &headers, Need::Right("tickets")) {
        Ok(p) => p,
        Err(r) => return r,
    };
    match app.hub.tickets.update(id, u.status, &u.note, &u.reply, &me.username) {
        Ok(Some((user_id, changed))) => {
            // Spieler online und Status/Antwort neu? Kurzer Hinweis, Details unter „Meine Meldungen“
            if changed {
                let notice =
                    crate::user_error::UserError::new("report_updated", format!("Deine Meldung #{id} wurde bearbeitet")).with("id", id);
                app.hub.send_to(user_id, crate::net::protocol::ServerMsg::Notice { notice });
            }
            Json(json!({ "ok": true })).into_response()
        }
        Ok(None) => error(StatusCode::NOT_FOUND, "Ticket gibt es nicht"),
        Err(e) => error(StatusCode::INTERNAL_SERVER_ERROR, format!("Ticket nicht gespeichert: {e}")),
    }
}

// ==================== Integrität (Mehrfach-Accounts) ====================

#[derive(Deserialize)]
struct SuspicionQuery {
    /// open | dismissed | confirmed; fehlt → alle
    status: Option<crate::integrity::SuspicionStatus>,
}

async fn integrity_overview(State(app): State<Arc<App>>, headers: HeaderMap, Query(q): Query<SuspicionQuery>) -> Response {
    if let Err(r) = guard(&app, &headers, Need::Right("integrity")) {
        return r;
    }
    let i = &app.hub.integrity;
    match (i.suspicions(q.status, 500), i.flags(), i.open_suspicions()) {
        (Ok(suspicions), Ok(flags), Ok(open)) => {
            let body = json!({ "suspicions": suspicions, "flags": flags, "open": open,
                               "persistent": app.hub.cfg.data_dir.as_deref().is_some_and(|d| !d.is_empty()),
                               "retention_days": crate::integrity::RETENTION_DAYS });
            ([(header::CACHE_CONTROL, "no-store")], Json(body)).into_response()
        }
        _ => error(StatusCode::INTERNAL_SERVER_ERROR, "Integritätsdaten nicht lesbar"),
    }
}

#[derive(Deserialize)]
struct SuspicionReview {
    status: crate::integrity::SuspicionStatus,
}

async fn integrity_review(
    State(app): State<Arc<App>>,
    headers: HeaderMap,
    Path(id): Path<i64>,
    Json(r): Json<SuspicionReview>,
) -> Response {
    let me = match guard(&app, &headers, Need::Right("integrity")) {
        Ok(p) => p,
        Err(r) => return r,
    };
    match app.hub.integrity.review(id, r.status, &me.username) {
        Ok(true) => Json(json!({ "ok": true })).into_response(),
        Ok(false) => error(StatusCode::NOT_FOUND, "Verdachtsfall gibt es nicht"),
        Err(e) => error(StatusCode::INTERNAL_SERVER_ERROR, format!("nicht gespeichert: {e}")),
    }
}

#[derive(Deserialize)]
struct FlagReq {
    user_id: i64,
    /// optional; sonst der zuletzt gesehene Name
    #[serde(default)]
    user_name: Option<String>,
    #[serde(default)]
    reason: String,
}

async fn integrity_flag(State(app): State<Arc<App>>, headers: HeaderMap, Json(f): Json<FlagReq>) -> Response {
    let me = match guard(&app, &headers, Need::Right("integrity")) {
        Ok(p) => p,
        Err(r) => return r,
    };
    if f.reason.trim().is_empty() {
        return error(StatusCode::BAD_REQUEST, "Bitte einen Grund angeben");
    }
    let name = f
        .user_name
        .filter(|n| !n.trim().is_empty())
        .or_else(|| app.hub.integrity.name_of(f.user_id))
        .unwrap_or_else(|| format!("#{}", f.user_id));
    match app.hub.integrity.flag(f.user_id, &name, &f.reason, &me.username) {
        Ok(()) => {
            app.hub.leaderboard_changed();
            app.hub.changelog.record(
                &me.username,
                "integrity",
                vec![format!("Konto markiert: {name} ({}) – {}", f.user_id, f.reason.trim())],
                json!({ "user_id": f.user_id }),
            );
            Json(json!({ "ok": true })).into_response()
        }
        Err(e) => error(StatusCode::INTERNAL_SERVER_ERROR, format!("nicht gespeichert: {e}")),
    }
}

async fn integrity_unflag(State(app): State<Arc<App>>, headers: HeaderMap, Path(user_id): Path<i64>) -> Response {
    let me = match guard(&app, &headers, Need::Right("integrity")) {
        Ok(p) => p,
        Err(r) => return r,
    };
    match app.hub.integrity.unflag(user_id) {
        Ok(true) => {
            app.hub.leaderboard_changed();
            app.hub.changelog.record(
                &me.username,
                "integrity",
                vec![format!("Markierung entfernt: {user_id}")],
                json!({ "user_id": user_id }),
            );
            Json(json!({ "ok": true })).into_response()
        }
        Ok(false) => error(StatusCode::NOT_FOUND, "Konto ist nicht markiert"),
        Err(e) => error(StatusCode::INTERNAL_SERVER_ERROR, format!("nicht gespeichert: {e}")),
    }
}

async fn integrity_links(State(app): State<Arc<App>>, headers: HeaderMap, Path(user_id): Path<i64>) -> Response {
    if let Err(r) = guard(&app, &headers, Need::Right("integrity")) {
        return r;
    }
    match app.hub.integrity.links(user_id) {
        Ok(links) => Json(json!({ "user_id": user_id, "name": app.hub.integrity.name_of(user_id), "links": links })).into_response(),
        Err(e) => error(StatusCode::INTERNAL_SERVER_ERROR, format!("nicht lesbar: {e}")),
    }
}

// ==================== Kartenrückseiten & Münzen ====================

fn cardback_error(e: crate::cardbacks::CardBackError) -> Response {
    use crate::cardbacks::CardBackError as E;
    match e {
        E::Db(e) => error(StatusCode::INTERNAL_SERVER_ERROR, format!("nicht gespeichert: {e}")),
        E::Unknown => error(StatusCode::NOT_FOUND, e.to_string()),
        other => error(StatusCode::BAD_REQUEST, other.to_string()),
    }
}

async fn cardbacks_overview(State(app): State<Arc<App>>, headers: HeaderMap) -> Response {
    if let Err(r) = guard(&app, &headers, Need::Right("cardbacks")) {
        return r;
    }
    let cb = &app.hub.cardbacks;
    // wählbare Bilder: eingebaute (Frontend) und im Reiter „Assets“ hochgeladene
    let mut images: Vec<String> = crate::cardbacks::builtin_catalog().into_iter().map(|d| d.image).collect();
    if app.hub.assets.enabled() {
        let uploaded = app.hub.assets.files().unwrap_or_default();
        images.extend(uploaded.into_iter().filter(|f| f.kind == crate::assets::Kind::Image).map(|f| format!("/live/files/{}", f.name)));
    }
    let modes: Vec<&str> = app.hub.settings.get().modes().iter().map(|m| m.id).collect();
    let body = json!({
        "catalog": cb.catalog(),
        "coin_rules": cb.coin_rules(),
        "emote_slots": cb.emote_slot_count(),
        "images": images,
        "modes": modes,
    });
    ([(header::CACHE_CONTROL, "no-store")], Json(body)).into_response()
}

async fn cardbacks_rules(State(app): State<Arc<App>>, headers: HeaderMap, Json(rules): Json<crate::cardbacks::CoinRules>) -> Response {
    let me = match guard(&app, &headers, Need::Right("cardbacks")) {
        Ok(p) => p,
        Err(r) => return r,
    };
    if rules.per_game > 10_000 || rules.per_win > 10_000 || rules.min_rounds > 100 || rules.daily_cap > 1_000_000 {
        return error(StatusCode::BAD_REQUEST, "Werte zu groß");
    }
    let old = app.hub.cardbacks.coin_rules();
    match app.hub.cardbacks.set_coin_rules(rules) {
        Ok(()) => {
            let (o, n) = (serde_json::to_value(old).unwrap_or_default(), serde_json::to_value(rules).unwrap_or_default());
            let mut changes = Vec::new();
            leaf_changes(&o, &n, "dunkle_materie", &mut changes);
            let lines = changes.iter().map(|(k, a, b)| format!("{k}: {a} → {b}")).collect::<Vec<_>>();
            if !lines.is_empty() {
                app.hub.changelog.record(&me.username, "cardbacks", lines, json!({ "coin_rules": rules }));
            }
            Json(json!({ "ok": true })).into_response()
        }
        Err(e) => error(StatusCode::INTERNAL_SERVER_ERROR, format!("nicht gespeichert: {e}")),
    }
}

#[derive(Deserialize)]
struct EmoteSlotsReq {
    count: u32,
}

/// Wie viele Emotes jeder im Spiel zur Auswahl hat
async fn cardbacks_emote_slots(State(app): State<Arc<App>>, headers: HeaderMap, Json(req): Json<EmoteSlotsReq>) -> Response {
    let me = match guard(&app, &headers, Need::Right("cardbacks")) {
        Ok(p) => p,
        Err(r) => return r,
    };
    let old = app.hub.cardbacks.emote_slot_count();
    match app.hub.cardbacks.set_emote_slot_count(req.count) {
        Ok(()) => {
            if old != req.count {
                let line = format!("Emote-Plätze: {old} → {}", req.count);
                app.hub.changelog.record(&me.username, "cardbacks", vec![line], json!({ "emote_slots": req.count }));
            }
            Json(json!({ "ok": true })).into_response()
        }
        Err(e) => cardback_error(e),
    }
}

/// Freischaltregel in Worten (Protokoll)
fn kind_text(k: crate::cardbacks::ItemKind) -> &'static str {
    match k {
        crate::cardbacks::ItemKind::CardBack => "Rückseite",
        crate::cardbacks::ItemKind::Background => "Hintergrund",
        crate::cardbacks::ItemKind::Emote => "Emote",
    }
}

fn unlock_text(u: &crate::cardbacks::Unlock) -> String {
    use crate::cardbacks::{Metric, Unlock};
    match u {
        Unlock::Default => "Standard".into(),
        Unlock::Shop { price } => format!("Shop {price} Dunkle Materie"),
        Unlock::Manual => "von Hand".into(),
        Unlock::Milestone { metric, mode, pvp_only, count } => {
            let what = match metric {
                Metric::Games => format!("{count} Spiele"),
                Metric::Wins => format!("{count} Siege"),
                Metric::WinStreak => format!("Serie von {count} Siegen"),
                Metric::TopRank => "Platz 1".into(),
            };
            let mode = mode.as_deref().map(|m| format!(" in {m}")).unwrap_or_default();
            format!("Meilenstein: {what}{mode}{}", if *pvp_only { " (nur PvP)" } else { "" })
        }
    }
}

async fn cardbacks_upsert(
    State(app): State<Arc<App>>,
    headers: HeaderMap,
    Path(id): Path<String>,
    Json(def): Json<crate::cardbacks::CardBackDef>,
) -> Response {
    let me = match guard(&app, &headers, Need::Right("cardbacks")) {
        Ok(p) => p,
        Err(r) => return r,
    };
    if def.id != id {
        return error(StatusCode::BAD_REQUEST, "ID passt nicht zur Adresse");
    }
    let old = app.hub.cardbacks.catalog().into_iter().find(|d| d.id == id);
    if let Err(e) = app.hub.cardbacks.upsert(&def) {
        return cardback_error(e);
    }
    let line = match &old {
        None => format!("{} neu: {} ({id}) – {}", kind_text(def.kind), def.name, unlock_text(&def.unlock)),
        Some(o) => {
            let mut parts = Vec::new();
            if o.name != def.name {
                parts.push(format!("Name {} → {}", o.name, def.name));
            }
            if o.image != def.image {
                parts.push(format!("Bild {} → {}", o.image, def.image));
            }
            if o.unlock != def.unlock {
                parts.push(format!("{} → {}", unlock_text(&o.unlock), unlock_text(&def.unlock)));
            }
            if o.active != def.active {
                parts.push(if def.active { "eingeblendet".into() } else { "ausgeblendet".into() });
            }
            if o.order != def.order {
                parts.push(format!("Reihenfolge {} → {}", o.order, def.order));
            }
            if o.kind != def.kind {
                parts.push(format!("{} → {}", kind_text(o.kind), kind_text(def.kind)));
            }
            if o.dim != def.dim && def.kind == crate::cardbacks::ItemKind::Background {
                parts.push(format!("Abdunkeln {} % → {} %", o.dim, def.dim));
            }
            if parts.is_empty() {
                return Json(json!({ "ok": true })).into_response();
            }
            format!("{} {id}: {}", kind_text(def.kind), parts.join(", "))
        }
    };
    app.hub.changelog.record(&me.username, "cardbacks", vec![line], json!({ "id": id }));
    // geänderte Meilensteine gelten sofort für alle, die gerade nicht spielen
    let hub = app.hub.clone();
    let unlocked = tokio::task::spawn_blocking(move || hub.reevaluate_milestones()).await.unwrap_or(0);
    Json(json!({ "ok": true, "unlocked": unlocked })).into_response()
}

async fn cardbacks_delete(State(app): State<Arc<App>>, headers: HeaderMap, Path(id): Path<String>) -> Response {
    let me = match guard(&app, &headers, Need::Right("cardbacks")) {
        Ok(p) => p,
        Err(r) => return r,
    };
    match app.hub.cardbacks.delete(&id) {
        Ok(true) => {
            app.hub.changelog.record(&me.username, "cardbacks", vec![format!("Artikel gelöscht: {id}")], json!({ "id": id }));
            Json(json!({ "ok": true })).into_response()
        }
        Ok(false) => error(StatusCode::NOT_FOUND, "Diesen Artikel gibt es nicht"),
        Err(e) => cardback_error(e),
    }
}

async fn cardbacks_player(State(app): State<Arc<App>>, headers: HeaderMap, Path(user_id): Path<i64>) -> Response {
    if let Err(r) = guard(&app, &headers, Need::Right("cardbacks")) {
        return r;
    }
    let cb = &app.hub.cardbacks;
    let mut owned: Vec<String> = cb.owned(user_id).into_iter().collect();
    owned.sort();
    let body = json!({
        "user_id": user_id,
        "name": app.hub.integrity.name_of(user_id),
        "coins": cb.coins(user_id),
        "owned": owned,
        "selected": cb.selected(user_id).map(|d| d.id),
        "background": cb.background(user_id).map(|d| d.id),
        "deck_backs": cb.deck_backs(user_id),
        "stats": cb.stats(user_id),
        "ledger": cb.ledger(user_id, 30).unwrap_or_default(),
        "flagged": app.hub.integrity.is_flagged(user_id),
        "boosters": {
            "packs": app.hub.boosters.inventory(user_id),
            "pulled": app.hub.boosters.pulls(user_id).values().sum::<u32>(),
            "distinct": app.hub.boosters.pulls(user_id).len(),
        },
    });
    ([(header::CACHE_CONTROL, "no-store")], Json(body)).into_response()
}

#[derive(Deserialize)]
struct BackReq {
    id: String,
}

fn booster_error(e: crate::boosters::BoosterError) -> Response {
    match e {
        crate::boosters::BoosterError::Db(err) => {
            tracing::error!("Booster-DB: {err}");
            error(StatusCode::INTERNAL_SERVER_ERROR, "Datenbankfehler")
        }
        crate::boosters::BoosterError::Unknown => error(StatusCode::NOT_FOUND, e.to_string()),
        e => error(StatusCode::BAD_REQUEST, e.to_string()),
    }
}

/// Booster-Packs, Seltenheiten (Reihenfolge = Rang) und Kartensets zum Auswählen
async fn boosters_overview(State(app): State<Arc<App>>, headers: HeaderMap) -> Response {
    if let Err(r) = guard(&app, &headers, Need::Right("cardbacks")) {
        return r;
    }
    let sets: std::collections::BTreeSet<String> =
        app.hub.card_repo.get().map(|r| r.all().into_iter().filter_map(|c| c.set).collect()).unwrap_or_default();
    let body = json!({
        "packs": app.hub.boosters.packs(),
        "rarities": crate::boosters::RARITIES,
        "upgrade": app.hub.boosters.upgrade_rules(),
        "odds": app.hub.boosters.odds(),
        "chain": crate::boosters::UPGRADE_CHAIN,
        "sets": sets,
        "enabled": app.hub.boosters_on(),
        "repo": app.hub.card_repo.get().is_some(),
    });
    ([(header::CACHE_CONTROL, "no-store")], Json(body)).into_response()
}

async fn boosters_upsert(
    State(app): State<Arc<App>>,
    headers: HeaderMap,
    Path(id): Path<String>,
    Json(def): Json<crate::boosters::PackDef>,
) -> Response {
    let me = match guard(&app, &headers, Need::Right("cardbacks")) {
        Ok(p) => p,
        Err(r) => return r,
    };
    if def.id != id {
        return error(StatusCode::BAD_REQUEST, "ID passt nicht zur Adresse");
    }
    let new = app.hub.boosters.pack(&id).is_none();
    if let Err(e) = app.hub.boosters.upsert(&def) {
        return booster_error(e);
    }
    let line = format!("Booster {} {}: {} ({id}), {} Dunkle Materie", if new { "neu" } else { "geändert" }, def.name, def.cards, def.price);
    app.hub.changelog.record(&me.username, "cardbacks", vec![line], json!({ "booster": def }));
    Json(json!({ "packs": app.hub.boosters.packs() })).into_response()
}

async fn boosters_delete(State(app): State<Arc<App>>, headers: HeaderMap, Path(id): Path<String>) -> Response {
    let me = match guard(&app, &headers, Need::Right("cardbacks")) {
        Ok(p) => p,
        Err(r) => return r,
    };
    match app.hub.boosters.delete(&id) {
        Ok(true) => {
            app.hub.changelog.record(&me.username, "cardbacks", vec![format!("Booster gelöscht: {id}")], json!({ "booster": id }));
            Json(json!({ "packs": app.hub.boosters.packs() })).into_response()
        }
        Ok(false) => error(StatusCode::NOT_FOUND, "Dieses Pack gibt es nicht"),
        Err(e) => booster_error(e),
    }
}

/// Kopien je Aufwertungsschritt
async fn boosters_upgrade_rules(
    State(app): State<Arc<App>>,
    headers: HeaderMap,
    Json(rules): Json<crate::boosters::UpgradeRules>,
) -> Response {
    let me = match guard(&app, &headers, Need::Right("cardbacks")) {
        Ok(p) => p,
        Err(r) => return r,
    };
    if let Err(e) = app.hub.boosters.set_upgrade_rules(&rules) {
        return booster_error(e);
    }
    let line = format!("Aufwertung: {}", rules.costs.iter().map(|(from, n)| format!("{from} {n}")).collect::<Vec<_>>().join(", "));
    app.hub.changelog.record(&me.username, "cardbacks", vec![line], json!({ "upgrade": rules }));
    Json(json!({ "upgrade": rules })).into_response()
}

/// Gemeinsame Chancen je Seltenheit (alle Packs ohne eigene)
async fn boosters_odds(State(app): State<Arc<App>>, headers: HeaderMap, Json(odds): Json<crate::boosters::Odds>) -> Response {
    let me = match guard(&app, &headers, Need::Right("cardbacks")) {
        Ok(p) => p,
        Err(r) => return r,
    };
    if let Err(e) = app.hub.boosters.set_odds(&odds) {
        return booster_error(e);
    }
    let line = format!("Booster-Chancen: {}", odds.weights.iter().map(|(r, w)| format!("{r} {w}")).collect::<Vec<_>>().join(", "));
    app.hub.changelog.record(&me.username, "cardbacks", vec![line], json!({ "odds": odds }));
    Json(json!({ "odds": odds })).into_response()
}

#[derive(Deserialize)]
struct GrantPacksReq {
    pack_id: String,
    count: u32,
}

/// Ungeöffnete Packs von Hand vergeben (z.B. für Playtester)
async fn boosters_grant(
    State(app): State<Arc<App>>,
    headers: HeaderMap,
    Path(user_id): Path<i64>,
    Json(r): Json<GrantPacksReq>,
) -> Response {
    let me = match guard(&app, &headers, Need::Right("cardbacks")) {
        Ok(p) => p,
        Err(r) => return r,
    };
    if !(1..=crate::boosters::MAX_AT_ONCE).contains(&r.count) {
        return error(StatusCode::BAD_REQUEST, "1–100 Packs auf einmal");
    }
    match app.hub.boosters.add(user_id, &r.pack_id, r.count) {
        Ok(now) => {
            app.hub.changelog.record(
                &me.username,
                "cardbacks",
                vec![format!("{} × Booster {} an {user_id} vergeben", r.count, r.pack_id)],
                json!({ "user_id": user_id }),
            );
            Json(json!({ "ok": true, "owned": now })).into_response()
        }
        Err(e) => booster_error(e),
    }
}

async fn cardbacks_grant(State(app): State<Arc<App>>, headers: HeaderMap, Path(user_id): Path<i64>, Json(r): Json<BackReq>) -> Response {
    let me = match guard(&app, &headers, Need::Right("cardbacks")) {
        Ok(p) => p,
        Err(r) => return r,
    };
    match app.hub.cardbacks.grant(user_id, &r.id, &format!("admin:{}", me.username)) {
        Ok(new) => {
            if new {
                app.hub.changelog.record(
                    &me.username,
                    "cardbacks",
                    vec![format!("Artikel {} an {user_id} vergeben", r.id)],
                    json!({ "user_id": user_id }),
                );
            }
            Json(json!({ "ok": true, "new": new })).into_response()
        }
        Err(e) => cardback_error(e),
    }
}

async fn cardbacks_revoke(State(app): State<Arc<App>>, headers: HeaderMap, Path(user_id): Path<i64>, Json(r): Json<BackReq>) -> Response {
    let me = match guard(&app, &headers, Need::Right("cardbacks")) {
        Ok(p) => p,
        Err(r) => return r,
    };
    match app.hub.cardbacks.revoke(user_id, &r.id) {
        Ok(true) => {
            app.hub.changelog.record(
                &me.username,
                "cardbacks",
                vec![format!("Artikel {} von {user_id} entfernt", r.id)],
                json!({ "user_id": user_id }),
            );
            Json(json!({ "ok": true })).into_response()
        }
        Ok(false) => error(StatusCode::NOT_FOUND, "Diesen Artikel hat der Spieler nicht (oder er ist Standard)"),
        Err(e) => error(StatusCode::INTERNAL_SERVER_ERROR, format!("nicht gespeichert: {e}")),
    }
}

#[derive(Deserialize)]
struct CoinsReq {
    delta: i64,
    #[serde(default)]
    reason: String,
}

async fn cardbacks_coins(State(app): State<Arc<App>>, headers: HeaderMap, Path(user_id): Path<i64>, Json(r): Json<CoinsReq>) -> Response {
    let me = match guard(&app, &headers, Need::Right("cardbacks")) {
        Ok(p) => p,
        Err(r) => return r,
    };
    if r.delta == 0 || r.delta.abs() > 1_000_000 {
        return error(StatusCode::BAD_REQUEST, "Betrag: ±1 bis ±1000000");
    }
    let reason = r.reason.trim();
    if reason.is_empty() || reason.chars().count() > 200 {
        return error(StatusCode::BAD_REQUEST, "Bitte einen Grund angeben (max. 200 Zeichen)");
    }
    match app.hub.cardbacks.add_coins(user_id, r.delta, &format!("admin:{}: {reason}", me.username)) {
        Ok(coins) => {
            app.hub.changelog.record(
                &me.username,
                "cardbacks",
                vec![format!("Dunkle Materie {user_id}: {:+} ({reason}) → {coins}", r.delta)],
                json!({ "user_id": user_id }),
            );
            app.hub.send_to(user_id, crate::net::protocol::ServerMsg::Rewards { earned: 0, coins, unlocked: Vec::new() });
            Json(json!({ "ok": true, "coins": coins })).into_response()
        }
        Err(e) => error(StatusCode::INTERNAL_SERVER_ERROR, format!("nicht gespeichert: {e}")),
    }
}

// ==================== Änderungsprotokoll & Patchnotes ====================

async fn changelog(State(app): State<Arc<App>>, headers: HeaderMap) -> Response {
    let _me = match guard(&app, &headers, Need::Login) {
        Ok(p) => p,
        Err(r) => return r,
    };
    let body = json!({ "entries": app.hub.changelog.list(500), "persistent": app.hub.changelog.persistent() });
    ([(header::CACHE_CONTROL, "no-store")], Json(body)).into_response()
}

async fn patchnotes(State(app): State<Arc<App>>, headers: HeaderMap) -> Response {
    let _me = match guard(&app, &headers, Need::Login) {
        Ok(p) => p,
        Err(r) => return r,
    };
    ([(header::CACHE_CONTROL, "no-store")], Json(app.hub.patchnotes.get())).into_response()
}

/// Body: die vollständige Liste der veröffentlichten Patchnotes
async fn save_patchnotes(State(app): State<Arc<App>>, headers: HeaderMap, Json(list): Json<Value>) -> Response {
    let me = match guard(&app, &headers, Need::Right("patchnotes")) {
        Ok(p) => p,
        Err(r) => return r,
    };
    let before = app.hub.patchnotes.get();
    if let Err(e) = app.hub.patchnotes.set(list.clone()) {
        return error(StatusCode::BAD_REQUEST, e);
    }
    let titles = |v: &Value| -> Vec<String> {
        v.as_array()
            .into_iter()
            .flatten()
            .map(|n| format!("{} ({})", n["title"].as_str().unwrap_or(""), n["date"].as_str().unwrap_or("")))
            .collect()
    };
    let (old, new) = (titles(&before), titles(&list));
    let mut lines: Vec<String> = new.iter().filter(|t| !old.contains(t)).map(|t| format!("Patchnotes veröffentlicht: {t}")).collect();
    lines.extend(old.iter().filter(|t| !new.contains(t)).map(|t| format!("Patchnotes entfernt: {t}")));
    if lines.is_empty() && before != list {
        lines.push("Patchnotes bearbeitet".into());
    }
    app.hub.changelog.record(&me.username, "patchnotes", lines, json!({}));
    ([(header::CACHE_CONTROL, "no-store")], Json(app.hub.patchnotes.get())).into_response()
}

/// Beschreibung der Felder für das Formular. `path` = Pfad im Format von settings.toml.
fn schema() -> Value {
    let when = json!([["attack", "beim Angriff"], ["defend", "beim Kontern"], ["both", "Angriff und Kontern"]]);
    let condition = json!([["always", "immer"], ["behind", "nur wer hinten liegt"], ["not_leading", "nur wer nicht führt"]]);
    let int = |path: &str, label: &str, min: u32, max: u32| json!({ "path": path, "label": label, "type": "int", "min": min, "max": max });
    let bool_ = |path: &str, label: &str| json!({ "path": path, "label": label, "type": "bool" });
    let choice = |path: &str, label: &str, options: &Value| json!({ "path": path, "label": label, "type": "enum", "options": options });
    let text =
        |path: &str, label: &str, placeholder: &str| json!({ "path": path, "label": label, "type": "text", "placeholder": placeholder });
    let c = "modes.chaos";
    let groups = json!([
        { "title": "Allgemein", "fields": [
            bool_("bots.enabled", "KI-Gegner"),
            bool_("bots.cheat", "KI schummelt (Testmodus: sieht Hand und nächste Deckkarten des Gegners)"),
        ]},
        { "title": "Funktionen", "hint": "für alle Spieler; wirkt sofort", "fields": [
            bool_("features.leaderboard", "Bestenliste in der Lobby"),
            bool_("features.patchnotes", "Patchnotes in der Lobby"),
            bool_("features.stat_overlay", "Werte-Overlay auf Karten (Test)"),
            bool_("features.screen_transitions", "Übergänge Lobby ↔ Spiel (Warp)"),
            bool_("features.end_effects", "Effekte am Spielende"),
            bool_("features.touch_preview", "Handy: Kartenvorschau beim Halten"),
            bool_("features.signups", "Registrierung neuer Konten (Name + Passwort)"),
            bool_("features.logins", "Anmeldung (Name + Passwort und pr0data; wer schon angemeldet ist, bleibt es)"),
            bool_("features.boosters", "Booster-Packs im Shop (aus = für Spieler unsichtbar, gezogene Karten nicht in der Sammlung)"),
        ]},
        { "title": "Kartensets", "hint": "aus = Karten können nicht ins Deck; Decks mit solchen Karten können nicht spielen (Hinweis in der Lobby). Die KI lässt sie weg.", "fields": [
            bool_("sets.classic", "Classic"),
            bool_("sets.allstars", "Allstars"),
            bool_("sets.u1l", "Uni1 Legends"),
            bool_("sets.u6heroes", "Heroes of Uni 6"),
            bool_("sets.unbreakable_bonds", "Unbreakable Bonds"),
        ]},
        { "title": "Übergänge & Animationen", "hint": "Warp zwischen Lobby, Spiel und Turnierkarte (Funktion „Übergänge Lobby ↔ Spiel“ muss an sein). Sounds: Assets → Soundeffekte „Warp rein“/„Warp raus“. Kampf: dezent = Karte kommt dazu, der höhere Wert pulsiert; Duell = zusätzlich Zusammenstoß, die unterlegene Karte zerbricht. Kampf-Sound: Assets → Soundeffekte „Runde aufgelöst“; entscheidet der Kampf das Spiel, spielt stattdessen Sieg/Niederlage. Spieler können Effekte in ihren Einstellungen abschalten. Gilt sofort.", "fields": [
            int("ui.warp_ms", "Dauer des Warps (ms)", 300, 5000),
            int("ui.tournament_map_seconds", "Turnierkarte vor einem Match (Sekunden)", 1, 30),
            choice("ui.battle_animation", "Kampf-Animation", &json!([["clash", "Duell auf dem Tisch"], ["subtle", "dezent"], ["off", "aus"]])),
            int("ui.battle_sound_at", "Kampf-Sound startet bei … % der Animation (100 = am Ende)", 0, 100),
        ]},
        { "title": "Rundentimer", "hint": "Zeit pro Zug. Verpasst → die KI spielt den Zug, danach gilt die kürzere Zeit, bis der Spieler wieder selbst handelt. Gilt für neue Spiele.", "fields": [
            bool_("turn_timer.enabled", "aktiv"),
            int("turn_timer.seconds", "Sekunden pro Zug", 1, 3600),
            int("turn_timer.missed_seconds", "nach verpasstem Zug", 1, 3600),
        ]},
        { "title": "Decks", "hint": "Anzahl Karten pro Deck, 0 = keine Grenze. „genau“ hat Vorrang vor min./max. Gilt beim Speichern und beim Anmelden zum Spiel.", "fields": [
            int("decks.min_cards", "mindestens", 0, crate::settings::MAX_DECK_CARDS),
            int("decks.max_cards", "höchstens", 0, crate::settings::MAX_DECK_CARDS),
            int("decks.exact_cards", "genau", 0, crate::settings::MAX_DECK_CARDS),
        ]},
        { "title": "Draft-Bewertung", "hint": "Bewertung 0–100 je Karte: je Eigenschaft der Anteil der Karten, die sie schlägt. Angriff = Mittel der besten Eigenschaften, Verteidigung = Mittel aller. Ansicht und eigene Werte: Reiter „Draft“.", "fields": [
            int("draft.tiers", "Stufen", 1, 10),
            int("draft.attack_weight", "Anteil Angriff in %", 0, 100),
            int("draft.attack_stats", "beste Eigenschaften für den Angriff", 1, 6),
        ]},
        { "title": "Draft-Runde", "hint": "Pro Runde sehen alle dasselbe Angebot aus einer Stufe und wählen geheim. Stufen-Muster leer = automatisch (schwächste Stufe so selten wie die stärkste, z.B. 1,2,2,2,1); sonst Runden je Stufe, Summe = Deckgröße. Gilt für neue Drafts.", "fields": [
            int("draft.deck_size", "Karten pro Deck (= Runden)", 1, 40),
            int("draft.offer_size", "Karten pro Angebot", 1, 6),
            int("draft.pick_seconds", "Sekunden pro Wahl", 5, 300),
            text("draft.tier_pattern", "Stufen-Muster (Runden je Stufe)", "automatisch"),
            bool_("draft.allow_repeats", "Karte darf mehrmals angeboten werden"),
            bool_("draft.show_opponent_picks", "Wahl der Gegner sichtbar"),
            bool_("draft.bans", "Sperrphase: jeder sperrt geheim eine Booster-Serie (nie „Gemischt“), auch im Turnier"),
            int("draft.ban_seconds", "Sekunden zum Sperren", 5, 120),
            bool_("draft.rarities", "Karten in zufälliger Seltenheit (Chancen wie bei den Booster-Packs, nur Optik)"),
        ]},
        { "title": "Turniere", "hint": "Lobby → „Turnier eröffnen“. Start nur mit 2, 4, 8 oder 16 Spielern (bis zur Höchstzahl). Topf = Grundbetrag + Betrag pro Spieler; Anteile in % für Sieger, Finalist und Halbfinalisten (teilen sich ihren Anteil). Fehlen Plätze, werden die Anteile hochgerechnet.", "fields": [
            bool_("tournament.enabled", "Turniere möglich"),
            choice("tournament.rules", "Regeln", &json!([
                ["draft", "Draft-Regeln (Classic mit den Werten aus „Draft-Spiel“)"],
                ["classic", "Classic"],
                ["chaos", "Adventure"],
                ["supertrumpf", "Supertrumpf"],
            ])),
            choice("tournament.decks", "Decks", &json!([["draft", "Draft-Runde"], ["own", "eigene Decks der Spieler"]])),
            int("tournament.max_players", "höchstens Spieler (2, 4, 8, 16)", 2, 16),
            bool_("tournament.draft_once", "Draft einmal für alle (sonst vor jedem Match; nur bei Decks „Draft-Runde“)"),
            int("tournament.best_of_two", "Best of bei 2 Spielern", 1, 9),
            int("tournament.best_of_rounds", "Best of in den KO-Runden", 1, 9),
            int("tournament.best_of_final", "Best of im Finale", 1, 9),
            int("tournament.lobby_minutes", "offene Lobby verfällt nach (Minuten)", 1, 1440),
            bool_("tournament.allow_bots", "Eröffner darf KI-Plätze hinzufügen (KI zählt nicht für den Topf)"),
            int("tournament.bot_match_seconds", "KI gegen KI: Ergebnis nach (Sekunden)", 0, 120),
            int("tournament.pot_base", "Topf: Grundbetrag", 0, 100000),
            int("tournament.pot_per_player", "Topf: pro Spieler", 0, 100000),
            int("tournament.share_first", "Anteil Sieger (%)", 0, 100),
            int("tournament.share_second", "Anteil Finalist (%)", 0, 100),
            int("tournament.share_semis", "Anteil Halbfinalisten (%)", 0, 100),
        ]},
        { "title": "Draft-Spiel", "hint": "Classic-Regeln mit dem Draft-Deck. Unentschieden → Tiebreaker: beide wählen geheim eine Karte, die Eigenschaft wird ausgelost. „Best of“ gilt für 1 gegen 1 aus der Lobby.", "fields": [
            bool_("modes.draft.enabled", "aktiv"),
            int("modes.draft.max_score", "Punkte zum Sieg (Teilspiel)", 1, 50),
            int("modes.draft.hand_size", "Handkarten", 1, 10),
            int("modes.draft.second_player_extra_cards", "2. Spieler: Handkarten mehr", 0, 5),
            int("modes.draft.best_of", "Best of (ungerade)", 1, 9),
        ]},
        { "title": "Classic", "hint": "„2. Spieler“ = wer nicht anfängt (Ausgleich für den Startvorteil)", "fields": [
            bool_("modes.classic.enabled", "aktiv"),
            int("modes.classic.max_score", "Punkte zum Sieg", 1, 50),
            int("modes.classic.hand_size", "Handkarten", 1, 10),
            int("modes.classic.second_player_extra_cards", "2. Spieler: Handkarten mehr", 0, 5),
        ]},
        { "title": "Supertrumpf", "fields": [
            bool_("modes.supertrumpf.enabled", "aktiv"),
            int("modes.supertrumpf.max_rounds", "Rundenlimit", 1, 500),
        ]},
        { "title": "Adventure", "hint": "gilt für neue Spiele. „2. Spieler“ = wer nicht anfängt (Ausgleich für den Startvorteil)", "fields": [
            bool_(&format!("{c}.enabled"), "aktiv"),
            int(&format!("{c}.max_score"), "Punkte zum Sieg", 1, 50),
            int(&format!("{c}.hand_size"), "Handkarten", 1, 10),
            int(&format!("{c}.start_energy"), "Start-Energie", 0, 20),
            int(&format!("{c}.max_energy"), "Max. Energie", 1, 20),
            int(&format!("{c}.energy_per_point_conceded"), "Energie pro kassiertem Punkt", 0, 10),
            int(&format!("{c}.second_player_extra_cards"), "2. Spieler: Handkarten mehr", 0, 5),
            int(&format!("{c}.second_player_energy"), "2. Spieler: Start-Energie mehr", 0, 20),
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
    ]);
    sections(groups)
}

/// Gruppe → Reiter, in dieser Reihenfolge. Jeder Gruppentitel aus `schema()` muss hier stehen (Test).
const SECTION_ORDER: &[(&str, &str)] = &[
    ("Allgemein", "general"),
    ("Funktionen", "general"),
    ("Übergänge & Animationen", "general"),
    ("Rundentimer", "general"),
    ("Decks", "general"),
    ("Kartensets", "general"),
    ("Classic", "modes"),
    ("Supertrumpf", "modes"),
    ("Adventure", "modes"),
    ("Draft-Spiel", "modes"),
    ("Draft-Runde", "modes"),
    ("Draft-Bewertung", "modes"),
    ("Turniere", "tournaments"),
];

/// Gruppen den Bereichen des Formulars zuordnen (Reiter im Dev-Panel) und danach sortieren:
/// Allgemein, Spielmodi, Turniere. Der Turnier-Bereich hängt nicht an einem Spielmodus.
fn sections(groups: Value) -> Value {
    const ORDER: &[(&str, &str)] = SECTION_ORDER;
    let mut list: Vec<Value> = groups.as_array().cloned().unwrap_or_default();
    let rank = |g: &Value| ORDER.iter().position(|(t, _)| g["title"] == *t).unwrap_or(ORDER.len());
    list.sort_by_key(rank);
    for g in &mut list {
        let section = ORDER.iter().find(|(t, _)| g["title"] == *t).map_or("general", |(_, s)| s);
        g["section"] = section.into();
    }
    Value::Array(list)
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
    fn every_settings_group_has_a_place() {
        for g in schema().as_array().unwrap() {
            let title = g["title"].as_str().unwrap();
            assert!(SECTION_ORDER.iter().any(|(t, _)| *t == title), "Gruppe „{title}“ fehlt in SECTION_ORDER");
        }
    }
}
