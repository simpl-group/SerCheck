use std::cmp::Ordering;
use std::collections::BTreeMap;

use anyhow::{Result, anyhow};
use ordered_float::OrderedFloat;

use crate::logs::{JsonRow, LogEntry};
use crate::schema::{DataType, DatabaseSchema, TableSchema};
use crate::values::{RowIdValue, ScalarValue};

mod expr;
mod select;
mod stmt;
mod txn;

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum RowValue {
    Int(i64),
    Real(OrderedFloat<f64>),
    String(String),
    Bool(bool),
    Null,
}

impl RowValue {
    pub(super) fn as_bool(&self) -> Result<bool> {
        match self {
            RowValue::Bool(b) => Ok(*b),
            RowValue::Null => Ok(false),
            other => Err(anyhow!("expected boolean value, found {other:?}")),
        }
    }
}

// concrete snapshot of a row's state
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum RowSnapshot {
    Absent,
    Present(Vec<RowValue>),
}

pub type TableState = Vec<RowSnapshot>;
pub type DatabaseState = BTreeMap<String, TableState>;
pub type DatabaseRids = BTreeMap<String, Vec<crate::values::RowId>>;

impl RowSnapshot {
    pub fn from_json(schema: &TableSchema, row: &JsonRow) -> Result<Self> {
        let mut values = vec![RowValue::Null; schema.len()];
        for (idx, column) in schema.columns().iter().enumerate() {
            if let Some(value) = row.get(&column.name) {
                let scalar = ScalarValue::from_json(value)?;
                if schema.is_row_id_index(idx) {
                    RowIdValue::from_scalar(&scalar, column.dtype, &column.name, "row")?;
                }
                values[idx] = row_value_from_scalar(&scalar);
            }
        }
        Ok(RowSnapshot::Present(values))
    }

    pub fn from_optional_json(schema: &TableSchema, row: Option<&JsonRow>) -> Result<Self> {
        match row {
            Some(json) => Self::from_json(schema, json),
            None => Ok(RowSnapshot::Absent),
        }
    }

    pub fn exists(&self) -> bool {
        matches!(self, RowSnapshot::Present(_))
    }

    pub(super) fn value_by_name(&self, schema: &TableSchema, name: &str) -> Result<RowValue> {
        let values = match self {
            RowSnapshot::Present(values) => values,
            RowSnapshot::Absent => {
                return Err(anyhow!(
                    "attempted to access column {name} on non-existent row"
                ));
            }
        };
        let idx = schema
            .column_index(name)
            .ok_or_else(|| anyhow!("unknown column {name}"))?;
        Ok(values[idx].clone())
    }

    pub(super) fn set_value_by_index(&mut self, idx: usize, value: RowValue) -> Result<()> {
        match self {
            RowSnapshot::Present(values) => {
                values[idx] = value;
                Ok(())
            }
            RowSnapshot::Absent => Err(anyhow!(
                "attempted to assign column at index {idx} on non-existent row"
            )),
        }
    }
}

pub(super) fn row_value_from_scalar(value: &ScalarValue) -> RowValue {
    match value {
        ScalarValue::Int(i) => RowValue::Int(*i),
        ScalarValue::Real(r) => RowValue::Real(OrderedFloat(*r)),
        ScalarValue::String(s) => RowValue::String(s.clone()),
        ScalarValue::Bool(b) => RowValue::Bool(*b),
        ScalarValue::Null => RowValue::Null,
    }
}

pub(super) fn validate_row_id_value(
    dtype: DataType,
    column_name: &str,
    value: &RowValue,
    context: &str,
) -> Result<()> {
    let valid = match (dtype, value) {
        (DataType::Int, RowValue::Int(_)) => true,
        (DataType::Float, RowValue::Int(_) | RowValue::Real(_)) => true,
        (DataType::String, RowValue::String(_)) => true,
        (DataType::Bool, RowValue::Bool(_)) => true,
        (_, RowValue::Null) => false,
        _ => false,
    };

    if valid {
        Ok(())
    } else if matches!(value, RowValue::Null) {
        Err(anyhow!(
            "{context} row-id column {column_name} must be non-null"
        ))
    } else {
        Err(anyhow!(
            "{context} row-id column {column_name} must have schema type {dtype:?}"
        ))
    }
}

pub(super) fn values_equal(left: &RowValue, right: &RowValue) -> bool {
    match (left, right) {
        (RowValue::Int(l), RowValue::Int(r)) => l == r,
        (RowValue::Real(l), RowValue::Real(r)) => l == r,
        (RowValue::Int(l), RowValue::Real(r)) => OrderedFloat(*l as f64) == *r,
        (RowValue::Real(l), RowValue::Int(r)) => *l == OrderedFloat(*r as f64),
        (RowValue::String(l), RowValue::String(r)) => l == r,
        (RowValue::Bool(l), RowValue::Bool(r)) => l == r,
        (RowValue::Null, RowValue::Null) => true,
        _ => false,
    }
}

pub(super) fn values_cmp(left: &RowValue, right: &RowValue) -> Option<Ordering> {
    match (left, right) {
        (RowValue::Int(l), RowValue::Int(r)) => Some(l.cmp(r)),
        (RowValue::Real(l), RowValue::Real(r)) => Some(l.cmp(r)),
        (RowValue::Int(l), RowValue::Real(r)) => Some(OrderedFloat(*l as f64).cmp(r)),
        (RowValue::Real(l), RowValue::Int(r)) => Some(l.cmp(&OrderedFloat(*r as f64))),
        (RowValue::String(l), RowValue::String(r)) => Some(l.cmp(r)),
        _ => None,
    }
}

pub fn execute_txn_on_database(
    schema: &DatabaseSchema,
    rids: &DatabaseRids,
    state: &DatabaseState,
    entry: &LogEntry,
) -> Result<DatabaseState> {
    txn::execute_txn_on_database(schema, rids, state, entry)
}

pub fn execute_txn_on_database_with_select_check(
    schema: &DatabaseSchema,
    rids: &DatabaseRids,
    state: &DatabaseState,
    entry: &LogEntry,
) -> Result<Option<DatabaseState>> {
    txn::execute_txn_on_database_with_select_check(schema, rids, state, entry)
}

pub fn execute_txn_on_database_with_select_status(
    schema: &DatabaseSchema,
    rids: &DatabaseRids,
    state: &DatabaseState,
    entry: &LogEntry,
) -> Result<(DatabaseState, bool)> {
    txn::execute_txn_on_database_with_select_status(schema, rids, state, entry)
}
