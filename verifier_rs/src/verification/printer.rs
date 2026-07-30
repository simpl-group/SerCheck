use std::collections::{BTreeMap, HashMap};

use anyhow::{Result, anyhow};
use prettytable::{Cell, Row, Table as PrettyTable, format};

use crate::concrete_semantics::{
    DatabaseRids, DatabaseState, RowSnapshot, RowValue, execute_txn_on_database,
};
use crate::logs::{DatabaseSnapshot, JsonRow, LogEntry};
use crate::schema::{DatabaseSchema, TableSchema};
use crate::utils;
use crate::values::RowId;

fn rows_by_id<'a>(
    schema: &TableSchema,
    rows: &'a [JsonRow],
) -> Result<HashMap<RowId, &'a JsonRow>> {
    let mut row_map: HashMap<RowId, &JsonRow> = HashMap::new();
    for row in rows {
        if let Some(row_id) = RowId::from_json_row(schema, row, "row")? {
            row_map.insert(row_id, row);
        }
    }
    Ok(row_map)
}

fn row_value_to_string(value: &RowValue) -> String {
    match value {
        RowValue::Int(i) => i.to_string(),
        RowValue::Real(r) => r.to_string(),
        RowValue::String(s) => format!("\"{}\"", s),
        RowValue::Bool(b) => b.to_string(),
        RowValue::Null => "NULL".to_string(),
    }
}

fn print_state(label: &str, schema: &TableSchema, rids: &[RowId], state: &[RowSnapshot]) {
    println!("{}", label);
    let mut pretty = PrettyTable::new();
    pretty.set_format(*format::consts::FORMAT_NO_LINESEP_WITH_TITLE);

    let mut headers = Vec::with_capacity(schema.len());
    headers.extend(
        schema
            .columns()
            .iter()
            .map(|col| Cell::new(col.name.as_str())),
    );
    pretty.set_titles(Row::new(headers));

    let mut shown_rows = 0usize;
    for (idx, _) in rids.iter().enumerate() {
        if let RowSnapshot::Present(values) = &state[idx] {
            let mut cells = Vec::with_capacity(schema.len());
            for value in values {
                cells.push(Cell::new(row_value_to_string(value).as_str()));
            }
            pretty.add_row(Row::new(cells));
            shown_rows += 1;
        }
    }

    if shown_rows == 0 {
        println!("(no present rows)");
        return;
    }

    pretty.printstd();
}

fn build_database_state(
    schema: &DatabaseSchema,
    rids: &DatabaseRids,
    snapshot: &DatabaseSnapshot,
) -> Result<DatabaseState> {
    let mut state = BTreeMap::new();
    for (table_name, table_schema) in schema.tables() {
        let table_rids = rids
            .get(table_name)
            .ok_or_else(|| anyhow!("missing row-id list for table {table_name}"))?;
        let rows = snapshot
            .tables
            .get(table_name)
            .ok_or_else(|| anyhow!("missing snapshot for table {table_name}"))?;
        let row_map = rows_by_id(table_schema, rows)?;

        let mut table_state = Vec::with_capacity(table_rids.len());
        for rid in table_rids {
            table_state.push(RowSnapshot::from_optional_json(
                table_schema,
                row_map.get(rid).copied(),
            )?);
        }
        state.insert(table_name.clone(), table_state);
    }
    Ok(state)
}

fn print_database_state(
    label: &str,
    schema: &DatabaseSchema,
    rids: &DatabaseRids,
    state: &DatabaseState,
) -> Result<()> {
    println!("{}", label);
    for (table_name, table_schema) in schema.tables() {
        let table_rids = rids
            .get(table_name)
            .ok_or_else(|| anyhow!("missing row-id list for table {table_name}"))?;
        let table_state = state
            .get(table_name)
            .ok_or_else(|| anyhow!("missing state for table {table_name}"))?;
        print_state(
            &format!("Table {table_name}:"),
            table_schema,
            table_rids,
            table_state,
        );
    }
    Ok(())
}

pub fn print_trace(
    schema: &DatabaseSchema,
    logs: &[LogEntry],
    init: &DatabaseSnapshot,
    final_snapshot: Option<&DatabaseSnapshot>,
    tx_order: &[usize],
) -> Result<()> {
    let rids = utils::all_database_rids(schema, init, final_snapshot, logs)?;
    let mut state = build_database_state(schema, &rids, init)?;

    println!("=== Trace Start ===");
    print_database_state("Step 0 (initial):", schema, &rids, &state)?;

    for (step, &tx_id) in tx_order.iter().enumerate() {
        if tx_id == 0 || tx_id > logs.len() {
            return Err(anyhow!(
                "invalid transaction id {} in satisfying order",
                tx_id
            ));
        }
        let entry = &logs[tx_id - 1];
        state = execute_txn_on_database(schema, &rids, &state, entry)?;
        print_database_state(
            &format!(
                "Step {} after tx {} (session {}):",
                step + 1,
                tx_id,
                entry.session_id
            ),
            schema,
            &rids,
            &state,
        )?;
    }

    println!("=== Trace End ===");
    Ok(())
}
