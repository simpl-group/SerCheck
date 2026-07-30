import json
import os
import subprocess
import sys
from pathlib import Path
from typing import List

from models import RunResult
from process_monitor import MonitoredProcessTimeout, run_monitored


def ensure_verifier_binary(
    manifest_path: Path,
    *,
    release: bool,
    skip_build: bool,
    binary_name: str,
) -> Path:
    profile = "release" if release else "debug"
    manifest_path = manifest_path.resolve()
    crate_dir = manifest_path.parent
    skip_build = skip_build or os.environ.get("ISO_CHECKER_SKIP_BUILD", "").lower() in {
        "1",
        "true",
        "yes",
    }
    if not skip_build:
        cmd = ["cargo", "build", "--manifest-path", str(manifest_path)]
        if release:
            cmd.insert(2, "--release")
        print(f"[build] Running {' '.join(cmd)}")
        subprocess.run(cmd, check=True)
    binary = crate_dir / "target" / profile / binary_name
    if sys.platform.startswith("win"):
        binary = binary.with_suffix(".exe")
    if not binary.exists():
        raise FileNotFoundError(
            f"Verifier binary not found at {binary}. Did the build succeed?"
        )
    return binary


def run_verifier(
    binary: Path,
    *,
    txs_per_session: int,
    num_session: int,
    ops_per_tx: int,
    read_percentage: float,
    overlap_percentage: float,
    log_dir: Path,
    use_shared_state: bool,
    use_partial_eval: bool,
    use_extra: bool,
    timeout_seconds: int,
) -> RunResult:
    cmd: List[str] = [str(binary), "--log-dir", str(log_dir)]
    if use_extra:
        cmd.extend(["--use-extra", "--extra-type", "write_id"])
    if use_shared_state:
        cmd.append("--shared-states")
    if use_partial_eval:
        cmd.append("--partial-eval")

    label_bits = []
    if use_shared_state:
        label_bits.append("SharedStates")
    if use_partial_eval:
        label_bits.append("PartialEval")
    if not label_bits:
        label_bits.append("None")
    label = "+".join(label_bits)
    print(
        f"[verifier] {label} run (sessions={num_session}, txs={txs_per_session}, "
        f"ops={ops_per_tx}, read_percentage={read_percentage}, "
        f"overlap_percentage={overlap_percentage}) for {log_dir}"
    )
    success_txs = 0
    history_error: str | None = None
    history_path = log_dir / "history.log"
    try:
        with history_path.open("r") as handle:
            history = json.load(handle)
        success_txs = sum(1 for entry in history if entry.get("success"))
    except Exception as exc:
        history_error = f"failed to read history: {exc}"
    process_result = None
    try:
        process_result = run_monitored(cmd, timeout=timeout_seconds)
        if process_result.returncode != 0:
            raise subprocess.CalledProcessError(process_result.returncode, cmd)
        sat_result = _read_sat_result_file(
            log_dir, use_extra=use_extra, use_shared_state=use_shared_state, use_partial_eval=use_partial_eval
        )
        return RunResult(
            num_session=num_session,
            txs_per_session=txs_per_session,
            ops_per_tx=ops_per_tx,
            read_percentage=read_percentage,
            overlap_percentage=overlap_percentage,
            use_shared_state=use_shared_state,
            use_partial_eval=use_partial_eval,
            elapsed_seconds=process_result.elapsed_seconds,
            memory_gb=process_result.memory_gb,
            success=True,
            success_txs=success_txs,
            error=history_error,
            sat_result=sat_result,
        )
    except MonitoredProcessTimeout as exc:
        error = f"timeout after {timeout_seconds}s"
        if history_error:
            error = f"{history_error}; {error}"
        return RunResult(
            num_session=num_session,
            txs_per_session=txs_per_session,
            ops_per_tx=ops_per_tx,
            read_percentage=read_percentage,
            overlap_percentage=overlap_percentage,
            use_shared_state=use_shared_state,
            use_partial_eval=use_partial_eval,
            elapsed_seconds=None,
            memory_gb=exc.result.memory_gb,
            success=False,
            success_txs=success_txs,
            error=error,
            sat_result=None,
        )
    except subprocess.CalledProcessError as exc:
        print(f"[verifier] Process failed with {exc}")
        error = f"exit code {exc.returncode}"
        if history_error:
            error = f"{history_error}; {error}"
        return RunResult(
            num_session=num_session,
            txs_per_session=txs_per_session,
            ops_per_tx=ops_per_tx,
            read_percentage=read_percentage,
            overlap_percentage=overlap_percentage,
            use_shared_state=use_shared_state,
            use_partial_eval=use_partial_eval,
            elapsed_seconds=(
                process_result.elapsed_seconds if process_result is not None else None
            ),
            memory_gb=(
                process_result.memory_gb if process_result is not None else None
            ),
            success=False,
            success_txs=success_txs,
            error=error,
            sat_result=None,
        )


def _result_filename(*, use_extra: bool, use_shared_state: bool, use_partial_eval: bool) -> str:
    return f"verifier_result_extra{int(use_extra)}_ss{int(use_shared_state)}_pe{int(use_partial_eval)}_nfs0.txt"


def _read_sat_result_file(
    log_dir: Path, *, use_extra: bool, use_shared_state: bool, use_partial_eval: bool
) -> str | None:
    result_path = log_dir / _result_filename(
        use_extra=use_extra, use_shared_state=use_shared_state, use_partial_eval=use_partial_eval
    )
    if not result_path.exists():
        return None
    try:
        content = result_path.read_text().strip().lower()
    except OSError:
        return None
    try:
        result_path.unlink()
    except OSError:
        pass
    if content in {"sat", "unsat", "unknown"}:
        return content
    return None


def resolve_max_workers(max_verifier_workers: int | None) -> int:
    if max_verifier_workers is None or max_verifier_workers <= 0:
        cpu_count = os.cpu_count() or 1
        return min(32, cpu_count * 2)
    return max_verifier_workers
