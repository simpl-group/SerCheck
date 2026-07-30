use std::fs;
use std::path::PathBuf;

use anyhow::{Result, bail};
use clap::{Parser, ValueEnum};
use history_converter::history_adapter::{
    ParsedHistoryStats, parse_cobra_history_dir, parse_dbcop_history_file, parse_elle_history_file,
    parse_simple_elle_history_text, parse_text_history_file,
};

#[derive(Clone, Copy, Debug, Eq, PartialEq, ValueEnum)]
enum FormatArg {
    Cobra,
    Dbcop,
    Elle,
    #[value(name = "simple-elle")]
    SimpleElle,
    Text,
}

#[derive(Parser, Debug)]
#[command(
    version,
    about = "Convert VeriStrong/PolySI histories into verifier_rs workloads"
)]
struct Args {
    #[arg(long, value_enum)]
    format: FormatArg,

    #[arg(long, value_name = "PATH")]
    input: PathBuf,

    #[arg(long, value_name = "DIR")]
    output_dir: PathBuf,

    #[arg(long, help = "Use Cobra unique-value hashing semantics")]
    unique_value: bool,
}

fn main() -> Result<()> {
    let args = Args::parse();

    if args.unique_value && args.format != FormatArg::Cobra {
        bail!("--unique-value is only supported with --format cobra");
    }

    let (stats, workload) = match args.format {
        FormatArg::Cobra => {
            let parsed = parse_cobra_history_dir(&args.input, args.unique_value)?;
            (parsed.stats, parsed.workload)
        }
        FormatArg::Dbcop => {
            let parsed = parse_dbcop_history_file(&args.input)?;
            (parsed.stats, parsed.workload)
        }
        FormatArg::Elle => {
            let parsed = parse_elle_history_file(&args.input)?;
            (parsed.stats, parsed.workload)
        }
        FormatArg::SimpleElle => {
            let input = fs::read_to_string(&args.input)?;
            let parsed = parse_simple_elle_history_text(&input)?;
            (parsed.stats, parsed.workload)
        }
        FormatArg::Text => {
            let parsed = parse_text_history_file(&args.input)?;
            (parsed.stats, parsed.workload)
        }
    };

    workload.write_to_dir(&args.output_dir)?;
    print_stats(&stats, &args.output_dir);
    Ok(())
}

fn print_stats(stats: &ParsedHistoryStats, output_dir: &PathBuf) {
    println!("wrote {}", output_dir.display());
    println!(
        "decoded: sessions={} transactions={} events={}",
        stats.session_count, stats.transaction_count, stats.event_count
    );
}
