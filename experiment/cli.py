from __future__ import annotations

import argparse
from pathlib import Path

from constants import (
    DEFAULT_SWEEP_MODE,
    DEFAULT_CARGO_MANIFEST,
    DEFAULT_TXS_PER_SESSION,
    DEFAULT_LOG_ROOT,
    DEFAULT_MAX_SESSIONS,
    DEFAULT_MIN_SESSIONS,
    DEFAULT_MIN_TXS,
    DEFAULT_MIN_OPS_PER_TX,
    DEFAULT_NUM_SESSION,
    DEFAULT_OPS_PER_TX,
    DEFAULT_OVERLAP_PERCENTAGE,
    DEFAULT_OVERLAP_PERCENTAGE_STEP,
    DEFAULT_READ_PERCENTAGE,
    DEFAULT_MAX_OPS_PER_TX,
    DEFAULT_OUTPUT_DIR,
    DEFAULT_REPEATS,
    DEFAULT_READ_PERCENTAGE_STEP,
    DEFAULT_SESSION_STEP,
    DEFAULT_TIMEOUT,
    DEFAULT_TXS_STEP,
    DEFAULT_OPS_STEP,
    DEFAULT_VERIFIER_BINARY,
    DEFAULT_VERIFIER_WORKERS,
    DEFAULT_WORKLOAD_ENTRY,
    DEFAULT_MAX_TXS,
)


def build_parser(*, description: str | None = None) -> argparse.ArgumentParser:
    parser = argparse.ArgumentParser(description=description or __doc__)
    parser.add_argument(
        "--sweep-mode",
        choices=["txs", "sessions", "ops", "read-percentage", "overlap-percentage"],
        default=DEFAULT_SWEEP_MODE,
        help=(
            "Dimension to sweep: vary txs_per_session, num_session, ops_per_tx, read percentage, "
            "or overlap percentage while keeping the others fixed. (default: %(default)s)"
        ),
    )
    parser.add_argument(
        "--num-session",
        type=int,
        default=DEFAULT_NUM_SESSION,
        help="Number of concurrent sessions to generate (default: %(default)s)",
    )
    parser.add_argument(
        "--txs-per-session",
        type=int,
        default=DEFAULT_TXS_PER_SESSION,
        help=(
            "Fixed txs_per_session value to use when sweep-mode is not txs "
            "(default: %(default)s)"
        ),
    )
    parser.add_argument(
        "--ops-per-tx",
        type=int,
        default=DEFAULT_OPS_PER_TX,
        help="Override operations per transaction for workload generator (default: %(default)s)",
    )
    parser.add_argument(
        "--read-percentage",
        type=float,
        default=DEFAULT_READ_PERCENTAGE,
        help="Read percentage for workload generator, from 0 to 100 (default: %(default)s)",
    )
    parser.add_argument(
        "--overlap-percentage",
        type=float,
        default=DEFAULT_OVERLAP_PERCENTAGE,
        help="Overlap percentage for workload predicates, from 0 to 100 (default: %(default)s)",
    )
    parser.add_argument(
        "--min-txs-per-session",
        type=int,
        default=DEFAULT_MIN_TXS,
        help="Smallest txs_per_session value to evaluate (default: %(default)s)",
    )
    parser.add_argument(
        "--max-txs-per-session",
        type=int,
        default=DEFAULT_MAX_TXS,
        help="Largest txs_per_session value to evaluate (default: %(default)s)",
    )
    parser.add_argument(
        "--txs-step",
        type=int,
        default=DEFAULT_TXS_STEP,
        help="Increment between txs_per_session values (default: %(default)s)",
    )
    parser.add_argument(
        "--min-num-session",
        type=int,
        default=DEFAULT_MIN_SESSIONS,
        help="Smallest num_session value when sweep-mode=sessions (default: %(default)s)",
    )
    parser.add_argument(
        "--max-num-session",
        type=int,
        default=DEFAULT_MAX_SESSIONS,
        help="Largest num_session value when sweep-mode=sessions (default: %(default)s)",
    )
    parser.add_argument(
        "--num-session-step",
        type=int,
        default=DEFAULT_SESSION_STEP,
        help="Increment between num_session values when sweep-mode=sessions (default: %(default)s)",
    )
    parser.add_argument(
        "--min-ops-per-tx",
        type=int,
        default=DEFAULT_MIN_OPS_PER_TX,
        help="Smallest ops_per_tx value to evaluate when sweep-mode=ops (default: %(default)s)",
    )
    parser.add_argument(
        "--max-ops-per-tx",
        type=int,
        default=DEFAULT_MAX_OPS_PER_TX,
        help="Largest ops_per_tx value to evaluate when sweep-mode=ops (default: %(default)s)",
    )
    parser.add_argument(
        "--ops-step",
        type=int,
        default=DEFAULT_OPS_STEP,
        help="Increment between ops_per_tx values when sweep-mode=ops (default: %(default)s)",
    )
    parser.add_argument(
        "--read-percentage-step",
        type=int,
        default=DEFAULT_READ_PERCENTAGE_STEP,
        help="Step for sweep-mode=read-percentage; min and max are fixed at 0 and 100 (default: %(default)s)",
    )
    parser.add_argument(
        "--overlap-percentage-step",
        type=int,
        default=DEFAULT_OVERLAP_PERCENTAGE_STEP,
        help="Step for sweep-mode=overlap-percentage; min and max are fixed at 0 and 100 (default: %(default)s)",
    )
    parser.add_argument(
        "--verifier-timeout",
        type=int,
        default=DEFAULT_TIMEOUT,
        help="Timeout for each verifier run in seconds (default: %(default)s)",
    )
    parser.add_argument(
        "--output-dir",
        type=Path,
        default=DEFAULT_OUTPUT_DIR,
        help="Directory for plots and CSV output (default: %(default)s)",
    )
    parser.add_argument(
        "--log-root",
        type=Path,
        default=DEFAULT_LOG_ROOT,
        help="Base directory for generated workload logs (default: %(default)s)",
    )
    parser.add_argument(
        "--workload-entry",
        type=Path,
        default=DEFAULT_WORKLOAD_ENTRY,
        help="Path to workload generator entry point (default: %(default)s)",
    )
    parser.add_argument(
        "--cargo-manifest",
        type=Path,
        default=DEFAULT_CARGO_MANIFEST,
        help="Path to verifier_rs Cargo manifest (default: %(default)s)",
    )
    parser.add_argument(
        "--verifier-binary-name",
        default=DEFAULT_VERIFIER_BINARY,
        help="Verifier binary name inside Cargo target dir (default: %(default)s)",
    )
    parser.add_argument(
        "--use-extra-constraints",
        action="store_true",
        help="Run verifier with --use-extra --extra-type <EXTRA_TYPE>",
    )
    parser.add_argument(
        "--skip-build",
        action="store_true",
        help="Assume verifier binary already built and skip cargo build",
    )
    parser.add_argument(
        "--debug-build",
        action="store_true",
        help="Use debug profile instead of release when building verifier",
    )
    parser.add_argument(
        "--max-verifier-workers",
        type=int,
        default=DEFAULT_VERIFIER_WORKERS,
        help=(
            "Maximum number of concurrent verifier runs. "
            "Set to 1 for serial verification or leave default for modest parallelism."
        ),
    )
    parser.add_argument(
        "--only-full-mode",
        action="store_true",
        help=(
            "Run only with shared states and partial evaluation enabled. "
            "By default, all four verifier configurations are run."
        ),
    )
    parser.add_argument(
        "--repeats",
        type=int,
        default=DEFAULT_REPEATS,
        help="Number of times to repeat for a given configuration for averaging (default: %(default)s; minimum 1).",
    )
    return parser


def parse_args() -> argparse.Namespace:
    return build_parser().parse_args()
