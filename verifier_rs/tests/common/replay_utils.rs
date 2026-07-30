use std::collections::{BTreeMap, HashSet};
use std::fs;
use std::path::Path;

use anyhow::{Context, Result, anyhow};
use postgres::types::ToSql;
use postgres::{Client, NoTls, types::Type};
use serde::Deserialize;
use serde_json::{Map as JsonMap, Value};
use verifier_rs::schema::{DataType, TableSchema, read_schema};

const CHECK_AFFECTED_ROWS: bool = false;

const CONFIG: DbConfig = DbConfig {
    user: "postgres",
    password: "password",
    host: "localhost",
    database: "tx_iso_test",
    port: 5432,
};

#[derive(Clone, Copy)]
struct DbConfig {
    user: &'static str,
    password: &'static str,
    host: &'static str,
    database: &'static str,
    port: u16,
}

impl DbConfig {
    fn connect(&self) -> Result<Client> {
        let mut config = postgres::Config::new();
        config
            .user(self.user)
            .password(self.password)
            .host(self.host)
            .dbname(self.database)
            .port(self.port);
        config
            .connect(NoTls)
            .context("failed to connect to postgres")
    }
}

pub type JsonRowMap = JsonMap<String, Value>;

#[derive(Deserialize)]
pub struct RawObservation {
    pub op: String,
    pub stmt: String,
    #[serde(default)]
    pub query_result: Vec<JsonRowMap>,
    #[serde(default)]
    pub affected_rows: Option<i64>,
}

#[derive(Deserialize)]
pub struct RawLogEntry {
    pub obs: Vec<RawObservation>,
    pub success: bool,
    pub session_id: i64,
}

pub fn load_schema(log_dir: &Path) -> Result<TableSchema> {
    let schema_path = log_dir.join("schema.json");
    read_schema(&schema_path)
        .with_context(|| format!("failed to read schema from {}", schema_path.display()))
}

pub fn read_log_entries(path: &Path) -> Result<Vec<RawLogEntry>> {
    let content = fs::read_to_string(path)
        .with_context(|| format!("failed to read log file {}", path.display()))?;
    let entries: Vec<RawLogEntry> = serde_json::from_str(&content)
        .with_context(|| format!("failed to parse log json from {}", path.display()))?;
    Ok(entries.into_iter().filter(|entry| entry.success).collect())
}

pub fn read_table_snapshot(path: &Path) -> Result<(String, Vec<JsonRowMap>)> {
    let content = fs::read_to_string(path)
        .with_context(|| format!("failed to read table file {}", path.display()))?;
    let value: Value = serde_json::from_str(&content)
        .with_context(|| format!("failed to parse table json from {}", path.display()))?;
    let obj = value
        .as_object()
        .ok_or_else(|| anyhow!("table json must be an object"))?;
    if obj.len() != 1 {
        return Err(anyhow!("table json must contain exactly one table"));
    }
    let (table_name, rows_value) = obj.iter().next().expect("object has one entry");
    let rows = rows_value
        .as_array()
        .ok_or_else(|| anyhow!("table rows for {} must be an array", table_name))?
        .iter()
        .map(|row| {
            row.as_object()
                .cloned()
                .ok_or_else(|| anyhow!("row in {} must be an object", table_name))
        })
        .collect::<Result<Vec<_>>>()?;
    Ok((table_name.to_string(), rows))
}

fn quote_ident(ident: &str) -> String {
    format!("\"{}\"", ident.replace('"', "\"\""))
}

fn postgres_type(dtype: DataType) -> &'static str {
    match dtype {
        DataType::Int => "BIGINT",
        DataType::Float => "DOUBLE PRECISION",
        DataType::String => "TEXT",
        DataType::Bool => "BOOLEAN",
    }
}

fn build_create_table_sql(schema: &TableSchema, table_name: &str) -> String {
    let quoted_table = quote_ident(table_name);
    let mut column_defs = schema
        .columns()
        .iter()
        .map(|column| {
            format!(
                "{} {}",
                quote_ident(&column.name),
                postgres_type(column.dtype)
            )
        })
        .collect::<Vec<_>>();
    if !schema.row_id_columns().is_empty() {
        let primary_key = schema
            .row_id_columns()
            .iter()
            .map(|column| quote_ident(column))
            .collect::<Vec<_>>()
            .join(", ");
        column_defs.push(format!("PRIMARY KEY ({primary_key})"));
    }
    format!(
        "DROP TABLE IF EXISTS {quoted_table}; CREATE TABLE {quoted_table} ({});",
        column_defs.join(", ")
    )
}

fn sql_param_for_value(
    column: &str,
    dtype: DataType,
    value: &Value,
) -> Result<Box<dyn ToSql + Sync>> {
    match dtype {
        DataType::Int => match value {
            Value::Null => Ok(Box::new(Option::<i64>::None)),
            Value::Number(number) => number
                .as_i64()
                .map(|value| Box::new(value) as Box<dyn ToSql + Sync>)
                .ok_or_else(|| anyhow!("column {} expected integer value, got {}", column, value)),
            _ => Err(anyhow!(
                "column {} expected integer value, got {}",
                column,
                value
            )),
        },
        DataType::Float => match value {
            Value::Null => Ok(Box::new(Option::<f64>::None)),
            Value::Number(number) => number
                .as_f64()
                .map(|value| Box::new(value) as Box<dyn ToSql + Sync>)
                .ok_or_else(|| anyhow!("column {} expected float value, got {}", column, value)),
            _ => Err(anyhow!(
                "column {} expected float value, got {}",
                column,
                value
            )),
        },
        DataType::String => match value {
            Value::Null => Ok(Box::new(Option::<String>::None)),
            Value::String(text) => Ok(Box::new(text.clone())),
            _ => Err(anyhow!(
                "column {} expected string value, got {}",
                column,
                value
            )),
        },
        DataType::Bool => match value {
            Value::Null => Ok(Box::new(Option::<bool>::None)),
            Value::Bool(flag) => Ok(Box::new(*flag)),
            _ => Err(anyhow!(
                "column {} expected bool value, got {}",
                column,
                value
            )),
        },
    }
}

pub fn reset_table(schema: &TableSchema, table_name: &str, rows: &[JsonRowMap]) -> Result<()> {
    let mut client = CONFIG.connect()?;
    client.batch_execute(&build_create_table_sql(schema, table_name))?;

    let quoted_table = quote_ident(table_name);
    let quoted_columns = schema
        .columns()
        .iter()
        .map(|column| quote_ident(&column.name))
        .collect::<Vec<_>>();
    let placeholders = (1..=quoted_columns.len())
        .map(|index| format!("${index}"))
        .collect::<Vec<_>>();
    let insert_sql = format!(
        "INSERT INTO {quoted_table} ({}) VALUES ({})",
        quoted_columns.join(", "),
        placeholders.join(", ")
    );

    for row in rows {
        let params_owned = schema
            .columns()
            .iter()
            .map(|column| {
                let value = row.get(&column.name).ok_or_else(|| {
                    anyhow!("missing column {} in row for {}", column.name, table_name)
                })?;
                sql_param_for_value(&column.name, column.dtype, value)
            })
            .collect::<Result<Vec<_>>>()?;
        let params = params_owned
            .iter()
            .map(|value| &**value as &(dyn ToSql + Sync))
            .collect::<Vec<_>>();
        client.execute(&insert_sql, &params)?;
    }
    Ok(())
}

fn row_to_map(row: &postgres::Row) -> Result<JsonRowMap> {
    let mut map = JsonMap::new();
    for (idx, column) in row.columns().iter().enumerate() {
        let name = column.name().to_string();
        let value = match column.type_() {
            &Type::INT2 => row
                .get::<usize, Option<i16>>(idx)
                .map(|v| Value::from(i64::from(v)))
                .unwrap_or(Value::Null),
            &Type::INT4 => row
                .get::<usize, Option<i32>>(idx)
                .map(Value::from)
                .unwrap_or(Value::Null),
            &Type::INT8 => row
                .get::<usize, Option<i64>>(idx)
                .map(Value::from)
                .unwrap_or(Value::Null),
            &Type::FLOAT4 => row
                .get::<usize, Option<f32>>(idx)
                .map(|v| Value::from(f64::from(v)))
                .unwrap_or(Value::Null),
            &Type::FLOAT8 => row
                .get::<usize, Option<f64>>(idx)
                .map(Value::from)
                .unwrap_or(Value::Null),
            &Type::VARCHAR | &Type::TEXT => row
                .get::<usize, Option<String>>(idx)
                .map(Value::from)
                .unwrap_or(Value::Null),
            &Type::BOOL => row
                .get::<usize, Option<bool>>(idx)
                .map(Value::from)
                .unwrap_or(Value::Null),
            other => return Err(anyhow!("unsupported column type {:?}", other)),
        };
        map.insert(name, value);
    }
    Ok(map)
}

fn rows_to_maps(rows: &[postgres::Row]) -> Result<Vec<JsonRowMap>> {
    rows.iter().map(row_to_map).collect::<Result<Vec<_>>>()
}

fn canonicalize(row: &JsonRowMap) -> Result<String> {
    let mut ordered = BTreeMap::new();
    for (key, value) in row {
        ordered.insert(key.clone(), value.clone());
    }
    serde_json::to_string(&ordered).map_err(Into::into)
}

pub fn compare_row_sets(actual: &[JsonRowMap], expected: &[JsonRowMap]) -> Result<bool> {
    let actual_set: HashSet<String> = actual.iter().map(canonicalize).collect::<Result<_>>()?;
    let expected_set: HashSet<String> = expected.iter().map(canonicalize).collect::<Result<_>>()?;
    Ok(actual_set == expected_set)
}

pub fn execute_transaction(entry: &RawLogEntry) -> Result<()> {
    let mut client = CONFIG.connect()?;
    client.batch_execute("BEGIN ISOLATION LEVEL SERIALIZABLE;")?;
    for observation in &entry.obs {
        let rows = client.query(observation.stmt.as_str(), &[])?;
        let actual = rows_to_maps(&rows)?;
        anyhow::ensure!(
            compare_row_sets(&actual, &observation.query_result)?,
            "query result mismatch for statement: {}",
            observation.stmt
        );
        if CHECK_AFFECTED_ROWS && matches!(observation.op.as_str(), "update" | "delete") {
            if let Some(expected) = observation.affected_rows {
                anyhow::ensure!(
                    rows.len() as i64 == expected,
                    "affected rows mismatch for statement: {}",
                    observation.stmt
                );
            }
        }
    }
    client.batch_execute("COMMIT;")?;
    Ok(())
}

pub fn try_execute_transaction(entry: &RawLogEntry) -> Result<bool> {
    let mut client = CONFIG.connect()?;
    client.batch_execute("BEGIN ISOLATION LEVEL SERIALIZABLE;")?;
    for observation in &entry.obs {
        let rows = client.query(observation.stmt.as_str(), &[])?;
        let actual = rows_to_maps(&rows)?;
        if !compare_row_sets(&actual, &observation.query_result)? {
            client.batch_execute("ROLLBACK;")?;
            return Ok(false);
        }
        if CHECK_AFFECTED_ROWS && matches!(observation.op.as_str(), "update" | "delete") {
            if let Some(expected) = observation.affected_rows {
                if rows.len() as i64 != expected {
                    client.batch_execute("ROLLBACK;")?;
                    return Ok(false);
                }
            }
        }
    }
    client.batch_execute("COMMIT;")?;
    Ok(true)
}

pub fn fetch_table(schema: &TableSchema, table_name: &str) -> Result<Vec<JsonRowMap>> {
    let mut client = CONFIG.connect()?;
    client.batch_execute("BEGIN ISOLATION LEVEL SERIALIZABLE;")?;
    let select_sql = format!(
        "SELECT {} FROM {}",
        schema
            .columns()
            .iter()
            .map(|column| quote_ident(&column.name))
            .collect::<Vec<_>>()
            .join(", "),
        quote_ident(table_name)
    );
    let rows = client.query(&select_sql, &[])?;
    client.batch_execute("COMMIT;")?;
    rows_to_maps(&rows)
}

pub fn build_session_sequences(logs: &[RawLogEntry]) -> Vec<Vec<usize>> {
    let mut per_session: BTreeMap<i64, Vec<usize>> = BTreeMap::new();
    for (idx, entry) in logs.iter().enumerate() {
        per_session
            .entry(entry.session_id)
            .or_default()
            .push(idx + 1);
    }
    per_session.into_values().collect()
}

fn schedule_is_valid(
    logs: &[RawLogEntry],
    order: &[usize],
    schema: &TableSchema,
    init_table: &str,
    init_rows: &[JsonRowMap],
    expected_final: &[JsonRowMap],
    check_final_state: bool,
) -> Result<bool> {
    reset_table(schema, init_table, init_rows)?;
    for tx_id in order {
        let entry = logs
            .get(tx_id - 1)
            .ok_or_else(|| anyhow!("transaction {} missing from logs", tx_id))?;
        if !try_execute_transaction(entry)? {
            return Ok(false);
        }
    }

    if !check_final_state {
        return Ok(true);
    }

    let actual_final = fetch_table(schema, init_table)?;
    compare_row_sets(&actual_final, expected_final)
}

pub fn has_valid_schedule(
    logs: &[RawLogEntry],
    session_sequences: &[Vec<usize>],
    schema: &TableSchema,
    init_table: &str,
    init_rows: &[JsonRowMap],
    expected_final: &[JsonRowMap],
    check_final_state: bool,
) -> Result<bool> {
    let total = logs.len();
    let mut positions = vec![0usize; session_sequences.len()];
    let mut order = Vec::with_capacity(total);

    fn dfs(
        logs: &[RawLogEntry],
        session_sequences: &[Vec<usize>],
        positions: &mut [usize],
        order: &mut Vec<usize>,
        schema: &TableSchema,
        init_table: &str,
        init_rows: &[JsonRowMap],
        expected_final: &[JsonRowMap],
        check_final_state: bool,
        total: usize,
    ) -> Result<bool> {
        if order.len() == total {
            return schedule_is_valid(
                logs,
                order,
                schema,
                init_table,
                init_rows,
                expected_final,
                check_final_state,
            );
        }
        for session_index in 0..session_sequences.len() {
            if positions[session_index] < session_sequences[session_index].len() {
                let tx_id = session_sequences[session_index][positions[session_index]];
                positions[session_index] += 1;
                order.push(tx_id);
                if dfs(
                    logs,
                    session_sequences,
                    positions,
                    order,
                    schema,
                    init_table,
                    init_rows,
                    expected_final,
                    check_final_state,
                    total,
                )? {
                    return Ok(true);
                }
                order.pop();
                positions[session_index] -= 1;
            }
        }
        Ok(false)
    }

    dfs(
        logs,
        session_sequences,
        &mut positions,
        &mut order,
        schema,
        init_table,
        init_rows,
        expected_final,
        check_final_state,
        total,
    )
}
