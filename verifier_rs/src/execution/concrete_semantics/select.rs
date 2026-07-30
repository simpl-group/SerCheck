use std::collections::HashMap;

use anyhow::{Result, anyhow};
use serde_json::Value;

use crate::logs::{JsonRow, Observation, Operation};
use crate::schema::{DatabaseSchema, TableSchema};
use crate::sql::{
    ColumnRef, FromNode, JoinKind, ProjectionItem, SelectStmt, SimpleExpr, StatementKind,
};

use super::expr::{eval_expr_to_bool_with, eval_expr_to_value_with};
use super::{DatabaseRids, DatabaseState, RowSnapshot, RowValue};

#[derive(Clone, Debug)]
struct BindingSpec {
    table_name: String,
    qualifier: String,
}

#[derive(Clone, Debug)]
struct RowBinding {
    table_name: String,
    qualifier: String,
    values: Vec<RowValue>,
}

#[derive(Clone, Debug, Default)]
struct JoinedRow {
    bindings: Vec<RowBinding>,
}

fn json_values_equal(left: &Value, right: &Value) -> bool {
    match (left, right) {
        (Value::Null, Value::Null) => true,
        (Value::Bool(a), Value::Bool(b)) => a == b,
        (Value::String(a), Value::String(b)) => a == b,
        (Value::Number(a), Value::Number(b)) => {
            if let (Some(ai), Some(bi)) = (a.as_i64(), b.as_i64()) {
                return ai == bi;
            }
            if let (Some(af), Some(bf)) = (a.as_f64(), b.as_f64()) {
                return af == bf;
            }
            false
        }
        _ => false,
    }
}

fn json_rows_equal_exact(left: &JsonRow, right: &JsonRow) -> bool {
    if left.len() != right.len() {
        return false;
    }

    for (key, lv) in left {
        let Some(rv) = right.get(key) else {
            return false;
        };
        if !json_values_equal(lv, rv) {
            return false;
        }
    }
    true
}

fn row_value_to_json(value: &RowValue) -> Value {
    match value {
        RowValue::Int(i) => Value::from(*i),
        RowValue::Real(r) => Value::from(r.into_inner()),
        RowValue::String(s) => Value::from(s.clone()),
        RowValue::Bool(b) => Value::from(*b),
        RowValue::Null => Value::Null,
    }
}

fn insert_json_value(row: &mut JsonRow, key: String, value: Value) -> Result<()> {
    if row.insert(key.clone(), value).is_some() {
        return Err(anyhow!("duplicate output column {key}"));
    }
    Ok(())
}

pub(super) fn row_snapshot_to_json(
    schema: &TableSchema,
    snapshot: &RowSnapshot,
    projection: Option<&[ProjectionItem]>,
) -> Result<Option<JsonRow>> {
    let RowSnapshot::Present(values) = snapshot else {
        return Ok(None);
    };

    let mut row = JsonRow::new();
    match projection {
        Some(items) => {
            for item in items {
                match item {
                    ProjectionItem::All => {
                        for (col_idx, column) in schema.columns().iter().enumerate() {
                            insert_json_value(
                                &mut row,
                                column.name.clone(),
                                row_value_to_json(&values[col_idx]),
                            )?;
                        }
                    }
                    ProjectionItem::QualifiedAll(qualifier) => {
                        if qualifier != schema.table_name() {
                            return Err(anyhow!(
                                "unknown RETURNING qualifier {qualifier} for table {}",
                                schema.table_name()
                            ));
                        }
                        for (col_idx, column) in schema.columns().iter().enumerate() {
                            insert_json_value(
                                &mut row,
                                column.name.clone(),
                                row_value_to_json(&values[col_idx]),
                            )?;
                        }
                    }
                    ProjectionItem::Expr { expr, alias } => {
                        let SimpleExpr::Column(column) = expr else {
                            return Err(anyhow!("RETURNING expressions must be column names"));
                        };
                        if let Some(qualifier) = &column.qualifier {
                            if qualifier != schema.table_name() {
                                return Err(anyhow!(
                                    "unknown RETURNING qualifier {qualifier} for table {}",
                                    schema.table_name()
                                ));
                            }
                        }
                        let idx = schema
                            .column_index(&column.name)
                            .ok_or_else(|| anyhow!("unknown RETURNING column {}", column.name))?;
                        let key = alias.clone().unwrap_or_else(|| column.name.clone());
                        insert_json_value(&mut row, key, row_value_to_json(&values[idx]))?;
                    }
                }
            }
        }
        None => {
            for (col_idx, column) in schema.columns().iter().enumerate() {
                insert_json_value(
                    &mut row,
                    column.name.clone(),
                    row_value_to_json(&values[col_idx]),
                )?;
            }
        }
    }
    Ok(Some(row))
}

pub(super) fn json_row_sets_equal_exact(actual: &[JsonRow], expected: &[JsonRow]) -> bool {
    if actual.len() != expected.len() {
        return false;
    }

    let mut matched = vec![false; actual.len()];
    for expected_row in expected {
        let mut found = false;
        for (idx, actual_row) in actual.iter().enumerate() {
            if matched[idx] {
                continue;
            }
            if json_rows_equal_exact(actual_row, expected_row) {
                matched[idx] = true;
                found = true;
                break;
            }
        }
        if !found {
            return false;
        }
    }
    true
}

fn binding_matches_qualifier(binding: &RowBinding, qualifier: &str) -> bool {
    binding.qualifier == qualifier || binding.table_name == qualifier
}

fn table_schema<'a>(schema: &'a DatabaseSchema, table_name: &str) -> Result<&'a TableSchema> {
    schema
        .table(table_name)
        .ok_or_else(|| anyhow!("unknown table {table_name}"))
}

fn resolve_column(
    schema: &DatabaseSchema,
    row: &JoinedRow,
    column: &ColumnRef,
) -> Result<RowValue> {
    if let Some(qualifier) = &column.qualifier {
        let matches = row
            .bindings
            .iter()
            .filter(|binding| binding_matches_qualifier(binding, qualifier))
            .collect::<Vec<_>>();
        if matches.is_empty() {
            return Err(anyhow!("unknown table qualifier {qualifier}"));
        }
        if matches.len() > 1 {
            return Err(anyhow!("ambiguous table qualifier {qualifier}"));
        }
        let binding = matches[0];
        let table_schema = table_schema(schema, &binding.table_name)?;
        let idx = table_schema
            .column_index(&column.name)
            .ok_or_else(|| anyhow!("unknown column {qualifier}.{}", column.name))?;
        return Ok(binding.values[idx].clone());
    }

    let mut matches = Vec::new();
    for binding in &row.bindings {
        let table_schema = table_schema(schema, &binding.table_name)?;
        if let Some(idx) = table_schema.column_index(&column.name) {
            matches.push((binding, idx));
        }
    }

    match matches.as_slice() {
        [] => Err(anyhow!("unknown column {}", column.name)),
        [(binding, idx)] => Ok(binding.values[*idx].clone()),
        _ => Err(anyhow!("ambiguous column {}", column.name)),
    }
}

fn joined_row_matches(
    schema: &DatabaseSchema,
    row: &JoinedRow,
    predicate: &Option<SimpleExpr>,
) -> Result<bool> {
    let Some(predicate) = predicate else {
        return Ok(true);
    };
    eval_expr_to_bool_with(predicate, &|column| resolve_column(schema, row, column))
}

fn binding_specs_from_node(schema: &DatabaseSchema, node: &FromNode) -> Result<Vec<BindingSpec>> {
    match node {
        FromNode::Table { name, alias } => {
            table_schema(schema, name)?;
            Ok(vec![BindingSpec {
                table_name: name.clone(),
                qualifier: alias.clone().unwrap_or_else(|| name.clone()),
            }])
        }
        FromNode::Join { left, right, .. } => {
            let mut specs = binding_specs_from_node(schema, left)?;
            specs.extend(binding_specs_from_node(schema, right)?);
            Ok(specs)
        }
    }
}

fn null_bindings(schema: &DatabaseSchema, specs: &[BindingSpec]) -> Result<Vec<RowBinding>> {
    specs
        .iter()
        .map(|spec| {
            let table_schema = table_schema(schema, &spec.table_name)?;
            Ok(RowBinding {
                table_name: spec.table_name.clone(),
                qualifier: spec.qualifier.clone(),
                values: vec![RowValue::Null; table_schema.len()],
            })
        })
        .collect()
}

fn combine_rows(left: &JoinedRow, right: &JoinedRow) -> JoinedRow {
    let mut bindings = Vec::with_capacity(left.bindings.len() + right.bindings.len());
    bindings.extend(left.bindings.clone());
    bindings.extend(right.bindings.clone());
    JoinedRow { bindings }
}

fn evaluate_table_node(
    schema: &DatabaseSchema,
    rids: &DatabaseRids,
    state: &DatabaseState,
    table_name: &str,
    alias: &Option<String>,
) -> Result<Vec<JoinedRow>> {
    let table_schema = table_schema(schema, table_name)?;
    let table_rids = rids
        .get(table_name)
        .ok_or_else(|| anyhow!("missing row-id list for table {table_name}"))?;
    let table_state = state
        .get(table_name)
        .ok_or_else(|| anyhow!("missing state for table {table_name}"))?;
    if table_rids.len() != table_state.len() {
        return Err(anyhow!(
            "row-id/state length mismatch for table {table_name}: {} vs {}",
            table_rids.len(),
            table_state.len()
        ));
    }

    let qualifier = alias.clone().unwrap_or_else(|| table_name.to_string());
    let mut rows = Vec::new();
    for snapshot in table_state {
        let RowSnapshot::Present(values) = snapshot else {
            continue;
        };
        if values.len() != table_schema.len() {
            return Err(anyhow!("state row width mismatch for table {table_name}"));
        }
        rows.push(JoinedRow {
            bindings: vec![RowBinding {
                table_name: table_name.to_string(),
                qualifier: qualifier.clone(),
                values: values.clone(),
            }],
        });
    }
    Ok(rows)
}

fn evaluate_from_node(
    schema: &DatabaseSchema,
    rids: &DatabaseRids,
    state: &DatabaseState,
    node: &FromNode,
) -> Result<Vec<JoinedRow>> {
    match node {
        FromNode::Table { name, alias } => evaluate_table_node(schema, rids, state, name, alias),
        FromNode::Join {
            left,
            right,
            kind,
            on,
        } => {
            let left_rows = evaluate_from_node(schema, rids, state, left)?;
            let right_rows = evaluate_from_node(schema, rids, state, right)?;
            let left_specs = binding_specs_from_node(schema, left)?;
            let right_specs = binding_specs_from_node(schema, right)?;
            evaluate_join(
                schema,
                &left_rows,
                &right_rows,
                &left_specs,
                &right_specs,
                *kind,
                on,
            )
        }
    }
}

fn evaluate_join(
    schema: &DatabaseSchema,
    left_rows: &[JoinedRow],
    right_rows: &[JoinedRow],
    left_specs: &[BindingSpec],
    right_specs: &[BindingSpec],
    kind: JoinKind,
    on: &Option<SimpleExpr>,
) -> Result<Vec<JoinedRow>> {
    let mut result = Vec::new();
    let mut matched_right = vec![false; right_rows.len()];

    for left in left_rows {
        let mut matched_left = false;
        for (right_idx, right) in right_rows.iter().enumerate() {
            let combined = combine_rows(left, right);
            if kind == JoinKind::Cross || joined_row_matches(schema, &combined, on)? {
                result.push(combined);
                matched_left = true;
                matched_right[right_idx] = true;
            }
        }

        if !matched_left && matches!(kind, JoinKind::Left | JoinKind::Full) {
            let null_right = JoinedRow {
                bindings: null_bindings(schema, right_specs)?,
            };
            result.push(combine_rows(left, &null_right));
        }
    }

    if matches!(kind, JoinKind::Right | JoinKind::Full) {
        let null_left = JoinedRow {
            bindings: null_bindings(schema, left_specs)?,
        };
        for (right_idx, right) in right_rows.iter().enumerate() {
            if !matched_right[right_idx] {
                result.push(combine_rows(&null_left, right));
            }
        }
    }

    Ok(result)
}

fn evaluate_from_items(
    schema: &DatabaseSchema,
    rids: &DatabaseRids,
    state: &DatabaseState,
    from: &[FromNode],
) -> Result<Vec<JoinedRow>> {
    let mut rows = vec![JoinedRow::default()];
    for node in from {
        let right_rows = evaluate_from_node(schema, rids, state, node)?;
        let mut next = Vec::new();
        for left in &rows {
            for right in &right_rows {
                next.push(combine_rows(left, right));
            }
        }
        rows = next;
        if rows.is_empty() {
            break;
        }
    }
    Ok(rows)
}

fn visible_column_counts(
    schema: &DatabaseSchema,
    row: &JoinedRow,
) -> Result<HashMap<String, usize>> {
    let mut counts = HashMap::new();
    for binding in &row.bindings {
        for column in table_schema(schema, &binding.table_name)?.columns() {
            *counts.entry(column.name.clone()).or_insert(0) += 1;
        }
    }
    Ok(counts)
}

fn find_binding_for_qualifier<'a>(row: &'a JoinedRow, qualifier: &str) -> Result<&'a RowBinding> {
    let matches = row
        .bindings
        .iter()
        .filter(|binding| binding_matches_qualifier(binding, qualifier))
        .collect::<Vec<_>>();
    match matches.as_slice() {
        [] => Err(anyhow!("unknown table qualifier {qualifier}")),
        [binding] => Ok(binding),
        _ => Err(anyhow!("ambiguous table qualifier {qualifier}")),
    }
}

fn projection_key_for_column(
    counts: &HashMap<String, usize>,
    row: &JoinedRow,
    column: &ColumnRef,
) -> Result<String> {
    if counts.get(&column.name).copied().unwrap_or(0) <= 1 {
        return Ok(column.name.clone());
    }
    if let Some(qualifier) = &column.qualifier {
        return Ok(format!("{qualifier}.{}", column.name));
    }

    let mut matching_qualifier = None;
    for binding in &row.bindings {
        if matching_qualifier.is_none() {
            matching_qualifier = Some(binding.qualifier.clone());
        }
    }
    matching_qualifier
        .map(|qualifier| format!("{qualifier}.{}", column.name))
        .ok_or_else(|| anyhow!("cannot infer output column name for {}", column.name))
}

fn project_joined_row(
    schema: &DatabaseSchema,
    row: &JoinedRow,
    projection: &[ProjectionItem],
) -> Result<JsonRow> {
    let counts = visible_column_counts(schema, row)?;
    let mut output = JsonRow::new();

    for item in projection {
        match item {
            ProjectionItem::All => {
                for binding in &row.bindings {
                    let table_schema = table_schema(schema, &binding.table_name)?;
                    for (idx, column) in table_schema.columns().iter().enumerate() {
                        let key = if counts.get(&column.name).copied().unwrap_or(0) == 1 {
                            column.name.clone()
                        } else {
                            format!("{}.{}", binding.qualifier, column.name)
                        };
                        insert_json_value(
                            &mut output,
                            key,
                            row_value_to_json(&binding.values[idx]),
                        )?;
                    }
                }
            }
            ProjectionItem::QualifiedAll(qualifier) => {
                let binding = find_binding_for_qualifier(row, qualifier)?;
                let table_schema = table_schema(schema, &binding.table_name)?;
                for (idx, column) in table_schema.columns().iter().enumerate() {
                    insert_json_value(
                        &mut output,
                        column.name.clone(),
                        row_value_to_json(&binding.values[idx]),
                    )?;
                }
            }
            ProjectionItem::Expr { expr, alias } => {
                let value =
                    eval_expr_to_value_with(expr, &|column| resolve_column(schema, row, column))?;
                let key = match alias {
                    Some(alias) => alias.clone(),
                    None => match expr {
                        SimpleExpr::Column(column) => {
                            projection_key_for_column(&counts, row, column)?
                        }
                        _ => return Err(anyhow!("SELECT expressions require aliases")),
                    },
                };
                insert_json_value(&mut output, key, row_value_to_json(&value))?;
            }
        }
    }

    Ok(output)
}

pub fn evaluate_select_on_database(
    schema: &DatabaseSchema,
    rids: &DatabaseRids,
    state: &DatabaseState,
    stmt: &SelectStmt,
) -> Result<Vec<JsonRow>> {
    let mut result = Vec::new();
    for row in evaluate_from_items(schema, rids, state, &stmt.from)? {
        if !joined_row_matches(schema, &row, &stmt.selection)? {
            continue;
        }
        result.push(project_joined_row(schema, &row, &stmt.projection)?);
    }
    Ok(result)
}

pub fn select_observation_consistent(
    schema: &DatabaseSchema,
    rids: &DatabaseRids,
    state: &DatabaseState,
    observation: &Observation,
) -> Result<bool> {
    if observation.operation != Operation::Select {
        return Ok(true);
    }
    let stmt = match &observation.parsed {
        StatementKind::Select(stmt) => stmt,
        _ => return Ok(true),
    };

    let actual = evaluate_select_on_database(schema, rids, state, stmt)?;
    Ok(json_row_sets_equal_exact(
        &actual,
        &observation.query_result,
    ))
}
