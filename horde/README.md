# Horde (Rust)

The opponent nobody plays: one to three players together against waves of zombies. A program of its own, optional, asked by the Go server on a Unix socket (`HORDE_SOCKET`).

**It depends on a private repository** (Estran, which composes the waves). Without access to it this folder does not build, and everything else in this repository works. No source of Estran may be committed here: `vendor/` is ignored by Git.

## How it plays

- Two turns of grace. Then each turn: untap, say how hard it will press and why, play cards of its library, make a wave of creatures, attack with everything. It never blocks.
- Its library is its life: 30 cards, and 15 more for each other player. Unblocked attackers take as many cards as their power. Without library and creatures, it has lost.
- The players apply the text of its cards, and move them: they may act on everything it has.
- It waits for a "pass" of every player after each card it plays, and in the blocks and damage steps.
- Without a library, no more waves.

Thalweg decides the pressure (`content/pressure.domain`, `content/pressure.rules`), Estran the composition of a wave (`content/zombies.json`). Estran is made for a route: here its progress is the number of the wave. The cards of the library are chosen by the server (`server/internal/games/horde.go`).

## How it is asked

`Think` and `Thought` in `/proto/mtg/engine/v1/engine.proto`. The server asks after each event, with what the seat of the horde sees and what it remembered. The program keeps nothing. What it does depends only on the view and the memory, so a restart changes nothing, and a journal played again gives the same waves for the same reasons.

## Commands

- Tests: `cargo test` (whole games on the real engine)
- Through the server: `HORDE_BIN=horde/target/debug/horde`, see `server/README.md`
- For Docker: `./vendor.sh`, then `COMPOSE_PROFILES=horde` in `deploy/.env`. Run it again when `Cargo.lock` changes.
