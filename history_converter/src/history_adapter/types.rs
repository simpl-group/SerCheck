use std::fs;
use std::path::Path;

use anyhow::{Context, Result};
use serde_json::Value;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ParsedHistoryStats {
    pub session_count: usize,
    pub transaction_count: usize,
    pub event_count: usize,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DbcopHeader {
    pub id: i64,
    pub session_num: i64,
    pub key_num: i64,
    pub txn_num: i64,
    pub event_num: i64,
    pub info: String,
    pub start: String,
    pub end: String,
}

#[derive(Clone, Debug, PartialEq)]
pub struct AdaptedWorkload {
    pub schema_json: Value,
    pub history_json: Value,
    pub init_json: Value,
    pub final_json: Value,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum InitValue {
    Null,
    Zero,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ParsedDbcopFile {
    pub header: DbcopHeader,
    pub stats: ParsedHistoryStats,
    pub init_value: InitValue,
    pub workload: AdaptedWorkload,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ParsedHistoryWorkload {
    pub stats: ParsedHistoryStats,
    pub init_value: InitValue,
    pub workload: AdaptedWorkload,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ParsedSimpleElleHistory {
    pub stats: ParsedHistoryStats,
    pub init_value: InitValue,
    pub workload: AdaptedWorkload,
    pub known_ww: Vec<(i64, i64, i64)>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ParsedEventType {
    Read,
    Write,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct ParsedEvent {
    pub(crate) key: i64,
    pub(crate) value: Option<i64>,
    pub(crate) query_result_elle: Option<Vec<i64>>,
    pub(crate) event_type: ParsedEventType,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct ParsedTransaction {
    pub(crate) id: i64,
    pub(crate) session_id: i64,
    pub(crate) events: Vec<ParsedEvent>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct ParsedSession {
    pub(crate) id: i64,
    pub(crate) transactions: Vec<ParsedTransaction>,
}

impl ParsedHistoryStats {
    pub(crate) fn from_sessions(sessions: &[ParsedSession]) -> Self {
        Self {
            session_count: sessions.len(),
            transaction_count: sessions
                .iter()
                .map(|session| session.transactions.len())
                .sum(),
            event_count: sessions
                .iter()
                .flat_map(|session| &session.transactions)
                .map(|transaction| transaction.events.len())
                .sum(),
        }
    }
}

impl AdaptedWorkload {
    pub fn write_to_dir(&self, dir: &Path) -> Result<()> {
        fs::create_dir_all(dir).with_context(|| format!("failed to create {}", dir.display()))?;
        write_pretty_json(dir.join("schema.json"), &self.schema_json)?;
        write_pretty_json(dir.join("history.log"), &self.history_json)?;
        write_pretty_json(dir.join("init.json"), &self.init_json)?;
        write_pretty_json(dir.join("final.json"), &self.final_json)?;
        Ok(())
    }
}

fn write_pretty_json(path: impl AsRef<Path>, value: &Value) -> Result<()> {
    let path = path.as_ref();
    fs::write(path, serde_json::to_vec_pretty(value)?)
        .with_context(|| format!("failed to write {}", path.display()))?;
    Ok(())
}

impl InitValue {
    pub(crate) fn to_workload_value(self) -> Option<i64> {
        match self {
            Self::Null => None,
            Self::Zero => Some(0),
        }
    }
}
