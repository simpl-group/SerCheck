use anyhow::{Context, Result};
use common::history::{collect_cobra_history_dirs, render_workload_preview, repo_root, table_rows};
use history_converter::history_adapter::{InitValue, parse_cobra_history_dir};
use serde_json::{Value, json};
use verifier_rs::run_enumerative_dfs;

use crate::common::temp_workload::TempWorkloadDir;

mod common;

#[test]
fn parse_representative_table2_cobra_directory() -> Result<()> {
    let root = repo_root();
    let sample = root.join("VeriStrong/history/table2/ser/cobra/cock-blog");
    let parsed = parse_cobra_history_dir(&sample, false)?;

    println!("== {} ==", sample.strip_prefix(&root).unwrap().display());
    println!(
        "{}",
        render_workload_preview(&parsed.stats, &parsed.workload, 4, 3, 4)?
    );

    assert!(parsed.stats.session_count > 0);
    assert!(parsed.stats.transaction_count > 0);
    assert!(parsed.stats.event_count > 0);
    assert_eq!(parsed.init_value, InitValue::Null);
    assert!(
        table_rows(&parsed.workload.init_json)?
            .iter()
            .all(|row| matches!(row.get("v"), Some(Value::Null) | Some(Value::Number(_))))
    );
    assert_eq!(parsed.workload.final_json, json!({ "kv": [] }));
    Ok(())
}

#[test]
fn uses_nullable_init_values_and_empty_final_state_for_cobra() -> Result<()> {
    let root = repo_root();
    let parsed =
        parse_cobra_history_dir(&root.join("VeriStrong/history/table2/ser/cobra/cock-blog"), false)?;

    assert_eq!(parsed.init_value, InitValue::Null);
    assert!(
        table_rows(&parsed.workload.init_json)?
            .iter()
            .all(|row| matches!(row.get("v"), Some(Value::Null) | Some(Value::Number(_))))
    );
    assert_eq!(parsed.workload.final_json, json!({ "kv": [] }));
    Ok(())
}

#[test]
#[ignore = "walks the full reproduce/table2 cobra dataset"]
fn parse_all_table2_cobra_directories() -> Result<()> {
    let root = repo_root();
    let cobra_root = root.join("reproduce/table2/ser/cobra");
    let mut dirs = Vec::new();
    collect_cobra_history_dirs(&cobra_root, &mut dirs)?;
    dirs.sort();

    for dir in &dirs {
        let parsed = parse_cobra_history_dir(dir, false)
            .with_context(|| format!("failed to parse cobra history {}", dir.display()))?;
        assert!(parsed.stats.transaction_count > 0);
    }

    println!(
        "parsed {} cobra history directorie(s) under reproduce/table2/ser/cobra",
        dirs.len()
    );
    Ok(())
}

#[test]
fn run_verifier_on_representative_cobra_history() -> Result<()> {
    let root = repo_root();
    let sample = root.join("VeriStrong/history/table2/ser/cobra/yuga-disW-a");
    let parsed = parse_cobra_history_dir(&sample, false)?;
    println!("history: {}", sample.strip_prefix(&root)?.display());
    println!(
        "decoded: sessions={} transactions={} events={}",
        parsed.stats.session_count, parsed.stats.transaction_count, parsed.stats.event_count
    );

    let workload_dir = TempWorkloadDir::from_workload("cobra_cock_blog", &parsed.workload)?;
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
