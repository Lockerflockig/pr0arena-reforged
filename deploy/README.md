# Deployment

## Lokale Entwicklung (Docker Compose + devapi)

```bash
./deploy/dev-setup.sh                                        # einmalig: zufällige Dev-Secrets
docker compose -f deploy/docker-compose.dev.yml up --build
```

| Dienst | URL | Zweck |
|---|---|---|
| devapi | http://localhost:8090 | Dummy-pr0data: Testspieler wählen → Login |
| Frontend | http://localhost:8081 | Spiel (nginx, leitet `/ws` an das Backend weiter) |
| Backend | nur intern | erreichbar über `/ws` des Frontends |

Dummy-Daten ändern: `devapi/seed.sql` (User, Spieleinstellungen) bzw. `devapi/cards.json` (Karten: Name, Set, Stats, Bildpfade je Version), danach `docker compose … up --build devapi`.

Kartenbilder: Die Bilder (~2 GB) liegen nicht im Repo. `cp deploy/.env.example deploy/.env` und dort den Ordner `pr0game-TCG-Cards` eintragen, z.B. `CARD_IMAGES_DIR=E:/media/cards/pr0game-TCG-Cards` (Compose aus `deploy/` starten oder `--env-file deploy/.env`). Der Ordner braucht auch `cards.json` – daraus bekommen eigene Konten ihre Karten. Ohne Eintrag wird `devapi/card-images/` verwendet; ist der Ordner leer, zeigt die devapi Platzhalterbilder.

Ohne Docker (schneller beim Entwickeln):
```bash
cd devapi  && JWT_SECRET_FILE=../deploy/dev-secrets/jwt_secret ARENA_KEY_FILE=../deploy/dev-secrets/pr0data_api_key CARD_IMAGES_DIR=<pfad zu pr0game-TCG-Cards> cargo run
cd backend && cp .env.example .env   # API_BASE_URL=http://localhost:8090, *_FILE auf ../deploy/dev-secrets/…
cargo run
cd frontend && npm install && npm run dev
```

## Produktion (Docker Swarm)

### Warum Swarm Secrets
- Secrets liegen **verschlüsselt** im Swarm (Raft-Log) – nicht als Datei auf der Platte, nicht im Image, nicht in `stack.yml`.
- Im Container erscheinen sie nur im RAM (tmpfs) unter `/run/secrets/<name>`.
- Der Server liest Secrets ausschließlich aus diesen Dateien und startet ohne sie nicht.
- **Empfohlen: Autolock.** Dann sind auch die Swarm-Schlüssel selbst verschlüsselt. Nach jedem Docker-Neustart muss der Swarm einmal mit `docker swarm unlock` und dem Unlock-Key entsperrt werden. Den Key sicher aufbewahren, z.B. im Passwort-Manager.

### Einmalig einrichten
```bash
docker swarm init --autolock          # Unlock-Key sicher aufbewahren!
./deploy/create-secrets.sh            # fragt die 3 Secrets verdeckt ab
```

| Swarm-Secret | Inhalt |
|---|---|
| `pr0arena_pr0data_api_key` | Server-Key für pr0data (`X-ARENA-KEY`) |
| `pr0arena_jwt_secret` | Secret, mit dem pr0data die Login-JWTs signiert |
| `pr0arena_admin_token` | Token für `/admin/*` (leer lassen = zufällig) |

### Bauen und deployen
```bash
./deploy/build.sh                     # Images mit Git-Commit als Tag
PUBLIC_ORIGIN=https://arena.example.org TAG=<commit> docker stack deploy -c deploy/stack.yml pr0arena
```

- `PUBLIC_ORIGIN` ist die öffentliche Adresse des Frontends. Nur diese Origin darf sich per WebSocket verbinden.
- Vor das Frontend gehört ein Reverse-Proxy mit TLS (Caddy, Traefik, nginx), damit die Verbindung über `wss://` läuft.
- Das Backend läuft mit **genau einer Instanz**, weil der Spielzustand im Speicher liegt. Ein Neustart beendet laufende Spiele.

### Secrets rotieren
```bash
docker stack rm pr0arena
./deploy/create-secrets.sh --rotate
PUBLIC_ORIGIN=… TAG=… docker stack deploy -c deploy/stack.yml pr0arena
```

### Admin
`/admin` ist von außen nicht erreichbar, weil nginx es nicht weiterleitet. Aufruf auf dem Server:
```bash
docker exec $(docker ps -qf name=pr0arena_frontend) wget -qO- \
  --header "Authorization: Bearer <ADMIN_TOKEN>" http://backend:8080/admin/status
```

### Schutz vor Verbindungsfluten
Das nginx im Frontend-Image begrenzt `/ws` je Client-IP: höchstens `WS_CONN_LIMIT` offene WebSockets (Standard 50) und `WS_CONN_RATE` neue Verbindungen (Standard `60r/m`, kurze Spitzen bis 30 erlaubt). Darüber gibt es HTTP 429.
- Die Client-IP kommt aus `X-Forwarded-For`, aber nur, wenn die Verbindung von einem Proxy im privaten Netz kommt (10/8, 172.16/12, 192.168/16, localhost). Caddy und Traefik setzen den Header von selbst.
- Ist der Frontend-Port ohne Proxy direkt im Internet und Docker reicht die Verbindungen über seinen eigenen Proxy weiter (Quelle dann 172.17.0.1), könnte ein Angreifer `X-Forwarded-For` fälschen. In dem Fall einen Reverse-Proxy davorsetzen.
- Werte anpassen (z.B. bei vielen Spielern hinter einer gemeinsamen Mobilfunk-IP): Umgebungsvariablen des Frontend-Containers.

### Basis-Images
Alle Basis-Images sind per Digest festgenagelt (reproduzierbare Builds). Dependabot (`.github/dependabot.yml`) schlägt wöchentlich Updates als PR gegen `experimental` vor, ebenso für Cargo, npm und GitHub Actions; die CI prüft sie.

### Spielergebnisse
Ergebnisse speichert das Backend selbst in `DATA_DIR/results.sqlite` (Volume `backend_data`). Daraus kommen Historie, Bestenliste und die KI-Deckwahl. pr0data bekommt keine Ergebnisse mehr gemeldet, sondern holt sie ab:
```
GET https://<arena>/api/export/matchresults?after_id=<letzte id>&limit=500
→ { ok, data: { results: [...], next_after_id, more } }
```
- Frei zugänglich, ohne Schlüssel (Ergebnisse enthalten Spieler-IDs, aber keine Namen und Avatare). nginx erlaubt je IP 60 Abrufe pro Minute, kurze Spitzen bis 60 zusätzlich.
- Das frühere Secret `pr0arena_export_api_key` wird nicht mehr gebraucht: `docker secret rm pr0arena_export_api_key`.
- Sichern: das Volume `backend_data` regelmäßig kopieren (`results.sqlite`, `players.sqlite` mit den Konto-Einstellungen der Spieler, `tickets.sqlite` mit den Meldungen, `integrity.sqlite`, `cardbacks.sqlite` mit Dunkler Materie und Kartenrückseiten, `decks.sqlite` mit den Decks der Spieler).

### Integrität (Mehrfach-Accounts)
Das Backend merkt sich je Konto IP und Geräte-ID – nur als HMAC (Schlüssel aus dem JWT-Secret), gelöscht nach 30 Tagen (`DATA_DIR/integrity.sqlite`). Daraus entstehen Verdachtsfälle, die im Dev-Panel unter „Integrität“ (Recht „Integrität“) geprüft werden. Markierte Konten sehen als Zuschauer keine Hände, stehen nicht in der Bestenliste und bekommen keine Dunkle Materie und keine Meilensteine; ihre Decks spielt die KI nicht. Wer gegen ein markiertes Konto spielt, bekommt alles normal (bei Mehrfach-Accounts beide Konten markieren). Die IP kommt aus dem `X-Forwarded-For` von nginx; ohne Proxy davor wird lokal keine IP gespeichert.

### Kartenrückseiten und Dunkle Materie
Spieler verdienen Dunkle Materie (die Währung) pro Spiel und Sieg und schalten Kartenrückseiten frei (Shop, Meilensteine, von Hand). Katalog, Freischaltregeln und die Regeln für Dunkle Materie stehen im Dev-Panel unter „Kartenrückseiten“ (Recht „Kartenrückseiten & Dunkle Materie“), dort auch Vergeben/Wegnehmen und Buchungen je Spieler. Daten: `DATA_DIR/cardbacks.sqlite`. Eingebaute Bilder liegen in `frontend/public/cardbacks/`, eigene lädt man im Reiter „Assets“ hoch.

### Tickets (Meldungen von Spielern)
Spieler melden Probleme über „⚑ Problem melden“ in Lobby und Spiel (Fehler, Spieler melden, Sonstiges). Die Meldungen landen im Dev-Panel unter „Tickets“; dafür gibt es das Recht „Tickets“ (Konten-Reiter). Höchstens 5 Meldungen pro Spieler und Stunde.

### Spieleinstellungen
Sie kommen aus `backend/settings.toml` (im Stack als Docker-Config eingebunden) und dem Dev-Panel, das Feld für Feld überschreibt (`OVERRIDES_FILE`). Von pr0data kommen nur noch der Kartenkatalog und die Sammlungen der Spieler.

### Karten von pr0data
Das Backend holt beim Start einmal alle Karten (`GET /api/getcards`: ID je Variante, Name, Bild, Werte). Die Sammlung eines Spielers (`GET /api/getusercards?user_id=`) ist nur noch eine Liste dieser IDs (`[{ "id": 5001 }]`), bei signierten Karten mit eigenem `image_url`. Das Bild gilt dann im Deck-Editor und im Spiel, die Werte bleiben die der Originalkarte. Neue oder geänderte Karten: Dev-Panel → „Karten“ → **„Karten von pr0data laden“** (Recht „Einstellungen & Balancing“); laufende Spiele behalten ihre Karten. Klappt das Laden beim Start nicht, gilt die letzte Kopie (`DATA_DIR/pr0data_cards.json`) und das Backend versucht es weiter (nach 5 s, dann seltener, höchstens alle 15 min). Eine leere Kartenliste wird nie übernommen. Karten-IDs müssen bei pr0data stabil bleiben, Decks verweisen darauf.

### Eigene Konten (ohne pr0data)
Spieler können sich mit Name + Passwort anmelden und ein Konto erstellen (Passwort nur als Argon2-Hash, `DATA_DIR/player_accounts.sqlite`, IDs ab 1 000 000). Ein- und ausschalten mit `OWN_LOGIN` (Standard: aus) – **am Backend und am Frontend gleich setzen**. Mit `OWN_LOGIN=0` lehnt das Backend Anmelden, Anlegen und bestehende Sitzungen eigener Konten ab; die eigene Datenschutzerklärung ist dann aus (Knöpfe weg, `/datenschutz.html` → 404), weil pr0data sie übernimmt; wer nicht angemeldet ist, wird direkt zu `LOGIN_URL` (pr0data) umgeleitet; die Konten bleiben gespeichert, das Karten-Repo (`CARDS_DIR`) bleibt nutzbar. Eigene Konten brauchen im Backend das Karten-Repo (`cards.json` + Bilder) unter `CARDS_DIR` (z.B. derselbe Ordner wie `CARD_IMAGES_DIR`, eingehängt als `/cards`). Solange es keinen Besitz gibt, hat jedes Konto alle Karten in allen Versionen. Passwort vergessen: Dev-Panel → „Spieler“ → „Passwort“ erzeugt ein neues Einmal-Passwort (Recht „Laufende Spiele & Spielerliste“), alte Sitzungen werden abgemeldet. „Mit pr0data anmelden“ bleibt, solange `LOGIN_URL` gesetzt ist (leer = Knopf aus).

### Karten (Bilder aus dem Karten-Repo, Werte in cards.json)
- **Bilder:** Klon von `https://codeberg.org/unnamed1/pr0game-TCG-Cards` (nur Bilder). Einrichten und aktualisieren mit `deploy/update-cards.sh` (beim ersten Mal Klon, danach `git pull`; für cron gedacht). Den Ordner als `CARD_IMAGES_DIR` in die `.env` eintragen.
- **Karten und Grundwerte:** `DATA_DIR/cards.json` (unsere Datei, feste IDs je Karte). Beim ersten Start übernommen aus `CARD_IMAGES_DIR/cards.json`, falls vorhanden, sonst aus der mitgelieferten Liste (`backend/src/cards.default.json` = `devapi/cards.json`).
- **Neue Bilder einordnen:** Dev-Panel → Karten → Karten-Repo: Bild wählen → Version einer bestehenden Karte oder neue Karte (Name, Set, Werte). „Karten neu laden“ liest `cards.json` neu, falls sie von Hand geändert wurde.
- **Eigene Werte (Balancing):** wie bisher in `DATA_DIR/card_overrides.json` – Grundwerte bleiben unberührt, zurücksetzen jederzeit.
