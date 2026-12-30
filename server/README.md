# Server (Go)

Backend API and realtime game server for the MTG app.

## Status

Phase 2 done: configuration, Mongo connection, indexes at startup, `/healthz`, normalization rules. Phase 3 done: weekly card import from Scryfall, accounts, cards (resolve, search, printings) and the collection. All routes but the accounts need a token. The HTTP contract is `openapi.yaml`: change it first, the tests check every response against it.

Phase 7: games. `internal/games` keeps the rooms, the order of the commands and the journal; the Rust engine decides (`rules/crates/service`). `internal/gameclient` is the smallest client, for the tests, and `internal/robot` a very simple player.

Phase 7b: the horde, a seat played by another program (`/horde`). It is asked before the journal is written, and what it remembers is in the journal.

## Commands

- Unit tests: `go test ./...`
- Integration tests: `../deploy/test.sh` (starts a throwaway Mongo and builds the engine), or `MONGO_URI=... ENGINE_BIN=... HORDE_BIN=... go test -tags=integration ./...`. Without `HORDE_BIN`, the tests of the horde are skipped
- A player to try a client alone: `PASSWORD=... go run ./cmd/opponent -url https://localhost -email SECOND_ACCOUNT -code CODE`. With `-players 1` it plays alone against the horde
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
| `ENGINE_SOCKET` | none; the socket of the game engine, no game without it |
| `HORDE_SOCKET` | none; the socket of the horde, no such game without it |
| `SCRYFALL_USER_AGENT` | `mtg-catalog/0.1`, the application name Scryfall asks for |
