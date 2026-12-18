#!/usr/bin/env bash
# Verifies a restored gamereleases data volume and that the Rust server runs on it unchanged.
#
#   scripts/verify-backup.sh <restored dir>        # directory with gamereleases.sqlite (or its data/ subdir,
#                                                  # e.g. the --target of `restic restore ... --path /data`)
#   scripts/verify-backup.sh --volume <name>       # a Docker volume, e.g. gamereleases_data (copied read-only)
# Options:
#   --bin PATH       Rust binary (default: app/rust/target/release/gamereleases, built if missing)
#   --image IMAGE    run the server from this Docker image instead of a local binary
#   --compare-js     also start the JS app (app/main.js) on a second copy and compare the public pages
#   --with-igdb      keep TWITCH_CLIENT_ID/SECRET from the environment (the copy is synced from IGDB)
#   --port N         port for the server (default 3999; the JS app uses N+1)
#   --keep           keep the working copy (its path is printed)
#
# The backup itself is never modified: everything runs on a copy in a temporary directory.
# Configuration comes from your shell (APP_BASE_URL, OAUTH_*, DEFAULT_*), like docker-compose.yml;
# SMTP is always switched off so no release mail can be sent, and IGDB unless --with-igdb.
# Output is PASS/FAIL lines and row counts only — never row contents, tokens or addresses.
set -uo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
SOURCE="" VOLUME="" BIN="" IMAGE="" COMPARE_JS=0 WITH_IGDB=0 PORT=3999 KEEP=0
while [ $# -gt 0 ]; do
    case "$1" in
        --volume) VOLUME="$2"; shift 2 ;;
        --bin) BIN="$2"; shift 2 ;;
        --image) IMAGE="$2"; shift 2 ;;
        --compare-js) COMPARE_JS=1; shift ;;
        --with-igdb) WITH_IGDB=1; shift ;;
        --port) PORT="$2"; shift 2 ;;
        --keep) KEEP=1; shift ;;
        -h|--help) sed -n '2,19p' "$0"; exit 0 ;;
        *) SOURCE="$1"; shift ;;
    esac
done

FAILED=0
pass() { printf 'PASS %s\n' "$*"; }
fail() { printf 'FAIL %s\n' "$*"; FAILED=1; }
info() { printf '     %s\n' "$*"; }
need() { command -v "$1" >/dev/null 2>&1 || { echo "FAIL missing tool: $1"; exit 2; }; }
need sqlite3; need curl; need openssl

WORK="$(mktemp -d "${TMPDIR:-/tmp}/gamereleases-verify.XXXXXX")"
PIDS=()
cleanup() {
    for pid in "${PIDS[@]:-}"; do [ -n "$pid" ] && kill "$pid" 2>/dev/null; done
    [ -n "$IMAGE" ] && docker rm -f gamereleases-verify >/dev/null 2>&1
    wait 2>/dev/null
    if [ "$KEEP" = 1 ]; then info "working copy kept in $WORK"; else rm -rf "$WORK"; fi
}
trap cleanup EXIT

# 1. Copy the database (with its WAL and shared-memory files) ----------------------------------
mkdir -p "$WORK/rust"
if [ -n "$VOLUME" ]; then
    need docker
    docker run --rm -v "$VOLUME:/source:ro" -v "$WORK/rust:/copy" alpine:3.23 \
        sh -c 'cp -a /source/. /copy/ && chown -R '"$(id -u):$(id -g)"' /copy' >/dev/null || { echo "FAIL copying volume $VOLUME"; exit 2; }
else
    [ -n "$SOURCE" ] || { sed -n '2,19p' "$0"; exit 2; }
    dir="$SOURCE"
    [ -f "$dir/gamereleases.sqlite" ] || dir="$SOURCE/data"
    [ -f "$dir/gamereleases.sqlite" ] || { echo "FAIL no gamereleases.sqlite in $SOURCE or $SOURCE/data"; exit 2; }
    for f in gamereleases.sqlite gamereleases.sqlite-wal gamereleases.sqlite-shm; do
        [ -f "$dir/$f" ] && cp -p "$dir/$f" "$WORK/rust/"
    done
fi
DB="$WORK/rust/gamereleases.sqlite"
[ -f "$DB" ] && pass "database copied ($(du -h "$DB" | cut -f1 | tr -d ' '))" || { fail "database file missing in the backup"; exit 1; }

# 2. Integrity, schema and row counts ---------------------------------------------------------
sql() { sqlite3 -batch -noheader "$DB" "$1" 2>&1; }
integrity="$(sql 'pragma integrity_check;')"
[ "$integrity" = "ok" ] && pass "integrity_check" || fail "integrity_check ($(printf '%s\n' "$integrity" | wc -l | tr -d ' ') problems)"
fk="$(sql 'pragma foreign_key_check;' | wc -l | tr -d ' ')"
[ "$fk" = 0 ] && pass "foreign_key_check" || fail "foreign_key_check ($fk violations)"

# table|column|type|notnull|default|pk as created and migrated by app/src/db.js (column order may
# differ in databases created before a column was added, so the lists are compared sorted)
EXPECTED_SCHEMA="$(sort <<'EOF'
users|id|integer|0||1
users|sub|text|1||0
users|username|text|1||0
users|email|text|0||0
users|name|text|0||0
users|ics_token|text|1||0
users|email_notifications|integer|1|1|0
users|email_synced_at|integer|0||0
users|created_at|integer|1||0
users|locale|text|0||0
users|view_profile|text|0||0
users|view_discovery|text|0||0
sessions|id|text|0||1
sessions|user_id|integer|1||0
sessions|id_token|text|0||0
sessions|expires_at|integer|1||0
sessions|admin_until|integer|1|0|0
login_states|state|text|0||1
login_states|verifier|text|1||0
login_states|return_to|text|0||0
login_states|silent|integer|1|0|0
login_states|created_at|integer|1||0
games|id|integer|0||1
games|name|text|1||0
games|slug|text|0||0
games|url|text|0||0
games|cover_image_id|text|0||0
games|art_image_id|text|0||0
games|video_id|text|0||0
games|hypes|integer|1|0|0
games|updated_at|integer|1||0
releases|game_id|integer|1||1
releases|day|text|1||2
releases|platform|text|1||3
releases|precision|text|1|'day'|4
reminders|user_id|integer|1||1
reminders|game_id|integer|1||2
reminders|created_at|integer|1||0
notifications|user_id|integer|1||1
notifications|game_id|integer|1||2
notifications|day|text|1||3
notifications|sent_at|integer|1||0
meta|key|text|0||1
meta|value|text|0||0
user_platform_preferences|user_id|integer|1||1
user_platform_preferences|platform|text|1||2
user_platform_preferences|enabled|integer|1||0
follows|follower_id|integer|1||1
follows|followee_id|integer|1||2
follows|created_at|integer|1||0
default_follows_applied|follower|text|1||1
default_follows_applied|followee|text|1||2
default_follows_applied|applied_at|integer|1||0
events|id|integer|0||1
events|name|text|1||0
events|slug|text|1||0
events|description|text|0||0
events|logo_image_id|text|0||0
events|start_time|integer|0||0
events|end_time|integer|0||0
events|time_zone|text|0||0
events|live_stream_url|text|0||0
events|igdb_updated_at|integer|0||0
events|refreshed_at|integer|1||0
event_games|event_id|integer|1||1
event_games|game_id|integer|1||2
event_games|position|integer|1||0
event_games|video_id|text|0||0
game_details|game_id|integer|0||1
game_details|details|text|1||0
game_details|fetched_at|integer|1||0
game_popularity|game_id|integer|0||1
game_popularity|visits|real|1||0
game_popularity|want_to_play|real|1||0
game_popularity|refreshed_at|text|1||0
index|releases_day
index|reminders_game
index|events_slug
EOF
)"
TABLES="users sessions login_states games releases reminders notifications meta user_platform_preferences follows default_follows_applied events event_games game_details game_popularity"
actual_schema() {
    for t in $(sqlite3 -batch -noheader "$DB" "select name from sqlite_master where type = 'table' and name not like 'sqlite_%' order by name;"); do
        sqlite3 -batch -noheader -separator '|' "$DB" "select '$t', name, lower(type), \"notnull\", ifnull(dflt_value, ''), pk from pragma_table_info('$t');"
    done
    sqlite3 -batch -noheader "$DB" "select 'index|' || name from sqlite_master where type = 'index' and sql is not null order by name;"
}
check_schema() { # label
    local actual missing extra
    actual="$(actual_schema | sort)"
    missing="$(comm -23 <(printf '%s\n' "$EXPECTED_SCHEMA") <(printf '%s\n' "$actual") | wc -l | tr -d ' ')"
    extra="$(comm -13 <(printf '%s\n' "$EXPECTED_SCHEMA") <(printf '%s\n' "$actual"))"
    if [ "$missing" = 0 ] && [ -z "$extra" ]; then pass "schema $1"; else
        fail "schema $1 ($missing missing, $(printf '%s' "$extra" | grep -c . ) unexpected)"
        comm -3 <(printf '%s\n' "$EXPECTED_SCHEMA") <(printf '%s\n' "$actual") | cut -d'|' -f1,2 | sed 's/^/       /'
    fi
}
check_schema "matches app/src/db.js"
journal="$(sql 'pragma journal_mode;')"
[ "$journal" = "wal" ] && pass "journal_mode wal" || info "journal_mode $journal (the server switches it to wal)"
info "row counts:"
for t in $TABLES; do printf '       %-26s %s\n' "$t" "$(sql "select count(*) from $t;" 2>/dev/null || echo missing)"; done
info "$(printf 'active sessions: %s, users with mail on: %s' "$(sql "select count(*) from sessions where expires_at > strftime('%s','now');")" "$(sql "select count(*) from users where email_notifications = 1 and email is not null and email != '';")")"
for key in last_sync last_event_sync last_notify_day popscore_completed; do
    value="$(sql "select value from meta where key = '$key';")"
    info "meta $key: ${value:--}"
done
[ "$(sql "select count(*) from meta where key = 'unsubscribe_salt';")" = 1 ] && pass "unsubscribe salt present" || info "no unsubscribe salt yet (created on the first mail)"

# Values for the page checks, kept in shell variables only
USERNAME="$(sql "select username from users order by id limit 1;")"
ICS_TOKEN="$(sql "select ics_token from users order by id limit 1;")"
EMAIL_USER="$(sql "select username from users where email is not null and email != '' order by id limit 1;")"
EMAIL="$(sql "select email from users where username = '$(printf '%s' "$EMAIL_USER" | sed "s/'/''/g")';")"
SALT="$(sql "select value from meta where key = 'unsubscribe_salt';")"
EVENT_SLUG="$(sql "select slug from events order by start_time desc limit 1;")"
GAME_ID="$(sql "select id from games order by hypes desc limit 1;")"
urlenc() { local s="$1" out="" c i; for ((i = 0; i < ${#s}; i++)); do c="${s:i:1}"; case "$c" in [a-zA-Z0-9.~_-]) out+="$c" ;; *) out+="$(printf '%%%02X' "'$c")" ;; esac; done; printf '%s' "$out"; }

# 3. Start the server(s) on copies ------------------------------------------------------------
cp -Rp "$WORK/rust" "$WORK/js"
run_env() {
    env -u SMTP_HOST -u SMTP_FROM -u SMTP_USERNAME -u SMTP_PASSWORD \
        $([ "$WITH_IGDB" = 1 ] || echo "-u TWITCH_CLIENT_ID -u TWITCH_CLIENT_SECRET") \
        APP_BASE_URL="${APP_BASE_URL:-https://gamereleases.by.vincent.mahn.ke}" "$@"
}
wait_up() { # port label
    for _ in $(seq 1 100); do curl -sf -o /dev/null "http://127.0.0.1:$1/healthz" && return 0; sleep 0.2; done
    fail "$2 did not start"; return 1
}
if [ -n "$IMAGE" ]; then
    need docker
    docker run -d --name gamereleases-verify -p "127.0.0.1:$PORT:3000" -v "$WORK/rust:/app/data" \
        -e APP_BASE_URL="${APP_BASE_URL:-https://gamereleases.by.vincent.mahn.ke}" \
        $(for v in OAUTH_URL OAUTH_NAME OAUTH_CLIENT_ID OAUTH_CLIENT_SECRET DEFAULT_FOLLOWS DEFAULT_USER_LOCALE; do [ -n "${!v:-}" ] && printf -- '-e %s ' "$v"; done) \
        $([ "$WITH_IGDB" = 1 ] && printf -- '-e TWITCH_CLIENT_ID -e TWITCH_CLIENT_SECRET') \
        "$IMAGE" >/dev/null || { fail "docker run $IMAGE"; exit 1; }
else
    BIN="${BIN:-$ROOT/app/rust/target/release/gamereleases}"
    if [ ! -x "$BIN" ]; then
        need cargo
        (cd "$ROOT/app/rust" && cargo build --release --quiet) || { fail "cargo build"; exit 1; }
    fi
    run_env DATA_DIR="$WORK/rust" PORT="$PORT" "$BIN" > "$WORK/rust.log" 2>&1 &
    PIDS+=($!)
fi
wait_up "$PORT" "Rust server" || exit 1
pass "Rust server started on the copy"
if [ "$COMPARE_JS" = 1 ]; then
    need node
    [ -d "$ROOT/app/node_modules/express" ] || (cd "$ROOT/app" && npm ci --omit=dev --silent) >/dev/null
    (cd "$ROOT/app" && run_env DATA_DIR="$WORK/js" PORT="$((PORT + 1))" node main.js > "$WORK/js.log" 2>&1) &
    PIDS+=($!)
    wait_up "$((PORT + 1))" "JS server" && pass "JS server started on a second copy"
fi

# 4. Pages --------------------------------------------------------------------------------------
check() { # label expected-status path [grep pattern]
    local out code
    out="$WORK/page"
    code="$(curl -s -o "$out" -w '%{http_code}' "http://127.0.0.1:$PORT$3")"
    if [ "$code" != "$2" ]; then fail "$1 (HTTP $code, expected $2)"; return; fi
    if [ -n "${4:-}" ] && ! grep -q -- "$4" "$out"; then fail "$1 (unexpected content)"; return; fi
    pass "$1"
}
check "GET /healthz" 200 /healthz '"ok":true'
check "GET / (calendar)" 200 / 'class="calendar-days"'
check "GET /?layout=month" 200 '/?layout=month' 'class="month-grid"'
check "GET /hot" 200 /hot '<title>'
check "GET /events" 200 /events '<title>'
[ -n "$EVENT_SLUG" ] && check "GET /events/<latest event>" 200 "/events/$(urlenc "$EVENT_SLUG")" '<title>'
check "GET /search?q=a" 200 '/search?q=a' 'name="q"'
[ -n "$GAME_ID" ] && check "GET /games/<hottest>/detail" 200 "/games/$GAME_ID/detail" 'game-detail'
check "GET /static/app.css" 200 /static/app.css
check "GET unknown page" 404 /no-such-page
people="$(curl -s -o /dev/null -w '%{http_code}' "http://127.0.0.1:$PORT/people")"
case "$people" in 302|401) pass "GET /people needs a login ($people)" ;; *) fail "GET /people ($people)" ;; esac
if [ -n "$USERNAME" ]; then
    check "GET /u/<first user>" 200 "/u/$(urlenc "$USERNAME")" 'profile-head'
    check "ICS feed of the first user" 200 "/$(urlenc "$USERNAME")/$ICS_TOKEN.ics" 'BEGIN:VCALENDAR'
    check "ICS feed with a wrong token" 404 "/$(urlenc "$USERNAME")/wrong-token.ics"
fi
if [ -n "$EMAIL" ] && [ -n "$SALT" ]; then
    token="$(printf '%s' "$EMAIL" | tr '[:upper:]' '[:lower:]' | sed 's/^[[:space:]]*//;s/[[:space:]]*$//' \
        | openssl dgst -sha256 -hmac "$SALT" -binary | openssl base64 -A | tr '+/' '-_' | tr -d '=')"
    check "existing unsubscribe link (GET, nothing changed)" 200 "/unsubscribe/$(urlenc "$EMAIL_USER")/$token" 'method="post"'
fi
unset EMAIL SALT ICS_TOKEN token
if [ -n "${OAUTH_URL:-}" ]; then
    loc="$(curl -s -o /dev/null -w '%{redirect_url}' "http://127.0.0.1:$PORT/login")"
    case "$loc" in "${OAUTH_URL%/}"/*code_challenge*) pass "GET /login redirects to the SSO" ;; *) fail "GET /login (no SSO redirect)" ;; esac
fi
check_schema "after the server's migrations"

if [ "$COMPARE_JS" = 1 ]; then
    same=0 differ=0
    for path in / '/?layout=month' /hot /events /search '/search?q=a' /no-such-page ${USERNAME:+/u/$(urlenc "$USERNAME")}; do
        a="$(curl -s "http://127.0.0.1:$PORT$path" | openssl dgst -sha256 -r | cut -d' ' -f1)"
        b="$(curl -s "http://127.0.0.1:$((PORT + 1))$path" | openssl dgst -sha256 -r | cut -d' ' -f1)"
        if [ "$a" = "$b" ]; then same=$((same + 1)); else differ=$((differ + 1)); info "differs from JS: $path"; fi
    done
    [ "$differ" = 0 ] && pass "Rust and JS pages identical ($same pages)" || fail "Rust and JS pages differ ($differ of $((same + differ)))"
fi

grep -qiE 'panicked|Error:' "$WORK/rust.log" 2>/dev/null && fail "server log contains errors ($(grep -ciE 'panicked|Error:' "$WORK/rust.log"))"
echo
[ "$FAILED" = 0 ] && echo "RESULT: PASS" || echo "RESULT: FAIL"
exit "$FAILED"
