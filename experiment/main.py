from pathlib import Path

from cli import parse_args
from result_processing import (
    VERIFIER_CONFIG_SERIES,
    VERIFIER_RESULT_COLUMNS,
    plot_results,
    save_results_csv,
    verifier_config_key,
)
from steps import build_combos, prepare_runs, run_verifiers
from verifier import ensure_verifier_binary


def main():
    args = parse_args()
    if args.repeats < 1:
        raise ValueError("repeats must be at least 1")

    output_dir = args.output_dir.resolve()
    output_dir.mkdir(parents=True, exist_ok=True)
    args.log_root = args.log_root.resolve()
    args.log_root.mkdir(parents=True, exist_ok=True)

    combos = build_combos(args)

    verifier_binary = ensure_verifier_binary(
        args.cargo_manifest,
        release=not args.debug_build,
        skip_build=args.skip_build,
        binary_name=args.verifier_binary_name,
    )

    log_specs = prepare_runs(args, combos)
    print("[workload] Finished")
    results = run_verifiers(args, verifier_binary, log_specs)
    print("[verifier] Finished")

    results.sort(
        key=lambda r: (
            r.num_session,
            r.txs_per_session,
            r.ops_per_tx,
            r.read_percentage,
            r.overlap_percentage,
            not r.use_shared_state,
            not r.use_partial_eval,
        )
    )

    save_results_csv(results, output_dir, columns=VERIFIER_RESULT_COLUMNS)
    plot_results(
        results,
        output_dir,
        sweep_mode=args.sweep_mode,
        timeout_seconds=args.verifier_timeout,
        series=VERIFIER_CONFIG_SERIES,
        series_key=verifier_config_key,
        runtime_ylabel="Verifier runtime (s)",
        runtime_title="Verifier runtime vs. workload size",
        memory_ylabel="Verifier peak memory (GB)",
        memory_title="Verifier peak memory vs. workload size",
        outcomes_title="Verifier outcomes by configuration",
        series_legend_title="Config",
    )


if __name__ == "__main__":
    main()
