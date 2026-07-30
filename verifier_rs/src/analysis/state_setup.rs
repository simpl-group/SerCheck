use anyhow::{Result, anyhow};
use std::collections::{BTreeMap, HashMap};

use crate::concrete_semantics::{DatabaseRids, DatabaseState, RowSnapshot};
use crate::logs::{DatabaseSnapshot, JsonRow, LogEntry};
use crate::schema::{DatabaseSchema, TableSchema};
use crate::values::RowId;

fn rows_by_id<'a>(
    schema: &TableSchema,
    rows: &'a [JsonRow],
) -> Result<HashMap<RowId, &'a JsonRow>> {
    let mut row_map: HashMap<RowId, &'a JsonRow> = HashMap::new();
    for row in rows {
        if let Some(row_id) = RowId::from_json_row(schema, row, "row")? {
            row_map.insert(row_id, row);
        }
    }
    Ok(row_map)
}

pub(crate) fn compute_boundary_states(
    schema: &TableSchema,
    rids: &[RowId],
    init_rows: &[JsonRow],
    final_rows: &[JsonRow],
) -> Result<(Vec<RowSnapshot>, Vec<RowSnapshot>)> {
    let init_map = rows_by_id(schema, init_rows)?;
    let final_map = rows_by_id(schema, final_rows)?;

    let mut init_state = Vec::with_capacity(rids.len());
    let mut final_state = Vec::with_capacity(rids.len());
    for rid in rids {
        init_state.push(RowSnapshot::from_optional_json(
            schema,
            init_map.get(rid).copied(),
        )?);
        final_state.push(RowSnapshot::from_optional_json(
            schema,
            final_map.get(rid).copied(),
        )?);
    }
    Ok((init_state, final_state))
}

pub(crate) fn compute_database_boundary_states(
    schema: &DatabaseSchema,
    rids: &DatabaseRids,
    init: &DatabaseSnapshot,
    final_state: Option<&DatabaseSnapshot>,
) -> Result<(DatabaseState, Option<DatabaseState>)> {
    let mut init_state = BTreeMap::new();
    let mut final_database_state = BTreeMap::new();

    for (table_name, table_schema) in schema.tables() {
        let table_rids = rids
            .get(table_name)
            .ok_or_else(|| anyhow!("missing row-id list for table {table_name}"))?;
        let init_rows = init
            .tables
            .get(table_name)
            .ok_or_else(|| anyhow!("missing init snapshot for table {table_name}"))?;
        let final_rows = final_state
            .and_then(|snapshot| snapshot.tables.get(table_name))
            .map(Vec::as_slice)
            .unwrap_or(&[]);

        let (table_init, table_final) =
            compute_boundary_states(table_schema, table_rids, init_rows, final_rows)?;
        init_state.insert(table_name.clone(), table_init);
        final_database_state.insert(table_name.clone(), table_final);
    }

    Ok((init_state, final_state.map(|_| final_database_state)))
}

// Track required predecessor txs from session order and optional extra dependency edges.
pub(crate) fn compute_required_predecessors(
    logs: &[LogEntry],
    extra_predecessors: Option<&[Vec<usize>]>,
) -> Result<Vec<Vec<usize>>> {
    let mut predecessors = vec![Vec::new(); logs.len()];
    let mut last_in_session: HashMap<i64, usize> = HashMap::new();
    for (tx_idx, entry) in logs.iter().enumerate() {
        if let Some(prev) = last_in_session.get(&entry.session_id).copied() {
            predecessors[tx_idx].push(prev);
        }
        last_in_session.insert(entry.session_id, tx_idx);
    }

    if let Some(extra_predecessors) = extra_predecessors {
        if extra_predecessors.len() != logs.len() {
            return Err(anyhow!(
                "extra predecessor list has {} entries for {} transactions",
                extra_predecessors.len(),
                logs.len()
            ));
        }
        for (tx_idx, extra) in extra_predecessors.iter().enumerate() {
            predecessors[tx_idx].extend(extra.iter().copied());
        }
    }

    for tx_predecessors in &mut predecessors {
        tx_predecessors.sort_unstable();
        tx_predecessors.dedup();
    }

    Ok(predecessors)
}
