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
        "users": {
            "columns": [
                { "name": "id", "type": "Int" },
                { "name": "name", "type": "String" }
            ],
            "row_id_columns": ["id"]
        },
        "orders": {
            "columns": [
                { "name": "id", "type": "Int" },
                { "name": "user_id", "type": "Int" },
                { "name": "item", "type": "String" }
            ],
            "row_id_columns": ["id"]
        }
    })
}

fn init_json() -> Value {
    json!({
        "users": [
            { "id": 1, "name": "alice" },
            { "id": 2, "name": "bob" }
        ],
        "orders": [
            { "id": 10, "user_id": 1, "item": "book" },
            { "id": 11, "user_id": 1, "item": "pen" },
            { "id": 12, "user_id": 3, "item": "bag" }
        ]
    })
}

#[test]
fn supports_products_and_join_types() -> Result<()> {
    let workload = TempWorkloadDir::from_parts(
        "multi_table_join_types",
        schema_json(),
        json!([
            {
                "obs": [
                    {
                        "op": "select",
                        "stmt": "SELECT u.name AS name, o.item AS item FROM users u, orders o WHERE u.id = 1 AND o.id = 10",
                        "query_result": [
                            { "name": "alice", "item": "book" }
                        ]
                    },
                    {
                        "op": "select",
                        "stmt": "SELECT u.name AS name, o.item AS item FROM users u CROSS JOIN orders o WHERE u.id = 1 AND o.id = 11",
                        "query_result": [
                            { "name": "alice", "item": "pen" }
                        ]
                    },
                    {
                        "op": "select",
                        "stmt": "SELECT u.id AS user_id, o.item AS item FROM users u INNER JOIN orders o ON u.id = o.user_id",
                        "query_result": [
                            { "user_id": 1, "item": "book" },
                            { "user_id": 1, "item": "pen" }
                        ]
                    },
                    {
                        "op": "select",
                        "stmt": "SELECT u.name AS name, o.item AS item FROM users u LEFT JOIN orders o ON u.id = o.user_id",
                        "query_result": [
                            { "name": "alice", "item": "book" },
                            { "name": "alice", "item": "pen" },
                            { "name": "bob", "item": null }
                        ]
                    },
                    {
                        "op": "select",
                        "stmt": "SELECT u.name AS name, o.item AS item FROM users u RIGHT JOIN orders o ON u.id = o.user_id",
                        "query_result": [
                            { "name": "alice", "item": "book" },
                            { "name": "alice", "item": "pen" },
                            { "name": null, "item": "bag" }
                        ]
                    },
                    {
                        "op": "select",
                        "stmt": "SELECT u.name AS name, o.item AS item FROM users u FULL OUTER JOIN orders o ON u.id = o.user_id",
                        "query_result": [
                            { "name": "alice", "item": "book" },
                            { "name": "alice", "item": "pen" },
                            { "name": "bob", "item": null },
                            { "name": null, "item": "bag" }
                        ]
                    }
                ],
                "success": true,
                "session_id": 1
            }
        ]),
        init_json(),
        init_json(),
    )?;

    let result = run_workload(&workload)?;

    assert!(result.satisfiable);
    assert_eq!(result.tx_order, Some(vec![1]));
    Ok(())
}

#[test]
fn supports_projection_naming_rules() -> Result<()> {
    let workload = TempWorkloadDir::from_parts(
        "multi_table_projection_names",
        schema_json(),
        json!([
            {
                "obs": [
                    {
                        "op": "select",
                        "stmt": "SELECT name FROM users WHERE id = 1",
                        "query_result": [
                            { "name": "alice" }
                        ]
                    },
                    {
                        "op": "select",
                        "stmt": "SELECT u.id, o.id FROM users u JOIN orders o ON u.id = o.user_id WHERE o.id = 10",
                        "query_result": [
                            { "u.id": 1, "o.id": 10 }
                        ]
                    },
                    {
                        "op": "select",
                        "stmt": "SELECT u.id AS user_id, o.id AS order_id FROM users u JOIN orders o ON u.id = o.user_id WHERE o.id = 10",
                        "query_result": [
                            { "user_id": 1, "order_id": 10 }
                        ]
                    }
                ],
                "success": true,
                "session_id": 1
            }
        ]),
        init_json(),
        init_json(),
    )?;

    let result = run_workload(&workload)?;

    assert!(result.satisfiable);
    assert_eq!(result.tx_order, Some(vec![1]));
    Ok(())
}

#[test]
fn ambiguous_unqualified_join_column_is_error() -> Result<()> {
    let workload = TempWorkloadDir::from_parts(
        "multi_table_ambiguous_column",
        schema_json(),
        json!([
            {
                "obs": [
                    {
                        "op": "select",
                        "stmt": "SELECT id FROM users u JOIN orders o ON u.id = o.user_id",
                        "query_result": []
                    }
                ],
                "success": true,
                "session_id": 1
            }
        ]),
        init_json(),
        init_json(),
    )?;

    let err = run_workload(&workload).expect_err("ambiguous column should fail");
    assert!(err.to_string().contains("ambiguous column id"));
    Ok(())
}

#[test]
fn writes_mutate_only_their_target_table() -> Result<()> {
    let workload = TempWorkloadDir::from_parts(
        "multi_table_write_targets",
        schema_json(),
        json!([
            {
                "obs": [
                    {
                        "op": "update",
                        "stmt": "UPDATE users SET name = 'ann' WHERE id = 1",
                        "query_result": []
                    },
                    {
                        "op": "delete",
                        "stmt": "DELETE FROM orders WHERE id = 10",
                        "query_result": []
                    },
                    {
                        "op": "insert",
                        "stmt": "INSERT INTO orders (id, user_id, item) VALUES (13, 2, 'cup')",
                        "query_result": []
                    }
                ],
                "success": true,
                "session_id": 1
            }
        ]),
        init_json(),
        json!({
            "users": [
                { "id": 1, "name": "ann" },
                { "id": 2, "name": "bob" }
            ],
            "orders": [
                { "id": 11, "user_id": 1, "item": "pen" },
                { "id": 12, "user_id": 3, "item": "bag" },
                { "id": 13, "user_id": 2, "item": "cup" }
            ]
        }),
    )?;

    let result = run_workload(&workload)?;

    assert!(result.satisfiable);
    assert_eq!(result.tx_order, Some(vec![1]));
    Ok(())
}

#[test]
fn missing_table_snapshots_default_to_empty() -> Result<()> {
    let workload = TempWorkloadDir::from_parts(
        "multi_table_missing_snapshot_table",
        schema_json(),
        json!([
            {
                "obs": [
                    {
                        "op": "select",
                        "stmt": "SELECT * FROM orders",
                        "query_result": []
                    }
                ],
                "success": true,
                "session_id": 1
            }
        ]),
        json!({
            "users": [
                { "id": 1, "name": "alice" }
            ]
        }),
        json!({
            "users": [
                { "id": 1, "name": "alice" }
            ]
        }),
    )?;

    let result = run_workload(&workload)?;

    assert!(result.satisfiable);
    assert_eq!(result.tx_order, Some(vec![1]));
    Ok(())
}
