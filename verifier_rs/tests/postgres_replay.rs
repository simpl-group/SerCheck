use std::path::{Path, PathBuf};

use anyhow::{Result, anyhow};
use history_converter::history_adapter::parse_dbcop_history_file;
use serde_json::{Map as JsonMap, Value};
use verifier_rs::run_enumerative_dfs;

mod common;

use crate::common::history::repo_root;
use crate::common::temp_workload::TempWorkloadDir;
use common::replay_utils;

const NO_FINAL_STATE_CHECK: bool = false;

fn verify_and_replay(log_dir: &Path, no_final_state_check: bool) -> Result<()> {
    let schema = replay_utils::load_schema(&log_dir)?;

    let verifier_result = run_enumerative_dfs(
        log_dir,
        false,
        None,
        true,
        true,
        false,
        no_final_state_check,
    )?;
    let logs = replay_utils::read_log_entries(&log_dir.join("history.log"))?;
    let (init_table, init_rows) = replay_utils::read_table_snapshot(&log_dir.join("init.json"))?;
    let (final_table, final_rows) = replay_utils::read_table_snapshot(&log_dir.join("final.json"))?;
    anyhow::ensure!(
        init_table == final_table,
        "init/final table names do not match: {} vs {}",
        init_table,
        final_table
    );
    anyhow::ensure!(
        init_table == schema.table_name(),
        "schema/table names do not match: {} vs {}",
        schema.table_name(),
        init_table
    );

    let expected_final: Vec<JsonMap<String, Value>> = final_rows;

    if verifier_result.satisfiable {
        let tx_order = verifier_result
            .tx_order
            .ok_or_else(|| anyhow!("verifier did not produce a transaction order"))?;

        replay_utils::reset_table(&schema, &init_table, &init_rows)?;

        for tx_id in tx_order {
            let entry = logs
                .get(tx_id - 1)
                .ok_or_else(|| anyhow!("transaction {} missing from logs", tx_id))?;
            replay_utils::execute_transaction(entry)?;
        }

        if !no_final_state_check {
            let actual_final = replay_utils::fetch_table(&schema, &init_table)?;
            anyhow::ensure!(
                replay_utils::compare_row_sets(&actual_final, &expected_final)?,
                "final table contents do not match expected",
            );
        }
    } else {
        let session_sequences = replay_utils::build_session_sequences(&logs);
        let has_schedule = replay_utils::has_valid_schedule(
            &logs,
            &session_sequences,
            &schema,
            &init_table,
            &init_rows,
            &expected_final,
            !no_final_state_check,
        )?;
        anyhow::ensure!(
            !has_schedule,
            "verifier reported UNSAT but a valid schedule exists"
        );
    }

    Ok(())
}

#[test]
#[ignore = "requires local postgres access"]
fn verifier_order_replays_in_postgres() -> Result<()> {
    let log_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../workload/logs/log");
    verify_and_replay(&log_dir, NO_FINAL_STATE_CHECK)
}

#[test]
#[ignore = "requires local postgres access"]
fn verifier_and_replay_representative_table2_ser_dbcop_history() -> Result<()> {
    let root = repo_root();
    let history_path = root.join("reproduce/table2/si/polysi/yugabyte/history.bincode");
    let parsed = parse_dbcop_history_file(&history_path)?;
    let workload_dir = TempWorkloadDir::new("dbcop_table2_ser_postgres")?;
    parsed.workload.write_to_dir(workload_dir.path())?;

    println!("history: {}", history_path.strip_prefix(&root)?.display());
    println!(
        "decoded: sessions={} transactions={} events={}",
        parsed.stats.session_count, parsed.stats.transaction_count, parsed.stats.event_count
    );

    verify_and_replay(workload_dir.path(), true)
}
