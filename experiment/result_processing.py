from __future__ import annotations

import csv
from dataclasses import dataclass
from pathlib import Path
from types import SimpleNamespace
from typing import Any, Callable, Hashable, Sequence

from constants import DEFAULT_OVERLAP_PERCENTAGE
from models import RunResult


@dataclass(frozen=True)
class PlotSeries:
    key: Hashable
    label: str
    hatch: str = ""
    column_name: str | None = None


@dataclass(frozen=True)
class CsvColumn:
    name: str
    getter: Callable[[Any], object]


@dataclass(kw_only=True)
class AggregatedResult:
    num_session: int
    txs_per_session: int
    ops_per_tx: int
    read_percentage: float
    overlap_percentage: float
    series_key: Hashable
    elapsed_seconds: float | None
    memory_gb: float | None
    success: bool
    failure_count: int
    error: str | None = None


def verifier_config_key(result: RunResult) -> tuple[bool, bool]:
    return result.use_shared_state, result.use_partial_eval


def _elapsed_csv(result: Any) -> str:
    return f"{result.elapsed_seconds:.4f}" if result.elapsed_seconds is not None else ""


def _memory_csv(result: Any) -> str:
    return f"{result.memory_gb:.4f}" if result.memory_gb is not None else ""


VERIFIER_CONFIG_SERIES = [
    PlotSeries((True, True), "Full", "", "full"),
    PlotSeries((True, False), "w/o Partial Evaluation", "//", "no_partial_eval"),
    PlotSeries((False, True), "w/o Shared States", "xx", "no_shared_states"),
    PlotSeries((False, False), "w/o Both", "..", "no_both"),
]

VERIFIER_RESULT_COLUMNS = [
    CsvColumn("num_session", lambda r: r.num_session),
    CsvColumn("txs_per_session", lambda r: r.txs_per_session),
    CsvColumn("ops_per_tx", lambda r: r.ops_per_tx),
    CsvColumn("read_percentage", lambda r: r.read_percentage),
    CsvColumn("overlap_percentage", lambda r: r.overlap_percentage),
    CsvColumn("use_shared_state", lambda r: r.use_shared_state),
    CsvColumn("use_partial_eval", lambda r: r.use_partial_eval),
    CsvColumn("elapsed_seconds", _elapsed_csv),
    CsvColumn("memory_gb", _memory_csv),
    CsvColumn("success", lambda r: r.success),
    CsvColumn("success_txs", lambda r: r.success_txs),
    CsvColumn("error", lambda r: r.error),
    CsvColumn("sat_result", lambda r: r.sat_result),
]

BASELINE_TOOL_SERIES = [
    PlotSeries("verifier_rs", "verifier_rs", "", "ours"),
    PlotSeries("CAV25", "CAV25", "//", "cav25"),
]

MEASUREMENTS_CSV = "verifier_measurements.csv"


def _x_value(result: Any, *, sweep_mode: str) -> float:
    if sweep_mode == "sessions":
        return result.num_session
    if sweep_mode == "ops":
        return result.ops_per_tx
    if sweep_mode == "read-percentage":
        return result.read_percentage
    if sweep_mode == "overlap-percentage":
        return result.overlap_percentage
    return result.txs_per_session


def _resolve_x_axis(records: Sequence[Any], *, sweep_mode: str) -> tuple[list[float], str]:
    if sweep_mode == "sessions":
        x_label = "Concurrent sessions"
    elif sweep_mode == "ops":
        x_label = "Operations per transaction"
    elif sweep_mode == "read-percentage":
        x_label = "Read percentage (%)"
    elif sweep_mode == "overlap-percentage":
        x_label = "Overlap percentage (%)"
    else:
        x_label = "Transactions per session"
    return sorted({_x_value(record, sweep_mode=sweep_mode) for record in records}), x_label


def aggregate_results(
    results: Sequence[Any],
    *,
    series_key: Callable[[Any], Hashable],
    timeout_seconds: int,
) -> list[AggregatedResult]:
    agg: dict[tuple[int, int, int, float, float, Hashable], dict[str, object]] = {}
    for result in results:
        key = (
            result.num_session,
            result.txs_per_session,
            result.ops_per_tx,
            result.read_percentage,
            result.overlap_percentage,
            series_key(result),
        )
        info = agg.setdefault(
            key,
            {"durations": [], "memory_values": [], "failures": 0, "timeouts": 0, "total": 0},
        )
        info["total"] = info["total"] + 1
        if result.success and result.elapsed_seconds is not None:
            durations: list[float] = info["durations"]
            durations.append(result.elapsed_seconds)
            memory_gb = getattr(result, "memory_gb", None)
            if memory_gb is not None:
                memory_values: list[float] = info["memory_values"]
                memory_values.append(memory_gb)
        elif not result.success and result.elapsed_seconds is None:
            info["timeouts"] = info["timeouts"] + 1
            info["failures"] = info["failures"] + 1
            memory_gb = getattr(result, "memory_gb", None)
            if memory_gb is not None:
                memory_values = info["memory_values"]
                memory_values.append(memory_gb)
        else:
            info["failures"] = info["failures"] + 1

    aggregated: list[AggregatedResult] = []
    for (num_session, txs, ops_per_tx, read_percentage, overlap_percentage, group_key), info in agg.items():
        durations: list[float] = info["durations"]
        memory_values: list[float] = info["memory_values"]
        failures: int = info["failures"]
        timeouts: int = info["timeouts"]
        total: int = info["total"]
        if timeouts < total and durations:
            avg = (sum(durations) + timeouts * timeout_seconds) / (len(durations) + timeouts)
            memory_avg = (
                sum(memory_values) / len(memory_values)
                if memory_values
                else None
            )
            aggregated.append(
                AggregatedResult(
                    num_session=num_session,
                    txs_per_session=txs,
                    ops_per_tx=ops_per_tx,
                    read_percentage=read_percentage,
                    overlap_percentage=overlap_percentage,
                    series_key=group_key,
                    elapsed_seconds=avg,
                    memory_gb=memory_avg,
                    success=True,
                    failure_count=failures,
                    error=(f"{failures} failures during repeats" if failures else None),
                )
            )
        else:
            aggregated.append(
                AggregatedResult(
                    num_session=num_session,
                    txs_per_session=txs,
                    ops_per_tx=ops_per_tx,
                    read_percentage=read_percentage,
                    overlap_percentage=overlap_percentage,
                    series_key=group_key,
                    elapsed_seconds=None,
                    memory_gb=None,
                    success=False,
                    failure_count=failures,
                    error=(
                        "all repeats timed out"
                        if timeouts == total
                        else "all repeats failed"
                    ),
                )
            )
    return aggregated


def _success_counts_by_x(results: Sequence[Any], *, sweep_mode: str) -> dict[float, dict[str, int]]:
    totals: dict[float, int] = {}
    counts: dict[float, int] = {}
    for result in results:
        x_value = _x_value(result, sweep_mode=sweep_mode)
        total_txs = result.txs_per_session * result.num_session
        if total_txs <= 0:
            continue
        totals[x_value] = totals.get(x_value, 0) + result.success_txs
        counts[x_value] = counts.get(x_value, 0) + total_txs
    return {
        x: {
            "success_txs": totals[x],
            "total_txs": counts[x],
        }
        for x in totals
        if counts[x] > 0
    }


def _format_csv_value(value: object) -> object:
    if isinstance(value, tuple):
        return "|".join(str(part) for part in value)
    return value


def _series_column_name(series: PlotSeries) -> str:
    if series.column_name:
        return series.column_name
    chars = [
        char.lower() if char.isalnum() else "_"
        for char in series.label.strip()
    ]
    return "_".join("".join(chars).split("_"))


def _write_plot_data_csv(
    output_dir: Path,
    filename: str,
    fieldnames: Sequence[str],
    rows: Sequence[dict[str, object]],
) -> None:
    output_path = output_dir / filename
    with output_path.open("w", newline="") as handle:
        writer = csv.DictWriter(handle, fieldnames=fieldnames)
        writer.writeheader()
        for row in rows:
            writer.writerow(
                {field: _format_csv_value(row.get(field, "")) for field in fieldnames}
            )
    print(f"[data] Wrote plot data to {output_path}")


def _plot_metric(
    aggregated: Sequence[AggregatedResult],
    output_dir: Path,
    *,
    sweep_mode: str,
    x_values: Sequence[float],
    x_label: str,
    series: Sequence[PlotSeries],
    y_label: str,
    title: str,
    output_filename: str,
    plot_data_filename: str,
    value_getter: Callable[[AggregatedResult], float | None],
) -> None:
    import matplotlib.pyplot as plt

    visible_x_values = [
        value
        for value in x_values
        if any(
            match.success and value_getter(match) is not None
            for match in aggregated
            if _x_value(match, sweep_mode=sweep_mode) == value
        )
    ]

    fig, ax = plt.subplots(figsize=(6, 4))
    series_columns = [_series_column_name(item) for item in series]
    plot_rows = [{"x_value": value, **{column: "" for column in series_columns}} for value in visible_x_values]
    plot_rows_by_x = {row["x_value"]: row for row in plot_rows}
    for item in series:
        ys: list[float] = []
        column = _series_column_name(item)
        for value in visible_x_values:
            match = next(
                (
                    result
                    for result in aggregated
                    if _x_value(result, sweep_mode=sweep_mode) == value
                    and result.series_key == item.key
                ),
                None,
            )
            metric_value = value_getter(match) if match and match.success else None
            if metric_value is not None:
                ys.append(metric_value)
                plot_rows_by_x[value][column] = metric_value
            else:
                ys.append(float("nan"))
        ax.plot(visible_x_values, ys, marker="o", label=item.label)

    ax.set_xlabel(x_label)
    ax.set_ylabel(y_label)
    ax.set_title(title)
    ax.grid(True, linestyle=":", alpha=0.6)
    ax.legend(loc="upper left")
    fig.tight_layout()
    output_path = output_dir / output_filename
    fig.savefig(output_path)
    plt.close(fig)
    print(f"[plot] Saved {title.lower()} plot to {output_path}")
    _write_plot_data_csv(
        output_dir,
        plot_data_filename,
        ["x_value", *series_columns],
        plot_rows,
    )


def _plot_runtime(
    aggregated: Sequence[AggregatedResult],
    output_dir: Path,
    *,
    sweep_mode: str,
    x_values: Sequence[float],
    x_label: str,
    series: Sequence[PlotSeries],
    runtime_ylabel: str,
    runtime_title: str,
) -> None:
    _plot_metric(
        aggregated,
        output_dir,
        sweep_mode=sweep_mode,
        x_values=x_values,
        x_label=x_label,
        series=series,
        y_label=runtime_ylabel,
        title=runtime_title,
        output_filename="verifier_runtime.png",
        plot_data_filename="verifier_runtime_plot_data.csv",
        value_getter=lambda result: result.elapsed_seconds,
    )


def _plot_memory(
    aggregated: Sequence[AggregatedResult],
    output_dir: Path,
    *,
    sweep_mode: str,
    x_values: Sequence[float],
    x_label: str,
    series: Sequence[PlotSeries],
    memory_ylabel: str,
    memory_title: str,
) -> None:
    _plot_metric(
        aggregated,
        output_dir,
        sweep_mode=sweep_mode,
        x_values=x_values,
        x_label=x_label,
        series=series,
        y_label=memory_ylabel,
        title=memory_title,
        output_filename="verifier_memory.png",
        plot_data_filename="verifier_memory_plot_data.csv",
        value_getter=lambda result: result.memory_gb,
    )


def _plot_success_rate(
    results: Sequence[Any],
    output_dir: Path,
    *,
    sweep_mode: str,
    x_values: Sequence[float],
    x_label: str,
    success_title: str,
) -> None:
    import matplotlib.pyplot as plt

    success_counts = _success_counts_by_x(results, sweep_mode=sweep_mode)
    success_rates = {
        x: values["success_txs"] / values["total_txs"]
        for x, values in success_counts.items()
        if values["total_txs"] > 0
    }
    success_values = [success_rates.get(value, 0.0) * 100 for value in x_values]
    fig, ax = plt.subplots(figsize=(6, 4))
    positions = list(range(len(x_values)))
    ax.bar(positions, success_values, width=0.6, alpha=0.6, color="tab:green")
    ax.set_xticks(positions)
    ax.set_xticklabels([str(value) for value in x_values])
    ax.set_xlabel(x_label)
    ax.set_ylabel("Successful txs (%)")
    ax.set_ylim(0, 100)
    ax.set_title(success_title)
    ax.grid(True, linestyle=":", alpha=0.6)
    fig.tight_layout()
    output_path = output_dir / "transaction_success.png"
    fig.savefig(output_path)
    plt.close(fig)
    print(f"[plot] Saved success-rate plot to {output_path}")


def _plot_outcomes(
    results: Sequence[Any],
    output_dir: Path,
    *,
    sweep_mode: str,
    x_values: Sequence[float],
    x_label: str,
    series: Sequence[PlotSeries],
    series_key: Callable[[Any], Hashable],
    outcomes_title: str,
    series_legend_title: str,
) -> None:
    import matplotlib.pyplot as plt
    from matplotlib.patches import Patch

    outcome_labels = ["sat", "unsat", "unknown", "error"]
    outcome_colors = {
        "sat": "tab:blue",
        "unsat": "tab:orange",
        "unknown": "tab:gray",
        "error": "tab:red",
    }

    fig, ax = plt.subplots(figsize=(7.5, 4.5))
    series_count = max(len(series), 1)
    bar_width = min(0.8 / series_count, 0.35)
    center = (series_count - 1) / 2
    offsets = [(idx - center) * bar_width for idx in range(series_count)]

    for series_idx, item in enumerate(series):
        for xi, x_value in enumerate(x_values):
            counts = {"sat": 0, "unsat": 0, "unknown": 0, "error": 0}
            for result in results:
                if (
                    _x_value(result, sweep_mode=sweep_mode) == x_value
                    and series_key(result) == item.key
                ):
                    outcome = result.sat_result
                    if outcome in {"sat", "unsat", "unknown"}:
                        counts[outcome] += 1
                    else:
                        counts["error"] += 1
            bottom = 0
            x_pos = xi + offsets[series_idx]
            for outcome in outcome_labels:
                value = counts[outcome]
                ax.bar(
                    x_pos,
                    value,
                    bottom=bottom,
                    width=bar_width,
                    color=outcome_colors[outcome],
                    edgecolor="black",
                    linewidth=0.4,
                    hatch=item.hatch,
                )
                bottom += value

    ax.set_xticks(list(range(len(x_values))))
    ax.set_xticklabels([str(value) for value in x_values])
    ax.set_xlabel(x_label)
    ax.set_ylabel("Runs")
    ax.set_title(outcomes_title)
    ax.grid(True, axis="y", linestyle=":", alpha=0.6)

    outcome_handles = [
        Patch(facecolor=outcome_colors[label], label=label) for label in outcome_labels
    ]
    series_handles = [
        Patch(facecolor="white", edgecolor="black", hatch=item.hatch, label=item.label)
        for item in series
    ]
    legend1 = ax.legend(handles=outcome_handles, title="Outcome", loc="upper left")
    ax.add_artist(legend1)
    ax.legend(handles=series_handles, title=series_legend_title, loc="upper right")

    fig.tight_layout()
    output_path = output_dir / "verifier_outcomes.png"
    fig.savefig(output_path)
    plt.close(fig)
    print(f"[plot] Saved outcome plot to {output_path}")


def plot_results(
    results: Sequence[Any],
    output_dir: Path,
    *,
    sweep_mode: str,
    timeout_seconds: int,
    series: Sequence[PlotSeries],
    series_key: Callable[[Any], Hashable],
    runtime_ylabel: str = "Runtime (s)",
    runtime_title: str = "Runtime vs. workload size",
    memory_ylabel: str = "Peak memory (GB)",
    memory_title: str = "Peak memory vs. workload size",
    success_title: str = "Successful transaction rate vs. workload size",
    outcomes_title: str = "Verifier outcomes by configuration",
    series_legend_title: str = "Config",
) -> None:
    if not results:
        raise ValueError("No results recorded; cannot produce plot")
    if not series:
        raise ValueError("No plot series configured; cannot produce plot")

    output_dir.mkdir(parents=True, exist_ok=True)
    aggregated = aggregate_results(
        results,
        series_key=series_key,
        timeout_seconds=timeout_seconds,
    )
    x_values, x_label = _resolve_x_axis(aggregated, sweep_mode=sweep_mode)

    _plot_runtime(
        aggregated,
        output_dir,
        sweep_mode=sweep_mode,
        x_values=x_values,
        x_label=x_label,
        series=series,
        runtime_ylabel=runtime_ylabel,
        runtime_title=runtime_title,
    )
    _plot_memory(
        aggregated,
        output_dir,
        sweep_mode=sweep_mode,
        x_values=x_values,
        x_label=x_label,
        series=series,
        memory_ylabel=memory_ylabel,
        memory_title=memory_title,
    )
    _plot_success_rate(
        results,
        output_dir,
        sweep_mode=sweep_mode,
        x_values=x_values,
        x_label=x_label,
        success_title=success_title,
    )
    _plot_outcomes(
        results,
        output_dir,
        sweep_mode=sweep_mode,
        x_values=x_values,
        x_label=x_label,
        series=series,
        series_key=series_key,
        outcomes_title=outcomes_title,
        series_legend_title=series_legend_title,
    )


def _parse_bool(value: object) -> bool:
    return str(value or "").strip().lower() in {"1", "true", "yes", "y"}


def _parse_optional_float(value: object) -> float | None:
    text = str(value or "").strip()
    return float(text) if text else None


def _parse_result_row(row: dict[str, str]) -> SimpleNamespace:
    return SimpleNamespace(
        num_session=int(row["num_session"]),
        txs_per_session=int(row["txs_per_session"]),
        ops_per_tx=int(row["ops_per_tx"]),
        read_percentage=float(row["read_percentage"]),
        overlap_percentage=float(row.get("overlap_percentage") or DEFAULT_OVERLAP_PERCENTAGE),
        elapsed_seconds=_parse_optional_float(row.get("elapsed_seconds")),
        memory_gb=_parse_optional_float(row.get("memory_gb")),
        success=_parse_bool(row.get("success")),
        success_txs=int(row.get("success_txs") or 0),
        error=(row.get("error") or "").strip() or None,
        sat_result=(row.get("sat_result") or "").strip() or None,
        use_shared_state=_parse_bool(row.get("use_shared_state")),
        use_partial_eval=_parse_bool(row.get("use_partial_eval")),
        tool_name=(row.get("tool_name") or "").strip(),
    )


def _infer_plot_config(fieldnames: Sequence[str]) -> dict[str, object]:
    fields = set(fieldnames)
    if "tool_name" in fields:
        return {
            "series": BASELINE_TOOL_SERIES,
            "series_key": lambda result: result.tool_name,
            "runtime_ylabel": "Runtime (s)",
            "runtime_title": "Runtime vs. workload size",
            "memory_ylabel": "Peak memory (GB)",
            "memory_title": "Peak memory vs. workload size",
            "outcomes_title": "CAV25 baseline comparison outcomes",
            "series_legend_title": "Tool",
        }
    if {"use_shared_state", "use_partial_eval"}.issubset(fields):
        return {
            "series": VERIFIER_CONFIG_SERIES,
            "series_key": verifier_config_key,
            "runtime_ylabel": "Verifier runtime (s)",
            "runtime_title": "Verifier runtime vs. workload size",
            "memory_ylabel": "Verifier peak memory (GB)",
            "memory_title": "Verifier peak memory vs. workload size",
            "outcomes_title": "Verifier outcomes by configuration",
            "series_legend_title": "Config",
        }
    raise ValueError(
        "Unable to infer experiment type from CSV columns: "
        + ", ".join(fieldnames)
    )


def plot_results_from_csv(
    output_dir: Path,
    *,
    sweep_mode: str,
    timeout_seconds: int = 600,
    filename: str = MEASUREMENTS_CSV,
) -> None:
    csv_path = output_dir / filename
    with csv_path.open("r", newline="") as handle:
        reader = csv.DictReader(handle)
        fieldnames = reader.fieldnames or []
        plot_config = _infer_plot_config(fieldnames)
        results = [_parse_result_row(row) for row in reader]
    plot_results(
        results,
        output_dir,
        sweep_mode=sweep_mode,
        timeout_seconds=timeout_seconds,
        series=plot_config["series"],
        series_key=plot_config["series_key"],
        runtime_ylabel=plot_config["runtime_ylabel"],
        runtime_title=plot_config["runtime_title"],
        memory_ylabel=plot_config["memory_ylabel"],
        memory_title=plot_config["memory_title"],
        outcomes_title=plot_config["outcomes_title"],
        series_legend_title=plot_config["series_legend_title"],
    )


def save_results_csv(
    results: Sequence[Any],
    output_dir: Path,
    *,
    columns: Sequence[CsvColumn],
    filename: str = MEASUREMENTS_CSV,
) -> None:
    output_dir.mkdir(parents=True, exist_ok=True)
    csv_path = output_dir / filename
    fieldnames = [column.name for column in columns]
    with csv_path.open("w", newline="") as handle:
        writer = csv.DictWriter(handle, fieldnames=fieldnames)
        writer.writeheader()
        for result in results:
            writer.writerow(
                {
                    column.name: (
                        "" if (value := column.getter(result)) is None else value
                    )
                    for column in columns
                }
            )
    print(f"[data] Wrote raw measurements to {csv_path}")


if __name__ == "__main__":
    for dir in Path("results").iterdir():
        if not dir.is_dir():
            continue
        for subdir in dir.iterdir():
            if not subdir.is_dir():
                continue
            plot_results_from_csv(
                subdir,
                sweep_mode=subdir.name.split("_")[1],
                timeout_seconds=600,
            )
