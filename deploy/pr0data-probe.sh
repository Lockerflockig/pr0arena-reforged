#!/usr/bin/env bash
# Fragt alle lesenden pr0data-Endpunkte einmal ab (1 s Pause dazwischen) und speichert die Antworten.
# Schreibende Endpunkte (savematchresult, saveuserdeck, deletedeck) werden NICHT aufgerufen.
#
# Key und IDs nicht hier eintragen (der Server aktualisiert per git, das würde kollidieren), sondern in
# `deploy/pr0data-probe.env` (nicht im Repo) – Vorlage:
#
#   export PR0DATA_KEY="HIER_DEN_KEY_EINTRAGEN"
#   export USER_ID="1234"      # eigene pr0data-User-ID
#   export DECK_ID="1"         # eine Deck-ID (z.B. aus getuserdecks)
#   export CARD_ID="1"         # eine Karten-ID
#
# Dann:  bash deploy/pr0data-probe.sh
# Antworten landen in ./pr0data-antworten/<endpunkt>.json – vor dem Weitergeben kurz durchsehen.

ENV_FILE="$(dirname "$0")/pr0data-probe.env"
[ -f "$ENV_FILE" ] && . "$ENV_FILE"
PR0DATA_KEY="${PR0DATA_KEY:-HIER_DEN_KEY_EINTRAGEN}"
USER_ID="${USER_ID:-1234}"
DECK_ID="${DECK_ID:-1}"
CARD_ID="${CARD_ID:-1}"
BASE="${BASE:-https://tcg.pr0data.com/api}"
if [ "$PR0DATA_KEY" = "HIER_DEN_KEY_EINTRAGEN" ]; then
  echo "Kein Key: $ENV_FILE anlegen (Vorlage oben im Skript)" >&2
  exit 1
fi

set -u
OUT="pr0data-antworten"
mkdir -p "$OUT"

ENDPOINTS=(
  "getallcardvalues"
  "getusercards?user_id=$USER_ID"
  "getcards"
  "getcard?id=$CARD_ID"
  "getdeckcards?deck_id=$DECK_ID"
  "getuserdecks?user_id=$USER_ID"
  "getuserprofile?user_id=$USER_ID"
  "getsettings"
  "getrandomdeck?user_id=$USER_ID"
  "getmatchresults"
)

for ep in "${ENDPOINTS[@]}"; do
  name="${ep%%\?*}"
  file="$OUT/$name.json"
  status=$(curl -s -o "$file" -w "%{http_code}" -H "X-ARENA-KEY: $PR0DATA_KEY" "$BASE/$ep")
  size=$(wc -c < "$file")
  echo "$name: HTTP $status, $size Bytes"
  head -c 300 "$file"
  echo
  echo
  sleep 1
done

echo "Fertig – Antworten in $OUT/"
