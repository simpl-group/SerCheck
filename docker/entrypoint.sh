#!/usr/bin/env bash

set -Eeuo pipefail

usage() {
    cat <<'EOF'
Usage: docker run [docker options] iso-checker EXPERIMENT

Experiments:
  ablation
  baseline-cav25
  reproduce
  scalability
  std_benchmarks
  all                 Run all five experiments in the order shown above.

Any other arguments are executed as a command after PostgreSQL is ready.

Examples:
  docker run --rm iso-checker:postgres18 reproduce
  docker run --rm -v "$PWD/logs:/workspace/iso-checker/logs" \
    -v "$PWD/results:/workspace/iso-checker/results" iso-checker:postgres18 scalability
  docker run --rm -it iso-checker:postgres18 bash
EOF
}

resolve_command() {
    case "${1:-help}" in
        help|-h|--help)
            usage
            exit 0
            ;;
        ablation)
            command=(bash scripts/ablation.sh)
            ;;
        baseline-cav25|baseline_cav25)
            command=(bash scripts/baseline-cav25.sh)
            ;;
        reproduce)
            command=(bash scripts/reproduce.sh)
            ;;
        scalability|scalaiblity)
            command=(bash scripts/scalability.sh)
            ;;
        std-benchmarks|std_benchmarks)
            command=(bash scripts/std_benchmarks.sh)
            ;;
        all)
            command=(
                bash -c
                'for script in scripts/ablation.sh scripts/baseline-cav25.sh scripts/reproduce.sh scripts/scalability.sh scripts/std_benchmarks.sh; do
                    echo "[container] Running ${script}"
                    bash "${script}" || exit $?
                done'
            )
            ;;
        *)
            command=("$@")
            ;;
    esac
}

postgres_pid=""
experiment_pid=""

cleanup() {
    local status=$?
    trap - EXIT INT TERM

    if [[ -n "${experiment_pid}" ]] && kill -0 "${experiment_pid}" 2>/dev/null; then
        kill -TERM -- "-${experiment_pid}" 2>/dev/null || true
        wait "${experiment_pid}" 2>/dev/null || true
    fi
    if [[ -n "${postgres_pid}" ]] && kill -0 "${postgres_pid}" 2>/dev/null; then
        kill -TERM "${postgres_pid}" 2>/dev/null || true
        wait "${postgres_pid}" 2>/dev/null || true
    fi
    exit "${status}"
}

trap cleanup EXIT
trap 'exit 130' INT
trap 'exit 143' TERM

resolve_command "$@"

export POSTGRES_USER="${POSTGRES_USER:-postgres}"
export POSTGRES_PASSWORD="${POSTGRES_PASSWORD:-password}"
export POSTGRES_DB="${POSTGRES_DB:-tx_iso}"
export DB_HOST="${DB_HOST:-127.0.0.1}"
export DB_USER="${DB_USER:-${POSTGRES_USER}}"
export DB_PASSWORD="${DB_PASSWORD:-${POSTGRES_PASSWORD}}"
export DB_NAME="${DB_NAME:-${POSTGRES_DB}}"
export DB_PORT="${DB_PORT:-5432}"

echo "[container] Starting PostgreSQL 18"
docker-entrypoint.sh postgres \
    -c "max_connections=${POSTGRES_MAX_CONNECTIONS:-500}" \
    -p "${DB_PORT}" &
postgres_pid=$!

waited=0
startup_timeout="${POSTGRES_STARTUP_TIMEOUT:-120}"
until pg_isready --quiet --host "${DB_HOST}" --port "${DB_PORT}" \
    --username "${POSTGRES_USER}" --dbname "${POSTGRES_DB}"
do
    if ! kill -0 "${postgres_pid}" 2>/dev/null; then
        wait "${postgres_pid}"
        echo "[container] PostgreSQL exited before becoming ready" >&2
        exit 1
    fi
    if (( waited >= startup_timeout )); then
        echo "[container] PostgreSQL was not ready after ${startup_timeout}s" >&2
        exit 1
    fi
    sleep 1
    waited=$((waited + 1))
done

echo "[container] PostgreSQL is ready; running: ${command[*]}"
setsid "${command[@]}" &
experiment_pid=$!

set +e
wait "${experiment_pid}"
status=$?
set -e
experiment_pid=""
exit "${status}"
