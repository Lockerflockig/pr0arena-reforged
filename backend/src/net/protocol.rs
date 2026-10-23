//! WebSocket-Protokoll. Jede Nachricht ist JSON mit Feld `type`.
//!
//! Ablauf: `authenticate` (JWT) oder `resume` (Session) → `session` + `lobby`.
//! Im Spiel schickt der Server nach jeder Änderung `game` mit vollständiger,
//! gefilterter View und steigender `version`. Der Client ersetzt seinen Stand
//! immer komplett durch die neueste View; `events` sind nur für Animationen.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::api::types::GameResult;
use crate::cardbacks::{CardBackView, CoinRules, EquippedBackground};
use crate::data::{DeckInfo, OwnedCard};
use crate::decks::DeckDetail;
use crate::engine::{Action, Event, GameView, ModeInfo};
use crate::leaderboard::LeaderboardEntry;
use crate::prefs::PlayerPrefs;
use crate::settings::DeckRules;
use crate::tickets::{PlayerTicket, TicketCategory, TicketContext};
use crate::user_error::UserError;

#[derive(Debug, Clone, Deserialize, ts_rs::TS)]
#[ts(export)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum ClientMsg {
    /// Erste Nachricht: JWT von pr0data
    Authenticate {
        token: String,
        /// Zufällige Geräte-ID aus dem Browser (Hinweis auf Mehrfach-Accounts, nur als Hash gespeichert)
        #[serde(default)]
        #[ts(optional)]
        device: Option<String>,
    },
    /// Erste Nachricht alternativ: mit eigenem Konto anmelden (Name + Passwort)
    Login {
        name: String,
        password: String,
        #[serde(default)]
        #[ts(optional)]
        device: Option<String>,
    },
    /// Erste Nachricht alternativ: eigenes Konto anlegen und anmelden
    Register {
        name: String,
        password: String,
        #[serde(default)]
        #[ts(optional)]
        device: Option<String>,
    },
    /// Erste Nachricht alternativ: Session-ID aus einer früheren Verbindung
    Resume {
        session: String,
        #[serde(default)]
        #[ts(optional)]
        device: Option<String>,
    },
    QueueJoin {
        mode: String,
        deck_id: i64,
        #[serde(default)]
        vs_bot: bool,
    },
    QueueLeave,
    Action {
        action: Action,
    },
    Forfeit,
    /// Draft: Karte aus dem aktuellen Angebot wählen (Index)
    DraftPick {
        index: usize,
    },
    /// Draft-Sperrphase: Booster-Serie (Set) sperren; `None` = keine sperren
    DraftBan {
        #[serde(default)]
        set: Option<String>,
    },
    /// Draft-Turnier eröffnen (man ist dann erster Spieler) → `tournaments`.
    /// `deck_id`: gewähltes Deck – nötig, wenn das Turnier mit eigenen Decks läuft
    TournamentCreate {
        #[serde(default)]
        #[ts(optional)]
        deck_id: Option<i64>,
    },
    TournamentJoin {
        id: String,
        #[serde(default)]
        #[ts(optional)]
        deck_id: Option<i64>,
    },
    /// Offenes Turnier verlassen bzw. laufendes aufgeben
    TournamentLeave,
    /// Nur der Eröffner, nur mit 2, 4, 8 oder 16 Spielern
    TournamentStart,
    /// Nur der Eröffner: freien Platz mit KI füllen
    TournamentAddBot,
    /// Nur der Eröffner, nur vor dem Start
    TournamentRemoveBot {
        id: i64,
    },
    Spectate {
        game_id: String,
    },
    SpectateLeave,
    RefreshDecks,
    GetHistory,
    GetLeaderboard,
    // Deck-Editor
    GetCollection,
    GetDeck {
        deck_id: i64,
    },
    SaveDeck {
        /// `None` = neues Deck
        deck_id: Option<i64>,
        name: String,
        card_ids: Vec<i64>,
    },
    DeleteDeck {
        deck_id: i64,
    },
    /// Darf mit diesem Deck gerade gespielt werden? → `deck_check`
    CheckDeck {
        deck_id: i64,
    },
    /// Eigene Konto-Einstellungen speichern → `prefs`
    SetPrefs {
        prefs: PlayerPrefs,
    },
    /// Oberflächen-Einstellungen fürs Konto speichern (gelten auf allen Geräten); keine Antwort
    SetUiPrefs {
        prefs: crate::prefs::UiPrefs,
    },
    /// Kartenrückseiten mit Besitz und Fortschritt → `card_backs`
    GetCardBacks,
    /// Booster-Packs im Shop mit ungeöffneten Packs → `boosters` (nur mit Funktion `boosters`)
    GetBoosters,
    /// Packs kaufen → `boosters`
    BuyBoosters {
        id: String,
        count: u32,
    },
    /// Packs öffnen → `boosters_opened` und `boosters`
    OpenBoosters {
        id: String,
        count: u32,
    },
    /// Gezogene Karten (Seite „Sammlung“) → `pulls`
    GetPulls,
    /// Sammlung angesehen: nichts mehr „neu“
    MarkPullsSeen,
    /// Eine Karte einmal aufwerten → `upgraded` und `pulls`
    UpgradeCard {
        card_id: i64,
    },
    /// Alles aufwerten, von jeder Version bleibt eine Kopie → `upgraded` und `pulls`
    AutoUpgrade,
    /// Im Shop kaufen → `card_backs`
    BuyCardBack {
        id: String,
    },
    /// Rückseite für ein eigenes Deck wählen (gilt ab dem nächsten Spiel); `id: None` = Standard → `card_backs`
    SetDeckCardBack {
        deck_id: i64,
        id: Option<String>,
    },
    /// Standard-Rückseite für Decks ohne eigene Wahl und Draft-Decks → `card_backs`
    SetDefaultCardBack {
        id: String,
    },
    /// Hintergrund außerhalb von Spielen wählen; `id: None` = keiner (Hintergrund aus „Assets“) → `card_backs`
    SetBackground {
        id: Option<String>,
    },
    /// Profil: Statistik und Konto → `profile`
    GetProfile,
    /// Eigenes Konto: Passwort ändern → `password_changed` (neue Sitzung; andere Geräte abgemeldet)
    ChangePassword {
        old: String,
        new: String,
    },
    /// Alle eigenen Daten (Datenauskunft) → `my_data`
    GetMyData,
    /// Löschung des Kontos beantragen (Meldung an die Admins) → `report_received`
    RequestDeletion,
    /// Anzeigenamen wählen (nach `nick_required` → `session`) bzw. im Profil ändern (→ `nick_changed` und `profile`)
    SetNick {
        nick: String,
    },
    /// Emotes für die Auswahl im Spiel festlegen (Profil) → `card_backs`
    SetEmoteSlots {
        ids: Vec<String>,
    },
    /// Eigenes Profilbild (Base64, im Browser schon verkleinert) → `avatar_changed`
    SetAvatar {
        data: String,
    },
    /// Eigenes Profilbild entfernen → `avatar_changed`
    RemoveAvatar,
    /// Emote im laufenden Spiel zeigen (Gegner und Zuschauer sehen es) → `emote`
    Emote {
        id: String,
    },
    /// Eigene Meldungen mit Status und Antwort → `my_reports`
    GetMyReports,
    /// Beendete Turniere → `tournament_history`
    GetTournamentHistory,
    /// Problem melden (Fehler, Spieler, Sonstiges) → `report_received`
    Report {
        category: TicketCategory,
        text: String,
        /// Bei „Spieler melden“: Name des Spielers
        #[serde(default)]
        reported_player: Option<String>,
        #[serde(default)]
        context: TicketContext,
        /// Screenshots als Base64 (höchstens 3, vom Client verkleinert)
        #[serde(default)]
        images: Vec<String>,
    },
}

#[derive(Debug, Clone, Serialize, ts_rs::TS)]
pub struct UserInfo {
    pub id: i64,
    pub name: String,
    pub avatar: String,
}

#[derive(Debug, Clone, Serialize, ts_rs::TS)]
pub struct QueueEntry {
    pub name: String,
    pub avatar: String,
    pub mode: String,
}

#[derive(Debug, Clone, Serialize, ts_rs::TS)]
pub struct GameSummary {
    pub game_id: String,
    pub mode: String,
    pub players: [PlayerInfo; 2],
    pub spectators: usize,
}

/// Öffentliche Infos zu einem Spieler im Spiel.
#[derive(Debug, Clone, Serialize, ts_rs::TS)]
pub struct PlayerInfo {
    pub name: String,
    pub avatar: String,
    pub bot: bool,
    /// Bei KI: wessen Deck sie spielt
    #[serde(skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub deck_owner: Option<String>,
    /// Name des gespielten Decks
    pub deck_name: String,
    pub connected: bool,
    /// Sekunden, bis ein getrennter Spieler automatisch verliert
    #[serde(skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub forfeits_in: Option<u64>,
    /// Rundentimer, solange dieser Spieler handeln muss
    #[serde(skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub turn_timer: Option<TurnTimer>,
    /// Zuschauer sehen die Hand dieses Spielers nicht (Spieler-Einstellung)
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    #[ts(optional, as = "Option<bool>")]
    pub hides_hand: bool,
    /// Bild der Kartenrückseite dieses Spielers; fehlt → Standard
    #[serde(skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub card_back: Option<String>,
}

#[derive(Debug, Clone, Copy, Serialize, ts_rs::TS)]
pub struct TurnTimer {
    /// Restzeit beim Senden
    pub remaining_ms: u64,
    /// Gesamtzeit dieses Zugs (für die Anzeige als Balken)
    pub total_ms: u64,
    /// Letzter Zug wurde verpasst und automatisch gespielt → verkürzte Zeit
    pub missed: bool,
}

#[derive(Debug, Clone, Serialize, ts_rs::TS)]
#[ts(export)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum ServerMsg {
    Session {
        session: String,
        user: UserInfo,
        decks: Vec<DeckInfo>,
        modes: Vec<ModeInfo>,
        bots_enabled: bool,
        /// Erlaubte Deckgröße (Dev-Panel)
        deck_rules: DeckRules,
        /// Eigene Konto-Einstellungen
        prefs: PlayerPrefs,
        /// Oberflächen-Einstellungen des Kontos; fehlt = noch nie gespeichert (das Gerät lädt seine hoch)
        ui_prefs: Option<crate::prefs::UiPrefs>,
        /// Arena-Münzen
        coins: i64,
        /// Gekaufter Hintergrund außerhalb von Spielen; fehlt → Hintergrund aus `assets`
        background: Option<EquippedBackground>,
        /// Funktionen für alle an/aus (Dev-Panel)
        features: BTreeMap<String, bool>,
        /// Warp-Dauer, Turnierkarte (Dev-Panel)
        ui: crate::settings::UiSettings,
        /// Draft-Turniere möglich (sonst kein Turnier-Bereich in der Lobby)
        tournaments: bool,
        /// Live-Assets: Zuordnung von Musik, Soundeffekten, Hintergrund (Dev-Panel)
        #[ts(type = "unknown")]
        assets: serde_json::Value,
        /// Laufendes Spiel des Users (nach Reconnect). `None` → Client verwirft
        /// einen evtl. noch angezeigten alten Spiel- oder Zuschauerstand.
        game_id: Option<String>,
    },
    /// Einstellungen haben sich geändert (Dev-Panel) – gilt sofort in der Lobby
    Config {
        modes: Vec<ModeInfo>,
        bots_enabled: bool,
        deck_rules: DeckRules,
        features: BTreeMap<String, bool>,
        ui: crate::settings::UiSettings,
        tournaments: bool,
        #[ts(type = "unknown")]
        assets: serde_json::Value,
    },
    Lobby {
        queue: Vec<QueueEntry>,
        games: Vec<GameSummary>,
    },
    Queued {
        mode: String,
    },
    QueueLeft,
    Game {
        game_id: String,
        version: u64,
        players: [PlayerInfo; 2],
        view: Box<GameView>,
        events: Vec<Event>,
    },
    /// Profil des angemeldeten Spielers
    Profile {
        /// Eigenes Konto (Name + Passwort) – sonst pr0data
        own_account: bool,
        /// Konto angelegt (eigene Konten)
        #[serde(skip_serializing_if = "Option::is_none")]
        #[ts(optional)]
        created_at: Option<String>,
        /// Anmeldename (eigene Konten) – sieht nur der Spieler selbst
        #[serde(skip_serializing_if = "Option::is_none")]
        #[ts(optional)]
        login_name: Option<String>,
        /// Anzeigename von einem Admin festgelegt (nicht änderbar)
        nick_locked: bool,
        /// Anzeigename erst ab dann (UTC) wieder änderbar; fehlt = jetzt
        #[serde(skip_serializing_if = "Option::is_none")]
        #[ts(optional)]
        nick_change_after: Option<String>,
        games: u32,
        wins: u32,
        wins_vs_human: u32,
        wins_vs_ai: u32,
        best_streak: i64,
        /// Platz in der Rangliste gegen Menschen bzw. gegen die KI; fehlt = nicht drin
        #[serde(skip_serializing_if = "Option::is_none")]
        #[ts(optional)]
        rank_pvp: Option<u32>,
        #[serde(skip_serializing_if = "Option::is_none")]
        #[ts(optional)]
        rank_ai: Option<u32>,
        coins: i64,
        /// Profilbild von einem Admin gesperrt (nicht änderbar)
        avatar_locked: bool,
    },
    /// Profilbild geändert (auch wenn ein Admin es entfernt hat); leer = keins
    AvatarChanged {
        avatar: String,
        locked: bool,
    },
    /// Passwort geändert: neue Sitzung für dieses Gerät
    PasswordChanged {
        session: String,
    },
    /// Eigene Daten (Datenauskunft, wie im Dev-Panel)
    MyData {
        #[ts(type = "Record<string, unknown>")]
        data: serde_json::Value,
    },
    /// Emote eines Spielers im laufenden Spiel
    Emote {
        game_id: String,
        seat: crate::engine::Seat,
        image: String,
        name: String,
    },
    /// Draft-Runde: aktueller Stand für diesen Spieler
    Draft {
        draft: Box<crate::draft_session::DraftState>,
    },
    /// Draft-Runde beendet ohne Spiel (abgebrochen oder verlassen) – Client zurück zur Lobby
    DraftClosed {
        id: String,
    },
    /// Alle Turniere (offen, laufend, gerade beendet) – nach jeder Änderung an alle
    Tournaments {
        tournaments: Vec<crate::tournament::TournamentView>,
    },
    /// Spiel ist beendet und abgeschlossen – Client kann zur Lobby
    GameClosed {
        game_id: String,
    },
    SpectateLeft,
    Decks {
        decks: Vec<DeckInfo>,
    },
    History {
        matches: Vec<GameResult>,
    },
    /// Zwei Ranglisten: gegen Menschen und gegen die KI
    Leaderboard {
        pvp: Vec<LeaderboardEntry>,
        ai: Vec<LeaderboardEntry>,
        /// im Dev-Panel neu begonnen: zählt seit (UTC, `JJJJ-MM-TT hh:mm:ss`); fehlt = alle Spiele
        since: Option<String>,
    },
    /// Alle Karten des Users (Deck-Editor)
    Collection {
        cards: Vec<OwnedCard>,
        /// Ausgeschaltete Kartensets – deren Karten können nicht ins Deck
        disabled_sets: Vec<String>,
        /// einzeln ausgeschaltete Karten (Basis-IDs) – können nicht ins Deck
        disabled_cards: Vec<i64>,
    },
    /// Meldung angekommen (Antwort auf `report`), mit Nummer
    ReportReceived {
        id: i64,
    },
    /// Eigene Meldungen, neueste zuerst (Antwort auf `get_my_reports`)
    MyReports {
        reports: Vec<PlayerTicket>,
    },
    TournamentHistory {
        tournaments: Vec<crate::tournament::TournamentRecord>,
        /// im Dev-Panel neu begonnen: zeigt Turniere seit (UTC); fehlt = alle
        since: Option<String>,
    },
    /// Kartenrückseiten (Antwort auf `get_card_backs`, `buy_card_back`, `set_deck_card_back`)
    Boosters {
        packs: Vec<crate::boosters::PackView>,
        coins: i64,
    },
    Pulls {
        cards: Vec<crate::boosters::PullView>,
        /// ziehbare Karten je Set (Fortschritt „gesammelt/gesamt“)
        sets: Vec<crate::boosters::SetTotal>,
    },
    Upgraded {
        steps: Vec<crate::boosters::UpgradeStep>,
    },
    /// Gezogene Karten, je geöffnetem Pack eine Liste
    BoostersOpened {
        pack_id: String,
        packs: Vec<Vec<crate::boosters::PulledCard>>,
    },
    CardBacks {
        backs: Vec<CardBackView>,
        coins: i64,
        coin_rules: CoinRules,
        /// Eigene Wahl je Deck (Deck-ID → Rückseiten-ID)
        #[ts(type = "Record<number, string>")]
        deck_backs: BTreeMap<i64, String>,
        /// Gilt für Decks ohne eigene Wahl
        default_back: String,
        /// Gewählter Hintergrund; fehlt → Hintergrund aus `assets`
        background: Option<EquippedBackground>,
        /// Emotes in der Auswahl im Spiel (IDs, Reihenfolge = Plätze)
        emote_slots: Vec<String>,
        /// So viele Plätze hat jeder (Dev-Panel)
        emote_slot_count: u32,
    },
    /// Nach einem Spiel: verdiente Münzen, neuer Stand, neu freigeschaltete Rückseiten
    Rewards {
        earned: u32,
        coins: i64,
        unlocked: Vec<CardBackView>,
    },
    /// Konto-Einstellungen gespeichert (Antwort auf `set_prefs`)
    Prefs {
        prefs: PlayerPrefs,
    },
    /// Antwort auf `check_deck`: `problem` = warum nicht gespielt werden darf
    DeckCheck {
        deck_id: i64,
        #[serde(skip_serializing_if = "Option::is_none")]
        #[ts(optional)]
        problem: Option<UserError>,
    },
    Deck {
        deck: DeckDetail,
    },
    DeckSaved {
        deck_id: i64,
    },
    DeckDeleted {
        deck_id: i64,
    },
    /// Fehler: `code` übersetzt das Frontend, `message` ist der deutsche Rückfall
    Error {
        #[serde(flatten)]
        error: UserError,
    },
    /// Allgemeiner Hinweis (z.B. Server-Neustart), aufgebaut wie ein Fehler: Code + deutscher Rückfall
    Notice {
        #[serde(flatten)]
        notice: UserError,
    },
    /// Verbindung wurde durch eine neuere ersetzt (z.B. zweiter Tab)
    Replaced,
    /// Ein Admin hat das Konto bzw. alle Daten gelöscht – abmelden
    AccountDeleted,
    /// Eigenes Konto ohne Anzeigenamen: erst `set_nick`, dann kommt `session`. `session` = Sitzung zum Fortsetzen.
    NickRequired {
        session: String,
    },
    /// Ein Admin hat den Anzeigenamen zurückgesetzt – neu verbinden, dann einen neuen wählen
    NickReset,
    /// Anzeigename geändert (selbst im Profil oder von einem Admin)
    NickChanged {
        name: String,
        by_admin: bool,
    },
}

impl ServerMsg {
    pub fn error(error: impl Into<UserError>) -> Self {
        ServerMsg::Error { error: error.into() }
    }
}
