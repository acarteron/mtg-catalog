#!/bin/sh
# Dumps MONGO_DB into /backups. Runs in a mongo:8 container.
#   backup.sh        one backup
#   backup.sh loop   one now, then one a day (retried every 10 minutes on failure)
set -eu
umask 077
: "${MONGO_URI:?}" "${MONGO_DB:?}"
KEEP="${BACKUP_KEEP_DAYS:-14}"

backup() {
  name="$MONGO_DB-$(date -u +%Y%m%dT%H%M%SZ).archive.gz"
  # Renamed only once complete, so a file with its final name is always usable.
  mongodump --quiet --uri="$MONGO_URI" --db="$MONGO_DB" --gzip --archive="/backups/.partial" || return 1
  mv /backups/.partial "/backups/$name" || return 1
  echo "backup done: $name"
  # Old files go only after a success: a broken backup never removes the last good one.
  find /backups -name "$MONGO_DB-*.archive.gz" -mtime "+$KEEP" -delete
}

if [ "${1:-}" != loop ]; then
  backup
  exit
fi
while true; do
  if backup; then
    sleep 86400
  else
    echo "backup FAILED, retrying in 10 minutes" >&2
    sleep 600
  fi
done
