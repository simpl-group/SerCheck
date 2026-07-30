use anyhow::Result;
use common::history::{render_workload_preview, repo_root, table_rows};
use history_converter::history_adapter::{InitValue, parse_text_history_file};
use serde_json::{Value, json};
use verifier_rs::run_enumerative_dfs;

use crate::common::temp_workload::TempWorkloadDir;

mod common;

#[test]
fn parse_representative_text_history_file() -> Result<()> {
    let root = repo_root();
    let sample = root.join("VeriStrong/history/table2/si/polysi/galera/galera.txt");
    let parsed = parse_text_history_file(&sample)?;

    println!("== {} ==", sample.strip_prefix(&root).unwrap().display());
    println!(
        "{}",
        render_workload_preview(&parsed.stats, &parsed.workload, 4, 3, 4)?
    );

    assert!(parsed.stats.session_count > 0);
    assert!(parsed.stats.transaction_count > 0);
    assert!(parsed.stats.event_count > 0);
    assert_eq!(parsed.init_value, InitValue::Zero);
    assert!(
        table_rows(&parsed.workload.init_json)?
            .iter()
            .all(|row| row.get("v") == Some(&Value::from(0)))
    );
    assert_eq!(parsed.workload.final_json, json!({ "kv": [] }));
    Ok(())
}

#[test]
fn uses_zero_init_and_empty_final_state_for_text_history() -> Result<()> {
    let root = repo_root();
    let parsed = parse_text_history_file(
        &root.join("VeriStrong/history/table2/si/polysi/galera/galera.txt"),
    )?;

    assert_eq!(parsed.init_value, InitValue::Zero);
    assert!(
        table_rows(&parsed.workload.init_json)?
            .iter()
            .all(|row| row.get("v") == Some(&Value::from(0)))
    );
    assert_eq!(parsed.workload.final_json, json!({ "kv": [] }));
    Ok(())
}

#[test]
fn run_verifier_on_representative_text_history() -> Result<()> {
    let root = repo_root();
    let sample = root.join("reproduce/table2/si/polysi/galera/galera.txt");
    let parsed = parse_text_history_file(&sample)?;
    println!("history: {}", sample.strip_prefix(&root)?.display());
    println!(
        "decoded: sessions={} transactions={} events={}",
        parsed.stats.session_count, parsed.stats.transaction_count, parsed.stats.event_count
    );

    let workload_dir = TempWorkloadDir::from_workload("text_galera", &parsed.workload)?;
    let result = run_enumerative_dfs(workload_dir.path(), false, None, true, true, false, true)?;

    println!(
        "verifier: satisfiable={} tx_order={:?}",
        result.satisfiable, result.tx_order
    );

    if result.satisfiable {
        assert_eq!(
            result.tx_order.as_ref().map(Vec::len),
            Some(parsed.stats.transaction_count)
        );
    } else {
        assert_eq!(result.tx_order, None);
    }
    Ok(())
}
