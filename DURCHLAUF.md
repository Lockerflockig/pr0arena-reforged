# Durchlauf: Wie eine Aktion durch den Code läuft

Einstieg in den Code (Stand 2026-10-09). Jedes Diagramm ist bewusst schmal gehalten; die Details stehen in der Tabelle darunter (`datei:zeile`).
**Größer ansehen:** `DURCHLAUF.html` im Browser öffnen (Zoom, Vollbild per Klick).

Beispiel von Anfang bis Ende:
1. Login
2. Spiel gegen die KI starten
3. **Angriff mit Rapidfire** (Modus Adventure)
4. Antwort an beide Spieler
5. Spielende

---

## 0. Überblick: Wer redet mit wem

```mermaid
flowchart TD
  V["Views<br/>Lobby · Game · Decks"] -- Klick --> C["connection.ts"]
  C -- Nachricht --> S["Stores<br/>session · lobby · game"]
  S -- reaktiv --> V
  C <== "WebSocket /ws" ==> WS["ws.rs"]
  WS --> HUB["Hub"]
  HUB --> ACT["GameActor<br/>1 pro Spiel"]
  ACT --> ENG["Engine + Modi<br/>Spielregeln"]
  HUB --> DATA["DataSource"]
  ACT -- Ergebnis --> DATA
  DATA <== HTTPS ==> PR0[("pr0data<br/>/ devapi")]
```

| Baustein | Datei | Aufgabe |
|---|---|---|
| Views | `frontend/src/views/*.vue` | Anzeige, Klicks |
| Stores | `frontend/src/stores/*.ts` | aktueller Stand im Browser (keine Regeln) |
| connection | `frontend/src/services/connection.ts` | WebSocket: `send()`, `handle()`, Reconnect |
| ws | `backend/src/net/ws.rs` | Login, Ratenbegrenzung, `dispatch()` |
| Hub | `backend/src/hub.rs` | User, Warteschlange, laufende Spiele |
| GameActor | `backend/src/game/actor.rs` | ein Task pro Spiel, besitzt den Zustand |
| Engine + Modi | `backend/src/engine/*`, `backend/src/modes/*` | reine Spielregeln, keine Netzwerk-/API-Aufrufe |
| DataSource | `backend/src/data.rs` → `api/client.rs` | pr0data-Aufrufe |

**Grundregel:** Das Frontend schickt nur Wünsche (`action`) und zeigt an, was der Server zurückschickt (`game` mit `view`). Spielregeln gibt es nur im Backend.

---

## 1. Login

```mermaid
sequenceDiagram
  autonumber
  participant B as Browser
  participant WS as ws.rs
  participant J as JwtValidator
  participant H as Hub
  B->>WS: authenticate(JWT)
  WS->>J: validate
  J-->>WS: User
  WS-->>B: session + Decks
  WS->>H: connect
```

| # | Wo | Was passiert |
|---|---|---|
| – | `devapi/src/main.rs` bzw. pr0data | Login, Weiterleitung zur Arena mit `?userToken=JWT` |
| – | `connection.ts` `connect()` → `takeTokenFromUrl()` | Token aus der URL holen und sofort entfernen |
| 1 | `connection.ts` → `ws.rs` `run()` / `authenticate()` (`ws.rs:105`) | erste Nachricht `{type:"authenticate", token}` |
| 2–3 | `auth/jwt.rs:68` `JwtValidator::validate` | Signatur, `exp`, `nbf`, `iss`/`aud` prüfen |
| 4 | `session.rs:56` `SessionSigner::issue`, `data.rs` `user_decks` | signierte Session-ID erzeugen, Decks bei pr0data laden; Antwort `session` |
| 5 | `hub.rs:84` `Hub::connect` | Verbindung registrieren (`Outbox`), alte Verbindung ersetzen |
| – | `connection.ts` `handle("session")` | Session-ID in `localStorage`; bei Reconnect später `resume` → `session.rs:64` `verify` |

---

## 2. Spiel gegen die KI starten

```mermaid
sequenceDiagram
  autonumber
  participant B as Browser
  participant H as Hub
  participant D as DataSource
  participant M as Modus
  participant A as GameActor
  B->>H: queue_join
  H->>D: Decks laden
  H->>M: create
  M-->>H: Spiel
  H->>A: spawn
  A-->>B: game (Version 1)
```

| # | Wo | Was passiert |
|---|---|---|
| 1 | `LobbyView.vue` `play()` → `ws.rs` (`RateLimit`) → `hub.rs:204` `queue_join` | Modus prüfen (`Registry::get`, `modes/mod.rs:53`), Spiel-ID reservieren |
| 2 | `hub.rs:309` `start_game` → `hub.rs:293` `load_seat` | eigenes Deck (Besitz prüfen), Bot-Deck per `random_deck` |
| 3–4 | `modes/chaos.rs` `Chaos::create` | Decks mischen, Starthände ziehen → `ChaosGame` |
| 5 | `game/actor.rs:149` `GameActor::spawn` | Task starten, Absturz-Überwachung |
| 6 | `connection.ts` `handle("game")` → `stores/game.ts` `apply()` | `App.vue` wechselt zur `GameView` |

---

## 3. Angriff mit Rapidfire (Ablaufplan)

```mermaid
flowchart TD
  A(["Eigenschaft geklickt"]) --> B{"Antwort<br/>ausstehend?"}
  B -- ja --> X1(["ignorieren"])
  B -- nein --> C["send()"]
  C --> D{"Rate-Limit<br/>ok?"}
  D -- nein --> X2(["Fehler"])
  D -- ja --> E{"im Spiel?"}
  E -- nein --> X2
  E -- ja --> F["GameActor"]
  F --> G{"Fähigkeit<br/>erlaubt?"}
  G -- nein --> X3(["Fehler +<br/>Resync"])
  G -- ja --> H{"Angriff<br/>gültig?"}
  H -- nein --> X3
  H -- ja --> I["Karte spielen<br/>Energie −1, +10"]
  I --> J(["broadcast"])
```

| Schritt | Wo | Was passiert |
|---|---|---|
| Eigenschaft geklickt | `StatPicker.vue` → `GameView.vue` `attack()` → `act()` (`GameView.vue:83`) | Aktion `{kind:"attack", card_id, stat, ability:"overload"}` |
| Antwort ausstehend? | `stores/game.ts` `waiting` | Doppelklick-Schutz |
| send() | `connection.ts:63` | JSON über den WebSocket |
| Rate-Limit ok? | `ws.rs:45` `RateLimit::allow` | Dauerflut → Verbindung trennen |
| im Spiel? | `ws.rs:259` `dispatch` → `hub.rs:395` `Hub::action` | sonst „Du bist in keinem Spiel“; weiter per `GameCmd::Action` |
| GameActor | `game/actor.rs:216` `handle` → `ChaosGame::apply` (`modes/chaos.rs`) | |
| Fähigkeit erlaubt? | `chaos.rs:203` `check_battle_ability` | bekannt? schon benutzt? genug Energie? |
| Angriff gültig? | `classic.rs:118` `ClassicGame::attack` | Phase, am Zug, Karte auf der Hand, Eigenschaft auf der Karte |
| Karte spielen | `engine/table.rs` + `chaos.rs:222` `spend` | Phase → Konter; Rapidfire merkt sich +10 |
| Fehler + Resync | `actor.rs` `send_state` | Fehlermeldung + aktueller Stand nur an diesen Spieler |
| broadcast | `actor.rs:368` | → Abschnitt 4 |

**Danach (Konter):** `bots.rs` `choose()` → `ChaosGame::apply` → `classic.rs:141` `defend` → `classic.rs:147` **`resolve()`**:
- Werte vergleichen, dabei +10 durch Rapidfire (höchstens 99)
- Schild bzw. `blocked` berücksichtigen
- Punkte vergeben

Anschließend gibt `chaos.rs:351` `after_battle()` dem Verlierer Energie.

---

## 4. Antwort an beide Spieler (mit Sichtfilter)

```mermaid
sequenceDiagram
  autonumber
  participant A as GameActor
  participant G as Modus.view
  participant B as Browser
  A->>A: version + 1
  loop je Spieler / Zuschauer
    A->>G: view(Betrachter)
    G-->>A: gefilterte View
    A->>B: game(version, view, events)
  end
  B->>B: Store ersetzen
```

| # | Wo | Was passiert |
|---|---|---|
| 1 | `actor.rs:368` `broadcast` | neue Version |
| 2–3 | `ChaosGame::view` → `engine/table.rs:203` `player_views` → `engine/view.rs:29` `may_see_hand_of` | eigene Hand sichtbar, Gegnerhand nur als Anzahl (Zuschauer: alles); dazu `allowed` und `extra` (Energie, Fähigkeiten) |
| 4 | `actor.rs` `Outbox::send` → `ws.rs` `run()` | begrenzter Puffer (256), voll → Verbindung trennen |
| 5 | `connection.ts` `handle` → `stores/game.ts` `apply` | ältere Versionen verwerfen; Events nur für Kampf-Panel, Sounds, Meldungen |

**Merke:** Die View ist die Wahrheit. Geht ein Event verloren, stimmt die Anzeige trotzdem, weil die nächste View alles enthält.

---

## 5. Spielende

```mermaid
flowchart TD
  A["resolve:<br/>Punktziel erreicht"] --> B["finish(outcome)"]
  B --> C["broadcast"]
  C --> D["close"]
  D --> E["game_closed<br/>an alle"]
  D --> F["Ergebnis melden<br/>(mit Retry)"]
  D --> G["Hub gibt<br/>Spieler frei"]
```

| Schritt | Wo |
|---|---|
| resolve / finish | `modes/classic.rs`, `engine/table.rs` `finish` |
| close | `game/actor.rs:391` |
| Ergebnis melden | `game/result.rs` `build` → `data.rs` `submit_result` (Retry nach 2 s / 10 s / 30 s) |
| Spieler freigeben | `hub.rs:373` `game_closed` |
| Anzeige | Frontend `ResultOverlay.vue` → „Zur Lobby“ → `game.clear()` |

Andere Spielenden laufen denselben Weg: Aufgabe (`GameCmd::Forfeit`), zu lange getrennt oder inaktiv (`GameActor::on_deadline`), Admin, Server-Neustart (`GameCmd::Abort`). Stürzt der Task ab, greift die Überwachung aus `GameActor::spawn` → `Hub::game_crashed`.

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
