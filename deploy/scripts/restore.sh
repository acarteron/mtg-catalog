#!/bin/sh
# Restores an archive of /backups. Runs in a mongo:8 container.
#   restore.sh FILE [DATABASE] [--replace]
# DATABASE defaults to MONGO_DB. A database that already has collections is left alone, unless
# --replace is given: it is then dropped first.
set -eu
: "${MONGO_URI:?}" "${MONGO_DB:?}"
file="/backups/${1:?usage: restore.sh FILE [DATABASE] [--replace]}"
shift
target="$MONGO_DB"
replace=no
for a in "$@"; do
  case "$a" in
    --replace) replace=yes ;;
    -*) echo "unknown option: $a" >&2; exit 2 ;;
    *) target="$a" ;;
  esac
done
export target

# Reads the whole archive before anything is touched.
gzip -t "$file"

count=$(mongosh "$MONGO_URI" --quiet --eval 'db.getSiblingDB(process.env.target).getCollectionNames().length')
if [ "$count" != 0 ]; then
  if [ "$replace" != yes ]; then
    echo "database $target is not empty: use --replace to drop it first" >&2
    exit 1
  fi
  mongosh "$MONGO_URI" --quiet --eval 'db.getSiblingDB(process.env.target).dropDatabase()' >/dev/null
fi
mongorestore --quiet --uri="$MONGO_URI" --gzip --archive="$file" \
  --nsFrom='$db$.$collection$' --nsTo="$target.\$collection\$" --stopOnError
echo "restored $file into $target"
