use dashmap::{DashMap, DashSet};
use tokio::sync::{broadcast, mpsc, oneshot};
use tokio::time::Instant;
use uuid::Uuid;

use crate::actions::battle::BattleInfo;
use crate::messages::server::{QueuePlayerInfo, ServerMessage, SpectatorBattleResult};
use crate::models::card::Card;
use crate::models::game::GamePhase;

/// User-Daten (persistiert über Reconnects hinweg)
#[derive(Debug, Clone)]
pub struct UserState {
    pub user_id: String,
    pub username: String,
    pub avatar: Option<String>,
    pub auth_token: String,
    pub current_game: Option<String>,
    pub queue_status: Option<QueueEntry>,
    pub spectating: Option<String>,
}

/// Einzelne WebSocket-Verbindung (ephemeral)
pub struct Connection {
    pub id: Uuid,
    pub user_id: String,
    pub created_at: Instant,
    pub last_pong: Instant,
    pub sender: mpsc::UnboundedSender<ServerMessage>,
    pub close_signal: Option<oneshot::Sender<()>>,
}

/// Queue-Eintrag für Matchmaking
#[derive(Debug, Clone)]
pub struct QueueEntry {
    pub deck_id: i32,
    pub game_mode: String,
    pub joined_at: Instant,
}

/// Spectator-Update für Broadcasts
#[derive(Debug, Clone)]
pub struct SpectatorUpdate {
    pub player1_hand: Option<Vec<Card>>,
    pub player2_hand: Option<Vec<Card>>,
    pub player1_deck_count: Option<u32>,
    pub player2_deck_count: Option<u32>,
    pub player1_selected_card: Option<Card>,
    pub player2_selected_card: Option<Card>,
    pub player1_selected_trait: Option<String>,
    pub player2_selected_trait: Option<String>,
    pub phase: Option<GamePhase>,
    pub player1_score: Option<u32>,
    pub player2_score: Option<u32>,
    pub current_turn: Option<String>,
    pub game_ended: bool,
    pub battle_result: Option<SpectatorBattleResult>,
    pub special_used: Option<SpectatorSpecialUsed>,
}

/// Special usage info for spectators
#[derive(Debug, Clone)]
pub struct SpectatorSpecialUsed {
    pub special: String,
    pub player: String,
    pub card: Option<Card>,
    pub bonus: Option<u32>,
    pub destroyed_card: Option<Card>,
}

/// Match-Ergebnis wenn zwei Spieler zusammenkommen
#[derive(Debug)]
pub struct MatchResult {
    pub game_id: String,
    pub player1_id: String,
    pub player1_deck_id: i32,
    pub player2_id: String,
    pub player2_deck_id: i32,
    pub game_mode: String,
}

/// Ergebnis der Authentifizierung
#[derive(Debug)]
pub struct AuthResult {
    pub connection_id: Uuid,
    pub user_state: UserState,
    pub is_reconnect: bool,
}

/// Zentraler Connection Manager (ersetzt SessionManager, Lobby, SpectatorManager)
pub struct Manager {
    /// User-Daten: user_id → UserState
    pub users: DashMap<String, UserState>,
    /// Aktive Verbindungen: connection_id → Connection
    pub connections: DashMap<Uuid, Connection>,
    /// User zu Connections Mapping: user_id → [connection_ids]
    pub user_connections: DashMap<String, Vec<Uuid>>,
    /// Session Token Mapping: session_token → user_id (persistiert über Disconnects)
    pub session_tokens: DashMap<String, String>,
    /// Game Broadcasts: game_id → broadcast::Sender
    pub game_broadcasts: DashMap<String, broadcast::Sender<SpectatorUpdate>>,
    /// Matchmaking Queue: game_mode → [user_ids]
    pub queue: DashMap<String, Vec<String>>,
    /// Users currently in reconnection process (prevents disconnect timeout tasks)
    pub reconnecting_users: DashSet<String>,
}

impl Manager {
    pub fn new() -> Self {
        Self {
            users: DashMap::new(),
            connections: DashMap::new(),
            user_connections: DashMap::new(),
            session_tokens: DashMap::new(),
            game_broadcasts: DashMap::new(),
            queue: DashMap::new(),
            reconnecting_users: DashSet::new(),
        }
    }

    /// Mark a user as reconnecting (prevents disconnect timeout tasks)
    pub fn mark_reconnecting(&self, user_id: &str) {
        self.reconnecting_users.insert(user_id.to_string());
    }

    /// Clear the reconnecting flag for a user
    pub fn clear_reconnecting(&self, user_id: &str) {
        self.reconnecting_users.remove(user_id);
    }

    /// Check if a user is currently reconnecting
    pub fn is_reconnecting(&self, user_id: &str) -> bool {
        self.reconnecting_users.contains(user_id)
    }

    // ========== Connection Lifecycle ==========

    /// Authentifiziert einen User und erstellt eine neue Connection
    pub fn authenticate(
        &self,
        user_id: String,
        username: String,
        avatar: Option<String>,
        auth_token: String,
        sender: mpsc::UnboundedSender<ServerMessage>,
        close_signal: oneshot::Sender<()>,
    ) -> AuthResult {
        let conn_id = Uuid::new_v4();
        let now = Instant::now();

        // User existiert bereits? (Reconnect)
        let (user_state, is_reconnect) = if let Some(mut existing) = self.users.get_mut(&user_id) {
            // Update user data in case it changed (new JWT, updated profile)
            existing.username = username;
            existing.avatar = avatar;
            existing.auth_token = auth_token;
            (existing.clone(), true)
        } else {
            let state = UserState {
                user_id: user_id.clone(),
                username,
                avatar,
                auth_token,
                current_game: None,
                queue_status: None,
                spectating: None,
            };
            self.users.insert(user_id.clone(), state.clone());
            (state, false)
        };

        // Neue Connection erstellen
        let connection = Connection {
            id: conn_id,
            user_id: user_id.clone(),
            created_at: now,
            last_pong: now,
            sender,
            close_signal: Some(close_signal),
        };
        self.connections.insert(conn_id, connection);

        // User → Connection Mapping
        self.user_connections
            .entry(user_id)
            .or_default()
            .push(conn_id);

        AuthResult {
            connection_id: conn_id,
            user_state,
            is_reconnect,
        }
    }

    /// Authentifiziert und schließt alte Verbindungen (Single-Connection Mode)
    pub fn authenticate_single(
        &self,
        user_id: String,
        username: String,
        avatar: Option<String>,
        auth_token: String,
        sender: mpsc::UnboundedSender<ServerMessage>,
        close_signal: oneshot::Sender<()>,
    ) -> AuthResult {
        // Mark user as reconnecting to prevent disconnect timeout tasks
        self.mark_reconnecting(&user_id);

        // Alte Verbindungen schließen
        self.close_user_connections(&user_id);

        // Neue Verbindung erstellen
        let result = self.authenticate(user_id.clone(), username, avatar, auth_token, sender, close_signal);

        // Clear reconnecting flag after new connection is established
        self.clear_reconnecting(&user_id);

        result
    }

    /// Schließt alle Verbindungen eines Users
    pub fn close_user_connections(&self, user_id: &str) {
        if let Some((_, conn_ids)) = self.user_connections.remove(user_id) {
            for conn_id in conn_ids {
                if let Some((_, mut conn)) = self.connections.remove(&conn_id) {
                    // Close-Signal senden
                    if let Some(close_tx) = conn.close_signal.take() {
                        let _ = close_tx.send(());
                    }
                }
            }
        }
    }

    /// Entfernt eine einzelne Connection (bei Disconnect)
    pub fn remove_connection(&self, conn_id: Uuid) -> Option<String> {
        let conn = self.connections.remove(&conn_id)?;
        let user_id = conn.1.user_id.clone();

        // Aus User-Mapping entfernen
        if let Some(mut conn_ids) = self.user_connections.get_mut(&user_id) {
            conn_ids.retain(|id| *id != conn_id);

            // Letzte Verbindung des Users?
            if conn_ids.is_empty() {
                drop(conn_ids);
                self.user_connections.remove(&user_id);
                self.handle_user_fully_disconnected(&user_id);
            }
        }

        Some(user_id)
    }

    /// Wird aufgerufen wenn ein User keine Verbindungen mehr hat
    fn handle_user_fully_disconnected(&self, user_id: &str) {
        // Aus Queue entfernen (und Status broadcasten)
        let was_in_queue = self.is_in_queue(user_id);
        self.leave_queue(user_id);
        if was_in_queue {
            self.broadcast_queue_status();
        }

        // Spectating beenden
        if let Some(mut user) = self.users.get_mut(user_id) {
            user.spectating = None;
        }

        // Bei aktivem Spiel: User-State und Session-Tokens behalten für Reconnect
        // Bei keinem Spiel: User entfernen, aber Session-Tokens behalten für kurze Zeit
        // (ermöglicht schnellen Reconnect bei F5)
        if let Some(user) = self.users.get(user_id) {
            if user.current_game.is_none() {
                drop(user);
                self.users.remove(user_id);
                // Session-Tokens werden NICHT sofort gelöscht - der JWT-Fallback
                // im Reconnect-Handler ermöglicht Neuauthentifizierung
            }
        }
    }

    /// Aktualisiert last_pong für eine Connection
    pub fn update_pong(&self, conn_id: Uuid) {
        if let Some(mut conn) = self.connections.get_mut(&conn_id) {
            conn.last_pong = Instant::now();
        }
    }

    // ========== Session Token Management ==========

    /// Speichert eine Session-Token → User-ID Zuordnung
    pub fn store_session_token(&self, session_token: String, user_id: String) {
        self.session_tokens.insert(session_token, user_id);
    }

    /// Holt die User-ID für ein Session-Token
    pub fn get_user_id_by_session_token(&self, session_token: &str) -> Option<String> {
        self.session_tokens.get(session_token).map(|r| r.clone())
    }

    /// Entfernt alle Session-Tokens für einen User
    pub fn remove_session_tokens_for_user(&self, user_id: &str) {
        self.session_tokens.retain(|_, uid| uid != user_id);
    }

    // ========== User State ==========

    /// Holt den UserState für einen User
    pub fn get_user(&self, user_id: &str) -> Option<UserState> {
        self.users.get(user_id).map(|u| u.clone())
    }

    /// Aktualisiert den UserState
    pub fn update_user<F>(&self, user_id: &str, f: F)
    where
        F: FnOnce(&mut UserState),
    {
        if let Some(mut user) = self.users.get_mut(user_id) {
            f(&mut user);
        }
    }

    /// Setzt das aktuelle Spiel für einen User
    pub fn set_user_game(&self, user_id: &str, game_id: Option<String>) {
        self.update_user(user_id, |u| u.current_game = game_id);
    }

    /// Holt Username für einen User
    pub fn get_username(&self, user_id: &str) -> Option<String> {
        self.users.get(user_id).map(|u| u.username.clone())
    }

    /// Holt Avatar für einen User
    pub fn get_avatar(&self, user_id: &str) -> Option<String> {
        self.users.get(user_id).and_then(|u| u.avatar.clone())
    }

    // ========== Messaging ==========

    /// Sendet eine Nachricht an alle Verbindungen eines Users
    pub fn send_to_user(&self, user_id: &str, msg: ServerMessage) {
        if let Some(conn_ids) = self.user_connections.get(user_id) {
            for conn_id in conn_ids.iter() {
                if let Some(conn) = self.connections.get(conn_id) {
                    let _ = conn.sender.send(msg.clone());
                }
            }
        }
    }

    /// Sendet eine Nachricht an eine spezifische Connection
    pub fn send_to_connection(&self, conn_id: Uuid, msg: ServerMessage) {
        if let Some(conn) = self.connections.get(&conn_id) {
            let _ = conn.sender.send(msg);
        }
    }

    /// Broadcast an alle verbundenen User
    pub fn broadcast_all(&self, msg: ServerMessage) {
        for conn in self.connections.iter() {
            let _ = conn.sender.send(msg.clone());
        }
    }

    /// Prüft ob ein User verbunden ist
    pub fn is_user_connected(&self, user_id: &str) -> bool {
        self.user_connections
            .get(user_id)
            .map(|conns| !conns.is_empty())
            .unwrap_or(false)
    }

    /// Gibt alle verbundenen User-IDs zurück
    pub fn get_connected_user_ids(&self) -> Vec<String> {
        self.user_connections.iter().map(|e| e.key().clone()).collect()
    }

    // ========== Matchmaking Queue ==========

    /// Fügt einen User zur Queue hinzu, gibt Match zurück falls gefunden
    pub fn join_queue(&self, user_id: &str, deck_id: i32, game_mode: &str) -> Option<MatchResult> {
        // User-State aktualisieren
        self.update_user(user_id, |u| {
            u.queue_status = Some(QueueEntry {
                deck_id,
                game_mode: game_mode.to_string(),
                joined_at: Instant::now(),
            });
        });

        let mut queue = self.queue.entry(game_mode.to_string()).or_default();

        // Gibt es schon jemanden in der Queue (nicht wir selbst)?
        let opponent_idx = queue.iter().position(|id| id != user_id);

        if let Some(idx) = opponent_idx {
            let opponent_id = queue.remove(idx);

            // Queue-Status für beide entfernen
            let opponent_deck_id = self
                .users
                .get(&opponent_id)
                .and_then(|u| u.queue_status.as_ref().map(|q| q.deck_id))
                .unwrap_or(0);

            self.update_user(&opponent_id, |u| u.queue_status = None);
            self.update_user(user_id, |u| u.queue_status = None);

            let game_id = Uuid::new_v4().to_string();

            Some(MatchResult {
                game_id,
                player1_id: opponent_id,
                player1_deck_id: opponent_deck_id,
                player2_id: user_id.to_string(),
                player2_deck_id: deck_id,
                game_mode: game_mode.to_string(),
            })
        } else {
            // Zur Queue hinzufügen
            if !queue.contains(&user_id.to_string()) {
                queue.push(user_id.to_string());
            }
            None
        }
    }

    /// Entfernt einen User aus der Queue
    pub fn leave_queue(&self, user_id: &str) {
        // Aus allen Game-Mode Queues entfernen
        for mut queue in self.queue.iter_mut() {
            queue.retain(|id| id != user_id);
        }

        // User-State aktualisieren
        self.update_user(user_id, |u| u.queue_status = None);
    }

    /// Prüft ob ein User in der Queue ist
    pub fn is_in_queue(&self, user_id: &str) -> bool {
        self.users
            .get(user_id)
            .map(|u| u.queue_status.is_some())
            .unwrap_or(false)
    }

    /// Gibt alle Spieler in der Queue zurück
    pub fn get_queue_players(&self) -> Vec<QueuePlayerInfo> {
        let mut players = Vec::new();

        for user_ref in self.users.iter() {
            if let Some(ref queue_entry) = user_ref.queue_status {
                players.push(QueuePlayerInfo {
                    player_id: user_ref.user_id.clone(),
                    username: user_ref.username.clone(),
                    avatar: user_ref.avatar.clone(),
                    game_mode: queue_entry.game_mode.clone(),
                });
            }
        }

        players
    }

    /// Broadcast aktuelle Queue-Status an alle verbundenen User
    pub fn broadcast_queue_status(&self) {
        let players = self.get_queue_players();
        self.broadcast_all(ServerMessage::QueueStatus { players });
    }

    // ========== Spectating ==========

    /// Erstellt einen Broadcast-Channel für ein Spiel
    pub fn create_game_broadcast(&self, game_id: &str) -> broadcast::Sender<SpectatorUpdate> {
        let (tx, _) = broadcast::channel(64);
        self.game_broadcasts.insert(game_id.to_string(), tx.clone());
        tx
    }

    /// Entfernt den Broadcast-Channel für ein Spiel
    pub fn remove_game_broadcast(&self, game_id: &str) {
        self.game_broadcasts.remove(game_id);
    }

    /// Subscribed einen User zu Game-Updates
    pub fn subscribe_game(&self, user_id: &str, game_id: &str) -> Option<broadcast::Receiver<SpectatorUpdate>> {
        // User-State aktualisieren
        self.update_user(user_id, |u| u.spectating = Some(game_id.to_string()));

        // Receiver erstellen
        self.game_broadcasts.get(game_id).map(|tx| tx.subscribe())
    }

    /// Unsubscribed einen User von Game-Updates
    pub fn unsubscribe_game(&self, user_id: &str) {
        self.update_user(user_id, |u| u.spectating = None);
    }

    /// Sendet ein Update an alle Spectators eines Spiels
    pub fn broadcast_game(&self, game_id: &str, update: SpectatorUpdate) {
        if let Some(tx) = self.game_broadcasts.get(game_id) {
            let _ = tx.send(update);
        }
    }

    /// Sendet Battle-Result an alle Spectators eines Spiels
    pub fn broadcast_battle_result(&self, game_id: &str, info: &BattleInfo) {
        let update = SpectatorUpdate {
            player1_hand: None,
            player2_hand: None,
            player1_deck_count: None,
            player2_deck_count: None,
            player1_selected_card: None,
            player2_selected_card: None,
            player1_selected_trait: None,
            player2_selected_trait: None,
            phase: None,
            player1_score: Some(info.player1_score),
            player2_score: Some(info.player2_score),
            current_turn: None,
            game_ended: false,
            battle_result: Some(SpectatorBattleResult {
                winner: info.winner.clone(),
                trait_used: info.trait_used.clone(),
                player1_value: info.player1_value,
                player2_value: info.player2_value,
            }),
            special_used: None,
        };
        self.broadcast_game(game_id, update);
    }

    /// Gibt die Anzahl der Spectators für ein Spiel zurück
    pub fn get_spectator_count(&self, game_id: &str) -> usize {
        self.game_broadcasts
            .get(game_id)
            .map(|tx| tx.receiver_count())
            .unwrap_or(0)
    }

    // ========== Game Helpers ==========

    /// Gibt die Opponent-ID zurück für einen Spieler in einem Spiel
    pub fn get_opponent_id(&self, user_id: &str, game_id: &str) -> Option<String> {
        for user in self.users.iter() {
            if user.user_id != user_id && user.current_game.as_deref() == Some(game_id) {
                return Some(user.user_id.clone());
            }
        }
        None
    }

    /// Prüft ob ein User in einem Spiel ist
    pub fn get_user_game(&self, user_id: &str) -> Option<String> {
        self.users.get(user_id).and_then(|u| u.current_game.clone())
    }
}

impl Default for Manager {
    fn default() -> Self {
        Self::new()
    }
}