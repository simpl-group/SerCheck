#!/bin/bash

set -euo pipefail

iterations=100000
log_dir="workload/logs/log"
result_file="${log_dir}/verifier_result_extra0_ss1_pe1_nfs0.txt"
DB_TYPE=postgres
echo "db: $DB_TYPE" > config/workload.yaml
echo "generator: advanced" >> config/workload.yaml

cd verifier_rs && cargo build --release && cd ..

for i in $(seq 1 "${iterations}"); do
    echo "=== Iteration ${i}/${iterations} ==="
    python workload/main.py --num-session 5 --txs-per-session 10 --ops-per-tx 10 --read-percentage 50 --overlap-percentage 50 --table-suffix _bug_finding
    echo "Start verifying the workload..."
    ./verifier_rs/target/release/verifier_rs -l "${log_dir}" -p -s
    if [[ -f "${result_file}" ]] && [[ "$(cat "${result_file}")" == "unsat" ]]; then
        cp -r "${log_dir}" "reproduce/new_bugs/${i}"
        echo "Unsat found at iteration ${i}. Stopping."
        exit 0
    fi
done

echo "No unsat found in ${iterations} iterations."
