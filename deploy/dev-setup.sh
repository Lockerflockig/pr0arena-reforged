#!/usr/bin/env sh
# Erzeugt zufällige Secrets für die lokale Entwicklung (deploy/dev-secrets/, gitignored).
# devapi und Backend lesen dieselben Dateien, daher passen die Werte automatisch zusammen.
set -eu
dir="$(dirname "$0")/dev-secrets"
mkdir -p "$dir"
for name in pr0data_api_key jwt_secret admin_token; do
  if [ ! -s "$dir/$name" ]; then
    head -c 32 /dev/urandom | od -An -tx1 | tr -d ' \n' > "$dir/$name"
    echo "erzeugt: $dir/$name"
  fi
done
echo "Dev-Secrets bereit. Start: docker compose -f deploy/docker-compose.dev.yml up --build"
