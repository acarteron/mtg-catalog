#!/bin/sh
# Fetches the libraries the protocol needs into Assets/Plugins. Run once before opening Unity.
# The versions go with the one of protoc: see proto/generate.sh.
set -eu
cd "$(dirname "$0")"
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
mkdir -p Assets/Plugins
get() { # package, version, sha256, file
  curl -fsS -o "$tmp/$1.zip" "https://api.nuget.org/v3-flatcontainer/$1/$2/$1.$2.nupkg"
  echo "$3  $tmp/$1.zip" | sha256sum -c --quiet
  unzip -q -o -j "$tmp/$1.zip" "lib/netstandard2.0/$4" -d Assets/Plugins
}
get google.protobuf 3.37.1 671765a251c0fd59bed7081513a98bc6e491e7f2199fa120affd87174286a15e Google.Protobuf.dll
get system.runtime.compilerservices.unsafe 4.5.3 96764c52a44ee1161151e48ef07489f72047a851cb55b99e9f01d6908536d1a9 System.Runtime.CompilerServices.Unsafe.dll
echo "Assets/Plugins is ready"
