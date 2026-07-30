use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

use anyhow::{Context, Result, anyhow};
use serde::Deserialize;
use serde_json::Value;

use crate::schema::{DatabaseSchema, TableSchema};
use crate::sql::{StatementKind, parse_statement};
use crate::values::RowId;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Operation {
    Update,
    Select,
    Insert,
    Delete,
}

impl Operation {
    fn from_str(op: &str) -> Result<Self> {
        match op.to_lowercase().as_str() {
            "update" => Ok(Operation::Update),
            "select" => Ok(Operation::Select),
            "insert" => Ok(Operation::Insert),
            "delete" => Ok(Operation::Delete),
            other => Err(anyhow!("unsupported operation: {other}")),
        }
    }
}

pub type JsonRow = serde_json::Map<String, Value>;
pub struct TableSnapshot {
    pub table_name: String,
    pub rows: Vec<JsonRow>,
}

#[derive(Clone, Debug)]
pub struct DatabaseSnapshot {
    pub tables: BTreeMap<String, Vec<JsonRow>>,
}

#[derive(Deserialize)]
struct RawObservation {
    op: String,
    stmt: String,
    #[serde(default)]
    query_result: Vec<JsonRow>,
    #[serde(default)]
    query_result_elle: Vec<JsonRow>,
    #[serde(default)]
    write_id: Option<i64>,
}

#[derive(Deserialize)]
struct RawLogEntry {
    obs: Vec<RawObservation>,
    success: bool,
    session_id: i64,
}

#[derive(Clone, Debug)]
pub struct Observation {
    pub operation: Operation,
    pub statement_sql: String,
    pub parsed: StatementKind,
    pub query_result: Vec<JsonRow>,
    pub query_result_elle: Vec<JsonRow>,
    pub write_id: Option<i64>,
}

#[derive(Clone, Debug)]
pub struct LogEntry {
    pub observations: Vec<Observation>,
    pub session_id: i64,
}

fn validate_row_id(schema: &TableSchema, row: &JsonRow, context: &str) -> Result<()> {
    RowId::from_json_row(schema, row, context)?;
    Ok(())
}

fn validate_observation_rows(schema: &DatabaseSchema, observation: &RawObservation) -> Result<()> {
    if let Some(table_schema) = schema.single_table() {
        for row in &observation.query_result {
            validate_row_id(table_schema, row, "observation query_result")?;
        }
        for row in &observation.query_result_elle {
            validate_row_id(table_schema, row, "observation query_result_elle")?;
        }
    }
    Ok(())
}

pub fn read_logs<P: AsRef<Path>>(path: P, schema: &TableSchema) -> Result<Vec<LogEntry>> {
    let mut tables = BTreeMap::new();
    tables.insert(schema.table_name().to_string(), schema.clone());
    let database = DatabaseSchema::new(tables)?;
    read_database_logs(path, &database)
}

pub fn read_database_logs<P: AsRef<Path>>(
    path: P,
    schema: &DatabaseSchema,
) -> Result<Vec<LogEntry>> {
    let path_ref = path.as_ref();
    let content = fs::read_to_string(path_ref)
        .with_context(|| format!("failed to read log file {}", path_ref.display()))?;
    let raw_logs: Vec<RawLogEntry> = serde_json::from_str(&content)
        .with_context(|| format!("failed to parse log json from {}", path_ref.display()))?;

    let mut entries = Vec::new();
    for raw_entry in raw_logs.into_iter().filter(|entry| entry.success) {
        let mut observations = Vec::new();
        for raw_ob in raw_entry.obs {
            let operation = Operation::from_str(&raw_ob.op)?;
            let parsed = parse_statement(&raw_ob.stmt)?;
            validate_observation_rows(schema, &raw_ob)?;
            observations.push(Observation {
                operation,
                statement_sql: raw_ob.stmt,
                parsed,
                query_result: raw_ob.query_result,
                query_result_elle: raw_ob.query_result_elle,
                write_id: raw_ob.write_id,
            });
        }
        entries.push(LogEntry {
            observations,
            session_id: raw_entry.session_id,
        });
    }
    Ok(entries)
}

pub fn read_database<P: AsRef<Path>>(path: P, schema: &DatabaseSchema) -> Result<DatabaseSnapshot> {
    let path_ref = path.as_ref();
    let content = fs::read_to_string(path_ref)
        .with_context(|| format!("failed to read table file {}", path_ref.display()))?;
    let value: serde_json::Value = serde_json::from_str(&content)
        .with_context(|| format!("failed to parse table json from {}", path_ref.display()))?;
    let obj = value
        .as_object()
        .ok_or_else(|| anyhow!("table json must be an object"))?;

    let mut tables = BTreeMap::new();
    for table_name in schema.table_names() {
        tables.insert(table_name.clone(), Vec::new());
    }

    for (table_name, rows_value) in obj {
        let table_schema = schema
            .table(table_name)
            .ok_or_else(|| anyhow!("table json contains unknown table {table_name}"))?;
        let rows = rows_value
            .as_array()
            .ok_or_else(|| anyhow!("table rows for {table_name} must be an array"))?
            .iter()
            .map(|row| -> Result<JsonRow> {
                let row = row
                    .as_object()
                    .cloned()
                    .ok_or_else(|| anyhow!("table row for {table_name} must be an object"))?;
                validate_row_id(table_schema, &row, "table")?;
                Ok(row)
            })
            .collect::<Result<Vec<JsonRow>>>()?;
        tables.insert(table_name.clone(), rows);
    }

    Ok(DatabaseSnapshot { tables })
}

pub fn read_table<P: AsRef<Path>>(path: P, schema: &TableSchema) -> Result<TableSnapshot> {
    let path_ref = path.as_ref();
    let content = fs::read_to_string(path_ref)
        .with_context(|| format!("failed to read table file {}", path_ref.display()))?;
    let value: serde_json::Value = serde_json::from_str(&content)
        .with_context(|| format!("failed to parse table json from {}", path_ref.display()))?;
    let obj = value
        .as_object()
        .ok_or_else(|| anyhow!("table json must be an object"))?;
    if obj.len() != 1 {
        return Err(anyhow!("table json must contain exactly one table"));
    }
    let (table_name, rows_value) = obj.iter().next().expect("object has one entry");
    let rows = rows_value
        .as_array()
        .ok_or_else(|| anyhow!("table rows must be an array"))?
        .iter()
        .map(|row| -> Result<JsonRow> {
            let row = row
                .as_object()
                .cloned()
                .ok_or_else(|| anyhow!("table row must be an object"))?;
            validate_row_id(schema, &row, "table")?;
            Ok(row)
        })
        .collect::<Result<Vec<JsonRow>>>()?;
    Ok(TableSnapshot {
        table_name: table_name.to_string(),
        rows,
    })
}
