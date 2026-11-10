//! Integrationstests: echter Server, echte WebSocket-Clients, Fake-Daten statt pr0data.

use std::net::SocketAddr;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use async_trait::async_trait;
use futures::{SinkExt, StreamExt};
use serde_json::{Value, json};
use tokio::net::TcpStream;
use tokio_tungstenite::tungstenite::Message;
use tokio_tungstenite::{MaybeTlsStream, WebSocketStream};

use pr0_arena::api::ApiError;
use pr0_arena::api::types::GameResult;
use pr0_arena::auth::JwtValidator;
use pr0_arena::config::{Config, Secret};
use pr0_arena::data::{DataSource, OwnedCard};
use pr0_arena::engine::Stat;
use pr0_arena::hub::Hub;
use pr0_arena::session::SessionSigner;
use pr0_arena::settings::SettingsStore;
use pr0_arena::{App, router};

const ISSUER: &str = "http://test";
const JWT_SECRET: &str = "test-jwt-secret";

// ==================== Fake-pr0data ====================
// pr0data liefert nur noch Sammlungen (und einmalig alte Decks und Ergebnisse zur Übernahme).

#[derive(Default)]
struct FakeData {
    /// Bisherige Historie „bei pr0data“ (nur für die einmalige Übernahme)
    /// Zugriff auf den Server (Ergebnis-DB) für die Tests
    hub: std::sync::OnceLock<Arc<Hub>>,
    /// Exemplare, die Spieler inzwischen abgegeben haben (fehlen in der Sammlung)
    gone: Mutex<Vec<i64>>,
    /// Sammlung dieses Users laden stürzt ab (Programmfehler beim Spielstart nachstellen)
    panic_for: Mutex<Option<i64>>,
}

/// Sammlung von User u:
/// - Exemplare u*100+0..5 für den Deck-Editor (Basiskarten 0..4, Exemplar 4 = zweite Variante von Basis 0)
/// - Exemplare u*100+10..22 mit Werten: das alte Deck u*10 bei pr0data (12 Karten)
fn collection(user_id: i64) -> Vec<OwnedCard> {
    let editor = (0..5).map(|i| OwnedCard {
        id: user_id * 100 + i,
        base_card_id: i % 4,
        name: format!("Karte {}", i % 4),
        variant: None,
        image_url: String::new(),
        set: None,
        stats: Vec::new(),
    });
    let playable = (10..22).map(|i| {
        let base = user_id * 1000 + i;
        OwnedCard {
            id: user_id * 100 + i,
            base_card_id: base,
            name: format!("Karte {base}"),
            variant: None,
            image_url: String::new(),
            set: None,
            stats: ["Reputation", "Diplomatie"]
                .iter()
                .enumerate()
                .map(|(k, n)| Stat { name: n.to_string(), value: ((i * 31 + user_id * 7 + k as i64 * 13) % 100) as u32 })
                .collect(),
        }
    });
    editor.chain(playable).collect()
}

#[async_trait]
impl DataSource for FakeData {
    async fn user_cards(&self, user_id: i64) -> Result<Vec<OwnedCard>, ApiError> {
        if *self.panic_for.lock().unwrap() == Some(user_id) {
            panic!("Test: Absturz beim Laden der Sammlung von {user_id}");
        }
        let gone = self.gone.lock().unwrap().clone();
        Ok(collection(user_id).into_iter().filter(|c| !gone.contains(&c.id)).collect())
    }
}

// ==================== Server + Client ====================

fn config(disconnect_grace: Duration) -> Config {
    config_with(disconnect_grace, Duration::ZERO)
}

fn config_with(disconnect_grace: Duration, expensive_cooldown: Duration) -> Config {
    Config {
        host: "127.0.0.1".into(),
        port: 0,
        api_base_url: ISSUER.into(),
        api_issuer: ISSUER.into(),
        allowed_origin: None,
        ping_interval: Duration::from_secs(20),
        pong_timeout: Duration::from_secs(45),
        session_ttl: Duration::from_secs(3600),
        disconnect_grace,
        idle_timeout: Duration::from_secs(600),
        bot_delay: Duration::from_millis(5),
        expensive_cooldown,
        dev_panel: false,
        assets_dir: None,
        data_dir: None,
        testadmin_url: None,
        cards_dir: None,
    }
}

async fn start(disconnect_grace: Duration) -> (SocketAddr, Arc<FakeData>) {
    start_with(config(disconnect_grace)).await
}

async fn start_with(cfg: Config) -> (SocketAddr, Arc<FakeData>) {
    start_with_overrides(cfg, json!({})).await
}

/// Mit Dev-Panel-Einstellungen (Format wie `settings.toml`)
async fn start_with_overrides(cfg: Config, overrides: Value) -> (SocketAddr, Arc<FakeData>) {
    let data = Arc::new(FakeData::default());
    let settings = Arc::new(SettingsStore::new(None).unwrap());
    settings.set_overrides(overrides).unwrap();
    let hub = Hub::new(data.clone(), settings, cfg);
    // Anna (1) und Bert (2) haben je ein Deck: ID = User × 10, Karten 10–21 ihrer Sammlung
    for (user, name) in [(1i64, "Anna"), (2, "Bert")] {
        let deck = pr0_arena::deck_store::LegacyDeck {
            id: user * 10,
            name: format!("Deck von {user}"),
            card_ids: (10..22).map(|i| user * 100 + i).collect(),
        };
        hub.decks.import(user, (name, ""), &[deck]).unwrap();
    }
    let _ = data.hub.set(hub.clone());
    let app = Arc::new(App {
        hub,
        jwt: JwtValidator::new(JWT_SECRET, ISSUER.into(), ISSUER.into()),
        sessions: SessionSigner::new(&Secret::new(JWT_SECRET)),
        admin_token: Secret::new("admin"),
        export_api_key: Some(Secret::new("export-key")),
    });
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move { axum::serve(listener, router(app)).await.unwrap() });
    (addr, data)
}

fn jwt(user_id: i64, name: &str) -> String {
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs() as i64;
    let claims = json!({
        "user": { "user_id": user_id, "username": name, "avatar": "", "token": "user-api-token" },
        "roles": ["user"], "iss": ISSUER, "aud": ISSUER, "iat": now, "nbf": now, "exp": now + 3600
    });
    jsonwebtoken::encode(&Default::default(), &claims, &jsonwebtoken::EncodingKey::from_secret(JWT_SECRET.as_bytes())).unwrap()
}

struct Client {
    ws: WebSocketStream<MaybeTlsStream<TcpStream>>,
    /// zuletzt gesehene Spielversion → Versionen dürfen nie sinken
    version: u64,
    acted_on: u64,
    game: Option<Value>,
    closed: bool,
    /// zuletzt erhaltenes `rewards` (kommt kurz nach `game_closed`)
    rewards: Option<Value>,
}

impl Client {
    async fn connect(addr: SocketAddr, first: Value) -> Self {
        let (ws, _) = tokio_tungstenite::connect_async(format!("ws://{addr}/ws")).await.unwrap();
        let mut c = Client { ws, version: 0, acted_on: 0, game: None, closed: false, rewards: None };
        c.send(first).await;
        c
    }

    async fn login(addr: SocketAddr, user_id: i64, name: &str) -> (Self, Value) {
        let mut c = Self::connect(addr, json!({ "type": "authenticate", "token": jwt(user_id, name) })).await;
        let session = c.expect("session").await;
        (c, session)
    }

    async fn send(&mut self, msg: Value) {
        self.ws.send(Message::Text(msg.to_string())).await.unwrap();
    }

    async fn recv(&mut self, wait: Duration) -> Option<Value> {
        loop {
            match tokio::time::timeout(wait, self.ws.next()).await {
                Err(_) => return None,
                Ok(Some(Ok(Message::Text(t)))) => {
                    let v: Value = serde_json::from_str(&t).unwrap();
                    self.observe(&v);
                    return Some(v);
                }
                Ok(Some(Ok(_))) => continue,
                Ok(_) => return None,
            }
        }
    }

    /// Prüft Invarianten an jeder Spielnachricht.
    fn observe(&mut self, v: &Value) {
        match v["type"].as_str() {
            Some("game") => {
                let version = v["version"].as_u64().unwrap();
                assert!(version >= self.version, "Version gesunken: {} → {version}", self.version);
                self.version = version;
                let view = &v["view"];
                if let Some(me) = view["you"].as_u64() {
                    let opp = 1 - me as usize;
                    assert!(view["players"][opp]["hand"].is_null(), "Gegnerhand sichtbar: {view}");
                }
                self.game = Some(v.clone());
            }
            Some("game_closed") => self.closed = true,
            Some("rewards") => self.rewards = Some(v.clone()),
            _ => {}
        }
    }

    async fn expect(&mut self, kind: &str) -> Value {
        loop {
            let v = self.recv(Duration::from_secs(5)).await.unwrap_or_else(|| panic!("keine Nachricht „{kind}“ erhalten"));
            if v["type"] == kind {
                return v;
            }
            assert_ne!(v["type"], "error", "unerwarteter Fehler beim Warten auf {kind}: {v}");
        }
    }

    /// Eigenes Konto ohne Anzeigenamen: `nick_required` abwarten, Namen wählen, `session` zurückgeben
    async fn choose_nick(&mut self, nick: &str) -> Value {
        assert!(self.expect("nick_required").await["session"].is_string());
        self.send(json!({ "type": "set_nick", "nick": nick })).await;
        self.expect("session").await
    }

    /// Nächste Nachricht, egal welche (auch Fehler)
    async fn expect_any(&mut self) -> Value {
        self.recv(Duration::from_secs(5)).await.expect("keine Nachricht erhalten")
    }

    /// Nächstes `game`, das die Bedingung erfüllt.
    async fn expect_game(&mut self, cond: impl Fn(&Value) -> bool) -> Value {
        loop {
            let v = self.expect("game").await;
            if cond(&v) {
                return v;
            }
        }
    }

    /// Handelt, wenn die aktuelle View eine Aktion erlaubt (einmal pro Version).
    async fn act_if_possible(&mut self) {
        let Some(game) = &self.game else { return };
        if self.acted_on >= self.version {
            return;
        }
        if let Some(action) = choose(&game["view"]) {
            self.acted_on = self.version;
            self.send(json!({ "type": "action", "action": action })).await;
        }
    }
}

/// Einfache Strategie auf Basis der View (wie ein Frontend es tun würde).
fn choose(view: &Value) -> Option<Value> {
    let allowed = view["allowed"].as_array()?.first()?;
    let me = view["you"].as_u64()? as usize;
    let hand = view["players"][me]["hand"].as_array()?;
    Some(match allowed["kind"].as_str()? {
        "mulligan" => json!({ "kind": "mulligan", "card_ids": [] }),
        "attack" => {
            let id = &allowed["card_ids"][0];
            let card = hand.iter().find(|c| &c["id"] == id)?;
            json!({ "kind": "attack", "card_id": id, "stat": card["stats"][0]["name"] })
        }
        "defend" => json!({ "kind": "defend", "card_id": allowed["card_ids"][0] }),
        "choose_stat" => json!({ "kind": "choose_stat", "stat": allowed["stats"][0] }),
        _ => return None,
    })
}

async fn wait_for_result(data: &FakeData) -> GameResult {
    let hub = data.hub.get().expect("Server läuft");
    for _ in 0..100 {
        if let Some(r) = hub.results.all().unwrap().pop() {
            return r;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    panic!("kein Ergebnis gespeichert");
}

// ==================== Tests ====================

#[tokio::test]
async fn pvp_classic_plays_to_the_end_and_reports_result() {
    let (addr, data) = start(Duration::from_secs(60)).await;
    let (mut a, session) = Client::login(addr, 1, "Anna").await;
    assert_eq!(session["decks"][0]["id"], 10);
    assert!(session["modes"].as_array().unwrap().iter().any(|m| m["id"] == "classic"));
    let (mut b, _) = Client::login(addr, 2, "Bert").await;

    a.send(json!({ "type": "queue_join", "mode": "classic", "deck_id": 10 })).await;
    a.expect("queued").await;
    b.send(json!({ "type": "queue_join", "mode": "classic", "deck_id": 20 })).await;
    a.expect("game").await;
    b.expect("game").await;

    let mut rounds = 0;
    while !(a.closed && b.closed) {
        rounds += 1;
        assert!(rounds < 2_000, "Spiel endet nicht");
        for c in [&mut a, &mut b] {
            c.act_if_possible().await;
            while let Some(v) = c.recv(Duration::from_millis(30)).await {
                assert_ne!(v["type"], "error", "Fehler im Spiel: {v}");
            }
        }
    }

    let final_view = &a.game.as_ref().unwrap()["view"];
    let outcome = &final_view["outcome"];
    assert!(!outcome.is_null(), "Spiel ohne Ergebnis geschlossen");
    assert_eq!(final_view["outcome"], b.game.as_ref().unwrap()["view"]["outcome"], "beide sehen dasselbe Ergebnis");

    if !outcome["winner"].is_null() {
        let r = wait_for_result(&data).await;
        assert_eq!(r.gamemode, "classic");
        assert_eq!(r.pvp_flag, 1);
        assert!(r.winner_points > r.loser_points);
        assert!(!r.data.as_ref().unwrap().is_empty(), "Rundenprotokoll fehlt");
    }
}

#[tokio::test]
async fn resume_after_disconnect_restores_game_and_forfeit_ends_it() {
    let (addr, data) = start(Duration::from_secs(60)).await;
    let (mut a, session) = Client::login(addr, 1, "Anna").await;
    a.send(json!({ "type": "queue_join", "mode": "classic", "deck_id": 10, "vs_bot": true })).await;
    let game = a.expect("game").await;
    let game_id = game["game_id"].clone();
    assert_eq!(game["players"][1]["bot"], true);
    drop(a);

    // Neue Verbindung nur mit Session-ID (kein JWT)
    let mut a2 = Client::connect(addr, json!({ "type": "resume", "session": session["session"] })).await;
    let s2 = a2.expect("session").await;
    assert_eq!(s2["game_id"], game_id, "Session nennt das laufende Spiel");
    let restored = a2.expect_game(|g| g["players"][0]["connected"] == true).await;
    assert_eq!(restored["game_id"], game_id, "dasselbe Spiel wiederhergestellt");

    a2.send(json!({ "type": "forfeit" })).await;
    let end = a2.expect_game(|g| !g["view"]["outcome"].is_null()).await;
    assert_eq!(end["view"]["outcome"]["reason"], "forfeit");
    assert_eq!(end["view"]["outcome"]["winner"], 1);
    a2.expect("game_closed").await;

    let r = wait_for_result(&data).await;
    // KI spielt Berts Deck (das einzige andere) und tritt unter seiner ID an
    assert_eq!((r.winner_id, r.loser_id, r.pvp_flag, r.human_id), (2, 1, 0, Some(1)));
}

#[tokio::test]
async fn disconnected_player_loses_after_grace_period() {
    let (addr, data) = start(Duration::from_millis(300)).await;
    let (mut a, _) = Client::login(addr, 1, "Anna").await;
    let (mut b, _) = Client::login(addr, 2, "Bert").await;
    a.send(json!({ "type": "queue_join", "mode": "supertrumpf", "deck_id": 10 })).await;
    a.expect("queued").await;
    b.send(json!({ "type": "queue_join", "mode": "supertrumpf", "deck_id": 20 })).await;
    let start = b.expect("game").await;
    let b_seat = start["view"]["you"].as_u64().unwrap() as usize;
    drop(b);

    let warn = a.expect_game(|g| g["players"][b_seat]["connected"] == false).await;
    assert!(warn["players"][b_seat]["forfeits_in"].is_u64(), "Countdown fehlt");
    let end = a.expect_game(|g| !g["view"]["outcome"].is_null()).await;
    assert_eq!(end["view"]["outcome"]["reason"], "disconnect");
    assert_eq!(end["view"]["outcome"]["winner"], 1 - b_seat as u64);
    assert_eq!(wait_for_result(&data).await.winner_id, 1);
}

#[tokio::test]
async fn spectator_sees_both_hands_players_do_not() {
    let (addr, _) = start(Duration::from_secs(60)).await;
    let (mut a, _) = Client::login(addr, 1, "Anna").await;
    let (mut b, _) = Client::login(addr, 2, "Bert").await;
    let (mut s, _) = Client::login(addr, 3, "Zoe").await;
    a.send(json!({ "type": "queue_join", "mode": "classic", "deck_id": 10 })).await;
    a.expect("queued").await;
    b.send(json!({ "type": "queue_join", "mode": "classic", "deck_id": 20 })).await;
    let game = a.expect("game").await;

    let lobby = loop {
        let l = s.expect("lobby").await;
        if !l["games"].as_array().unwrap().is_empty() {
            break l;
        }
    };
    assert_eq!(lobby["games"][0]["game_id"], game["game_id"]);

    s.send(json!({ "type": "spectate", "game_id": game["game_id"] })).await;
    let view = s.expect("game").await;
    assert!(view["view"]["you"].is_null());
    assert!(view["view"]["players"][0]["hand"].is_array());
    assert!(view["view"]["players"][1]["hand"].is_array());
    assert!(view["view"]["allowed"].as_array().unwrap().is_empty());

    // Zuschauer darf nicht mitspielen
    s.send(json!({ "type": "action", "action": { "kind": "mulligan", "card_ids": [] } })).await;
    assert_eq!(s.expect("error").await["message"], "Du bist in keinem Spiel");
}

#[tokio::test]
async fn foreign_deck_is_rejected() {
    let (addr, _) = start(Duration::from_secs(60)).await;
    let (mut a, _) = Client::login(addr, 1, "Anna").await;
    a.send(json!({ "type": "queue_join", "mode": "classic", "deck_id": 20, "vs_bot": true })).await;
    let err = a.expect("error").await;
    assert!(err["message"].as_str().unwrap().contains("gehört dir nicht"), "{err}");
    // danach darf man normal weiterspielen
    a.send(json!({ "type": "queue_join", "mode": "classic", "deck_id": 10, "vs_bot": true })).await;
    a.expect("game").await;
}

#[tokio::test]
async fn invalid_token_and_unknown_session_are_rejected() {
    let (addr, _) = start(Duration::from_secs(60)).await;
    let mut c = Client::connect(addr, json!({ "type": "authenticate", "token": "kaputt" })).await;
    assert!(c.expect("error").await["message"].as_str().unwrap().contains("Anmeldung fehlgeschlagen"));
    let mut c = Client::connect(addr, json!({ "type": "resume", "session": "gibtsnicht" })).await;
    assert!(c.expect("error").await["message"].as_str().unwrap().contains("Sitzung abgelaufen"));
}

#[tokio::test]
async fn second_login_replaces_first_connection() {
    let (addr, _) = start(Duration::from_secs(60)).await;
    let (mut first, _) = Client::login(addr, 1, "Anna").await;
    let (_second, _) = Client::login(addr, 1, "Anna").await;
    first.expect("replaced").await;
}

#[tokio::test]
async fn history_shows_only_own_games_not_bot_games_with_own_deck() {
    let (addr, data) = start(Duration::from_secs(60)).await;
    let result = |winner, loser, pvp, human| GameResult {
        id: None,
        winner_id: winner,
        winner_username: None,
        winner_avatar: None,
        loser_id: loser,
        loser_username: None,
        loser_avatar: None,
        winner_points: 5,
        loser_points: 1,
        fought_at: None,
        winner_deck_id: 0,
        loser_deck_id: 0,
        gamemode: "classic".into(),
        pvp_flag: pvp,
        human_id: human,
        data: None,
    };
    {
        let r = &data.hub.get().unwrap().results;
        r.insert(&result(1, 2, 1, None)).unwrap(); // PvP: User 1 gegen 2
        r.insert(&result(1, 99, 0, Some(1))).unwrap(); // User 1 gegen KI
        r.insert(&result(2, 1, 0, Some(2))).unwrap(); // User 2 gegen KI mit Deck von User 1 → nicht User 1s Spiel
    }
    let (mut c, _) = Client::login(addr, 1, "Anna").await;
    c.send(json!({ "type": "get_history" })).await;
    let h = c.expect("history").await;
    assert_eq!(h["matches"].as_array().unwrap().len(), 2, "{h}");
}

#[tokio::test]
async fn deck_editor_create_edit_delete_with_ownership_checks() {
    let (addr, data) = start(Duration::from_secs(60)).await;
    let (mut a, _) = Client::login(addr, 1, "Anna").await;

    // Deck 20 gehört Bert (wird bei seinem ersten Login übernommen)
    let (_b, _) = Client::login(addr, 2, "Bert").await;
    a.send(json!({ "type": "get_collection" })).await;
    assert_eq!(a.expect("collection").await["cards"].as_array().unwrap().len(), 17);

    // Neues Deck
    a.send(json!({ "type": "save_deck", "deck_id": null, "name": " Neu ", "card_ids": [100, 101, 102] })).await;
    let id = a.expect("deck_saved").await["deck_id"].as_i64().unwrap();
    let decks = a.expect("decks").await;
    assert!(decks["decks"].as_array().unwrap().iter().any(|d| d["id"] == id && d["name"] == "Neu"));

    // Laden + ändern
    a.send(json!({ "type": "get_deck", "deck_id": id })).await;
    assert_eq!(a.expect("deck").await["deck"]["card_ids"], json!([100, 101, 102]));
    a.send(json!({ "type": "save_deck", "deck_id": id, "name": "Neu", "card_ids": [103] })).await;
    a.expect("deck_saved").await;

    // Regeln
    a.send(json!({ "type": "save_deck", "deck_id": null, "name": "X", "card_ids": [100, 104] })).await;
    assert!(a.expect("error").await["message"].as_str().unwrap().contains("Variante"));
    a.send(json!({ "type": "save_deck", "deck_id": null, "name": "X", "card_ids": [200] })).await;
    assert!(a.expect("error").await["message"].as_str().unwrap().contains("Sammlung"));

    // Fremde Decks: weder ansehen, ändern noch löschen (Deck 20 gehört User 2)
    for msg in [
        json!({ "type": "get_deck", "deck_id": 20 }),
        json!({ "type": "save_deck", "deck_id": 20, "name": "Meins", "card_ids": [100] }),
        json!({ "type": "delete_deck", "deck_id": 20 }),
    ] {
        a.send(msg).await;
        assert_eq!(a.expect("error").await["message"], "Dieses Deck gehört dir nicht");
    }
    let hub = data.hub.get().unwrap();
    assert_eq!(hub.decks.get(20).unwrap().map(|d| d.user_id), Some(2), "fremdes Deck darf nicht gelöscht werden");

    // Eigenes löschen
    a.send(json!({ "type": "delete_deck", "deck_id": id })).await;
    assert_eq!(a.expect("deck_deleted").await["deck_id"], id);
    let decks = a.expect("decks").await;
    assert!(!decks["decks"].as_array().unwrap().iter().any(|d| d["id"] == id));
}

#[tokio::test]
async fn session_survives_server_restart() {
    // Server 1: anmelden, Sitzung merken
    let (addr1, _) = start(Duration::from_secs(60)).await;
    let (_a, session) = Client::login(addr1, 1, "Anna").await;
    // Server 2 (frischer Speicher, gleiches Secret) akzeptiert die Sitzung
    let (addr2, _) = start(Duration::from_secs(60)).await;
    let mut c = Client::connect(addr2, json!({ "type": "resume", "session": session["session"] })).await;
    let s = c.expect("session").await;
    assert_eq!(s["user"]["name"], "Anna");
    // Das erneuerte Token ist selbst wieder gültig
    let mut c2 = Client::connect(addr2, json!({ "type": "resume", "session": s["session"] })).await;
    c2.expect("session").await;
}

#[tokio::test]
async fn bot_plays_as_the_deck_owner() {
    let (addr, data) = start(Duration::from_secs(60)).await;
    // ein anderer Spieler hat ein Deck (sonst spielt die KI ein Zufallsdeck aus bekannten Karten)
    let legacy = pr0_arena::deck_store::LegacyDeck { id: 990, name: "Botdeck".into(), card_ids: (10..22).map(|i| 9900 + i).collect() };
    data.hub.get().unwrap().decks.import(99, ("Botbesitzer", ""), &[legacy]).unwrap();
    // Berts Deck entfernen, damit nur das Deck von „Botbesitzer“ in Frage kommt
    assert!(data.hub.get().unwrap().decks.delete(2, 20).unwrap());
    let (mut a, _) = Client::login(addr, 1, "Anna").await;
    a.send(json!({ "type": "queue_join", "mode": "classic", "deck_id": 10, "vs_bot": true })).await;
    let g = a.expect("game").await;
    // die KI tritt als Besitzer des Decks an (als KI markiert)
    assert_eq!(g["players"][1]["name"], "Botbesitzer");
    assert_eq!(g["players"][1]["bot"], true);
    assert_eq!(g["players"][1]["deck_owner"], "Botbesitzer");
}

#[tokio::test]
async fn crash_while_starting_a_game_frees_the_player() {
    let (addr, data) = start(Duration::from_secs(60)).await;
    // Die KI spielt Berts Deck – Berts Sammlung zu laden stürzt ab (mitten im Spielstart)
    *data.panic_for.lock().unwrap() = Some(2);
    let (mut a, _) = Client::login(addr, 1, "Anna").await;
    a.send(json!({ "type": "queue_join", "mode": "classic", "deck_id": 10, "vs_bot": true })).await;
    let err = a.expect("error").await;
    assert_eq!(err["code"], "game_start_failed", "{err}");
    // danach sofort wieder spielbar (früher: „already_in_game“ bis zum Neustart)
    *data.panic_for.lock().unwrap() = None;
    a.send(json!({ "type": "queue_join", "mode": "classic", "deck_id": 10, "vs_bot": true })).await;
    a.expect("game").await;
}

#[tokio::test]
async fn expensive_requests_are_spaced_not_rejected() {
    let cooldown = Duration::from_millis(400);
    let (addr, _) = start_with(config_with(Duration::from_secs(60), cooldown)).await;
    let (mut a, _) = Client::login(addr, 1, "Anna").await;
    let started = std::time::Instant::now();
    a.send(json!({ "type": "get_history" })).await;
    a.send(json!({ "type": "get_leaderboard" })).await;
    a.expect("history").await;
    a.expect("leaderboard").await; // kein „Bitte kurz warten“ dazwischen
    assert!(started.elapsed() >= cooldown, "die zweite Anfrage wartet die Drossel ab");
}

#[tokio::test]
async fn oversized_messages_are_rejected_unless_they_carry_images() {
    let (addr, _) = start(Duration::from_secs(60)).await;
    let (mut a, _) = Client::login(addr, 1, "Anna").await;
    a.send(json!({ "type": "report", "category": "bug", "text": "x".repeat(20_000) })).await;
    assert_eq!(a.expect("error").await["code"], "invalid_message", "nur Text: Größengrenze gilt");
}

#[tokio::test]
async fn saving_a_deck_does_not_block_joining_but_join_spam_is_throttled() {
    let (addr, _) = start_with(config_with(Duration::from_secs(60), Duration::from_secs(5))).await;
    let (mut a, _) = Client::login(addr, 1, "Anna").await;
    // teure Anfrage direkt vor dem Anmelden (wie Deck speichern → sofort spielen)
    a.send(json!({ "type": "get_history" })).await;
    a.expect("history").await;
    a.send(json!({ "type": "queue_join", "mode": "classic", "deck_id": 10 })).await;
    a.expect("queued").await;
    // gleich nochmal anmelden: eigene Drossel greift
    a.send(json!({ "type": "queue_join", "mode": "classic", "deck_id": 10 })).await;
    assert_eq!(a.expect("error").await["code"], "please_wait");
}

#[tokio::test]
async fn deck_breaking_the_size_rule_cannot_queue_and_gets_a_hint() {
    // Fake-Decks haben 12 Karten
    let (addr, _) = start_with_overrides(config(Duration::from_secs(60)), json!({ "decks": { "exact_cards": 15 } })).await;
    let (mut a, session) = Client::login(addr, 1, "Anna").await;
    assert_eq!(session["deck_rules"]["exact_cards"], 15, "Regeln kommen mit der Session");

    a.send(json!({ "type": "check_deck", "deck_id": 10 })).await;
    let check = a.expect("deck_check").await;
    assert_eq!((check["deck_id"].as_i64(), check["problem"]["code"].as_str()), (Some(10), Some("deck_size_exact")), "{check}");
    assert_eq!(check["problem"]["params"]["count"], "12");

    tokio::time::sleep(Duration::from_millis(50)).await;
    a.send(json!({ "type": "queue_join", "mode": "classic", "deck_id": 10, "vs_bot": true })).await;
    let check = a.expect("deck_check").await;
    assert_eq!(check["problem"]["code"], "deck_size_exact");
    let err = a.expect("error").await;
    assert_eq!(err["code"], "deck_size_exact", "{err}");
    assert!(a.recv(Duration::from_millis(300)).await.is_none_or(|m| m["type"] != "game"), "kein Spiel gestartet");
}

#[tokio::test]
async fn deck_matching_the_rules_checks_ok() {
    let (addr, _) = start_with_overrides(config(Duration::from_secs(60)), json!({ "decks": { "min_cards": 10, "max_cards": 12 } })).await;
    let (mut a, _) = Client::login(addr, 1, "Anna").await;
    a.send(json!({ "type": "check_deck", "deck_id": 10 })).await;
    let check = a.expect("deck_check").await;
    assert!(check["problem"].is_null(), "{check}");
}

#[tokio::test]
async fn missed_turn_is_autoplayed_with_short_timer_until_player_acts_again() {
    let o = json!({ "turn_timer": { "seconds": 2, "missed_seconds": 1 } });
    let (addr, _) = start_with_overrides(config(Duration::from_secs(60)), o).await;
    let (mut a, _) = Client::login(addr, 1, "Anna").await;
    a.send(json!({ "type": "queue_join", "mode": "classic", "deck_id": 10, "vs_bot": true })).await;

    let start = a.expect_game(|g| !g["players"][0]["turn_timer"].is_null()).await;
    assert_eq!(start["players"][0]["turn_timer"]["total_ms"], 2000);
    assert_eq!(start["players"][0]["turn_timer"]["missed"], false);
    assert!(start["players"][1]["turn_timer"].is_null(), "KI hat keinen Timer");

    // Nichts tun → KI spielt für Anna, danach nur noch die kurze Zeit
    let short = a.expect_game(|g| g["players"][0]["turn_timer"]["missed"] == true).await;
    assert_eq!(short["players"][0]["turn_timer"]["total_ms"], 1000);
    assert!(short["version"].as_u64() > start["version"].as_u64());

    // Wieder selbst handeln → beim nächsten Zug wieder volle Zeit
    let action = choose(&short["view"]).expect("Anna muss handeln");
    a.send(json!({ "type": "action", "action": action })).await;
    let back = a.expect_game(|g| g["players"][0]["turn_timer"]["missed"] == false && !g["players"][0]["turn_timer"].is_null()).await;
    assert_eq!(back["players"][0]["turn_timer"]["total_ms"], 2000);
}

#[tokio::test]
async fn turn_timer_can_be_disabled_via_settings() {
    let o = json!({ "turn_timer": { "enabled": false } });
    let (addr, _) = start_with_overrides(config(Duration::from_secs(60)), o).await;
    let (mut a, _) = Client::login(addr, 1, "Anna").await;
    a.send(json!({ "type": "queue_join", "mode": "classic", "deck_id": 10, "vs_bot": true })).await;
    let g = a.expect_game(|g| !g["view"]["allowed"].as_array().unwrap().is_empty()).await;
    assert!(g["players"][0]["turn_timer"].is_null(), "Timer ist aus: {}", g["players"][0]);
}

#[tokio::test]
async fn results_are_stored_locally_and_exported_with_key() {
    let (addr, data) = start(Duration::from_secs(60)).await;
    let (mut a, _) = Client::login(addr, 1, "Anna").await;
    a.send(json!({ "type": "queue_join", "mode": "classic", "deck_id": 10, "vs_bot": true })).await;
    a.expect("game").await;
    a.send(json!({ "type": "forfeit" })).await;
    a.expect("game_closed").await;
    assert_eq!(wait_for_result(&data).await.human_id, Some(1));

    let http = |path: &str, key: Option<&str>| {
        let url = format!("http://{addr}{path}");
        let key = key.map(String::from);
        async move {
            let mut req = reqwest::Client::new().get(url);
            if let Some(k) = key {
                req = req.bearer_auth(k);
            }
            req.send().await.unwrap()
        }
    };
    assert_eq!(http("/api/export/matchresults", None).await.status(), 401);
    assert_eq!(http("/api/export/matchresults", Some("falsch")).await.status(), 401);
    let body: Value = http("/api/export/matchresults?after_id=0", Some("export-key")).await.json().await.unwrap();
    assert_eq!(body["data"]["results"].as_array().unwrap().len(), 1, "{body}");
    assert_eq!(body["data"]["next_after_id"], 1);
    let rest: Value = http("/api/export/matchresults?after_id=1", Some("export-key")).await.json().await.unwrap();
    assert!(rest["data"]["results"].as_array().unwrap().is_empty());
}

#[tokio::test]
async fn player_can_hide_own_hand_from_spectators() {
    let (addr, _) = start(Duration::from_secs(60)).await;
    let (mut a, session) = Client::login(addr, 1, "Anna").await;
    assert_eq!(session["prefs"]["hide_hand_from_spectators"], false, "Standard: offen");
    a.send(json!({ "type": "set_prefs", "prefs": { "hide_hand_from_spectators": true } })).await;
    assert_eq!(a.expect("prefs").await["prefs"]["hide_hand_from_spectators"], true);

    let (mut b, _) = Client::login(addr, 2, "Bert").await;
    let (mut s, _) = Client::login(addr, 3, "Zoe").await;
    a.send(json!({ "type": "queue_join", "mode": "classic", "deck_id": 10 })).await;
    a.expect("queued").await;
    b.send(json!({ "type": "queue_join", "mode": "classic", "deck_id": 20 })).await;
    let game = a.expect("game").await;
    let anna = game["view"]["you"].as_u64().unwrap() as usize;
    let bert = 1 - anna;
    assert!(game["view"]["players"][anna]["hand"].is_array(), "eigene Hand bleibt sichtbar");

    loop {
        let l = s.expect("lobby").await;
        if !l["games"].as_array().unwrap().is_empty() {
            break;
        }
    }
    s.send(json!({ "type": "spectate", "game_id": game["game_id"] })).await;
    let v = s.expect("game").await;
    assert!(v["view"]["players"][anna]["hand"].is_null(), "Annas Hand verborgen: {}", v["view"]["players"][anna]);
    assert!(v["view"]["players"][anna]["hand_count"].as_u64().unwrap() > 0, "Anzahl bleibt sichtbar");
    assert!(v["view"]["players"][bert]["hand"].is_array(), "Bert hat nichts eingestellt");
    assert_eq!(v["players"][anna]["hides_hand"], true);
    assert!(v["players"][bert]["hides_hand"].is_null(), "nur gesendet, wenn an");

    // Einstellung bleibt fürs Konto (neue Verbindung)
    let (_, again) = Client::login(addr, 1, "Anna").await;
    assert_eq!(again["prefs"]["hide_hand_from_spectators"], true);
}

#[tokio::test]
async fn players_can_report_problems_with_limits() {
    let (addr, data) = start(Duration::from_secs(60)).await;
    let (mut a, _) = Client::login(addr, 1, "Anna").await;
    let report = |text: &str| {
        json!({ "type": "report", "category": "player", "text": text, "reported_player": " Bert ",
                                       "context": { "screen": "lobby", "user_agent": "Test" } })
    };

    a.send(report("kurz")).await;
    assert_eq!(a.expect("error").await["code"], "report_too_short");

    a.send(report("Bert spielt vermutlich mit einem Zweitaccount")).await;
    let first = a.expect("report_received").await["id"].as_i64().unwrap();
    let stored = data.hub.get().unwrap().tickets.list(None, 10).unwrap();
    assert_eq!(stored[0].id, first);
    assert_eq!((stored[0].user_name.as_str(), stored[0].reported_player.as_deref()), ("Anna", Some("Bert")));
    assert_eq!((stored[0].category.as_str(), stored[0].status.as_str()), ("player", "open"));

    for _ in 0..4 {
        a.send(report("noch eine Meldung zum Testen")).await;
        a.expect("report_received").await;
    }
    a.send(report("die sechste in einer Stunde")).await;
    assert_eq!(a.expect("error").await["code"], "too_many_reports");
}

#[tokio::test]
async fn dev_panel_lists_and_updates_tickets_with_right() {
    let mut cfg = config(Duration::from_secs(60));
    cfg.dev_panel = true;
    let (addr, data) = start_with(cfg).await;
    let (mut a, _) = Client::login(addr, 1, "Anna").await;
    a.send(json!({ "type": "report", "category": "bug", "text": "Karte bleibt beim Konter hängen", "context": {} })).await;
    let id = a.expect("report_received").await["id"].as_i64().unwrap();

    let http = reqwest::Client::new();
    let url = format!("http://{addr}/dev/api/tickets");
    // ohne Anmeldung kein Zugriff
    assert_eq!(http.get(&url).header("X-Admin", "1").send().await.unwrap().status(), 401);
    // Admin-Token = Superadmin
    let list: Value =
        http.get(format!("{url}?status=open")).bearer_auth("admin").header("X-Admin", "1").send().await.unwrap().json().await.unwrap();
    assert_eq!((list["open"].as_u64(), list["tickets"][0]["id"].as_i64()), (Some(1), Some(id)), "{list}");

    let res = http
        .put(format!("{url}/{id}"))
        .bearer_auth("admin")
        .header("X-Admin", "1")
        .json(&json!({ "status": "closed", "note": "behoben" }))
        .send()
        .await
        .unwrap();
    assert_eq!(res.status(), 200);
    let t = &data.hub.get().unwrap().tickets.list(None, 10).unwrap()[0];
    assert_eq!((t.status.as_str(), t.note.as_str(), t.updated_by.as_deref()), ("closed", "behoben", Some("superadmin")));
    let missing =
        http.put(format!("{url}/999")).bearer_auth("admin").header("X-Admin", "1").json(&json!({ "status": "open" })).send().await.unwrap();
    assert_eq!(missing.status(), 404);
}

/// Anmelden mit Geräte-ID (wie der Browser sie schickt)
async fn login_on_device(addr: SocketAddr, user_id: i64, name: &str, device: &str) -> Client {
    let mut c = Client::connect(addr, json!({ "type": "authenticate", "token": jwt(user_id, name), "device": device })).await;
    c.expect("session").await;
    c
}

/// PvP Anna (1) gegen Bert (2) starten; gibt (Anna, Bert, Spiel-ID) zurück
async fn start_pvp(mut a: Client, mut b: Client) -> (Client, Client, Value) {
    a.send(json!({ "type": "queue_join", "mode": "classic", "deck_id": 10 })).await;
    a.expect("queued").await;
    b.send(json!({ "type": "queue_join", "mode": "classic", "deck_id": 20 })).await;
    let game = a.expect("game").await;
    (a, b, game["game_id"].clone())
}

#[tokio::test]
async fn alt_account_spectating_own_game_sees_no_hands_and_is_marked() {
    let (addr, data) = start(Duration::from_secs(60)).await;
    let a = login_on_device(addr, 1, "Anna", "geraet-anna").await;
    let b = login_on_device(addr, 2, "Bert", "geraet-bert").await;
    let mut alt = login_on_device(addr, 3, "AnnasAlt", "geraet-anna").await;
    let mut other = login_on_device(addr, 4, "Zoe", "geraet-zoe").await;
    let (_a, _b, game_id) = start_pvp(a, b).await;

    alt.send(json!({ "type": "spectate", "game_id": game_id })).await;
    let v = alt.expect("game").await;
    assert!(
        v["view"]["players"][0]["hand"].is_null() && v["view"]["players"][1]["hand"].is_null(),
        "keine Hände: {}",
        v["view"]["players"]
    );
    other.send(json!({ "type": "spectate", "game_id": game_id })).await;
    let v = other.expect("game").await;
    assert!(v["view"]["players"][0]["hand"].is_array(), "unverdächtige Zuschauer sehen weiter alles");

    let hub = data.hub.get().unwrap();
    let cases = hub.integrity.suspicions(None, 10).unwrap();
    assert!(cases.iter().any(|c| c.kind == "spectator_link" && c.user_a == 1 && c.user_b == 3), "{cases:?}");
}

#[tokio::test]
async fn pvp_on_same_device_and_early_forfeit_are_marked() {
    let (addr, data) = start(Duration::from_secs(60)).await;
    let a = login_on_device(addr, 1, "Anna", "ein-geraet").await;
    let b = login_on_device(addr, 2, "Bert", "ein-geraet").await;
    let (mut a, _b, _) = start_pvp(a, b).await;
    a.send(json!({ "type": "forfeit" })).await;
    a.expect("game_closed").await;
    wait_for_result(&data).await;

    let kinds: Vec<String> = data.hub.get().unwrap().integrity.suspicions(None, 10).unwrap().into_iter().map(|c| c.kind).collect();
    assert!(kinds.contains(&"same_device".to_string()), "{kinds:?}");
    assert!(kinds.contains(&"early_end".to_string()), "{kinds:?}");
}

#[tokio::test]
async fn flagged_accounts_see_no_hands_and_are_not_ranked() {
    let (addr, data) = start(Duration::from_secs(60)).await;
    let hub = data.hub.get().unwrap();
    let result = |w: i64, l: i64| GameResult {
        id: None,
        winner_id: w,
        winner_username: Some(format!("u{w}")),
        winner_avatar: None,
        loser_id: l,
        loser_username: Some(format!("u{l}")),
        loser_avatar: None,
        winner_points: 5,
        loser_points: 0,
        fought_at: None,
        winner_deck_id: w * 10,
        loser_deck_id: l * 10,
        gamemode: "classic".into(),
        pvp_flag: 1,
        human_id: None,
        data: None,
    };
    // 1 schlägt das markierte Konto 5 dreimal, außerdem ein normales Spiel 2 gegen 3
    for _ in 0..3 {
        hub.results.insert(&result(1, 5)).unwrap();
    }
    hub.results.insert(&result(2, 3)).unwrap();
    // 4 gewinnt viermal gegen die KI (Deck von 2): steht nur in der KI-Rangliste, nicht vor 1
    for _ in 0..4 {
        hub.results.insert(&pr0_arena::api::types::GameResult { pvp_flag: 0, human_id: Some(4), ..result(4, 2) }).unwrap();
    }
    hub.integrity.flag(5, "Alt", "Zweitaccount", "admin").unwrap();

    let mut c = login_on_device(addr, 9, "Leser", "x").await;
    c.send(json!({ "type": "get_leaderboard" })).await;
    let lb = c.expect("leaderboard").await;
    let ids: Vec<i64> = lb["pvp"].as_array().unwrap().iter().map(|e| e["user_id"].as_i64().unwrap()).collect();
    assert!(!ids.contains(&5), "markierte Konten stehen nicht in der Bestenliste: {lb}");
    assert_eq!(lb["pvp"][0]["user_id"], 1, "Siege gegen ein markiertes Konto zählen für den Unmarkierten: {lb}");
    assert_eq!(lb["pvp"][0]["wins"], 3);
    assert!(ids.contains(&2) && ids.contains(&3));
    assert!(!ids.contains(&4), "Siege gegen die KI zählen nicht für die PvP-Rangliste");
    assert_eq!((&lb["ai"][0]["user_id"], &lb["ai"][0]["wins_vs_ai"]), (&json!(4), &json!(4)));
    assert_eq!(lb["ai"].as_array().unwrap().len(), 1, "nur wer gegen die KI gespielt hat: {lb}");

    // markiertes Konto als Zuschauer: keine Hände
    let a = login_on_device(addr, 1, "Anna", "a").await;
    let b = login_on_device(addr, 2, "Bert", "b").await;
    let mut flagged = login_on_device(addr, 5, "Alt", "c").await;
    let (_a, _b, game_id) = start_pvp(a, b).await;
    flagged.send(json!({ "type": "spectate", "game_id": game_id })).await;
    let v = flagged.expect("game").await;
    assert!(v["view"]["players"][0]["hand"].is_null() && v["view"]["players"][1]["hand"].is_null());
}

#[tokio::test]
async fn dev_panel_integrity_flags_links_and_reviews() {
    let mut cfg = config(Duration::from_secs(60));
    cfg.dev_panel = true;
    let (addr, data) = start_with(cfg).await;
    let _main = login_on_device(addr, 1, "Main", "geteilt").await;
    let _alt = login_on_device(addr, 2, "Alt", "geteilt").await;
    data.hub
        .get()
        .unwrap()
        .integrity
        .suspect(pr0_arena::integrity::SuspicionKind::SameDevice, "g1", (1, "Main"), (2, "Alt"), "Test")
        .unwrap();

    let http = reqwest::Client::new();
    let base = format!("http://{addr}/dev/api/integrity");
    let get = |url: String| http.get(url).bearer_auth("admin").header("X-Admin", "1").send();

    let links: Value = get(format!("{base}/links/1")).await.unwrap().json().await.unwrap();
    assert_eq!(links["links"][0]["user_id"], 2, "{links}");
    assert_eq!(links["links"][0]["shared"], json!(["device"]));

    // ohne Grund keine Markierung
    let r =
        http.post(format!("{base}/flags")).bearer_auth("admin").header("X-Admin", "1").json(&json!({ "user_id": 2 })).send().await.unwrap();
    assert_eq!(r.status(), 400);
    let r = http
        .post(format!("{base}/flags"))
        .bearer_auth("admin")
        .header("X-Admin", "1")
        .json(&json!({ "user_id": 2, "reason": "Zweitaccount von Main" }))
        .send()
        .await
        .unwrap();
    assert_eq!(r.status(), 200);
    let overview: Value = get(base.clone()).await.unwrap().json().await.unwrap();
    assert_eq!(overview["flags"][0]["user_name"], "Alt", "Name aus den Verbindungen: {overview}");
    assert_eq!(overview["open"], 1);

    let id = overview["suspicions"][0]["id"].as_i64().unwrap();
    let r = http
        .put(format!("{base}/suspicions/{id}"))
        .bearer_auth("admin")
        .header("X-Admin", "1")
        .json(&json!({ "status": "confirmed" }))
        .send()
        .await
        .unwrap();
    assert_eq!(r.status(), 200);
    let r = http.delete(format!("{base}/flags/2")).bearer_auth("admin").header("X-Admin", "1").send().await.unwrap();
    assert_eq!(r.status(), 200);
    let overview: Value = get(base).await.unwrap().json().await.unwrap();
    assert!(overview["flags"].as_array().unwrap().is_empty());
    assert_eq!(overview["open"], 0);
}

// ==================== Kartenrückseiten & Münzen ====================

/// Beide spielen, bis das Spiel geschlossen ist
async fn play_to_end(a: &mut Client, b: &mut Client) {
    let mut rounds = 0;
    while !(a.closed && b.closed) {
        rounds += 1;
        assert!(rounds < 2_000, "Spiel endet nicht");
        for c in [&mut *a, &mut *b] {
            c.act_if_possible().await;
            while let Some(v) = c.recv(Duration::from_millis(30)).await {
                assert_ne!(v["type"], "error", "Fehler im Spiel: {v}");
            }
        }
    }
}

#[tokio::test]
async fn card_back_shop_per_deck_and_opponent_sees_it() {
    let (addr, data) = start(Duration::from_secs(60)).await;
    let hub = data.hub.get().unwrap();
    hub.cardbacks.add_coins(1, 400, "test").unwrap();
    let (mut a, session) = Client::login(addr, 1, "Anna").await;
    assert_eq!(session["coins"], 400);

    a.send(json!({ "type": "get_card_backs" })).await;
    let cb = a.expect("card_backs").await;
    assert_eq!(cb["default_back"], "standard");
    assert_eq!(cb["deck_backs"], json!({}));
    assert_eq!(cb["coin_rules"]["min_rounds"], 3);

    // nicht genug Münzen / nicht im Besitz
    a.send(json!({ "type": "buy_card_back", "id": "keyhole_silver" })).await;
    a.send(json!({ "type": "buy_card_back", "id": "keyhole_dark" })).await;
    a.send(json!({ "type": "set_deck_card_back", "deck_id": 10, "id": "jupiter" })).await;
    // fremdes Deck (Bert)
    a.send(json!({ "type": "set_deck_card_back", "deck_id": 20, "id": "standard" })).await;
    let mut codes = Vec::new();
    while codes.len() < 4 {
        let v = a.expect_any().await;
        if v["type"] == "error" {
            codes.push(v["code"].as_str().unwrap().to_string());
        }
    }
    assert_eq!(codes, ["cardback_too_poor", "cardback_too_poor", "cardback_not_owned", "not_your_deck"]);

    a.send(json!({ "type": "buy_card_back", "id": "circuit_orange" })).await;
    let cb = a.expect("card_backs").await;
    assert_eq!(cb["coins"], 100);
    a.send(json!({ "type": "set_deck_card_back", "deck_id": 10, "id": "circuit_orange" })).await;
    let cb = a.expect("card_backs").await;
    assert_eq!(cb["deck_backs"], json!({ "10": "circuit_orange" }));

    let (b, _) = Client::login(addr, 2, "Bert").await;
    let (_a, mut b, _) = start_pvp(a, b).await;
    let g = b.expect("game").await;
    let anna = g["players"].as_array().unwrap().iter().find(|p| p["name"] == "Anna").unwrap();
    assert_eq!(anna["card_back"], "/cardbacks/circuit_orange.webp", "Gegner sieht die Rückseite des gespielten Decks");
}

#[tokio::test]
async fn finished_game_gives_coins_early_forfeit_does_not() {
    let (addr, data) = start(Duration::from_secs(60)).await;
    let hub = data.hub.get().unwrap();
    let (a, _) = Client::login(addr, 1, "Anna").await;
    let (b, _) = Client::login(addr, 2, "Bert").await;

    // sofort aufgegeben → zählt nicht
    let (mut a, mut b, _) = start_pvp(a, b).await;
    a.send(json!({ "type": "forfeit" })).await;
    a.expect("game_closed").await;
    b.expect("game_closed").await;
    tokio::time::sleep(Duration::from_millis(200)).await;
    assert_eq!((hub.cardbacks.coins(1), hub.cardbacks.coins(2)), (0, 0));
    assert!(hub.cardbacks.stats(1).is_empty());

    // neue Verbindungen: Spielversionen beginnen im neuen Spiel wieder bei 1
    drop((a, b));
    let (a, _) = Client::login(addr, 1, "Anna").await;
    let (b, _) = Client::login(addr, 2, "Bert").await;
    let (mut a, mut b, _) = start_pvp(a, b).await;
    play_to_end(&mut a, &mut b).await;
    let mut got = Vec::new();
    for c in [&mut a, &mut b] {
        if c.rewards.is_none() {
            c.expect("rewards").await;
        }
        let r = c.rewards.clone().unwrap();
        assert!(r["earned"].as_u64().unwrap() >= 5, "{r}");
        got.push(r["coins"].as_i64().unwrap());
    }
    assert_eq!(got, [hub.cardbacks.coins(1), hub.cardbacks.coins(2)]);
    assert_eq!(hub.cardbacks.stats(1)["games:classic"], 1);
    assert_eq!(hub.cardbacks.stats(2)["pvp_games"], 1);
}

#[tokio::test]
async fn dev_panel_edits_card_backs_rules_and_grants() {
    let mut cfg = config(Duration::from_secs(60));
    cfg.dev_panel = true;
    let (addr, data) = start_with(cfg).await;
    let hub = data.hub.get().unwrap();
    let http = reqwest::Client::new();
    let base = format!("http://{addr}/dev/api/cardbacks");
    let admin = |r: reqwest::RequestBuilder| r.bearer_auth("admin").header("X-Admin", "1");

    let all: Value = admin(http.get(&base)).send().await.unwrap().json().await.unwrap();
    assert_eq!(all["catalog"].as_array().unwrap().len(), 9);
    assert!(all["images"].as_array().unwrap().iter().any(|i| i == "/cardbacks/standard.webp"));
    assert!(all["modes"].as_array().unwrap().iter().any(|m| m == "classic"));

    // Regel ändern, neue Rückseite anlegen, ungültige ablehnen
    let r = admin(http.put(format!("{base}/rules")))
        .json(&json!({ "per_game": 1, "per_win": 2, "min_rounds": 0, "bot_games": false, "daily_cap": 0 }))
        .send()
        .await
        .unwrap();
    assert_eq!(r.status(), 200);
    assert_eq!(hub.cardbacks.coin_rules().per_win, 2);
    let def = json!({ "id": "event", "name": "Event", "image": "/cardbacks/jupiter.webp", "unlock": { "kind": "manual" }, "active": true, "order": 5 });
    assert_eq!(admin(http.put(format!("{base}/catalog/event"))).json(&def).send().await.unwrap().status(), 200);
    let mut bad = def.clone();
    bad["image"] = json!("https://example.com/x.png");
    assert_eq!(admin(http.put(format!("{base}/catalog/event"))).json(&bad).send().await.unwrap().status(), 400);
    assert_eq!(admin(http.put(format!("{base}/catalog/other"))).json(&def).send().await.unwrap().status(), 400, "ID muss passen");

    // vergeben, Münzen, Spieleransicht
    let r = admin(http.post(format!("{base}/players/7/grant"))).json(&json!({ "id": "event" })).send().await.unwrap();
    assert_eq!(r.status(), 200);
    let r = admin(http.post(format!("{base}/players/7/coins"))).json(&json!({ "delta": 50 })).send().await.unwrap();
    assert_eq!(r.status(), 400, "Grund fehlt");
    let r =
        admin(http.post(format!("{base}/players/7/coins"))).json(&json!({ "delta": 50, "reason": "Turniersieg" })).send().await.unwrap();
    assert_eq!(r.status(), 200);
    let p: Value = admin(http.get(format!("{base}/players/7"))).send().await.unwrap().json().await.unwrap();
    assert_eq!((p["coins"].as_i64(), p["owned"].clone()), (Some(50), json!(["event"])), "{p}");
    assert!(p["ledger"][0]["reason"].as_str().unwrap().contains("Turniersieg"));

    // Standard nicht löschbar, ohne Recht kein Zugriff
    assert_eq!(admin(http.delete(format!("{base}/catalog/standard"))).send().await.unwrap().status(), 400);
    assert_eq!(admin(http.delete(format!("{base}/catalog/event"))).send().await.unwrap().status(), 200);
    assert_eq!(http.get(&base).header("X-Admin", "1").send().await.unwrap().status(), 401);
}

#[tokio::test]
async fn dev_panel_card_layouts_are_saved_and_served_live() {
    let mut cfg = config(Duration::from_secs(60));
    cfg.dev_panel = true;
    let (addr, _data) = start_with(cfg).await;
    let http = reqwest::Client::new();
    let base = format!("http://{addr}/dev/api/card-layouts");
    let admin = |r: reqwest::RequestBuilder| r.bearer_auth("admin").header("X-Admin", "1");
    let layout = json!({
        "id": "art-41", "name": "Artwork Cornag", "pattern": "*/artworks/fullart-41.PNG", "aspect": 0.672,
        "boxes": { "REP": { "left": 30.0, "top": 60.0, "width": 7.0, "height": 3.0 } },
        "font_size": 5.0, "text_inset": 0.9, "font": "classic", "font_weight": 600,
        "color": "#b2f9f9", "background": "rgb(3, 5, 7)"
    });

    assert_eq!(http.get(&base).header("X-Admin", "1").send().await.unwrap().status(), 401);
    assert_eq!(admin(http.put(format!("{base}/art-41"))).json(&layout).send().await.unwrap().status(), 200);
    let mut bad = layout.clone();
    bad["pattern"] = json!("*");
    assert_eq!(admin(http.put(format!("{base}/art-41"))).json(&bad).send().await.unwrap().status(), 400, "Muster für alles");
    assert_eq!(admin(http.put(format!("{base}/other"))).json(&layout).send().await.unwrap().status(), 400, "ID muss passen");

    // öffentlich für das Spiel
    let live: Value = http.get(format!("http://{addr}/live/card-layouts.json")).send().await.unwrap().json().await.unwrap();
    assert_eq!(live[0]["id"], "art-41");
    assert!(live[0].get("updated_by").is_none(), "keine Admin-Namen öffentlich: {live}");
    let dev: Value = admin(http.get(&base)).send().await.unwrap().json().await.unwrap();
    assert_eq!(dev["layouts"][0]["updated_by"], "superadmin", "im Dev-Panel schon");
    // im Export enthalten
    let export: Value =
        admin(http.get(format!("http://{addr}/dev/api/export?sections=card_layouts"))).send().await.unwrap().json().await.unwrap();
    assert_eq!(export["sections"]["card_layouts"][0]["pattern"], "*/artworks/fullart-41.PNG");

    assert_eq!(admin(http.delete(format!("{base}/art-41"))).send().await.unwrap().status(), 200);
    assert_eq!(admin(http.delete(format!("{base}/art-41"))).send().await.unwrap().status(), 404);
    let live: Value = http.get(format!("http://{addr}/live/card-layouts.json")).send().await.unwrap().json().await.unwrap();
    assert_eq!(live, json!([]));
}

// ==================== Decks auf dem eigenen Server ====================

#[tokio::test]
async fn deck_with_cards_no_longer_owned_cannot_play() {
    let (addr, data) = start(Duration::from_secs(60)).await;
    let (mut a, _) = Client::login(addr, 1, "Anna").await;
    data.gone.lock().unwrap().extend([110, 111]);
    a.send(json!({ "type": "check_deck", "deck_id": 10 })).await;
    let check = a.expect("deck_check").await;
    assert_eq!(check["problem"]["code"], "deck_cards_missing", "{check}");
    assert_eq!(check["problem"]["params"]["count"], "2");
    tokio::time::sleep(Duration::from_millis(50)).await;
    a.send(json!({ "type": "queue_join", "mode": "classic", "deck_id": 10 })).await;
    a.expect("deck_check").await;
    assert_eq!(a.expect("error").await["code"], "deck_cards_missing");
}

#[tokio::test]
async fn ai_plays_a_deck_of_another_player_or_a_random_one() {
    // ohne andere Decks: Zufallsdeck aus bekannten Karten
    let (addr, data) = start(Duration::from_secs(60)).await;
    assert!(data.hub.get().unwrap().decks.delete(2, 20).unwrap());
    let (mut a, _) = Client::login(addr, 1, "Anna").await;
    a.send(json!({ "type": "queue_join", "mode": "classic", "deck_id": 10, "vs_bot": true })).await;
    let g = a.expect("game").await;
    assert_eq!(g["players"][1]["deck_name"], "Zufallsdeck");

    // Bert hat ein Deck → die KI spielt es (unter seinem Namen)
    let (addr, _) = start(Duration::from_secs(60)).await;
    let (_b, _) = Client::login(addr, 2, "Bert").await;
    let (mut a, _) = Client::login(addr, 1, "Anna").await;
    a.send(json!({ "type": "queue_join", "mode": "classic", "deck_id": 10, "vs_bot": true })).await;
    let g = a.expect("game").await;
    assert_eq!((g["players"][1]["deck_owner"].as_str(), g["players"][1]["deck_name"].as_str()), (Some("Bert"), Some("Deck von 2")));
}

#[tokio::test]
async fn game_against_a_flagged_account_rewards_only_the_unflagged_player() {
    let (addr, data) = start(Duration::from_secs(60)).await;
    let hub = data.hub.get().unwrap();
    hub.integrity.flag(2, "Bert", "Test", "admin").unwrap();
    let (a, _) = Client::login(addr, 1, "Anna").await;
    let (b, _) = Client::login(addr, 2, "Bert").await;
    let (mut a, mut b, _) = start_pvp(a, b).await;
    play_to_end(&mut a, &mut b).await;
    if a.rewards.is_none() {
        a.expect("rewards").await;
    }
    assert!(a.rewards.as_ref().unwrap()["earned"].as_u64().unwrap() >= 5, "Anna bekommt Dunkle Materie");
    assert_eq!(hub.cardbacks.stats(1)["pvp_games"], 1);
    tokio::time::sleep(Duration::from_millis(100)).await;
    assert_eq!(hub.cardbacks.coins(2), 0, "das markierte Konto bekommt nichts");
    assert!(hub.cardbacks.stats(2).is_empty());
}

#[tokio::test]
async fn boosters_buy_open_collect_and_vanish_when_switched_off() {
    let (addr, data) = start_with_overrides(config(Duration::from_secs(60)), json!({ "features": { "boosters": true } })).await;
    let hub = data.hub.get().unwrap().clone();
    let repo = pr0_arena::card_repo::CardRepo::open(std::path::Path::new("gibt-es-nicht"), None).unwrap();
    let _ = hub.card_repo.set(Arc::new(repo));
    let (mut a, _) = Client::login(addr, 1, "Anna").await;

    a.send(json!({ "type": "get_boosters" })).await;
    let shop = a.expect("boosters").await;
    assert!(shop["packs"].as_array().unwrap().iter().any(|p| p["id"] == "classic"));
    // ohne Dunkle Materie kein Kauf
    a.send(json!({ "type": "buy_boosters", "id": "classic", "count": 2 })).await;
    assert_eq!(a.expect("error").await["code"], "cardback_too_poor");

    hub.cardbacks.add_coins(1, 500, "Test").unwrap();
    a.send(json!({ "type": "buy_boosters", "id": "classic", "count": 2 })).await;
    let shop = a.expect("boosters").await;
    let classic = shop["packs"].as_array().unwrap().iter().find(|p| p["id"] == "classic").unwrap().clone();
    assert_eq!(classic["owned"], 2);
    assert_eq!(shop["coins"], 400);

    a.send(json!({ "type": "open_boosters", "id": "classic", "count": 2 })).await;
    let opened = a.expect("boosters_opened").await;
    let packs = opened["packs"].as_array().unwrap();
    assert_eq!(packs.len(), 2);
    assert!(packs.iter().all(|p| p.as_array().unwrap().len() == 5));

    // gezogene Karten stehen in der Sammlung (pr0data-Konto, eigener ID-Bereich)
    let pulled = |coll: &Value| {
        coll["cards"].as_array().unwrap().iter().filter(|c| c["id"].as_i64().unwrap() >= pr0_arena::boosters::PULL_ID_OFFSET).count()
    };
    a.send(json!({ "type": "get_collection" })).await;
    assert!(pulled(&a.expect("collection").await) > 0);

    // Seite „Sammlung“: zehn gezogene Karten, alle neu; nach dem Ansehen nicht mehr
    a.send(json!({ "type": "get_pulls" })).await;
    let pulls = a.expect("pulls").await;
    let cards = pulls["cards"].as_array().unwrap();
    assert_eq!(cards.iter().map(|c| c["count"].as_u64().unwrap()).sum::<u64>(), 10);
    assert!(cards.iter().all(|c| c["new"] == true));
    // Fortschritt je Set: ziehbare Karten insgesamt
    let classic = pulls["sets"].as_array().unwrap().iter().find(|s| s["set"] == "classic").expect("Set classic").clone();
    assert!(classic["total"].as_u64().unwrap() >= cards.len() as u64);
    a.send(json!({ "type": "mark_pulls_seen" })).await;
    a.send(json!({ "type": "auto_upgrade" })).await;
    a.expect("upgraded").await;
    let pulls = a.expect("pulls").await;
    let cards = pulls["cards"].as_array().unwrap();
    assert!(cards.iter().all(|c| c["count"].as_u64().unwrap() >= 1), "von jeder Version bleibt eine");

    // Funktion aus: keine Spur – nichts in der Sammlung, Anfragen abgelehnt
    hub.settings.set_overrides(json!({ "features": { "boosters": false } })).unwrap();
    a.send(json!({ "type": "get_collection" })).await;
    assert_eq!(pulled(&a.expect("collection").await), 0);
    a.send(json!({ "type": "get_boosters" })).await;
    assert_eq!(a.expect("error").await["code"], "feature_off");
    a.send(json!({ "type": "get_pulls" })).await;
    assert_eq!(a.expect("error").await["code"], "feature_off");
}

#[tokio::test]
async fn signups_and_logins_can_be_switched_off_running_sessions_stay() {
    let mut cfg = config(Duration::from_secs(60));
    cfg.cards_dir = Some("gibt-es-nicht".into()); // eigene Konten an
    let (addr, data) = start_with(cfg).await;
    let hub = data.hub.get().unwrap().clone();
    // Konto anlegen, solange alles an ist
    let mut c = Client::connect(addr, json!({ "type": "register", "name": "schalter", "password": "geheim-123" })).await;
    let session = c.choose_nick("Schalterfan").await["session"].clone();

    hub.settings.set_overrides(json!({ "features": { "signups": false } })).unwrap();
    let mut c = Client::connect(addr, json!({ "type": "register", "name": "neuling", "password": "geheim-123" })).await;
    assert_eq!(c.expect("error").await["code"], "signups_off");
    let mut c = Client::connect(addr, json!({ "type": "login", "name": "schalter", "password": "geheim-123" })).await;
    c.expect("session").await;

    hub.settings.set_overrides(json!({ "features": { "logins": false } })).unwrap();
    let mut c = Client::connect(addr, json!({ "type": "login", "name": "schalter", "password": "geheim-123" })).await;
    assert_eq!(c.expect("error").await["code"], "logins_off");
    let mut c = Client::connect(addr, json!({ "type": "authenticate", "token": jwt(1, "Anna") })).await;
    assert_eq!(c.expect("error").await["code"], "logins_off");
    // wer eine Sitzung hat, kommt weiter rein
    let mut c = Client::connect(addr, json!({ "type": "resume", "session": session })).await;
    c.expect("session").await;
}

#[tokio::test]
async fn locked_avatar_cannot_be_changed_by_the_player() {
    let (addr, data) = start(Duration::from_secs(60)).await;
    let hub = data.hub.get().unwrap().clone();
    let (mut a, _) = Client::login(addr, 1, "Anna").await;
    pr0_arena::avatars::set_lock(&hub, 1, Some("admin")).unwrap();
    a.send(json!({ "type": "get_profile" })).await;
    assert_eq!(a.expect("profile").await["avatar_locked"], true);
    a.send(json!({ "type": "set_avatar", "data": "aGFsbG8=" })).await;
    assert_eq!(a.expect("error").await["code"], "avatar_locked");
    a.send(json!({ "type": "remove_avatar" })).await;
    assert_eq!(a.expect("error").await["code"], "avatar_locked");
    // freigegeben: wieder normal (hier: ungültiges Bild statt gesperrt)
    pr0_arena::avatars::set_lock(&hub, 1, None).unwrap();
    a.send(json!({ "type": "set_avatar", "data": "aGFsbG8=" })).await;
    assert_ne!(a.expect("error").await["code"], "avatar_locked");
}

/// 1 × 1-PNG (für das Profilbild)
const TINY_PNG: &[u8] = &[
    0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A, 0x00, 0x00, 0x00, 0x0D, 0x49, 0x48, 0x44, 0x52, 0x00, 0x00, 0x00, 0x01, 0x00, 0x00,
    0x00, 0x01, 0x08, 0x06, 0x00, 0x00, 0x00, 0x1F, 0x15, 0xC4, 0x89, 0x00, 0x00, 0x00, 0x0D, 0x49, 0x44, 0x41, 0x54, 0x78, 0x9C, 0x63,
    0xF8, 0xCF, 0xC0, 0xF0, 0x1F, 0x00, 0x05, 0x00, 0x01, 0xFF, 0x89, 0x99, 0x3D, 0x1D, 0x00, 0x00, 0x00, 0x00, 0x49, 0x45, 0x4E, 0x44,
    0xAE, 0x42, 0x60, 0x82,
];

#[tokio::test]
async fn deleting_a_player_removes_everything_and_anonymises_shared_games() {
    let dir = std::env::temp_dir().join(format!("pr0arena-delete-{}-{}", std::process::id(), rand::random::<u32>()));
    std::fs::create_dir_all(&dir).unwrap();
    let mut cfg = config(Duration::from_secs(60));
    cfg.cards_dir = Some("gibt-es-nicht".into()); // eigene Konten an
    cfg.data_dir = Some(dir.to_string_lossy().into_owned());
    let (addr, data) = start_with(cfg).await;
    let hub = data.hub.get().unwrap().clone();

    let mut c = Client::connect(addr, json!({ "type": "register", "name": "loeschmich", "password": "geheim-123" })).await;
    let id = c.choose_nick("Weg_damit").await["user"]["id"].as_i64().unwrap();
    // Daten in allen Ecken
    hub.cardbacks.add_coins(id, 70, "Test").unwrap();
    hub.boosters.add(id, "classic", 2).unwrap();
    let avatar = pr0_arena::avatars::set_by_admin(&hub, id, TINY_PNG, "admin").unwrap();
    let avatar_file = dir.join("avatars").join(avatar.trim_start_matches("/avatars/"));
    assert!(avatar_file.exists());
    c.send(json!({ "type": "report", "category": "bug", "text": "bitte löschen", "context": {} })).await;
    c.expect("report_received").await;
    let game = |winner: i64, loser: i64, pvp: u8, human: Option<i64>| -> GameResult {
        serde_json::from_value(json!({ "winner_id": winner, "winner_username": "x", "loser_id": loser, "loser_username": "y",
                                       "pvp_flag": pvp, "human_id": human, "gamemode": "classic" }))
        .unwrap()
    };
    hub.results.insert(&game(id, 7, 1, None)).unwrap(); // PvP gegen Spieler 7
    hub.results.insert(&game(id, 99, 0, Some(id))).unwrap(); // gegen die KI

    let report = pr0_arena::gdpr::delete_player(&hub, id).unwrap();
    assert_eq!(report["eigenes_konto"], true);
    assert_eq!(report["spiele_geloescht"], 1);
    assert_eq!(report["spiele_anonymisiert"], 1);
    c.expect("account_deleted").await;

    assert!(hub.player_accounts.info(id).is_none(), "Konto weg");
    assert_eq!(hub.cardbacks.coins(id), 0);
    assert!(hub.cardbacks.ledger(id, 10).unwrap().is_empty());
    assert!(hub.boosters.inventory(id).is_empty());
    assert!(hub.prefs.avatar(id).unwrap().is_none() && hub.prefs.avatar_lock(id).is_none());
    assert!(!avatar_file.exists(), "Bilddatei gelöscht");
    assert!(hub.tickets.by_user(id, 10).unwrap().is_empty());
    assert!(hub.results.history(id, 10).unwrap().is_empty());
    // Gegner behält das Spiel, nur ohne Namen
    let theirs = hub.results.history(7, 10).unwrap();
    assert_eq!(theirs.len(), 1);
    assert_eq!(theirs[0].winner_username.as_deref(), Some(pr0_arena::gdpr::DELETED_NAME));
    assert_eq!(theirs[0].winner_id, pr0_arena::gdpr::DELETED_ID);
    assert!(pr0_arena::leaderboard::compute(&hub.results.all().unwrap()).iter().all(|e| e.user_id != pr0_arena::gdpr::DELETED_ID));
    // anmelden geht nicht mehr
    let mut again = Client::connect(addr, json!({ "type": "login", "name": "loeschmich", "password": "geheim-123" })).await;
    assert_ne!(again.expect_any().await["type"], "session");
    std::fs::remove_dir_all(dir).ok();
}

#[tokio::test]
async fn bot_answers_an_emote_with_one_of_its_own() {
    let (addr, data) = start(Duration::from_secs(60)).await;
    let hub = data.hub.get().unwrap();
    let wave =
        json!({ "id": "winken", "kind": "emote", "name": "Winken", "image": "/cardbacks/standard.webp", "unlock": { "kind": "default" } });
    hub.cardbacks.upsert(&serde_json::from_value(wave).unwrap()).unwrap();
    let (mut a, _) = Client::login(addr, 1, "Anna").await;
    a.send(json!({ "type": "queue_join", "mode": "classic", "deck_id": 10, "vs_bot": true })).await;
    a.expect("game").await;

    a.send(json!({ "type": "emote", "id": "winken" })).await;
    assert_eq!(a.expect("emote").await["seat"], 0, "eigenes Emote zuerst");
    let reply = a.expect("emote").await;
    assert_eq!((&reply["seat"], &reply["name"]), (&json!(1), &json!("Winken")), "die KI antwortet");
}

#[tokio::test]
async fn bot_appears_as_the_deck_owner_with_his_card_back() {
    let (addr, data) = start(Duration::from_secs(60)).await;
    let hub = data.hub.get().unwrap();
    hub.cardbacks.add_coins(2, 300, "Test").unwrap();
    let (mut b, _) = Client::login(addr, 2, "Bert").await;
    b.send(json!({ "type": "buy_card_back", "id": "circuit_orange" })).await;
    b.expect("card_backs").await;
    b.send(json!({ "type": "set_deck_card_back", "deck_id": 20, "id": "circuit_orange" })).await;
    b.expect("card_backs").await;
    drop(b);

    // KI spielt Berts Deck (das einzige andere) – mit seinem Namen und der Rückseite des Decks, als KI markiert
    let (mut a, _) = Client::login(addr, 1, "Anna").await;
    a.send(json!({ "type": "queue_join", "mode": "classic", "deck_id": 10, "vs_bot": true })).await;
    let game = a.expect("game").await;
    let bot = &game["players"][1];
    assert_eq!((&bot["bot"], &bot["name"]), (&json!(true), &json!("Bert")));
    assert_eq!(bot["card_back"], "/cardbacks/circuit_orange.webp");
}

#[tokio::test]
async fn leaderboard_reset_counts_only_new_games_and_can_be_undone() {
    let mut cfg = config(Duration::from_secs(60));
    cfg.dev_panel = true;
    let (addr, data) = start_with(cfg).await;
    let hub = data.hub.get().unwrap().clone();
    let name = |id: i64| if id == 1 { "Anna" } else { "Bert" };
    let game = |winner: i64, loser: i64| -> GameResult {
        serde_json::from_value(
            json!({ "winner_id": winner, "winner_username": name(winner), "loser_id": loser, "loser_username": name(loser),
                                       "pvp_flag": 1, "human_id": null, "gamemode": "classic" }),
        )
        .unwrap()
    };
    hub.results.insert(&game(1, 2)).unwrap();
    hub.results.insert(&game(1, 2)).unwrap();
    let (mut a, _) = Client::login(addr, 1, "Anna").await;
    let board = |c: &Value| c["pvp"].as_array().unwrap().iter().find(|e| e["user_id"] == 1).map(|e| e["wins"].clone());
    a.send(json!({ "type": "get_leaderboard" })).await;
    let lb = a.expect("leaderboard").await;
    assert_eq!((board(&lb), &lb["since"]), (Some(json!(2)), &Value::Null));

    let http = reqwest::Client::new();
    let url = format!("http://{addr}/dev/api/leaderboard/reset");
    let admin = |r: reqwest::RequestBuilder| r.bearer_auth("admin").header("X-Admin", "1");
    let reset: Value = admin(http.post(&url)).send().await.unwrap().json().await.unwrap();
    assert_eq!(reset["counted"], 0);
    // nur das neue Spiel zählt – in der Bestenliste und im Profil; die Historie bleibt
    hub.results.insert(&game(2, 1)).unwrap();
    hub.leaderboard_changed();
    a.send(json!({ "type": "get_leaderboard" })).await;
    let lb = a.expect("leaderboard").await;
    assert_eq!(board(&lb), Some(json!(0)), "Anna hat seit dem Neustart nur verloren: {lb}");
    assert!(lb["since"].is_string());
    a.send(json!({ "type": "get_profile" })).await;
    let p = a.expect("profile").await;
    assert_eq!((&p["games"], &p["wins"]), (&json!(1), &json!(0)));
    assert_eq!(hub.results.history(1, 10).unwrap().len(), 3);

    // rückgängig: wieder alle Spiele
    let undo: Value = admin(http.delete(&url)).send().await.unwrap().json().await.unwrap();
    assert_eq!(undo["counted"], 3);
    a.send(json!({ "type": "get_leaderboard" })).await;
    let lb = a.expect("leaderboard").await;
    assert_eq!((board(&lb), &lb["since"]), (Some(json!(2)), &Value::Null));
}

#[tokio::test]
async fn own_account_picks_a_nick_after_login_and_never_shows_the_login_name() {
    let mut cfg = config(Duration::from_secs(60));
    cfg.cards_dir = Some("gibt-es-nicht".into()); // eigene Konten an
    let (addr, data) = start_with(cfg).await;
    let hub = data.hub.get().unwrap().clone();
    let id = pr0_arena::player_accounts::FIRST_ID;
    // pr0data-Spielerin „Anna“ ist bekannt – ihr Name ist als Anzeigename tabu
    drop(Client::login(addr, 1, "Anna").await);
    // ein altes Spiel steht noch unter dem Anmeldenamen
    let old: GameResult = serde_json::from_value(json!({ "winner_id": id, "winner_username": "geheimlogin", "loser_id": 1,
        "loser_username": "Anna", "pvp_flag": 1, "human_id": null, "gamemode": "classic" }))
    .unwrap();

    let mut c = Client::connect(addr, json!({ "type": "register", "name": "geheimlogin", "password": "geheim-123" })).await;
    let session = c.expect("nick_required").await["session"].clone();
    hub.results.insert(&old).unwrap();
    // vor dem Anzeigenamen geht nichts anderes
    c.send(json!({ "type": "get_profile" })).await;
    assert_eq!(c.expect("error").await["code"], "nick_required");
    // älteres eigenes Konto ohne Anzeigenamen wird unter seinem Anmeldenamen angezeigt – der ist dann vergeben
    hub.prefs.touch(id + 50, "AltLogin").unwrap();
    for (nick, code) in [("GeheimLogin", "nick_is_login"), ("anna", "nick_taken"), ("altlogin", "nick_taken"), ("x", "nick_invalid")] {
        c.send(json!({ "type": "set_nick", "nick": nick })).await;
        assert_eq!(c.expect("error").await["code"], code, "{nick}");
    }
    c.send(json!({ "type": "set_nick", "nick": "Sternenkind" })).await;
    let s = c.expect("session").await;
    assert_eq!((s["user"]["id"].as_i64(), s["user"]["name"].as_str()), (Some(id), Some("Sternenkind")));
    // altes Spiel und Bestenliste zeigen den Anzeigenamen; das Profil nennt den Anmeldenamen nur ihm selbst
    assert_eq!(hub.results.history(id, 10).unwrap()[0].winner_username.as_deref(), Some("Sternenkind"));
    c.send(json!({ "type": "get_leaderboard" })).await;
    let lb = c.expect("leaderboard").await;
    assert!(lb["pvp"].as_array().unwrap().iter().any(|e| e["user_id"] == id && e["name"] == "Sternenkind"), "{lb}");
    assert!(!lb.to_string().contains("geheimlogin"));
    c.send(json!({ "type": "get_profile" })).await;
    assert_eq!(c.expect("profile").await["login_name"], "geheimlogin");
    // im Profil ändern: das erste Wählen zählt nicht, danach 7 Tage Pause
    c.send(json!({ "type": "set_nick", "nick": "Sternenkind2" })).await;
    let changed = c.expect("nick_changed").await;
    assert_eq!((&changed["name"], &changed["by_admin"]), (&json!("Sternenkind2"), &json!(false)));
    assert!(c.expect("profile").await["nick_change_after"].is_string());
    c.send(json!({ "type": "set_nick", "nick": "Sternenkind3" })).await;
    let e = c.expect("error").await;
    assert_eq!(e["code"], "nick_cooldown");
    assert!(e["params"]["until"].is_string());
    // ein Admin setzt einen Namen und sperrt ihn: kommt sofort an, auch in der Historie
    hub.admin_set_nick(id, "Ordnungshueter", Some("admin")).unwrap();
    assert_eq!(c.expect("nick_changed").await["by_admin"], true);
    c.send(json!({ "type": "get_profile" })).await;
    assert_eq!(c.expect("profile").await["nick_locked"], true);
    assert_eq!(hub.results.history(id, 10).unwrap()[0].winner_username.as_deref(), Some("Ordnungshueter"));
    hub.player_accounts.set_nick_lock(id, None).unwrap();
    hub.player_accounts.admin_set_nick(id, "Ordnungshueter", Some("admin")).unwrap();
    c.send(json!({ "type": "set_nick", "nick": "Wieder_ich" })).await;
    assert_eq!(c.expect("error").await["code"], "nick_locked");

    // Sitzung fortsetzen: gleich mit Anzeigenamen; Anmelden weiter mit dem Anmeldenamen
    let mut r = Client::connect(addr, json!({ "type": "resume", "session": session })).await;
    assert_eq!(r.expect("session").await["user"]["name"], "Ordnungshueter");
    drop(r);
    let mut l = Client::connect(addr, json!({ "type": "login", "name": "geheimlogin", "password": "geheim-123" })).await;
    assert_eq!(l.expect("session").await["user"]["name"], "Ordnungshueter");

    // Admin setzt zurück: getrennt, beim Wiederverbinden neu wählen
    assert!(hub.reset_nick(id).unwrap());
    l.expect("nick_reset").await;
    let mut again = Client::connect(addr, json!({ "type": "resume", "session": session })).await;
    assert_eq!(again.choose_nick("Neustern").await["user"]["name"], "Neustern");
}

#[tokio::test]
async fn report_with_screenshots_is_stored_and_shown_in_the_dev_panel() {
    use base64::Engine;
    let png = base64::engine::general_purpose::STANDARD.encode(TINY_PNG);
    let dir = std::env::temp_dir().join(format!("pr0arena-shots-{}-{}", std::process::id(), rand::random::<u32>()));
    std::fs::create_dir_all(&dir).unwrap();
    let mut cfg = config(Duration::from_secs(60));
    cfg.dev_panel = true;
    cfg.data_dir = Some(dir.to_string_lossy().into_owned());
    let (addr, _data) = start_with(cfg).await;
    let (mut a, _) = Client::login(addr, 1, "Anna").await;
    let report = |images: Value| json!({ "type": "report", "category": "bug", "text": "Knopf ist weg, siehe Bild", "images": images });

    // kein Bild bzw. zu viele → abgelehnt, ohne Meldung anzulegen
    a.send(report(json!(["bm9wZQ=="]))).await;
    assert_eq!(a.expect("error").await["code"], "report_image_invalid");
    a.send(report(json!([png, png, png, png]))).await;
    assert_eq!(a.expect("error").await["code"], "report_images_many");

    a.send(report(json!([png, png]))).await;
    let id = a.expect("report_received").await["id"].as_i64().unwrap();
    a.send(json!({ "type": "get_my_reports" })).await;
    let mine = a.expect("my_reports").await;
    assert_eq!(mine["reports"][0]["images"], 2, "{mine}");

    // Dev-Panel: Dateinamen in der Liste, Bild mit Recht abrufbar
    let http = reqwest::Client::new();
    let admin = |r: reqwest::RequestBuilder| r.bearer_auth("admin").header("X-Admin", "1");
    let list: Value = admin(http.get(format!("http://{addr}/dev/api/tickets"))).send().await.unwrap().json().await.unwrap();
    let ticket = list["tickets"].as_array().unwrap().iter().find(|t| t["id"] == id).unwrap().clone();
    assert_eq!(ticket["images"], json!([format!("{id}-0.png"), format!("{id}-1.png")]));
    let img = admin(http.get(format!("http://{addr}/dev/api/tickets/images/{id}-0.png"))).send().await.unwrap();
    assert_eq!(img.headers()["content-type"], "image/png");
    assert_eq!(img.bytes().await.unwrap().as_ref(), TINY_PNG);
    let bad = admin(http.get(format!("http://{addr}/dev/api/tickets/images/..%2Ftickets.sqlite"))).send().await.unwrap();
    assert_eq!(bad.status(), 404);
    std::fs::remove_dir_all(dir).ok();
}

#[tokio::test]
async fn admin_ends_a_game_with_a_reason_both_players_see_it() {
    let mut cfg = config(Duration::from_secs(60));
    cfg.dev_panel = true;
    let (addr, _data) = start_with(cfg).await;
    let (a, _) = Client::login(addr, 1, "Anna").await;
    let (b, _) = Client::login(addr, 2, "Bert").await;
    let (mut a, mut b, game_id) = start_pvp(a, b).await;
    let id = game_id.as_str().unwrap().to_string();

    let http = reqwest::Client::new();
    let res = http
        .post(format!("http://{addr}/dev/api/games/{id}/end"))
        .bearer_auth("admin")
        .header("X-Admin", "1")
        .json(&json!({ "result": "abort", "reason": "  Multi-Account  " }))
        .send()
        .await
        .unwrap();
    assert_eq!(res.status(), 200);
    for c in [&mut a, &mut b] {
        let n = c.expect("notice").await;
        assert_eq!((&n["code"], &n["params"]["reason"]), (&json!("game_ended_reason"), &json!("Multi-Account")));
    }
}

#[tokio::test]
async fn ui_prefs_follow_the_account_to_the_next_device() {
    let (addr, _data) = start(Duration::from_secs(60)).await;
    let (mut a, session) = Client::login(addr, 1, "Anna").await;
    assert!(session["ui_prefs"].is_null(), "noch nie gespeichert: das Gerät lädt seine hoch");
    a.send(json!({ "type": "set_ui_prefs", "prefs": { "lang": "en", "music_volume": 0.25, "music_on": false, "card_zoom_pct": 999 } }))
        .await;
    // keine Antwort – kurz warten, dann auf einem „anderen Gerät“ anmelden
    tokio::time::sleep(Duration::from_millis(100)).await;
    drop(a);
    let (_b, session) = Client::login(addr, 1, "Anna").await;
    let p = &session["ui_prefs"];
    assert_eq!((&p["lang"], &p["music_volume"], &p["music_on"]), (&json!("en"), &json!(0.25), &json!(false)), "{p}");
    assert!(p["card_zoom_pct"].is_null(), "Unsinn fällt weg");
}

#[tokio::test]
async fn tournaments_removed_by_a_history_reset_stay_out_of_the_lobby() {
    let (_addr, data) = start(Duration::from_secs(60)).await;
    let hub = data.hub.get().unwrap().clone();
    let view: pr0_arena::tournament::TournamentView = serde_json::from_value(json!({
        "id": "t-fertig", "name": "Turnier", "host": "A", "host_id": 1, "status": "finished", "players": [],
        "max_players": 4, "sizes": [2, 4], "draft_once": true, "rules": "draft", "own_decks": false, "rounds": [],
        "pot": 0, "best_of_two": 1, "best_of_rounds": 1, "best_of_final": 1, "opened_at": 0
    }))
    .unwrap();
    let listed = |hub: &pr0_arena::hub::Hub| serde_json::to_value(hub.tournaments()).unwrap()["tournaments"].as_array().unwrap().len();
    hub.publish_tournament(view.clone());
    assert_eq!(listed(&hub), 1);
    assert_eq!(hub.clear_finished_tournaments(), 1);
    // sein Task läuft noch kurz und veröffentlicht erneut → bleibt draußen
    hub.publish_tournament(view.clone());
    assert_eq!(listed(&hub), 0);
}
