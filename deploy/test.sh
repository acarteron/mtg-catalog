#!/bin/sh
# Integration tests that need Docker: Go tests on a real Mongo and a real game engine, then backup and restore.
# Everything runs in throwaway containers; the real stack and its data are not touched.
set -eu
cd "$(dirname "$0")"
name="mtg-test-$$"
backups=$(mktemp -d)
engine=$(mktemp -d)
cleanup() {
  # The files belong to the container's root.
  docker exec "$name" sh -c 'rm -rf /backups/* /backups/.partial' >/dev/null 2>&1 || true
  docker rm -f -v "$name" >/dev/null 2>&1 || true
  docker rm "$name-engine" "$name-horde" >/dev/null 2>&1 || true
  rm -rf "$backups" "$engine"
}
trap cleanup EXIT
trap 'exit 1' INT TERM

echo "== game engine image"
docker build -q -t mtg-test-engine ../rules >/dev/null
docker create --name "$name-engine" mtg-test-engine >/dev/null
docker cp -q "$name-engine:/engine" "$engine/engine"
horde=""
if [ -f ../horde/vendor/config.toml ]; then
  echo "== horde image"
  docker build -q -t mtg-test-horde -f ../horde/Dockerfile .. >/dev/null
  docker create --name "$name-horde" mtg-test-horde >/dev/null
  docker cp -q "$name-horde:/horde" "$engine/horde"
  horde="$engine/horde"
else
  echo "== horde: SKIPPED, run horde/vendor.sh first"
fi

# Many databases are created: Mongo opens more files than the usual limit.
docker run -d --name "$name" --ulimit nofile=64000:64000 -p 127.0.0.1::27017 -e MONGO_URI=mongodb://127.0.0.1:27017 -e MONGO_DB=src \
  -v "$PWD/scripts:/scripts:ro" -v "$backups:/backups" mongo:8 >/dev/null
js() { docker exec "$name" mongosh --quiet "$1" --eval "$2"; }
i=0
until js admin 'db.runCommand({ping:1}).ok' >/dev/null 2>&1; do
  i=$((i + 1))
  [ "$i" -lt 60 ] || { echo "mongo did not start" >&2; exit 1; }
  sleep 1
done
port=$(docker port "$name" 27017/tcp | head -n1 | sed 's/.*://')

echo "== go integration tests"
(cd ../server && MONGO_URI="mongodb://127.0.0.1:$port" ENGINE_BIN="$engine/engine" HORDE_BIN="$horde" go test -count=1 -tags=integration ./...)

echo "== backup and restore"
fail() { echo "FAIL: $1" >&2; exit 1; }
state='JSON.stringify([db.runCommand({dbHash:1}).collections, db.users.getIndexes()])'
js src 'db.users.insertMany([{email:"a@example.com"},{email:"b@example.com"}]); db.users.createIndex({email:1},{unique:true,name:"uniq_email"}); db.decks.insertOne({name:"d"})' >/dev/null
before=$(js src "$state")
docker exec "$name" sh /scripts/backup.sh
file=$(docker exec "$name" sh -c 'cd /backups && ls *.archive.gz')

docker exec "$name" sh /scripts/restore.sh "$file" copy
[ "$(js copy "$state")" = "$before" ] || fail "the restored copy differs"

js src 'db.users.deleteMany({})' >/dev/null
if docker exec "$name" sh /scripts/restore.sh "$file" 2>/dev/null; then fail "overwrote a database without --replace"; fi
[ "$(js src 'db.users.countDocuments()')" = 0 ] || fail "a refused restore changed the data"
docker exec "$name" sh /scripts/restore.sh "$file" --replace
[ "$(js src "$state")" = "$before" ] || fail "--replace did not bring the data back"

docker exec "$name" sh -c 'head -c 100 "/backups/$1" > /backups/broken.archive.gz' sh "$file"
if docker exec "$name" sh /scripts/restore.sh broken.archive.gz --replace 2>/dev/null; then fail "accepted a broken archive"; fi
[ "$(js src "$state")" = "$before" ] || fail "a broken archive destroyed the data"

docker exec "$name" sh -c 'touch -d "30 days ago" /backups/src-old.archive.gz'
if docker exec -e MONGO_URI='not-a-uri' "$name" sh /scripts/backup.sh 2>/dev/null; then
  fail "a backup with a bad address succeeded"
fi
docker exec "$name" test -f /backups/src-old.archive.gz || fail "a failed backup removed an old one"
docker exec "$name" sh /scripts/backup.sh
docker exec "$name" test ! -f /backups/src-old.archive.gz || fail "the old backup was kept"
echo "ALL OK"
