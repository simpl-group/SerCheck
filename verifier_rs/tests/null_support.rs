use anyhow::{Result, anyhow};
use common::temp_workload::TempWorkloadDir;
use serde_json::{Value, json};
use verifier_rs::run_enumerative_dfs;

mod common;

fn run_workload(
    dir: &TempWorkloadDir,
    use_partial_eval: bool,
    no_final_state_check: bool,
) -> Result<verifier_rs::VerifierResult> {
    run_enumerative_dfs(
        dir.path(),
        false,
        None,
        true,
        use_partial_eval,
        false,
        no_final_state_check,
    )
}

fn iso_schema_json() -> Value {
    json!({
        "iso": {
            "columns": [
                { "name": "id", "type": "Int" },
                { "name": "a", "type": "Int" },
                { "name": "b", "type": "Int" },
                { "name": "c", "type": "String" }
            ],
            "row_id_column": "id"
        }
    })
}

fn compound_schema_json() -> Value {
    json!({
        "orders": {
            "columns": [
                { "name": "tenant_id", "type": "Int" },
                { "name": "order_id", "type": "String" },
                { "name": "amount", "type": "Int" }
            ],
            "row_id_columns": ["tenant_id", "order_id"]
        }
    })
}

#[test]
fn supports_nulls_in_init_final_and_observation_rows() -> Result<()> {
    let workload = TempWorkloadDir::from_parts(
        "null_init_final_obs",
        iso_schema_json(),
        json!([
            {
                "obs": [
                    {
                        "op": "select",
                        "stmt": "SELECT * FROM iso WHERE a IS NULL AND c IS NULL",
                        "query_result": [
                            { "id": 1, "a": null, "b": 2, "c": null }
                        ]
                    }
                ],
                "success": true,
                "session_id": 1
            }
        ]),
        json!({
            "iso": [
                { "id": 1, "a": null, "b": 2, "c": null }
            ]
        }),
        json!({
            "iso": [
                { "id": 1, "a": null, "b": 2, "c": null }
            ]
        }),
    )?;

    let result = run_workload(&workload, true, false)?;

    assert!(result.satisfiable);
    assert_eq!(result.tx_order, Some(vec![1]));
    Ok(())
}

#[test]
fn supports_nulls_in_insert_statements() -> Result<()> {
    let workload = TempWorkloadDir::from_parts(
        "null_insert_stmt",
        iso_schema_json(),
        json!([
            {
                "obs": [
                    {
                        "op": "insert",
                        "stmt": "INSERT INTO iso (id, a, b, c) VALUES (1, NULL, 2, NULL)",
                        "query_result": [],
                        "affected_rows": 1
                    },
                    {
                        "op": "select",
                        "stmt": "SELECT * FROM iso WHERE a IS NULL AND c IS NULL",
                        "query_result": [
                            { "id": 1, "a": null, "b": 2, "c": null }
                        ]
                    }
                ],
                "success": true,
                "session_id": 1
            }
        ]),
        json!({ "iso": [] }),
        json!({
            "iso": [
                { "id": 1, "a": null, "b": 2, "c": null }
            ]
        }),
    )?;

    let result = run_workload(&workload, true, false)?;

    assert!(result.satisfiable);
    assert_eq!(result.tx_order, Some(vec![1]));
    Ok(())
}

#[test]
fn null_id_in_table_snapshot_is_error() -> Result<()> {
    let workload = TempWorkloadDir::from_parts(
        "null_id_table",
        iso_schema_json(),
        json!([
            {
                "obs": [],
                "success": true,
                "session_id": 1
            }
        ]),
        json!({
            "iso": [
                { "id": null, "a": 1, "b": 2, "c": "x" }
            ]
        }),
        json!({
            "iso": [
                { "id": null, "a": 1, "b": 2, "c": "x" }
            ]
        }),
    )?;

    let err =
        run_workload(&workload, true, false).expect_err("null id in table snapshot should fail");
    assert!(err.to_string().contains("id"));
    Ok(())
}

#[test]
fn null_id_in_query_result_is_error() -> Result<()> {
    let workload = TempWorkloadDir::from_parts(
        "null_id_query_result",
        iso_schema_json(),
        json!([
            {
                "obs": [
                    {
                        "op": "select",
                        "stmt": "SELECT * FROM iso WHERE id = 1",
                        "query_result": [
                            { "id": null, "a": 1, "b": 2, "c": "x" }
                        ]
                    }
                ],
                "success": true,
                "session_id": 1
            }
        ]),
        json!({
            "iso": [
                { "id": 1, "a": 1, "b": 2, "c": "x" }
            ]
        }),
        json!({
            "iso": [
                { "id": 1, "a": 1, "b": 2, "c": "x" }
            ]
        }),
    )?;

    let err =
        run_workload(&workload, true, false).expect_err("null id in query_result should fail");
    assert!(err.to_string().contains("id"));
    Ok(())
}

#[test]
fn null_id_in_insert_statement_is_error() -> Result<()> {
    let workload = TempWorkloadDir::from_parts(
        "null_id_insert",
        iso_schema_json(),
        json!([
            {
                "obs": [
                    {
                        "op": "insert",
                        "stmt": "INSERT INTO iso (id, a, b, c) VALUES (NULL, 1, 2, 'x')",
                        "query_result": [],
                        "affected_rows": 1
                    }
                ],
                "success": true,
                "session_id": 1
            }
        ]),
        json!({ "iso": [] }),
        json!({ "iso": [] }),
    )?;

    let err = run_workload(&workload, true, false).expect_err("null id in insert should fail");
    assert!(err.to_string().contains("id"));
    Ok(())
}

#[test]
fn null_id_assignment_is_error() -> Result<()> {
    let workload = TempWorkloadDir::from_parts(
        "null_id_update",
        iso_schema_json(),
        json!([
            {
                "obs": [
                    {
                        "op": "update",
                        "stmt": "UPDATE iso SET id = NULL WHERE id = 1",
                        "query_result": [],
                        "affected_rows": 1
                    }
                ],
                "success": true,
                "session_id": 1
            }
        ]),
        json!({
            "iso": [
                { "id": 1, "a": 1, "b": 2, "c": "x" }
            ]
        }),
        json!({
            "iso": [
                { "id": 1, "a": 1, "b": 2, "c": "x" }
            ]
        }),
    )?;

    let err = run_workload(&workload, true, false).expect_err("null id assignment should fail");
    assert!(err.to_string().contains("id"));
    Ok(())
}

#[test]
fn inconsistent_select_short_circuits_before_bad_write() -> Result<()> {
    let workload = TempWorkloadDir::from_parts(
        "select_short_circuit",
        iso_schema_json(),
        json!([
            {
                "obs": [
                    {
                        "op": "select",
                        "stmt": "SELECT * FROM iso WHERE id = 1",
                        "query_result": []
                    },
                    {
                        "op": "update",
                        "stmt": "UPDATE iso SET missing = 1",
                        "query_result": [],
                        "affected_rows": 1
                    }
                ],
                "success": true,
                "session_id": 1
            }
        ]),
        json!({
            "iso": [
                { "id": 1, "a": 1, "b": 2, "c": "x" }
            ]
        }),
        json!({
            "iso": [
                { "id": 1, "a": 1, "b": 2, "c": "x" }
            ]
        }),
    )?;

    let result = run_workload(&workload, true, false)?;
    if result.satisfiable {
        return Err(anyhow!("expected workload to be unsatisfiable"));
    }
    Ok(())
}

#[test]
fn supports_custom_schema_and_row_id_column() -> Result<()> {
    let workload = TempWorkloadDir::from_parts(
        "custom_schema",
        json!({
            "accounts": {
                "columns": [
                    { "name": "pk", "type": "Int" },
                    { "name": "score", "type": "Float" },
                    { "name": "active", "type": "Bool" },
                    { "name": "label", "type": "String" }
                ],
                "row_id_column": "pk"
            }
        }),
        json!([
            {
                "obs": [
                    {
                        "op": "insert",
                        "stmt": "INSERT INTO accounts (pk, score, active, label) VALUES (7, 1.5, TRUE, 'ok')",
                        "query_result": [],
                        "affected_rows": 1
                    },
                    {
                        "op": "select",
                        "stmt": "SELECT * FROM accounts WHERE pk = 7 AND active = TRUE AND score >= 1.5",
                        "query_result": [
                            { "pk": 7, "score": 1.5, "active": true, "label": "ok" }
                        ]
                    }
                ],
                "success": true,
                "session_id": 1
            }
        ]),
        json!({ "accounts": [] }),
        json!({
            "accounts": [
                { "pk": 7, "score": 1.5, "active": true, "label": "ok" }
            ]
        }),
    )?;

    let result = run_workload(&workload, true, false)?;

    assert!(result.satisfiable);
    assert_eq!(result.tx_order, Some(vec![1]));
    Ok(())
}

#[test]
fn supports_compound_row_id_columns() -> Result<()> {
    let workload = TempWorkloadDir::from_parts(
        "compound_row_ids",
        compound_schema_json(),
        json!([
            {
                "obs": [
                    {
                        "op": "insert",
                        "stmt": "INSERT INTO orders (tenant_id, order_id, amount) VALUES (7, 'ord-1', 42)",
                        "query_result": [],
                        "affected_rows": 1
                    },
                    {
                        "op": "select",
                        "stmt": "SELECT * FROM orders WHERE tenant_id = 7 AND order_id = 'ord-1'",
                        "query_result": [
                            { "tenant_id": 7, "order_id": "ord-1", "amount": 42 }
                        ]
                    }
                ],
                "success": true,
                "session_id": 1
            }
        ]),
        json!({ "orders": [] }),
        json!({
            "orders": [
                { "tenant_id": 7, "order_id": "ord-1", "amount": 42 }
            ]
        }),
    )?;

    let result = run_workload(&workload, true, false)?;

    assert!(result.satisfiable);
    assert_eq!(result.tx_order, Some(vec![1]));
    Ok(())
}

#[test]
fn no_final_state_check_allows_mismatched_final_state() -> Result<()> {
    let workload = TempWorkloadDir::from_parts(
        "no_final_state_check_dfs",
        iso_schema_json(),
        json!([
            {
                "obs": [
                    {
                        "op": "insert",
                        "stmt": "INSERT INTO iso (id, a, b, c) VALUES (1, 10, 20, 'x')",
                        "query_result": [],
                        "affected_rows": 1
                    }
                ],
                "success": true,
                "session_id": 1
            }
        ]),
        json!({ "iso": [] }),
        json!({ "iso": [] }),
    )?;

    let default_result = run_workload(&workload, true, false)?;
    assert!(!default_result.satisfiable);

    let relaxed_result = run_workload(&workload, true, true)?;
    assert!(relaxed_result.satisfiable);
    assert_eq!(relaxed_result.tx_order, Some(vec![1]));
    Ok(())
}
