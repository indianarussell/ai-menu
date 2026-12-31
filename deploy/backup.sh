#!/bin/sh
# Saves the database and the photos to deploy/backups, keeps 14 days, and
# copies them off this server when BACKUP_BUCKET is set. Run it daily with cron.
set -eu
umask 077
cd "$(dirname "$0")"
. ./.env
mkdir -p backups
now=$(date +%Y-%m-%d-%H%M)

# Written under another name first, so a broken backup never looks like a good one.
docker compose exec -T db pg_dump -U kopi -Fc kopi > backups/part
mv backups/part "backups/$now.dump"
docker compose exec -T api tar -C /photos -czf - . > backups/part
mv backups/part "backups/$now.photos.tar.gz"

find backups -type f -mtime +13 -delete
if [ -n "${BACKUP_BUCKET:-}" ]; then
    docker compose run --rm -T offsite
fi
echo "Saved backups/$now.dump"
