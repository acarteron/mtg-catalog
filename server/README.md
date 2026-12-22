# Server (Go)

Backend API, and later the realtime server, for the MTG app.

## Status

Phase 2 done: configuration, Mongo connection, indexes at startup, `/healthz`, normalization rules. No business route yet (phase 3).

## Commands

- Unit tests: `go test ./...`
- Integration tests: `../deploy/test.sh` (starts a throwaway Mongo), or `MONGO_URI=... go test -tags=integration ./...`

## Settings

| Variable | Default |
|---|---|
| `JWT_SECRET` | none, required |
| `API_ADDR` | `:8080` |
| `MONGO_URI` | `mongodb://localhost:27017` |
| `MONGO_DB` | `mtg` |
