use std::collections::BTreeMap;

use serde_json::{Map as JsonMap, Value, json};

use super::types::{AdaptedWorkload, InitValue, ParsedEventType, ParsedSession};

const DEFAULT_TABLE_NAME: &str = "kv";

pub(crate) fn build_workload(
    sessions: &[ParsedSession],
    init_value: InitValue,
    explicit_init_values: &BTreeMap<i64, Option<i64>>,
) -> AdaptedWorkload {
    let default_init_value = init_value.to_workload_value();
    let mut init_values = explicit_init_values.clone();
    for transaction in sessions.iter().flat_map(|session| &session.transactions) {
        for event in &transaction.events {
            init_values.entry(event.key).or_insert(default_init_value);
        }
    }

    let init_rows = init_values
        .iter()
        .map(|(&key, &value)| kv_row_json(key, value))
        .collect::<Vec<_>>();
    let mut history_entries = Vec::new();

    for session in sessions {
        for transaction in &session.transactions {
            let mut observations = Vec::new();
            for event in &transaction.events {
                match event.event_type {
                    ParsedEventType::Write => {
                        observations.push(json!({
                            "op": "update",
                            "stmt": format!(
                                "UPDATE {DEFAULT_TABLE_NAME} SET v = {} WHERE id = {}",
                                sql_value_literal(event.value),
                                event.key
                            ),
                            "query_result": [],
                            "affected_rows": 1
                        }));
                    }
                    ParsedEventType::Read => {
                        let mut observation = JsonMap::new();
                        observation.insert("op".to_string(), Value::from("select"));
                        observation.insert(
                            "stmt".to_string(),
                            Value::from(format!(
                                "SELECT * FROM {DEFAULT_TABLE_NAME} WHERE id = {}",
                                event.key
                            )),
                        );
                        observation.insert(
                            "query_result".to_string(),
                            Value::Array(vec![kv_row_json(event.key, event.value)]),
                        );
                        if let Some(values) = &event.query_result_elle {
                            observation.insert(
                                "query_result_elle".to_string(),
                                Value::Array(vec![kv_row_elle_json(event.key, values)]),
                            );
                        }
                        observations.push(Value::Object(observation));
                    }
                }
            }

            history_entries.push(json!({
                "obs": observations,
                "success": true,
                "session_id": transaction.session_id
            }));
        }
    }

    AdaptedWorkload {
        schema_json: json!({
            DEFAULT_TABLE_NAME: {
                "columns": [
                    { "name": "id", "type": "Int" },
                    { "name": "v", "type": "Int" }
                ],
                "row_id_columns": ["id"]
            }
        }),
        history_json: Value::Array(history_entries),
        init_json: json!({ DEFAULT_TABLE_NAME: init_rows }),
        final_json: json!({ DEFAULT_TABLE_NAME: [] }),
    }
}

fn kv_row_json(id: i64, value: Option<i64>) -> Value {
    let mut row = JsonMap::new();
    row.insert("id".to_string(), Value::from(id));
    row.insert(
        "v".to_string(),
        value.map(Value::from).unwrap_or(Value::Null),
    );
    Value::Object(row)
}

fn kv_row_elle_json(id: i64, values: &[i64]) -> Value {
    let mut row = JsonMap::new();
    row.insert("id".to_string(), Value::from(id));
    row.insert(
        "v".to_string(),
        Value::Array(values.iter().copied().map(Value::from).collect()),
    );
    Value::Object(row)
}

fn sql_value_literal(value: Option<i64>) -> String {
    match value {
        Some(value) => value.to_string(),
        None => "NULL".to_string(),
    }
}
