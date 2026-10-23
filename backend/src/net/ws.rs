//! WebSocket-Verbindung: Anmeldung, dann Nachrichten an den Hub weiterreichen.
//! Diese Schicht enthält keine Spiellogik.

use crate::user_error::UserError;
use std::sync::Arc;
use std::time::Duration;

use axum::extract::ws::{Message, WebSocket, WebSocketUpgrade};
use axum::extract::{ConnectInfo, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use futures::{SinkExt, StreamExt};
use tokio::sync::{Notify, mpsc};
use tokio::time::Instant;

use super::protocol::{ClientMsg, ServerMsg, UserInfo};
use crate::game::Outbox;
use crate::{App, decks};

const AUTH_TIMEOUT: Duration = Duration::from_secs(10);
/// So lange darf das Wählen des Anzeigenamens dauern
const NICK_TIMEOUT: Duration = Duration::from_secs(30 * 60);
/// Versuche je Verbindung
const MAX_NICK_ATTEMPTS: u32 = 50;
const MAX_MESSAGE_BYTES: usize = 16 * 1024;
/// Mindestabstand zwischen zwei Profilbildern
const AVATAR_COOLDOWN: Duration = Duration::from_secs(2);
/// Nach der letzten Nachricht so lange auf das Close des Clients warten
const FAREWELL_WAIT: Duration = Duration::from_secs(2);
/// Größte Nachricht überhaupt: nur `set_avatar` (Bild als Base64) darf größer als `MAX_MESSAGE_BYTES` sein
const MAX_FRAME_BYTES: usize = crate::avatars::MAX_UPLOAD * 4 / 3 + 1024;
const HISTORY_LIMIT: usize = 50;
const LEADERBOARD_LIMIT: usize = 50;
/// Sendepuffer pro Verbindung (Nachrichten). Voll → Verbindung wird getrennt.
const OUTBOX_CAP: usize = 256;
/// Ratenbegrenzung: Nachrichten pro Sekunde im Mittel, kurzzeitig bis BURST
const RATE_PER_SEC: f64 = 10.0;
const RATE_BURST: f64 = 30.0;
/// Wer so viele Nachrichten in Folge über dem Limit schickt, wird getrennt
const RATE_KICK_AFTER: u32 = 100;

/// Einfacher Token-Bucket pro Verbindung.
struct RateLimit {
    tokens: f64,
    last: Instant,
    rejected_in_row: u32,
    last_expensive: Option<Instant>,
    cooldown: Duration,
}

impl RateLimit {
    fn new(cooldown: Duration) -> Self {
        Self { tokens: RATE_BURST, last: Instant::now(), rejected_in_row: 0, last_expensive: None, cooldown }
    }

    /// `true` = Nachricht darf verarbeitet werden
    fn allow(&mut self) -> bool {
        let now = Instant::now();
        self.tokens = (self.tokens + now.duration_since(self.last).as_secs_f64() * RATE_PER_SEC).min(RATE_BURST);
        self.last = now;
        if self.tokens >= 1.0 {
            self.tokens -= 1.0;
            self.rejected_in_row = 0;
            true
        } else {
            self.rejected_in_row += 1;
            false
        }
    }

    /// Teure Anfrage: so lange noch warten, bis sie dran ist (die Drossel zählt ab ihrem Start)
    fn expensive_wait(&mut self) -> Duration {
        let now = Instant::now();
        let start = self.last_expensive.map_or(now, |t| (t + self.cooldown).max(now));
        self.last_expensive = Some(start);
        start - now
    }

    fn allow_expensive(&mut self) -> bool {
        let now = Instant::now();
        if self.last_expensive.is_some_and(|t| now.duration_since(t) < self.cooldown) {
            return false;
        }
        self.last_expensive = Some(now);
        true
    }
}

/// Darf größer als `MAX_MESSAGE_BYTES` sein: Profilbild, Meldung mit Screenshots (beide eigens gedrosselt)
fn may_be_large(msg: &ClientMsg) -> bool {
    match msg {
        ClientMsg::SetAvatar { .. } => true,
        ClientMsg::Report { images, .. } => !images.is_empty(),
        _ => false,
    }
}

/// Nachrichten, die pr0data-Aufrufe auslösen (gemeinsame Drossel – zu schnell hintereinander wird kurz gewartet).
/// `QueueJoin` und `CheckDeck` haben je eine eigene – sonst blockiert z.B. das Speichern
/// eines Decks das direkt folgende Anmelden zum Spiel („Bitte kurz warten“).
fn is_expensive(msg: &ClientMsg) -> bool {
    matches!(
        msg,
        ClientMsg::RefreshDecks
            | ClientMsg::GetHistory
            | ClientMsg::GetLeaderboard
            | ClientMsg::GetCollection
            | ClientMsg::GetDeck { .. }
            | ClientMsg::SaveDeck { .. }
            | ClientMsg::DeleteDeck { .. }
    )
}

/// Client-IP: hinter unserem Proxy (private Adresse) aus `X-Forwarded-For` (letzter Eintrag –
/// den setzt nginx), sonst die Gegenstelle selbst. Lokal (Loopback/privat ohne Proxy-Header, z.B.
/// Entwicklung mit Vite) gibt es keine brauchbare IP – sonst hätten alle Spieler „dieselbe IP“.
pub(crate) fn client_ip(headers: &HeaderMap, peer: Option<std::net::SocketAddr>) -> Option<String> {
    let peer = peer.map(|p| p.ip());
    let behind_proxy = peer.is_none_or(|ip| match ip {
        std::net::IpAddr::V4(v4) => v4.is_private() || v4.is_loopback(),
        std::net::IpAddr::V6(v6) => v6.is_loopback() || (v6.segments()[0] & 0xfe00) == 0xfc00,
    });
    let forwarded = headers
        .get("x-forwarded-for")
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.rsplit(',').next())
        .map(|s| s.trim().to_string())
        .filter(|s| s.parse::<std::net::IpAddr>().is_ok());
    if behind_proxy { forwarded } else { peer.map(|p| p.to_string()) }
}

pub async fn handler(
    ws: WebSocketUpgrade,
    headers: HeaderMap,
    peer: Option<ConnectInfo<std::net::SocketAddr>>,
    State(app): State<Arc<App>>,
) -> Response {
    let ip = client_ip(&headers, peer.map(|ConnectInfo(p)| p));
    if let Some(allowed) = &app.hub.cfg.allowed_origin {
        let origin = headers.get("origin").and_then(|v| v.to_str().ok());
        if origin != Some(allowed.as_str()) {
            tracing::warn!("WebSocket von fremder Origin abgelehnt: {origin:?}");
            return StatusCode::FORBIDDEN.into_response();
        }
    }
    ws.max_message_size(MAX_FRAME_BYTES).on_upgrade(move |socket| run(socket, app, ip))
}

async fn send(sink: &mut futures::stream::SplitSink<WebSocket, Message>, msg: &ServerMsg) -> bool {
    match serde_json::to_string(msg) {
        Ok(text) => sink.send(Message::Text(text)).await.is_ok(),
        Err(e) => {
            tracing::error!("Nachricht nicht serialisierbar: {e}");
            true
        }
    }
}

fn invalid_message() -> UserError {
    UserError::new("invalid_message", "Ungültige Nachricht")
}

fn hash_error(e: crate::hashing::HashError) -> UserError {
    match e {
        crate::hashing::HashError::Busy => UserError::new("too_busy", crate::hashing::busy_message()),
        crate::hashing::HashError::Failed => UserError::new("account_failed", "Das hat nicht geklappt – bitte später erneut versuchen"),
    }
}

/// Eigenes Konto: anmelden oder anlegen (Argon2 → nicht auf dem Async-Thread, begrenzt über `hashing`)
async fn own_login(app: &App, name: String, password: String, register: bool, ip: Option<String>) -> Result<(UserInfo, String), UserError> {
    if app.hub.cfg.cards_dir.is_none() {
        return Err(UserError::new("own_accounts_off", "Eigene Konten sind auf diesem Server aus"));
    }
    let hub = app.hub.clone();
    let result = crate::hashing::run(move || {
        if register {
            hub.player_accounts.register(&name, &password, ip.as_deref())
        } else {
            hub.player_accounts.login(&name, &password, ip.as_deref())
        }
    })
    .await
    .map_err(hash_error)?;
    let acc = result.map_err(|e| {
        if let crate::player_accounts::PlayerAccountError::Db(err) = &e {
            tracing::error!("Konten-DB: {err}");
        }
        UserError::new(e.code(), e.to_string())
    })?;
    if register {
        tracing::info!("Neues Konto: {} ({})", acc.name, acc.id);
    }
    let user = UserInfo { id: acc.id, name: acc.name, avatar: String::new() };
    let session = app.sessions.issue_versioned(&user, app.hub.cfg.session_ttl, acc.version);
    Ok((user, session))
}

/// Eigenes Konto ohne Anzeigenamen: vor der Lobby einen wählen lassen. `None` = Verbindung weg oder zu lange.
async fn choose_nick(
    app: &App,
    sink: &mut futures::stream::SplitSink<WebSocket, Message>,
    stream: &mut futures::stream::SplitStream<WebSocket>,
    user_id: i64,
    session: &str,
) -> Option<String> {
    if !send(sink, &ServerMsg::NickRequired { session: session.to_string() }).await {
        return None;
    }
    let deadline = tokio::time::sleep(NICK_TIMEOUT);
    tokio::pin!(deadline);
    let mut ping = tokio::time::interval(app.hub.cfg.ping_interval);
    let mut attempts = 0;
    loop {
        tokio::select! {
            incoming = stream.next() => match incoming {
                Some(Ok(Message::Text(text))) if text.len() <= MAX_MESSAGE_BYTES => {
                    let reply = match serde_json::from_str::<ClientMsg>(&text) {
                        Ok(ClientMsg::SetNick { nick }) => {
                            attempts += 1;
                            if attempts > MAX_NICK_ATTEMPTS {
                                return None;
                            }
                            let hub = app.hub.clone();
                            match tokio::task::spawn_blocking(move || hub.set_nick(user_id, &nick)).await {
                                Ok(Ok(nick)) => return Some(nick),
                                // inzwischen anderswo gewählt (zweiter Tab) → mit dem weiter
                                Ok(Err(e)) if e.code == "nick_set" => return app.hub.player_accounts.nick(user_id),
                                Ok(Err(e)) => e,
                                Err(_) => UserError::new("account_failed", "Das hat nicht geklappt – bitte erneut versuchen"),
                            }
                        }
                        _ => UserError::new("nick_required", "Bitte zuerst einen Anzeigenamen wählen"),
                    };
                    if !send(sink, &ServerMsg::error(reply)).await {
                        return None;
                    }
                }
                Some(Ok(Message::Close(_))) | None | Some(Err(_)) => return None,
                Some(Ok(_)) => {}
            },
            _ = ping.tick() => {
                if sink.send(Message::Ping(Vec::new())).await.is_err() {
                    return None;
                }
            }
            _ = &mut deadline => return None,
        }
    }
}

/// Erste Nachricht muss `authenticate`, `login`, `register` oder `resume` sein.
async fn authenticate(app: &App, msg: ClientMsg, ip: Option<String>) -> Result<(UserInfo, String), UserError> {
    // Schalter im Dev-Panel; laufende Sitzungen (`resume`) bleiben
    let logins_off = || UserError::new("logins_off", "Anmelden ist gerade nicht möglich – bitte später nochmal versuchen");
    match &msg {
        ClientMsg::Register { .. } if !app.hub.feature("signups") => {
            return Err(UserError::new("signups_off", "Neue Konten können gerade nicht angelegt werden"));
        }
        ClientMsg::Register { .. } | ClientMsg::Login { .. } | ClientMsg::Authenticate { .. } if !app.hub.feature("logins") => {
            return Err(logins_off());
        }
        _ => {}
    }
    match msg {
        ClientMsg::Authenticate { token, .. } => {
            let claims = app.jwt.validate(&token).map_err(|e| {
                tracing::info!("Login abgelehnt: {e}");
                UserError::new("login_failed", "Anmeldung fehlgeschlagen – bitte über pr0data neu einloggen")
            })?;
            // claims.user.token (API-Token des Users) wird bewusst nicht gespeichert
            let user = UserInfo { id: claims.user.user_id, name: claims.user.username, avatar: claims.user.avatar };
            let session = app.sessions.issue(&user, app.hub.cfg.session_ttl);
            Ok((user, session))
        }
        ClientMsg::Login { name, password, .. } => own_login(app, name, password, false, ip).await,
        ClientMsg::Register { name, password, .. } => own_login(app, name, password, true, ip).await,
        // Gültige Sitzung → neues Token mit verlängerter Laufzeit. Eigene Konten: Passwort seitdem nicht zurückgesetzt
        ClientMsg::Resume { session, .. } => app
            .sessions
            .verify_versioned(&session)
            .filter(|(user, v)| !crate::player_accounts::is_own(user.id) || app.hub.player_accounts.version(user.id) == Some(*v))
            .map(|(user, v)| {
                let renewed = app.sessions.issue_versioned(&user, app.hub.cfg.session_ttl, v);
                (user, renewed)
            })
            .ok_or_else(|| UserError::new("session_expired", "Sitzung abgelaufen – bitte neu anmelden")),
        _ => Err(UserError::new("login_first", "Zuerst anmelden")),
    }
}

async fn run(socket: WebSocket, app: Arc<App>, ip: Option<String>) {
    let (mut sink, mut stream) = socket.split();

    let first = match tokio::time::timeout(AUTH_TIMEOUT, stream.next()).await {
        Ok(Some(Ok(Message::Text(text)))) if text.len() <= MAX_MESSAGE_BYTES => {
            serde_json::from_str::<ClientMsg>(&text).map_err(|_| invalid_message())
        }
        Ok(_) => return,
        Err(_) => Err(UserError::new("login_timeout", "Zeitüberschreitung bei der Anmeldung")),
    };
    let device = match &first {
        Ok(
            ClientMsg::Authenticate { device, .. }
            | ClientMsg::Resume { device, .. }
            | ClientMsg::Login { device, .. }
            | ClientMsg::Register { device, .. },
        ) => device.as_ref().filter(|d| d.len() <= 64).cloned(),
        _ => None,
    };
    let (mut user, session) = match first {
        Ok(msg) => match authenticate(&app, msg, ip.clone()).await {
            Ok(x) => x,
            Err(e) => {
                send(&mut sink, &ServerMsg::error(e)).await;
                let _ = sink.close().await;
                return;
            }
        },
        Err(e) => {
            send(&mut sink, &ServerMsg::error(e)).await;
            return;
        }
    };

    // eigenes Profilbild geht vor (das ursprüngliche bleibt im Sitzungs-Token)
    if let Some(url) = crate::avatars::url_of(&app.hub, user.id) {
        user.avatar = url;
    }

    // Eigene Konten: angezeigt wird der Anzeigename, nie der Anmeldename – fehlt er, zuerst wählen
    if crate::player_accounts::is_own(user.id) {
        user.name = match app.hub.player_accounts.nick(user.id) {
            Some(nick) => nick,
            None => match choose_nick(&app, &mut sink, &mut stream, user.id, &session).await {
                Some(nick) => nick,
                None => {
                    let _ = sink.close().await;
                    return;
                }
            },
        };
    }

    // Hinweise auf Mehrfach-Accounts (nur als Hash gespeichert, siehe integrity.rs)
    if let Err(e) = app.hub.integrity.record(user.id, &user.name, ip.as_deref(), device.as_deref()) {
        tracing::warn!("Verbindungsdaten von {} nicht gespeichert: {e}", user.id);
    }

    let decks = app.hub.user_decks(&user).unwrap_or_default();
    let snapshot = app.hub.settings.get();

    // Session + Lobby kommen in den Kanal, BEVOR der Hub die Verbindung kennt –
    // so erreicht ein laufendes Spiel den Client garantiert erst danach.
    let (tx, mut rx) = mpsc::channel(OUTBOX_CAP);
    let overflow = Arc::new(Notify::new());
    let _ = tx.try_send(ServerMsg::Session {
        session,
        user: user.clone(),
        decks,
        modes: snapshot.modes(),
        bots_enabled: snapshot.bots_enabled,
        deck_rules: snapshot.deck_rules,
        prefs: app.hub.prefs.get(user.id),
        ui_prefs: app.hub.prefs.ui(user.id),
        coins: app.hub.cardbacks.coins(user.id),
        background: app.hub.cardbacks.background(user.id),
        features: snapshot.features.clone(),
        ui: snapshot.ui,
        tournaments: app.hub.tournaments_enabled(),
        assets: app.hub.assets.manifest(),
        game_id: app.hub.current_game(user.id),
    });
    let _ = tx.try_send(app.hub.lobby());
    let _ = tx.try_send(app.hub.tournaments());
    let outbox = app.hub.connect(user.clone(), tx, overflow.clone());
    if let Err(e) = app.hub.prefs.touch(user.id, &user.name) {
        tracing::warn!("Spielerliste: {} nicht gespeichert: {e}", user.id);
    }
    tracing::info!("{} ({}) verbunden (conn {})", user.name, user.id, outbox.conn_id);

    let cfg = &app.hub.cfg;
    let mut ping = tokio::time::interval(cfg.ping_interval);
    let mut last_pong = Instant::now();
    let mut deleted = false;
    let mut farewell = false;
    let mut limit = RateLimit::new(cfg.expensive_cooldown);
    // Eigene Drossel für die Deck-Prüfung der Lobby, damit sie das Anmelden nicht blockiert.
    // Gedrosselt → keine Antwort; das Anmelden prüft ohnehin noch einmal.
    let mut check_limit = RateLimit::new(cfg.expensive_cooldown);
    let mut queue_limit = RateLimit::new(cfg.expensive_cooldown);
    // Profilbild: eigene Drossel (große Nachricht, Rechenzeit bei GIFs) – teilt sich nichts mit Decks/Historie
    let mut avatar_limit = RateLimit::new(AVATAR_COOLDOWN);
    // Meldungen mit Screenshots (große Nachrichten): deutlich seltener als sonstige teure Anfragen
    let mut report_limit = RateLimit::new(cfg.expensive_cooldown * 5);

    loop {
        tokio::select! {
            incoming = stream.next() => match incoming {
                Some(Ok(Message::Text(text))) => {
                    if !limit.allow() {
                        if limit.rejected_in_row >= RATE_KICK_AFTER {
                            tracing::warn!("{} sendet zu viele Nachrichten – Verbindung getrennt", user.id);
                            break;
                        }
                        if limit.rejected_in_row == 1 {
                            outbox.send(ServerMsg::error(UserError::new("too_many_actions", "Zu viele Aktionen – bitte langsamer")));
                        }
                        continue;
                    }
                    match serde_json::from_str::<ClientMsg>(&text) {
                        Ok(msg) if text.len() > MAX_MESSAGE_BYTES && !may_be_large(&msg) => {
                            outbox.send(ServerMsg::error(invalid_message()));
                        }
                        Ok(ClientMsg::CheckDeck { .. }) if !check_limit.allow_expensive() => {}
                        Ok(ClientMsg::SetAvatar { .. }) if !avatar_limit.allow_expensive() => {
                            outbox.send(ServerMsg::error(UserError::new("please_wait", "Bitte kurz warten")));
                        }
                        Ok(ClientMsg::QueueJoin { .. }) if !queue_limit.allow_expensive() => {
                            outbox.send(ServerMsg::error(UserError::new("please_wait", "Bitte kurz warten")));
                        }
                        Ok(ClientMsg::Report { ref images, .. }) if !images.is_empty() && !report_limit.allow_expensive() => {
                            outbox.send(ServerMsg::error(UserError::new("please_wait", "Bitte kurz warten")));
                        }
                        // z.B. Historie und gleich danach die Bestenliste: kurz warten statt ablehnen
                        Ok(msg) if is_expensive(&msg) => {
                            let wait = limit.expensive_wait();
                            if !wait.is_zero() {
                                tokio::time::sleep(wait).await;
                            }
                            dispatch(&app, &user, &outbox, msg).await
                        }
                        Ok(msg) => dispatch(&app, &user, &outbox, msg).await,
                        Err(e) => {
                            tracing::debug!("Ungültige Nachricht von {}: {e}", user.id);
                            outbox.send(ServerMsg::error(invalid_message()));
                        }
                    }
                }
                Some(Ok(Message::Pong(_))) => last_pong = Instant::now(),
                Some(Ok(Message::Close(_))) | None | Some(Err(_)) => break,
                Some(Ok(_)) => {}
            },
            outgoing = rx.recv() => match outgoing {
                Some(msg) => {
                    // neuer Anzeigename gilt ab sofort auch für diese Verbindung (Decks, Meldungen …)
                    if let ServerMsg::NickChanged { name, .. } = &msg {
                        user.name = name.clone();
                    }
                    let last = matches!(msg, ServerMsg::Replaced | ServerMsg::AccountDeleted | ServerMsg::NickReset);
                    deleted |= matches!(msg, ServerMsg::AccountDeleted);
                    if !send(&mut sink, &msg).await {
                        break;
                    }
                    if last {
                        farewell = true;
                        break;
                    }
                }
                None => break,
            },
            _ = overflow.notified() => {
                tracing::warn!("{} liest nicht schnell genug (Puffer voll) – Verbindung getrennt", user.id);
                break;
            }
            _ = ping.tick() => {
                if last_pong.elapsed() > cfg.pong_timeout {
                    tracing::info!("{} antwortet nicht mehr (Pong-Timeout)", user.id);
                    break;
                }
                if sink.send(Message::Ping(Vec::new())).await.is_err() {
                    break;
                }
            }
        }
    }

    let _ = sink.close().await;
    // Letzte Nachricht vom Server (abgelöst, gelöscht): auf das Close des Clients warten. Ein hartes
    // Schließen kann als Reset ankommen, und der verwirft beim Client die noch ungelesene Nachricht.
    if farewell {
        let _ = tokio::time::timeout(FAREWELL_WAIT, async {
            while let Some(Ok(m)) = stream.next().await {
                if matches!(m, Message::Close(_)) {
                    break;
                }
            }
        })
        .await;
    }
    app.hub.disconnect(user.id, outbox.conn_id);
    // gelöscht: nichts mehr über ihn speichern
    if !deleted && let Err(e) = app.hub.prefs.touch(user.id, &user.name) {
        tracing::warn!("Spielerliste: {} nicht gespeichert: {e}", user.id);
    }
    tracing::info!("{} ({}) getrennt (conn {})", user.name, user.id, outbox.conn_id);
}

/// Aktuelle Deckliste schicken (nach Speichern/Löschen).
async fn send_decks(app: &App, user: &UserInfo, out: &Outbox) {
    if let Ok(decks) = app.hub.user_decks(user) {
        out.send(ServerMsg::Decks { decks });
    }
}

/// Hat der User dieses Spiel selbst gespielt? Bei KI-Spielen steht die KI unter der
/// ID des Deck-Besitzers – der hat aber nicht gespielt, nur `human_id` zählt.
fn played_in(m: &crate::api::types::GameResult, user_id: i64) -> bool {
    if m.pvp_flag == 0 { m.human_id == Some(user_id) } else { m.winner_id == user_id || m.loser_id == user_id }
}

/// Was der Spieler meldet (aus `report` bzw. dem Löschantrag im Profil)
struct ReportIn {
    category: crate::tickets::TicketCategory,
    text: String,
    reported_player: Option<String>,
    context: crate::tickets::TicketContext,
    /// Screenshots als Base64
    images: Vec<String>,
}

/// Meldung eines Spielers speichern. Spieler, Zeit und laufendes Spiel trägt der Server ein –
/// die kann der Client nicht vorgeben.
fn report(hub: &crate::hub::Hub, user: &UserInfo, out: &Outbox, r: ReportIn) -> Result<(), UserError> {
    use crate::tickets::{MAX_IMAGES, MAX_PER_HOUR, MAX_TEXT_CHARS, MIN_TEXT_CHARS, NewTicket, clean, image_ext};
    let ReportIn { category, text, reported_player, context, images } = r;
    let (text, reported_player) = clean(&text, reported_player.as_deref()).map_err(|code| {
        let msg = match code {
            "report_too_short" => format!("Bitte beschreibe das Problem etwas genauer (mind. {MIN_TEXT_CHARS} Zeichen)"),
            "report_too_long" => format!("Die Meldung ist zu lang (max. {MAX_TEXT_CHARS} Zeichen)"),
            _ => "Der Spielername ist zu lang".to_string(),
        };
        UserError::new(code, msg).with("min", MIN_TEXT_CHARS).with("max", MAX_TEXT_CHARS)
    })?;
    let failed = |e: rusqlite::Error| {
        tracing::error!("Meldung von {} nicht gespeichert: {e}", user.id);
        UserError::new("report_failed", "Die Meldung konnte nicht gespeichert werden – bitte später erneut versuchen")
    };
    if hub.tickets.recent_count(user.id).map_err(failed)? >= MAX_PER_HOUR {
        return Err(UserError::new("too_many_reports", format!("Höchstens {MAX_PER_HOUR} Meldungen pro Stunde")).with("max", MAX_PER_HOUR));
    }
    // Screenshots vorher prüfen – eine abgelehnte Meldung legt nichts an
    if !images.is_empty() && !hub.tickets.images_enabled() {
        return Err(UserError::new("report_images_off", "Screenshots sind auf diesem Server aus"));
    }
    if images.len() > MAX_IMAGES {
        return Err(UserError::new("report_images_many", format!("Höchstens {MAX_IMAGES} Screenshots")).with("max", MAX_IMAGES));
    }
    let images = images
        .iter()
        .map(|b64| {
            use base64::Engine;
            let bytes = base64::engine::general_purpose::STANDARD.decode(b64.as_bytes()).ok()?;
            image_ext(&bytes).map(|ext| (bytes, ext))
        })
        .collect::<Option<Vec<_>>>()
        .ok_or_else(|| UserError::new("report_image_invalid", "Nur Bilder (PNG, JPG, WebP) bis 1,5 MB"))?;
    let ticket = NewTicket {
        user_id: user.id,
        user_name: user.name.clone(),
        category,
        text,
        reported_player,
        game_id: hub.current_game(user.id),
        context,
    };
    let id = hub.tickets.insert(&ticket).map_err(failed)?;
    if !images.is_empty()
        && let Err(e) = hub.tickets.add_images(id, &images)
    {
        tracing::error!("Screenshots zu Meldung #{id} nicht gespeichert: {e}");
    }
    tracing::info!("Meldung #{id} von {} ({:?}, {} Screenshots)", user.name, category, images.len());
    out.send(ServerMsg::ReportReceived { id });
    Ok(())
}

/// Profil: Statistik aus den Ergebnissen (wie die Bestenliste, also seit deren Neustart), Serie aus den Zählern
async fn profile(hub: &Arc<crate::hub::Hub>, user_id: i64) -> ServerMsg {
    // eigene Zahlen per SQL; Plätze aus den zwischengespeicherten Ranglisten (wie angezeigt, ohne markierte Konten)
    let (games, wins, wins_vs_human, wins_vs_ai) = hub.results.player_stats(user_id).unwrap_or_else(|e| {
        tracing::warn!("Statistik von {user_id} nicht lesbar: {e}");
        (0, 0, 0, 0)
    });
    let ranks = hub.leaderboard_cached().await.ok();
    let place = |pvp: bool| {
        let r = ranks.as_ref()?;
        let list = if pvp { &r.pvp } else { &r.ai };
        list.iter().position(|e| e.user_id == user_id).map(|i| i as u32 + 1)
    };
    let own = crate::player_accounts::is_own(user_id);
    ServerMsg::Profile {
        own_account: own,
        created_at: own.then(|| hub.player_accounts.info(user_id).map(|(_, at, _)| at)).flatten(),
        login_name: own.then(|| hub.player_accounts.info(user_id).map(|(name, _, _)| name)).flatten(),
        nick_locked: own && hub.player_accounts.nick_lock(user_id).is_some(),
        nick_change_after: own.then(|| hub.player_accounts.nick_cooldown_until(user_id)).flatten(),
        games,
        wins,
        wins_vs_human,
        wins_vs_ai,
        best_streak: hub.cardbacks.stats(user_id).get("best_streak").copied().unwrap_or(0),
        rank_pvp: place(true),
        rank_ai: place(false),
        coins: hub.cardbacks.coins(user_id),
        avatar_locked: hub.prefs.avatar_lock(user_id).is_some(),
    }
}

/// Passwort ändern; dieses Gerät bekommt eine neue Sitzung, andere werden abgemeldet
async fn change_password(app: &App, user: &UserInfo, out: &Outbox, old: String, new: String) -> Result<(), UserError> {
    if !crate::player_accounts::is_own(user.id) {
        return Err(UserError::new("not_own_account", "Das Passwort von pr0data-Konten änderst du bei pr0data"));
    }
    let hub = app.hub.clone();
    let id = user.id;
    let version = crate::hashing::run(move || hub.player_accounts.change_password(id, &old, &new)).await.map_err(hash_error)?.map_err(
        |e| match e {
            crate::player_accounts::PlayerAccountError::BadLogin => UserError::new("password_wrong", "Altes Passwort falsch"),
            other => UserError::new(other.code(), other.to_string()),
        },
    )?;
    let session = app.sessions.issue_versioned(user, app.hub.cfg.session_ttl, version);
    out.send(ServerMsg::PasswordChanged { session });
    Ok(())
}

fn send_card_backs(hub: &crate::hub::Hub, user: &UserInfo, out: &Outbox) {
    out.send(ServerMsg::CardBacks {
        backs: hub.cardbacks.views(user.id),
        coins: hub.cardbacks.coins(user.id),
        coin_rules: hub.cardbacks.coin_rules(),
        deck_backs: hub.cardbacks.deck_backs(user.id),
        default_back: hub.cardbacks.selected(user.id).map(|d| d.id).unwrap_or_default(),
        background: hub.cardbacks.background(user.id),
        emote_slots: hub.cardbacks.emote_slots(user.id),
        emote_slot_count: hub.cardbacks.emote_slot_count(),
    });
}

fn send_boosters(hub: &crate::hub::Hub, user: &UserInfo, out: &Outbox) {
    out.send(ServerMsg::Boosters { packs: hub.boosters.views(user.id), coins: hub.cardbacks.coins(user.id) });
}

fn cardback_error(e: crate::cardbacks::CardBackError) -> UserError {
    if let crate::cardbacks::CardBackError::Db(err) = &e {
        tracing::error!("Kartenrückseiten-DB: {err}");
        return UserError::new(e.code(), "Das hat nicht geklappt – bitte später erneut versuchen");
    }
    UserError::new(e.code(), e.to_string())
}

async fn dispatch(app: &App, user: &UserInfo, out: &Outbox, msg: ClientMsg) {
    let hub = &app.hub;
    let result = match msg {
        ClientMsg::Authenticate { .. } | ClientMsg::Resume { .. } | ClientMsg::Login { .. } | ClientMsg::Register { .. } => {
            Err(UserError::new("already_logged_in", "Bereits angemeldet"))
        }
        // Draft: Deck entsteht erst in der Draft-Runde
        ClientMsg::QueueJoin { mode, deck_id, vs_bot } if mode == crate::hub::DRAFT => hub.queue_join(user.id, mode, deck_id, vs_bot),
        // Erst prüfen, ob das Deck den aktuellen Regeln entspricht (Sets, Größe) – sonst gar nicht anmelden
        ClientMsg::QueueJoin { mode, deck_id, vs_bot } => match hub.check_deck(user.id, deck_id).await {
            Ok(()) => hub.queue_join(user.id, mode, deck_id, vs_bot),
            Err(e) => {
                out.send(ServerMsg::DeckCheck { deck_id, problem: Some(e.clone()) });
                Err(e)
            }
        },
        ClientMsg::Report { category, text, reported_player, context, images } => {
            report(hub, user, out, ReportIn { category, text, reported_player, context, images })
        }
        ClientMsg::SetPrefs { prefs } => match hub.prefs.set(user.id, prefs) {
            Ok(()) => {
                out.send(ServerMsg::Prefs { prefs });
                Ok(())
            }
            Err(e) => {
                tracing::warn!("Einstellungen von {} nicht gespeichert: {e}", user.id);
                Err(UserError::new("prefs_save_failed", "Einstellungen konnten nicht gespeichert werden"))
            }
        },
        ClientMsg::SetUiPrefs { prefs } => hub.prefs.set_ui(user.id, prefs).map(|_| ()).map_err(|e| {
            tracing::warn!("Oberflächen-Einstellungen von {} nicht gespeichert: {e}", user.id);
            UserError::new("prefs_save_failed", "Einstellungen konnten nicht gespeichert werden")
        }),
        ClientMsg::GetTournamentHistory => match hub.results.tournament_history(30) {
            Ok(tournaments) => {
                out.send(ServerMsg::TournamentHistory { tournaments, since: hub.results.tournaments_since().map(|(_, at)| at) });
                Ok(())
            }
            Err(e) => {
                tracing::warn!("Turnierverlauf nicht lesbar: {e}");
                Err(UserError::new("tournament_history_failed", "Der Turnierverlauf konnte nicht geladen werden"))
            }
        },
        ClientMsg::GetMyReports => match hub.tickets.by_user(user.id, 50) {
            Ok(reports) => {
                out.send(ServerMsg::MyReports { reports });
                Ok(())
            }
            Err(e) => {
                tracing::warn!("Meldungen von {} nicht lesbar: {e}", user.id);
                Err(UserError::new("reports_load_failed", "Deine Meldungen konnten nicht geladen werden"))
            }
        },
        ClientMsg::GetCardBacks => {
            send_card_backs(hub, user, out);
            Ok(())
        }
        ClientMsg::BuyCardBack { id } => hub.cardbacks.buy(user.id, &id).map_err(cardback_error).map(|_| {
            tracing::info!("{} kauft Rückseite {id}", user.id);
            send_card_backs(hub, user, out)
        }),
        ClientMsg::SetDefaultCardBack { id } => {
            hub.cardbacks.select(user.id, &id).map_err(cardback_error).map(|_| send_card_backs(hub, user, out))
        }
        ClientMsg::SetDeckCardBack { deck_id, id } => match hub.decks.get_owned(user.id, deck_id) {
            Ok(_) => hub
                .cardbacks
                .set_deck_back(user.id, deck_id, id.as_deref())
                .map_err(cardback_error)
                .map(|_| send_card_backs(hub, user, out)),
            Err(e) => Err(decks::store_err("deck_load_failed", "Deck laden")(e)),
        },
        ClientMsg::SetBackground { id } => {
            hub.cardbacks.set_background(user.id, id.as_deref()).map_err(cardback_error).map(|_| send_card_backs(hub, user, out))
        }
        ClientMsg::CheckDeck { deck_id } => {
            let problem = hub.check_deck(user.id, deck_id).await.err();
            out.send(ServerMsg::DeckCheck { deck_id, problem });
            Ok(())
        }
        ClientMsg::QueueLeave => {
            hub.queue_leave(user.id);
            Ok(())
        }
        ClientMsg::Action { action } => hub.action(user.id, action),
        ClientMsg::Forfeit => hub.forfeit(user.id),
        ClientMsg::DraftPick { index } => hub.draft_pick(user.id, index),
        ClientMsg::DraftBan { set } => hub.draft_ban(user.id, set),
        ClientMsg::TournamentCreate { deck_id } => hub.tournament_create(user.id, deck_id).await,
        ClientMsg::TournamentJoin { id, deck_id } => hub.tournament_join(user.id, &id, deck_id).await,
        ClientMsg::TournamentLeave => hub.tournament_leave(user.id),
        ClientMsg::TournamentStart => hub.tournament_start(user.id),
        ClientMsg::TournamentAddBot => hub.tournament_add_bot(user.id),
        ClientMsg::TournamentRemoveBot { id } => hub.tournament_remove_bot(user.id, id),
        ClientMsg::Emote { id } => hub.emote(user.id, &id),
        ClientMsg::SetAvatar { data } => {
            use base64::Engine;
            let avatar_err = |e: crate::avatars::AvatarError| UserError::new(e.code(), e.to_string());
            match base64::engine::general_purpose::STANDARD.decode(data.as_bytes()) {
                Err(_) => Err(avatar_err(crate::avatars::AvatarError::Invalid)),
                Ok(bytes) => {
                    // aktuelles Bild aus dem Hub (nach einem Entfernen wieder das ursprüngliche)
                    let current = hub.user_avatar(user.id).unwrap_or_else(|| user.avatar.clone());
                    let (h, id) = (app.hub.clone(), user.id);
                    match tokio::task::spawn_blocking(move || crate::avatars::set(&h, id, &current, &bytes)).await {
                        Ok(r) => r.map(|_| ()).map_err(avatar_err),
                        Err(_) => Err(avatar_err(crate::avatars::AvatarError::Io("abgebrochen".into()))),
                    }
                }
            }
        }
        ClientMsg::RemoveAvatar => {
            crate::avatars::remove_own(hub, user.id).map(|_| ()).map_err(|e| UserError::new(e.code(), e.to_string()))
        }
        ClientMsg::SetNick { nick } => {
            let (h, id) = (app.hub.clone(), user.id);
            match tokio::task::spawn_blocking(move || h.change_nick(id, &nick)).await {
                Ok(Ok(_)) => {
                    out.send(profile(hub, id).await);
                    Ok(())
                }
                Ok(Err(e)) => Err(e),
                Err(_) => Err(UserError::new("account_failed", "Das hat nicht geklappt – bitte erneut versuchen")),
            }
        }
        ClientMsg::SetEmoteSlots { ids } => {
            hub.cardbacks.set_emote_slots(user.id, &ids).map_err(cardback_error).map(|_| send_card_backs(hub, user, out))
        }
        ClientMsg::GetProfile => {
            out.send(profile(hub, user.id).await);
            Ok(())
        }
        ClientMsg::ChangePassword { old, new } => change_password(app, user, out, old, new).await,
        ClientMsg::GetMyData => {
            let h = app.hub.clone();
            let id = user.id;
            match tokio::task::spawn_blocking(move || crate::gdpr::player_data(&h, id)).await {
                Ok(data) => {
                    out.send(ServerMsg::MyData { data });
                    Ok(())
                }
                Err(_) => Err(UserError::new("account_failed", "Das hat nicht geklappt – bitte später erneut versuchen")),
            }
        }
        ClientMsg::RequestDeletion => report(
            hub,
            user,
            out,
            ReportIn {
                category: crate::tickets::TicketCategory::Other,
                text: "Ich möchte mein Konto und meine Daten löschen lassen (Antrag über das Profil).".into(),
                reported_player: None,
                context: crate::tickets::TicketContext { screen: "profile".into(), ..Default::default() },
                images: Vec::new(),
            },
        ),
        ClientMsg::Spectate { game_id } => hub.spectate(user.id, &game_id),
        ClientMsg::SpectateLeave => {
            hub.spectate_leave(user.id);
            Ok(())
        }
        ClientMsg::RefreshDecks => hub.user_decks(user).map(|decks| {
            out.send(ServerMsg::Decks { decks });
        }),
        ClientMsg::GetHistory => match hub.results.history(user.id, HISTORY_LIMIT) {
            Ok(own) => {
                // die DB filtert schon; doppelt hält besser (KI-Spiele mit eigenem Deck sind nicht deine)
                let matches: Vec<_> = own.into_iter().filter(|m| played_in(m, user.id)).collect();
                out.send(ServerMsg::History { matches });
                Ok(())
            }
            Err(e) => {
                tracing::warn!("Historie nicht ladbar: {e}");
                Err(UserError::new("history_load_failed", "Spielhistorie konnte nicht geladen werden"))
            }
        },
        // Spiele zählen für beide Seiten; markierte Konten stehen nur selbst nicht in der Liste
        ClientMsg::GetLeaderboard => app.hub.leaderboard_cached().await.map(|r| {
            let top = |l: &[crate::leaderboard::LeaderboardEntry]| l.iter().take(LEADERBOARD_LIMIT).cloned().collect();
            out.send(ServerMsg::Leaderboard { pvp: top(&r.pvp), ai: top(&r.ai), since: hub.results.leaderboard_since().map(|(_, at)| at) });
        }),
        ClientMsg::GetBoosters => hub.boosters_allowed().map(|_| send_boosters(hub, user, out)),
        ClientMsg::BuyBoosters { id, count } => hub.buy_boosters(user.id, &id, count).map(|_| {
            send_boosters(hub, user, out);
            send_card_backs(hub, user, out);
        }),
        ClientMsg::OpenBoosters { id, count } => hub.open_boosters(user.id, &id, count).map(|packs| {
            out.send(ServerMsg::BoostersOpened { pack_id: id, packs });
            send_boosters(hub, user, out);
        }),
        ClientMsg::GetPulls => hub.pulls(user.id).map(|msg| {
            out.send(msg);
        }),
        ClientMsg::MarkPullsSeen => {
            hub.boosters_allowed().and_then(|_| hub.boosters.mark_seen(user.id).map_err(|e| UserError::new(e.code(), e.to_string())))
        }
        ClientMsg::UpgradeCard { card_id } => hub.upgrade_card(user.id, Some(card_id)).and_then(|steps| {
            out.send(ServerMsg::Upgraded { steps });
            hub.pulls(user.id).map(|msg| {
                out.send(msg);
            })
        }),
        ClientMsg::AutoUpgrade => hub.upgrade_card(user.id, None).and_then(|steps| {
            out.send(ServerMsg::Upgraded { steps });
            hub.pulls(user.id).map(|msg| {
                out.send(msg);
            })
        }),
        ClientMsg::GetCollection => match hub.user_cards(user.id).await {
            Ok(mut cards) => {
                // immer frisch laden (neue Karten sofort sichtbar) und fürs Spielen merken
                hub.remember_collection(user.id, std::sync::Arc::new(cards.clone()));
                hub.cards.apply_owned(&mut cards);
                let disabled_sets = hub.settings.get().disabled_sets.iter().cloned().collect();
                let disabled_cards = hub.cards.disabled().into_iter().collect();
                out.send(ServerMsg::Collection { cards, disabled_sets, disabled_cards });
                Ok(())
            }
            Err(e) => {
                tracing::warn!("Sammlung von {} nicht ladbar: {e}", user.id);
                Err(UserError::new("collection_load_failed", "Deine Karten konnten nicht geladen werden"))
            }
        },
        ClientMsg::GetDeck { deck_id } => decks::load(hub, user.id, deck_id).await.map(|deck| {
            out.send(ServerMsg::Deck { deck });
        }),
        ClientMsg::SaveDeck { deck_id, name, card_ids } => {
            let settings = hub.settings.get();
            match decks::save(hub, &settings, user, deck_id, &name, &card_ids).await {
                Ok(deck_id) => {
                    out.send(ServerMsg::DeckSaved { deck_id });
                    send_decks(app, user, out).await;
                    Ok(())
                }
                Err(e) => Err(e),
            }
        }
        ClientMsg::DeleteDeck { deck_id } => match decks::delete(hub, user.id, deck_id).await {
            Ok(()) => {
                out.send(ServerMsg::DeckDeleted { deck_id });
                send_decks(app, user, out).await;
                Ok(())
            }
            Err(e) => Err(e),
        },
    };
    if let Err(e) = result {
        out.send(ServerMsg::error(e));
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn client_ip_only_from_proxy_header_or_public_peer() {
        use axum::http::HeaderMap;
        let peer = |s: &str| Some(s.parse::<std::net::SocketAddr>().unwrap());
        let xff = |v: &str| {
            let mut h = HeaderMap::new();
            h.insert("x-forwarded-for", v.parse().unwrap());
            h
        };
        // hinter nginx (privates Netz): letzter Eintrag aus X-Forwarded-For
        assert_eq!(super::client_ip(&xff("1.2.3.4, 203.0.113.7"), peer("172.18.0.5:5000")).as_deref(), Some("203.0.113.7"));
        // lokal ohne Proxy-Header: keine IP (sonst teilen alle Entwickler „dieselbe“)
        assert_eq!(super::client_ip(&HeaderMap::new(), peer("127.0.0.1:5000")), None);
        // direkt aus dem Internet: Gegenstelle, gefälschter Header zählt nicht
        assert_eq!(super::client_ip(&xff("9.9.9.9"), peer("203.0.113.8:5000")).as_deref(), Some("203.0.113.8"));
    }

    use super::*;

    #[test]
    fn rate_limit_allows_burst_then_rejects() {
        let mut l = RateLimit::new(Duration::ZERO);
        let allowed = (0..100).filter(|_| l.allow()).count();
        assert!(allowed >= RATE_BURST as usize && allowed <= RATE_BURST as usize + 1, "{allowed}");
        assert!(l.rejected_in_row > 0);
    }

    #[test]
    fn expensive_requests_need_a_pause() {
        let mut l = RateLimit::new(Duration::from_secs(1));
        assert!(l.allow_expensive());
        assert!(!l.allow_expensive(), "direkt danach gesperrt");
    }
}
