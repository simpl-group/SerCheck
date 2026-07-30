use anyhow::Result;

use crate::logs::{LogEntry, Observation, Operation};
use crate::schema::{DatabaseSchema, TableSchema};
use crate::sql::StatementKind;
use crate::stmt as stmt_utils;
use crate::values::RowId;

use super::expr::row_matches_where;
use super::select::{
    json_row_sets_equal_exact, row_snapshot_to_json, select_observation_consistent,
};
use super::stmt::apply_stmt_to_row;
use super::{DatabaseRids, DatabaseState, RowSnapshot};

fn resolve_statement_table(
    schema: &DatabaseSchema,
    stmt: &StatementKind,
) -> Result<Option<String>> {
    let table = match stmt {
        StatementKind::Update(stmt) => stmt.table.as_deref(),
        StatementKind::Insert(stmt) => stmt.table.as_deref(),
        StatementKind::Delete(stmt) => stmt.table.as_deref(),
        StatementKind::Select(_) => return Ok(None),
    };

    match table {
        Some(table_name) => {
            if schema.table(table_name).is_none() {
                anyhow::bail!("statement references unknown table {table_name}");
            }
            Ok(Some(table_name.to_string()))
        }
        None => schema
            .single_table()
            .map(|schema| schema.table_name().to_string())
            .map(Some)
            .ok_or_else(|| anyhow::anyhow!("write statement must specify a table")),
    }
}

fn advance_database_state(
    schema: &DatabaseSchema,
    rids: &DatabaseRids,
    database_state: &DatabaseState,
    observation: &Observation,
) -> Result<DatabaseState> {
    let Some(table_name) = resolve_statement_table(schema, &observation.parsed)? else {
        return Ok(database_state.clone());
    };
    let table_schema = schema
        .table(&table_name)
        .expect("resolve_statement_table validated table");
    let table_rids = rids
        .get(&table_name)
        .ok_or_else(|| anyhow::anyhow!("missing row-id list for table {table_name}"))?;
    let table_state = database_state
        .get(&table_name)
        .ok_or_else(|| anyhow::anyhow!("missing state for table {table_name}"))?;

    let mut next_table_state = Vec::with_capacity(table_state.len());
    for (idx, rid) in table_rids.iter().enumerate() {
        let next_row =
            apply_stmt_to_row(table_schema, rid, &table_state[idx], &observation.parsed)?;
        next_table_state.push(next_row);
    }

    let mut next_database_state = database_state.clone();
    next_database_state.insert(table_name, next_table_state);
    Ok(next_database_state)
}

fn returning_observation_consistent(
    schema: &TableSchema,
    rids: &[RowId],
    before_state: &[RowSnapshot],
    after_state: &[RowSnapshot],
    observation: &Observation,
) -> Result<bool> {
    let actual = match &observation.parsed {
        StatementKind::Update(stmt) => {
            let Some(returning) = stmt.returning.as_deref() else {
                return Ok(true);
            };

            let mut rows = Vec::new();
            for (idx, _) in rids.iter().enumerate() {
                if !row_matches_where(schema, &before_state[idx], &stmt.selection)? {
                    continue;
                }
                if let Some(row) = row_snapshot_to_json(schema, &after_state[idx], Some(returning))?
                {
                    rows.push(row);
                }
            }
            rows
        }
        StatementKind::Insert(stmt) => {
            let Some(returning) = stmt.returning.as_deref() else {
                return Ok(true);
            };

            let inserted_rids = stmt_utils::extract_insert_values(stmt)?
                .into_iter()
                .map(|row| RowId::from_scalar_row(schema, &row, "inserted"))
                .collect::<Result<Vec<_>>>()?;

            let mut rows = Vec::new();
            for (idx, rid) in rids.iter().enumerate() {
                if !inserted_rids.iter().any(|inserted| inserted == rid) {
                    continue;
                }
                if let Some(row) = row_snapshot_to_json(schema, &after_state[idx], Some(returning))?
                {
                    rows.push(row);
                }
            }
            rows
        }
        StatementKind::Delete(stmt) => {
            let Some(returning) = stmt.returning.as_deref() else {
                return Ok(true);
            };

            let mut rows = Vec::new();
            for (idx, _) in rids.iter().enumerate() {
                if !row_matches_where(schema, &before_state[idx], &stmt.selection)? {
                    continue;
                }
                if let Some(row) =
                    row_snapshot_to_json(schema, &before_state[idx], Some(returning))?
                {
                    rows.push(row);
                }
            }
            rows
        }
        StatementKind::Select(_) => return Ok(true),
    };

    Ok(json_row_sets_equal_exact(
        &actual,
        &observation.query_result,
    ))
}

fn returning_observation_consistent_database(
    schema: &DatabaseSchema,
    rids: &DatabaseRids,
    before_state: &DatabaseState,
    after_state: &DatabaseState,
    observation: &Observation,
) -> Result<bool> {
    let Some(table_name) = resolve_statement_table(schema, &observation.parsed)? else {
        return Ok(true);
    };
    let table_schema = schema
        .table(&table_name)
        .expect("resolve_statement_table validated table");
    let table_rids = rids
        .get(&table_name)
        .ok_or_else(|| anyhow::anyhow!("missing row-id list for table {table_name}"))?;
    let before_table_state = before_state
        .get(&table_name)
        .ok_or_else(|| anyhow::anyhow!("missing state for table {table_name}"))?;
    let after_table_state = after_state
        .get(&table_name)
        .ok_or_else(|| anyhow::anyhow!("missing state for table {table_name}"))?;

    returning_observation_consistent(
        table_schema,
        table_rids,
        before_table_state,
        after_table_state,
        observation,
    )
}

pub fn execute_txn_on_database(
    schema: &DatabaseSchema,
    rids: &DatabaseRids,
    state: &DatabaseState,
    entry: &LogEntry,
) -> Result<DatabaseState> {
    let mut database_state = state.clone();
    for observation in &entry.observations {
        if observation.operation == Operation::Select {
            continue;
        }
        database_state = advance_database_state(schema, rids, &database_state, observation)?;
    }
    Ok(database_state)
}

pub fn execute_txn_on_database_with_select_check(
    schema: &DatabaseSchema,
    rids: &DatabaseRids,
    state: &DatabaseState,
    entry: &LogEntry,
) -> Result<Option<DatabaseState>> {
    let mut database_state = state.clone();

    for observation in &entry.observations {
        if observation.operation == Operation::Select {
            if !select_observation_consistent(schema, rids, &database_state, observation)? {
                return Ok(None);
            }
            continue;
        }

        let next_state = advance_database_state(schema, rids, &database_state, observation)?;
        if !returning_observation_consistent_database(
            schema,
            rids,
            &database_state,
            &next_state,
            observation,
        )? {
            return Ok(None);
        }
        database_state = next_state;
    }

    Ok(Some(database_state))
}

pub fn execute_txn_on_database_with_select_status(
    schema: &DatabaseSchema,
    rids: &DatabaseRids,
    state: &DatabaseState,
    entry: &LogEntry,
) -> Result<(DatabaseState, bool)> {
    let mut database_state = state.clone();
    let mut consistent = true;

    for observation in &entry.observations {
        if observation.operation == Operation::Select {
            if consistent
                && !select_observation_consistent(schema, rids, &database_state, observation)?
            {
                consistent = false;
            }
            continue;
        }

        let next_state = advance_database_state(schema, rids, &database_state, observation)?;
        if consistent
            && !returning_observation_consistent_database(
                schema,
                rids,
                &database_state,
                &next_state,
                observation,
            )?
        {
            consistent = false;
        }
        database_state = next_state;
    }

    Ok((database_state, consistent))
}
