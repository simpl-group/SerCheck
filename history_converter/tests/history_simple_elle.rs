use anyhow::Result;
use history_converter::history_adapter::{InitValue, parse_simple_elle_history_text};
use serde_json::json;
use verifier_rs::run_enumerative_dfs;

mod common;

#[test]
fn parse_synthetic_simple_elle_history() -> Result<()> {
    let fixture = "\
7
2 200 A 4 2
2 200 A 5 5
1 100 R 4 0
1 100 R 5 2 2 5
1 100 A 4 0
2 201 A 4 10
2 201 R 4 2 2 10
";

    let parsed = parse_simple_elle_history_text(fixture)?;

    println!("== synthetic simple-elle ==");
    println!("known_ww: {:?}", parsed.known_ww);
    println!(
        "{}",
        common::history::render_workload_preview(&parsed.stats, &parsed.workload, 4, 4, 4)?
    );

    assert_eq!(parsed.init_value, InitValue::Null);
    assert_eq!(parsed.stats.session_count, 2);
    assert_eq!(parsed.stats.transaction_count, 3);
    assert_eq!(parsed.stats.event_count, 7);
    assert_eq!(parsed.known_ww, vec![(5, 2, 5), (4, 2, 10)]);
    assert_eq!(
        parsed.workload.init_json,
        json!({
            "kv": [
                { "id": 4, "v": null },
                { "id": 5, "v": null }
            ]
        })
    );
    assert_eq!(parsed.workload.final_json, json!({ "kv": [] }));
    Ok(())
}

#[test]
fn simple_elle_maps_empty_reads_to_null_and_emits_empty_final_state() -> Result<()> {
    let fixture = "\
3
1 100 R 1 0
2 200 A 1 7
2 200 R 1 1 7
";

    let parsed = parse_simple_elle_history_text(fixture)?;
    assert_eq!(
        parsed.workload.schema_json,
        json!({
            "kv": {
                "columns": [
                    { "name": "id", "type": "Int" },
                    { "name": "v", "type": "Int" }
                ],
                "row_id_columns": ["id"]
            }
        })
    );
    assert_eq!(
        parsed.workload.init_json,
        json!({
            "kv": [
                { "id": 1, "v": null }
            ]
        })
    );
    assert_eq!(
        parsed.workload.history_json,
        json!([
            {
                "obs": [
                    {
                        "op": "select",
                        "stmt": "SELECT * FROM kv WHERE id = 1",
                        "query_result_elle": [
                            { "id": 1, "v": [] }
                        ],
                        "query_result": [
                            { "id": 1, "v": null }
                        ]
                    }
                ],
                "success": true,
                "session_id": 1
            },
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
                        "query_result_elle": [
                            { "id": 1, "v": [7] }
                        ],
                        "query_result": [
                            { "id": 1, "v": 7 }
                        ]
                    }
                ],
                "success": true,
                "session_id": 2
            }
        ])
    );
    assert_eq!(parsed.workload.final_json, json!({ "kv": [] }));
    Ok(())
}

#[test]
fn uses_null_init_and_empty_final_state_for_simple_elle() -> Result<()> {
    let parsed = parse_simple_elle_history_text(
        "\
1
1 100 R 4 0
",
    )?;

    assert_eq!(parsed.init_value, InitValue::Null);
    assert_eq!(
        parsed.workload.init_json,
        json!({
            "kv": [
                { "id": 4, "v": null }
            ]
        })
    );
    assert_eq!(parsed.workload.final_json, json!({ "kv": [] }));
    Ok(())
}

#[test]
fn run_verifier_on_synthetic_simple_elle_history() -> Result<()> {
    let fixture = "\
3
1 100 R 1 0
2 200 A 1 7
2 200 R 1 1 7
";

    let parsed = parse_simple_elle_history_text(fixture)?;
    println!(
        "decoded: sessions={} transactions={} events={}",
        parsed.stats.session_count, parsed.stats.transaction_count, parsed.stats.event_count
    );

    let workload_dir = common::temp_workload::TempWorkloadDir::from_workload(
        "simple_elle_verifier",
        &parsed.workload,
    )?;
    let result = run_enumerative_dfs(workload_dir.path(), false, None, true, true, false, true)?;

    println!(
        "verifier: satisfiable={} tx_order={:?}",
        result.satisfiable, result.tx_order
    );

    assert!(result.satisfiable);
    assert_eq!(result.tx_order, Some(vec![1, 2]));
    Ok(())
}
