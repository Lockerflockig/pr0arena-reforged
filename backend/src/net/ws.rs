//! WebSocket-Verbindung: Anmeldung, dann Nachrichten an den Hub weiterreichen.
//! Diese Schicht enthält keine Spiellogik.

use std::sync::Arc;
use std::time::Duration;

use axum::extract::ws::{Message, WebSocket, WebSocketUpgrade};
use axum::extract::State;
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use futures::{SinkExt, StreamExt};
use tokio::sync::mpsc;
use tokio::time::Instant;

use super::protocol::{ClientMsg, ServerMsg, UserInfo};
use crate::{decks, App};

const AUTH_TIMEOUT: Duration = Duration::from_secs(10);
const MAX_MESSAGE_BYTES: usize = 16 * 1024;
const HISTORY_LIMIT: usize = 50;

pub async fn handler(ws: WebSocketUpgrade, headers: HeaderMap, State(app): State<Arc<App>>) -> Response {
    if let Some(allowed) = &app.hub.cfg.allowed_origin {
        let origin = headers.get("origin").and_then(|v| v.to_str().ok());
        if origin != Some(allowed.as_str()) {
            tracing::warn!("WebSocket von fremder Origin abgelehnt: {origin:?}");
            return StatusCode::FORBIDDEN.into_response();
        }
    }
    ws.max_message_size(MAX_MESSAGE_BYTES).on_upgrade(move |socket| run(socket, app))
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

/// Erste Nachricht muss `authenticate` oder `resume` sein.
async fn authenticate(app: &App, msg: ClientMsg) -> Result<(UserInfo, String), String> {
    match msg {
        ClientMsg::Authenticate { token } => {
            let claims = app.jwt.validate(&token).map_err(|e| {
                tracing::info!("Login abgelehnt: {e}");
                "Anmeldung fehlgeschlagen – bitte über pr0data neu einloggen".to_string()
            })?;
            // claims.user.token (API-Token des Users) wird bewusst nicht gespeichert
            let user = UserInfo { id: claims.user.user_id, name: claims.user.username, avatar: claims.user.avatar };
            let session = app.sessions.issue(&user, app.hub.cfg.session_ttl);
            Ok((user, session))
        }
        // Gültige Sitzung → neues Token mit verlängerter Laufzeit
        ClientMsg::Resume { session } => app
            .sessions
            .verify(&session)
            .map(|user| {
                let renewed = app.sessions.issue(&user, app.hub.cfg.session_ttl);
                (user, renewed)
            })
            .ok_or_else(|| "Sitzung abgelaufen – bitte neu anmelden".to_string()),
        _ => Err("Zuerst anmelden".into()),
    }
}

async fn run(socket: WebSocket, app: Arc<App>) {
    let (mut sink, mut stream) = socket.split();

    let first = match tokio::time::timeout(AUTH_TIMEOUT, stream.next()).await {
        Ok(Some(Ok(Message::Text(text)))) => serde_json::from_str::<ClientMsg>(&text).map_err(|_| "Ungültige Nachricht".to_string()),
        Ok(_) => return,
        Err(_) => Err("Zeitüberschreitung bei der Anmeldung".into()),
    };
    let (user, session) = match first {
        Ok(msg) => match authenticate(&app, msg).await {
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

    let decks = match app.hub.data.user_decks(user.id).await {
        Ok(d) => d,
        Err(e) => {
            tracing::warn!("Decks von {} nicht ladbar: {e}", user.id);
            Vec::new()
        }
    };
    let snapshot = app.hub.settings.get();

    // Session + Lobby kommen in den Kanal, BEVOR der Hub die Verbindung kennt –
    // so erreicht ein laufendes Spiel den Client garantiert erst danach.
    let (tx, mut rx) = mpsc::unbounded_channel();
    let _ = tx.send(ServerMsg::Session {
        session,
        user: user.clone(),
        decks,
        modes: snapshot.modes(),
        bots_enabled: snapshot.bots_enabled,
    });
    let _ = tx.send(app.hub.lobby());
    let outbox = app.hub.connect(user.clone(), tx.clone());
    tracing::info!("{} ({}) verbunden (conn {})", user.name, user.id, outbox.conn_id);

    let cfg = &app.hub.cfg;
    let mut ping = tokio::time::interval(cfg.ping_interval);
    let mut last_pong = Instant::now();

    loop {
        tokio::select! {
            incoming = stream.next() => match incoming {
                Some(Ok(Message::Text(text))) => match serde_json::from_str::<ClientMsg>(&text) {
                    Ok(msg) => dispatch(&app, &user, &tx, msg).await,
                    Err(e) => {
                        tracing::debug!("Ungültige Nachricht von {}: {e}", user.id);
                        let _ = tx.send(ServerMsg::error("Ungültige Nachricht"));
                    }
                },
                Some(Ok(Message::Pong(_))) => last_pong = Instant::now(),
                Some(Ok(Message::Close(_))) | None | Some(Err(_)) => break,
                Some(Ok(_)) => {}
            },
            outgoing = rx.recv() => match outgoing {
                Some(msg) => {
                    let replaced = matches!(msg, ServerMsg::Replaced);
                    if !send(&mut sink, &msg).await || replaced {
                        break;
                    }
                }
                None => break,
            },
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
    app.hub.disconnect(user.id, outbox.conn_id);
    tracing::info!("{} ({}) getrennt (conn {})", user.name, user.id, outbox.conn_id);
}

/// Aktuelle Deckliste schicken (nach Speichern/Löschen).
async fn send_decks(app: &App, user: &UserInfo, tx: &mpsc::UnboundedSender<ServerMsg>) {
    if let Ok(decks) = app.hub.data.user_decks(user.id).await {
        let _ = tx.send(ServerMsg::Decks { decks });
    }
}

/// Hat der User dieses Spiel selbst gespielt? Bei KI-Spielen steht die KI unter der
/// ID des Deck-Besitzers – der hat aber nicht gespielt, nur `human_id` zählt.
fn played_in(m: &crate::api::types::GameResult, user_id: i64) -> bool {
    if m.pvp_flag == 0 {
        m.human_id == Some(user_id)
    } else {
        m.winner_id == user_id || m.loser_id == user_id
    }
}

async fn dispatch(app: &App, user: &UserInfo, tx: &mpsc::UnboundedSender<ServerMsg>, msg: ClientMsg) {
    let hub = &app.hub;
    let result = match msg {
        ClientMsg::Authenticate { .. } | ClientMsg::Resume { .. } => Err("Bereits angemeldet".into()),
        ClientMsg::QueueJoin { mode, deck_id, vs_bot } => hub.queue_join(user.id, mode, deck_id, vs_bot),
        ClientMsg::QueueLeave => {
            hub.queue_leave(user.id);
            Ok(())
        }
        ClientMsg::Action { action } => hub.action(user.id, action),
        ClientMsg::Forfeit => hub.forfeit(user.id),
        ClientMsg::Spectate { game_id } => hub.spectate(user.id, &game_id),
        ClientMsg::SpectateLeave => {
            hub.spectate_leave(user.id);
            Ok(())
        }
        ClientMsg::RefreshDecks => match hub.data.user_decks(user.id).await {
            Ok(decks) => {
                let _ = tx.send(ServerMsg::Decks { decks });
                Ok(())
            }
            Err(e) => {
                tracing::warn!("Decks von {} nicht ladbar: {e}", user.id);
                Err("Decks konnten nicht geladen werden".into())
            }
        },
        ClientMsg::GetHistory => match hub.data.match_history().await {
            Ok(all) => {
                let mut matches: Vec<_> = all.into_iter().filter(|m| played_in(m, user.id)).collect();
                matches.reverse();
                matches.truncate(HISTORY_LIMIT);
                let _ = tx.send(ServerMsg::History { matches });
                Ok(())
            }
            Err(e) => {
                tracing::warn!("Historie nicht ladbar: {e}");
                Err("Spielhistorie konnte nicht geladen werden".into())
            }
        },
        ClientMsg::GetCollection => match hub.data.user_cards(user.id).await {
            Ok(cards) => {
                let _ = tx.send(ServerMsg::Collection { cards });
                Ok(())
            }
            Err(e) => {
                tracing::warn!("Sammlung von {} nicht ladbar: {e}", user.id);
                Err("Deine Karten konnten nicht geladen werden".into())
            }
        },
        ClientMsg::GetDeck { deck_id } => decks::load(hub.data.as_ref(), user.id, deck_id).await.map(|deck| {
            let _ = tx.send(ServerMsg::Deck { deck });
        }),
        ClientMsg::SaveDeck { deck_id, name, card_ids } => {
            match decks::save(hub.data.as_ref(), user.id, deck_id, &name, &card_ids).await {
                Ok(deck_id) => {
                    let _ = tx.send(ServerMsg::DeckSaved { deck_id });
                    send_decks(app, user, tx).await;
                    Ok(())
                }
                Err(e) => Err(e),
            }
        }
        ClientMsg::DeleteDeck { deck_id } => match decks::delete(hub.data.as_ref(), user.id, deck_id).await {
            Ok(()) => {
                let _ = tx.send(ServerMsg::DeckDeleted { deck_id });
                send_decks(app, user, tx).await;
                Ok(())
            }
            Err(e) => Err(e),
        },
    };
    if let Err(message) = result {
        let _ = tx.send(ServerMsg::Error { message });
    }
}
