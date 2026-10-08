use std::sync::Arc;
use std::time::Duration;

use axum::extract::ws::{Message, WebSocket};
use futures::{SinkExt, StreamExt};
use tokio::sync::{broadcast, mpsc, oneshot};
use tokio::time::Instant;
use uuid::Uuid;

use crate::handlers::connection::{Manager, SpectatorUpdate};
use crate::messages::client::ClientMessage;
use crate::messages::server::ServerMessage;

/// Konfiguration für Connection-Timeouts
#[derive(Debug, Clone)]
pub struct ConnectionConfig {
    pub ping_interval_secs: u64,
    pub pong_timeout_secs: u64,
}

impl Default for ConnectionConfig {
    fn default() -> Self {
        Self {
            ping_interval_secs: 30,
            pong_timeout_secs: 60,
        }
    }
}

impl ConnectionConfig {
    /// Erstellt ConnectionConfig aus der globalen Config
    pub fn from_config(config: &crate::config::Config) -> Self {
        Self {
            ping_interval_secs: config.ping_interval_secs,
            pong_timeout_secs: config.pong_timeout_secs,
        }
    }
}

/// Actor der eine einzelne WebSocket-Verbindung verwaltet
pub struct ConnectionActor {
    pub id: Uuid,
    pub user_id: String,
    pub manager: Arc<Manager>,
    pub outgoing_rx: mpsc::UnboundedReceiver<ServerMessage>,
    pub close_rx: oneshot::Receiver<()>,
    pub spectator_rx: Option<broadcast::Receiver<SpectatorUpdate>>,
    pub config: ConnectionConfig,
}

impl ConnectionActor {
    /// Erstellt einen neuen ConnectionActor
    pub fn new(
        id: Uuid,
        user_id: String,
        manager: Arc<Manager>,
        outgoing_rx: mpsc::UnboundedReceiver<ServerMessage>,
        close_rx: oneshot::Receiver<()>,
        config: ConnectionConfig,
    ) -> Self {
        Self {
            id,
            user_id,
            manager,
            outgoing_rx,
            close_rx,
            spectator_rx: None,
            config,
        }
    }

    /// Hauptloop - verarbeitet alle Events für diese Verbindung
    pub async fn run(mut self, socket: WebSocket) {
        let (mut ws_sender, mut ws_receiver) = socket.split();

        let mut ping_timer = tokio::time::interval(Duration::from_secs(self.config.ping_interval_secs));
        let mut last_pong = Instant::now();

        tracing::info!("ConnectionActor started for user {} (conn: {})", self.user_id, self.id);

        loop {
            tokio::select! {
                // 1. Eingehende WebSocket-Nachrichten
                msg = ws_receiver.next() => {
                    match msg {
                        Some(Ok(Message::Text(text))) => {
                            self.handle_text_message(&text).await;
                        }
                        Some(Ok(Message::Pong(_))) => {
                            last_pong = Instant::now();
                            self.manager.update_pong(self.id);
                        }
                        Some(Ok(Message::Ping(data))) => {
                            // Automatisch mit Pong antworten
                            if ws_sender.send(Message::Pong(data)).await.is_err() {
                                tracing::warn!("Failed to send pong for conn {}", self.id);
                                break;
                            }
                        }
                        Some(Ok(Message::Close(_))) => {
                            tracing::info!("WebSocket closed by client for conn {}", self.id);
                            break;
                        }
                        Some(Err(e)) => {
                            tracing::warn!("WebSocket error for conn {}: {}", self.id, e);
                            break;
                        }
                        None => {
                            tracing::info!("WebSocket stream ended for conn {}", self.id);
                            break;
                        }
                        _ => {}
                    }
                }

                // 2. Ausgehende Server-Nachrichten
                msg = self.outgoing_rx.recv() => {
                    match msg {
                        Some(server_msg) => {
                            if let Err(e) = self.send_json(&mut ws_sender, &server_msg).await {
                                tracing::warn!("Failed to send message to conn {}: {}", self.id, e);
                                break;
                            }
                        }
                        None => {
                            tracing::info!("Outgoing channel closed for conn {}", self.id);
                            break;
                        }
                    }
                }

                // 3. Spectator-Updates (wenn subscribed)
                update = Self::recv_spectator(&mut self.spectator_rx) => {
                    match update {
                        Some(Ok(spectator_update)) => {
                            let msg = self.spectator_update_to_message(spectator_update);
                            if let Err(e) = self.send_json(&mut ws_sender, &msg).await {
                                tracing::warn!("Failed to send spectator update to conn {}: {}", self.id, e);
                                break;
                            }
                        }
                        Some(Err(broadcast::error::RecvError::Closed)) => {
                            // Spiel beendet
                            let msg = ServerMessage::SpectateLeft {
                                reason: Some("Game ended".to_string()),
                            };
                            let _ = self.send_json(&mut ws_sender, &msg).await;
                            self.spectator_rx = None;
                        }
                        Some(Err(broadcast::error::RecvError::Lagged(n))) => {
                            tracing::warn!("Spectator conn {} lagged {} messages", self.id, n);
                        }
                        None => {
                            // Nicht subscribed, ignorieren
                        }
                    }
                }

                // 4. Ping-Timer
                _ = ping_timer.tick() => {
                    // Timeout prüfen
                    if last_pong.elapsed() > Duration::from_secs(self.config.pong_timeout_secs) {
                        tracing::warn!("Pong timeout for conn {} (user: {})", self.id, self.user_id);
                        break;
                    }

                    // Ping senden
                    if ws_sender.send(Message::Ping(vec![])).await.is_err() {
                        tracing::warn!("Failed to send ping for conn {}", self.id);
                        break;
                    }
                }

                // 5. Close-Signal von außen (z.B. bei Reconnect)
                _ = &mut self.close_rx => {
                    tracing::info!("Close signal received for conn {} (user: {})", self.id, self.user_id);
                    let _ = ws_sender.send(Message::Close(None)).await;
                    break;
                }
            }
        }

        // Cleanup
        tracing::info!("ConnectionActor stopped for user {} (conn: {})", self.user_id, self.id);
        self.manager.remove_connection(self.id);
    }

    /// Helper für Spectator-Receive (gibt None wenn nicht subscribed)
    async fn recv_spectator(
        rx: &mut Option<broadcast::Receiver<SpectatorUpdate>>,
    ) -> Option<Result<SpectatorUpdate, broadcast::error::RecvError>> {
        match rx {
            Some(receiver) => Some(receiver.recv().await),
            None => {
                // Nie resolven wenn nicht subscribed
                std::future::pending::<()>().await;
                None
            }
        }
    }

    /// Sendet eine JSON-Nachricht über WebSocket
    async fn send_json(
        &self,
        sender: &mut futures::stream::SplitSink<WebSocket, Message>,
        msg: &ServerMessage,
    ) -> Result<(), String> {
        let json = serde_json::to_string(msg).map_err(|e| e.to_string())?;
        sender
            .send(Message::Text(json))
            .await
            .map_err(|e| e.to_string())
    }

    /// Verarbeitet eine Text-Nachricht vom Client
    async fn handle_text_message(&mut self, text: &str) {
        let client_msg: ClientMessage = match serde_json::from_str(text) {
            Ok(msg) => msg,
            Err(e) => {
                tracing::warn!("Invalid message from conn {}: {}", self.id, e);
                self.manager.send_to_connection(
                    self.id,
                    ServerMessage::Error {
                        message: "Invalid message format".to_string(),
                    },
                );
                return;
            }
        };

        // Nachricht verarbeiten
        match client_msg {
            ClientMessage::SpectateJoin { game_id, .. } => {
                self.handle_spectate_join(&game_id);
            }
            ClientMessage::SpectateLeave { .. } => {
                self.handle_spectate_leave();
            }
            // Andere Nachrichten werden vom Handler verarbeitet
            // (werden hier nicht behandelt, da der Actor nur die Connection verwaltet)
            _ => {
                // Diese Nachrichten müssen vom übergeordneten Handler verarbeitet werden
                // Der Actor kümmert sich nur um Connection-spezifische Dinge
            }
        }
    }

    /// Behandelt SpectateJoin
    fn handle_spectate_join(&mut self, game_id: &str) {
        if let Some(rx) = self.manager.subscribe_game(&self.user_id, game_id) {
            self.spectator_rx = Some(rx);
            tracing::info!("User {} subscribed to game {}", self.user_id, game_id);
        } else {
            self.manager.send_to_connection(
                self.id,
                ServerMessage::Error {
                    message: "Game not found".to_string(),
                },
            );
        }
    }

    /// Behandelt SpectateLeave
    fn handle_spectate_leave(&mut self) {
        self.spectator_rx = None;
        self.manager.unsubscribe_game(&self.user_id);
        self.manager.send_to_connection(
            self.id,
            ServerMessage::SpectateLeft { reason: None },
        );
        tracing::info!("User {} unsubscribed from spectating", self.user_id);
    }

    /// Konvertiert SpectatorUpdate zu ServerMessage
    fn spectator_update_to_message(&self, update: SpectatorUpdate) -> ServerMessage {
        ServerMessage::SpectateUpdate {
            player1_hand: update.player1_hand,
            player2_hand: update.player2_hand,
            player1_deck_count: update.player1_deck_count,
            player2_deck_count: update.player2_deck_count,
            player1_selected_card: update.player1_selected_card,
            player2_selected_card: update.player2_selected_card,
            player1_selected_trait: update.player1_selected_trait,
            player2_selected_trait: update.player2_selected_trait,
            phase: update.phase,
            player1_score: update.player1_score,
            player2_score: update.player2_score,
            current_turn: update.current_turn,
            battle_result: None,
        }
    }
}