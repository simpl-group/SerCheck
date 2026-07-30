use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use anyhow::Result;
use history_converter::history_adapter::parse_cobra_history_dir;
use verifier_rs::{ExtraType, analyze_transaction_dependencies, logs, schema};

static NEXT_TEMP_ID: AtomicU64 = AtomicU64::new(0);

enum CobraOp {
    Start(i64),
    Commit(i64),
    Write {
        write_id: i64,
        key: i64,
        value: i64,
    },
    Read {
        write_txn_id: i64,
        write_id: i64,
        key: i64,
        value: i64,
    },
}

struct TempDir {
    path: PathBuf,
}

impl TempDir {
    fn new(prefix: &str) -> Result<Self> {
        let unique = NEXT_TEMP_ID.fetch_add(1, Ordering::Relaxed);
        let path = std::env::temp_dir().join(format!(
            "history_converter_{prefix}_{}_{}",
            std::process::id(),
            unique
        ));
        fs::create_dir_all(&path)?;
        Ok(Self { path })
    }

    fn path(&self) -> &Path {
        &self.path
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.path);
    }
}

#[test]
fn non_unique_cobra_conversion_preserves_wr_dependencies() -> Result<()> {
    let history_dir = TempDir::new("cobra_history")?;
    write_cobra_log(
        &history_dir.path().join("T0.log"),
        &[
            CobraOp::Start(1001),
            CobraOp::Write {
                write_id: 77,
                key: 1,
                value: 9,
            },
            CobraOp::Commit(1001),
        ],
    )?;
    write_cobra_log(
        &history_dir.path().join("T1.log"),
        &[
            CobraOp::Start(2002),
            CobraOp::Read {
                write_txn_id: 1001,
                write_id: 77,
                key: 1,
                value: 9,
            },
            CobraOp::Commit(2002),
        ],
    )?;

    let parsed = parse_cobra_history_dir(history_dir.path(), false)?;
    let workload_dir = TempDir::new("cobra_workload")?;
    parsed.workload.write_to_dir(workload_dir.path())?;

    let schema_info = schema::read_schema(workload_dir.path().join("schema.json"))?;
    let log_entries = logs::read_logs(workload_dir.path().join("history.log"), &schema_info)?;
    let init = logs::read_table(workload_dir.path().join("init.json"), &schema_info)?;
    let dependencies =
        analyze_transaction_dependencies(&schema_info, &log_entries, &init.rows, ExtraType::Kv)?;

    assert_eq!(dependencies, vec![Vec::<usize>::new(), vec![0]]);
    Ok(())
}

#[test]
fn cobra_null_init_reads_create_key_scoped_init_value_with_unique_flag() -> Result<()> {
    let history_dir = TempDir::new("cobra_null_init")?;
    write_cobra_log(
        &history_dir.path().join("T0.log"),
        &[
            CobraOp::Start(1001),
            CobraOp::Read {
                write_txn_id: 0xdeadbeef,
                write_id: 0xdeadbeef,
                key: 11,
                value: 42,
            },
            CobraOp::Commit(1001),
        ],
    )?;

    let parsed = parse_cobra_history_dir(history_dir.path(), true)?;
    let init_rows = parsed.workload.init_json["kv"].as_array().unwrap();
    let init_value = init_rows
        .iter()
        .find(|row| row["id"].as_i64() == Some(11))
        .and_then(|row| row["v"].as_i64())
        .unwrap();
    let read_value = parsed.workload.history_json[0]["obs"][0]["query_result"][0]["v"]
        .as_i64()
        .unwrap();

    assert_eq!(init_value, read_value);
    Ok(())
}

fn write_cobra_log(path: &Path, ops: &[CobraOp]) -> Result<()> {
    let mut bytes = Vec::new();
    for op in ops {
        match *op {
            CobraOp::Start(txn_id) => {
                bytes.push(b'S');
                bytes.extend_from_slice(&txn_id.to_be_bytes());
            }
            CobraOp::Commit(txn_id) => {
                bytes.push(b'C');
                bytes.extend_from_slice(&txn_id.to_be_bytes());
            }
            CobraOp::Write {
                write_id,
                key,
                value,
            } => {
                bytes.push(b'W');
                bytes.extend_from_slice(&write_id.to_be_bytes());
                bytes.extend_from_slice(&key.to_be_bytes());
                bytes.extend_from_slice(&value.to_be_bytes());
            }
            CobraOp::Read {
                write_txn_id,
                write_id,
                key,
                value,
            } => {
                bytes.push(b'R');
                bytes.extend_from_slice(&write_txn_id.to_be_bytes());
                bytes.extend_from_slice(&write_id.to_be_bytes());
                bytes.extend_from_slice(&key.to_be_bytes());
                bytes.extend_from_slice(&value.to_be_bytes());
            }
        }
    }
    fs::write(path, bytes)?;
    Ok(())
}
