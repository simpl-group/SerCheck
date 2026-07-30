#!/bin/bash

ENTRY=experiment/baseline_cav25.py

DEFAULT_NUM_SESSION=3
DEFAULT_TXS_PER_SESSION=10
DEFAULT_OPS_PER_TX=10
DEFAULT_READ_PERCENTAGE=50
DEFAULT_OVERLAP_PERCENTAGE=50

DB_TYPE=postgres
echo "db: $DB_TYPE" > config/workload.yaml

SUFFIX=""

python $ENTRY --sweep-mode ops \
    --log-root logs/baseline_cav25/sweep_ops_${DEFAULT_NUM_SESSION}sessions_${DEFAULT_TXS_PER_SESSION}txs_${DEFAULT_READ_PERCENTAGE}readpct_${DEFAULT_OVERLAP_PERCENTAGE}overlap_$DB_TYPE/${SUFFIX} \
    --output-dir results/baseline_cav25/sweep_ops_${DEFAULT_NUM_SESSION}sessions_${DEFAULT_TXS_PER_SESSION}txs_${DEFAULT_READ_PERCENTAGE}readpct_${DEFAULT_OVERLAP_PERCENTAGE}overlap_$DB_TYPE/${SUFFIX} \
    --num-session $DEFAULT_NUM_SESSION --txs-per-session $DEFAULT_TXS_PER_SESSION --read-percentage $DEFAULT_READ_PERCENTAGE --overlap-percentage $DEFAULT_OVERLAP_PERCENTAGE \
    --min-ops-per-tx 1 --max-ops-per-tx 100 --ops-step 20

python $ENTRY --sweep-mode sessions \
    --log-root logs/baseline_cav25/sweep_sessions_${DEFAULT_TXS_PER_SESSION}txs_${DEFAULT_OPS_PER_TX}ops_${DEFAULT_READ_PERCENTAGE}readpct_${DEFAULT_OVERLAP_PERCENTAGE}overlap_$DB_TYPE/${SUFFIX} \
    --output-dir results/baseline_cav25/sweep_sessions_${DEFAULT_TXS_PER_SESSION}txs_${DEFAULT_OPS_PER_TX}ops_${DEFAULT_READ_PERCENTAGE}readpct_${DEFAULT_OVERLAP_PERCENTAGE}overlap_$DB_TYPE/${SUFFIX} \
    --txs-per-session $DEFAULT_TXS_PER_SESSION --ops-per-tx $DEFAULT_OPS_PER_TX --read-percentage $DEFAULT_READ_PERCENTAGE --overlap-percentage $DEFAULT_OVERLAP_PERCENTAGE \
    --min-num-session 1 --max-num-session 20 --num-session-step 4

python $ENTRY --sweep-mode txs \
    --log-root logs/baseline_cav25/sweep_txs_${DEFAULT_NUM_SESSION}sessions_${DEFAULT_OPS_PER_TX}ops_${DEFAULT_READ_PERCENTAGE}readpct_${DEFAULT_OVERLAP_PERCENTAGE}overlap_$DB_TYPE/${SUFFIX} \
    --output-dir results/baseline_cav25/sweep_txs_${DEFAULT_NUM_SESSION}sessions_${DEFAULT_OPS_PER_TX}ops_${DEFAULT_READ_PERCENTAGE}readpct_${DEFAULT_OVERLAP_PERCENTAGE}overlap_$DB_TYPE/${SUFFIX} \
    --num-session $DEFAULT_NUM_SESSION --ops-per-tx $DEFAULT_OPS_PER_TX --read-percentage $DEFAULT_READ_PERCENTAGE --overlap-percentage $DEFAULT_OVERLAP_PERCENTAGE \
    --min-txs-per-session 1 --max-txs-per-session 100 --txs-step 20

python $ENTRY --sweep-mode read-percentage \
    --log-root logs/baseline_cav25/sweep_read_percentage_${DEFAULT_NUM_SESSION}sessions_${DEFAULT_TXS_PER_SESSION}txs_${DEFAULT_OPS_PER_TX}ops_${DEFAULT_OVERLAP_PERCENTAGE}overlap_$DB_TYPE/${SUFFIX} \
    --output-dir results/baseline_cav25/sweep_read_percentage_${DEFAULT_NUM_SESSION}sessions_${DEFAULT_TXS_PER_SESSION}txs_${DEFAULT_OPS_PER_TX}ops_${DEFAULT_OVERLAP_PERCENTAGE}overlap_$DB_TYPE/${SUFFIX} \
    --num-session $DEFAULT_NUM_SESSION --txs-per-session $DEFAULT_TXS_PER_SESSION --ops-per-tx $DEFAULT_OPS_PER_TX --overlap-percentage $DEFAULT_OVERLAP_PERCENTAGE \
    --read-percentage-step 20

python $ENTRY --sweep-mode overlap-percentage \
    --log-root logs/baseline_cav25/sweep_overlap_percentage_${DEFAULT_NUM_SESSION}sessions_${DEFAULT_TXS_PER_SESSION}txs_${DEFAULT_OPS_PER_TX}ops_${DEFAULT_READ_PERCENTAGE}readpct_$DB_TYPE/${SUFFIX} \
    --output-dir results/baseline_cav25/sweep_overlap_percentage_${DEFAULT_NUM_SESSION}sessions_${DEFAULT_TXS_PER_SESSION}txs_${DEFAULT_OPS_PER_TX}ops_${DEFAULT_READ_PERCENTAGE}readpct_$DB_TYPE/${SUFFIX} \
    --num-session $DEFAULT_NUM_SESSION --txs-per-session $DEFAULT_TXS_PER_SESSION --ops-per-tx $DEFAULT_OPS_PER_TX --read-percentage $DEFAULT_READ_PERCENTAGE \
    --overlap-percentage-step 20
