from __future__ import annotations

from concurrent.futures import ThreadPoolExecutor
from pathlib import Path
from typing import List, Tuple

from constants import DEFAULT_OVERLAP_PERCENTAGE
from db_utils import get_max_connections
from models import RunResult
from verifier import resolve_max_workers, run_verifier
from workload import (
    build_overlap_percentage_values,
    build_ops_values,
    build_read_percentage_values,
    build_session_values,
    build_txs_values,
    generate_workload,
    reset_dir,
)

Combo = Tuple[int, int, int, float, float]
LogSpec = Tuple[int, int, int, float, float, List[Path]]
ARG_COMBOS = [(True, True), (True, False), (False, True), (False, False)]
FULL_MODE_ARG_COMBOS = [(True, True)]


def build_combos(args) -> List[Combo]:
    if args.sweep_mode == "sessions":
        session_values = build_session_values(
            args.min_num_session, args.max_num_session, args.num_session_step
        )
        return [
            (
                args.txs_per_session,
                num_session,
                args.ops_per_tx,
                args.read_percentage,
                args.overlap_percentage,
            )
            for num_session in session_values
        ]
    if args.sweep_mode == "ops":
        ops_values = build_ops_values(args.min_ops_per_tx, args.max_ops_per_tx, args.ops_step)
        return [
            (
                args.txs_per_session,
                args.num_session,
                ops_per_tx,
                args.read_percentage,
                args.overlap_percentage,
            )
            for ops_per_tx in ops_values
        ]
    if args.sweep_mode == "read-percentage":
        read_percentages = build_read_percentage_values(args.read_percentage_step)
        return [
            (
                args.txs_per_session,
                args.num_session,
                args.ops_per_tx,
                read_percentage,
                args.overlap_percentage,
            )
            for read_percentage in read_percentages
        ]
    if args.sweep_mode == "overlap-percentage":
        overlap_percentages = build_overlap_percentage_values(args.overlap_percentage_step)
        return [
            (
                args.txs_per_session,
                args.num_session,
                args.ops_per_tx,
                args.read_percentage,
                overlap_percentage,
            )
            for overlap_percentage in overlap_percentages
        ]
    txs_values = build_txs_values(args.min_txs_per_session, args.max_txs_per_session, args.txs_step)
    return [
        (txs, args.num_session, args.ops_per_tx, args.read_percentage, args.overlap_percentage)
        for txs in txs_values
    ]


def resolve_workload_workers(combos: List[Combo]) -> int:
    if not combos:
        return 1
    try:
        from config.workload_config import load_workload_config
        db = str(load_workload_config().get("db", "postgres")).strip().lower()
    except Exception:
        try:
            project_root = Path(__file__).resolve().parents[1]
            import sys
            sys.path.append(str(project_root))
            from config.workload_config import load_workload_config
            db = str(load_workload_config().get("db", "postgres")).strip().lower()
        except Exception as exc:
            print(f"[workload] Unable to read workload config: {exc}")
            return 1
    max_sessions = max(num_session for _, num_session, _, _, _ in combos)
    max_connections = get_max_connections(db)
    if max_connections <= 0:
        return 1
    # -5 to reserve some space for other connections
    return max(1, (max_connections - 5) // max_sessions)


def _read_percentage_tag(read_percentage: float) -> str:
    return f"{read_percentage:g}".replace(".", "p")


def _base_log_dir(
    log_root: Path,
    *,
    num_session: int,
    txs: int,
    ops_per_tx: int,
    read_percentage: float,
    overlap_percentage: float,
) -> Path:
    return (
        log_root
        / (
            f"sessions_{num_session}_txs_{txs}_ops_{ops_per_tx}"
            f"_readpct_{_read_percentage_tag(read_percentage)}"
            f"_overlappct_{_read_percentage_tag(overlap_percentage)}"
        )
    )


def _legacy_base_log_dir(
    log_root: Path,
    *,
    num_session: int,
    txs: int,
    ops_per_tx: int,
    read_percentage: float,
) -> Path:
    return (
        log_root
        / f"sessions_{num_session}_txs_{txs}_ops_{ops_per_tx}_readpct_{_read_percentage_tag(read_percentage)}"
    )


def prepare_runs(
    args, combos: List[Combo]
) -> List[LogSpec]:
    log_specs: List[LogSpec] = []
    futures = []
    max_workers = resolve_workload_workers(combos)
    use_extra = getattr(args, "workload_use_extra", getattr(args, "use_extra_constraints", False))
    print(f"[workload] Using {max_workers} workers for workload generation")

    def _table_suffix(combo_idx: int, run_idx: int) -> str:
        return f"_{combo_idx}_{run_idx}"

    with ThreadPoolExecutor(max_workers=max_workers) as executor:
        for combo_idx, combo in enumerate(combos, start=1):
            txs, num_session, ops_per_tx, read_percentage, overlap_percentage = combo
            base_dir = _base_log_dir(
                args.log_root,
                num_session=num_session,
                txs=txs,
                ops_per_tx=ops_per_tx,
                read_percentage=read_percentage,
                overlap_percentage=overlap_percentage,
            )
            reset_dir(base_dir)

            run_dirs: List[Path] = []
            for run_idx in range(1, args.repeats + 1):
                run_dir = base_dir / f"run_{run_idx}"
                futures.append(
                    executor.submit(
                        generate_workload,
                        args.workload_entry,
                        txs_per_session=txs,
                        num_session=num_session,
                        ops_per_tx=ops_per_tx,
                        read_percentage=read_percentage,
                        overlap_percentage=overlap_percentage,
                        log_dir=run_dir,
                        use_extra=use_extra,
                        table_suffix=_table_suffix(combo_idx, run_idx),
                    )
                )
                run_dirs.append(run_dir)

            log_specs.append(
                (num_session, txs, ops_per_tx, read_percentage, overlap_percentage, run_dirs)
            )

        for fut in futures:
            fut.result()
    return log_specs


def build_log_specs(
    args, combos: List[Combo]
) -> List[LogSpec]:
    log_specs: List[LogSpec] = []
    for txs, num_session, ops_per_tx, read_percentage, overlap_percentage in combos:
        base_dir = _base_log_dir(
            args.log_root,
            num_session=num_session,
            txs=txs,
            ops_per_tx=ops_per_tx,
            read_percentage=read_percentage,
            overlap_percentage=overlap_percentage,
        )
        if (
            not base_dir.exists()
            and overlap_percentage == DEFAULT_OVERLAP_PERCENTAGE
        ):
            base_dir = _legacy_base_log_dir(
                args.log_root,
                num_session=num_session,
                txs=txs,
                ops_per_tx=ops_per_tx,
                read_percentage=read_percentage,
            )
        run_dirs = [base_dir / f"run_{idx}" for idx in range(1, args.repeats + 1)]
        missing = [str(path) for path in run_dirs if not path.exists()]
        if missing:
            missing_text = "\n".join(missing)
            raise ValueError(f"Missing workload logs:\n{missing_text}")
        log_specs.append(
            (num_session, txs, ops_per_tx, read_percentage, overlap_percentage, run_dirs)
        )
    return log_specs


def run_verifiers(
    args, verifier_binary: Path, log_specs: List[LogSpec]
) -> List[RunResult]:
    if args.max_verifier_workers is None or args.max_verifier_workers <= 0:
        max_workers = resolve_max_workers(args.max_verifier_workers)
    else:
        max_workers = args.max_verifier_workers

    results: List[RunResult] = []
    futures = []
    arg_combos = FULL_MODE_ARG_COMBOS if args.only_full_mode else ARG_COMBOS
    with ThreadPoolExecutor(max_workers=max_workers) as executor:
        for num_session, txs, ops_per_tx, read_percentage, overlap_percentage, run_dirs in log_specs:
            for use_shared_state, use_partial_eval in arg_combos:
                for run_idx, log_dir in enumerate(run_dirs, start=1):
                    fut = executor.submit(
                        run_verifier,
                        verifier_binary,
                        txs_per_session=txs,
                        num_session=num_session,
                        ops_per_tx=ops_per_tx,
                        read_percentage=read_percentage,
                        overlap_percentage=overlap_percentage,
                        log_dir=log_dir,
                        use_shared_state=use_shared_state,
                        use_partial_eval=use_partial_eval,
                        use_extra=args.use_extra_constraints,
                        timeout_seconds=args.verifier_timeout,
                    )
                    futures.append((fut, run_idx, log_dir))

        for fut, run_idx, log_dir in futures:
            result = fut.result()
            results.append(result)
            status = "success" if result.success else f"failed ({result.error})"
            elapsed_text = (
                f", elapsed={result.elapsed_seconds:.2f}s" if result.elapsed_seconds is not None else ""
            )
            print(
                f"[repeat] run={run_idx}, txs={result.txs_per_session}, sessions={result.num_session}, "
                f"ops={result.ops_per_tx}, read_percentage={result.read_percentage}, "
                f"overlap_percentage={result.overlap_percentage}, "
                f"use_shared_state={result.use_shared_state}, use_partial_eval={result.use_partial_eval}: "
                f"{status}{elapsed_text}"
            )

    return results


def collect_log_specs(log_root: Path) -> List[LogSpec]:
    specs: List[LogSpec] = []
    if not log_root.exists():
        return specs

    for base_dir in sorted(p for p in log_root.iterdir() if p.is_dir()):
        parts = base_dir.name.split("_")
        if len(parts) < 2 or len(parts) % 2 != 0:
            continue
        values: dict[str, str] = {}
        for key, value in zip(parts[0::2], parts[1::2]):
            values[key] = value
        if not {"sessions", "txs", "ops"}.issubset(values):
            continue
        try:
            num_session = int(values["sessions"])
            txs = int(values["txs"])
            ops = int(values["ops"])
            if "readpct" not in values:
                continue
            read_percentage = float(values["readpct"].replace("p", "."))
            overlap_percentage = float(
                values.get("overlappct", str(DEFAULT_OVERLAP_PERCENTAGE)).replace("p", ".")
            )
        except ValueError:
            continue

        run_dirs = sorted(
            (d for d in base_dir.iterdir() if d.is_dir() and d.name.startswith("run_")),
            key=lambda p: int(p.name.split("_")[1]) if p.name.split("_")[1].isdigit() else 0,
        )
        if not run_dirs:
            continue
        specs.append((num_session, txs, ops, read_percentage, overlap_percentage, run_dirs))

    specs.sort(key=lambda s: (s[0], s[1], s[2], s[3], s[4]))
    return specs
