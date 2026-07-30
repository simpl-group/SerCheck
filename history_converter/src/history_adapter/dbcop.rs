use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

use anyhow::{Context, Result};

use super::cursor::ByteCursor;
use super::types::{
    DbcopHeader, InitValue, ParsedDbcopFile, ParsedEvent, ParsedEventType, ParsedHistoryStats,
    ParsedSession, ParsedTransaction,
};
use super::workload::build_workload;

pub fn parse_dbcop_history_file(path: &Path) -> Result<ParsedDbcopFile> {
    let bytes = fs::read(path).with_context(|| format!("failed to read {}", path.display()))?;
    let mut cursor = ByteCursor::new(&bytes);

    let header = DbcopHeader {
        id: cursor.read_i64_le()?,
        session_num: cursor.read_i64_le()?,
        key_num: cursor.read_i64_le()?,
        txn_num: cursor.read_i64_le()?,
        event_num: cursor.read_i64_le()?,
        info: cursor.read_string_with_le_len("info")?,
        start: cursor.read_string_with_le_len("start")?,
        end: cursor.read_string_with_le_len("end")?,
    };

    let mut next_session_id = 1_i64;
    let mut next_transaction_id = 1_i64;
    let mut sessions = Vec::new();

    let session_count = cursor.read_len_le("session count")?;
    for _ in 0..session_count {
        let session_id = next_session_id;
        next_session_id += 1;

        let transaction_count = cursor.read_len_le("transaction count")?;
        let mut session = ParsedSession {
            id: session_id,
            transactions: Vec::new(),
        };

        for _ in 0..transaction_count {
            let transaction_id = next_transaction_id;
            next_transaction_id += 1;

            let event_count = cursor.read_len_le("event count")?;
            let mut transaction = ParsedTransaction {
                id: transaction_id,
                session_id,
                events: Vec::new(),
            };

            for _ in 0..event_count {
                let is_write = cursor.read_bool()?;
                let key = cursor.read_i64_le()?;
                let value = cursor.read_i64_le()?;
                let success = cursor.read_bool()?;

                if success {
                    transaction.events.push(ParsedEvent {
                        key,
                        value: Some(value),
                        query_result_elle: None,
                        event_type: if is_write {
                            ParsedEventType::Write
                        } else {
                            ParsedEventType::Read
                        },
                    });
                }
            }

            if cursor.read_bool()? {
                session.transactions.push(transaction);
            }
        }

        sessions.push(session);
    }

    cursor.finish()?;

    let init_value = InitValue::Zero;
    let stats = ParsedHistoryStats::from_sessions(&sessions);
    let workload = build_workload(&sessions, init_value, &BTreeMap::new());
    Ok(ParsedDbcopFile {
        header,
        stats,
        init_value,
        workload,
    })
}
