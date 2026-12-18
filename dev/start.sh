#!/usr/bin/env bash
# Runs the app locally on http://localhost:3000 with a mock SSO (test users alice and bob,
# no passwords) and Mailpit (http://localhost:8125). With TWITCH_CLIENT_ID and
# TWITCH_CLIENT_SECRET exported, it syncs real IGDB data into dev/data/igdb; without them
# it serves offline fixtures from dev/data/fixtures.
set -euo pipefail
cd "$(dirname "$0")"
if lsof -iTCP:3000 -sTCP:LISTEN >/dev/null 2>&1; then
    echo "Port 3000 is in use (another local instance?). Stop it with: lsof -ti tcp:3000 | xargs kill" >&2
    exit 1
fi
docker compose up -d --wait
(cd ../app/rust && cargo build --release --quiet)
BIN="$(cd ../app/rust && pwd)/target/release/gamereleases"

if [ -n "${TWITCH_CLIENT_ID:-}" ] && [ -n "${TWITCH_CLIENT_SECRET:-}" ]; then
    data=data/igdb
    echo "Using IGDB (credentials from your environment)"
else
    data=data/fixtures
    "$BIN" dev-seed "$data"
    echo "No TWITCH_CLIENT_ID / TWITCH_CLIENT_SECRET: serving offline fixtures"
fi

export DATA_DIR="$data" APP_BASE_URL=http://localhost:3000 \
    OAUTH_URL=http://localhost:8180/default OAUTH_NAME="Local test SSO" \
    OAUTH_CLIENT_ID=gamereleases-local OAUTH_CLIENT_SECRET=mock-sso-accepts-any-value \
    SMTP_HOST=localhost SMTP_PORT=1125 SMTP_SECURITY=off SMTP_FROM=gamereleases@localhost \
    DEFAULT_FOLLOWS=alice:bob DEFAULT_USER_LOCALE=de
echo "App: http://localhost:3000  ·  Mail: http://localhost:8125"
exec "$BIN"
