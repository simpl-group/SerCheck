from __future__ import annotations

import os
import signal
import subprocess
import sys
import tempfile
import time
from dataclasses import dataclass
from pathlib import Path
from typing import Sequence


@dataclass(frozen=True)
class MonitoredProcessResult:
    returncode: int
    elapsed_seconds: float
    memory_gb: float | None
    stdout: str | bytes | None = None
    stderr: str | bytes | None = None


class MonitoredProcessTimeout(Exception):
    def __init__(
        self,
        cmd: Sequence[str],
        timeout_seconds: int | float,
        result: MonitoredProcessResult,
    ) -> None:
        super().__init__(f"Command timed out after {timeout_seconds}s: {' '.join(cmd)}")
        self.cmd = cmd
        self.timeout_seconds = timeout_seconds
        self.result = result


def _returncode_from_wait_status(status: int) -> int:
    if os.WIFEXITED(status):
        return os.WEXITSTATUS(status)
    if os.WIFSIGNALED(status):
        return -os.WTERMSIG(status)
    return status


def _memory_gb_from_maxrss(maxrss: int) -> float | None:
    if maxrss <= 0:
        return None
    if sys.platform == "darwin":
        return maxrss / (1024 * 1024 * 1024)
    return maxrss / (1024 * 1024)


def _read_tempfile(handle, *, text: bool) -> str | bytes:
    handle.seek(0)
    data = handle.read()
    if text:
        return data.decode(errors="replace")
    return data


def run_monitored(
    cmd: Sequence[str],
    *,
    cwd: Path | str | None = None,
    timeout: int | float | None = None,
    capture_output: bool = False,
    text: bool = False,
) -> MonitoredProcessResult:
    stdout_handle = tempfile.TemporaryFile() if capture_output else None
    stderr_handle = tempfile.TemporaryFile() if capture_output else None
    started_at = time.perf_counter()
    proc = subprocess.Popen(
        list(cmd),
        cwd=cwd,
        stdout=stdout_handle if capture_output else None,
        stderr=stderr_handle if capture_output else None,
        start_new_session=True,
    )
    deadline = None if timeout is None else time.monotonic() + timeout
    usage = None
    timed_out = False

    try:
        while True:
            pid, status, usage = os.wait4(proc.pid, os.WNOHANG)
            if pid == proc.pid:
                break
            if deadline is not None and time.monotonic() >= deadline:
                timed_out = True
                try:
                    os.killpg(proc.pid, signal.SIGKILL)
                except ProcessLookupError:
                    pass
                except OSError:
                    try:
                        proc.kill()
                    except ProcessLookupError:
                        pass
                pid, status, usage = os.wait4(proc.pid, 0)
                break
            time.sleep(0.05)
    finally:
        elapsed = time.perf_counter() - started_at

    returncode = _returncode_from_wait_status(status)
    proc.returncode = returncode
    stdout = _read_tempfile(stdout_handle, text=text) if stdout_handle is not None else None
    stderr = _read_tempfile(stderr_handle, text=text) if stderr_handle is not None else None
    if stdout_handle is not None:
        stdout_handle.close()
    if stderr_handle is not None:
        stderr_handle.close()

    result = MonitoredProcessResult(
        returncode=returncode,
        elapsed_seconds=elapsed,
        memory_gb=_memory_gb_from_maxrss(usage.ru_maxrss) if usage is not None else None,
        stdout=stdout,
        stderr=stderr,
    )
    if timed_out:
        raise MonitoredProcessTimeout(cmd, timeout or 0, result)
    return result
