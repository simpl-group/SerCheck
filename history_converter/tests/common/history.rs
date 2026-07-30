use std::fmt::Write as _;
use std::fs;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, anyhow};
use history_converter::history_adapter::{AdaptedWorkload, ParsedDbcopFile, ParsedHistoryStats};
use serde_json::Value;

pub fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .canonicalize()
        .expect("repo root must exist")
}

pub fn table_rows(table_json: &Value) -> Result<&[Value]> {
    table_json
        .get("kv")
        .and_then(Value::as_array)
        .map(Vec::as_slice)
        .ok_or_else(|| anyhow!("expected kv table array"))
}

pub fn render_workload_preview(
    stats: &ParsedHistoryStats,
    workload: &AdaptedWorkload,
    max_init_rows: usize,
    max_transactions: usize,
    max_observations: usize,
) -> Result<String> {
    let mut out = String::new();
    let _ = writeln!(
        out,
        "decoded: sessions={} transactions={} events={}",
        stats.session_count, stats.transaction_count, stats.event_count
    );

    let init_rows = table_rows(&workload.init_json)?;
    let rendered_init = init_rows
        .iter()
        .take(max_init_rows)
        .map(|row| {
            let row = row.as_object().expect("row shape is controlled");
            format!(
                "{{id={}, v={}}}",
                row.get("id")
                    .map(render_scalar)
                    .unwrap_or_else(|| "?".to_string()),
                row.get("v")
                    .map(render_scalar)
                    .unwrap_or_else(|| "?".to_string())
            )
        })
        .collect::<Vec<_>>()
        .join(", ");
    let init_suffix = if init_rows.len() > max_init_rows {
        ", ..."
    } else {
        ""
    };
    let _ = writeln!(out, "init: [{}{}]", rendered_init, init_suffix);

    let history_entries = workload
        .history_json
        .as_array()
        .ok_or_else(|| anyhow!("history_json must be an array"))?;
    for (index, entry) in history_entries.iter().take(max_transactions).enumerate() {
        let session_id = entry
            .get("session_id")
            .and_then(Value::as_i64)
            .unwrap_or_default();
        let observations = entry
            .get("obs")
            .and_then(Value::as_array)
            .ok_or_else(|| anyhow!("history entry obs must be an array"))?;
        let rendered_obs = observations
            .iter()
            .take(max_observations)
            .map(render_observation)
            .collect::<Vec<_>>()
            .join(", ");
        let obs_suffix = if observations.len() > max_observations {
            ", ..."
        } else {
            ""
        };
        let _ = writeln!(
            out,
            "Txn {} (session {}): {}{}",
            index + 1,
            session_id,
            rendered_obs,
            obs_suffix
        );
    }

    if history_entries.len() > max_transactions {
        let _ = writeln!(
            out,
            "... {} more txn(s)",
            history_entries.len() - max_transactions
        );
    }

    Ok(out)
}

pub fn render_dbcop_preview(
    parsed: &ParsedDbcopFile,
    max_init_rows: usize,
    max_transactions: usize,
    max_observations: usize,
) -> Result<String> {
    let mut out = String::new();
    let _ = writeln!(
        out,
        "header: id={} session_num={} key_num={} txn_num={} event_num={} info={:?}",
        parsed.header.id,
        parsed.header.session_num,
        parsed.header.key_num,
        parsed.header.txn_num,
        parsed.header.event_num,
        parsed.header.info
    );
    out.push_str(&render_workload_preview(
        &parsed.stats,
        &parsed.workload,
        max_init_rows,
        max_transactions,
        max_observations,
    )?);
    Ok(out)
}

pub fn collect_history_bincode_files(root: &Path, files: &mut Vec<PathBuf>) -> Result<()> {
    for entry in fs::read_dir(root).with_context(|| format!("failed to read {}", root.display()))? {
        let entry = entry?;
        let path = entry.path();
        let file_type = entry.file_type()?;
        if file_type.is_dir() {
            collect_history_bincode_files(&path, files)?;
        } else if file_type.is_file()
            && path
                .file_name()
                .is_some_and(|name| name == "history.bincode")
        {
            files.push(path);
        }
    }
    Ok(())
}

pub fn collect_cobra_history_dirs(root: &Path, dirs: &mut Vec<PathBuf>) -> Result<()> {
    let mut has_log = false;
    for entry in fs::read_dir(root).with_context(|| format!("failed to read {}", root.display()))? {
        let entry = entry?;
        let path = entry.path();
        let file_type = entry.file_type()?;
        if file_type.is_dir() {
            collect_cobra_history_dirs(&path, dirs)?;
        } else if file_type.is_file() && path.extension().is_some_and(|ext| ext == "log") {
            has_log = true;
        }
    }
    if has_log {
        dirs.push(root.to_path_buf());
    }
    Ok(())
}

fn render_scalar(value: &Value) -> String {
    match value {
        Value::Null => "NULL".to_string(),
        Value::Number(n) => n.to_string(),
        Value::String(s) => format!("{s:?}"),
        other => other.to_string(),
    }
}

fn render_observation(observation: &Value) -> String {
    let op = observation
        .get("op")
        .and_then(Value::as_str)
        .unwrap_or("unknown");
    let stmt = observation
        .get("stmt")
        .and_then(Value::as_str)
        .unwrap_or("<missing stmt>");

    if op.eq_ignore_ascii_case("select") {
        let result = observation
            .get("query_result")
            .and_then(Value::as_array)
            .and_then(|rows| rows.first())
            .and_then(Value::as_object)
            .map(|row| {
                format!(
                    "{{id={}, v={}}}",
                    row.get("id")
                        .map(render_scalar)
                        .unwrap_or_else(|| "?".to_string()),
                    row.get("v")
                        .map(render_scalar)
                        .unwrap_or_else(|| "?".to_string())
                )
            })
            .unwrap_or_else(|| "{}".to_string());
        format!("{stmt} => {result}")
    } else {
        stmt.to_string()
    }
}
