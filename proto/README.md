# Proto

- `mtg/game/v1/game.proto`: between a game client and the server, one message per binary WebSocket frame.
- `mtg/engine/v1/engine.proto`: between the Go server and the Rust engine, or the horde, on a local socket.

After a change, run `./generate.sh` (needs `protoc`, Go and Cargo) and commit the result with it: code for Go (`server/internal/gamepb`, `enginepb`), C# (`game/Assets/Core/Generated`) and Rust (`rules/crates/proto/src/gen`). The version of `Google.Protobuf` in `game/plugins.sh` goes with the one of `protoc`.

## Golden messages

`golden/*.txt` are written by hand; `generate.sh` makes the `.bin`. The tests of the three languages read them and must write back the same bytes.

`golden/game.frames` is a whole game as one player received it, each message after its length (4 bytes, big end first), then a new snapshot. A client that follows the events must end in that state. To record another one: `server/cmd/opponent` with `-record`. `golden/horde.frames` is a game against the horde, made by the test `TestHorde_AWholeGameAndTheSameAgain` with `RECORD=file`.
