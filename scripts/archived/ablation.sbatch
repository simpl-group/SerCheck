#!/bin/bash
#SBATCH --job-name=iso-verification-ablation
#SBATCH --account=def-yuepeng
#SBATCH --output=ablation_%j.out
#SBATCH --error=ablation_%j.err
#SBATCH --time=12:00:00
#SBATCH --cpus-per-task=128
#SBATCH --mem=2048G

set -euo pipefail

if [ -n "${SLURM_SUBMIT_DIR:-}" ] && [ -f "$SLURM_SUBMIT_DIR/scripts/ablation.sh" ]; then
  PROJECT_ROOT="$SLURM_SUBMIT_DIR"
else
  SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
  PROJECT_ROOT="$(cd "$SCRIPT_DIR/.." && pwd)"
fi

cd "$PROJECT_ROOT"
source scripts/env.sh

ENTRY=experiment/main.py

DEFAULT_NUM_SESSION=10
DEFAULT_TXS_PER_SESSION=50
DEFAULT_OPS_PER_TX=10

python "$ENTRY" --sweep-mode ops \
    --max-verifier-workers 128 \
    --log-root "logs/ablation/sweep_ops_${DEFAULT_NUM_SESSION}sessions_${DEFAULT_TXS_PER_SESSION}txs_$DB_TYPE" --output-dir "results/ablation/sweep_ops_${DEFAULT_NUM_SESSION}sessions_${DEFAULT_TXS_PER_SESSION}txs_$DB_TYPE/" \
    --num-session "$DEFAULT_NUM_SESSION" --txs-per-session "$DEFAULT_TXS_PER_SESSION" --min-ops-per-tx 1 --max-ops-per-tx 100 --ops-step 10

python "$ENTRY" --sweep-mode sessions \
    --max-verifier-workers 128 \
    --log-root "logs/ablation/sweep_sessions_${DEFAULT_TXS_PER_SESSION}txs_${DEFAULT_OPS_PER_TX}ops_$DB_TYPE" --output-dir "results/ablation/sweep_sessions_${DEFAULT_TXS_PER_SESSION}txs_${DEFAULT_OPS_PER_TX}ops_$DB_TYPE/" \
    --txs-per-session "$DEFAULT_TXS_PER_SESSION" --ops-per-tx "$DEFAULT_OPS_PER_TX" --min-num-session 1 --max-num-session 30 --num-session-step 3

python "$ENTRY" --sweep-mode txs \
    --max-verifier-workers 128 \
    --log-root "logs/ablation/sweep_txs_${DEFAULT_NUM_SESSION}sessions_${DEFAULT_OPS_PER_TX}ops_$DB_TYPE" --output-dir "results/ablation/sweep_txs_${DEFAULT_NUM_SESSION}sessions_${DEFAULT_OPS_PER_TX}ops_$DB_TYPE/" \
    --num-session "$DEFAULT_NUM_SESSION" --ops-per-tx "$DEFAULT_OPS_PER_TX" --min-txs-per-session 1 --max-txs-per-session 200 --txs-step 20
