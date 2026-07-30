use clap::Parser;
use std::path::PathBuf;

use anyhow::{Result, anyhow};
use verifier_rs::{ExtraType, run_enumerative_dfs};

#[derive(Parser, Debug)]
#[command(version, about, long_about = None)]
struct Args {
    /// Directory containing the log files
    #[arg(
        short,
        long,
        value_name = "DIR",
        default_value = "../workload/logs/log"
    )]
    log_dir: PathBuf,

    /// Use shared states
    #[arg(short, long)]
    shared_states: bool,

    /// Use partial order evaluation
    #[arg(short, long)]
    partial_eval: bool,

    /// Print trace for a satisfiable schedule
    #[arg(short, long)]
    trace: bool,

    /// Skip the final state check at the end of DFS
    #[arg(long)]
    no_final_state_check: bool,

    /// Enable extra transaction dependency analysis
    #[arg(long)]
    use_extra: bool,

    /// Extra dependency format to analyze
    #[arg(long, value_enum)]
    extra_type: Option<ExtraType>,
}

fn main() -> Result<()> {
    let args = Args::parse();
    let log_dir = args.log_dir;
    let use_shared_state = args.shared_states;
    let use_partial_eval = args.partial_eval;
    let print_trace = args.trace;
    let no_final_state_check = args.no_final_state_check;
    let use_extra = args.use_extra;
    let extra_type = args.extra_type;

    if use_extra && extra_type.is_none() {
        return Err(anyhow!(
            "--extra-type is required when --use-extra is enabled"
        ));
    }
    if !use_extra && extra_type.is_some() {
        return Err(anyhow!("--extra-type requires --use-extra to be enabled"));
    }

    println!(
        "use_shared_state: {}, use_partial_eval: {}, print_trace: {}, no_final_state_check: {}, use_extra: {}, extra_type: {:?}",
        use_shared_state,
        use_partial_eval,
        print_trace,
        no_final_state_check,
        use_extra,
        extra_type
    );

    if !log_dir.exists() {
        return Err(anyhow!("log directory {:?} does not exist", log_dir));
    }

    let result = run_enumerative_dfs(
        &log_dir,
        use_extra,
        extra_type,
        use_shared_state,
        use_partial_eval,
        print_trace,
        no_final_state_check,
    )?;
    println!("Satisfiable: {}", result.satisfiable);
    if let Some(order) = result.tx_order {
        println!("Transaction order: {:?}", order);
    }

    Ok(())
}
