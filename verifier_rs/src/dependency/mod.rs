use std::collections::{BTreeSet, HashMap};

use anyhow::{Result, anyhow, bail};
use clap::ValueEnum;
use serde_json::Value;

use crate::logs::{JsonRow, LogEntry, Observation, Operation};
use crate::schema::TableSchema;
use crate::sql::{LiteralValue, SimpleExpr, StatementKind, UpdateStmt};

#[derive(Clone, Copy, Debug, PartialEq, Eq, ValueEnum)]
pub enum ExtraType {
    Kv,
    Elle,
    #[value(name = "write_id", alias = "write-id")]
    WriteId,
}

pub fn analyze_transaction_dependencies(
    schema: &TableSchema,
    logs: &[LogEntry],
    init_rows: &[JsonRow],
    extra_type: ExtraType,
) -> Result<Vec<Vec<usize>>> {
    let edges = match extra_type {
        ExtraType::Kv => analyze_kv_dependencies(schema, logs, init_rows)?,
        ExtraType::Elle => analyze_elle_dependencies(schema, logs, init_rows)?,
        ExtraType::WriteId => analyze_write_id_dependencies(schema, logs)?,
    };

    let mut predecessors = vec![Vec::new(); logs.len()];
    for (before_tx, after_tx) in edges {
        if before_tx == after_tx {
            continue;
        }
        predecessors[after_tx].push(before_tx);
    }
    for tx_predecessors in &mut predecessors {
        tx_predecessors.sort_unstable();
        tx_predecessors.dedup();
    }
    Ok(predecessors)
}

fn analyze_kv_dependencies(
    schema: &TableSchema,
    logs: &[LogEntry],
    init_rows: &[JsonRow],
) -> Result<BTreeSet<(usize, usize)>> {
    validate_kv_schema(schema)?;
    let writes_by_key_value = collect_unique_kv_writes(logs)?;
    let writes_by_key = collect_kv_writes_by_key(&writes_by_key_value);
    let initial_values = collect_kv_initial_values(init_rows)?;

    let mut edges = BTreeSet::new();
    for (tx_idx, entry) in logs.iter().enumerate() {
        for observation in &entry.observations {
            for key_value in extract_kv_read_key_values(observation)? {
                if let Some(&writer_tx) = writes_by_key_value.get(&key_value) {
                    if writer_tx != tx_idx {
                        edges.insert((writer_tx, tx_idx));
                    }
                } else if initial_values.get(&key_value.0) == Some(&Some(key_value.1)) {
                    if let Some(writer_txs) = writes_by_key.get(&key_value.0) {
                        for &writer_tx in writer_txs {
                            if writer_tx != tx_idx {
                                edges.insert((tx_idx, writer_tx));
                            }
                        }
                    }
                }
            }
        }
    }

    Ok(edges)
}

fn analyze_elle_dependencies(
    schema: &TableSchema,
    logs: &[LogEntry],
    init_rows: &[JsonRow],
) -> Result<BTreeSet<(usize, usize)>> {
    validate_kv_schema(schema)?;
    let writes_by_key_value = collect_unique_kv_writes(logs)?;
    let writes_by_key = collect_kv_writes_by_key(&writes_by_key_value);
    let initial_values = collect_kv_initial_values(init_rows)?;

    let mut edges = BTreeSet::new();
    for (tx_idx, entry) in logs.iter().enumerate() {
        for observation in &entry.observations {
            for key_value in extract_kv_read_key_values(observation)? {
                if let Some(&writer_tx) = writes_by_key_value.get(&key_value) {
                    if writer_tx != tx_idx {
                        edges.insert((writer_tx, tx_idx));
                    }
                } else if initial_values.get(&key_value.0) == Some(&Some(key_value.1)) {
                    if let Some(writer_txs) = writes_by_key.get(&key_value.0) {
                        for &writer_tx in writer_txs {
                            if writer_tx != tx_idx {
                                edges.insert((tx_idx, writer_tx));
                            }
                        }
                    }
                }
            }

            for (key, values) in extract_elle_read_lists(observation)? {
                for window in values.windows(2) {
                    let previous_value = (key, window[0]);
                    let next_value = (key, window[1]);
                    let Some(&before_tx) = writes_by_key_value.get(&previous_value) else {
                        continue;
                    };
                    let Some(&after_tx) = writes_by_key_value.get(&next_value) else {
                        continue;
                    };
                    if before_tx != after_tx {
                        edges.insert((before_tx, after_tx));
                    }
                }
            }
        }
    }

    Ok(edges)
}

fn analyze_write_id_dependencies(
    schema: &TableSchema,
    logs: &[LogEntry],
) -> Result<BTreeSet<(usize, usize)>> {
    if !schema.has_write_id_columns() {
        bail!("write_id extra mode requires write_id_curr and write_id_last columns in schema");
    }

    let mut write_id_to_tx = HashMap::new();
    for (tx_idx, entry) in logs.iter().enumerate() {
        for observation in &entry.observations {
            if is_write_operation(observation.operation) {
                let write_id = observation.write_id.ok_or_else(|| {
                    anyhow!("write_id extra mode requires write_id on every write observation")
                })?;
                if write_id_to_tx.insert(write_id, tx_idx).is_some() {
                    bail!("duplicate write_id {write_id} found in history");
                }
            }
        }
    }

    let mut edges = BTreeSet::new();
    for (tx_idx, entry) in logs.iter().enumerate() {
        for observation in &entry.observations {
            let dependency_column = match observation.operation {
                Operation::Select | Operation::Delete => Some("write_id_curr"),
                Operation::Update => Some("write_id_last"),
                Operation::Insert => None,
            };

            let Some(dependency_column) = dependency_column else {
                continue;
            };

            for row in &observation.query_result {
                let Some(write_id) =
                    row_i64_field(row, dependency_column, "write_id dependency row")?
                else {
                    continue;
                };
                if let Some(&before_tx) = write_id_to_tx.get(&write_id) {
                    if before_tx != tx_idx {
                        edges.insert((before_tx, tx_idx));
                    }
                }
            }
        }
    }

    Ok(edges)
}

fn validate_kv_schema(schema: &TableSchema) -> Result<()> {
    if schema.row_id_columns() != ["id"] {
        bail!("extra dependency mode requires row_id_columns to be [\"id\"]");
    }
    if schema.column_index("id").is_none() || schema.column_index("v").is_none() {
        bail!("extra dependency mode requires id and v columns in schema");
    }
    Ok(())
}

fn collect_unique_kv_writes(logs: &[LogEntry]) -> Result<HashMap<(i64, i64), usize>> {
    let mut writes_by_key_value = HashMap::new();
    for (tx_idx, entry) in logs.iter().enumerate() {
        for observation in &entry.observations {
            let Some(key_value) = extract_kv_write_key_value(observation)? else {
                continue;
            };
            if writes_by_key_value.insert(key_value, tx_idx).is_some() {
                bail!(
                    "duplicate write w({}, {}) found in history",
                    key_value.0,
                    key_value.1
                );
            }
        }
    }
    Ok(writes_by_key_value)
}

fn collect_kv_writes_by_key(
    writes_by_key_value: &HashMap<(i64, i64), usize>,
) -> HashMap<i64, BTreeSet<usize>> {
    let mut writes_by_key = HashMap::new();
    for (&(key, _value), &tx_idx) in writes_by_key_value {
        writes_by_key
            .entry(key)
            .or_insert_with(BTreeSet::new)
            .insert(tx_idx);
    }
    writes_by_key
}

fn collect_kv_initial_values(init_rows: &[JsonRow]) -> Result<HashMap<i64, Option<i64>>> {
    let mut initial_values = HashMap::new();
    for row in init_rows {
        let key = row_required_i64_field(row, "id", "kv init row")?;
        let value = row_i64_field(row, "v", "kv init row")?;
        if initial_values.insert(key, value).is_some() {
            bail!("duplicate initial row for id {key}");
        }
    }
    Ok(initial_values)
}

fn extract_kv_write_key_value(observation: &Observation) -> Result<Option<(i64, i64)>> {
    match &observation.parsed {
        StatementKind::Update(stmt) => Ok(Some((
            extract_id_selection(stmt.selection.as_ref(), "update statement")?,
            extract_update_value(stmt, "v")?,
        ))),
        StatementKind::Select(_) => Ok(None),
        StatementKind::Delete(_) => {
            bail!("kv/elle extra mode only supports update writes, found delete")
        }
        StatementKind::Insert(_) => {
            bail!("kv/elle extra mode only supports update writes, found insert")
        }
    }
}

fn extract_kv_read_key_values(observation: &Observation) -> Result<Vec<(i64, i64)>> {
    if observation.operation != Operation::Select {
        return Ok(Vec::new());
    }

    let mut key_values = Vec::new();
    for row in &observation.query_result {
        let Some(value) = row_i64_field(row, "v", "kv read row")? else {
            continue;
        };
        key_values.push((row_required_i64_field(row, "id", "kv read row")?, value));
    }
    Ok(key_values)
}

fn extract_elle_read_lists(observation: &Observation) -> Result<Vec<(i64, Vec<i64>)>> {
    if observation.operation != Operation::Select {
        return Ok(Vec::new());
    }
    if observation.query_result_elle.is_empty() {
        return Ok(Vec::new());
    }

    observation
        .query_result_elle
        .iter()
        .map(|row| {
            let key = row_required_i64_field(row, "id", "elle read row")?;
            let values = row
                .get("v")
                .ok_or_else(|| anyhow!("elle read row missing v"))?
                .as_array()
                .ok_or_else(|| anyhow!("elle read row v must be an array"))?
                .iter()
                .map(|value| {
                    value
                        .as_i64()
                        .ok_or_else(|| anyhow!("elle read row list value must be an integer"))
                })
                .collect::<Result<Vec<_>>>()?;
            Ok((key, values))
        })
        .collect()
}

fn extract_id_selection(selection: Option<&SimpleExpr>, context: &str) -> Result<i64> {
    let selection = selection.ok_or_else(|| anyhow!("{context} missing id selection"))?;
    extract_eq_int(selection, "id").ok_or_else(|| anyhow!("{context} must filter by id = <int>"))
}

fn extract_eq_int(expr: &SimpleExpr, column: &str) -> Option<i64> {
    match expr {
        SimpleExpr::Binary { op, left, right } if *op == crate::sql::BinaryOp::Eq => {
            match (&**left, &**right) {
                (SimpleExpr::Column(name), SimpleExpr::Number(value))
                    if name.qualifier.is_none() && name.name == column =>
                {
                    Some(*value)
                }
                (SimpleExpr::Number(value), SimpleExpr::Column(name))
                    if name.qualifier.is_none() && name.name == column =>
                {
                    Some(*value)
                }
                _ => None,
            }
        }
        _ => None,
    }
}

fn extract_update_value(stmt: &UpdateStmt, column: &str) -> Result<i64> {
    let assignment = stmt
        .assignments
        .iter()
        .find(|assignment| assignment.column == column)
        .ok_or_else(|| anyhow!("update statement missing assignment to {column}"))?;
    literal_i64(&assignment.value, "update assignment")
}

fn literal_i64(expr: &SimpleExpr, context: &str) -> Result<i64> {
    match expr.as_literal() {
        Some(LiteralValue::Int(value)) => Ok(value),
        Some(LiteralValue::Null) => Err(anyhow!("{context} must not be NULL")),
        Some(other) => Err(anyhow!(
            "{context} must be an integer literal, found {other:?}"
        )),
        None => Err(anyhow!("{context} must be a literal")),
    }
}

fn row_required_i64_field(row: &JsonRow, field: &str, context: &str) -> Result<i64> {
    row_i64_field(row, field, context)?
        .ok_or_else(|| anyhow!("{context} field {field} must be a non-null integer"))
}

fn row_i64_field(row: &JsonRow, field: &str, context: &str) -> Result<Option<i64>> {
    match row.get(field) {
        Some(Value::Number(value)) => value
            .as_i64()
            .map(Some)
            .ok_or_else(|| anyhow!("{context} field {field} must be an integer")),
        Some(Value::Null) => Ok(None),
        Some(other) => Err(anyhow!(
            "{context} field {field} must be an integer or NULL, found {other}"
        )),
        None => Err(anyhow!("{context} missing field {field}")),
    }
}

fn is_write_operation(operation: Operation) -> bool {
    matches!(
        operation,
        Operation::Update | Operation::Insert | Operation::Delete
    )
}
