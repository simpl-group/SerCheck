#!/usr/bin/env python3

from __future__ import annotations

import argparse
import datetime as dt
import os
import subprocess
import sys
from dataclasses import dataclass
from pathlib import Path
from typing import Any

import yaml


REPO_ROOT = Path(__file__).resolve().parents[1]
DEFAULT_COBRA_BENCH_DIR = REPO_ROOT / "CobraBench"
DEFAULT_OUTPUT_ROOT = REPO_ROOT / "logs" / "cobra_histories"
DEFAULT_PG_CONFIG = REPO_ROOT / "config" / "pg_db.yaml"
DEFAULT_JAR_NAME = "txnTest-1-jar-with-dependencies.jar"


WORKLOADS = {
    "chengBL": {"BENCH_TYPE": 0, "RATIO_READ": 50, "RATIO_UPDATE": 50},
    "chengRH": {"BENCH_TYPE": 0, "RATIO_READ": 90, "RATIO_UPDATE": 10},
    "chengWH": {"BENCH_TYPE": 0, "RATIO_READ": 10, "RATIO_UPDATE": 90},
    "chengWO": {"BENCH_TYPE": 0, "RATIO_READ": 0, "RATIO_UPDATE": 100},
    "ycsb": {"BENCH_TYPE": 2},
    "tpcc": {"BENCH_TYPE": 1},
    "rubis": {"BENCH_TYPE": 3, "RUBIS_USERS_NUM": 100},
    "twitter": {"BENCH_TYPE": 4, "TWITTER_USERS_NUM": 100},
}

TABLE_NAMES = {
    "chengBL": "chengTxn",
    "chengRH": "chengTxn",
    "chengWH": "chengTxn",
    "chengWO": "chengTxn",
    "ycsb": "ycsb",
    "tpcc": "tpcc",
    "rubis": "rubis",
    "twitter": "twitter",
}


@dataclass(frozen=True)
class PgConfig:
    user: str
    password: str
    host: str
    database: str
    port: int

    @property
    def jdbc_url(self) -> str:
        return f"jdbc:postgresql://{self.host}:{self.port}/{self.database}"


def parse_args() -> argparse.Namespace:
    parser = argparse.ArgumentParser(
        description=(
            "Generate raw CobraBench histories against the Postgres Docker container "
            "created by scripts/postgres.sh."
        )
    )
    parser.add_argument(
        "--cobra-bench-dir",
        type=Path,
        default=DEFAULT_COBRA_BENCH_DIR,
        help=f"CobraBench checkout path (default: {DEFAULT_COBRA_BENCH_DIR})",
    )
    parser.add_argument(
        "--config-template",
        type=Path,
        default=None,
        help="CobraBench YAML template. Defaults to <cobra-bench-dir>/config.yaml.default.",
    )
    parser.add_argument(
        "--output-root",
        type=Path,
        default=DEFAULT_OUTPUT_ROOT,
        help=f"Directory for generated histories (default: {DEFAULT_OUTPUT_ROOT})",
    )
    parser.add_argument(
        "--run-name",
        default=None,
        help="Name for this generation batch. Defaults to a timestamped workload name.",
    )
    parser.add_argument(
        "--workload",
        choices=sorted(WORKLOADS),
        default="chengBL",
        help="CobraBench workload to run (default: %(default)s)",
    )
    parser.add_argument(
        "--txn-num",
        type=int,
        default=100,
        help="Number of benchmark transactions per run (default: %(default)s)",
    )
    parser.add_argument(
        "--thread-num",
        type=int,
        default=4,
        help="Number of CobraBench client threads (default: %(default)s)",
    )
    parser.add_argument(
        "--repeats",
        type=int,
        default=1,
        help="Number of independent histories to generate (default: %(default)s)",
    )
    # num-keys only work for Cheng/YCSB
    # TPCC:    WAREHOUSE_NUM = 1, plus fixed TPC-C constants like MAXITEMS=100000, CUST_PER_DIST=3000
    # rubis:   RUBIS_USERS_NUM = 1000, ItemsPerUser = 4, NBOFREGIONS = 62
    # twitter: TWITTER_USERS_NUM = 1000, TWEETS_PER_USER = 10
    parser.add_argument(
        "--num-keys",
        type=int,
        default=1000,
        help="Initial key count for cheng/ycsb style workloads (default: %(default)s)",
    )
    parser.add_argument(
        "--op-per-chengtxn",
        type=int,
        default=8,
        help="Operations per cheng transaction (default: %(default)s)",
    )
    parser.add_argument(
        "--seed",
        type=int,
        default=123123123,
        help="CobraBench random seed (default: %(default)s)",
    )
    parser.add_argument(
        "--skip-loading",
        action="store_true",
        help="Skip CobraBench's loading phase; useful only when the target table is already populated.",
    )
    parser.add_argument(
        "--keep-existing-table",
        action="store_true",
        help="Do not drop/recreate the workload table before each run.",
    )
    parser.add_argument(
        "--pg-config",
        type=Path,
        default=DEFAULT_PG_CONFIG,
        help=f"YAML Postgres config to use (default: {DEFAULT_PG_CONFIG})",
    )
    parser.add_argument("--pg-host", default=None, help="Override Postgres host.")
    parser.add_argument("--pg-port", type=int, default=None, help="Override Postgres port.")
    parser.add_argument("--pg-database", default=None, help="Override Postgres database.")
    parser.add_argument("--pg-user", default=None, help="Override Postgres user.")
    parser.add_argument("--pg-password", default=None, help="Override Postgres password.")
    parser.add_argument(
        "--jar",
        type=Path,
        default=None,
        help="Prebuilt CobraBench fat jar. Defaults to <cobra-bench-dir>/target/txnTest-1-jar-with-dependencies.jar.",
    )
    parser.add_argument(
        "--skip-build",
        action="store_true",
        help="Fail if the CobraBench jar is missing instead of running mvn install.",
    )
    parser.add_argument(
        "--java",
        default="java",
        help="Java executable to use (default: %(default)s)",
    )
    parser.add_argument(
        "--dry-run",
        action="store_true",
        help="Write configs and prepare tables, but do not run CobraBench.",
    )
    return parser.parse_args()


def log(message: str) -> None:
    print(message, flush=True)


def load_pg_config(args: argparse.Namespace) -> PgConfig:
    data: dict[str, Any] = {}
    if args.pg_config.exists():
        loaded = yaml.safe_load(args.pg_config.read_text(encoding="utf-8")) or {}
        if not isinstance(loaded, dict):
            raise ValueError(f"Invalid Postgres config in {args.pg_config}")
        data = loaded

    return PgConfig(
        user=str(args.pg_user or os.environ.get("DB_USER") or data.get("user", "postgres")),
        password=str(
            args.pg_password
            or os.environ.get("DB_PASSWORD")
            or data.get("password", "password")
        ),
        host=str(args.pg_host or os.environ.get("DB_HOST") or data.get("host", "localhost")),
        database=str(
            args.pg_database or os.environ.get("DB_NAME") or data.get("database", "tx_iso")
        ),
        port=int(args.pg_port or os.environ.get("DB_PORT") or data.get("port", 5432)),
    )


def ensure_cobrabench_jar(cobra_bench_dir: Path, jar_arg: Path | None, skip_build: bool) -> Path:
    jar_path = jar_arg or cobra_bench_dir / "target" / DEFAULT_JAR_NAME
    if jar_path.exists():
        return jar_path
    if skip_build:
        raise FileNotFoundError(f"missing CobraBench jar: {jar_path}")

    log(f"[cobra] Missing jar, building CobraBench with Maven in {cobra_bench_dir}")
    subprocess.run(["mvn", "install", "-DskipTests"], cwd=cobra_bench_dir, check=True)
    if not jar_path.exists():
        raise FileNotFoundError(f"mvn install finished but did not produce {jar_path}")
    return jar_path


def load_cobra_template(path: Path) -> dict[str, Any]:
    if not path.exists():
        raise FileNotFoundError(f"missing CobraBench config template: {path}")
    data = yaml.safe_load(path.read_text(encoding="utf-8")) or {}
    if not isinstance(data, dict):
        raise ValueError(f"Invalid CobraBench config in {path}")
    return data


def table_name_for_workload(workload: str) -> str:
    try:
        return TABLE_NAMES[workload]
    except KeyError as exc:
        raise ValueError(f"Unsupported workload: {workload}") from exc


def reset_workload_table(pg: PgConfig, table_name: str) -> None:
    try:
        import psycopg2
    except ImportError as exc:
        raise RuntimeError("psycopg2 is required to reset the CobraBench Postgres table") from exc

    sql = f"""
DROP TABLE IF EXISTS {table_name};
CREATE TABLE {table_name} (
    key varchar(255) PRIMARY KEY,
    value varchar(4095)
);
"""
    conn = psycopg2.connect(
        user=pg.user,
        password=pg.password,
        host=pg.host,
        port=pg.port,
        database=pg.database,
    )
    try:
        conn.autocommit = True
        with conn.cursor() as cur:
            cur.execute(sql)
    finally:
        conn.close()


def build_cobra_config(
    template: dict[str, Any],
    args: argparse.Namespace,
    pg: PgConfig,
    run_dir: Path,
) -> dict[str, Any]:
    config = dict(template)
    cobra_root = run_dir / "cobra"
    log_dir = cobra_root / "log"
    latency_dir = cobra_root / "latency"
    result_file = cobra_root / "result.txt"

    config.update(
        {
            "LIB_TYPE": 3,
            "DB_URL": pg.jdbc_url,
            "PG_USERNAME": pg.user,
            "PG_PASSWORD": pg.password,
            "USE_INSTRUMENT": True,
            "LOCAL_LOG": True,
            "LOCAL_REMOTE_LOG": False,
            "CLOUD_LOG": False,
            "SIGN_DATA": False,
            "ENABLE_BARRIER": False,
            "DONT_RECORD_LOADING": True,
            "SKIP_LOADING": bool(args.skip_loading),
            "SKIP_TESTING": False,
            "TXN_NUM": args.txn_num,
            "THREAD_NUM": args.thread_num,
            "CLIENT_NUM": 1,
            "CLIENT_ID": 1,
            "SEED": args.seed,
            "NUM_KEYS": args.num_keys,
            "OP_PER_CHENGTXN": args.op_per_chengtxn,
            "COBRA_FD": trailing_slash(cobra_root),
            "COBRA_FD_LOG": trailing_slash(log_dir),
            "BENCHMARK_LOG_PATH": str(cobra_root / "benchmark.log"),
            "RESULT_FILE_NAME": str(result_file),
            "LATENCY_FOLDER": trailing_slash(latency_dir),
        }
    )
    config.update(WORKLOADS[args.workload])

    if args.workload in {"chengBL", "chengRH", "chengWH", "chengWO", "ycsb"}:
        config.update(
            {
                "RATIO_INSERT": 0,
                "RATIO_DELETE": 0,
                "RATIO_RMW": 0,
            }
        )

    return config


def trailing_slash(path: Path) -> str:
    return str(path) + "/"


def write_yaml(path: Path, data: dict[str, Any]) -> None:
    path.parent.mkdir(parents=True, exist_ok=True)
    with path.open("w", encoding="utf-8") as fh:
        yaml.safe_dump(data, fh, default_flow_style=False, sort_keys=False)


def prepare_run_dir(run_dir: Path) -> None:
    if run_dir.exists() and any(run_dir.iterdir()):
        raise FileExistsError(f"{run_dir} already exists and is not empty")
    (run_dir / "cobra" / "log").mkdir(parents=True, exist_ok=True)
    (run_dir / "cobra" / "latency").mkdir(parents=True, exist_ok=True)


def run_cobrabench(java_bin: str, jar: Path, config_path: Path, cobra_bench_dir: Path) -> None:
    subprocess.run(
        [java_bin, "-ea", "-jar", str(jar), "local", str(config_path)],
        cwd=cobra_bench_dir,
        check=True,
    )


def history_log_count(run_dir: Path) -> int:
    log_dir = run_dir / "cobra" / "log"
    return len([path for path in log_dir.glob("*.log") if path.is_file()])


def build_batch_dir(args: argparse.Namespace) -> Path:
    if args.run_name:
        run_name = args.run_name
    else:
        stamp = dt.datetime.now().strftime("%Y%m%d-%H%M%S")
        run_name = (
            f"{stamp}_{args.workload}_txn{args.txn_num}_threads{args.thread_num}"
            f"_keys{args.num_keys}"
        )
    return args.output_root / run_name


def main() -> None:
    args = parse_args()
    if args.repeats < 1:
        raise ValueError("repeats must be at least 1")
    if args.txn_num < 1:
        raise ValueError("--txn-num must be at least 1")
    if args.thread_num < 1:
        raise ValueError("--thread-num must be at least 1")

    cobra_bench_dir = args.cobra_bench_dir.resolve()
    config_template = (args.config_template or cobra_bench_dir / "config.yaml.default").resolve()
    jar = (
        None
        if args.dry_run
        else ensure_cobrabench_jar(cobra_bench_dir, args.jar, args.skip_build)
    )
    pg = load_pg_config(args)
    template = load_cobra_template(config_template)
    table_name = table_name_for_workload(args.workload)
    batch_dir = build_batch_dir(args).resolve()

    if batch_dir.exists() and any(batch_dir.iterdir()):
        raise FileExistsError(f"{batch_dir} already exists and is not empty")
    batch_dir.mkdir(parents=True, exist_ok=True)

    log(f"[cobra] JDBC URL: {pg.jdbc_url}")
    log(f"[cobra] Workload table: {table_name}")
    log(f"[cobra] Output: {batch_dir}")

    for repeat in range(1, args.repeats + 1):
        run_dir = batch_dir / f"run_{repeat}"
        prepare_run_dir(run_dir)

        if not args.keep_existing_table:
            log(f"[cobra] Resetting table for run {repeat}: {table_name}")
            reset_workload_table(pg, table_name)

        config = build_cobra_config(template, args, pg, run_dir)
        config_path = run_dir / "config.yaml"
        write_yaml(config_path, config)

        if args.dry_run:
            log(f"[cobra] Dry run: wrote {config_path}")
            continue

        log(f"[cobra] Running CobraBench repeat {repeat}/{args.repeats}")
        assert jar is not None
        run_cobrabench(args.java, jar.resolve(), config_path.resolve(), cobra_bench_dir)
        count = history_log_count(run_dir)
        if count == 0:
            raise RuntimeError(f"CobraBench finished but no .log files were written under {run_dir}")
        log(f"[cobra] Run {repeat} wrote {count} .log file(s) under {run_dir / 'cobra' / 'log'}")

    log("[cobra] Finished")


if __name__ == "__main__":
    try:
        main()
    except Exception as exc:
        message = str(exc) or repr(exc)
        print(f"[cobra] ERROR: {message}", file=sys.stderr, flush=True)
        sys.exit(1)
