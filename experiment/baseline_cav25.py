from __future__ import annotations

import argparse
import json
import subprocess
from concurrent.futures import ThreadPoolExecutor
from dataclasses import dataclass
from pathlib import Path
from typing import Sequence

from cli import build_parser
from constants import (
    DEFAULT_BASELINE_CAV25_LOG_ROOT,
    DEFAULT_BASELINE_CAV25_OUTPUT_DIR,
    DEFAULT_CAV25_JAR,
)
from result_processing import (
    BASELINE_TOOL_SERIES,
    CsvColumn,
    plot_results as plot_raw_results,
    save_results_csv as save_raw_results_csv,
)
from process_monitor import MonitoredProcessTimeout, run_monitored
from steps import build_combos, prepare_runs
from verifier import ensure_verifier_binary, resolve_max_workers, run_verifier

TOOL_VERIFIER_RS = "verifier_rs"
TOOL_CAV25 = "CAV25"
TOOL_ORDER = {
    TOOL_CAV25: 0,
    TOOL_VERIFIER_RS: 1,
}
CAV25_RESULT_FILENAME = "cav_csob_result.txt"


@dataclass(kw_only=True)
class BaselineRunResult:
    num_session: int
    txs_per_session: int
    ops_per_tx: int
    read_percentage: float
    overlap_percentage: float
    tool_name: str
    elapsed_seconds: float | None
    memory_gb: float | None
    success: bool
    success_txs: int
    error: str | None = None
    sat_result: str | None = None


def parse_args() -> argparse.Namespace:
    parser = build_parser(
        description="Compare verifier_rs against the CAV25 baseline across workload sweeps."
    )
    for action in parser._actions:
        if "--use-extra-constraints" in action.option_strings:
            action.help = (
                "Ignored in this script; verifier_rs always uses "
                "--use-extra --extra-type write_id while comparing against CAV25."
            )
            break
    parser.set_defaults(
        output_dir=DEFAULT_BASELINE_CAV25_OUTPUT_DIR,
        log_root=DEFAULT_BASELINE_CAV25_LOG_ROOT,
    )
    parser.add_argument(
        "--cav25-jar",
        type=Path,
        default=DEFAULT_CAV25_JAR,
        help="Path to the CAV25 benchbase jar (default: %(default)s)",
    )
    args = parser.parse_args()
    args.use_extra_constraints = True
    args.workload_use_extra = True
    return args


def _combine_error(primary: str | None, secondary: str | None) -> str | None:
    if primary and secondary:
        return f"{primary}; {secondary}"
    return primary or secondary


def _read_success_txs(log_dir: Path) -> tuple[int, str | None]:
    history_path = log_dir / "history.log"
    try:
        with history_path.open("r") as handle:
            history = json.load(handle)
        return sum(1 for entry in history if entry.get("success")), None
    except Exception as exc:
        return 0, f"failed to read history: {exc}"


def _wrap_verifier_rs_result(result) -> BaselineRunResult:
    return BaselineRunResult(
        num_session=result.num_session,
        txs_per_session=result.txs_per_session,
        ops_per_tx=result.ops_per_tx,
        read_percentage=result.read_percentage,
        overlap_percentage=result.overlap_percentage,
        tool_name=TOOL_VERIFIER_RS,
        elapsed_seconds=result.elapsed_seconds,
        memory_gb=result.memory_gb,
        success=result.success,
        success_txs=result.success_txs,
        error=result.error,
        sat_result=result.sat_result,
    )


def run_verifier_rs_comparison(
    verifier_binary: Path,
    *,
    txs_per_session: int,
    num_session: int,
    ops_per_tx: int,
    read_percentage: float,
    overlap_percentage: float,
    log_dir: Path,
    timeout_seconds: int,
) -> BaselineRunResult:
    result = run_verifier(
        verifier_binary,
        txs_per_session=txs_per_session,
        num_session=num_session,
        ops_per_tx=ops_per_tx,
        read_percentage=read_percentage,
        overlap_percentage=overlap_percentage,
        log_dir=log_dir,
        use_shared_state=True,
        use_partial_eval=True,
        use_extra=True,
        timeout_seconds=timeout_seconds,
    )
    return _wrap_verifier_rs_result(result)


def _read_cav25_result(log_dir: Path) -> str | None:
    result_path = log_dir / CAV25_RESULT_FILENAME
    if not result_path.exists():
        return None
    try:
        content = result_path.read_text(encoding="utf-8").strip().lower()
    except OSError:
        return None
    try:
        result_path.unlink()
    except OSError:
        pass
    if content in {"sat", "unsat"}:
        return content
    return None


def run_cav25_baseline(
    cav25_jar: Path,
    *,
    txs_per_session: int,
    num_session: int,
    ops_per_tx: int,
    read_percentage: float,
    overlap_percentage: float,
    log_dir: Path,
    timeout_seconds: int,
) -> BaselineRunResult:
    print(
        f"[verifier] {TOOL_CAV25} run (sessions={num_session}, txs={txs_per_session}, "
        f"ops={ops_per_tx}, read_percentage={read_percentage}, "
        f"overlap_percentage={overlap_percentage}) for {log_dir}"
    )
    success_txs, history_error = _read_success_txs(log_dir)
    cmd = [
        "java",
        "-jar",
        str(cav25_jar),
        "--checker",
        "CSOB",
        "--history-dir",
        str(log_dir),
    ]
    process_result = None
    try:
        process_result = run_monitored(
            cmd,
            cwd=cav25_jar.parent,
            capture_output=True,
            text=True,
            timeout=timeout_seconds,
        )
        if process_result.returncode != 0:
            raise subprocess.CalledProcessError(
                process_result.returncode,
                cmd,
                output=process_result.stdout,
                stderr=process_result.stderr,
            )
    except MonitoredProcessTimeout as exc:
        return BaselineRunResult(
            num_session=num_session,
            txs_per_session=txs_per_session,
            ops_per_tx=ops_per_tx,
            read_percentage=read_percentage,
            overlap_percentage=overlap_percentage,
            tool_name=TOOL_CAV25,
            elapsed_seconds=None,
            memory_gb=exc.result.memory_gb,
            success=False,
            success_txs=success_txs,
            error=_combine_error(history_error, f"timeout after {timeout_seconds}s"),
            sat_result=None,
        )
    except subprocess.CalledProcessError as exc:
        print(f"[verifier] Process failed with {exc}")
        message = f"exit code {exc.returncode}"
        combined_output = "\n".join(
            part for part in ((exc.stdout or "").strip(), (exc.stderr or "").strip()) if part
        )
        if combined_output:
            message = f"{message}: {combined_output.splitlines()[-1]}"
        return BaselineRunResult(
            num_session=num_session,
            txs_per_session=txs_per_session,
            ops_per_tx=ops_per_tx,
            read_percentage=read_percentage,
            overlap_percentage=overlap_percentage,
            tool_name=TOOL_CAV25,
            elapsed_seconds=(
                process_result.elapsed_seconds if process_result is not None else None
            ),
            memory_gb=(
                process_result.memory_gb if process_result is not None else None
            ),
            success=False,
            success_txs=success_txs,
            error=_combine_error(history_error, message),
            sat_result=None,
        )

    sat_result = _read_cav25_result(log_dir)
    return BaselineRunResult(
        num_session=num_session,
        txs_per_session=txs_per_session,
        ops_per_tx=ops_per_tx,
        read_percentage=read_percentage,
        overlap_percentage=overlap_percentage,
        tool_name=TOOL_CAV25,
        elapsed_seconds=process_result.elapsed_seconds,
        memory_gb=process_result.memory_gb,
        success=True,
        success_txs=success_txs,
        error=history_error,
        sat_result=sat_result,
    )


def run_baseline_comparison(
    args,
    verifier_binary: Path,
    cav25_jar: Path,
    log_specs: list[tuple[int, int, int, float, float, list[Path]]],
) -> list[BaselineRunResult]:
    if args.max_verifier_workers is None or args.max_verifier_workers <= 0:
        max_workers = resolve_max_workers(args.max_verifier_workers)
    else:
        max_workers = args.max_verifier_workers

    results: list[BaselineRunResult] = []
    futures = []
    with ThreadPoolExecutor(max_workers=max_workers) as executor:
        for num_session, txs, ops_per_tx, read_percentage, overlap_percentage, run_dirs in log_specs:
            for run_idx, log_dir in enumerate(run_dirs, start=1):
                futures.append(
                    (
                        executor.submit(
                            run_cav25_baseline,
                            cav25_jar,
                            txs_per_session=txs,
                            num_session=num_session,
                            ops_per_tx=ops_per_tx,
                            read_percentage=read_percentage,
                            overlap_percentage=overlap_percentage,
                            log_dir=log_dir,
                            timeout_seconds=args.verifier_timeout,
                        ),
                        TOOL_CAV25,
                        run_idx,
                    )
                )
                futures.append(
                    (
                        executor.submit(
                            run_verifier_rs_comparison,
                            verifier_binary,
                            txs_per_session=txs,
                            num_session=num_session,
                            ops_per_tx=ops_per_tx,
                            read_percentage=read_percentage,
                            overlap_percentage=overlap_percentage,
                            log_dir=log_dir,
                            timeout_seconds=args.verifier_timeout,
                        ),
                        TOOL_VERIFIER_RS,
                        run_idx,
                    )
                )

        for fut, tool_name, run_idx in futures:
            result = fut.result()
            results.append(result)
            status = "success" if result.success else f"failed ({result.error})"
            elapsed_text = (
                f", elapsed={result.elapsed_seconds:.2f}s"
                if result.elapsed_seconds is not None
                else ""
            )
            memory_text = (
                f", memory={result.memory_gb:.3f}GB"
                if result.memory_gb is not None
                else ""
            )
            print(
                f"[repeat] run={run_idx}, tool={tool_name}, txs={result.txs_per_session}, "
                f"sessions={result.num_session}, ops={result.ops_per_tx}, "
                f"read_percentage={result.read_percentage}, "
                f"overlap_percentage={result.overlap_percentage}: {status}{elapsed_text}"
                f"{memory_text}"
            )
    return results


def plot_results(
    results: Sequence[BaselineRunResult],
    output_dir: Path,
    *,
    sweep_mode: str,
    timeout_seconds: int,
) -> None:
    plot_raw_results(
        results,
        output_dir,
        sweep_mode=sweep_mode,
        timeout_seconds=timeout_seconds,
        series=BASELINE_TOOL_SERIES,
        series_key=lambda result: result.tool_name,
        runtime_title="Runtime vs. workload size",
        memory_title="Peak memory vs. workload size",
        outcomes_title="CAV25 baseline comparison outcomes",
        series_legend_title="Tool",
    )


def _elapsed_csv(result: BaselineRunResult) -> str:
    return f"{result.elapsed_seconds:.4f}" if result.elapsed_seconds is not None else ""


def _memory_csv(result: BaselineRunResult) -> str:
    return f"{result.memory_gb:.4f}" if result.memory_gb is not None else ""


def save_results_csv(results: Sequence[BaselineRunResult], output_dir: Path) -> None:
    save_raw_results_csv(
        results,
        output_dir,
        columns=[
            CsvColumn("num_session", lambda r: r.num_session),
            CsvColumn("txs_per_session", lambda r: r.txs_per_session),
            CsvColumn("ops_per_tx", lambda r: r.ops_per_tx),
            CsvColumn("read_percentage", lambda r: r.read_percentage),
            CsvColumn("overlap_percentage", lambda r: r.overlap_percentage),
            CsvColumn("tool_name", lambda r: r.tool_name),
            CsvColumn("elapsed_seconds", _elapsed_csv),
            CsvColumn("memory_gb", _memory_csv),
            CsvColumn("success", lambda r: r.success),
            CsvColumn("success_txs", lambda r: r.success_txs),
            CsvColumn("error", lambda r: r.error),
            CsvColumn("sat_result", lambda r: r.sat_result),
        ],
    )


def main() -> None:
    args = parse_args()
    if args.repeats < 1:
        raise ValueError("repeats must be at least 1")

    output_dir = args.output_dir.resolve()
    output_dir.mkdir(parents=True, exist_ok=True)
    args.log_root = args.log_root.resolve()
    args.log_root.mkdir(parents=True, exist_ok=True)
    cav25_jar = args.cav25_jar.resolve()
    if not cav25_jar.exists():
        raise FileNotFoundError(f"CAV25 jar not found at {cav25_jar}")

    combos = build_combos(args)
    verifier_binary = ensure_verifier_binary(
        args.cargo_manifest,
        release=not args.debug_build,
        skip_build=args.skip_build,
        binary_name=args.verifier_binary_name,
    )

    log_specs = prepare_runs(args, combos)
    print("[workload] Finished")
    results = run_baseline_comparison(args, verifier_binary, cav25_jar, log_specs)
    print("[verifier] Finished")

    results.sort(
        key=lambda r: (
            r.num_session,
            r.txs_per_session,
            r.ops_per_tx,
            r.read_percentage,
            r.overlap_percentage,
            TOOL_ORDER[r.tool_name],
        )
    )

    save_results_csv(results, output_dir)
    plot_results(
        results,
        output_dir,
        sweep_mode=args.sweep_mode,
        timeout_seconds=args.verifier_timeout,
    )


if __name__ == "__main__":
    main()
