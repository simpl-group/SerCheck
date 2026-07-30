#!/bin/bash

ENTRY=experiment/main.py

DEFAULT_NUM_SESSION=10
DEFAULT_TXS_PER_SESSION=10
DEFAULT_OPS_PER_TX=20
DEFAULT_READ_PERCENTAGE=95
DEFAULT_OVERLAP_PERCENTAGE=90
DEFAULT_VERIFIER_TIMEOUT=86400

DB_TYPE=postgres
echo "db: $DB_TYPE" > config/workload.yaml

SUFFIX=""

python $ENTRY --sweep-mode txs \
    --log-root logs/scalability/sweep_txs_${DEFAULT_TXS_PER_SESSION}txs_${DEFAULT_OPS_PER_TX}ops_${DEFAULT_READ_PERCENTAGE}readpct_${DEFAULT_OVERLAP_PERCENTAGE}overlap_$DB_TYPE/${SUFFIX} \
    --output-dir results/scalability/sweep_txs_${DEFAULT_TXS_PER_SESSION}txs_${DEFAULT_OPS_PER_TX}ops_${DEFAULT_READ_PERCENTAGE}readpct_${DEFAULT_OVERLAP_PERCENTAGE}overlap_$DB_TYPE/${SUFFIX} \
    --num-session $DEFAULT_NUM_SESSION --ops-per-tx $DEFAULT_OPS_PER_TX --read-percentage $DEFAULT_READ_PERCENTAGE --overlap-percentage $DEFAULT_OVERLAP_PERCENTAGE \
    --min-txs-per-session 1 --max-txs-per-session 50 --txs-step 10 \
    --only-full-mode \
    --verifier-timeout $DEFAULT_VERIFIER_TIMEOUT --max-verifier-workers 1 --repeats 1
