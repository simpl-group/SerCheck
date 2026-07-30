use anyhow::Result;
use common::history::{render_workload_preview, repo_root, table_rows};
use history_converter::history_adapter::{
    InitValue, parse_elle_history_file, parse_elle_history_text,
};
use serde_json::{Value, json};
use verifier_rs::run_enumerative_dfs;

use crate::common::temp_workload::TempWorkloadDir;

mod common;

#[test]
fn parse_representative_full_elle_file() -> Result<()> {
    let root = repo_root();
    let sample = root.join(
        "VeriStrong/tools/Viper/resources/elle-cli-0.1.3/histories/elle/list-append-gh-30.edn",
    );
    let parsed = parse_elle_history_file(&sample)?;

    println!("== {} ==", sample.strip_prefix(&root).unwrap().display());
    println!(
        "{}",
        render_workload_preview(&parsed.stats, &parsed.workload, 40, 40, 40)?
    );

    assert!(parsed.stats.session_count > 0);
    assert!(parsed.stats.transaction_count > 0);
    assert!(parsed.stats.event_count > 0);
    assert_eq!(parsed.init_value, InitValue::Null);
    assert!(
        table_rows(&parsed.workload.init_json)?
            .iter()
            .all(|row| row.get("v") == Some(&Value::Null))
    );
    assert_eq!(parsed.workload.final_json, json!({ "kv": [] }));
    Ok(())
}

#[test]
fn uses_null_init_and_empty_final_state_for_elle() -> Result<()> {
    let root = repo_root();
    let parsed = parse_elle_history_file(&root.join(
        "VeriStrong/tools/Viper/resources/elle-cli-0.1.3/histories/elle/list-append-gh-30.edn",
    ))?;

    assert_eq!(parsed.init_value, InitValue::Null);
    assert!(
        table_rows(&parsed.workload.init_json)?
            .iter()
            .all(|row| row.get("v") == Some(&Value::Null))
    );
    assert_eq!(parsed.workload.final_json, json!({ "kv": [] }));
    Ok(())
}

#[test]
fn elle_reads_include_full_query_result_elle_list() -> Result<()> {
    let parsed = parse_elle_history_text(
        "\
{:type :ok, :f :txn, :value [[:append 1 7] [:r 1 [3 7]] [:r 2 nil]], :process 1, :index 0}
",
    )?;

    assert_eq!(
        parsed.workload.history_json,
        json!([
            {
                "obs": [
                    {
                        "op": "update",
                        "stmt": "UPDATE kv SET v = 7 WHERE id = 1",
                        "query_result": [],
                        "affected_rows": 1
                    },
                    {
                        "op": "select",
                        "stmt": "SELECT * FROM kv WHERE id = 1",
                        "query_result": [
                            { "id": 1, "v": 7 }
                        ],
                        "query_result_elle": [
                            { "id": 1, "v": [3, 7] }
                        ]
                    },
                    {
                        "op": "select",
                        "stmt": "SELECT * FROM kv WHERE id = 2",
                        "query_result": [
                            { "id": 2, "v": null }
                        ],
                        "query_result_elle": [
                            { "id": 2, "v": [] }
                        ]
                    }
                ],
                "success": true,
                "session_id": 1
            }
        ])
    );
    Ok(())
}

#[test]
fn run_verifier_on_representative_elle_history() -> Result<()> {
    let root = repo_root();
    let sample = root.join(
        "../plume/History/reproduce/viper/history3-4-1-2-aborted-read/history.edn",
    );
    let parsed = parse_elle_history_file(&sample)?;
    println!("history: {}", sample.strip_prefix(&root)?.display());
    println!(
        "decoded: sessions={} transactions={} events={}",
        parsed.stats.session_count, parsed.stats.transaction_count, parsed.stats.event_count
    );

    let workload_dir = TempWorkloadDir::from_workload("list-append-gh-30", &parsed.workload)?;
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
