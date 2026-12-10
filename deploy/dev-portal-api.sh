#!/bin/sh
# Run from any directory. Ctrl+C stops the API; the DB volume survives restarts.
set -eu
cd "$(dirname "$0")/.."
umask 077
mkdir -p var/portal
secret=var/portal/postgres-password
if [ ! -s "$secret" ]; then
    openssl rand -hex 32 > "$secret"
fi
db() { docker compose -f deploy/compose.dev-db.yml "$@"; }
db up -d --wait db
addr=$(db port db 5432)
DATABASE_PASSWORD=$(cat "$secret")
export DATABASE_PASSWORD DATABASE_URL="postgresql://$addr/goat" DATABASE_USER=goat
export GOAT_MODE=server GOAT_ROLE=all GOAT_BIND=127.0.0.1:19191 STORAGE_MODE=file
export LOCAL_STORAGE_ROOT=var/portal/objects GOAT_JOBS_ROOT=var/portal/jobs
exec cargo run --release --locked -p goat-server
