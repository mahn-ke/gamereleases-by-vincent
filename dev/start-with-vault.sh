#!/usr/bin/env bash
# Starts the local instance (dev/start.sh) with real IGDB data, taking the Twitch client ID
# and secret from Vaultwarden (secrets.by.vincent.mahn.ke) via the Bitwarden CLI.
# Logs in through the browser (SSO) if needed, falls back to a password login if the server
# has no SSO, and asks for the master password to unlock. The credentials are only passed
# to the app as environment variables: never printed, never written to disk.
set -euo pipefail

SERVER="${BW_SERVER:-https://secrets.by.vincent.mahn.ke}"
ITEM_PATH="${VAULT_ITEM:-Services/Webservice/GitHub Builds/mahn-ke/gamereleases-by-vincent}"
DIR="$(cd "$(dirname "$0")" && pwd)"

for tool in bw jq; do
    command -v "$tool" >/dev/null || { echo "$tool is missing (brew install ${tool/bw/bitwarden-cli})" >&2; exit 1; }
done

status="$(bw status | jq -r .status)"
if [ "$status" = unauthenticated ]; then
    bw config server "$SERVER" >/dev/null
    echo "Logging in to $SERVER: a browser window opens for SSO."
    bw login --sso || { echo "SSO login failed or is not enabled; logging in with email and password instead."; bw login; }
elif [ "$(bw config server)" != "$SERVER" ]; then
    echo "The Bitwarden CLI is logged in to $(bw config server), not $SERVER. Run 'bw logout' first, or set BW_SERVER." >&2
    exit 1
fi

if [ -z "${BW_SESSION:-}" ] || [ "$(bw status | jq -r .status)" != unlocked ]; then
    echo "Unlock your vault:"
    BW_SESSION="$(bw unlock --raw)"
    export BW_SESSION
fi
bw sync >/dev/null

# The item can sit in a folder or a collection; "A/B/C/item" may be folder "A/B/C" + item "item",
# folder "A/B" + item "C/item", and so on. Try each split, then fall back to a search by item name.
find_item() {
    local folders collections head rest id items
    folders="$(bw list folders)"
    collections="$(bw list collections 2>/dev/null || echo '[]')"
    head="$ITEM_PATH"
    while [[ "$head" == */* ]]; do
        rest="${ITEM_PATH#"${head%/*}"/}"
        head="${head%/*}"
        id="$(jq -r --arg n "$head" '.[] | select(.name == $n) | .id' <<<"$folders" | head -1)"
        if [ -n "$id" ]; then
            items="$(bw list items --folderid "$id" | jq --arg n "$rest" '[.[] | select(.name == $n)]')"
            [ "$(jq length <<<"$items")" = 1 ] && { jq '.[0]' <<<"$items"; return; }
        fi
        id="$(jq -r --arg n "$head" '.[] | select(.name == $n) | .id' <<<"$collections" | head -1)"
        if [ -n "$id" ]; then
            items="$(bw list items --collectionid "$id" | jq --arg n "$rest" '[.[] | select(.name == $n)]')"
            [ "$(jq length <<<"$items")" = 1 ] && { jq '.[0]' <<<"$items"; return; }
        fi
    done
    items="$(bw list items --search "${ITEM_PATH##*/}" | jq --arg n "${ITEM_PATH##*/}" '[.[] | select(.name == $n)]')"
    [ "$(jq length <<<"$items")" = 1 ] && { jq '.[0]' <<<"$items"; return; }
    return 1
}

# Layout 1: the path is a folder (or collection) holding one item per variable, named TWITCH_CLIENT_ID and
# TWITCH_CLIENT_SECRET, with the value as the password (or notes, or the first custom field)
items_in_container() {
    local id
    id="$(bw list folders | jq -r --arg n "$ITEM_PATH" '.[] | select(.name == $n) | .id' | head -1)"
    if [ -n "$id" ]; then bw list items --folderid "$id"; return; fi
    id="$(bw list collections 2>/dev/null | jq -r --arg n "$ITEM_PATH" '.[] | select(.name == $n) | .id' | head -1)"
    if [ -n "$id" ]; then bw list items --collectionid "$id"; return; fi
    echo '[]'
}
value_of() { jq -r --arg n "$1" '[.[] | select(.name == $n)][0] | (.login.password // .notes // (.fields // [])[0].value // empty)' <<<"$container_items"; }
container_items="$(items_in_container)"
TWITCH_CLIENT_ID="$(value_of TWITCH_CLIENT_ID)"
TWITCH_CLIENT_SECRET="$(value_of TWITCH_CLIENT_SECRET)"
unset container_items
if [ -n "$TWITCH_CLIENT_ID" ] && [ -n "$TWITCH_CLIENT_SECRET" ]; then
    echo "Using the items TWITCH_CLIENT_ID and TWITCH_CLIENT_SECRET from the vault folder."
    export TWITCH_CLIENT_ID TWITCH_CLIENT_SECRET
    exec "$DIR/start.sh"
fi

# Layout 2: one item holding both values (custom fields or username/password)
item="$(find_item)" || { echo "Found neither TWITCH_CLIENT_ID and TWITCH_CLIENT_SECRET items in the folder '$ITEM_PATH' nor a single item at that path (set VAULT_ITEM)." >&2; exit 1; }

# Custom fields named like "client id" / "client secret" (e.g. TWITCH_CLIENT_ID) win; otherwise the login's username/password
field() { jq -r --arg re "$1" '[.fields[]? | select(.name | test($re; "i")) | .value][0] // empty' <<<"$item"; }
TWITCH_CLIENT_ID="$(field 'client.?id')"
TWITCH_CLIENT_SECRET="$(field 'client.?secret')"
source="custom fields"
if [ -z "$TWITCH_CLIENT_ID" ] || [ -z "$TWITCH_CLIENT_SECRET" ]; then
    TWITCH_CLIENT_ID="$(jq -r '.login.username // empty' <<<"$item")"
    TWITCH_CLIENT_SECRET="$(jq -r '.login.password // empty' <<<"$item")"
    source="login username/password"
fi
if [ -z "$TWITCH_CLIENT_ID" ] || [ -z "$TWITCH_CLIENT_SECRET" ]; then
    echo "The vault item has neither client id/secret fields nor a username/password. Field names: $(jq -r '[.fields[]?.name] | join(", ")' <<<"$item")" >&2
    exit 1
fi
unset item
echo "Using the Twitch client ID and secret from the vault item's $source."
export TWITCH_CLIENT_ID TWITCH_CLIENT_SECRET
exec "$DIR/start.sh"
