# Durchlauf: Wie eine Aktion durch den Code läuft

Einstieg in den Code. Klassen und Funktionen mit Datei-Hinweis (`datei:zeile`, Stand 2026-10-09).
Die Diagramme sind Mermaid – GitHub und JetBrains-IDEs zeigen sie als Grafik.

Durchgespielt wird ein Beispiel von Anfang bis Ende:
1. Login
2. Spiel gegen die KI starten
3. **Angriff mit Rapidfire** (Modus Adventure)
4. Antwort an beide Spieler
5. Spielende

---

## 0. Überblick: Wer redet mit wem

```mermaid
flowchart LR
  subgraph Browser["Browser · frontend/src"]
    V["Views<br/>LobbyView · GameView · DeckEditorView<br/><i>views/*.vue</i>"]
    S["Stores (Pinia)<br/>session · lobby · game · decks · settings<br/><i>stores/*.ts</i>"]
    C["Verbindung<br/>send() · handle()<br/><i>services/connection.ts</i>"]
    V -- "Klick → act()" --> C
    C -- "Server-Nachricht → Store" --> S
    S -- "reaktiv" --> V
  end

  subgraph Backend["Arena-Server · backend/src"]
    WS["WebSocket<br/>run() · dispatch()<br/><i>net/ws.rs</i>"]
    HUB["Hub<br/>User, Warteschlange, Spiele<br/><i>hub.rs</i>"]
    ACT["GameActor<br/>1 Task pro Spiel<br/><i>game/actor.rs</i>"]
    ENG["Engine + Modi<br/>reine Spielregeln<br/><i>engine/*, modes/*</i>"]
    DATA["DataSource<br/><i>data.rs → api/client.rs</i>"]
    WS --> HUB --> ACT --> ENG
    HUB --> DATA
    ACT -- "Ergebnis" --> DATA
  end

  PR0[("pr0data<br/>bzw. devapi")]
  C <-- "WebSocket /ws (JSON)" --> WS
  DATA <-- "HTTPS + X-ARENA-KEY" --> PR0
```

**Grundregel:** Das Frontend enthält keine Spielregeln. Es schickt Wünsche (`action`) und zeigt an, was der Server zurückschickt (`game` mit `view`). Die Regeln stehen nur in `engine/` und `modes/`.

---

## 1. Login: vom pr0data-Token zur Sitzung

```mermaid
sequenceDiagram
  autonumber
  actor U as Spieler
  participant PR0 as pr0data / devapi<br/><i>devapi/src/main.rs</i>
  participant CON as connection.ts<br/>connect()
  participant WS as net/ws.rs<br/>run() · authenticate()
  participant JWT as JwtValidator<br/><i>auth/jwt.rs:68</i>
  participant SES as SessionSigner<br/><i>session.rs:56</i>
  participant DATA as Pr0Data<br/><i>data.rs</i>
  participant HUB as Hub<br/><i>hub.rs:84 connect()</i>

  U->>PR0: Login
  PR0-->>U: Weiterleitung zur Arena ?userToken=JWT
  U->>CON: Seite lädt (App.vue onMounted)
  CON->>CON: takeTokenFromUrl() – Token aus URL entfernen
  CON->>WS: {type:"authenticate", token}
  WS->>JWT: validate(token) – Signatur, exp, nbf, iss/aud
  JWT-->>WS: User (ID, Name, Avatar)
  WS->>SES: issue(user) → signierte Session-ID
  WS->>DATA: user_decks(user_id) → pr0data getuserdecks
  WS-->>CON: {type:"session", session, decks, modes, game_id}
  WS->>HUB: connect(user, tx) → Outbox
  CON->>CON: handle("session") → saveSession() in localStorage
  Note over CON: Bei Reconnect statt JWT:<br/>{type:"resume", session} → SessionSigner::verify (session.rs:64)
```

---

## 2. Spiel gegen die KI starten

```mermaid
sequenceDiagram
  autonumber
  participant LV as LobbyView.vue<br/>play()
  participant CON as connection.ts<br/>send()
  participant WS as net/ws.rs<br/>RateLimit · dispatch()
  participant HUB as Hub<br/><i>hub.rs</i>
  participant REG as Registry<br/><i>modes/mod.rs:53 get()</i>
  participant DATA as Pr0Data<br/><i>data.rs</i>
  participant MODE as Chaos (Adventure)<br/><i>modes/chaos.rs create()</i>
  participant ACT as GameActor<br/><i>game/actor.rs:149 spawn()</i>

  LV->>CON: {type:"queue_join", mode:"chaos", deck_id, vs_bot:true}
  CON->>WS: JSON
  WS->>WS: allow() + allow_expensive() (ws.rs:45/59)
  WS->>HUB: queue_join() (hub.rs:204)
  HUB->>REG: settings.get().registry.get("chaos")
  HUB->>HUB: Spiel-ID reservieren → tokio::spawn(start_game) (hub.rs:309)
  HUB->>DATA: load_seat(): user_decks + deck_cards (Besitz prüfen)
  HUB->>DATA: load_seat(Bot): random_deck(≠ eigener User)
  HUB->>MODE: create([deck1, deck2], seed)
  MODE-->>HUB: ChaosGame (als Game-Trait-Objekt)
  HUB->>ACT: spawn(id, game, players, …) + Absturz-Überwachung
  ACT-->>CON: {type:"game", version:1, view, events:[]}
  CON->>CON: handle("game") → useGameStore().apply()
  Note over LV: App.vue wechselt zu GameView, weil game.current gesetzt ist
```

---

## 3. Ein Angriff mit Rapidfire (PAP-artig, mit allen Prüfungen)

Spieler wählt eine Karte, merkt **⚡ Rapidfire** vor und klickt die Eigenschaft „Angriff“.

```mermaid
flowchart TD
  A(["Klick auf Eigenschaft<br/><b>StatPicker.vue</b> → emit('pick')"]) --> B["<b>GameView.vue</b> attack(stat)<br/>→ act({kind:'attack', card_id, stat, ability:'overload'})"]
  B --> B1{"game.waiting?<br/><i>stores/game.ts</i>"}
  B1 -- ja --> Z1(["nichts tun<br/>(Doppelklick-Schutz)"])
  B1 -- nein --> C["<b>connection.ts</b> send()<br/>waiting = true"]
  C --> D["<b>net/ws.rs</b> run(): Text empfangen"]
  D --> D1{"RateLimit::allow()<br/><i>ws.rs:45</i>"}
  D1 -- nein --> Z2(["Fehler „Zu viele Aktionen“<br/>(Dauerflut → Trennung)"])
  D1 -- ja --> E["serde: ClientMsg::Action<br/><i>net/protocol.rs</i>"]
  E --> F["dispatch() → <b>Hub::action</b><br/><i>hub.rs:395</i>"]
  F --> F1{"User in einem Spiel?"}
  F1 -- nein --> Z3(["Fehler „Du bist in keinem Spiel“"])
  F1 -- ja --> G["GameCmd::Action über mpsc<br/>an den GameActor"]
  G --> H["<b>GameActor::handle</b><br/><i>game/actor.rs:216</i>"]
  H --> I["game.apply(seat, action)<br/>→ <b>ChaosGame::apply</b> <i>modes/chaos.rs</i>"]
  I --> I1{"check_battle_ability()<br/><i>chaos.rs:203</i><br/>bekannt? schon benutzt?<br/>genug Energie?"}
  I1 -- nein --> Y["RuleError"]
  I1 -- ja --> J["<b>ClassicGame::attack</b><br/><i>modes/classic.rs:118</i>"]
  J --> J1{"Phase Attack? am Zug?<br/>Karte auf der Hand?<br/>Eigenschaft auf der Karte?"}
  J1 -- nein --> Y
  J1 -- ja --> K["Karte aus der Hand → played<br/>Phase → Defend<br/><i>engine/table.rs</i>"]
  K --> L["spend(): Energie −1,<br/>mods.bonus = +10<br/><i>chaos.rs:222</i>"]
  L --> M["Events: Attacked, AbilityUsed"]
  M --> N(["<b>GameActor::broadcast</b><br/>→ Abschnitt 4"])
  Y --> Y1["Fehler + aktueller Stand<br/>nur an diesen Spieler (Resync)<br/><i>actor.rs send_state</i>"]
  Y1 --> Y2(["Client: waiting = false,<br/>Meldung anzeigen"])
```

Danach ist der Gegner (hier die KI) dran: `GameActor` plant über `bot_due` einen Zug. `bots::choose()` (`bots.rs`) sieht nur die eigene gefilterte View. Der Konter läuft durch dieselbe Kette: `ChaosGame::apply` → `ClassicGame::defend` (`classic.rs:141`) → **`resolve()`** (`classic.rs:147`). Dort werden die Werte verglichen (+10 Rapidfire, max. 99), Schild/`blocked` berücksichtigt und Punkte vergeben. `after_battle()` (`chaos.rs:351`) gibt dem Verlierer Energie.

---

## 4. Antwort an beide Spieler – mit Sichtfilter

```mermaid
sequenceDiagram
  autonumber
  participant ACT as GameActor::broadcast<br/><i>game/actor.rs:368</i>
  participant G as ChaosGame::view<br/><i>modes/chaos.rs</i>
  participant T as Table::player_views<br/><i>engine/table.rs:203</i>
  participant VW as Viewer::may_see_hand_of<br/><i>engine/view.rs:29</i>
  participant OB as Outbox::send<br/><i>game/actor.rs</i>
  participant WS as net/ws.rs run()
  participant CON as connection.ts handle()
  participant ST as stores/game.ts apply()
  participant UI as GameView · BattlePanel · AbilityBar

  ACT->>ACT: version += 1
  loop für Spieler 1, Spieler 2, Zuschauer
    ACT->>G: view(Viewer::Player(seat) / Spectator)
    G->>T: player_views(viewer)
    T->>VW: darf dieser Betrachter die Hand sehen?
    VW-->>T: eigene Hand ja, Gegnerhand nein (Zuschauer: ja)
    G-->>ACT: GameView (+ allowed, extra: Energie, Fähigkeiten)
    ACT->>OB: ServerMsg::Game {version, players, view, events}
  end
  OB->>WS: begrenzter Puffer (256) – voll → Verbindung trennen
  WS-->>CON: JSON
  CON->>ST: apply(msg): ältere version verwerfen, waiting = false
  ST->>ST: Events → lastBattle, Sounds, Expedition-Meldung
  ST-->>UI: reaktiv: Spielbrett, Kampf-Panel, Fähigkeiten-Leiste
```

**Merke:** Die **View ist die Wahrheit**, `events` dienen nur für Animationen und Sounds. Geht ein Event verloren, stimmt die Anzeige trotzdem, weil die nächste View alles enthält.

---

## 5. Spielende

```mermaid
flowchart LR
  A["resolve(): Punktziel erreicht<br/><i>classic.rs</i>"] --> B["Table::finish(outcome)<br/><i>engine/table.rs</i>"]
  B --> C["broadcast: View mit outcome<br/><i>actor.rs</i>"]
  C --> D["GameActor::close<br/><i>actor.rs:391</i>"]
  D --> E["game_closed an alle"]
  D --> F["result::build → submit_result<br/>mit Retry (2s/10s/30s)<br/><i>game/result.rs, data.rs</i>"]
  D --> G["Hub::game_closed<br/><i>hub.rs:373</i><br/>User frei, Lobby aktualisieren"]
  E --> H["Frontend: ResultOverlay<br/>„Zur Lobby“ → game.clear()"]
```

Andere Spielenden laufen denselben Weg, nur mit anderem `EndReason`: Aufgabe (`GameCmd::Forfeit`), zu lange getrennt bzw. inaktiv (`GameActor::on_deadline`), Admin, Server-Neustart (`GameCmd::Abort`). Stürzt der Task ab, greift die Überwachung aus `GameActor::spawn` → `Hub::game_crashed`.

---

## 6. Wo finde ich was?

| Ich will … | Datei |
|---|---|
| eine Spielregel ändern | `backend/src/modes/classic.rs`, `supertrumpf.rs`, `chaos.rs` (Adventure) |
| einen neuen Modus anlegen | Datei in `backend/src/modes/` + eine Zeile in `modes/mod.rs` (`MODES`); Anzeige optional in `frontend/src/modes/index.ts` |
| Werte (Energie, Kosten, Punkte) ändern | `backend/settings.toml` bzw. pr0data `getsettings` |
| ändern, wer was sieht | `backend/src/engine/view.rs` (`may_see_hand_of`), modusspezifisch in `view()` des Modus |
| eine neue Client-Nachricht | `backend/src/net/protocol.rs` + `net/ws.rs` (`dispatch`) + `frontend/src/protocol.ts` + `services/connection.ts` |
| das Spielbrett ändern | `frontend/src/views/GameView.vue`, Bausteine in `frontend/src/components/` |
| Farben/Abstände/Buttons | `frontend/src/style.css` (Variablen oben) |
| Sounds/Musik | `frontend/public/audio/` (siehe README dort) |
| pr0data-Aufrufe | `backend/src/data.rs` (Trait `DataSource`) → `api/client.rs` |
| Tests | `backend/src/**` (`#[cfg(test)]`), `backend/tests/ws.rs` (WebSocket) |
