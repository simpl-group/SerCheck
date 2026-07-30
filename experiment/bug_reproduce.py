from __future__ import annotations

import argparse
import subprocess
import sys
import time
from dataclasses import dataclass
from pathlib import Path
from typing import Iterable

try:
    from .constants import DEFAULT_CARGO_MANIFEST, DEFAULT_TIMEOUT, DEFAULT_VERIFIER_BINARY
    from .verifier import ensure_verifier_binary
except ImportError:
    from constants import DEFAULT_CARGO_MANIFEST, DEFAULT_TIMEOUT, DEFAULT_VERIFIER_BINARY
    from verifier import ensure_verifier_binary


REPO_ROOT = Path(__file__).resolve().parent.parent
BUG_LOG_ROOTS = {
    "troc": REPO_ROOT / "reproduce" / "troc" / "logs",
    "fucci": REPO_ROOT / "reproduce" / "fucci" / "logs",
    "txcheck": REPO_ROOT / "reproduce" / "txcheck" / "logs",
    "dt2": REPO_ROOT / "reproduce" / "dt2" / "logs",
}
# isolation bugs with supported SQL features
BUG_CASES = {
    "mariadb32898",
    "mariadb33802",
    "mariadb34106",
    "mariadb34108",
    "mysql113228",
    "tidb48960",
    "mariadb26642",
    "mariadb26643",
    "mariadb26671",
    "mariadb27992",
    "mysql104833",
    "mysql104986",
    "mysql105030",
    "mysql105670",
    "tidb28212",
    "tidb30239",
    "tidb30361",
    "mysql106629",
    "mariadb27922",
    "tidb33315",
}


@dataclass(frozen=True)
class BugCase:
    suite: str
    log_dir: Path

    @property
    def name(self) -> str:
        return self.log_dir.name

    @property
    def has_final_state(self) -> bool:
        return (self.log_dir / "final.json").exists()


@dataclass
class CaseResult:
    case: BugCase
    status: str
    elapsed_seconds: float | None
    error: str | None = None


def build_parser() -> argparse.ArgumentParser:
    parser = argparse.ArgumentParser(
        description=(
            "Run verifier_rs on bug reproduction logs under reproduce/troc/logs, "
            "reproduce/fucci/logs, reproduce/txcheck/logs, and reproduce/dt2/logs."
        )
    )
    parser.add_argument(
        "--suite",
        choices=sorted(BUG_LOG_ROOTS),
        action="append",
        dest="suites",
        help="Restrict to one or more suites. Defaults to all known suites.",
    )
    parser.add_argument(
        "--case",
        action="append",
        dest="case_filters",
        help="Restrict to case names containing this substring. Repeat to add more filters.",
    )
    parser.add_argument(
        "--timeout-seconds",
        type=int,
        default=DEFAULT_TIMEOUT,
        help="Timeout for each verifier run in seconds (default: %(default)s).",
    )
    parser.add_argument(
        "--cargo-manifest",
        type=Path,
        default=DEFAULT_CARGO_MANIFEST,
        help="Path to verifier_rs Cargo manifest (default: %(default)s).",
    )
    parser.add_argument(
        "--verifier-binary-name",
        default=DEFAULT_VERIFIER_BINARY,
        help="Verifier binary name inside Cargo target dir (default: %(default)s).",
    )
    parser.add_argument(
        "--skip-build",
        action="store_true",
        help="Assume verifier_rs is already built and skip cargo build.",
    )
    parser.add_argument(
        "--debug-build",
        action="store_true",
        help="Use the debug build of verifier_rs instead of the release build.",
    )
    parser.add_argument(
        "--trace",
        action="store_true",
        help="Pass -t to verifier_rs to print a satisfying trace when one exists.",
    )
    parser.add_argument(
        "--fail-fast",
        action="store_true",
        help="Stop after the first verifier failure.",
    )
    return parser


def discover_cases(suites: Iterable[str], case_filters: list[str] | None) -> list[BugCase]:
    filters = [item.lower() for item in case_filters or []]
    cases: list[BugCase] = []
    for suite in suites:
        root = BUG_LOG_ROOTS[suite]
        if not root.exists():
            raise FileNotFoundError(f"Bug log root does not exist: {root}")
        for path in sorted(root.iterdir()):
            if not path.is_dir():
                continue
            if path.name not in BUG_CASES:
                continue
            if not (path / "history.log").exists():
                continue
            if filters and not any(token in path.name.lower() for token in filters):
                continue
            cases.append(BugCase(suite=suite, log_dir=path))
    return cases


def result_filename(*, no_final_state_check: bool) -> str:
    return f"verifier_result_extra0_ss1_pe1_nfs{int(no_final_state_check)}.txt"


def result_path(log_dir: Path, *, no_final_state_check: bool) -> Path:
    return log_dir / result_filename(no_final_state_check=no_final_state_check)


def read_result(log_dir: Path, *, no_final_state_check: bool) -> str | None:
    path = result_path(log_dir, no_final_state_check=no_final_state_check)
    if not path.exists():
        return None
    try:
        value = path.read_text(encoding="utf-8").strip().lower()
    except OSError:
        return None
    if value in {"sat", "unsat", "unknown"}:
        return value
    return None


def shorten_output(stdout: str, stderr: str, limit: int = 400) -> str:
    text = (stdout + "\n" + stderr).strip()
    if not text:
        return "no verifier output"
    compact = " ".join(text.split())
    if len(compact) <= limit:
        return compact
    return compact[: limit - 3] + "..."


def run_case(binary: Path, case: BugCase, *, timeout_seconds: int, trace: bool) -> CaseResult:
    no_final_state_check = not case.has_final_state
    cmd = [
        str(binary),
        "--log-dir",
        str(case.log_dir),
        "-p",
        "-s",
    ]
    if no_final_state_check:
        cmd.append("--no-final-state-check")
    if trace:
        cmd.append("-t")

    started = time.perf_counter()
    try:
        completed = subprocess.run(
            cmd,
            cwd=REPO_ROOT,
            capture_output=True,
            text=True,
            timeout=timeout_seconds,
            check=False,
        )
    except subprocess.TimeoutExpired:
        return CaseResult(case=case, status="timeout", elapsed_seconds=None, error=f"timeout after {timeout_seconds}s")

    elapsed = time.perf_counter() - started
    status = read_result(case.log_dir, no_final_state_check=no_final_state_check)
    if completed.returncode == 0 and status is not None:
        return CaseResult(case=case, status=status, elapsed_seconds=elapsed)

    error = shorten_output(completed.stdout, completed.stderr)
    if completed.returncode != 0:
        error = f"exit code {completed.returncode}: {error}"
    elif status is None:
        error = (
            f"missing {result_filename(no_final_state_check=no_final_state_check)}: {error}"
        )
    return CaseResult(case=case, status="error", elapsed_seconds=elapsed, error=error)


def print_result(result: CaseResult) -> None:
    elapsed = "timeout" if result.elapsed_seconds is None else f"{result.elapsed_seconds:.2f}s"
    prefix = f"[{result.case.suite}/{result.case.name}]"
    if result.status in {"sat", "unsat", "unknown"}:
        print(f"{prefix} {result.status} ({elapsed})")
        return
    if result.status == "timeout":
        print(f"{prefix} timeout")
        return
    print(f"{prefix} error ({elapsed}) {result.error}")


def print_summary(results: list[CaseResult]) -> None:
    counts: dict[str, int] = {}
    for result in results:
        counts[result.status] = counts.get(result.status, 0) + 1
    total = len(results)
    parts = [f"total={total}"]
    for key in ("sat", "unsat", "unknown", "timeout", "error"):
        if counts.get(key):
            parts.append(f"{key}={counts[key]}")
    print("Summary:", ", ".join(parts))


def main() -> int:
    args = build_parser().parse_args()
    suites = args.suites or sorted(BUG_LOG_ROOTS)
    cases = discover_cases(suites, args.case_filters)
    if not cases:
        print("No matching bug log directories found.", file=sys.stderr)
        return 1

    verifier_binary = ensure_verifier_binary(
        args.cargo_manifest,
        release=not args.debug_build,
        skip_build=args.skip_build,
        binary_name=args.verifier_binary_name,
    )

    results: list[CaseResult] = []
    for case in cases:
        result = run_case(
            verifier_binary,
            case,
            timeout_seconds=args.timeout_seconds,
            trace=args.trace,
        )
        results.append(result)
        print_result(result)
        if args.fail_fast and result.status in {"error", "timeout"}:
            break

    print_summary(results)
    return 0 if all(result.status in {"sat", "unsat", "unknown"} for result in results) else 1


if __name__ == "__main__":
    raise SystemExit(main())
