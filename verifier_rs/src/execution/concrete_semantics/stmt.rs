use anyhow::Result;

use crate::schema::TableSchema;
use crate::sql::{DeleteStmt, InsertStmt, StatementKind, UpdateStmt};
use crate::stmt as stmt_utils;
use crate::values::RowId;

use super::expr::{eval_expr_to_value, row_matches_where};
use super::{RowSnapshot, RowValue, row_value_from_scalar, validate_row_id_value};

fn apply_update_to_row(
    schema: &TableSchema,
    snapshot: &RowSnapshot,
    stmt: &UpdateStmt,
) -> Result<RowSnapshot> {
    if !snapshot.exists() || !row_matches_where(schema, snapshot, &stmt.selection)? {
        return Ok(snapshot.clone());
    }

    let mut next = snapshot.clone();
    for assignment in &stmt.assignments {
        let idx = schema
            .column_index(&assignment.column)
            .ok_or_else(|| anyhow::anyhow!("unknown column {}", assignment.column))?;
        let value = eval_expr_to_value(&assignment.value, schema, snapshot)?;
        if schema.is_row_id_index(idx) {
            validate_row_id_value(
                schema.columns()[idx].dtype,
                &assignment.column,
                &value,
                "updated",
            )?;
        }
        next.set_value_by_index(idx, value)?;
    }
    Ok(next)
}

fn apply_delete_to_row(
    schema: &TableSchema,
    snapshot: &RowSnapshot,
    stmt: &DeleteStmt,
) -> Result<RowSnapshot> {
    if !snapshot.exists() || !row_matches_where(schema, snapshot, &stmt.selection)? {
        return Ok(snapshot.clone());
    }
    Ok(RowSnapshot::Absent)
}

fn apply_insert_to_row(
    schema: &TableSchema,
    rid: &RowId,
    current: &RowSnapshot,
    stmt: &InsertStmt,
) -> Result<RowSnapshot> {
    let rows = stmt_utils::extract_insert_values(stmt)?;
    for row_map in rows {
        let row_id = RowId::from_scalar_row(schema, &row_map, "inserted")?;
        if &row_id != rid {
            continue;
        }

        let mut values = vec![RowValue::Null; schema.len()];
        for (idx, column) in schema.columns().iter().enumerate() {
            if let Some(value) = row_map.get(&column.name) {
                values[idx] = row_value_from_scalar(value);
            }
        }
        return Ok(RowSnapshot::Present(values));
    }

    Ok(current.clone())
}

pub(super) fn apply_stmt_to_row(
    schema: &TableSchema,
    rid: &RowId,
    snapshot: &RowSnapshot,
    stmt: &StatementKind,
) -> Result<RowSnapshot> {
    match stmt {
        StatementKind::Update(update) => apply_update_to_row(schema, snapshot, update),
        StatementKind::Insert(insert) => apply_insert_to_row(schema, rid, snapshot, insert),
        StatementKind::Delete(delete) => apply_delete_to_row(schema, snapshot, delete),
        StatementKind::Select(_) => Ok(snapshot.clone()),
    }
}
