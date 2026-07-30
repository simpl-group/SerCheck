use anyhow::{Result, anyhow};
use ordered_float::OrderedFloat;
use serde_json::Value;

use crate::schema::{DataType, TableSchema};
use crate::sql::LiteralValue;

#[derive(Clone, Debug)]
pub enum ScalarValue {
    Int(i64),
    Real(f64),
    String(String),
    Bool(bool),
    Null,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum RowIdValue {
    Int(i64),
    Real(OrderedFloat<f64>),
    String(String),
    Bool(bool),
}

#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct RowId(Vec<RowIdValue>);

impl ScalarValue {
    pub fn from_json(value: &Value) -> Result<Self> {
        match value {
            Value::Number(num) => {
                if let Some(i) = num.as_i64() {
                    Ok(ScalarValue::Int(i))
                } else if let Some(f) = num.as_f64() {
                    Ok(ScalarValue::Real(f))
                } else {
                    Err(anyhow!("unsupported number value: {num}"))
                }
            }
            Value::String(s) => Ok(ScalarValue::String(s.clone())),
            Value::Bool(b) => Ok(ScalarValue::Bool(*b)),
            Value::Null => Ok(ScalarValue::Null),
            other => Err(anyhow!("unsupported json value: {other}")),
        }
    }

    pub fn from_literal(literal: &LiteralValue) -> Self {
        match literal {
            LiteralValue::Int(i) => ScalarValue::Int(*i),
            LiteralValue::Real(r) => ScalarValue::Real(*r),
            LiteralValue::String(s) => ScalarValue::String(s.clone()),
            LiteralValue::Bool(b) => ScalarValue::Bool(*b),
            LiteralValue::Null => ScalarValue::Null,
        }
    }
}

impl RowId {
    pub fn from_json_row(
        schema: &TableSchema,
        row: &serde_json::Map<String, Value>,
        context: &str,
    ) -> Result<Option<Self>> {
        let present_count = schema
            .row_id_columns()
            .iter()
            .filter(|column| row.contains_key(column.as_str()))
            .count();
        if present_count == 0 {
            return Ok(None);
        }
        if present_count != schema.row_id_columns().len() {
            let missing = schema
                .row_id_columns()
                .iter()
                .find(|column| !row.contains_key(column.as_str()))
                .expect("present_count differs, so one row-id column is missing");
            return Err(anyhow!("{context} row missing row-id column {missing}"));
        }

        let mut parts = Vec::with_capacity(schema.row_id_columns().len());
        for (column_name, idx) in schema.row_id_columns().iter().zip(schema.row_id_indices()) {
            let value = row
                .get(column_name)
                .expect("presence was validated for all row-id columns");
            let scalar = ScalarValue::from_json(value)?;
            parts.push(RowIdValue::from_scalar(
                &scalar,
                schema.columns()[*idx].dtype,
                column_name,
                context,
            )?);
        }
        Ok(Some(Self(parts)))
    }

    pub fn from_scalar_row(
        schema: &TableSchema,
        row: &std::collections::HashMap<String, ScalarValue>,
        context: &str,
    ) -> Result<Self> {
        let mut parts = Vec::with_capacity(schema.row_id_columns().len());
        for (column_name, idx) in schema.row_id_columns().iter().zip(schema.row_id_indices()) {
            let value = row
                .get(column_name)
                .ok_or_else(|| anyhow!("{context} row missing row-id column {column_name}"))?;
            parts.push(RowIdValue::from_scalar(
                value,
                schema.columns()[*idx].dtype,
                column_name,
                context,
            )?);
        }
        Ok(Self(parts))
    }
}

impl RowIdValue {
    pub fn from_scalar(
        value: &ScalarValue,
        dtype: DataType,
        column_name: &str,
        context: &str,
    ) -> Result<Self> {
        match (dtype, value) {
            (DataType::Int, ScalarValue::Int(i)) => Ok(Self::Int(*i)),
            (DataType::Float, ScalarValue::Int(i)) => Ok(Self::Real(OrderedFloat(*i as f64))),
            (DataType::Float, ScalarValue::Real(r)) => Ok(Self::Real(OrderedFloat(*r))),
            (DataType::String, ScalarValue::String(s)) => Ok(Self::String(s.clone())),
            (DataType::Bool, ScalarValue::Bool(b)) => Ok(Self::Bool(*b)),
            (_, ScalarValue::Null) => Err(anyhow!(
                "{context} row-id column {column_name} must be non-null"
            )),
            _ => Err(anyhow!(
                "{context} row-id column {column_name} must have schema type {dtype:?}"
            )),
        }
    }
}
