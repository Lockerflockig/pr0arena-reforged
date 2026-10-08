# Änderungen

Übersicht für das Review: welche Datei, was grob geändert wurde. Neueste Schritte oben.
Basis ist der Commit `5da9d64` (Ist-Stand vor dem Umbau). Details: `git log` / `git diff 5da9d64`.

---

## Phase 4 + 5 – Docker, Swarm Secrets, Deployment

**Ergebnis:** Der Dev-Stack startet mit `docker compose` (devapi + Backend + Frontend). Ein komplettes Supertrumpf-Spiel lief durch den Stack: nginx-Proxy, Origin-Prüfung, Backend, devapi. Der Produktions-Stack für Swarm ist geprüft (`docker stack config`), Swarm selbst wurde lokal nicht aktiviert.
Phase 4 (Supertrumpf + KI) war schon mit Phase 1/3 erledigt.

| Datei | Änderung |
|---|---|
| `backend/Dockerfile` | **Neu:** Rust-Build → distroless, non-root, Healthcheck. Secrets nur als `/run/secrets/*`. |
| `backend/.dockerignore`, `devapi/.dockerignore`, `frontend/.dockerignore` | **Neu:** Build-Artefakte und `.env` bleiben aus den Images. |
| `backend/src/main.rs` | Unterbefehl `healthcheck` für Docker (Image hat kein curl). Erstes Laden der Einstellungen mit 5 Versuchen (pr0data/devapi evtl. noch nicht bereit). |
| `backend/src/settings.rs` | `refresh` gibt zurück, ob neu geladen wurde. |
| `devapi/Dockerfile` | **Neu:** nur für Entwicklung. |
| `frontend/Dockerfile` | **Neu:** Vite-Build → nginx (non-root). |
| `frontend/nginx.conf.template` | **Neu:** Auslieferung, `/ws`-Proxy zum Backend (gleiche Origin, kein CORS), Sicherheits-Header (`Referrer-Policy: no-referrer` gegen Token-Leck über die URL, CSP, nosniff, Frame-Schutz). `/admin` wird nicht weitergeleitet. |
| `deploy/docker-compose.dev.yml` | **Neu:** Dev-Stack mit Datei-Secrets aus `deploy/dev-secrets/`. |
| `deploy/stack.yml` | **Neu:** Produktions-Stack für Swarm: externe Secrets, `settings.toml` als Config, Backend genau 1 Instanz, Pflichtvariable `PUBLIC_ORIGIN`. |
| `deploy/dev-setup.sh` | **Neu:** erzeugt zufällige Dev-Secrets. |
| `deploy/create-secrets.sh` | **Neu:** legt Swarm-Secrets an bzw. rotiert sie; die Werte werden verdeckt abgefragt (nicht in der Shell-History). |
| `deploy/build.sh` | **Neu:** baut die Images mit dem Git-Commit als Tag. |
| `deploy/README.md` | **Neu:** Anleitung für Dev, Swarm (inkl. Autolock), Rotation, Admin, Einstellungen. |

---

## Phase 3 – Server über WebSocket spielbar

**Ergebnis:** Classic und Supertrumpf sind über das Netzwerk spielbar, gegen Menschen und gegen die KI. Getestet mit 7 Integrationstests (echte WebSocket-Clients) und einem Ende-zu-Ende-Spiel gegen die devapi.

### Neu
| Datei | Änderung |
|---|---|
| `backend/src/config.rs` | Konfiguration aus ENV. Secrets nur aus Dateien (`*_FILE`), kein Fallback, kein Klartext-ENV. Typ `Secret` zeigt in Logs nur `***`. Fehlt ein Secret → Start bricht mit klarer Meldung ab. |
| `backend/src/settings.rs` | Spieleinstellungen in drei Schichten: Standardwerte → `settings.toml` → pr0data `/api/getsettings` (hat Vorrang, Feld für Feld). Werden regelmäßig neu geladen; bei Fehlern bleibt der letzte gültige Stand. Übersetzt das pr0data-Format in die Modus-Konfiguration. |
| `backend/src/data.rs` | Schnittstelle `DataSource` (Decks, Karten, Bot-Deck, Ergebnisse, Historie, Settings) + pr0data-Umsetzung. Wandelt pr0data-Karten in Engine-Karten um (Werte als String oder Zahl). |
| `backend/src/bots.rs` | KI als Gegnertyp für alle Modi. Sieht nur ihre eigene gefilterte View (kann nicht schummeln). Test: Bot gegen Bot beendet jedes Spiel. |
| `backend/src/hub.rs` | Zentrale Verwaltung: Online-User, Sessions, Warteschlange, Matchmaking, laufende Spiele, Zuschauer, Lobby-Broadcast. Prüft, dass das gewählte Deck dem User gehört (alter Code tat das nicht). Zweiter Login ersetzt die alte Verbindung. |
| `backend/src/game/actor.rs` | Ein Task pro Spiel, besitzt den Zustand allein. Versionierte Views an alle, Disconnect-Frist mit Countdown, Inaktivitäts-Watchdog, Bot-Züge, **ein** Weg für jedes Spielende, Ergebnis-Meldung mit Retry. Abgelehnte Aktion → Fehler + aktueller Stand (Resync). |
| `backend/src/game/result.rs` | Spielende → pr0data-`GameResult` (bisheriges Format inkl. Rundenprotokoll). Unentschieden/Abbruch werden wie bisher nicht gemeldet. |
| `backend/src/net/protocol.rs` | Neues Protokoll (Client ↔ Server). Kein `session_token` mehr pro Nachricht. |
| `backend/src/net/ws.rs` | WebSocket: Login per JWT oder Session-ID, Ping/Pong, Nachrichten an den Hub. Optionaler Origin-Check. Der API-Token aus dem JWT wird nicht gespeichert. |
| `backend/tests/ws.rs` | Integrationstests: komplettes PvP-Spiel, Resume nach Abbruch, Aufgabe, Disconnect-Frist, Zuschauer, fremdes Deck, ungültiger Login, zweiter Login. |
| `backend/settings.toml` | Fallback-Spieleinstellungen. |

### Geändert
| Datei | Änderung |
|---|---|
| `backend/src/main.rs` | Start: Config + Secrets laden, Settings von pr0data holen, Hub starten, Hintergrund-Tasks (Settings-Refresh, Session-Aufräumen), sauberes Herunterfahren. |
| `backend/src/lib.rs` | Module, `App`-Zustand, Router: `/ws`, `/health`, `/admin/status`, `/admin/games/:id/abort` (Admin nur mit `Bearer ADMIN_TOKEN`, eigenes Secret). |
| `backend/src/api/client.rs` | Neu geschrieben: ein generisches GET/POST, Key-Header an einer Stelle, Key nie im Log. |
| `backend/src/api/types.rs` | Auf benötigte pr0data-Typen reduziert, `RoundLog` hierher verschoben. |
| `backend/src/api/mod.rs` | Exporte angepasst. |
| `backend/src/auth/jwt.rs` | Nur Clippy-Kleinigkeit; Prüfung unverändert (HS256, iss/aud = API-URL). |
| `backend/src/engine/outcome.rs` | Neuer Endgrund `Inactivity`. |
| `backend/Cargo.toml` | Paket umbenannt (`pr0_arena`), unbenutzte Abhängigkeiten entfernt (`tower-http`, `dashmap`, `uuid`, `once_cell`), `toml` + `thiserror` neu, `tokio-tungstenite` für Tests. |
| `backend/.env.example` | Neu geschrieben: nur nicht geheime Werte und `*_FILE`-Pfade. |
| `.gitignore` | IDE-Ordner (`.idea/`, `.vscode/`) ignoriert; `.idea/` war versehentlich committet und ist wieder aus Git entfernt (Dateien bleiben lokal). |

### Entfernt
| Datei | Grund |
|---|---|
| `backend/src/api/endpoints.rs` | Ersetzt durch `data.rs` (enthielt u. a. nie genutzte „hypothetische“ Endpunkte). |
| `backend/env.example`, `backend/.settings.example.json` | Ersetzt durch `.env.example` + `settings.toml`. |

### Lokal, nicht im Repo (gitignored)
| Datei | Inhalt |
|---|---|
| `backend/.env` | Lokale Konfiguration gegen devapi. |
| `deploy/dev-secrets/*` | Dummy-Secrets passend zur devapi. |

---

## devapi – Dummy-pr0data (Commits `a01da8c`, `f41f414`)

| Datei | Änderung |
|---|---|
| `devapi/Cargo.toml` | Neues Projekt (axum, SQLite, JWT). |
| `devapi/src/main.rs` | Nachbau aller vom Arena-Server genutzten pr0data-Endpunkte inkl. `getsettings`, Dummy-Login mit echten JWTs + Weiterleitung ans Frontend, SVG-Platzhalterbilder. |
| `devapi/seed.sql` | 2 Test-User, 20 Karten mit 5 Eigenschaften, je 1 Deck mit 15 Karten, Spieleinstellungen. |
| `PLAN.md` | Abschnitt 1.9 (devapi) ergänzt. |
| `.gitignore` | `devapi/target/` ergänzt. |

---

## Phase 1 + 2 – Spiel-Engine (Commit `fdad1db`)

| Datei | Änderung |
|---|---|
| `backend/src/engine/*` | **Neu:** reine Spiellogik ohne IO. `table.rs` (gemeinsame Bausteine), `view.rs` (serverseitiger Sichtfilter), `event.rs` (nur öffentliche Infos), `action.rs`, `card.rs` (zufällige Karten-IDs pro Spiel), `outcome.rs`, `error.rs`, `game.rs` (Traits), `testutil.rs`. |
| `backend/src/modes/classic.rs` | **Neu:** Classic-Regeln wie bisher; prüft jetzt, ob die Eigenschaft auf der Karte existiert. |
| `backend/src/modes/supertrumpf.rs` | **Neu:** Supertrumpf-Regeln (oberste Karte, Gewinner nimmt beide, Mittelstapel, Rundenlimit). |
| `backend/src/modes/mod.rs` | **Neu:** Modus-Registry (neuer Modus = 1 Datei + 1 Zeile), Tests mit 600 Zufallspartien. |
| `backend/src/{actions,ai,handlers,messages,models,modes(alt),services}/`, `config.rs` (alt) | **Entfernt** – alter Code, in der Git-Historie erhalten. |

---

## Phase 0 – Struktur (Commit `5da9d64`)

| Datei | Änderung |
|---|---|
| `pr0_arena-master/` → `frontend/` | umbenannt |
| `pr0_arena_wss-master/` → `backend/` | umbenannt |
| `pr0game_arena_server-master/` | gelöscht (veraltetes Backend) |
| `.gitignore`, `.gitattributes` | neu (Secrets/Build ignorieren, LF-Zeilenenden) |
| `PLAN.md` | Umbauplan |
