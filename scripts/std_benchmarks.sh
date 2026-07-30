#!/bin/bash

ENTRY=experiment/std_benchmarks.py

DEFAULT_TXN_NUM=100
DEFAULT_THREAD_NUM=5
DEFAULT_NUM_KEYS=10
DEFAULT_OP_PER_CHENGTXN=10
DEFAULT_REPEATS=10

DB_TYPE=postgres
echo "db: $DB_TYPE" > config/workload.yaml

SUFFIX=""

python $ENTRY \
    --log-root logs/std_benchmarks/${DEFAULT_THREAD_NUM}threads_${DEFAULT_TXN_NUM}txns_${DEFAULT_NUM_KEYS}keys_${DB_TYPE}/${SUFFIX} \
    --output-dir results/std_benchmarks/${DEFAULT_THREAD_NUM}threads_${DEFAULT_TXN_NUM}txns_${DEFAULT_NUM_KEYS}keys_${DB_TYPE}/${SUFFIX} \
    --txn-num $DEFAULT_TXN_NUM \
    --thread-num $DEFAULT_THREAD_NUM \
    --num-keys $DEFAULT_NUM_KEYS \
    --op-per-chengtxn $DEFAULT_OP_PER_CHENGTXN \
    --repeats $DEFAULT_REPEATS

