# Server (Go)

Backend API, and later the realtime server, for the MTG app.

## Status

Phase 2 done: configuration, Mongo connection, indexes at startup, `/healthz`, normalization rules. Phase 3 done: weekly card import from Scryfall, accounts, cards (resolve, search, printings) and the collection. All routes but the accounts need a token. The HTTP contract is `openapi.yaml`: change it first, the tests check every response against it.

## Commands

- Unit tests: `go test ./...`
- Integration tests: `../deploy/test.sh` (starts a throwaway Mongo), or `MONGO_URI=... go test -tags=integration ./...`
- Import check on a real file: add `BULK_FILE=/path/to/cards.jsonl.gz` and `-run RealFile ./internal/cards`

## Settings

| Variable | Default |
|---|---|
| `JWT_SECRET` | none, required, 32 characters or more |
| `REGISTRATION_INVITE_CODE` | none; registration is closed without it |
| `CORS_ORIGINS` | none; comma-separated web origins |
| `API_ADDR` | `:8080` |
| `MONGO_URI` | `mongodb://localhost:27017` |
| `MONGO_DB` | `mtg` |
| `CARDS_SYNC_DAYS` | `7` |
| `SCRYFALL_USER_AGENT` | `mtg-catalog/0.1`, the application name Scryfall asks for |
