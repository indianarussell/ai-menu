#!/usr/bin/env bash
# Runs the repository contract tests on SQLite, then on PostgreSQL and MySQL
# when their URLs are set. The user in each URL must be able to create databases.
#
#   TEST_POSTGRES_URL=postgres://postgres:postgres@localhost:5432/postgres \
#   TEST_MYSQL_URL=mysql://root:root@127.0.0.1:3306/mysql \
#   ./scripts/test-databases.sh
set -euo pipefail
cd "$(dirname "$0")/../backend"

run() {
  echo "== $1"
  CONTRACT_DATABASE_URL="$2" cargo test --quiet -p infra --test contract
}

run "SQLite" ""
for pair in "PostgreSQL=${TEST_POSTGRES_URL:-}" "MySQL=${TEST_MYSQL_URL:-}"; do
  name="${pair%%=*}"
  url="${pair#*=}"
  if [ -n "$url" ]; then run "$name" "$url"; else echo "== $name skipped: no URL set"; fi
done
