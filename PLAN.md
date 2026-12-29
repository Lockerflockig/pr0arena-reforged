# pr0arena – Umbauplan

Stand: 2026-10-17 · Status: **Phasen 0–8 umgesetzt, dazu Integrität und Shop; nächster Schritt: eigene Konten und Karten (Abschnitt 5), offene Punkte in Abschnitt 4**

## 0. Ausgangslage

### Gemeldete Hauptprobleme
1. **Desync der Spielstände** zwischen Server und Clients
2. **Spiele werden nicht sauber beendet** (hängen, kein Ergebnis, kein Aufräumen)
3. **Anzeigefehler im Zuschauermodus**

Viele davon wurden schon geflickt, aber eher „messy als richtig“. Der Umbau soll die **Ursachen** beseitigen, nicht weitere Symptome.

### Ursachen im Code
| Ursache | Wo | führt zu |
|---|---|---|
| Server schickt nur Deltas („Karte gespielt“, „Punkt +1“), Client baut den Zustand selbst nach | `messages/server.rs`, `stores/gameStore.ts` | **Desync** (ein verlorenes oder doppeltes Event, und der Client liegt falsch) |
| Zuschauer-Client **errät** Kämpfe aus Punkte-Differenzen und Phasenwechseln | `gameStore.ts:1129-1270` | **Zuschauer-Anzeigefehler** |
| Geteilter Zustand über `RwLock<HashMap>` + separates `ready_players`, Handler greifen parallel zu | `lib.rs`, `modes/traits.rs` | Race Conditions, **Desync** |
| Spielende wird in jedem Modus anders behandelt (Classic 2× kopiert, AI, Disconnect, Admin), Aufräumen per `tokio::spawn` + `sleep(5s)` | `modes/classic.rs`, `modes/ai.rs`, `handlers/disconnect.rs` | **Spiele enden nicht sauber** |
| `player_ready`-Handshake (Client meldet „Animation fertig“) | `modes/*::on_round_ready` | Spiel hängt, wenn ein Client die Meldung nicht schickt |
| Spielmodus-Logik über ~8 Dateien verteilt (`if gamemode == "chaos"`) | `models/game.rs`, `game_setup.rs`, `helpers.rs`, `disconnect.rs`, … | Modi schwer änderbar |
| Ein `API_KEY` = API-Schlüssel + JWT-Secret + Admin-Passwort, Fallback `user_def456` hartcodiert | `config.rs`, `lib.rs:188`, `handlers/admin.rs` | Sicherheit |
| JWT kommt per URL und liegt dauerhaft in `localStorage`; es enthält den pr0data-API-Token des Users im Klartext | `services/websocket.ts` | Sicherheit |

---

## 1. Zielarchitektur

### 1.1 Server = Wahrheit, Client = Anzeige, **ohne geheime Infos zu verraten**

Der Server schickt jedem Teilnehmer eine **auf ihn zugeschnittene View**, keinen Rohzustand. Geheime Infos werden **auf dem Server** herausgefiltert, bevor etwas das Netzwerk verlässt.

| Info | Spieler über sich selbst | Spieler über Gegner | Zuschauer |
|---|---|---|---|
| Handkarten (Classic) / oberste Karte (Supertrumpf) | ✅ | ❌ nur **Anzahl** | ✅ alles* |
| Deck | nur Anzahl | nur Anzahl | nur Anzahl (Reihenfolge nie, wird auch nicht angezeigt) |
| ausgespielte Gegnerkarte | – | erst **nach Aufdecken** | ✅ sofort* |
| Punkte, Phase, wer dran ist, Rundenlog | ✅ | ✅ | ✅ |
| `allowed_actions` | ✅ | – | – |

\* Zuschauer sehen standardmäßig alles. Später kommt eine Spieler-Einstellung „Meine Karten vor Zuschauern verbergen“ dazu, ergänzend zu einer Multi-Account-Erkennung. Die View-Pipeline sieht dafür schon jetzt einen Schalter pro Spieler vor (`hide_from_spectators`, Standard `false`).

Weitere Regeln:
- Karten-IDs sind zufällige Instanz-IDs pro Spiel. Aus ihnen lässt sich keine Deck-Reihenfolge ableiten.
- Der Server prüft **jede** Aktion gegen den aktuellen Zustand, unabhängig davon, was der Client anzeigt. Ein manipulierter Client kann nur Aktionen schicken, die ohnehin erlaubt sind.
- Ein Test stellt sicher, dass in der serialisierten Gegner- und Zuschauer-View keine verdeckten Karten vorkommen.

```
Client ──action──▶ GameActor (1 tokio-Task pro Spiel, besitzt den Zustand allein)
                        │ engine.apply(action)   ← reine Funktion, kein IO
                        ▼
          pro Teilnehmer: redact(state, viewer) ──▶ { version, view, events[] }
```

### 1.2 Wie das die drei Hauptprobleme löst
**Desync**
- Pro Spiel gibt es genau einen Actor. Er bearbeitet Aktionen nacheinander, es gibt keine Locks und keine Races.
- Jede View hat eine `version`. Der Client ersetzt seinen Stand komplett durch die neueste View und verwirft ältere. Events sind nur Dekoration für Animationen: Fehlt eines, stimmt die Anzeige trotzdem.
- Bei Reconnect, einem neuen Tab oder einem Versionssprung schickt der Server die aktuelle View. Es gibt keinen Sonderpfad mehr.

**Spielende**
- Ein Spiel hat einen klaren Lebenszyklus: `Running → Finished(outcome) → Reported → Closed`.
- Es gibt **einen einzigen** Codepfad für jedes Spielende, egal ob durch Punkte, leere Karten, Aufgabe, Disconnect-Timeout oder Admin.
- Das Ergebnis wird mit Retry an die API gemeldet, danach räumt der Actor sich selbst auf. Ein Watchdog beendet Spiele ohne Aktivität.

**Zuschauer**
- Zuschauer bekommen dieselbe View-Pipeline wie Spieler, nur mit Zuschauer-Filter. Im Client wird nichts mehr geraten.

**Animations-Handshake**
- `player_ready` entfällt. Der Server wartet nie auf den Client. Der Client spielt Events in einer Warteschlange ab und zeigt danach die View.

### 1.3 Engine + Spielmodi als Plugins
```
backend/src/
  engine/          # reine Spiellogik, kein IO → unit-testbar
    state.rs       # GameState: Spieler, Hand, Deck, Punkte, Phase, Rundenlog
    rules.rs       # trait GameRules
    view.rs        # redact(): PlayerView / SpectatorView
    outcome.rs     # Spielende-Typen
  modes/
    mod.rs         # Registry – neuer Modus = 1 Datei + 1 Zeile hier
    classic.rs
    supertrumpf.rs # zweiter Modus nach Supertrumpf-Regeln
  bots/simple.rs   # KI als Gegnertyp → in jedem Modus nutzbar
  game/actor.rs    # Lebenszyklus, Disconnect-Timeout, (später) Rundentimer
  net/             # WebSocket, Auth, Session, Protokoll
  api/             # pr0data-API-Client
  config/          # Settings + Secrets getrennt
```

Ein Modus implementiert nur Regeln:
```rust
trait GameRules: Send + Sync {
    fn id(&self) -> &'static str;
    fn setup(&self, cfg: &ModeConfig, decks: [Deck; 2], rng) -> GameState;
    fn allowed_actions(&self, s: &GameState, p: Seat) -> Vec<Action>;
    fn apply(&self, s: &mut GameState, p: Seat, a: Action) -> Result<Vec<Event>, RuleError>;
    fn outcome(&self, s: &GameState) -> Option<Outcome>;
}
```
Gemeinsame Bausteine (Karte ziehen, Kampf auswerten, Zug wechseln) liegen in `engine/` und werden von den Modi wiederverwendet statt kopiert. Modus-Parameter stehen in `settings.toml` unter `[modes.<id>]`.

**Rundentimer (später):** Der Actor kennt pro Phase eine optionale Deadline und erzeugt bei Ablauf eine `Timeout`-Aktion. Dafür muss nur der Actor erweitert werden, die Modi bleiben unverändert.

**Chaos:** Der Modus wird nicht in die neue Engine übernommen. Der alte Code wird entfernt (bleibt in der Git-Historie) und Chaos später als Plugin neu gebaut.

### 1.4 Protokoll
- Client → Server: `authenticate`, `resume`, `queue_join{mode, deck, vs_bot}`, `queue_leave`, `action{…}`, `spectate`, `forfeit`, Deck-Editor-Nachrichten.
- Server → Client: `session`, `lobby`, `game{version, view, events}`, `error`.
- Kein `session_token` mehr pro Nachricht, die Auth gilt für die ganze Verbindung.
- TypeScript-Typen werden aus den Rust-Typen generiert (`ts-rs`), damit Frontend und Backend nicht auseinanderlaufen.

### 1.5 Login und Token (JWT-Format ist vorgegeben)
Das JWT von tcg.pr0data.com bleibt (HS256, enthält den User-API-Token). Wir begrenzen nur, wo es herumliegt:
1. Der Client schickt das JWT **einmal** (`authenticate`). Der Server prüft es und behält den User-API-Token nur im Speicher.
2. Der Server gibt eine **eigene, zufällige Session-ID** aus. Sie ist kurzlebig, nur serverseitig gültig und enthält nichts Verwertbares.
3. Der Client speichert nur diese Session-ID (`sessionStorage`). Das JWT wird nach dem Login nicht mehr dauerhaft gespeichert, `?userToken=` wird sofort aus der URL entfernt (das passiert schon).
4. Bei Reconnect nutzt der Client `resume{session_id}`. Ist die Session abgelaufen, braucht er einen neuen Login über pr0data.

### 1.6 Konfiguration und Secrets
| Art | Inhalt | Ablage |
|---|---|---|
| Server-Config | Port, Log-Level, Timeouts, API-URL | ENV (`backend/.env.example`) |
| Spieleinstellungen | max_score, Handgröße, Modi an/aus, Modus-Parameter, KI an/aus | Dev-Panel → `settings.toml` → Standardwerte (seit 2026-10-15 nicht mehr von pr0data) |
| Secrets | `PR0DATA_API_KEY`, `JWT_SECRET`, `ADMIN_TOKEN` | **verschlüsselt, nicht im Repo**, siehe unten |

- Jeder Zweck hat sein eigenes Secret, kein Wert wird mehrfach genutzt.
- Fehlt ein Secret, bricht der Server mit einer klaren Meldung ab. Es gibt keinen Fallback.
- Secrets werden als `SecretString` gehalten und nie geloggt.
- Der Server liest Secrets nur aus Dateien (`*_FILE` → `/run/secrets/...`). Im Container liegen sie nur im RAM (tmpfs).

**Entscheidung: Option 1 – Docker Swarm Secrets.**
- Lokale Entwicklung läuft mit `docker compose` und Dummy-Secrets als Dateien (`deploy/dev-secrets/`, gitignored, keine echten Keys).
- Produktion läuft über `docker stack deploy` mit Swarm Secrets. Ein Skript `deploy/build.sh` baut vorher die Images.

Abgewogene Optionen:
- **Option 1 – Docker Swarm Secrets (empfohlen):**
  - Single-Node-Swarm (`docker swarm init`) mit `docker secret create`.
  - Docker speichert die Secrets **verschlüsselt** und mountet sie nur in tmpfs, auf der Platte liegt keine Klartextdatei.
  - Kein Zusatztool nötig. Der Deploy läuft über `docker stack deploy` statt `docker compose up`, die Images werden vorher gebaut.
- **Option 2 – sops + age:**
  - `secrets.enc.yaml` liegt verschlüsselt auf dem Server, außerhalb des Repos.
  - `deploy.sh` entschlüsselt sie beim Start nach tmpfs und startet `docker compose`.
  - Bleibt bei normalem Compose, braucht aber einen age-Schlüssel auf dem Server.

In beiden Fällen gilt: Der Server braucht den Klartext irgendwann im RAM. Die Verschlüsselung schützt gegen Datei- und Backup-Lecks, nicht gegen jemanden mit Root-Zugriff auf den laufenden Server.

### 1.7 Frontend
- Stores aufteilen: `connection`, `lobby`, `game` (hält nur `view` + Event-Queue), `deckEditor`.
- **Eine** `GameBoard`-Komponente für Spieler und Zuschauer (`readonly`). `SpectatorView.vue` und die Zuschauer-Logik im Store entfallen.
- Ein `EventPlayer` spielt Server-Events als Animationen ab und zeigt danach die View.
- Modusspezifische Anzeige über eine Komponenten-Registry (`modes/<id>/Panel.vue`).
- **UI simpel:**
  - Lobby: Modus-Kacheln (Classic / Supertrumpf), Deck-Auswahl, Schalter „gegen KI“, ein Button „Spielen“.
  - Im Spiel zeigt eine feste Hinweiszeile, was zu tun ist („Wähle eine Karte“, „Gegner wählt…“).
  - Klickbar ist nur, was in `allowed_actions` steht.
- Die WS-URL kommt zur Laufzeit aus `/config.js`. Frontend und Backend laufen auf derselben Origin (nginx proxyt `/ws`), es ist kein CORS nötig.

### 1.8 Docker
```
pr0arena/
  backend/Dockerfile     # multi-stage rust → distroless, non-root, Healthcheck /health
  frontend/Dockerfile    # node build → nginx; config.js beim Start; proxyt /ws → backend
  deploy/
    stack.yml            # (Option 1) bzw. docker-compose.yml (Option 2)
    settings.toml
  .gitignore             # secrets/, *.dec, .env
```
Die Admin-Endpoints sind nur intern erreichbar und zusätzlich mit `ADMIN_TOKEN` geschützt.

### 1.9 Lokale Entwicklung: `devapi/` (Dummy-pr0data)
Ein eigener kleiner Dienst, der die pr0data-API nachbaut: gleiche Endpunkte und Antwortformate, Daten aus SQLite (`devapi/seed.sql` + `devapi/cards.json`).
- **Daten:** User `Testspieler1` (1001), `Testspieler2` (1002), `Claude-Test` (1099). Die echten Karten (133, Sets classic, allstars, u1l, u6heroes, unbreakable_bonds) mit je 6 Eigenschaften (REP, DIP, AGG, END, TAC, ACT) stehen in `cards.json`. Jede Version (common, holo, rainbow, artwork, …) ist eine Variante derselben Basiskarte. Jeder User besitzt jede Variante. Testspieler1/2 haben je 1 Startdeck mit 15 Karten, Claude-Test hat keins.
- **Login:** `http://localhost:8090/` → User wählen → echtes JWT (HS256, gleiche Claims wie pr0data) → Weiterleitung ans Frontend mit `?userToken=`.
- **Bilder:** echte Kartenbilder aus `CARD_IMAGES_DIR` unter `/images/card/<pfad>` (nur Pfade aus `cards.json`). Ohne Bilderordner SVG-Platzhalter unter `/images/placeholder/N.svg`.
- Standardmäßig läuft die DB im RAM und wird bei jedem Start neu befüllt. Mit `DB_PATH=/data/dev.db` bleibt sie erhalten.
- Das Backend nutzt im Dev-Betrieb exakt denselben Code wie in Produktion, nur `API_BASE_URL` zeigt auf die devapi. Kein `TEST_USER` mehr.
- Läuft nur im Dev-Compose, ist nie Teil des Produktions-Stacks.

---

## 2. Vorgehen in Phasen

| # | Phase | Ergebnis | prüfbar durch |
|---|---|---|---|
| 0 | `git init`, Ist-Stand committen | Rückweg jederzeit möglich | – |
| 1 ✅ | Engine + Classic als reine Logik | Classic-Regeln vollständig getestet | `cargo test`: Regeln, Simulation (zufällige Spiele enden immer, keine Karte geht verloren) |
| 2 ✅ | View-Filter | Gegner und Zuschauer sehen keine verdeckten Karten | Test: serialisierte Views enthalten keine geheimen Karten |
| 3 ✅ | GameActor + Protokoll + Session/Login | Classic über WebSocket spielbar, Lebenszyklus sauber | Integrationstest mit 2 WS-Clients inkl. Disconnect, Reconnect, Forfeit |
| 4 ✅ | Supertrumpf-Modus + KI-Bot | 2 Modi, beide gegen KI spielbar | Tests pro Modus |
| 5 ✅ | Config/Secrets + Docker | Dev per Compose, Prod per Swarm-Stack mit Secrets | Start ohne Secret → Abbruch; keine Keys in Repo, Image oder Logs |
| 6 ✅ | Frontend: Stores, GameBoard, EventPlayer, Lobby | Spieler- und Zuschauer-Ansicht vereint | Browser: Lobby → Spiel → Ende, Zuschauer parallel |
| 7 ✅ | Deck-Editor, Historie, Admin anbinden; Altcode entfernen | Feature-Parität ohne Chaos | Durchklicken |
| 8 ✅ | Eigene Arena-API: Einstellungen, Ergebnisse in eigener DB, `/admin`, Export für pr0data | pr0data nur noch für Spielerdaten | WS- und Export-Tests |
| danach ✅ | Rundentimer, Adventure (Chaos-Rework), Tickets, Integrität, Kartenrückseiten + Dunkle Materie | – | Tests je Funktion, siehe `CHANGES.md` |

Backend und Frontend werden zusammen umgestellt, weil sich das Protokoll grundlegend ändert.

---

## 3. Entscheidungen
| # | Frage | Entscheidung |
|---|---|---|
| A | Was sehen Zuschauer? | **Alles** (Hände, ausgespielte Karten sofort) – außer: Spieler hat „Karten vor Zuschauern verbergen“ an, oder der Zuschauer ist markiert bzw. mit einem Spieler verknüpft (Integrität) |
| B | Secrets | **Docker Swarm Secrets** |
| C | 2. Modus | **Supertrumpf** |
| – | Chaos | als **Adventure** neu umgesetzt (interne Kennung `chaos`) |
| – | Rundentimer | umgesetzt, Zeiten in den Spieleinstellungen |
| – | JWT-Format | vorgegeben, nicht änderbar |

### Supertrumpf-Regeln (Modus `supertrumpf`)
1. Beide Decks werden gemischt, jeder spielt nur mit **seiner obersten Karte**. Es gibt keine Hand.
2. Wer am Zug ist, sieht seine oberste Karte und **wählt eine Eigenschaft**. Dann werden beide Karten aufgedeckt.
3. Der höhere Wert gewinnt: **Der Gewinner bekommt beide Karten** unter sein Deck und **bleibt am Zug**.
4. **Gleichstand:** Beide Karten kommen in einen Mittelstapel. Derselbe Spieler wählt erneut, und der nächste Rundengewinner nimmt den Stapel mit.
5. **Ende:** Wer keine Karten mehr hat, verliert. Zusätzlich gibt es ein konfigurierbares Rundenlimit (`max_rounds`), danach gewinnt, wer mehr Karten hat. Gleich viele Karten bedeuten Unentschieden.
6. Zuschauer sehen beide obersten Karten, die Spieler nur ihre eigene.

Parameter in `settings.toml`:
```toml
[modes.supertrumpf]
enabled = true
max_rounds = 60
```

### Adventure (vormals Chaos v2, interne Kennung `chaos`)
**Warum neu:** Der alte Chaos-Modus war unausgewogen:
- *Chaos-Konter* (+10, 2×) konnte nur der Verteidiger nutzen. Der sieht die Angriffskarte schon → fast garantierter Punkt.
- Die „zufällige“ Karte dafür wählte der **Client** (manipulierbar).
- *Sabotage* und *Gedankentausch* gab es nur für den Angreifer, beide reiner Zufall ohne echte Entscheidung.
- Fähigkeiten hatten keine Gegenmittel, und der Verlierer bekam keinen Ausgleich.

**Neue Regeln:** Grundlage ist Classic (Starthand, Angriff mit Karte + Eigenschaft, Gegner sieht die Karte und kontert, Punktziel). Dazu kommt **Energie**:
- Jeder startet mit **1 Energie** (max. **3**).
- **+2 Energie, wenn der Gegner einen Punkt macht** – Aufholmechanik, wer hinten liegt, hat mehr Möglichkeiten (bis 2026-10-15: +1).
- **Wer nicht anfängt, hat eine Handkarte mehr** (auch in Classic) – Ausgleich für den Startvorteil.
- Energie ist für beide sichtbar.

| Fähigkeit | Kosten | Wer / wann | Wirkung |
|---|---|---|---|
| **Scan** | 1 | Angreifer, vor dem Angriff – **nur wer hinten liegt** | Zeigt dir für diese Runde die Hand des Gegners → Eigenschaft gezielt wählen |
| **Rapidfire** (intern `overload`) | 1 | **Nur Angreifer** (mit dem Angriff, für den Gegner sichtbar) | Deine Karte +10 in dieser Runde (max. 99) |
| **Schild** | 2 | **Nur Verteidiger** (mit dem Konter) | Verlierst du die Runde, bekommt der Gegner **keinen** Punkt |

Änderung 2026-10-10: Rapidfire nur noch beim Angriff, Schild nur noch beim Kontern (vorher beide für beide Seiten). Bot angepasst: Scan, wenn danach Rapidfire bezahlbar bleibt; Rapidfire im Angriff, wenn hinten, Energie voll oder danach noch ein Schild bezahlbar; Schild nur bei Matchball, wenn der Gegner führt, oder bei voller Energie.

Simulation danach (Wende = Sieg nach 0:2-Rückstand; in Klammern die Zahl der Partien mit 0:2 – kleine Zahlen sind ungenau):

| Variante | Startspieler | Wende nach 0:2 | Fähigkeiten/Spiel |
|---|---|---|---|
| Classic | 63,4 % | 16,3 % (886) | – |
| **Adventure, Standard** | 62,8 % | **3,6 %** (139) | Rapidfire 3,6 · Scan 2,5 · Schild 0,6 |
| Schild 1 | 61,5 % | 7,4 % (95) | |
| Schild 3 | 60,5 % | 8,3 % (629) | |
| Rapidfire +20 | 70,7 % | 1,2 % (86) | |
| **Energie +2 pro kassiertem Punkt** | 61,8 % | **17,9 %** (95) | Rapidfire 4,4 · Scan 3,5 · Schild 1,9 |
| Start mit 0 Energie | 67,5 % | 13,8 % (679) | |

Folgerung: Rapidfire im Angriff hilft vor allem dem, der gerade angreift – nicht gezielt dem Zurückliegenden. Aufholen klappt wieder, wenn der Zurückliegende mehr Energie bekommt.

**Entscheidung 2026-10-15 (E1):** +2 Energie pro kassiertem Punkt und für den zweiten Spieler +1 Handkarte (Classic und Adventure). Nachgemessen mit je 20.000 Partien (`energy_report`, `second_player_report`):

| Variante | Startspieler | Wende nach 0:1 | Wende nach 0:2 | stärkeres Deck | Ø Runden |
|---|---|---|---|---|---|
| Classic (alt) | 63,2 % | 29,5 % | 17,5 % | 56,9 % | 8,2 |
| **Classic, 2. Spieler +1 Karte** | **52,8 %** | 34,7 % | 15,2 % | 57,4 % | 8,2 |
| Adventure (alt, +1) | 63,0 % | 28,4 % | 4,7 % | 56,0 % | 9,4 |
| Adventure +2 | 61,8 % | 32,9 % | 18,9 % | 56,6 % | 10,7 |
| **Adventure +2, 2. Spieler +1 Karte** | **50,7 %** | 39,3 % | 14,2 % | 57,4 % | 10,8 |
| Adventure +2, Start 0, 2. +1 Karte | 45,8 % | 45,0 % | 13,0 % | 57,4 % | 10,8 |
| Adventure +2, 2. Spieler +1 Energie | 61,8 % | 32,9 % | 18,9 % | 56,6 % | 10,7 |
| Adventure +2, 2. Spieler +2 Energie | 31,8 % | 30,1 % | 17,2 % | 56,1 % | 11,7 |

- Extra-Energie für den zweiten Spieler ist zu grob: +1 wirkt nicht (nach dem ersten Punkt ist er ohnehin am Limit 3), +2 kippt den Vorteil.
- Die Extra-Karte wirkt in beiden Modi und hängt weniger vom Bot-Verhalten ab als die Energie.
- Alles im Dev-Panel einstellbar (Classic/Adventure: „2. Spieler: Handkarten mehr“, Adventure zusätzlich „2. Spieler: Start-Energie mehr“). Mit echten Partien nachprüfen.

Die frühere 4. Fähigkeit „Expedition“ (zufälliges Ereignis) wurde wieder entfernt.

- Pro Aktion höchstens eine Fähigkeit (Angriff: Rapidfire, Konter: Schild); Scan zusätzlich möglich.
- Alles geschieht auf dem Server, nichts ist zufällig, nichts entscheidet der Client.
- Alle Zahlen sind in `settings.toml` unter `[modes.chaos]` und im Dev-Panel einstellbar (nicht mehr von pr0data).
- `scan_only_if_behind` (Standard: an) macht Scan zum reinen Aufholwerkzeug – in echten Partien wäre er sonst vermutlich zu stark. `shield_only_if_not_leading` (Standard: aus) wäre das Gegenstück für den Schild.

**Abgestimmt per Simulation** (`cargo test --release --lib balance_report -- --ignored --nocapture`).
Grundlage: je 4.000 Bot-gegen-Bot-Partien.

| | Classic | Chaos |
|---|---|---|
| Startspieler gewinnt (gleiche Decks) | 63,4 % | **51,4 %** |
| Wende nach 0:2 | 16,3 % | **24,4 %** |
| Stärkeres Deck gewinnt | 57,0 % | 61,0 % |
| Fähigkeiten pro Spiel | – | Rapidfire 2,1 · Schild 2,7 · Scan selten (Bot scannt nur bei voller Energie) |

Anpassung nach Feedback (2026-10-09): Schild 3 → 2, Scan nur für den Zurückliegenden (in echten Partien sonst vermutlich zu stark; der Bot unterschätzt den Wert der Information).

Erkenntnisse aus den Varianten:
- Der erste Entwurf (Rapidfire 2, Schild 2) bremste Aufholjagden sogar (Wende nur 5,8 %): Energie floss in billige Scans und fehlte dann für Schild und Rapidfire.
- Ohne Rapidfire fällt Chaos auf Classic-Niveau zurück. Sie ist die wichtigste Aufholhilfe und deshalb günstig.
- Der Schild ist teuer, weil er Punkte komplett verhindert. Ist er billiger, sinkt die Wende-Quote.

Grenze der Messung: Die Bots spielen einfach und nicht wie Menschen. Die Werte zeigen Tendenzen; echte Partien sollten nachjustiert werden.

### Seitdem umgesetzt
- Rundentimer (mit Autoplay bei verpasstem Zug).
- Zuschauer: Spieler-Einstellung „Karten vor Zuschauern verbergen“ (`DATA_DIR/players.sqlite`).
- Integrität: Verdachtsfälle zu Mehrfach-Accounts, markierte Konten (`DATA_DIR/integrity.sqlite`, Dev-Panel „Integrität“).
- Tickets: „Problem melden“ für Spieler (`DATA_DIR/tickets.sqlite`, Dev-Panel „Tickets“).
- Kartenrückseiten mit Dunkler Materie (Währung, vormals „Münzen“), Shop und Meilensteinen (`DATA_DIR/cardbacks.sqlite`, Dev-Panel „Kartenrückseiten“).

---

## 4. Offene Punkte und nächste Schritte (Stand 2026-10-15)

Sammelt alles, was noch fehlt: aus diesem Plan, `AUDIT.md` und den letzten Änderungen. Reihenfolge = Vorschlag.
Erledigtes steht in `CHANGES.md`.

### 4.1 Entscheidungen (blockieren nichts, aber die Werte sind vorläufig)
| # | Punkt | Stand |
|---|---|---|
| E1 | **Adventure-Balance und Startvorteil** | entschieden 2026-10-15: +2 Energie pro kassiertem Punkt, 2. Spieler +1 Handkarte (siehe Abschnitt Adventure). Offen: mit Menschen nachprüfen. |
| E2 | **Unklare Karten** in `devapi/cards.json` | Geklärt 2026-10-15: Bambi (Allstars) hat absichtlich überall 0, Kreischfluch (Allstars) überall 1. vretippt (U1L): es gibt auch eine Fassung mit REP 84, END 83, DIP 78, TAC 82, AGG 69, ACT 86 – welche gilt, klärt die pr0data-API. Offen: SirCumalot-Variante `_Folie19`, Overall-Abweichungen Oconna/ue40whatsapp, joghurtrucksack = Original 5.0 |
| E3 | Weitere Kartenordner (`promo`, `signed`, unsortierte Promos) aufnehmen? | bisher nicht enthalten. **Signed** sind Unikate: jede signierte Karte gehört genau einem Spieler (ein Spieler kann mehrere haben) → eher Besitz-Information aus pr0data als eigener Kartenordner. **Promos** gehören jeweils zu einer bestimmten Karte bzw. einem Set (setübergreifend) – Zuordnung soll sortiert aus der pr0data-API kommen. Beides wartet auf die API. |
| E4 | Zoomfaktor kleiner Karten (gescannte Gegnerhand) 1,6 statt 1,2 | geklärt 2026-10-15: passt so |
| E5 | **Dunkle Materie und Meilensteine:** Startwerte (5 pro Spiel, +10 pro Sieg, Tageslimit 300, Preise 300/500) | im Dev-Panel änderbar; nach den ersten Wochen nachjustieren |

### 4.1a Was pr0data liefern muss (Stand 2026-10-15)
Decks, Ergebnisse, Kartenrückseiten, Dunkle Materie, Meldungen, Integrität und Kartenwerte liegen auf dem Arena-Server.
Von pr0data braucht die Arena **im Betrieb nur noch**:

| Was | Wie | Wofür |
|---|---|---|
| Login | JWT (`user_id`, `username`, `avatar`) beim Aufruf mit `?userToken=` | Anmeldung, Name, Profilbild |
| Kartenkatalog | `GET /api/getcards` – alle Karten, eine je Variante: `id`, `card_name`, `base_card_id`, `image_url`, `combat_values` (Name → Wert); `card_set`/`internal_name` optional, sonst aus dem Bildpfad | einmal beim Start und per Knopf im Dev-Panel |
| Sammlung | `GET /api/getusercards?user_id=` – Karten-IDs aus `getcards`, z.B. `[{ "id": 5001 }, { "id": 5002, "image_url": "…" }]`; `image_url` nur bei eigenem Bild (signierte Karten: gleiche ID, anderes Bild) (IDs müssen stabil bleiben, Decks verweisen darauf) | Deck-Editor, Spielen |

Sonst nichts (entschieden 2026-10-15): keine Einstellungen, keine alte Historie, keine alten Decks von pr0data.
Die Sammlung wird mit dem gemeinsamen Schlüssel (`X-ARENA-KEY`) und der User-ID abgefragt.

Nicht mehr benutzt: `getsettings`, `getmatchresults`, `getuserdecks`, `getdeckcards`, `getrandomdeck`, `saveuserdeck`, `deletedeck`, `savematchresult`.
Umgekehrt kann pr0data die Ergebnisse bei uns abholen (`/api/export/matchresults`, frei zugänglich ohne Schlüssel; entschieden 2026-12-29).
Offen mit pr0data: Signed-Karten in der Sammlung kennzeichnen; Karten/Sets/Bilder kommen künftig aus einem GitHub-Repo.

### 4.2 Vor dem Testserver / Livegang
| # | Punkt | Woher |
|---|---|---|
| L1 | **pr0data-Schnittstelle gegen das echte pr0data prüfen** (siehe 4.1a: JWT `iss`/`aud`, `getcards` mit Werten, `getusercards` mit IDs) – z.B. zweites Backend mit echten Keys. **Wartet auf einen pr0data-Key.** | AUDIT U1–U8 |
| ~~L2~~ | ~~Deckname der KI aus `getrandomdeck`~~ – entfällt: Decks liegen auf dem Arena-Server (2026-10-15) | |
| L3 | Seltenheit: Das Frontend zeigt keine Seltenheit mehr. Falls pr0data die Variante liefert (`internal_name`), ggf. dezent anzeigen | L1 |
| L5 | *(testet der User später)* Testserver: Kartenbilder hochladen, `CARD_IMAGES_DIR` setzen; alte devapi-DB wird automatisch neu befüllt. Sets/Werte über `backend/settings.toml` (eingehängt, `restart backend`) | neu |
| L7 | *(testet der User später)* Mobile Ansicht auf echten Handys prüfen (Querformat, Fähigkeiten-Leiste, Kartenrückseiten-Dialog) | AUDIT |
| L8 | *(später)* Kartenrückseiten: Bilder aus dem Bogen sind klein (ca. 218 × 311) → hochaufgelöste Vorlagen einsetzen, sobald vorhanden | neu |

### 4.3 Qualität und Betrieb
| Prio | Punkt | Woher |
|---|---|---|
| niedrig | Fehlgeschlagene Ergebnismeldungen nachholen statt nur loggen (Ergebnis-DB nicht schreibbar) | AUDIT |
| niedrig | Sitzungs-Token in `localStorage` → HttpOnly-Cookie über nginx, falls Sicherheit wichtiger wird | AUDIT |
| niedrig | CSP `img-src`/`connect-src` einschränken, sobald der Bild-Host feststeht | AUDIT |

### 4.4 Später (Features)
- **Mehr für Dunkle Materie** (die Währung ist das Punktesystem): weitere Rückseiten, Events mit „von Hand“ vergebenen Rückseiten, ggf. andere Kosmetik.
- **Kartenwerte anpassbar machen (Balancing).** Test läuft (2026-10-10) für Classic Common/Common-Holo: `frontend/src/cardLayouts.ts` + `StatOverlay.vue`. Offen:
  - Vermessen (2026-10-15 komplett für alle normalen Editionen): Classic Common/Rainbow/Semi-Rare, U1L Common/Rainbow/Semi-Rare, Allstars/U6 Heroes/Unbreakable Bonds, U6 Gold – jeweils inkl. Holo/Animiert. Bilder liegen beim User unter `E:\media\cards\pr0game-TCG-Cards`.
  - **Artworks:** erledigt 2026-10-16 (`frontend/src/artworkLayouts.ts`). **Promos:** mit dem Klick-Werkzeug im Dev-Panel („Kartenlayouts“).
  - **Signed:** von der Community neu gezeichnet, teils mit anderen Stats. Kein Overlay; als Werte gilt die Originalkarte (nicht signiert).
  - Wo die Balancing-Werte herkommen: heute aus den Kartendaten (devapi `cards.json`) plus Dev-Panel „Karten“. Für pr0data: dort ändern oder weiter die eigenen Werte im Backend.
  - Nur geänderte Werte überdecken (statt alle sechs) – dafür müsste der Client die aufgedruckten Werte kennen.
  - CORS der echten Bildquelle prüfen (ohne CORS keine Farbmessung → Rückfallfarbe).
  - Schrift: Segoe UI gibt es nur unter Windows; auf anderen Systemen weicht die Schrift ab – bleibt so (entschieden 2026-10-15).
  - Aufgefallen: U1L „Atain“ hat auf Common andere aufgedruckte Werte (Overall 80, TAC 91, ACT 87) als auf Rainbow/Semi-Rare (78, 82, 85). Mit Overlay egal (es gelten die Kartendaten), aber Kartendaten prüfen.
- Persistente Spielstände (Neustart ohne Spielabbruch)
- Sitzungen widerrufbar (Sperrliste)
- Mehrfach-Accounts: Markierung später ggf. aus pr0data übernehmen (dort gibt es noch keinen Endpunkt)

## 5. Eigene Konten und Karten (ohne pr0data) – Plan 2026-10-17

**Warum:** pr0data liefert derzeit keine Karten, Sammlungen oder Decks (`getallcardvalues`, `getusercards`,
`getdeckcards` leer; Adresse, Key und Aufrufe geprüft). Damit Leute jetzt testen können, bekommt die Arena eigene
Konten und einen eigenen Kartenkatalog. pr0data bleibt anschließbar: später Konten verknüpfen und Sammlungen
zusammenführen.

### 5.1 Jetzt (zum Testen)
| # | Schritt | Inhalt |
|---|---|---|
| ~~K1~~ | ~~Kartenkatalog~~ | entfällt: `cards.json` im Karten-Repo hat alle 133 Karten mit 935 Versionen und Werten (gleich `devapi/cards.json`, geprüft 2026-10-17). Nicht enthalten: `promo/` (381 Bilder), `signed/` (236), `unsortierte promokarten/` (10), 22 Bilder im Hauptordner – siehe E3. |
| K2 ✅ | **Konten** (2026-10-17) | Seite „Anmelden / Konto erstellen“: Name + Passwort. Passwort nur als Hash (Argon2, wie die Admin-Konten). Name eindeutig (Groß-/Kleinschreibung egal), Länge/Zeichen begrenzt, Fehlversuche gedrosselt. Nach dem Login das gewohnte Sitzungs-Token (`session.rs`) – Spiel, Reconnect und Tabs bleiben gleich. Eigene IDs ab 1 000 000, damit sie nie mit pr0data-IDs kollidieren. Profilbild: Standardbild. |
| K3 ✅ | **Passwort zurücksetzen** (2026-10-17) | Dev-Panel „Spieler“: neues Einmal-Passwort erzeugen (wird einmal angezeigt), alte Sitzungen werden ungültig. Kein E-Mail-Versand. |
| K4 ✅ | **Alle Karten für alle** (2026-10-17) | Jedes Konto besitzt jede Karte in jeder Version (Exemplar-ID = Versions-ID). Decks, Deck-Editor, KI und Spiel laufen unverändert über `DataSource`. |

Login über pr0data bleibt einschaltbar (Knopf nur, wenn konfiguriert). Kein OAuth (Discord o.ä.).

### 5.2 Später
- **Besitz statt „alles für alle“:** eigene Tabelle `user_cards` (Exemplar, Version, Herkunft: Start, Shop, Belohnung, pr0data).
  Vorschlag aus der Besprechung: Basiskarte = spielbar (Common), weitere Versionen kosmetisch und kaufbar; Gold/Artwork/Tag-Team
  über Meilensteine/Events; keine Dubletten (gilt schon); Start: Classic-Set gratis.
- **Booster-Packs:** Favorit, aber erst mit pr0data absprechen – das ist deren Kerngeschäft.
- **pr0data verknüpfen:** Feld `pr0data_user_id` am Konto; beim ersten pr0data-Login mit einem bestehenden Konto verbinden,
  Sammlungen zusammenführen (Vereinigung, Dubletten fallen weg).
- **Verdienst:** Dunkle Materie im Dev-Panel höher setzen (wird gemacht).

### 5.3 Offen
- Codeberg-Repo: Adresse und Aktualisierung (git pull per Cron wie das Auto-Deploy oder Knopf im Dev-Panel).
- Namensregeln (erlaubte Zeichen, reservierte Namen wie „admin“).

## 6. Draft-Turnier – Plan 2026-10-18

**Idee:** Spieler stellen ihr Deck im Turnier aus Angeboten gleich starker Karten zusammen (Draft) und spielen KO.
Braucht keine Sammlung – funktioniert mit „alle Karten für alle“ und später mit Besitz.

### 6.1 Ablauf
- **Lobby:** ein Spieler eröffnet, andere treten bei (keine KI). Start durch den Eröffner, nur mit **2, 4, 8 oder 16** Spielern.
- **Draft (Standard: einmal pro Turnier):** alle ziehen gleichzeitig aus **denselben 3 Karten** pro Runde und wählen geheim eine.
  Einstellung „pro Match“: die beiden Gegner draften vor jedem Match neu.
  8 Runden → 8 Karten. Zeit pro Wahl (Standard 20 s), danach automatisch die bestbewertete.
- **Spiel:** Classic-Regeln mit dem Draft-Deck, **bis 3 Punkte** (bei 8 Karten endet „bis 5“ meist durch leere Hände).
- **Format:** 2 Spieler = ein Best-of-3. Ab 4 Spielern KO mit je einem Spiel, **Finale Best-of-3**. Startspieler wechselt
  zwischen den Spielen; Spiel 3 beginnt der Verlierer von Spiel 2.
- **Unentschieden (Stechen, fair):** beide wählen geheim eine Karte aus ihrem Deck, dann wird eine **Eigenschaft zufällig**
  gezogen – niemand wählt, also kein Vorteil für den Angreifer. Höherer Wert gewinnt; bei Gleichstand nächstes Stechen
  (gespielte Karten sind dann verbraucht). Alternative per Einstellung: höhere Summe aller im Spiel verglichenen Werte.
- **Belohnung:** Topf aus Dunkler Materie = Grundbetrag + Betrag pro Spieler; Sieger 50 %, Finalist 25 %, Halbfinalisten Rest
  (Anteile einstellbar).

### 6.2 Kartenbewertung und Stufen
- Je Eigenschaft: Anteil der Karten im Pool, die die Karte schlägt (Gleichstand halb). Bewertung = 60 % Mittel der besten
  zwei Eigenschaften (Angriff: man wählt selbst) + 40 % Mittel aller sechs (Verteidigung: muss überall halten). Seltene 99er
  (DIP: 1 Karte) zählen so mehr als häufige (ACT: 12, END: 10). Probelauf mit `devapi/cards.json`: 0–93, Median 67,
  Spitze DMANROLF / Cornag & Rolf, unten Kreischfluch / Moloch.
- Pool nach Bewertung in 5 gleich große Stufen. Jede Draft-Runde zieht ihre 3 Karten aus einer Stufe; Muster für 8 Runden
  **symmetrisch: schwächste Stufe so selten wie die stärkste** – Stufe 1 ×1, 2 ×2, 3 ×2, 4 ×2, 5 ×1 (zufällige Reihenfolge).
- Dev-Panel zeigt Bewertung und Stufe jeder Karte; Bewertung pro Karte überschreibbar.

### 6.3 Einstellungen im Dev-Panel (so viele wie möglich)
| Bereich | Einstellungen |
|---|---|
| Spiel | an/aus, Deckgröße, Handkarten, Punkte zum Sieg, Extra-Karte 2. Spieler, Best-of (2 Spieler / KO-Runden / Finale), Stechen: zufällige Eigenschaft oder Wertsumme |
| Draft | einmal pro Turnier oder pro Match, Karten pro Angebot, Sekunden pro Wahl, Anzahl Stufen, Stufen-Muster, Sets im Pool, Gewichtung Angriff/Verteidigung, Dubletten erlaubt, Wahl des Gegners sichtbar |
| Turnier | erlaubte Größen (2/4/8/16), Lobby-Zeitlimit, Zeit zwischen Runden |
| Belohnung | Grundbetrag, Betrag pro Spieler, Anteile nach Platz |

### 6.4 Umsetzung (Vorschlag)
1. ✅ Bewertung + Stufen (Backend, Tests) und Anzeige im Dev-Panel (2026-10-18).
2. ✅ Draft-Modus als eigener Spielmodus: Draft-Phase vor dem Spiel, Classic-Regeln, Stechen. Erst 1 gegen 1 (Best-of-3) (2026-10-18).
3. ✅ Turnier: Lobby, Turnierbaum (2–16), Runden nacheinander, Finale Best-of-3, Belohnungen (2026-10-18).
4. ✅ Frontend: Lobby-Bereich „Turnier“, Draft-Ansicht (3 Karten, Zeit), Turnierbaum (2026-10-18).
