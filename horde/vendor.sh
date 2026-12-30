#!/bin/sh
# Copies the sources of the dependencies in vendor/, for the Docker image: one of them is in a private
# repository, and no key goes into the image. Needs Cargo and access to that repository. Run it again
# when Cargo.lock changes. vendor/ is not to be committed or published.
set -eu
cd "$(dirname "$0")"
config=$(mktemp)
trap 'rm -f "$config"' EXIT
cargo vendor --locked vendor >"$config"
cp "$config" vendor/config.toml
echo "vendor/ is ready"
