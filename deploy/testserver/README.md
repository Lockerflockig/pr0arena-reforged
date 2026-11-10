# Testserver

Kompletter Stack auf einem echten Server mit Domain und HTTPS: Arena (Frontend + Backend) und die **devapi** als Dummy-pr0data.

Die devapi ist zusätzlich öffentlich erreichbar. So lässt sich auch ein anderes Backend gegen sie testen („Gegentest“), z.B. ein lokal laufendes.

```
Internet ── Reverse-Proxy im Netz (HTTPS, Zertifikate) ── HTTP ── Caddy (Port 80)
              ├─ https://ARENA_DOMAIN → Frontend (nginx) → /ws → Backend
              └─ https://API_DOMAIN   → devapi (Login-Seite, /api/*, Bilder)

Backend → devapi läuft direkt im Stack (http://devapi:8090); die JWTs tragen trotzdem die öffentliche URL (`API_ISSUER`).
```

## Voraussetzungen
- Linux-Server mit Docker und Docker Compose
- Zwei (Sub-)Domains, deren DNS auf den Server zeigt, z.B. `arena-test.example.org` und `api-test.example.org`
- Ein Reverse-Proxy im selben Netz, der die Zertifikate verwaltet und beide Domains per **HTTP auf Port 80** dieses Servers weiterleitet:
  - Host-Header unverändert lassen (Caddy unterscheidet die Domains daran)
  - WebSockets erlauben (`/ws` der Arena)
  - `X-Forwarded-For` setzen (echte Spieler-IP für Limits und Integrität; Caddy übernimmt ihn von Proxys im privaten Netz)
- Port 80 muss nur vom Reverse-Proxy aus erreichbar sein
- Das Repository auf dem Server (`git clone …`)

## Einrichten
```bash
cd deploy/testserver
./setup.sh                 # Secrets erzeugen, .env anlegen, Login-Passwort anzeigen
nano .env                  # ARENA_DOMAIN und API_DOMAIN eintragen
docker compose up -d --build
docker compose logs -f
```

## Benutzen
1. `https://API_DOMAIN` öffnen. Der Browser fragt nach einem Passwort: Benutzername egal, Passwort aus `secrets/devapi_login_password`.
2. Testspieler wählen → Weiterleitung zur Arena.
3. Zweiter Spieler: anderer Browser bzw. privates Fenster, anderer Testspieler.

## Admin-Konten
Dev-Panel und Test-Admin nutzen dieselben Konten (gespeichert im Arena-Backend, `/data/accounts.json`):
- **Erstes Einrichten / Notzugang:** Name `superadmin`, Passwort = Inhalt von `secrets/admin_token`.
- Im Dev-Panel, Reiter **Konten** (nur Superadmins): Konten anlegen, Rechte je Bereich vergeben (Einstellungen & Balancing, Assets, Patchnotes, Test-Admin), Superadmin, sperren, Passwort neu setzen, löschen. Rechte wirken sofort (im Test-Admin spätestens nach einer Minute).
- Jedes Konto kann sein Passwort oben rechts unter „Passwort“ ändern. Nach 5 Fehlversuchen ist ein Name 10 Minuten gesperrt.
- Wechsel ohne neue Anmeldung: im Dev-Panel „Test-Admin ↗“, im Test-Admin „Dev-Panel ↗“.
- Das Login-Passwort `secrets/devapi_login_password` gilt nur noch für die Spieler-Login-Seite.

## Admin (Test)
`https://API_DOMAIN/admin` (Admin-Konto mit Recht „Test-Admin“):
- **Spiele:** laufende Spiele beenden – Sieg für einen Spieler, Unentschieden oder Abbruch ohne Wertung.
- **Spieler:** neue Tester anlegen (alle Karten + Startdeck). Jeder hat einen **persönlichen Login-Link** `https://API_DOMAIN/l/<schlüssel>` – zum Weitergeben, funktioniert ohne das Passwort. „Neuer Link“ macht den alten ungültig.
- **Historie:** zurücksetzen (Historie und Bestenliste beginnen neu).

## Dev-Panel (Arena-Server)
`https://ARENA_DOMAIN/dev` – Anmeldung mit Admin-Konto (siehe oben). Reiter je nach Rechten.
- **Balancing:** alle Modus- und Adventure-Werte, z.B. Rapidfire-Bonus, Kosten, Energie, und wann bzw. in welcher Spiellage Rapidfire, Schild und Scan erlaubt sind.
- **Modi, KI, Kartensets** an/aus.
- **Karten** (eigener Reiter): eigene Werte je Karte über den Werten von pr0data, gelten ab dem nächsten Spiel. Die Liste füllt sich mit den Karten, die einmal in einer Sammlung oder einem Deck geladen wurden (auf dem Testserver: einmal den Deck-Editor öffnen).
- **Funktionen** für alle Spieler an/aus (Bestenliste, Patchnotes, Werte-Overlay, Übergänge, Spielende-Effekte, Handy-Vorschau).

**Assets** (zweiter Reiter): Musik, Soundeffekte und Hintergrundbilder hochladen (Audio: mp3/ogg/wav/m4a/flac, Bilder: png/jpg/webp, max. 40 MB je Datei, 1 GB gesamt), anhören, löschen und zuordnen – Soundeffekt je Platz, Playlists für Lobby und Spiel mit Einstieg und Einblenden, Hintergrund mit Abdunkeln. Leere Zuordnung = eingebaute Dateien. Gilt sofort für alle Verbundenen; liegt im Volume `backend_data` (`/data/assets`), ausgeliefert unter `https://ARENA_DOMAIN/live/files/…`.

**Protokoll** (dritter Reiter): jede Änderung im Panel mit Zeit, Konto und lesbarer Beschreibung, z.B. „Adventure · Rapidfire: Bonus: 10 → 15“. Einträge auswählen → „Patchnotes-Entwurf aus Auswahl“.

**Patchnotes** (vierter Reiter): Entwurf bearbeiten (ein Punkt pro Zeile) und veröffentlichen; erscheint in der Lobby (eingebaute Patchnotes gibt es nicht mehr – alles steht hier). Veröffentlichte Einträge lassen sich wieder in den Editor laden oder entfernen. Protokoll und Patchnotes liegen in `/data` (Volume `backend_data`).

**Import/Export**: Spielmechaniken (Einstellungen aus dem Dev-Panel), Kartenwerte und Patchnotes als JSON-Datei herunterladen; eine Datei hochladen zeigt erst eine Vorschau der Änderungen je Bereich, übernommen wird nur, was ausgewählt ist (Recht des jeweiligen Bereichs). Kartenwerte werden über den Namen zugeordnet, wenn sich die IDs zwischen Servern unterscheiden. Assets (laufen über die Server-Backups) und Konten sind bewusst nicht enthalten.

Jeder Wert zeigt, woher er kommt (Standard, `settings.toml`, pr0data, Dev-Panel); „zurücksetzen“ nimmt die Änderung zurück. Gespeichert wird im Volume `backend_data` (`/data/overrides.json`). Modi und Funktionen gelten sofort für alle in der Lobby, Spielregeln für neue Spiele.

Testdaten stehen in `devapi/seed.sql` (User, Spieleinstellungen) und `devapi/cards.json` (Karten mit Stats und Bildpfaden). Jeder Testspieler besitzt jede Kartenvariante.

Spieleinstellungen (Modi, Adventure-Werte, **Kartensets ein/aus**) stehen in `backend/settings.toml`. Die Datei ist eingehängt: ändern, dann `docker compose restart backend`.

Kartenbilder: den Ordner `pr0game-TCG-Cards` auf den Server kopieren und in `.env` als `CARD_IMAGES_DIR` eintragen (Standard: `deploy/testserver/card-images`). Fehlt der Ordner, zeigt die devapi Platzhalterbilder.

Die Datenbank liegt im Volume `devapi_data` und überlebt Neustarts. Eine DB aus der Zeit vor `cards.json` wird beim Start automatisch verworfen und neu befüllt. Neu befüllen:
```bash
docker compose down
docker volume rm pr0arena-test_devapi_data
docker compose up -d
```

## Gegentest: anderes Backend gegen die devapi
Ein Backend, das nicht in diesem Stack läuft, braucht:

| Einstellung | Wert |
|---|---|
| `API_BASE_URL` | `https://API_DOMAIN` (muss **genau** so lauten – das ist auch `iss`/`aud` im JWT) |
| `PR0DATA_API_KEY_FILE` | Datei mit dem Inhalt von `secrets/pr0data_api_key` |
| `JWT_SECRET_FILE` | Datei mit dem Inhalt von `secrets/jwt_secret` |

Direkt testen, z.B.:
```bash
curl -H "X-ARENA-KEY: $(cat secrets/pr0data_api_key)" https://API_DOMAIN/api/getsettings
```

Die Secrets nur verschlüsselt bzw. persönlich weitergeben – sie gelten zwar nur für den Testserver, erlauben dort aber alles.

## Admin
`/admin` ist von außen nicht erreichbar. Auf dem Server:
```bash
docker compose exec frontend wget -qO- --header "Authorization: Bearer $(cat secrets/admin_token)" http://backend:8080/admin/status
```

## Auto-Deploy
`autodeploy.sh` prüft, ob es auf dem ausgecheckten Branch neue Commits gibt, und baut dann neu (`git pull` + `docker compose up -d --build`). Voraussetzung: `git fetch` läuft ohne Nachfrage (z.B. `git config --global credential.helper store` und einmal von Hand pullen).

Alle 5 Minuten per cron (`crontab -e` als der Benutzer, dem das Repository gehört):
```
*/5 * * * * sh $HOME/pr0arena/deploy/testserver/autodeploy.sh >> $HOME/autodeploy.log 2>&1
```
Ändert ein neuer Stand das `Caddyfile`, startet das Skript Caddy zusätzlich neu (eingehängte Dateien erkennt Compose nicht). Von Hand: `docker compose restart caddy`. Log ansehen: `tail -f ~/autodeploy.log`. Anderer Branch: `DEPLOY_BRANCH=main sh …/autodeploy.sh`.

## Hinweise
- Die devapi ist **kein** Ersatz für pr0data in Produktion. Für Produktion: `deploy/stack.yml` (Swarm) und `deploy/README.md`.
- Updates: `git pull && docker compose up -d --build`.
