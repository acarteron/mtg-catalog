#!/usr/bin/env sh
set -eu

# Smoke test Phase 1 (run as root if your user is not in the docker group)
# RED expected now (deploy stack not scaffolded yet).
# GREEN target:
# - compose up -d --build succeeds
# - GET http://localhost:8080/healthz returns 200

cd "$(dirname "$0")"

if docker compose version >/dev/null 2>&1; then
  DC="docker compose"
elif command -v docker-compose >/dev/null 2>&1; then
  DC="docker-compose"
else
  echo "docker compose not found" >&2
  exit 127
fi

$DC up -d --build

i=0
until curl -fsS http://localhost:8080/healthz >/tmp/mtg_healthz.json; do
  i=$((i+1))
  if [ "$i" -ge 30 ]; then
    echo "healthcheck failed: /healthz not ready" >&2
    $DC ps >&2 || true
    $DC logs --tail=100 api >&2 || true
    exit 1
  fi
  sleep 1
done

cat /tmp/mtg_healthz.json
