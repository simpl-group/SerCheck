use anyhow::{Context, Result};
use common::history::{collect_history_bincode_files, render_dbcop_preview, repo_root, table_rows};
use history_converter::history_adapter::{InitValue, parse_dbcop_history_file};
use serde_json::{Value, json};
use verifier_rs::run_enumerative_dfs;

use crate::common::temp_workload::TempWorkloadDir;

mod common;

#[test]
fn parse_representative_table2_dbcop_files() -> Result<()> {
    let root = repo_root();
    let samples = [
        root.join("VeriStrong/history/table2/si/polysi/galera/history.bincode"),
        root.join(
            "VeriStrong/history/table2/ser/dbcop/roachdb_all_writes/3_30_20_180/hist-00000/history.bincode",
        ),
    ];

    for sample in samples {
        let parsed = parse_dbcop_history_file(&sample)?;
        println!("== {} ==", sample.strip_prefix(&root).unwrap().display());
        println!("{}", render_dbcop_preview(&parsed, 4, 3, 4)?);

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
    }

    Ok(())
}

#[test]
fn uses_zero_init_and_empty_final_state_for_dbcop() -> Result<()> {
    let root = repo_root();
    let parsed =
        parse_dbcop_history_file(&root.join("VeriStrong/history/table2/si/polysi/galera/history.bincode"))?;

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
#[ignore = "walks the full reproduce/table2 dataset for dbcop-format files"]
fn parse_all_table2_dbcop_files() -> Result<()> {
    let root = repo_root();
    let table2_root = root.join("VeriStrong/history/table2");
    let mut files = Vec::new();
    collect_history_bincode_files(&table2_root, &mut files)?;
    files.sort();

    for file in &files {
        let parsed = parse_dbcop_history_file(file)
            .with_context(|| format!("failed to parse {}", file.display()))?;
        assert!(parsed.stats.transaction_count > 0);
    }

    println!(
        "parsed {} history.bincode files under reproduce/table2",
        files.len()
    );
    Ok(())
}

#[test]
fn run_verifier_on_representative_table2_ser_dbcop_history() -> Result<()> {
    let root = repo_root();
    let history_path = root.join(
        "VeriStrong/history/table2/ser/dbcop/roachdb_all_writes/3_30_20_180/hist-00000/history.bincode",
    );

    let parsed = parse_dbcop_history_file(&history_path)?;
    assert_eq!(parsed.init_value, InitValue::Zero);
    println!("history: {}", history_path.strip_prefix(&root)?.display());
    println!(
        "decoded: sessions={} transactions={} events={}",
        parsed.stats.session_count, parsed.stats.transaction_count, parsed.stats.event_count
    );

    let workload_dir = TempWorkloadDir::from_workload("dbcop_table2_ser", &parsed.workload)?;
    let result = run_enumerative_dfs(workload_dir.path(), false, None, true, true, false, true)?;

    println!(
        "verifier: satisfiable={} tx_order={:?}",
        result.satisfiable, result.tx_order
    );

    assert!(!result.satisfiable);
    assert_eq!(result.tx_order, None);
    Ok(())
}
