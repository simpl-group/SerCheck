use std::path::PathBuf;

use anyhow::Result;
use serde_json::json;
use verifier_rs::{ExtraType, analyze_transaction_dependencies, logs, run_enumerative_dfs, schema};

mod common;

use common::temp_workload::TempWorkloadDir;

fn kv_schema_json() -> serde_json::Value {
    json!({
        "kv": {
            "columns": [
                { "name": "id", "type": "Int" },
                { "name": "v", "type": "Int" }
            ],
            "row_id_columns": ["id"]
        }
    })
}

fn write_id_schema_json() -> serde_json::Value {
    json!({
        "iso": {
            "columns": [
                { "name": "id", "type": "Int" },
                { "name": "a", "type": "Int" },
                { "name": "b", "type": "Int" },
                { "name": "c", "type": "String" },
                { "name": "write_id_curr", "type": "Int" },
                { "name": "write_id_last", "type": "Int" }
            ],
            "row_id_columns": ["id"]
        }
    })
}

#[test]
fn kv_extra_analysis_finds_wr_dependency() -> Result<()> {
    let workload = TempWorkloadDir::from_parts(
        "kv_extra_analysis",
        kv_schema_json(),
        json!([
            {
                "obs": [
                    {
                        "op": "update",
                        "stmt": "UPDATE kv SET v = 7 WHERE id = 1",
                        "query_result": [],
                        "affected_rows": 1
                    }
                ],
                "success": true,
                "session_id": 1
            },
            {
                "obs": [
                    {
                        "op": "select",
                        "stmt": "SELECT * FROM kv WHERE id = 1",
                        "query_result": [
                            { "id": 1, "v": 7 }
                        ]
                    }
                ],
                "success": true,
                "session_id": 2
            }
        ]),
        json!({
            "kv": [
                { "id": 1, "v": null }
            ]
        }),
        json!({
            "kv": [
                { "id": 1, "v": 7 }
            ]
        }),
    )?;

    let schema = schema::read_schema(workload.path().join("schema.json"))?;
    let logs = logs::read_logs(workload.path().join("history.log"), &schema)?;
    let init = logs::read_table(workload.path().join("init.json"), &schema)?;
    let predecessors = analyze_transaction_dependencies(&schema, &logs, &init.rows, ExtraType::Kv)?;

    assert_eq!(predecessors, vec![vec![], vec![0]]);
    Ok(())
}

#[test]
fn kv_extra_analysis_finds_initial_read_rw_dependency() -> Result<()> {
    let workload = TempWorkloadDir::from_parts(
        "kv_extra_initial_read_rw",
        kv_schema_json(),
        json!([
            {
                "obs": [
                    {
                        "op": "select",
                        "stmt": "SELECT * FROM kv WHERE id = 1",
                        "query_result": [
                            { "id": 1, "v": 0 }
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
                    }
                ],
                "success": true,
                "session_id": 2
            }
        ]),
        json!({
            "kv": [
                { "id": 1, "v": 0 }
            ]
        }),
        json!({
            "kv": [
                { "id": 1, "v": 7 }
            ]
        }),
    )?;

    let schema = schema::read_schema(workload.path().join("schema.json"))?;
    let logs = logs::read_logs(workload.path().join("history.log"), &schema)?;
    let init = logs::read_table(workload.path().join("init.json"), &schema)?;
    let predecessors = analyze_transaction_dependencies(&schema, &logs, &init.rows, ExtraType::Kv)?;

    assert_eq!(predecessors, vec![vec![], vec![0]]);
    Ok(())
}

#[test]
fn elle_extra_dependencies_change_dfs_order() -> Result<()> {
    let workload = TempWorkloadDir::from_parts(
        "elle_extra_order",
        kv_schema_json(),
        json!([
            {
                "obs": [
                    {
                        "op": "update",
                        "stmt": "UPDATE kv SET v = 2 WHERE id = 1",
                        "query_result": [],
                        "affected_rows": 1
                    }
                ],
                "success": true,
                "session_id": 1
            },
            {
                "obs": [
                    {
                        "op": "select",
                        "stmt": "SELECT * FROM kv WHERE id = 1",
                        "query_result": [
                            { "id": 1, "v": 2 }
                        ],
                        "query_result_elle": [
                            { "id": 1, "v": [1, 2] }
                        ]
                    }
                ],
                "success": true,
                "session_id": 2
            },
            {
                "obs": [
                    {
                        "op": "update",
                        "stmt": "UPDATE kv SET v = 1 WHERE id = 1",
                        "query_result": [],
                        "affected_rows": 1
                    }
                ],
                "success": true,
                "session_id": 3
            }
        ]),
        json!({
            "kv": [
                { "id": 1, "v": null }
            ]
        }),
        json!({
            "kv": [
                { "id": 1, "v": null }
            ]
        }),
    )?;

    let plain = run_enumerative_dfs(workload.path(), false, None, true, true, false, true)?;
    let extra = run_enumerative_dfs(
        workload.path(),
        true,
        Some(ExtraType::Elle),
        true,
        true,
        false,
        true,
    )?;

    assert!(plain.satisfiable);
    assert_eq!(plain.tx_order, Some(vec![1, 2, 3]));
    assert!(extra.satisfiable);
    assert_eq!(extra.tx_order, Some(vec![3, 1, 2]));
    Ok(())
}

#[test]
fn write_id_extra_dependencies_change_dfs_order() -> Result<()> {
    let workload = TempWorkloadDir::from_parts(
        "write_id_extra_order",
        write_id_schema_json(),
        json!([
            {
                "obs": [
                    {
                        "op": "update",
                        "stmt": "UPDATE iso SET a = 6, write_id_curr = 3, write_id_last = write_id_curr WHERE id = 2 RETURNING id, a, b, c, write_id_curr, write_id_last",
                        "query_result": [
                            {
                                "id": 2,
                                "a": 6,
                                "b": 5,
                                "c": "y",
                                "write_id_curr": 3,
                                "write_id_last": 2
                            }
                        ],
                        "affected_rows": 1,
                        "write_id": 3
                    }
                ],
                "success": true,
                "session_id": 1
            },
            {
                "obs": [
                    {
                        "op": "update",
                        "stmt": "UPDATE iso SET a = 1, write_id_curr = 2, write_id_last = write_id_curr WHERE id = 1 RETURNING id, a, b, c, write_id_curr, write_id_last",
                        "query_result": [
                            {
                                "id": 1,
                                "a": 1,
                                "b": 0,
                                "c": "x",
                                "write_id_curr": 2,
                                "write_id_last": 1
                            }
                        ],
                        "affected_rows": 1,
                        "write_id": 2
                    }
                ],
                "success": true,
                "session_id": 2
            }
        ]),
        json!({
            "iso": [
                {
                    "id": 1,
                    "a": 0,
                    "b": 0,
                    "c": "x",
                    "write_id_curr": 1,
                    "write_id_last": -1
                },
                {
                    "id": 2,
                    "a": 5,
                    "b": 5,
                    "c": "y",
                    "write_id_curr": 2,
                    "write_id_last": 0
                }
            ]
        }),
        json!({
            "iso": [
                {
                    "id": 1,
                    "a": 1,
                    "b": 0,
                    "c": "x",
                    "write_id_curr": 2,
                    "write_id_last": 1
                },
                {
                    "id": 2,
                    "a": 6,
                    "b": 5,
                    "c": "y",
                    "write_id_curr": 3,
                    "write_id_last": 2
                }
            ]
        }),
    )?;

    let plain = run_enumerative_dfs(workload.path(), false, None, true, true, false, false)?;
    let extra = run_enumerative_dfs(
        workload.path(),
        true,
        Some(ExtraType::WriteId),
        true,
        true,
        false,
        false,
    )?;

    assert!(plain.satisfiable);
    assert_eq!(plain.tx_order, Some(vec![1, 2]));
    assert!(extra.satisfiable);
    assert_eq!(extra.tx_order, Some(vec![2, 1]));
    Ok(())
}

#[test]
fn write_id_returning_checks_write_result_images() -> Result<()> {
    let workload = TempWorkloadDir::from_parts(
        "write_id_returning_images",
        write_id_schema_json(),
        json!([
            {
                "obs": [
                    {
                        "op": "update",
                        "stmt": "UPDATE iso SET a = 11, write_id_curr = 10, write_id_last = write_id_curr WHERE id = 1 RETURNING id, a, b, c, write_id_curr, write_id_last",
                        "query_result": [
                            {
                                "id": 1,
                                "a": 11,
                                "b": 10,
                                "c": "x",
                                "write_id_curr": 10,
                                "write_id_last": 1
                            }
                        ],
                        "affected_rows": 1,
                        "write_id": 10
                    }
                ],
                "success": true,
                "session_id": 1
            },
            {
                "obs": [
                    {
                        "op": "delete",
                        "stmt": "DELETE FROM iso WHERE id = 2 RETURNING id, a, b, c, write_id_curr, write_id_last",
                        "query_result": [
                            {
                                "id": 2,
                                "a": 2,
                                "b": 20,
                                "c": "y",
                                "write_id_curr": 4,
                                "write_id_last": -1
                            }
                        ],
                        "affected_rows": 1,
                        "write_id": 11
                    }
                ],
                "success": true,
                "session_id": 2
            },
            {
                "obs": [
                    {
                        "op": "insert",
                        "stmt": "INSERT INTO iso (id, a, b, c, write_id_curr, write_id_last) VALUES (3, 30, 300, 'z', 20, -1) RETURNING id, a, b, c, write_id_curr, write_id_last",
                        "query_result": [
                            {
                                "id": 3,
                                "a": 30,
                                "b": 300,
                                "c": "z",
                                "write_id_curr": 20,
                                "write_id_last": -1
                            }
                        ],
                        "affected_rows": 1,
                        "write_id": 20
                    }
                ],
                "success": true,
                "session_id": 3
            }
        ]),
        json!({
            "iso": [
                {
                    "id": 1,
                    "a": 1,
                    "b": 10,
                    "c": "x",
                    "write_id_curr": 1,
                    "write_id_last": -1
                },
                {
                    "id": 2,
                    "a": 2,
                    "b": 20,
                    "c": "y",
                    "write_id_curr": 4,
                    "write_id_last": -1
                }
            ]
        }),
        json!({
            "iso": [
                {
                    "id": 1,
                    "a": 11,
                    "b": 10,
                    "c": "x",
                    "write_id_curr": 10,
                    "write_id_last": 1
                },
                {
                    "id": 3,
                    "a": 30,
                    "b": 300,
                    "c": "z",
                    "write_id_curr": 20,
                    "write_id_last": -1
                }
            ]
        }),
    )?;

    let result = run_enumerative_dfs(
        workload.path(),
        true,
        Some(ExtraType::WriteId),
        true,
        true,
        false,
        false,
    )?;

    assert!(result.satisfiable);
    assert_eq!(result.tx_order, Some(vec![1, 2, 3]));
    Ok(())
}

#[test]
fn write_id_returning_mismatch_prunes_before_later_write() -> Result<()> {
    let workload = TempWorkloadDir::from_parts(
        "write_id_returning_mismatch_prunes",
        write_id_schema_json(),
        json!([
            {
                "obs": [
                    {
                        "op": "update",
                        "stmt": "UPDATE iso SET a = 2, write_id_curr = 2, write_id_last = write_id_curr WHERE id = 1 RETURNING id, a, b, c, write_id_curr, write_id_last",
                        "query_result": [
                            {
                                "id": 1,
                                "a": 999,
                                "b": 0,
                                "c": "x",
                                "write_id_curr": 2,
                                "write_id_last": 1
                            }
                        ],
                        "affected_rows": 1,
                        "write_id": 2
                    },
                    {
                        "op": "update",
                        "stmt": "UPDATE iso SET missing = 1 WHERE id = 1",
                        "query_result": [],
                        "affected_rows": 1,
                        "write_id": 3
                    }
                ],
                "success": true,
                "session_id": 1
            }
        ]),
        json!({
            "iso": [
                {
                    "id": 1,
                    "a": 1,
                    "b": 0,
                    "c": "x",
                    "write_id_curr": 1,
                    "write_id_last": -1
                }
            ]
        }),
        json!({
            "iso": [
                {
                    "id": 1,
                    "a": 1,
                    "b": 0,
                    "c": "x",
                    "write_id_curr": 1,
                    "write_id_last": -1
                }
            ]
        }),
    )?;

    let result = run_enumerative_dfs(
        workload.path(),
        true,
        Some(ExtraType::WriteId),
        true,
        true,
        false,
        true,
    )?;

    assert!(!result.satisfiable);
    Ok(())
}

#[test]
fn write_id_returning_mismatch_marks_no_partial_search_unsat() -> Result<()> {
    let workload = TempWorkloadDir::from_parts(
        "write_id_returning_mismatch_no_partial",
        write_id_schema_json(),
        json!([
            {
                "obs": [
                    {
                        "op": "update",
                        "stmt": "UPDATE iso SET a = 2, write_id_curr = 2, write_id_last = write_id_curr WHERE id = 1 RETURNING id, a, b, c, write_id_curr, write_id_last",
                        "query_result": [
                            {
                                "id": 1,
                                "a": 999,
                                "b": 0,
                                "c": "x",
                                "write_id_curr": 2,
                                "write_id_last": 1
                            }
                        ],
                        "affected_rows": 1,
                        "write_id": 2
                    }
                ],
                "success": true,
                "session_id": 1
            }
        ]),
        json!({
            "iso": [
                {
                    "id": 1,
                    "a": 1,
                    "b": 0,
                    "c": "x",
                    "write_id_curr": 1,
                    "write_id_last": -1
                }
            ]
        }),
        json!({
            "iso": [
                {
                    "id": 1,
                    "a": 1,
                    "b": 0,
                    "c": "x",
                    "write_id_curr": 1,
                    "write_id_last": -1
                }
            ]
        }),
    )?;

    let result = run_enumerative_dfs(
        workload.path(),
        true,
        Some(ExtraType::WriteId),
        true,
        false,
        false,
        true,
    )?;

    assert!(!result.satisfiable);
    Ok(())
}

#[test]
fn run_verifier_with_write_id_history() -> Result<()> {
    let log_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../workload/logs/log");

    let plain = run_enumerative_dfs(&log_dir, false, None, true, true, false, false)?;
    let extra = run_enumerative_dfs(
        &log_dir,
        true,
        Some(ExtraType::WriteId),
        true,
        true,
        false,
        false,
    )?;
    println!(
        "plain: {:?}, extra: {:?}",
        plain.satisfiable, extra.satisfiable
    );
    Ok(())
}
