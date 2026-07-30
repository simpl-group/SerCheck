import shutil
import subprocess
import sys
from pathlib import Path
from typing import List


def build_txs_values(min_txs: int, max_txs: int, step: int) -> List[int]:
    if min_txs <= 0 or max_txs <= 0:
        raise ValueError("txs_per_session bounds must be positive integers")
    if min_txs > max_txs:
        raise ValueError("Minimum txs_per_session cannot exceed maximum")
    if step <= 0:
        raise ValueError("txs_per_session step must be positive")
    values = list(range(min_txs, max_txs + 1, step))
    if values[-1] != max_txs:
        values.append(max_txs)
    return values


def build_session_values(min_sessions: int, max_sessions: int, step: int) -> List[int]:
    if min_sessions <= 0 or max_sessions <= 0:
        raise ValueError("num_session bounds must be positive integers")
    if min_sessions > max_sessions:
        raise ValueError("Minimum num_session cannot exceed maximum")
    if step <= 0:
        raise ValueError("num_session step must be positive")
    values = list(range(min_sessions, max_sessions + 1, step))
    if values[-1] != max_sessions:
        values.append(max_sessions)
    return values


def build_ops_values(min_ops: int, max_ops: int, step: int) -> List[int]:
    if min_ops <= 0 or max_ops <= 0:
        raise ValueError("ops_per_tx bounds must be positive integers")
    if min_ops > max_ops:
        raise ValueError("Minimum ops_per_tx cannot exceed maximum")
    if step <= 0:
        raise ValueError("ops_per_tx step must be positive")
    values = list(range(min_ops, max_ops + 1, step))
    if values[-1] != max_ops:
        values.append(max_ops)
    return values


def build_read_percentage_values(step: int) -> List[int]:
    if step <= 0:
        raise ValueError("read percentage step must be positive")
    values = list(range(0, 101, step))
    if values[-1] != 100:
        values.append(100)
    return values


def build_overlap_percentage_values(step: int) -> List[int]:
    if step <= 0:
        raise ValueError("overlap percentage step must be positive")
    values = list(range(0, 101, step))
    if values[-1] != 100:
        values.append(100)
    return values


def generate_workload(
    workload_entry: Path,
    *,
    txs_per_session: int,
    num_session: int,
    ops_per_tx: int,
    read_percentage: float,
    overlap_percentage: float,
    log_dir: Path,
    use_extra: bool = False,
    table_suffix: str = "",
) -> None:
    workload_entry = workload_entry.resolve()
    if not workload_entry.exists():
        raise FileNotFoundError(f"Workload entry {workload_entry} does not exist")
    log_dir.parent.mkdir(parents=True, exist_ok=True)

    cmd: List[str] = [
        sys.executable,
        str(workload_entry),
        "--txs-per-session",
        str(txs_per_session),
        "--num-session",
        str(num_session),
        "--log-dir",
        str(log_dir),
        "--ops-per-tx",
        str(ops_per_tx),
        "--read-percentage",
        str(read_percentage),
        "--overlap-percentage",
        str(overlap_percentage),
    ]
    cmd.append("--use-extra" if use_extra else "--no-use-extra")
    if table_suffix:
        cmd.extend(["--table-suffix", table_suffix])
    print(
        f"[workload] Generating logs at {log_dir} with txs_per_session={txs_per_session}, "
        f"num_session={num_session}, ops_per_tx={ops_per_tx}, read_percentage={read_percentage}, "
        f"overlap_percentage={overlap_percentage}, "
        f"use_extra={use_extra}, table_suffix={table_suffix or 'empty'}"
    )
    subprocess.run(cmd, check=True)


def reset_dir(path: Path) -> None:
    if path.exists():
        shutil.rmtree(path)
    path.mkdir(parents=True, exist_ok=True)
