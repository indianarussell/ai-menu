#!/bin/sh
# Puts a backup back: ./restore.sh backups/2026-12-31-0300.dump
# The data from before stays in the database under another name.
set -eu
cd "$(dirname "$0")"
dump=${1:?Give a backup file, such as backups/2026-12-31-0300.dump}
photos="${dump%.dump}.photos.tar.gz"
old="before_restore_$(date +%Y%m%d%H%M%S)"
in_db() { docker compose exec -T db "$@"; }

# Nothing changes for diners until the whole file has been read without an error.
in_db dropdb -U kopi --if-exists kopi_restore
in_db createdb -U kopi kopi_restore
in_db pg_restore -U kopi --exit-on-error -d kopi_restore < "$dump"

docker compose stop api
in_db psql -U kopi -d postgres -qv ON_ERROR_STOP=1 \
    -c "ALTER DATABASE kopi RENAME TO $old" \
    -c "ALTER DATABASE kopi_restore RENAME TO kopi"
docker compose start api
if [ -f "$photos" ]; then
    docker compose exec -T api tar -C /photos -xzf - < "$photos"
fi
echo "Restored $dump. The data from before is in the database \"$old\"."
