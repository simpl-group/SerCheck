#!/usr/bin/env python3

from __future__ import annotations

import argparse
import csv
import json
import math
import os
import shutil
import subprocess
import sys
from concurrent.futures import ThreadPoolExecutor, as_completed
from dataclasses import dataclass
from pathlib import Path
from typing import Sequence

from cobra_histories import WORKLOADS
from constants import (
    DEFAULT_CARGO_MANIFEST,
    DEFAULT_TIMEOUT,
    DEFAULT_VERIFIER_BINARY,
    DEFAULT_VERIFIER_WORKERS,
)
from process_monitor import MonitoredProcessTimeout, run_monitored
from result_processing import MEASUREMENTS_CSV, VERIFIER_CONFIG_SERIES, PlotSeries
from verifier import ensure_verifier_binary, resolve_max_workers


os.environ.setdefault("MPLCONFIGDIR", "/tmp/matplotlib")

REPO_ROOT = Path(__file__).resolve().parents[1]
DEFAULT_HISTORY_CONVERTER_MANIFEST = REPO_ROOT / "history_converter" / "Cargo.toml"
DEFAULT_HISTORY_CONVERTER_BINARY = "history_converter"
DEFAULT_LOG_ROOT = REPO_ROOT / "logs" / "std_benchmarks"
DEFAULT_OUTPUT = REPO_ROOT / "results" / "std_benchmarks"
DEFAULT_BENCHMARKS = [
    "chengBL",
    "chengRH",
    "chengWH",
    "tpcc",
    "rubis",
    "twitter",
    "ycsb",
]
DISPLAY_NAMES = {
    "chengBL": "chengBL",
    "chengRH": "chengRH",
    "chengWH": "chengWH",
    "tpcc": "TPCC",
    "rubis": "rubis",
    "twitter": "twitter",
    "ycsb": "YCSB",
}
# Can only use this when the kv histoory satistify UniqueValue
# CobraBench satisfy this requirement.
VERIFIER_USE_EXTRA = True
VERIFIER_EXTRA_TYPE = "kv"


@dataclass(frozen=True)
class ConvertedHistory:
    benchmark: str
    run_idx: int
    log_dir: Path
    total_txs: int
    success_txs: int


@dataclass(frozen=True)
class StdRunResult:
    benchmark: str
    benchmark_label: str
    run_idx: int
    thread_num: int
    txn_num: int
    num_keys: int
    op_per_chengtxn: int
    use_shared_state: bool
    use_partial_eval: bool
    elapsed_seconds: float | None
    memory_gb: float | None
    success: bool
    success_txs: int
    total_txs: int
    error: str | None = None
    sat_result: str | None = None


def parse_args() -> argparse.Namespace:
    parser = argparse.ArgumentParser(
        description=(
            "Run verifier_rs configurations on fixed-size CobraBench histories "
            "and plot runtime by benchmark category."
        )
    )
    parser.add_argument(
        "--benchmarks",
        nargs="+",
        default=DEFAULT_BENCHMARKS,
        choices=sorted(WORKLOADS),
        help="CobraBench workload aliases to include (default: all supported aliases).",
    )
    parser.add_argument(
        "--txn-num",
        type=int,
        default=100,
        help="Fixed number of CobraBench transactions per benchmark run (default: %(default)s).",
    )
    parser.add_argument(
        "--thread-num",
        type=int,
        default=10,
        help="Fixed number of CobraBench client threads per benchmark run (default: %(default)s).",
    )
    parser.add_argument(
        "--num-keys",
        type=int,
        default=1000,
        help="Fixed initial key count passed to cobra_histories.py (default: %(default)s).",
    )
    parser.add_argument(
        "--op-per-chengtxn",
        type=int,
        default=10,
        help="Fixed operations per Cheng transaction (default: %(default)s).",
    )
    parser.add_argument(
        "--repeats",
        type=int,
        default=1,
        help="Number of histories to generate/use for each benchmark (default: %(default)s).",
    )
    parser.add_argument(
        "--log-root",
        type=Path,
        default=DEFAULT_LOG_ROOT,
        help=f"Root for raw and converted Cobra histories (default: {DEFAULT_LOG_ROOT}).",
    )
    parser.add_argument(
        "--raw-history-root",
        type=Path,
        default=None,
        help="Root containing raw Cobra histories. Defaults to <log-root>/raw.",
    )
    parser.add_argument(
        "--converted-log-root",
        type=Path,
        default=None,
        help="Root for converted verifier_rs workload logs. Defaults to <log-root>/converted.",
    )
    parser.add_argument(
        "--output-dir",
        type=Path,
        default=DEFAULT_OUTPUT,
        help=f"Directory for CSV and plots (default: {DEFAULT_OUTPUT}).",
    )
    parser.add_argument(
        "--reuse-histories",
        action="store_true",
        help="Use existing raw Cobra histories instead of invoking experiment/cobra_histories.py.",
    )
    parser.add_argument(
        "--history-converter-manifest",
        type=Path,
        default=DEFAULT_HISTORY_CONVERTER_MANIFEST,
        help=f"Path to history_converter Cargo.toml (default: {DEFAULT_HISTORY_CONVERTER_MANIFEST}).",
    )
    parser.add_argument(
        "--history-converter-binary-name",
        default=DEFAULT_HISTORY_CONVERTER_BINARY,
        help="history_converter binary name (default: %(default)s).",
    )
    parser.add_argument(
        "--cargo-manifest",
        type=Path,
        default=DEFAULT_CARGO_MANIFEST,
        help=f"Path to verifier_rs Cargo.toml (default: {DEFAULT_CARGO_MANIFEST}).",
    )
    parser.add_argument(
        "--verifier-binary-name",
        default=DEFAULT_VERIFIER_BINARY,
        help="Verifier binary name inside Cargo target dir (default: %(default)s).",
    )
    parser.add_argument(
        "--verifier-timeout",
        type=int,
        default=DEFAULT_TIMEOUT,
        help="Timeout for each verifier run in seconds (default: %(default)s).",
    )
    parser.add_argument(
        "--max-verifier-workers",
        type=int,
        default=DEFAULT_VERIFIER_WORKERS,
        help="Maximum number of concurrent verifier runs (default: %(default)s).",
    )
    parser.add_argument(
        "--skip-build",
        action="store_true",
        help="Skip building verifier_rs and history_converter.",
    )
    parser.add_argument(
        "--skip-cobrabench-build",
        action="store_true",
        help="Pass --skip-build through to cobra_histories.py when generating raw histories.",
    )
    parser.add_argument(
        "--debug-build",
        action="store_true",
        help="Use debug profile for verifier_rs/history_converter instead of release.",
    )
    return parser.parse_args()


def log(message: str) -> None:
    print(message, flush=True)


def reset_dir(path: Path) -> None:
    if path.exists():
        shutil.rmtree(path)
    path.mkdir(parents=True, exist_ok=True)


def ensure_binary(
    manifest_path: Path,
    *,
    release: bool,
    skip_build: bool,
    binary_name: str,
) -> Path:
    return ensure_verifier_binary(
        manifest_path,
        release=release,
        skip_build=skip_build,
        binary_name=binary_name,
    )


def generate_raw_histories(args: argparse.Namespace, benchmark: str, raw_root: Path) -> None:
    benchmark_root = raw_root / benchmark
    reset_dir(benchmark_root)
    cmd = [
        sys.executable,
        str(REPO_ROOT / "experiment" / "cobra_histories.py"),
        "--workload",
        benchmark,
        "--output-root",
        str(raw_root),
        "--run-name",
        benchmark,
        "--txn-num",
        str(args.txn_num),
        "--thread-num",
        str(args.thread_num),
        "--num-keys",
        str(args.num_keys),
        "--op-per-chengtxn",
        str(args.op_per_chengtxn),
        "--repeats",
        str(args.repeats),
    ]
    if args.skip_cobrabench_build:
        cmd.append("--skip-build")
    log(f"[cobra] Generating {benchmark}: {' '.join(cmd)}")
    subprocess.run(cmd, cwd=REPO_ROOT, check=True)


def _candidate_cobra_log_dir(path: Path) -> Path | None:
    if path.is_dir() and any(child.is_file() and child.suffix == ".log" for child in path.iterdir()):
        return path
    nested = path / "cobra" / "log"
    if nested.is_dir() and any(child.is_file() and child.suffix == ".log" for child in nested.iterdir()):
        return nested
    return None


def find_raw_history_log_dirs(raw_root: Path, benchmark: str, repeats: int) -> list[Path]:
    benchmark_root = raw_root / benchmark
    if not benchmark_root.exists():
        raise FileNotFoundError(f"missing raw Cobra history directory: {benchmark_root}")

    direct = _candidate_cobra_log_dir(benchmark_root)
    if direct is not None:
        return [direct]

    run_dirs = sorted(
        [path for path in benchmark_root.iterdir() if path.is_dir() and path.name.startswith("run_")],
        key=lambda path: int(path.name.split("_", 1)[1]) if path.name.split("_", 1)[1].isdigit() else 0,
    )
    log_dirs = []
    for run_dir in run_dirs:
        candidate = _candidate_cobra_log_dir(run_dir)
        if candidate is not None:
            log_dirs.append(candidate)

    if len(log_dirs) < repeats:
        raise ValueError(
            f"expected at least {repeats} raw Cobra histor{'y' if repeats == 1 else 'ies'} "
            f"for {benchmark}, found {len(log_dirs)} under {benchmark_root}"
        )
    return log_dirs[:repeats]


def convert_cobra_history(
    history_converter: Path,
    *,
    raw_log_dir: Path,
    output_dir: Path,
) -> tuple[int, int]:
    reset_dir(output_dir)
    cmd = [
        str(history_converter),
        "--format",
        "cobra",
        "--input",
        str(raw_log_dir),
        "--output-dir",
        str(output_dir),
        "--unique-value",
    ]
    log(f"[convert] {' '.join(cmd)}")
    subprocess.run(cmd, cwd=REPO_ROOT, check=True)
    total_txs, success_txs = read_history_counts(output_dir)
    return total_txs, success_txs


def read_history_counts(log_dir: Path) -> tuple[int, int]:
    history_path = log_dir / "history.log"
    with history_path.open("r") as handle:
        history = json.load(handle)
    total_txs = len(history)
    success_txs = sum(1 for entry in history if entry.get("success"))
    return total_txs, success_txs


def prepare_histories(
    args: argparse.Namespace,
    history_converter: Path,
    *,
    raw_root: Path,
    converted_root: Path,
) -> list[ConvertedHistory]:
    histories: list[ConvertedHistory] = []
    if not args.reuse_histories:
        raw_root.mkdir(parents=True, exist_ok=True)

    reset_dir(converted_root)
    for benchmark in args.benchmarks:
        if not args.reuse_histories:
            generate_raw_histories(args, benchmark, raw_root)
        raw_log_dirs = find_raw_history_log_dirs(raw_root, benchmark, args.repeats)
        for run_idx, raw_log_dir in enumerate(raw_log_dirs, start=1):
            converted_dir = converted_root / benchmark / f"run_{run_idx}"
            total_txs, success_txs = convert_cobra_history(
                history_converter,
                raw_log_dir=raw_log_dir,
                output_dir=converted_dir,
            )
            histories.append(
                ConvertedHistory(
                    benchmark=benchmark,
                    run_idx=run_idx,
                    log_dir=converted_dir,
                    total_txs=total_txs,
                    success_txs=success_txs,
                )
            )
    return histories


def result_filename(*, use_extra: bool, use_shared_state: bool, use_partial_eval: bool) -> str:
    return (
        f"verifier_result_extra{int(use_extra)}_ss{int(use_shared_state)}"
        f"_pe{int(use_partial_eval)}_nfs1.txt"
    )


def read_sat_result(
    log_dir: Path,
    *,
    use_extra: bool,
    use_shared_state: bool,
    use_partial_eval: bool,
) -> str | None:
    path = log_dir / result_filename(
        use_extra=use_extra,
        use_shared_state=use_shared_state,
        use_partial_eval=use_partial_eval,
    )
    if not path.exists():
        return None
    try:
        value = path.read_text().strip().lower()
    except OSError:
        return None
    try:
        path.unlink()
    except OSError:
        pass
    return value if value in {"sat", "unsat", "unknown"} else None


def run_one_verifier(
    binary: Path,
    history: ConvertedHistory,
    *,
    benchmark_label: str,
    thread_num: int,
    txn_num: int,
    num_keys: int,
    op_per_chengtxn: int,
    use_shared_state: bool,
    use_partial_eval: bool,
    timeout_seconds: int,
) -> StdRunResult:
    cmd = [str(binary), "--log-dir", str(history.log_dir), "--no-final-state-check"]
    if VERIFIER_USE_EXTRA:
        cmd.extend(["--use-extra", "--extra-type", VERIFIER_EXTRA_TYPE])
    if use_shared_state:
        cmd.append("--shared-states")
    if use_partial_eval:
        cmd.append("--partial-eval")

    label_bits = []
    if use_shared_state:
        label_bits.append("SharedStates")
    if use_partial_eval:
        label_bits.append("PartialEval")
    label = "+".join(label_bits) if label_bits else "None"
    log(f"[verifier] {history.benchmark} run={history.run_idx} {label}: {' '.join(cmd)}")

    process_result = None
    try:
        process_result = run_monitored(cmd, cwd=REPO_ROOT, timeout=timeout_seconds)
        if process_result.returncode != 0:
            raise subprocess.CalledProcessError(process_result.returncode, cmd)
        sat_result = read_sat_result(
            history.log_dir,
            use_extra=VERIFIER_USE_EXTRA,
            use_shared_state=use_shared_state,
            use_partial_eval=use_partial_eval,
        )
        return StdRunResult(
            benchmark=history.benchmark,
            benchmark_label=benchmark_label,
            run_idx=history.run_idx,
            thread_num=thread_num,
            txn_num=txn_num,
            num_keys=num_keys,
            op_per_chengtxn=op_per_chengtxn,
            use_shared_state=use_shared_state,
            use_partial_eval=use_partial_eval,
            elapsed_seconds=process_result.elapsed_seconds,
            memory_gb=process_result.memory_gb,
            success=True,
            success_txs=history.success_txs,
            total_txs=history.total_txs,
            sat_result=sat_result,
        )
    except MonitoredProcessTimeout as exc:
        return StdRunResult(
            benchmark=history.benchmark,
            benchmark_label=benchmark_label,
            run_idx=history.run_idx,
            thread_num=thread_num,
            txn_num=txn_num,
            num_keys=num_keys,
            op_per_chengtxn=op_per_chengtxn,
            use_shared_state=use_shared_state,
            use_partial_eval=use_partial_eval,
            elapsed_seconds=None,
            memory_gb=exc.result.memory_gb,
            success=False,
            success_txs=history.success_txs,
            total_txs=history.total_txs,
            error=f"timeout after {timeout_seconds}s",
        )
    except subprocess.CalledProcessError as exc:
        return StdRunResult(
            benchmark=history.benchmark,
            benchmark_label=benchmark_label,
            run_idx=history.run_idx,
            thread_num=thread_num,
            txn_num=txn_num,
            num_keys=num_keys,
            op_per_chengtxn=op_per_chengtxn,
            use_shared_state=use_shared_state,
            use_partial_eval=use_partial_eval,
            elapsed_seconds=(
                process_result.elapsed_seconds if process_result is not None else None
            ),
            memory_gb=(
                process_result.memory_gb if process_result is not None else None
            ),
            success=False,
            success_txs=history.success_txs,
            total_txs=history.total_txs,
            error=f"exit code {exc.returncode}",
        )


def run_verifiers(
    args: argparse.Namespace,
    verifier_binary: Path,
    histories: Sequence[ConvertedHistory],
) -> list[StdRunResult]:
    configs = [(True, True), (True, False), (False, True), (False, False)]
    max_workers = resolve_max_workers(args.max_verifier_workers)
    results: list[StdRunResult] = []
    futures = []
    with ThreadPoolExecutor(max_workers=max_workers) as executor:
        for history in histories:
            for use_shared_state, use_partial_eval in configs:
                futures.append(
                    executor.submit(
                        run_one_verifier,
                        verifier_binary,
                        history,
                        benchmark_label=display_name(history.benchmark),
                        thread_num=args.thread_num,
                        txn_num=args.txn_num,
                        num_keys=args.num_keys,
                        op_per_chengtxn=args.op_per_chengtxn,
                        use_shared_state=use_shared_state,
                        use_partial_eval=use_partial_eval,
                        timeout_seconds=args.verifier_timeout,
                    )
                )
        for future in as_completed(futures):
            result = future.result()
            results.append(result)
            status = "success" if result.success else f"failed ({result.error})"
            elapsed = (
                f", elapsed={result.elapsed_seconds:.2f}s"
                if result.elapsed_seconds is not None
                else ""
            )
            memory = (
                f", memory={result.memory_gb:.3f}GB"
                if result.memory_gb is not None
                else ""
            )
            log(
                f"[repeat] benchmark={result.benchmark}, run={result.run_idx}, "
                f"use_shared_state={result.use_shared_state}, use_partial_eval={result.use_partial_eval}: "
                f"{status}{elapsed}{memory}"
            )
    return results


def display_name(benchmark: str) -> str:
    return DISPLAY_NAMES.get(benchmark, benchmark)


def series_key(result: StdRunResult) -> tuple[bool, bool]:
    return result.use_shared_state, result.use_partial_eval


def series_column_name(series: PlotSeries) -> str:
    if series.column_name:
        return series.column_name
    return series.label.lower().replace(" ", "_").replace("/", "")


def average_runtime_by_benchmark(
    results: Sequence[StdRunResult],
    *,
    timeout_seconds: int,
) -> dict[tuple[str, tuple[bool, bool]], float | None]:
    grouped: dict[tuple[str, tuple[bool, bool]], list[float | None]] = {}
    for result in results:
        grouped.setdefault((result.benchmark, series_key(result)), []).append(
            result.elapsed_seconds if result.success else None
        )

    averages: dict[tuple[str, tuple[bool, bool]], float | None] = {}
    for key, values in grouped.items():
        if all(value is None for value in values):
            # If all timeout, still plot a bar at the timeout value instead of omitting the bar entirely
            averages[key] = timeout_seconds
            continue
        numeric = [timeout_seconds if value is None else value for value in values]
        averages[key] = sum(numeric) / len(numeric)
    return averages


def average_memory_by_benchmark(
    results: Sequence[StdRunResult],
) -> dict[tuple[str, tuple[bool, bool]], float | None]:
    grouped: dict[tuple[str, tuple[bool, bool]], list[float | None]] = {}
    for result in results:
        grouped.setdefault((result.benchmark, series_key(result)), []).append(result.memory_gb)

    averages: dict[tuple[str, tuple[bool, bool]], float | None] = {}
    for key, values in grouped.items():
        numeric = [value for value in values if value is not None]
        averages[key] = (sum(numeric) / len(numeric)) if numeric else None
    return averages


def save_results_csv(results: Sequence[StdRunResult], output_dir: Path) -> None:
    output_dir.mkdir(parents=True, exist_ok=True)
    path = output_dir / MEASUREMENTS_CSV
    fieldnames = [
        "benchmark",
        "benchmark_label",
        "run_idx",
        "thread_num",
        "txn_num",
        "num_keys",
        "op_per_chengtxn",
        "use_shared_state",
        "use_partial_eval",
        "elapsed_seconds",
        "memory_gb",
        "success",
        "success_txs",
        "total_txs",
        "error",
        "sat_result",
    ]
    with path.open("w", newline="") as handle:
        writer = csv.DictWriter(handle, fieldnames=fieldnames)
        writer.writeheader()
        for result in results:
            writer.writerow(
                {
                    "benchmark": result.benchmark,
                    "benchmark_label": result.benchmark_label,
                    "run_idx": result.run_idx,
                    "thread_num": result.thread_num,
                    "txn_num": result.txn_num,
                    "num_keys": result.num_keys,
                    "op_per_chengtxn": result.op_per_chengtxn,
                    "use_shared_state": result.use_shared_state,
                    "use_partial_eval": result.use_partial_eval,
                    "elapsed_seconds": (
                        f"{result.elapsed_seconds:.4f}"
                        if result.elapsed_seconds is not None
                        else ""
                    ),
                    "memory_gb": (
                        f"{result.memory_gb:.4f}"
                        if result.memory_gb is not None
                        else ""
                    ),
                    "success": result.success,
                    "success_txs": result.success_txs,
                    "total_txs": result.total_txs,
                    "error": result.error or "",
                    "sat_result": result.sat_result or "",
                }
            )
    log(f"[data] Wrote raw measurements to {path}")


def write_plot_data_csv(
    output_dir: Path,
    *,
    filename: str,
    benchmarks: Sequence[str],
    averages: dict[tuple[str, tuple[bool, bool]], float | None],
) -> None:
    path = output_dir / filename
    columns = [series_column_name(item) for item in VERIFIER_CONFIG_SERIES]
    with path.open("w", newline="") as handle:
        writer = csv.DictWriter(handle, fieldnames=["x_value", *columns])
        writer.writeheader()
        for benchmark in benchmarks:
            row: dict[str, object] = {"x_value": display_name(benchmark)}
            for item, column in zip(VERIFIER_CONFIG_SERIES, columns):
                value = averages.get((benchmark, item.key))
                row[column] = "" if value is None else value
            writer.writerow(row)
    log(f"[data] Wrote plot data to {path}")


def plot_metric_bars(
    output_dir: Path,
    *,
    benchmarks: Sequence[str],
    averages: dict[tuple[str, tuple[bool, bool]], float | None],
    ylabel: str,
    title: str,
    filename: str,
) -> None:
    import matplotlib.pyplot as plt

    labels = [display_name(benchmark) for benchmark in benchmarks]
    positions = list(range(len(benchmarks)))
    series_count = len(VERIFIER_CONFIG_SERIES)
    bar_width = min(0.8 / series_count, 0.2)
    center = (series_count - 1) / 2

    fig, ax = plt.subplots(figsize=(max(7, len(benchmarks) * 0.8), 4.5))
    for idx, item in enumerate(VERIFIER_CONFIG_SERIES):
        offset = (idx - center) * bar_width
        ys = [
            averages.get((benchmark, item.key), math.nan)
            for benchmark in benchmarks
        ]
        ax.bar(
            [pos + offset for pos in positions],
            ys,
            width=bar_width,
            label=item.label,
            hatch=item.hatch,
            edgecolor="black",
            linewidth=0.4,
        )

    ax.set_xticks(positions)
    ax.set_xticklabels(labels, rotation=25, ha="right")
    ax.set_xlabel("Benchmark")
    ax.set_ylabel(ylabel)
    ax.set_title(title)
    ax.grid(True, axis="y", linestyle=":", alpha=0.6)
    ax.legend(loc="upper left")
    fig.tight_layout()
    path = output_dir / filename
    fig.savefig(path)
    plt.close(fig)
    log(f"[plot] Saved {title.lower()} plot to {path}")


def plot_runtime_bars(
    output_dir: Path,
    *,
    benchmarks: Sequence[str],
    averages: dict[tuple[str, tuple[bool, bool]], float | None],
) -> None:
    plot_metric_bars(
        output_dir,
        benchmarks=benchmarks,
        averages=averages,
        ylabel="Verifier runtime (s)",
        title="Verifier runtime by benchmark",
        filename="verifier_runtime.png",
    )


def plot_memory_bars(
    output_dir: Path,
    *,
    benchmarks: Sequence[str],
    averages: dict[tuple[str, tuple[bool, bool]], float | None],
) -> None:
    plot_metric_bars(
        output_dir,
        benchmarks=benchmarks,
        averages=averages,
        ylabel="Verifier peak memory (GB)",
        title="Verifier peak memory by benchmark",
        filename="verifier_memory.png",
    )


def plot_success_rate(output_dir: Path, *, benchmarks: Sequence[str], results: Sequence[StdRunResult]) -> None:
    import matplotlib.pyplot as plt

    totals: dict[str, int] = {benchmark: 0 for benchmark in benchmarks}
    successes: dict[str, int] = {benchmark: 0 for benchmark in benchmarks}
    seen_runs: set[tuple[str, int]] = set()
    for result in results:
        run_key = (result.benchmark, result.run_idx)
        if run_key in seen_runs:
            continue
        seen_runs.add(run_key)
        totals[result.benchmark] += result.total_txs
        successes[result.benchmark] += result.success_txs

    values = [
        (successes[benchmark] / totals[benchmark] * 100) if totals[benchmark] else 0.0
        for benchmark in benchmarks
    ]
    fig, ax = plt.subplots(figsize=(max(7, len(benchmarks) * 0.8), 4.0))
    positions = list(range(len(benchmarks)))
    ax.bar(positions, values, width=0.6, color="tab:green", alpha=0.65)
    ax.set_xticks(positions)
    ax.set_xticklabels([display_name(benchmark) for benchmark in benchmarks], rotation=25, ha="right")
    ax.set_xlabel("Benchmark")
    ax.set_ylabel("Successful txs (%)")
    ax.set_ylim(0, 100)
    ax.set_title("Successful transaction rate by benchmark")
    ax.grid(True, axis="y", linestyle=":", alpha=0.6)
    fig.tight_layout()
    path = output_dir / "transaction_success.png"
    fig.savefig(path)
    plt.close(fig)
    log(f"[plot] Saved success-rate plot to {path}")


def plot_outcomes(output_dir: Path, *, benchmarks: Sequence[str], results: Sequence[StdRunResult]) -> None:
    import matplotlib.pyplot as plt
    from matplotlib.patches import Patch

    outcome_labels = ["sat", "unsat", "unknown", "error"]
    outcome_colors = {
        "sat": "tab:blue",
        "unsat": "tab:orange",
        "unknown": "tab:gray",
        "error": "tab:red",
    }
    series_count = len(VERIFIER_CONFIG_SERIES)
    bar_width = min(0.8 / series_count, 0.2)
    center = (series_count - 1) / 2
    positions = list(range(len(benchmarks)))

    fig, ax = plt.subplots(figsize=(max(8, len(benchmarks) * 0.9), 4.8))
    for series_idx, item in enumerate(VERIFIER_CONFIG_SERIES):
        offset = (series_idx - center) * bar_width
        for bench_idx, benchmark in enumerate(benchmarks):
            counts = {"sat": 0, "unsat": 0, "unknown": 0, "error": 0}
            for result in results:
                if result.benchmark != benchmark or series_key(result) != item.key:
                    continue
                if result.success and result.sat_result in {"sat", "unsat", "unknown"}:
                    counts[result.sat_result] += 1
                else:
                    counts["error"] += 1
            bottom = 0
            for outcome in outcome_labels:
                value = counts[outcome]
                ax.bar(
                    bench_idx + offset,
                    value,
                    bottom=bottom,
                    width=bar_width,
                    color=outcome_colors[outcome],
                    edgecolor="black",
                    linewidth=0.4,
                    hatch=item.hatch,
                )
                bottom += value

    ax.set_xticks(positions)
    ax.set_xticklabels([display_name(benchmark) for benchmark in benchmarks], rotation=25, ha="right")
    ax.set_xlabel("Benchmark")
    ax.set_ylabel("Runs")
    ax.set_title("Verifier outcomes by benchmark")
    ax.grid(True, axis="y", linestyle=":", alpha=0.6)

    outcome_handles = [Patch(facecolor=outcome_colors[label], label=label) for label in outcome_labels]
    series_handles = [
        Patch(facecolor="white", edgecolor="black", hatch=item.hatch, label=item.label)
        for item in VERIFIER_CONFIG_SERIES
    ]
    legend1 = ax.legend(handles=outcome_handles, title="Outcome", loc="upper left")
    ax.add_artist(legend1)
    ax.legend(handles=series_handles, title="Config", loc="upper right")
    fig.tight_layout()
    path = output_dir / "verifier_outcomes.png"
    fig.savefig(path)
    plt.close(fig)
    log(f"[plot] Saved outcome plot to {path}")


def plot_results(
    output_dir: Path,
    *,
    benchmarks: Sequence[str],
    results: Sequence[StdRunResult],
    timeout_seconds: int,
) -> None:
    runtime_averages = average_runtime_by_benchmark(results, timeout_seconds=timeout_seconds)
    memory_averages = average_memory_by_benchmark(results)
    write_plot_data_csv(
        output_dir,
        filename="verifier_runtime_plot_data.csv",
        benchmarks=benchmarks,
        averages=runtime_averages,
    )
    write_plot_data_csv(
        output_dir,
        filename="verifier_memory_plot_data.csv",
        benchmarks=benchmarks,
        averages=memory_averages,
    )
    plot_runtime_bars(output_dir, benchmarks=benchmarks, averages=runtime_averages)
    plot_memory_bars(output_dir, benchmarks=benchmarks, averages=memory_averages)
    plot_success_rate(output_dir, benchmarks=benchmarks, results=results)
    plot_outcomes(output_dir, benchmarks=benchmarks, results=results)


def validate_args(args: argparse.Namespace) -> None:
    if args.repeats < 1:
        raise ValueError("repeats must be at least 1")
    if args.txn_num < 1:
        raise ValueError("--txn-num must be at least 1")
    if args.thread_num < 1:
        raise ValueError("--thread-num must be at least 1")
    if not args.benchmarks:
        raise ValueError("at least one benchmark is required")


def main() -> None:
    args = parse_args()
    validate_args(args)

    output_dir = args.output_dir.resolve()
    output_dir.mkdir(parents=True, exist_ok=True)
    log_root = args.log_root.resolve()
    raw_root = (args.raw_history_root or log_root / "raw").resolve()
    converted_root = (args.converted_log_root or log_root / "converted").resolve()

    release = not args.debug_build
    history_converter = ensure_binary(
        args.history_converter_manifest,
        release=release,
        skip_build=args.skip_build,
        binary_name=args.history_converter_binary_name,
    )
    verifier_binary = ensure_binary(
        args.cargo_manifest,
        release=release,
        skip_build=args.skip_build,
        binary_name=args.verifier_binary_name,
    )

    histories = prepare_histories(
        args,
        history_converter,
        raw_root=raw_root,
        converted_root=converted_root,
    )
    log("[history] Finished")
    results = run_verifiers(args, verifier_binary, histories)
    log("[verifier] Finished")

    benchmark_order = list(dict.fromkeys(args.benchmarks))
    results.sort(
        key=lambda result: (
            benchmark_order.index(result.benchmark),
            result.run_idx,
            not result.use_shared_state,
            not result.use_partial_eval,
        )
    )
    save_results_csv(results, output_dir)
    plot_results(
        output_dir,
        benchmarks=benchmark_order,
        results=results,
        timeout_seconds=args.verifier_timeout,
    )


if __name__ == "__main__":
    main()
