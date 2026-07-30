use anyhow::Result;
use std::collections::HashSet;

#[cfg(debug_assertions)]
use std::sync::atomic::{AtomicU64, Ordering};
#[cfg(debug_assertions)]
use std::time::{Duration, Instant};

use super::state_setup::{compute_database_boundary_states, compute_required_predecessors};
use crate::concrete_semantics::{
    DatabaseRids, DatabaseState, execute_txn_on_database_with_select_check,
    execute_txn_on_database_with_select_status,
};
use crate::logs::{DatabaseSnapshot, LogEntry};
use crate::schema::DatabaseSchema;
use crate::utils;

fn predecessors_satisfied(
    required_predecessors: &[Vec<usize>],
    used: &[bool],
    tx_idx: usize,
) -> bool {
    required_predecessors[tx_idx]
        .iter()
        .all(|&predecessor| used[predecessor])
}

#[cfg(debug_assertions)]
fn elapsed_percentage(part: Duration, total: Duration) -> f64 {
    let total_secs = total.as_secs_f64();
    if total_secs == 0.0 {
        0.0
    } else {
        part.as_secs_f64() * 100.0 / total_secs
    }
}

#[cfg(debug_assertions)]
static DFS_PARTIAL_EVAL_EXECUTE_TXN_NANOS: AtomicU64 = AtomicU64::new(0);

#[cfg(debug_assertions)]
fn reset_dfs_partial_eval_profile() {
    DFS_PARTIAL_EVAL_EXECUTE_TXN_NANOS.store(0, Ordering::Relaxed);
}

#[cfg(debug_assertions)]
fn record_execute_txn_with_select_check_elapsed(elapsed: Duration) {
    let elapsed_nanos = elapsed.as_nanos().min(u64::MAX as u128) as u64;
    let _ = DFS_PARTIAL_EVAL_EXECUTE_TXN_NANOS.fetch_update(
        Ordering::Relaxed,
        Ordering::Relaxed,
        |current| Some(current.saturating_add(elapsed_nanos)),
    );
}

#[cfg(debug_assertions)]
fn execute_txn_with_select_check_elapsed() -> Duration {
    Duration::from_nanos(DFS_PARTIAL_EVAL_EXECUTE_TXN_NANOS.load(Ordering::Relaxed))
}

#[allow(clippy::too_many_arguments)]
fn dfs_visit_partial_eval(
    schema: &DatabaseSchema,
    logs: &[LogEntry],
    rids: &DatabaseRids,
    final_state: Option<&DatabaseState>,
    required_predecessors: &[Vec<usize>],
    use_shared_state_pruning: bool,
    state: DatabaseState,
    used: Vec<bool>,
    used_count: usize,
    order: &mut Vec<usize>,
    visited: &mut HashSet<(DatabaseState, Vec<bool>)>,
    it: &mut usize,
) -> Result<Option<Vec<usize>>> {
    *it += 1;
    if used_count == logs.len() {
        if final_state.is_none_or(|final_state| state == *final_state) {
            return Ok(Some(order.clone()));
        }
        return Ok(None);
    }

    for tx_idx in 0..logs.len() {
        if used[tx_idx] {
            continue;
        }
        if !predecessors_satisfied(required_predecessors, &used, tx_idx) {
            continue;
        }

        #[cfg(debug_assertions)]
        let execute_txn_start = Instant::now();
        let next_state_result =
            execute_txn_on_database_with_select_check(schema, rids, &state, &logs[tx_idx]);
        #[cfg(debug_assertions)]
        record_execute_txn_with_select_check_elapsed(execute_txn_start.elapsed());

        let Some(next_state) = next_state_result? else {
            continue;
        };

        let mut next_used = used.clone();
        next_used[tx_idx] = true;
        if use_shared_state_pruning && !visited.insert((next_state.clone(), next_used.clone())) {
            continue;
        }

        order.push(tx_idx + 1);
        if let Some(answer) = dfs_visit_partial_eval(
            schema,
            logs,
            rids,
            final_state,
            required_predecessors,
            use_shared_state_pruning,
            next_state,
            next_used,
            used_count + 1,
            order,
            visited,
            it,
        )? {
            return Ok(Some(answer));
        }
        order.pop();
    }

    Ok(None)
}

#[allow(clippy::too_many_arguments)]
fn dfs_visit_no_partial_eval(
    schema: &DatabaseSchema,
    logs: &[LogEntry],
    rids: &DatabaseRids,
    final_state: Option<&DatabaseState>,
    required_predecessors: &[Vec<usize>],
    use_shared_state_pruning: bool,
    state: DatabaseState,
    used: Vec<bool>,
    prefix_select_consistent: bool,
    used_count: usize,
    order: &mut Vec<usize>,
    visited: &mut HashSet<(DatabaseState, Vec<bool>, bool)>,
    it: &mut usize,
) -> Result<Option<Vec<usize>>> {
    *it += 1;
    if used_count == logs.len() {
        if prefix_select_consistent && final_state.is_none_or(|final_state| state == *final_state) {
            return Ok(Some(order.clone()));
        }
        return Ok(None);
    }

    for tx_idx in 0..logs.len() {
        if used[tx_idx] {
            continue;
        }
        if !predecessors_satisfied(required_predecessors, &used, tx_idx) {
            continue;
        }

        let (next_state, txn_select_consistent) =
            execute_txn_on_database_with_select_status(schema, rids, &state, &logs[tx_idx])?;
        let next_prefix_select_consistent = prefix_select_consistent && txn_select_consistent;

        let mut next_used = used.clone();
        next_used[tx_idx] = true;
        if use_shared_state_pruning
            && !visited.insert((
                next_state.clone(),
                next_used.clone(),
                next_prefix_select_consistent,
            ))
        {
            continue;
        }

        order.push(tx_idx + 1);
        if let Some(answer) = dfs_visit_no_partial_eval(
            schema,
            logs,
            rids,
            final_state,
            required_predecessors,
            use_shared_state_pruning,
            next_state,
            next_used,
            next_prefix_select_consistent,
            used_count + 1,
            order,
            visited,
            it,
        )? {
            return Ok(Some(answer));
        }
        order.pop();
    }

    Ok(None)
}

pub fn find_feasible_order_dfs(
    schema: &DatabaseSchema,
    logs: &[LogEntry],
    init: &DatabaseSnapshot,
    final_snapshot: Option<&DatabaseSnapshot>,
    extra_predecessors: Option<&[Vec<usize>]>,
    use_shared_state_pruning: bool,
    use_partial_eval_pruning: bool,
) -> Result<Option<Vec<usize>>> {
    let rids = utils::all_database_rids(schema, init, final_snapshot, logs)?;
    let num_txs = logs.len();
    let (init_state, final_state) =
        compute_database_boundary_states(schema, &rids, init, final_snapshot)?;
    let required_predecessors = compute_required_predecessors(logs, extra_predecessors)?;

    let init_used = vec![false; num_txs];
    let mut it = 0;
    let mut order = Vec::with_capacity(num_txs);
    let answer = if use_partial_eval_pruning {
        let mut visited: HashSet<(DatabaseState, Vec<bool>)> = HashSet::new();
        if use_shared_state_pruning {
            visited.insert((init_state.clone(), init_used.clone()));
        }

        #[cfg(debug_assertions)]
        {
            reset_dfs_partial_eval_profile();
            let dfs_start = Instant::now();
            let answer = dfs_visit_partial_eval(
                schema,
                logs,
                &rids,
                final_state.as_ref(),
                &required_predecessors,
                use_shared_state_pruning,
                init_state,
                init_used,
                0,
                &mut order,
                &mut visited,
                &mut it,
            )?;
            let dfs_elapsed = dfs_start.elapsed();
            let execute_elapsed = execute_txn_with_select_check_elapsed();
            println!(
                "Search elapsed: {:?}; SQL evaluation elapsed: {:?} ({:.2}% of search)",
                dfs_elapsed,
                execute_elapsed,
                elapsed_percentage(execute_elapsed, dfs_elapsed),
            );
            answer
        }

        #[cfg(not(debug_assertions))]
        {
            dfs_visit_partial_eval(
                schema,
                logs,
                &rids,
                final_state.as_ref(),
                &required_predecessors,
                use_shared_state_pruning,
                init_state,
                init_used,
                0,
                &mut order,
                &mut visited,
                &mut it,
            )?
        }
    } else {
        let mut visited: HashSet<(DatabaseState, Vec<bool>, bool)> = HashSet::new();
        if use_shared_state_pruning {
            visited.insert((init_state.clone(), init_used.clone(), true));
        }
        dfs_visit_no_partial_eval(
            schema,
            logs,
            &rids,
            final_state.as_ref(),
            &required_predecessors,
            use_shared_state_pruning,
            init_state,
            init_used,
            true,
            0,
            &mut order,
            &mut visited,
            &mut it,
        )?
    };

    println!("DFS explored {} states", it);
    Ok(answer)
}
