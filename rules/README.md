# Rules engine (Rust)

Standalone Cargo workspace. Design: `docs/ENGINE.md`.

## Status

`crates/oracle` turns English Oracle text into a typed IR. A line is understood in full or refused. There is no engine yet.

## Commands

- Tests: `cargo test`
- Coverage: `cargo run --release --bin coverage -- CARDS.jsonl [--deck LIST.txt] [--top N] [--sample N]`

`CARDS.jsonl` is Scryfall's `oracle-cards` bulk file, decompressed. Its link is the `jsonl_download_uri` field of `https://api.scryfall.com/bulk-data/oracle-cards`. Do not commit it.

`--deck` reads one `4 Card Name` per line (Arena exports work) and lists the cards that are refused.
