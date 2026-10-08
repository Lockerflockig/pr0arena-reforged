#!/usr/bin/env sh
# Baut die Produktions-Images, getaggt mit dem aktuellen Git-Commit.
#   ./deploy/build.sh            → pr0arena-backend:<commit>, pr0arena-frontend:<commit> (+ :latest)
#   REGISTRY=registry.example.org/ ./deploy/build.sh   → mit Registry-Präfix
set -eu
root="$(cd "$(dirname "$0")/.." && pwd)"
tag="${TAG:-$(git -C "$root" rev-parse --short HEAD)}"
registry="${REGISTRY:-}"

for part in backend frontend; do
  image="${registry}pr0arena-${part}"
  docker build -t "$image:$tag" -t "$image:latest" "$root/$part"
  echo "✓ $image:$tag"
done
echo "Deploy: PUBLIC_ORIGIN=https://<domain> TAG=$tag docker stack deploy -c deploy/stack.yml pr0arena"
