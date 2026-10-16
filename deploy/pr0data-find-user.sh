#!/usr/bin/env bash
# Sucht eine User-ID mit Karten (getusercards nicht leer), um das echte Antwortformat zu sehen.
# Probiert die angegebenen Bereiche der Reihe nach (Standard: 1–199, 1 s Pause), hört beim ersten Treffer
# auf und speichert nur dessen erste Karte – mehr braucht es fürs Format nicht.
#
#   bash deploy/pr0data-find-user.sh              # 1–199
#   bash deploy/pr0data-find-user.sh 1-12 101-112
#
# Key aus deploy/pr0data-probe.env (wie pr0data-probe.sh).

ENV_FILE="$(dirname "$0")/pr0data-probe.env"
[ -f "$ENV_FILE" ] && . "$ENV_FILE"
BASE="${BASE:-https://tcg.pr0data.com/api}"
if [ -z "${PR0DATA_KEY:-}" ] || [ "$PR0DATA_KEY" = "HIER_DEN_KEY_EINTRAGEN" ]; then
  echo "Kein Key: $ENV_FILE anlegen (Vorlage oben in pr0data-probe.sh)" >&2
  exit 1
fi

OUT="pr0data-antworten"
mkdir -p "$OUT"

RANGES=("${@:-1-199}")
IDS=()
for r in "${RANGES[@]}"; do
  IDS+=($(seq "${r%-*}" "${r#*-}"))
done

for id in "${IDS[@]}"; do
  body=$(curl -s -H "X-ARENA-KEY: $PR0DATA_KEY" "$BASE/getusercards?user_id=$id")
  if printf '%s' "$body" | grep -q '"data":\[\]'; then
    echo "$id: leer"
  elif printf '%s' "$body" | grep -q '"ok":true'; then
      # nur die erste Karte behalten (alles bis zum Ende des ersten Objekts in der Liste)
      first=$(printf '%s' "$body" | python3 -c 'import json,sys; d=json.load(sys.stdin)["data"]; c=d["cards"] if isinstance(d,dict) else d; print(json.dumps({"anzahl":len(c),"erste_karte":c[0]},ensure_ascii=False,indent=1))' 2>/dev/null)
      echo "$id: Treffer"
      printf '%s\n' "${first:-$(printf '%s' "$body" | head -c 800)}" | tee "$OUT/getusercards-beispiel.json"
      echo "USER_ID=$id – gespeichert in $OUT/getusercards-beispiel.json"
      exit 0
    else
      echo "$id: $(printf '%s' "$body" | head -c 120)"
    fi
    sleep 1
done
echo "Kein Treffer"
exit 1
