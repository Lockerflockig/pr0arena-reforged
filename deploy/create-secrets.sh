#!/usr/bin/env bash
# Legt die Produktions-Secrets im Swarm an. Werte werden verdeckt abgefragt und landen
# weder in der Shell-History noch in einer Datei.
#   ./deploy/create-secrets.sh            → alle fehlenden anlegen
#   ./deploy/create-secrets.sh --rotate   → vorhandene ersetzen (Stack danach neu deployen)
set -euo pipefail

declare -A descr=(
  [pr0arena_pr0data_api_key]="Server-Key für pr0data (X-ARENA-KEY)"
  [pr0arena_jwt_secret]="JWT-Secret, mit dem pr0data die Login-Tokens signiert"
  [pr0arena_admin_token]="Admin-Token für /admin (leer lassen = zufällig erzeugen)"
  [pr0arena_export_api_key]="Schlüssel, mit dem pr0data Ergebnisse abholt (leer lassen = zufällig erzeugen)"
)

rotate=false
[[ "${1:-}" == "--rotate" ]] && rotate=true

for name in pr0arena_pr0data_api_key pr0arena_jwt_secret pr0arena_admin_token pr0arena_export_api_key; do
  if docker secret inspect "$name" >/dev/null 2>&1; then
    if ! $rotate; then
      echo "✓ $name existiert bereits"
      continue
    fi
    echo "Hinweis: $name muss vor dem Ersetzen von keinem Service mehr benutzt werden (docker stack rm pr0arena)."
    docker secret rm "$name" >/dev/null
  fi
  read -r -s -p "${descr[$name]}: " value
  echo
  if [[ -z "$value" && ( "$name" == "pr0arena_admin_token" || "$name" == "pr0arena_export_api_key" ) ]]; then
    value="$(head -c 32 /dev/urandom | od -An -tx1 | tr -d ' \n')"
    echo "  zufällig erzeugt – einmalig angezeigt: $value"
  fi
  [[ -z "$value" ]] && { echo "  leer – abgebrochen"; exit 1; }
  printf '%s' "$value" | docker secret create "$name" - >/dev/null
  unset value
  echo "✓ $name angelegt"
done
