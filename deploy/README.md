# Deploy

Docker Compose deployment for the MTG app (Caddy + API + Mongo).

## Status

Phase 1 test-first in progress (smoke test defined, stack not scaffolded yet).

## Smoke test (Phase 1)

Run as root for now (user not in docker group yet):

```sh
sudo sh ./deploy/smoke.sh
```

Expected now: RED (missing compose stack / API image / service wiring).
Target GREEN: command succeeds and prints `/healthz` JSON with `"ok":true`.

Note: `deploy/smoke.sh` supports `docker compose` and falls back to `docker-compose`.
