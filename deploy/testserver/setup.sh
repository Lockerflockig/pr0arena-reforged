#!/usr/bin/env sh
# Erzeugt zufällige Secrets für den Testserver (deploy/testserver/secrets/, gitignored)
# und legt .env an, falls noch nicht vorhanden.
set -eu
cd "$(dirname "$0")"
mkdir -p secrets
chmod 700 secrets

gen() {
  head -c 24 /dev/urandom | od -An -tx1 | tr -d ' \n'
}

for name in pr0data_api_key jwt_secret admin_token devapi_login_password; do
  if [ ! -s "secrets/$name" ]; then
    gen > "secrets/$name"
    chmod 600 "secrets/$name"
    echo "erzeugt: secrets/$name"
  fi
done

[ -f .env ] || { cp .env.example .env; echo "erzeugt: .env – bitte Domains eintragen"; }

echo
echo "Passwort für die Dummy-Login-Seite (Benutzername egal):"
cat secrets/devapi_login_password; echo
echo
echo "Start: docker compose up -d --build"
