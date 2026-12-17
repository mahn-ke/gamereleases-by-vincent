#!/bin/sh
# Starts as root only to hand the data volume to the unprivileged `app` user (volumes written by
# the former Node image belong to root), then runs the server as `app`.
set -e
data="${DATA_DIR:-/app/data}"
if [ "$(id -u)" = "0" ]; then
    mkdir -p "$data"
    chown -R app:app "$data"
    exec su-exec app "$@"
fi
exec "$@"
