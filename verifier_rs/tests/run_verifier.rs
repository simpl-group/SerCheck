use std::path::PathBuf;
use std::time::Instant;

use anyhow::Result;
use verifier_rs::run_enumerative_dfs;

#[test]
fn run_verifier() -> Result<()> {
    let log_dir =
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../reproduce/troc/logs/mariadb26642");

    let dfs_start = Instant::now();
    let dfs_result = run_enumerative_dfs(&log_dir, false, None, true, true, false, true)?;
    let dfs_elapsed = dfs_start.elapsed();
    println!(
        "DFS result: {:?}, order: {:?}",
        dfs_result.satisfiable, dfs_result.tx_order
    );

    println!(
        "run verifier on {}:  \nDFS={:?}",
        log_dir.display(),
        dfs_elapsed,
    );
    Ok(())
}
