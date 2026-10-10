# pr0game Arena

Kartenspiel-Arena für pr0game: Classic und Supertrumpf, gegen Menschen oder KI, mit Zuschauermodus.

| Ordner | Inhalt |
|---|---|
| `backend/` | Arena-Server (Rust). Enthält **alle** Spiellogik. |
| `frontend/` | Web-Oberfläche (Vue). Zeigt nur an, was der Server schickt. |
| `devapi/` | Dummy-pr0data mit Testdaten – nur für lokale Entwicklung. |
| `deploy/` | Docker Compose (Dev), Swarm-Stack (Produktion), Skripte – siehe `deploy/README.md`. |

## Schnellstart (lokal)

```bash
./deploy/dev-setup.sh
docker compose -f deploy/docker-compose.dev.yml up --build
```

Dann http://localhost:8090 öffnen → Testspieler wählen → das Spiel öffnet sich auf http://localhost:8081.

## Weiterführend
- `PLAN.md` – Architektur, Entscheidungen, Phasen
- `CHANGES.md` – was sich wo geändert hat (für Reviews)
- `deploy/README.md` – Deployment, Secrets, Admin
- Neuer Spielmodus: `backend/src/modes/mod.rs` (Backend) und optional `frontend/src/modes/index.ts` (Anzeige)

## Tests
```bash
cd backend && cargo test     # Regeln, Zufallspartien, WebSocket-Integrationstests
cd frontend && npm run build # Typprüfung + Build
```
