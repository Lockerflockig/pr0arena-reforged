#!/usr/bin/env sh
# Testserver automatisch aktualisieren: gibt es neue Commits auf dem Branch, wird gepullt und neu gebaut.
# Für cron gedacht (Einrichtung: README.md, Abschnitt „Auto-Deploy“). Ausgaben ins Log umleiten.
#
#   DEPLOY_BRANCH  Branch, der verfolgt wird (Standard: der ausgecheckte)
#
# Ein fehlgeschlagener Build wird beim nächsten Lauf erneut versucht – als erledigt gilt ein Commit
# erst, wenn `docker compose up` durchgelaufen ist.
set -eu
cd "$(dirname "$0")"

# nie zwei Läufe gleichzeitig (ein Build kann länger dauern als das cron-Intervall)
exec 9>"${TMPDIR:-/tmp}/pr0arena-autodeploy.lock"
flock -n 9 || exit 0

BRANCH="${DEPLOY_BRANCH:-$(git rev-parse --abbrev-ref HEAD)}"
STATE="$HOME/.pr0arena-deployed"

git fetch -q origin "$BRANCH"
REMOTE=$(git rev-parse "origin/$BRANCH")
[ "$REMOTE" = "$(cat "$STATE" 2>/dev/null || true)" ] && exit 0

echo "$(date -Is) neuer Stand auf $BRANCH: $(git log -1 --format='%h %s' "$REMOTE")"
OLD=$(git rev-parse HEAD)
git merge -q --ff-only "origin/$BRANCH"
docker compose up -d --build --remove-orphans
# Das Caddyfile ist eingehängt: Änderungen daran sieht Compose nicht → Caddy neu starten
if ! git diff --quiet "$OLD" "$REMOTE" -- Caddyfile; then
  docker compose restart caddy
fi
docker image prune -f >/dev/null
echo "$REMOTE" >"$STATE"
echo "$(date -Is) fertig"
