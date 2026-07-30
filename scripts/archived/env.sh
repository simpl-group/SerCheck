#!/bin/bash

if [[ "${BASH_SOURCE[0]}" == "$0" ]]; then
  echo "scripts/env.sh must be sourced, not executed" >&2
  exit 1
fi

set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
PROJECT_ROOT="$(cd "$SCRIPT_DIR/.." && pwd)"
cd "$PROJECT_ROOT"

load_cluster_module() {
  if command -v module >/dev/null 2>&1; then
    module load "$1"
  else
    echo "module command not available; skipping module load $1" >&2
  fi
}

load_cluster_module rust/1.91.0
load_cluster_module clang/18.1.8

DB_TYPE="${DB_TYPE:-mysql}"
echo "db: $DB_TYPE" > config/workload.yaml

ablation_cleanup() {
  if [ -n "${PG_PID:-}" ] && kill -0 "$PG_PID" >/dev/null 2>&1; then
    kill "$PG_PID" >/dev/null 2>&1 || true
    wait "$PG_PID" >/dev/null 2>&1 || true
  fi
  if [ -n "${MYSQL_PID:-}" ] && kill -0 "$MYSQL_PID" >/dev/null 2>&1; then
    kill "$MYSQL_PID" >/dev/null 2>&1 || true
    wait "$MYSQL_PID" >/dev/null 2>&1 || true
  fi
}
trap ablation_cleanup EXIT

# Python deps
if [ ! -d ".venv" ]; then
  python -m venv .venv
  source .venv/bin/activate
  pip install -r requirements.txt
else
  source .venv/bin/activate
fi

if [[ "$DB_TYPE" == "postgres" || "$DB_TYPE" == "postgresql" || "$DB_TYPE" == "pg" ]]; then
  # --- user-configurable ---
  PG_IMAGE="${PG_IMAGE:-/home/qikang/project/postgres.sif}"
  PGDATA_HOST="${PGDATA_HOST:-$HOME/scratch/pgdata}"
  PGSOCK_HOST="${PGSOCK_HOST:-$HOME/scratch/pgsock}"
  PG_PORT="${PG_PORT:-5432}"
  export DB_HOST="$PGSOCK_HOST"

  load_cluster_module apptainer/1.4.5
  export APPTAINER_CGROUPS=0

  mkdir -p "$PGDATA_HOST"
  mkdir -p "$PGSOCK_HOST"

  # Initialize PGDATA if empty (since we're not using the image entrypoint)
  if [ ! -f "$PGDATA_HOST/PG_VERSION" ]; then
    PGPW_FILE=$(mktemp)
    chmod 600 "$PGPW_FILE"
    printf "%s" "password" > "$PGPW_FILE"
    apptainer exec \
      --bind "$PGDATA_HOST":/var/lib/postgresql/data \
      "$PG_IMAGE" \
      initdb -D /var/lib/postgresql/data -U postgres --pwfile="$PGPW_FILE"
    rm -f "$PGPW_FILE"
  fi

  apptainer exec \
    --env POSTGRES_USER=postgres \
    --env POSTGRES_PASSWORD=password \
    --env POSTGRES_DB=tx_iso \
    --bind "$PGDATA_HOST":/var/lib/postgresql/data \
    --bind "$PGSOCK_HOST":/tmp/pgsock \
    "$PG_IMAGE" \
    postgres -D /var/lib/postgresql/data -c unix_socket_directories=/tmp/pgsock -c listen_addresses='' &
  PG_PID=$!

  # Wait for postgres to accept connections
  for i in $(seq 1 60); do
    if apptainer exec \
      --bind "$PGSOCK_HOST":/tmp/pgsock \
      "$PG_IMAGE" \
      pg_isready -h /tmp/pgsock -p "$PG_PORT" -U postgres >/dev/null 2>&1; then
      break
    fi
    sleep 1
    if [ "$i" -eq 60 ]; then
      echo "Postgres did not become ready in time" >&2
      exit 1
    fi
  done

  # Ensure target database exists
  apptainer exec \
    --bind "$PGSOCK_HOST":/tmp/pgsock \
    "$PG_IMAGE" \
    psql -h /tmp/pgsock -U postgres -d postgres -c "CREATE DATABASE tx_iso;" >/dev/null 2>&1 || true
elif [[ "$DB_TYPE" == "mysql" || "$DB_TYPE" == "mariadb" ]]; then
  # --- user-configurable ---
  MYSQL_IMAGE="${MYSQL_IMAGE:-/home/qikang/project/mysql.sif}"
  MYSQLDATA_HOST="${MYSQLDATA_HOST:-$HOME/scratch/mysqldata}"
  MYSQLSOCK_HOST="${MYSQLSOCK_HOST:-$HOME/scratch/mysqlsock}"
  MYSQLD_BIN="${MYSQLD_BIN:-mysqld}"
  export MYSQL_HOST="${MYSQL_HOST:-127.0.0.1}"
  export MYSQL_USER="${MYSQL_USER:-root}"
  export MYSQL_PASSWORD="${MYSQL_PASSWORD:-password}"
  export MYSQL_DATABASE="${MYSQL_DATABASE:-tx_iso}"
  export MYSQL_PORT="${MYSQL_PORT:-3306}"

  load_cluster_module apptainer/1.4.5
  export APPTAINER_CGROUPS=0

  mkdir -p "$MYSQLDATA_HOST"
  mkdir -p "$MYSQLSOCK_HOST"

  MYSQL_NEEDS_INIT=0
  if [ ! -d "$MYSQLDATA_HOST/mysql" ]; then
    MYSQL_NEEDS_INIT=1
    if ! apptainer exec \
      --bind "$MYSQLDATA_HOST":/var/lib/mysql \
      "$MYSQL_IMAGE" \
      "$MYSQLD_BIN" --initialize-insecure --datadir=/var/lib/mysql; then
      apptainer exec \
        --bind "$MYSQLDATA_HOST":/var/lib/mysql \
        "$MYSQL_IMAGE" \
        mariadb-install-db --datadir=/var/lib/mysql --auth-root-authentication-method=normal
    fi
  fi

  apptainer exec \
    --bind "$MYSQLDATA_HOST":/var/lib/mysql \
    --bind "$MYSQLSOCK_HOST":/tmp/mysqlsock \
    "$MYSQL_IMAGE" \
    "$MYSQLD_BIN" \
      --datadir=/var/lib/mysql \
      --socket=/tmp/mysqlsock/mysqld.sock \
      --pid-file=/tmp/mysqlsock/mysqld.pid \
      --port="$MYSQL_PORT" \
      --bind-address="$MYSQL_HOST" \
      --mysqlx=0 \
      --skip-networking=0 &
  MYSQL_PID=$!

  # Wait for mysql to accept local socket connections.
  for i in $(seq 1 60); do
    if apptainer exec \
      --bind "$MYSQLSOCK_HOST":/tmp/mysqlsock \
      "$MYSQL_IMAGE" \
      env -u MYSQL_HOST mysqladmin --host=localhost --socket=/tmp/mysqlsock/mysqld.sock -u root --password="$MYSQL_PASSWORD" ping >/dev/null 2>&1; then
      break
    fi
    if apptainer exec \
      --bind "$MYSQLSOCK_HOST":/tmp/mysqlsock \
      "$MYSQL_IMAGE" \
      env -u MYSQL_HOST mysqladmin --host=localhost --socket=/tmp/mysqlsock/mysqld.sock -u root ping >/dev/null 2>&1; then
      break
    fi
    sleep 1
    if [ "$i" -eq 60 ]; then
      echo "MySQL did not become ready in time" >&2
      exit 1
    fi
  done

  if [ "$MYSQL_NEEDS_INIT" -eq 1 ] || ! apptainer exec \
    --bind "$MYSQLSOCK_HOST":/tmp/mysqlsock \
    "$MYSQL_IMAGE" \
    env -u MYSQL_HOST mysql --host=localhost --socket=/tmp/mysqlsock/mysqld.sock -u root --password="$MYSQL_PASSWORD" \
    -e "SELECT 1;" >/dev/null 2>&1; then
    apptainer exec \
      --bind "$MYSQLSOCK_HOST":/tmp/mysqlsock \
      "$MYSQL_IMAGE" \
      env -u MYSQL_HOST mysql --host=localhost --socket=/tmp/mysqlsock/mysqld.sock -u root <<SQL
ALTER USER 'root'@'localhost' IDENTIFIED BY '${MYSQL_PASSWORD}';
CREATE USER IF NOT EXISTS 'root'@'127.0.0.1' IDENTIFIED BY '${MYSQL_PASSWORD}';
ALTER USER 'root'@'127.0.0.1' IDENTIFIED BY '${MYSQL_PASSWORD}';
CREATE USER IF NOT EXISTS 'root'@'%' IDENTIFIED BY '${MYSQL_PASSWORD}';
ALTER USER 'root'@'%' IDENTIFIED BY '${MYSQL_PASSWORD}';
GRANT ALL PRIVILEGES ON *.* TO 'root'@'127.0.0.1' WITH GRANT OPTION;
GRANT ALL PRIVILEGES ON *.* TO 'root'@'%' WITH GRANT OPTION;
CREATE DATABASE IF NOT EXISTS \`${MYSQL_DATABASE}\`;
FLUSH PRIVILEGES;
SQL
  else
    apptainer exec \
      --bind "$MYSQLSOCK_HOST":/tmp/mysqlsock \
      "$MYSQL_IMAGE" \
      env -u MYSQL_HOST mysql --host=localhost --socket=/tmp/mysqlsock/mysqld.sock -u root --password="$MYSQL_PASSWORD" \
      <<SQL
CREATE USER IF NOT EXISTS 'root'@'127.0.0.1' IDENTIFIED BY '${MYSQL_PASSWORD}';
ALTER USER 'root'@'127.0.0.1' IDENTIFIED BY '${MYSQL_PASSWORD}';
CREATE USER IF NOT EXISTS 'root'@'%' IDENTIFIED BY '${MYSQL_PASSWORD}';
ALTER USER 'root'@'%' IDENTIFIED BY '${MYSQL_PASSWORD}';
GRANT ALL PRIVILEGES ON *.* TO 'root'@'127.0.0.1' WITH GRANT OPTION;
GRANT ALL PRIVILEGES ON *.* TO 'root'@'%' WITH GRANT OPTION;
CREATE DATABASE IF NOT EXISTS \`${MYSQL_DATABASE}\`;
FLUSH PRIVILEGES;
SQL
  fi
else
  echo "Unsupported DB_TYPE: $DB_TYPE" >&2
  exit 1
fi
