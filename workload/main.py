import argparse
import os
import sys

try:
    from config.workload_config import load_workload_config
except ModuleNotFoundError:
    sys.path.append(os.path.join(os.path.dirname(__file__), ".."))
    from config.workload_config import load_workload_config


def _load_generator_module():
    config = load_workload_config()
    db = str(config.get("db", "postgres")).strip().lower()
    generator = str(config.get("generator") or "simple").strip().lower()
    if generator not in {"simple", "advanced"}:
        raise ValueError(f"Unsupported generator '{generator}' in config/workload.yaml")

    if db in {"postgres", "postgresql", "pg"}:
        module_name = (
            "workload.advanced.generator_pg_advanced"
            if generator == "advanced"
            else "workload.generator_pg"
        )
    elif db in {"mysql", "mariadb"}:
        module_name = (
            "workload.advanced.generator_mysql_advanced"
            if generator == "advanced"
            else "workload.generator_mysql"
        )
    else:
        raise ValueError(f"Unsupported db '{db}' in config/workload.yaml")

    try:
        module = __import__(module_name, fromlist=["WorkloadGenerator"])
    except ModuleNotFoundError:
        sys.path.append(os.path.dirname(__file__))
        fallback_module_name = module_name.removeprefix("workload.")
        module = __import__(fallback_module_name, fromlist=["WorkloadGenerator"])
    print(f"[workload] DB type: {db}")
    print(f"[workload] Generator: {generator}")
    return module


_GEN = _load_generator_module()
DEFAULT_LOG_DIR = _GEN.DEFAULT_LOG_DIR
DEFAULT_NUM_SESSION = _GEN.DEFAULT_NUM_SESSION
DEFAULT_OPS_PER_TX = _GEN.DEFAULT_OPS_PER_TX
DEFAULT_READ_PERCENTAGE = _GEN.DEFAULT_READ_PERCENTAGE
DEFAULT_OVERLAP_PERCENTAGE = _GEN.DEFAULT_OVERLAP_PERCENTAGE
DEFAULT_DB_MAX_RETRIES = _GEN.DEFAULT_DB_MAX_RETRIES
DEFAULT_DB_RETRY_BACKOFF = _GEN.DEFAULT_DB_RETRY_BACKOFF
DEFAULT_TXS_PER_SESSION = _GEN.DEFAULT_TXS_PER_SESSION
DEFAULT_USE_EXTRA = _GEN.DEFAULT_USE_EXTRA
WorkloadGenerator = _GEN.WorkloadGenerator

def parse_args():
    parser = argparse.ArgumentParser(description="Generate concurrent transactional workload")
    parser.add_argument(
        "--ops-per-tx",
        type=int,
        default=DEFAULT_OPS_PER_TX,
        help="Number of operations per transaction (default: %(default)s)",
    )
    parser.add_argument(
        "--read-percentage",
        type=float,
        default=DEFAULT_READ_PERCENTAGE,
        help="Percentage of operations that are reads, from 0 to 100 (default: %(default)s)",
    )
    parser.add_argument(
        "--overlap-percentage",
        type=float,
        default=DEFAULT_OVERLAP_PERCENTAGE,
        help="Percentage of predicates assigned to overlapping ranges (default: %(default)s)",
    )
    parser.add_argument(
        "--txs-per-session",
        type=int,
        default=DEFAULT_TXS_PER_SESSION,
        help="Transactions executed per session thread (default: %(default)s)",
    )
    parser.add_argument(
        "--num-session",
        type=int,
        default=DEFAULT_NUM_SESSION,
        help="Number of concurrent sessions (default: %(default)s)",
    )
    parser.add_argument(
        "--log-dir",
        default=DEFAULT_LOG_DIR,
        help="Directory to store workload logs (default: %(default)s)",
    )
    parser.add_argument(
        "--db-max-retries",
        type=int,
        default=DEFAULT_DB_MAX_RETRIES,
        help="Max retries for retryable DB errors per transaction (default: %(default)s)",
    )
    parser.add_argument(
        "--db-retry-backoff",
        type=float,
        default=DEFAULT_DB_RETRY_BACKOFF,
        help="Base backoff (seconds) between DB retries (default: %(default)s)",
    )
    parser.add_argument(
        "--table-suffix",
        default="",
        help="Suffix appended to the table name (default: empty)",
    )
    parser.add_argument(
        "--use-extra",
        dest="use_extra",
        action="store_true",
        help="Enable write_id instrumentation and RETURNING clauses",
    )
    parser.add_argument(
        "--no-use-extra",
        dest="use_extra",
        action="store_false",
        help="Disable write_id instrumentation and RETURNING clauses",
    )
    parser.set_defaults(use_extra=DEFAULT_USE_EXTRA)
    return parser.parse_args()


def main():
    args = parse_args()
    generator = WorkloadGenerator(
        ops_per_tx=args.ops_per_tx,
        txs_per_session=args.txs_per_session,
        num_session=args.num_session,
        log_dir=args.log_dir,
        use_extra=args.use_extra,
        read_percentage=args.read_percentage,
        overlap_percentage=args.overlap_percentage,
        db_max_retries=args.db_max_retries,
        db_retry_backoff=args.db_retry_backoff,
        table_suffix=args.table_suffix,
    )
    generator.init_environment()
    generator.write_schema_into_file()
    generator.write_db_into_file("init")
    generator.run_random_sessions()
    generator.write_db_into_file("final")
    generator.finalize_environment()


if __name__ == "__main__":
    main()
