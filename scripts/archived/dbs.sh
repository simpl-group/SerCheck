#!/usr/bin/env bash

set -euo pipefail

start_container() {
  local name="$1"
  shift

  if docker container inspect "$name" >/dev/null 2>&1; then
    if [ "$(docker inspect -f '{{.State.Running}}' "$name")" = "true" ]; then
      echo "$name is already running"
    else
      docker start "$name"
    fi
    return
  fi

  docker run -d --name "$name" "$@"
}

# YUGABYTE_IMAGE="${YUGABYTE_IMAGE:-yugabytedb/yugabyte:2.0.0.0-b16}"
# YUGABYTE_NAME="${YUGABYTE_NAME:-my-yugabyte}"
# YUGABYTE_YSQL_PORT="${YUGABYTE_YSQL_PORT:-5433}"
# YUGABYTE_DATABASE="${YUGABYTE_DATABASE:-tx_iso}"

# if [[ ! "$YUGABYTE_DATABASE" =~ ^[A-Za-z_][A-Za-z0-9_]*$ ]]; then
#   echo "Invalid YUGABYTE_DATABASE: $YUGABYTE_DATABASE" >&2
#   exit 1
# fi

# start_container "$YUGABYTE_NAME" \
#   -p "$YUGABYTE_YSQL_PORT":5433 \
#   "$YUGABYTE_IMAGE" \
#   bin/yugabyted start --background=false

# for attempt in $(seq 1 60); do
#   if docker exec "$YUGABYTE_NAME" bash -lc \
#     '/home/yugabyte/bin/ysqlsh -h "$(hostname)" -U yugabyte -d yugabyte -Atc "SELECT 1"' \
#     >/dev/null 2>&1; then
#     break
#   fi
#   if [ "$attempt" -eq 60 ]; then
#     echo "YugabyteDB did not become ready in time" >&2
#     exit 1
#   fi
#   sleep 1
# done

# if ! docker exec "$YUGABYTE_NAME" bash -lc \
#   "/home/yugabyte/bin/ysqlsh -h \"\$(hostname)\" -U yugabyte -d yugabyte -Atc \
#     \"SELECT 1 FROM pg_database WHERE datname = '$YUGABYTE_DATABASE'\"" |
#   grep -qx 1; then
#   docker exec "$YUGABYTE_NAME" bash -lc \
#     "/home/yugabyte/bin/ysqlsh -h \"\$(hostname)\" -U yugabyte -d yugabyte \
#       -c \"CREATE DATABASE \\\"$YUGABYTE_DATABASE\\\"\""
# fi

COCKROACH_IMAGE="${COCKROACH_IMAGE:-cockroachdb/cockroach:v22.1.0}"
COCKROACH_NAME="${COCKROACH_NAME:-my-cockroach}"
COCKROACH_SQL_PORT="${COCKROACH_SQL_PORT:-26257}"

start_container "$COCKROACH_NAME" \
  -p "$COCKROACH_SQL_PORT":26257 \
  -e COCKROACH_DATABASE=tx_iso \
  "$COCKROACH_IMAGE" \
  start-single-node --insecure

