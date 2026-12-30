#!/usr/bin/env sh
# Starts the stack, then checks /healthz directly and through Caddy, and the web app.
set -eu
cd "$(dirname "$0")"

if docker compose version >/dev/null 2>&1; then
  DC="docker compose"
elif command -v docker-compose >/dev/null 2>&1; then
  DC="docker-compose"
else
  echo "docker compose not found" >&2
  exit 127
fi

# Without a .env, use a secret for this run only.
if [ ! -f .env ] && [ -z "${JWT_SECRET:-}" ]; then
  JWT_SECRET=$(od -An -N32 -tx1 /dev/urandom | tr -d ' \n')
  export JWT_SECRET
fi

$DC up -d --build

# $1: label, then the curl arguments
check() {
  label=$1
  shift
  i=0
  until body=$(curl -fsS "$@" 2>/dev/null); do
    i=$((i + 1))
    if [ "$i" -ge 30 ]; then
      echo "$label: not ready" >&2
      $DC ps >&2 || true
      $DC logs --tail=100 api caddy >&2 || true
      exit 1
    fi
    sleep 1
  done
  echo "$label: $body"
}
check "api" http://127.0.0.1:8080/healthz
$DC exec -T engine /engine ping
echo "engine: ok"
# Only with COMPOSE_PROFILES=horde.
if $DC config --services | grep -qx horde; then
  $DC exec -T horde /horde ping
  echo "horde: ok"
fi
if [ -z "${SITE_ADDRESS:-}" ] && { [ ! -f .env ] || grep -qx 'SITE_ADDRESS=localhost' .env; }; then
  # -k: Caddy signs localhost with its own authority.
  check "caddy (https)" -k https://localhost/healthz
  check "web app" -k -o /dev/null -w '%{http_code}' https://localhost/
fi
