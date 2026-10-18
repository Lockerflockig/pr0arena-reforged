# Code-Audit

Stand: 2026-10-09 · Umfang: `frontend/` (Schwerpunkt), `backend/`, `devapi/`, `deploy/`
Legende: ✅ behoben · ⚠️ Unsicherheit (bitte prüfen/entscheiden) · 🔶 offen, empfohlen · ℹ️ Hinweis

## Kurzfassung

- **Behoben:** 16 Punkte. Die wichtigsten:
  - Spieler konnten nach einem internen Absturz eines Spiels dauerhaft „im Spiel“ hängen.
  - Veraltete Anzeige nach einem Verbindungsabbruch.
  - Doppelte Aktionen durch Doppelklick.
  - Kein Schutz gegen Nachrichtenfluten (auch zulasten von pr0data).
  - Unbegrenzte Sendepuffer.
  - Sicherheitslücken in `vue`/`vite`.
- **Größte Unsicherheit:** Die pr0data-Schnittstelle ist nur aus dem alten Client-Code abgeleitet. Bevor es live geht, sollte sie gegen das echte pr0data geprüft werden (Abschnitt 2).
- **Tests nach den Fixes:**
  - Backend: 41 Unit-Tests und 12 WebSocket-Integrationstests, alle grün. Clippy ohne Warnungen.
  - Frontend: Typprüfung, ESLint und Build sauber, 0 bekannte Lücken in Laufzeit-Abhängigkeiten.
  - Im Browser durchgespielt: Classic, Supertrumpf und Adventure; Wiederverbinden nach Backend-Neustart; Einstellungen.

---

## 1. Sofort behoben

### Frontend
| # | Problem | Folge | Fix |
|---|---|---|---|
| F1 | Nach einem Verbindungsabbruch zeigte der Client einen **beendeten Spiel- oder Zuschauerstand** weiter an | eingefrorenes Spielbrett, Aktionen schlugen mit „Du bist in keinem Spiel“ fehl | Die `session`-Nachricht nennt jetzt das laufende Spiel (`game_id`); der Client verwirft veraltete Stände |
| F2 | Nach einem Abbruch stand „Suche Gegner…“ weiter da, obwohl der Server die Warteschlange beendet hatte | man wartete ewig | Abgleich beim Wiederverbinden (Warteschlange, „Starte…“, Deck-Editor) |
| F3 | **Doppelklick** bzw. Enter auf einem fokussierten Button schickte Aktionen doppelt | verwirrende Fehlermeldungen | Sperre, solange eine Antwort aussteht (`game.waiting`); jede Spiel- oder Fehlernachricht hebt sie auf |
| F4 | **Auswahl verschwand**, wenn der Gegner etwas tat (z.B. Starthand bestätigt) | man musste neu markieren | Zurückgesetzt wird nur noch bei Änderungen, die einen selbst betreffen (Phase, Zug, Runde, Aktion) |
| F5 | Eine vorgemerkte Fähigkeit blieb gewählt, auch wenn sie nicht mehr nutzbar war | jeder Angriff wurde abgelehnt | Ungültige Auswahl wird automatisch abgewählt |
| F6 | Spiel ohne Ergebnis geschlossen (Absturz) → Client blieb im Spielbrett | Sackgasse | Zurück zur Lobby |
| F7 | Sound-Prüfung über Audio-Events → auf iOS ohne Interaktion nie fertig, dadurch bei jedem Sound neue hängende Prüfungen | wachsender Speicher, keine Sounds | Prüfung per `HEAD`-Anfrage, jede Datei nur einmal |
| F8 | Unbegrenzt viele Meldungen gleichzeitig | Meldungen verdeckten das Spiel | Höchstens 4 |
| F9 | KI blieb ausgewählt, nachdem der Server sie deaktiviert hatte → stille Suche gegen Menschen | unerwartetes Verhalten | Auswahl wird zurückgesetzt |
| F10 | Aus-Animationen blieben in Hintergrund-Tabs hängen (Elemente blieben im DOM) | Dialoge/Bildschirme „klebten“ | Nur noch Einblend-Animationen (`.pop-in`) |
| F11 | CSP erlaubte `style-src 'unsafe-inline'` | schwächerer Schutz gegen eingeschleuste Styles | entfernt (es gibt keine Inline-Styles); im Browser ohne Verstoß geprüft |
| F12 | `/config.js` wurde ohne Sicherheits-Header ausgeliefert (nginx erbt `add_header` nicht in Blöcke mit eigenen Headern) | – | Header dort ergänzt |
| F13 | **5 Lücken mit hoher Schwere** in Laufzeit-Abhängigkeiten (u.a. `vue`) | – | `npm audit fix` ohne Breaking Changes → 0 Laufzeit-Lücken |
| F14 | Deck-Editor: Schlug das Laden der Sammlung fehl, stand dort für immer „Lädt…“ | – | Button „erneut versuchen“ |

### Backend
| # | Problem | Folge | Fix |
|---|---|---|---|
| B1 | **Absturz (Panic) eines Spiel-Tasks** wurde nicht bemerkt | beide Spieler bis zum Server-Neustart blockiert („bereits in einem Spiel“) | Überwachung: Spieler werden informiert und freigegeben (`Hub::game_crashed`) |
| B2 | **Unbegrenzte Sendepuffer** pro Verbindung | ein Client, der nicht liest, lässt den Server-Speicher wachsen | Puffer 256 Nachrichten; voll → Verbindung trennen, der Client verbindet neu und bekommt den aktuellen Stand |
| B3 | **Keine Ratenbegrenzung** | Flut von Nachrichten; z.B. Dauer-„Historie laden“ hätte pr0data mitbelastet | Token-Bucket (10/s, kurzzeitig 30); Dauerflut → Trennung; Anfragen, die pr0data auslösen, mit Mindestabstand (`EXPENSIVE_COOLDOWN_MS`, Standard 800 ms) |
| B4 | JWT: `nbf` (gültig ab) wurde nicht geprüft | – | wird geprüft |
| B5 | devapi: Benutzernamen ungefiltert im HTML der Login-Seite | HTML-Einschleusung über Namen in der Test-DB | escaped |

---

## 2. Unsicherheiten – bitte prüfen ⚠️

Diese Punkte konnte ich mangels Zugang zum echten pr0data nicht verifizieren. Sie stammen aus dem alten Client-Code bzw. sind Annahmen.

| # | Punkt | Annahme | Risiko, falls falsch | Wo |
|---|---|---|---|---|
| U1 | **Antwortformate der pr0data-API** | `getsettings`, `getuserdecks`, `getdeckcards`, `getrandomdeck`, `getusercards`, `getmatchresults` liefern `{ok, data, error}`; `savematchresult` antwortet `{ok, error}`; `deletedeck` mit `data: null` | Funktion schlägt fehl (wird geloggt, Spiel läuft weiter, Ergebnis evtl. nicht gespeichert) | `backend/src/data.rs`, `api/types.rs` |
| U2 | **JWT `iss`/`aud`** = `API_BASE_URL` (exakt, auch mit/ohne Schrägstrich) | aus altem Code | Kein Login möglich | `backend/src/main.rs` |
| U3 | **Spielmodus-Namen in der Historie**: `classic`, `supertrumpf`, `chaos`, `ai`, `supertrumpf_ai`, `chaos_ai` | pr0data akzeptiert beliebige Strings | Falls pr0data nur bekannte Werte annimmt: Ergebnisse von Supertrumpf/Adventure werden **abgelehnt** (Retry, dann Log-Eintrag mit dem kompletten Ergebnis) | `backend/src/game/result.rs` |
| U4 | **KI-Ergebnisse** laufen unter der ID des Deck-Besitzers (wie bisher) | gewollt? | Der Besitzer bekommt Siege/Niederlagen gegen Fremde in seine Statistik | `result.rs` |
| U5 | `getrandomdeck?user_id=X` liefert ein Deck eines **anderen** Users | Name legt es nahe | KI spielt mit dem eigenen Deck | `data.rs` |
| U6 | **Deck-Regeln** von pr0data (Mindest-/Höchstgröße?) | keine außer „jede Basiskarte einmal“ | Speichern schlägt mit pr0data-Fehler fehl (wird angezeigt) | `backend/src/decks.rs` |
| U7 | **Einstellungsfelder** für Supertrumpf/Adventure gibt es bei pr0data noch nicht | Fallback `settings.toml` | – (nur zur Info: An-/Ausschalten bisher nur über die Datei) | `settings.rs` |
| U8 | Kartenwerte kommen als String oder Zahl | beides wird gelesen, Unlesbares übersprungen | Karte ohne Eigenschaften (wird geloggt) | `data.rs::to_template` |
| U9 | **Balance** von Adventure basiert auf Bot-gegen-Bot | Bots spielen einfacher als Menschen | Scan/Expedition in echten Partien stärker/schwächer | `PLAN.md` |

**Vorschlag:** Der Testserver (`deploy/testserver/`) ist auf die devapi eingestellt. Für U1–U6 könnte man ein zweites Backend mit `API_BASE_URL=https://tcg.pr0data.com` und echten Keys gegen pr0data laufen lassen und alle Funktionen einmal durchklicken.

---

## 3. Offene Punkte (nicht kritisch)

### Frontend
| Prio | Punkt | Empfehlung |
|---|---|---|
| ✅ | *(erledigt: Vitest in `src/**/__tests__`, Playwright in `e2e/`, beide in der CI)* **Keine automatisierten Frontend-Tests.** Bisher geprüft per Typprüfung, ESLint und manuell bzw. per Browser-Skript | Vitest für Stores/Logik, Playwright für Lobby → Spiel → Ende (auch mobil) |
| ✅ | *(erledigt: ts-rs, `frontend/src/generated`, CI prüft Aktualität)* **Protokoll-Typen sind von Hand gespiegelt** (`frontend/src/protocol.ts` ↔ Rust). Der Plan sah Codegenerierung (`ts-rs`) vor, umgesetzt ist sie nicht | `ts-rs` einführen, sonst laufen beide Seiten bei Änderungen auseinander |
| 🔶 mittel | **Mobile Ansicht** nicht visuell geprüft (meine Browser-Ansicht war meist verdeckt) | Auf echten Handys testen, besonders Spielbrett und Fähigkeiten-Leiste |
| ✅ | *(erledigt: `v-focus-trap`)* **Dialoge ohne Fokusfalle**: Tab springt aus Einstellungen/Historie heraus; Fokus kehrt nach dem Schließen nicht zurück | kleine Fokus-Hilfe für Dialoge |
| 🔶 mittel | **Sitzungs-Token in `localStorage`** (12 h gültig). Ein eingeschleustes Skript (XSS) könnte es lesen. Die strenge CSP (nur eigene Skripte, keine Inline-Styles, kein `v-html`) macht das sehr unwahrscheinlich | Alternative: HttpOnly-Cookie über nginx – lohnt eher, wenn Sicherheit wichtiger als Einfachheit wird |
| ℹ️ | CSP `img-src https: http:` (Kartenbilder von pr0data, Host unbekannt) und `connect-src ws: wss:` sind weit gefasst | einschränken, sobald der Bild-Host feststeht; `connect-src 'self'` genügt bei gleicher Origin (ältere Safari prüfen) |
| ℹ️ | Fehlende Sound-Dateien erzeugen beim Start einige 404-Anfragen (`HEAD /audio/sfx/*.mp3`) | harmlos; verschwindet, sobald deine Sounds liegen |
| ℹ️ | Neuere CSS-Funktion `:has` (Spielkarte) | in aktuellen Browsern ok; in alten Browsern fehlt nur ein Effekt. *(`@property`/`mask-composite` sind mit dem Holo-Rand entfallen)* |
| ℹ️ | Saison-Themes sind im neuen Design entfallen (liegen in `.old/v2`) | bei Bedarf als Variante zurückholen |
| ✅ | *(entfällt 2026-10-18: Tastenkürzel im Spiel und Draft entfernt; Esc schließt weiter Dialoge, Tab/Enter/Leertaste bedienen Karten und Knöpfe)* Tastenkürzel 1–9/Enter/Esc sind nirgends erklärt | – |

### Backend
| Prio | Punkt | Empfehlung |
|---|---|---|
| 🔶 mittel | **Genau eine Backend-Instanz**: Spielzustand im Speicher; ein Neustart beendet laufende Spiele (sauber, mit Hinweis) | ok für den Start; für Neustarts ohne Spielabbruch bräuchte es persistente Spielstände |
| 🔶 mittel | **Sitzungen sind nicht widerrufbar** (signiert, 12 h). „Abmelden“ löscht nur das Token im Browser | Bei Bedarf eine Sperrliste; ein Wechsel des JWT-Secrets macht alle Sitzungen ungültig |
| ✅ | *(erledigt: nginx `limit_conn`/`limit_req` auf `/ws`)* **Keine Begrenzung der Verbindungen pro IP**. Vor dem Login hält jede Verbindung 10 s; danach braucht es einen gültigen pr0data-Login | im Reverse-Proxy begrenzen (nginx `limit_conn` bzw. Caddy-Plugin) |
| ℹ️ | Fehlgeschlagene Ergebnismeldungen landen nach 4 Versuchen nur im Log (mit Benutzernamen) | ggf. in eine Datei/Warteschlange schreiben und später nachmelden; Log-Aufbewahrung (DSGVO) beachten |
| ℹ️ | Historie: bei jeder Anfrage wird die komplette pr0data-Historie geladen und gefiltert | pr0data-Endpunkt mit Filter pro User wäre besser (Frage von früher, siehe U-Liste) |
| ✅ | *(Spieler-Einstellung „Karten vor Zuschauern verbergen“ umgesetzt)* Zuschauer sehen alle Handkarten (bewusste Entscheidung) | Multi-Accounts könnten mitlesen; vom Nutzer als nicht relevant eingestuft |
| ℹ️ | Bot-Strategie ist einfach (keine Bluffs, kaum Planung) | für den Spielspaß ok |

### devapi / Deployment
| Prio | Punkt | Empfehlung |
|---|---|---|
| ✅ | *(erledigt: Digests + Dependabot)* **Basis-Images nicht fest gepinnt** (`rust:1-slim-bookworm`, `node:22-alpine`, `nginx-unprivileged:1-alpine`, `distroless`, `caddy:2-alpine`) | Für reproduzierbare Builds per Digest pinnen; regelmäßig aktualisieren |
| ✅ | *(erledigt: `.github/workflows/ci.yml`)* **Keine CI** (der alte GitHub-Workflow gehörte zum gelöschten Server) | Workflow: `cargo test`, `cargo clippy`, `npm run build`, `npm audit --omit=dev` |
| 🔶 niedrig | Verbleibende Funde in Entwicklungswerkzeugen (`@vue/eslint-config-typescript` → `fast-glob`/`micromatch`/`braces`) | brauchen ein Major-Update der ESLint-Konfiguration; betrifft nicht die ausgelieferte App |
| ✅ | *(erledigt: läuft in der CI)* `cargo audit` ist lokal nicht installiert – Rust-Abhängigkeiten nicht auf bekannte Lücken geprüft | in CI ergänzen (`cargo install cargo-audit`) |
| ℹ️ | devapi läuft im Testserver als root (nur für Schreibrechte auf das SQLite-Volume) | ok für ein Testwerkzeug; nie öffentlich ohne `LOGIN_PASSWORD` betreiben |
| ℹ️ | npm 12 führt das Installationsskript von `esbuild` nicht aus (`allowScripts`) | Build funktioniert trotzdem; im Docker-Build (npm 10) unproblematisch |

---

## 4. Was geprüft wurde

- **Frontend, jede Datei gelesen:**
  - Verbindung und Wiederverbinden
  - Stores
  - alle Views und Komponenten
  - Audio
  - Konfiguration, CSP und nginx
  - Abhängigkeiten (`npm audit`)
- **Gezielte Suche** nach `v-html`/`innerHTML`/`eval` (keine Funde), Inline-Styles (keine), nicht entfernten Event-Listenern und Timern (alle sauber), Konsolenausgaben (nur über den Logger).
- **Backend:**
  - Zusammenspiel Hub ↔ Actor ↔ WebSocket: Nebenläufigkeit, Locks über `await` (keine), Panics, Ressourcengrenzen.
  - Authentifizierung: JWT, Sitzungen, Admin.
  - Spielregeln (durch die bestehenden Regel- und Zufallstests abgedeckt).
- **Im Browser gegen den Docker-Stack:**
  - komplette Partien in allen drei Modi
  - Wiederverbinden nach Backend-Neustart
  - Einstellungen Übernehmen/Verwerfen
  - CSP ohne Verstöße
- **devapi im Testserver-Setup:** Passwortschutz, API-Key, Weiterleitung, Healthcheck. HTTPS mit echter Domain konnte ich nicht testen, die Caddy-Konfiguration ist validiert.
