#!/usr/bin/env python3

from __future__ import annotations

import argparse
import csv
import os
import re
import subprocess
import sys
import tempfile
import time
from concurrent.futures import ThreadPoolExecutor, as_completed
from dataclasses import dataclass
from pathlib import Path

VERIFY_TIMEOUT_SECONDS = 600
RESULT_FILENAME = "verifier_result_extra0_ss1_pe1_nfs1.txt"
STATS_PATTERN = re.compile(
    r"decoded: sessions=(?P<sessions>\d+) transactions=(?P<transactions>\d+) events=(?P<events>\d+)"
)
ACCEPT_PATTERN = re.compile(r"accept:\s*(true|false)\s*$", re.IGNORECASE)


@dataclass(frozen=True)
class SweepCase:
    category: str
    format: str
    path: Path
    isolation_level: str


@dataclass(frozen=True)
class HistoryStats:
    session_count: int
    transaction_count: int
    event_count: int


@dataclass(frozen=True)
class ToolResult:
    result: str
    seconds: float | None


@dataclass(frozen=True)
class SweepRecord:
    category: str
    format: str
    history: str
    session_count: int
    transaction_count: int
    event_count: int
    verifier_rs_result: str
    verifier_rs_seconds: float | None
    veristrong_result: str
    veristrong_seconds: float | None


REPO_ROOT = Path(__file__).resolve().parents[1]
TABLE2_ROOT = REPO_ROOT / "VeriStrong" / "history" / "table2"
DEFAULT_OUTPUT = REPO_ROOT / "results" / "anomly" / "table2.csv"
HISTORY_CONVERTER_BINARY = REPO_ROOT / "history_converter" / "target" / "debug" / "history_converter"
VERIFIER_RS_BINARY = REPO_ROOT / "verifier_rs" / "target" / "debug" / "verifier_rs"
VERISTRONG_BINARY = (
    REPO_ROOT / "VeriStrong" / "precompiled" / "builddir-release-veristrong" / "checker"
)


def parse_args() -> argparse.Namespace:
    parser = argparse.ArgumentParser(
        description="Run verifier_rs and VeriStrong on VeriStrong table2 histories."
    )
    parser.add_argument(
        "--output",
        type=Path,
        default=DEFAULT_OUTPUT,
        help=f"CSV output path (default: {DEFAULT_OUTPUT})",
    )
    parser.add_argument(
        "--timeout-seconds",
        type=int,
        default=VERIFY_TIMEOUT_SECONDS,
        help=f"Per-tool timeout in seconds (default: {VERIFY_TIMEOUT_SECONDS})",
    )
    parser.add_argument(
        "--limit",
        type=int,
        default=None,
        help="Only run the first N sorted cases.",
    )
    parser.add_argument(
        "--max-workers",
        type=int,
        default=None,
        help="Maximum number of concurrent cases. Defaults to a conservative CPU-based value.",
    )
    return parser.parse_args()


def collect_cobra_history_dirs(root: Path) -> list[Path]:
    dirs: list[Path] = []
    for path in root.rglob("*"):
        if not path.is_dir():
            continue
        if any(child.is_file() and child.suffix == ".log" for child in path.iterdir()):
            dirs.append(path)
    return sorted(dirs)


def collect_history_bincode_files(root: Path) -> list[Path]:
    return sorted(path for path in root.rglob("history.bincode") if path.is_file())


def discover_cases() -> list[SweepCase]:
    cases: list[SweepCase] = []

    for path in collect_cobra_history_dirs(TABLE2_ROOT / "ser" / "cobra"):
        cases.append(
            SweepCase(
                category="ser/cobra",
                format="cobra",
                path=path,
                isolation_level="ser",
            )
        )

    for path in collect_history_bincode_files(TABLE2_ROOT / "ser" / "dbcop"):
        if "3_30_20_180" not in path.parts:
            continue
        cases.append(
            SweepCase(
                category="ser/dbcop",
                format="dbcop",
                path=path,
                isolation_level="ser",
            )
        )

    for path in collect_history_bincode_files(TABLE2_ROOT / "si" / "dbcop"):
        if "3_30_20_180" not in path.parts:
            continue
        cases.append(
            SweepCase(
                category="si/dbcop",
                format="dbcop",
                path=path,
                isolation_level="ser",
            )
        )

    for path in collect_history_bincode_files(TABLE2_ROOT / "si" / "polysi"):
        cases.append(
            SweepCase(
                category="si/polysi",
                format="dbcop",
                path=path,
                isolation_level="ser",
            )
        )

    return cases


def ensure_binary(path: Path, manifest_path: Path, bin_name: str) -> Path:
    if path.exists():
        return path

    subprocess.run(
        [
            "cargo",
            "build",
            "--manifest-path",
            str(manifest_path),
            "--bin",
            bin_name,
        ],
        cwd=REPO_ROOT,
        check=True,
    )
    if not path.exists():
        raise FileNotFoundError(f"failed to build {bin_name}: {path}")
    return path


def ensure_dependencies() -> tuple[Path, Path, Path]:
    history_converter = ensure_binary(
        HISTORY_CONVERTER_BINARY,
        REPO_ROOT / "history_converter" / "Cargo.toml",
        "history_converter",
    )
    verifier_rs = ensure_binary(
        VERIFIER_RS_BINARY,
        REPO_ROOT / "verifier_rs" / "Cargo.toml",
        "verifier_rs",
    )
    if not VERISTRONG_BINARY.exists():
        raise FileNotFoundError(f"missing VeriStrong checker binary: {VERISTRONG_BINARY}")
    return history_converter, verifier_rs, VERISTRONG_BINARY


def history_label(path: Path) -> str:
    relative = path.relative_to(TABLE2_ROOT).as_posix()
    suffix = "/history.bincode"
    if relative.endswith(suffix):
        return relative[: -len(suffix)]
    return relative


def slugify(value: str) -> str:
    return "".join(ch if ch.isalnum() else "_" for ch in value)


def parse_history_stats(output: str) -> HistoryStats:
    match = STATS_PATTERN.search(output)
    if match is None:
        raise RuntimeError(f"failed to parse history stats from output:\n{output}")
    return HistoryStats(
        session_count=int(match.group("sessions")),
        transaction_count=int(match.group("transactions")),
        event_count=int(match.group("events")),
    )


def run_history_converter(
    history_converter_binary: Path,
    case: SweepCase,
    workload_dir: Path,
    timeout_seconds: int,
) -> HistoryStats:
    # Table2 Cobra histories can contain non-unique values, so intentionally do
    # not pass history_converter's --unique-value flag here.
    completed = subprocess.run(
        [
            str(history_converter_binary),
            "--format",
            case.format,
            "--input",
            str(case.path),
            "--output-dir",
            str(workload_dir),
        ],
        cwd=REPO_ROOT,
        capture_output=True,
        text=True,
        timeout=timeout_seconds,
        check=False,
    )
    combined_output = completed.stdout + completed.stderr
    if completed.returncode != 0:
        raise RuntimeError(
            "history_converter failed for "
            f"{case.path} with code {completed.returncode}:\n{combined_output}"
        )
    return parse_history_stats(combined_output)


def run_verifier_rs(verifier_rs_binary: Path, workload_dir: Path, timeout_seconds: int) -> ToolResult:
    result_path = workload_dir / RESULT_FILENAME
    started_at = time.perf_counter()
    try:
        completed = subprocess.run(
            [
                str(verifier_rs_binary),
                "--log-dir",
                str(workload_dir),
                "--shared-states",
                "--partial-eval",
                "--no-final-state-check",
            ],
            cwd=REPO_ROOT,
            stdout=subprocess.DEVNULL,
            stderr=subprocess.DEVNULL,
            timeout=timeout_seconds,
            check=False,
        )
    except subprocess.TimeoutExpired:
        return ToolResult(result="timeout", seconds=None)

    elapsed = time.perf_counter() - started_at
    if completed.returncode != 0:
        raise RuntimeError(
            f"verifier_rs failed for {workload_dir} with code {completed.returncode}"
        )
    if not result_path.exists():
        raise RuntimeError(f"verifier_rs did not write {result_path}")

    result = result_path.read_text(encoding="utf-8").strip()
    if result not in {"sat", "unsat"}:
        raise RuntimeError(f"unexpected verifier_rs result {result!r} in {result_path}")
    return ToolResult(result=result, seconds=elapsed)


def parse_veristrong_result(stdout: str, stderr: str) -> str | None:
    for line in reversed((stdout + "\n" + stderr).splitlines()):
        match = ACCEPT_PATTERN.search(line.strip())
        if match is None:
            continue
        return "sat" if match.group(1).lower() == "true" else "unsat"
    return None


def run_veristrong(veristrong_binary: Path, case: SweepCase, timeout_seconds: int) -> ToolResult:
    started_at = time.perf_counter()
    try:
        completed = subprocess.run(
            [
                str(veristrong_binary),
                str(case.path),
                "--history-type",
                case.format,
                "--pruning",
                "fast",
                "--isolation-level",
                case.isolation_level,
            ],
            cwd=REPO_ROOT,
            capture_output=True,
            text=True,
            timeout=timeout_seconds,
            check=False,
        )
    except subprocess.TimeoutExpired:
        return ToolResult(result="timeout", seconds=None)

    elapsed = time.perf_counter() - started_at
    result = parse_veristrong_result(completed.stdout, completed.stderr)
    if result is not None:
        return ToolResult(result=result, seconds=elapsed)

    combined_output = completed.stdout + completed.stderr
    raise RuntimeError(
        "VeriStrong failed for "
        f"{case.path} with code {completed.returncode}:\n{combined_output}"
    )


def format_seconds(seconds: float | None) -> str:
    if seconds is None:
        return "Timeout"
    return f"{seconds:.3f}"


def run_case(
    history_converter_binary: Path,
    verifier_rs_binary: Path,
    veristrong_binary: Path,
    case: SweepCase,
    workload_dir: Path,
    timeout_seconds: int,
) -> SweepRecord:
    stats = run_history_converter(history_converter_binary, case, workload_dir, timeout_seconds)
    verifier_rs_result = run_verifier_rs(verifier_rs_binary, workload_dir, timeout_seconds)
    veristrong_result = run_veristrong(veristrong_binary, case, timeout_seconds)

    return SweepRecord(
        category=case.category,
        format=case.format,
        history=history_label(case.path),
        session_count=stats.session_count,
        transaction_count=stats.transaction_count,
        event_count=stats.event_count,
        verifier_rs_result=verifier_rs_result.result,
        verifier_rs_seconds=verifier_rs_result.seconds,
        veristrong_result=veristrong_result.result,
        veristrong_seconds=veristrong_result.seconds,
    )


def resolve_max_workers(requested_workers: int | None, case_count: int) -> int:
    if case_count <= 1:
        return 1
    if requested_workers is not None:
        if requested_workers < 1:
            raise ValueError("max_workers must be at least 1")
        return min(requested_workers, case_count)

    detected_cpus = os.cpu_count() or 1
    return min(case_count, max(1, min(32, detected_cpus)))


def run_cases(
    history_converter_binary: Path,
    verifier_rs_binary: Path,
    veristrong_binary: Path,
    cases: list[SweepCase],
    timeout_seconds: int,
    max_workers: int,
) -> list[SweepRecord]:
    if not cases:
        return []

    records_by_index: dict[int, SweepRecord] = {}
    with tempfile.TemporaryDirectory(prefix="veristrong_table2_") as temp_root_str:
        temp_root = Path(temp_root_str)
        with ThreadPoolExecutor(max_workers=max_workers) as executor:
            future_map = {}
            for index, case in enumerate(cases, start=1):
                label = history_label(case.path)
                workload_dir = temp_root / f"{index:04d}_{slugify(label)}"
                future = executor.submit(
                    run_case,
                    history_converter_binary,
                    verifier_rs_binary,
                    veristrong_binary,
                    case,
                    workload_dir,
                    timeout_seconds,
                )
                future_map[future] = (index, label)

            for future in as_completed(future_map):
                index, label = future_map[future]
                record = future.result()
                records_by_index[index] = record
                print(
                    f"[{index}/{len(cases)}] {record.category} {label}",
                    file=sys.stderr,
                )
                print(
                    "    "
                    f"stats=s{record.session_count}/t{record.transaction_count}/e{record.event_count} "
                    f"verifier_rs={record.verifier_rs_result}/{format_seconds(record.verifier_rs_seconds)} "
                    f"veristrong={record.veristrong_result}/{format_seconds(record.veristrong_seconds)}",
                    file=sys.stderr,
                )

    return [records_by_index[index] for index in sorted(records_by_index)]


def write_records_csv(output_path: Path, records: list[SweepRecord]) -> None:
    output_path.parent.mkdir(parents=True, exist_ok=True)
    with output_path.open("w", encoding="utf-8", newline="") as handle:
        writer = csv.writer(handle)
        writer.writerow(
            [
                "category",
                "format",
                "session_count",
                "transaction_count",
                "event_count",
                "verifier_rs_result",
                "verifier_rs_seconds",
                "veristrong_result",
                "veristrong_seconds",
                "history",
            ]
        )
        for record in records:
            writer.writerow(
                [
                    record.category,
                    record.format,
                    record.session_count,
                    record.transaction_count,
                    record.event_count,
                    record.verifier_rs_result,
                    format_seconds(record.verifier_rs_seconds),
                    record.veristrong_result,
                    format_seconds(record.veristrong_seconds),
                    record.history,
                ]
            )


def main() -> int:
    args = parse_args()
    history_converter_binary, verifier_rs_binary, veristrong_binary = ensure_dependencies()
    cases = discover_cases()
    if args.limit is not None:
        cases = cases[: args.limit]

    max_workers = resolve_max_workers(args.max_workers, len(cases))
    print(
        f"discovered {len(cases)} case(s); running with {max_workers} worker(s)",
        file=sys.stderr,
    )
    try:
        records = run_cases(
            history_converter_binary,
            verifier_rs_binary,
            veristrong_binary,
            cases,
            args.timeout_seconds,
            max_workers,
        )
    except Exception as exc:
        print(f"failed: {exc}", file=sys.stderr)
        raise

    write_records_csv(args.output, records)
    print(f"wrote {args.output}", file=sys.stderr)
    return 0


if __name__ == "__main__":
    main()
