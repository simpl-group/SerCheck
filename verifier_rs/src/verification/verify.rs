use std::fs;
use std::path::Path;

use anyhow::Context as _;
use anyhow::{Result, anyhow};

use super::printer;
use super::verifier_result::VerifierResult;
use crate::dependency::{ExtraType, analyze_transaction_dependencies};
use crate::logs;
use crate::schema::DatabaseSchema;
use crate::state_analysis;

fn result_filename(
    use_extra: bool,
    use_shared_state: bool,
    use_partial_eval: bool,
    no_final_state_check: bool,
) -> String {
    format!(
        "verifier_result_extra{}_ss{}_pe{}_nfs{}.txt",
        use_extra as u8, use_shared_state as u8, use_partial_eval as u8, no_final_state_check as u8
    )
}

fn write_result_file(
    log_dir: &Path,
    result: &str,
    use_extra: bool,
    _extra_type: Option<ExtraType>,
    use_shared_state: bool,
    use_partial_eval: bool,
    no_final_state_check: bool,
) -> Result<()> {
    let path = log_dir.join(result_filename(
        use_extra,
        use_shared_state,
        use_partial_eval,
        no_final_state_check,
    ));
    fs::write(&path, result.as_bytes())
        .map_err(|err| anyhow!("failed to write {}: {}", path.display(), err))?;
    Ok(())
}

fn load_schema(log_dir: &Path) -> Result<DatabaseSchema> {
    let schema_path = log_dir.join("schema.json");
    crate::schema::read_database_schema(&schema_path)
}

// For this enumerative backend:
// - use_shared_state controls shared-state pruning.
// - use_partial_eval controls select-observation pruning.
fn run_enumerative_search(
    log_dir: &Path,
    use_extra: bool,
    extra_type: Option<ExtraType>,
    use_shared_state: bool,
    use_partial_eval: bool,
    print_trace: bool,
    no_final_state_check: bool,
) -> Result<VerifierResult> {
    if use_extra && extra_type.is_none() {
        return Err(anyhow!("extra_type is required when use_extra is enabled"));
    }
    if !use_extra && extra_type.is_some() {
        return Err(anyhow!("extra_type requires use_extra to be enabled"));
    }

    let schema_info = load_schema(log_dir)?;
    let history_path = log_dir.join("history.log");
    let init_path = log_dir.join("init.json");
    let final_path = log_dir.join("final.json");

    let logs = logs::read_database_logs(&history_path, &schema_info)
        .with_context(|| format!("failed to read logs from {}", history_path.display()))?;
    let init_snapshot = logs::read_database(&init_path, &schema_info)?;
    let final_snapshot = if no_final_state_check {
        None
    } else {
        Some(logs::read_database(&final_path, &schema_info)?)
    };
    let extra_predecessors = if use_extra {
        let table_schema = schema_info
            .single_table()
            .ok_or_else(|| anyhow!("extra dependency modes require a single-table schema"))?;
        let init_rows = init_snapshot
            .tables
            .get(table_schema.table_name())
            .ok_or_else(|| anyhow!("missing init table {}", table_schema.table_name()))?;
        Some(analyze_transaction_dependencies(
            table_schema,
            &logs,
            init_rows,
            extra_type.expect("checked above"),
        )?)
    } else {
        None
    };

    let tx_order = state_analysis::find_feasible_order_dfs(
        &schema_info,
        &logs,
        &init_snapshot,
        final_snapshot.as_ref(),
        extra_predecessors.as_deref(),
        use_shared_state,
        use_partial_eval,
    )?;

    if tx_order.is_some() {
        println!("Satisfiable");
        write_result_file(
            log_dir,
            "sat",
            use_extra,
            extra_type,
            use_shared_state,
            use_partial_eval,
            no_final_state_check,
        )?;
        if print_trace {
            printer::print_trace(
                &schema_info,
                &logs,
                &init_snapshot,
                final_snapshot.as_ref(),
                tx_order.as_ref().expect("checked is_some"),
            )?;
        }
    } else {
        println!("Unsatisfiable");
        write_result_file(
            log_dir,
            "unsat",
            use_extra,
            extra_type,
            use_shared_state,
            use_partial_eval,
            no_final_state_check,
        )?;
    }

    Ok(VerifierResult {
        satisfiable: tx_order.is_some(),
        tx_order,
    })
}

// For this DFS backend:
// - use_shared_state controls shared-state pruning.
// - use_partial_eval controls select-observation pruning.
pub fn run_enumerative_dfs(
    log_dir: &Path,
    use_extra: bool,
    extra_type: Option<ExtraType>,
    use_shared_state: bool,
    use_partial_eval: bool,
    print_trace: bool,
    no_final_state_check: bool,
) -> Result<VerifierResult> {
    run_enumerative_search(
        log_dir,
        use_extra,
        extra_type,
        use_shared_state,
        use_partial_eval,
        print_trace,
        no_final_state_check,
    )
}
