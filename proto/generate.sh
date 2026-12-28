#!/bin/sh
# Regenerates the code of the messages, for Go, Rust and C#. Needs protoc, Go and Cargo.
# The result is committed: after a change of a .proto, run this and commit both.
set -eu
cd "$(dirname "$0")"
bin=$(mktemp -d)
trap 'rm -rf "$bin"' EXIT
(cd ../server && go build -o "$bin/protoc-gen-go" google.golang.org/protobuf/cmd/protoc-gen-go)
PATH="$bin:$PATH" protoc -I . --go_out=../server --go_opt=module=github.com/acarteron/mtg/server \
  mtg/game/v1/game.proto mtg/engine/v1/engine.proto
mkdir -p ../game/Assets/Core/Generated
protoc -I . --csharp_out=../game/Assets/Core/Generated mtg/game/v1/game.proto
(cd ../rules && cargo run -q -p mtg-proto-gen)
# The messages every language must read and write the same way.
for f in golden/*.txt; do
  case "$f" in *command*) type=ClientMessage ;; *) type=ServerMessage ;; esac
  protoc -I . --encode="mtg.game.v1.$type" mtg/game/v1/game.proto < "$f" > "${f%.txt}.bin"
done
