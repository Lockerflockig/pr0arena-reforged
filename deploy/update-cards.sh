#!/usr/bin/env sh
# Kartenbilder aus dem Karten-Repo holen bzw. aktualisieren (codeberg.org/unnamed1/pr0game-TCG-Cards).
# Das Repo enthält nur Bilder; Karten und Werte stehen in DATA_DIR/cards.json des Backends.
# Neue Bilder tauchen danach im Dev-Panel unter Karten → Karten-Repo auf (kein Neustart nötig).
#
#   deploy/update-cards.sh [Zielordner]          Standard: ~/pr0game-TCG-Cards
#
# Für cron (täglich 4 Uhr):
#   0 4 * * * ~/pr0arena/deploy/update-cards.sh >> ~/update-cards.log 2>&1
# Den Zielordner in deploy/testserver/.env als CARD_IMAGES_DIR eintragen.
set -eu
REPO_URL="${CARDS_REPO_URL:-https://codeberg.org/unnamed1/pr0game-TCG-Cards}"
DIR="${1:-$HOME/pr0game-TCG-Cards}"

if [ -d "$DIR/.git" ]; then
  before=$(git -C "$DIR" rev-parse HEAD)
  git -C "$DIR" pull -q --ff-only
  after=$(git -C "$DIR" rev-parse HEAD)
  if [ "$before" != "$after" ]; then
    echo "$(date -Is) Karten-Repo aktualisiert: $(git -C "$DIR" log -1 --format='%h %s')"
  fi
else
  echo "$(date -Is) Karten-Repo wird geklont nach $DIR (ca. 2 GB) …"
  git clone -q "$REPO_URL" "$DIR"
  echo "$(date -Is) fertig: $(git -C "$DIR" log -1 --format='%h %s')"
fi
