use anyhow::Result;
use common::temp_workload::TempWorkloadDir;
use serde_json::{Value, json};
use verifier_rs::run_enumerative_dfs;

mod common;

fn run_workload(dir: &TempWorkloadDir) -> Result<verifier_rs::VerifierResult> {
    run_enumerative_dfs(dir.path(), false, None, true, true, false, false)
}

fn schema_json() -> Value {
    json!({
        "calc": {
            "columns": [
                { "name": "id", "type": "Int" },
                { "name": "a", "type": "Int" },
                { "name": "b", "type": "Int" },
                { "name": "q", "type": "Float" }
            ],
            "row_id_columns": ["id"]
        }
    })
}

#[test]
fn supports_arithmetic_in_update_where_and_select_projection() -> Result<()> {
    let workload = TempWorkloadDir::from_parts(
        "expr_arithmetic",
        schema_json(),
        json!([
            {
                "obs": [
                    {
                        "op": "update",
                        "stmt": "UPDATE calc SET a = a + b * 2, q = a / 2 WHERE id = 1 AND a - b = 7",
                        "query_result": []
                    },
                    {
                        "op": "select",
                        "stmt": "SELECT a - b AS diff, a * b AS prod, a / 2 AS half, a % b AS rem FROM calc WHERE id = 1 AND a + b = 19",
                        "query_result": [
                            { "diff": 13, "prod": 48, "half": 8.0, "rem": 1 }
                        ]
                    }
                ],
                "success": true,
                "session_id": 1
            }
        ]),
        json!({
            "calc": [
                { "id": 1, "a": 10, "b": 3, "q": null }
            ]
        }),
        json!({
            "calc": [
                { "id": 1, "a": 16, "b": 3, "q": 5.0 }
            ]
        }),
    )?;

    let result = run_workload(&workload)?;

    assert!(result.satisfiable);
    assert_eq!(result.tx_order, Some(vec![1]));
    Ok(())
}

#[test]
fn arithmetic_nulls_propagate() -> Result<()> {
    let workload = TempWorkloadDir::from_parts(
        "expr_arithmetic_nulls",
        schema_json(),
        json!([
            {
                "obs": [
                    {
                        "op": "select",
                        "stmt": "SELECT a + b AS sum FROM calc WHERE (a + b) IS NULL",
                        "query_result": [
                            { "sum": null }
                        ]
                    }
                ],
                "success": true,
                "session_id": 1
            }
        ]),
        json!({
            "calc": [
                { "id": 1, "a": null, "b": 3, "q": null }
            ]
        }),
        json!({
            "calc": [
                { "id": 1, "a": null, "b": 3, "q": null }
            ]
        }),
    )?;

    let result = run_workload(&workload)?;

    assert!(result.satisfiable);
    assert_eq!(result.tx_order, Some(vec![1]));
    Ok(())
}
