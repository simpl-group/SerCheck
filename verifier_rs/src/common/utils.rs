use std::collections::{BTreeMap, BTreeSet};

use anyhow::{Result, anyhow};

use crate::schema::{DatabaseSchema, TableSchema};
use crate::sql::StatementKind;
use crate::values::RowId;
use crate::{logs, stmt};

fn collect_ids_from_rows(
    schema: &TableSchema,
    rows: &[logs::JsonRow],
    set: &mut BTreeSet<RowId>,
) -> Result<()> {
    for row in rows {
        if let Some(row_id) = RowId::from_json_row(schema, row, "row")? {
            set.insert(row_id);
        }
    }
    Ok(())
}

fn resolve_table_name(
    schema: &DatabaseSchema,
    table: Option<&str>,
    context: &str,
) -> Result<String> {
    match table {
        Some(table_name) => {
            if schema.table(table_name).is_none() {
                return Err(anyhow!("{context} references unknown table {table_name}"));
            }
            Ok(table_name.to_string())
        }
        None => schema
            .single_table()
            .map(|schema| schema.table_name().to_string())
            .ok_or_else(|| anyhow!("{context} must specify a table in a multi-table schema")),
    }
}

fn collect_database_ids_from_rows(
    schema: &DatabaseSchema,
    rows_by_table: &BTreeMap<String, Vec<logs::JsonRow>>,
    ids: &mut BTreeMap<String, BTreeSet<RowId>>,
) -> Result<()> {
    for (table_name, rows) in rows_by_table {
        let table_schema = schema
            .table(table_name)
            .ok_or_else(|| anyhow!("unknown table {table_name}"))?;
        let set = ids.entry(table_name.clone()).or_default();
        collect_ids_from_rows(table_schema, rows, set)?;
    }
    Ok(())
}

fn collect_database_ids_from_logs(
    schema: &DatabaseSchema,
    logs: &[logs::LogEntry],
    ids: &mut BTreeMap<String, BTreeSet<RowId>>,
) -> Result<()> {
    for entry in logs {
        for observation in &entry.observations {
            if let StatementKind::Insert(stmt) = &observation.parsed {
                let table_name = resolve_table_name(schema, stmt.table.as_deref(), "insert")?;
                let table_schema = schema
                    .table(&table_name)
                    .expect("resolve_table_name validated table");
                let set = ids.entry(table_name).or_default();
                let values = stmt::extract_insert_values(stmt)?;
                for row in values {
                    set.insert(RowId::from_scalar_row(table_schema, &row, "inserted")?);
                }
            }
        }
    }
    Ok(())
}

pub fn all_database_rids(
    schema: &DatabaseSchema,
    init: &logs::DatabaseSnapshot,
    final_state: Option<&logs::DatabaseSnapshot>,
    logs: &[logs::LogEntry],
) -> Result<BTreeMap<String, Vec<RowId>>> {
    let mut ids = BTreeMap::new();
    for table_name in schema.table_names() {
        ids.insert(table_name.clone(), BTreeSet::new());
    }

    collect_database_ids_from_rows(schema, &init.tables, &mut ids)?;
    if let Some(final_state) = final_state {
        collect_database_ids_from_rows(schema, &final_state.tables, &mut ids)?;
    }
    collect_database_ids_from_logs(schema, logs, &mut ids)?;

    let mut result = BTreeMap::new();
    for (table_name, table_ids) in ids {
        println!("Table {table_name} has {} rows", table_ids.len());
        result.insert(table_name, table_ids.into_iter().collect());
    }
    Ok(result)
}
