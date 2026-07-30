from pathlib import Path

DEFAULT_SWEEP_MODE = "sessions"
# Values for sweeping txs_per_session
DEFAULT_MIN_TXS = 1
DEFAULT_MAX_TXS = 10
DEFAULT_TXS_STEP = 1
# Values for sweeping ops_per_tx
DEFAULT_MIN_OPS_PER_TX = 1
DEFAULT_MAX_OPS_PER_TX = 10
DEFAULT_OPS_STEP = 1
# Values for sweeping num_session
DEFAULT_MIN_SESSIONS = 1
DEFAULT_MAX_SESSIONS = 20
DEFAULT_SESSION_STEP = 1
# Fixed workload parameters
DEFAULT_NUM_SESSION = 3
DEFAULT_TXS_PER_SESSION = 2
DEFAULT_OPS_PER_TX = 2
DEFAULT_READ_PERCENTAGE = 50
DEFAULT_OVERLAP_PERCENTAGE = 100
# Common defaults
DEFAULT_TIMEOUT = 600
DEFAULT_OUTPUT_DIR = Path("results/figures")
DEFAULT_LOG_ROOT = Path("logs/log")
DEFAULT_BASELINE_CAV25_OUTPUT_DIR = Path("results/baseline_cav25")
DEFAULT_BASELINE_CAV25_LOG_ROOT = Path("logs/baseline_cav25")
DEFAULT_WORKLOAD_ENTRY = Path("workload/main.py")
DEFAULT_CARGO_MANIFEST = Path("verifier_rs/Cargo.toml")
DEFAULT_VERIFIER_BINARY = "verifier_rs"
DEFAULT_CAV25_JAR = Path(
    "baselines/CheckConsistencyCAV25/benchbase-postgres/benchbase.jar"
)
DEFAULT_VERIFIER_WORKERS = 32
DEFAULT_REPEATS = 10
# Values for sweeping read percentage
DEFAULT_READ_PERCENTAGE_STEP = 10
# Values for sweeping overlap percentage
DEFAULT_OVERLAP_PERCENTAGE_STEP = 10
