use std::collections::{BTreeMap, HashMap};
use std::fs;
use std::path::Path;

use anyhow::{Context, Result, anyhow, bail};

use super::cursor::ByteCursor;
use super::types::{
    InitValue, ParsedEvent, ParsedEventType, ParsedHistoryStats, ParsedHistoryWorkload,
    ParsedSession, ParsedTransaction,
};
use super::workload::build_workload;

const COBRA_INIT_WRITE_ID: i64 = 0xBEBE_EBEE_i64;
const COBRA_INIT_TXN_ID: i64 = 0xBEBE_EBEE_i64;
const COBRA_NULL_TXN_ID: i64 = 0xDEAD_BEEF_i64;
const COBRA_UNIVERSAL_TXN_ID: i64 = 0xABDD_EFEE_i64;

#[derive(Debug, Clone)]
struct CobraTransactionState {
    session_id: i64,
    events: Vec<ParsedEvent>,
    committed: bool,
}

pub fn parse_cobra_history_dir(path: &Path, unique_value: bool) -> Result<ParsedHistoryWorkload> {
    let mut log_files = fs::read_dir(path)
        .with_context(|| format!("failed to read {}", path.display()))?
        .filter_map(|entry| entry.ok())
        .map(|entry| entry.path())
        .filter(|path| path.is_file() && path.extension().is_some_and(|ext| ext == "log"))
        .collect::<Vec<_>>();

    if log_files.is_empty() {
        bail!("no .log files found in {}", path.display());
    }

    log_files.sort();

    let mut session_order = Vec::new();
    let mut session_transactions: HashMap<i64, Vec<i64>> = HashMap::new();
    let mut transactions: HashMap<i64, CobraTransactionState> = HashMap::new();
    let mut init_values = BTreeMap::new();
    let mut value_ids: HashMap<(i64, i64, i64), i64> = HashMap::new();
    let mut next_value_id = 1_i64;

    for (index, log_file) in log_files.iter().enumerate() {
        let session_id = index as i64 + 1;
        session_order.push(session_id);
        session_transactions.entry(session_id).or_default();
        parse_cobra_log_file(
            log_file,
            session_id,
            unique_value,
            &mut session_transactions,
            &mut transactions,
            &mut init_values,
            &mut value_ids,
            &mut next_value_id,
        )?;
    }

    for (txn_id, transaction) in &transactions {
        if !transaction.committed {
            bail!("cobra transaction {txn_id} was never committed");
        }
    }

    let mut sessions = Vec::new();
    for session_id in session_order {
        let txn_ids = session_transactions.remove(&session_id).unwrap_or_default();
        let mut session = ParsedSession {
            id: session_id,
            transactions: Vec::new(),
        };
        for txn_id in txn_ids {
            let transaction = transactions
                .get(&txn_id)
                .ok_or_else(|| anyhow!("missing cobra transaction {txn_id}"))?;
            session.transactions.push(ParsedTransaction {
                id: txn_id,
                session_id: transaction.session_id,
                events: transaction.events.clone(),
            });
        }
        sessions.push(session);
    }

    let init_value = InitValue::Null;
    let stats = ParsedHistoryStats::from_sessions(&sessions);
    let workload = build_workload(&sessions, init_value, &init_values);
    Ok(ParsedHistoryWorkload {
        stats,
        init_value,
        workload,
    })
}

#[allow(clippy::too_many_arguments)]
fn parse_cobra_log_file(
    path: &Path,
    session_id: i64,
    unique_value: bool,
    session_transactions: &mut HashMap<i64, Vec<i64>>,
    transactions: &mut HashMap<i64, CobraTransactionState>,
    init_values: &mut BTreeMap<i64, Option<i64>>,
    value_ids: &mut HashMap<(i64, i64, i64), i64>,
    next_value_id: &mut i64,
) -> Result<()> {
    let bytes = fs::read(path).with_context(|| format!("failed to read {}", path.display()))?;
    let mut cursor = ByteCursor::new(&bytes);
    let mut current_txn_id = None;

    while !cursor.is_eof() {
        match cursor.read_u8()? {
            0xFF => break,
            b'S' => {
                let txn_id = cursor.read_i64_be()?;
                if let Some(existing) = transactions.get(&txn_id) {
                    if existing.committed || !existing.events.is_empty() {
                        bail!("invalid repeated cobra txn start for transaction {txn_id}");
                    }
                } else {
                    transactions.insert(
                        txn_id,
                        CobraTransactionState {
                            session_id,
                            events: Vec::new(),
                            committed: false,
                        },
                    );
                }
                current_txn_id = Some(txn_id);
            }
            b'C' => {
                let txn_id = cursor.read_i64_be()?;
                if current_txn_id != Some(txn_id) {
                    bail!(
                        "cobra commit for transaction {txn_id} does not match current transaction {:?}",
                        current_txn_id
                    );
                }
                let owner_session_id = {
                    let transaction = transactions
                        .get_mut(&txn_id)
                        .ok_or_else(|| anyhow!("missing cobra transaction {txn_id}"))?;
                    if transaction.committed {
                        bail!("cobra transaction {txn_id} committed twice");
                    }
                    transaction.committed = true;
                    transaction.session_id
                };
                session_transactions
                    .entry(owner_session_id)
                    .or_default()
                    .push(txn_id);
                current_txn_id = None;
            }
            b'W' => {
                let txn_id = current_txn_id.ok_or_else(|| {
                    anyhow!("encountered cobra write before any transaction start")
                })?;
                let write_id = cursor.read_i64_be()?;
                let key = cursor.read_i64_be()?;
                let value = cursor.read_i64_be()?;
                let hash_value = intern_cobra_value(
                    value_ids,
                    next_value_id,
                    cobra_value_identity(write_id, txn_id, value, unique_value),
                );

                let transaction = transactions
                    .get_mut(&txn_id)
                    .ok_or_else(|| anyhow!("missing cobra transaction {txn_id}"))?;
                transaction.events.push(ParsedEvent {
                    key,
                    value: Some(hash_value),
                    query_result_elle: None,
                    event_type: ParsedEventType::Write,
                });
            }
            b'R' => {
                let txn_id = current_txn_id.ok_or_else(|| {
                    anyhow!("encountered cobra read before any transaction start")
                })?;
                let mut write_txn_id = cursor.read_i64_be()?;
                let mut write_id = cursor.read_i64_be()?;
                let key = cursor.read_i64_be()?;
                let value = cursor.read_i64_be()?;

                if write_txn_id == COBRA_INIT_TXN_ID || write_txn_id == COBRA_NULL_TXN_ID {
                    if write_id == COBRA_INIT_WRITE_ID || write_id == COBRA_NULL_TXN_ID {
                        if unique_value {
                            write_id = key;
                        }
                        write_txn_id = COBRA_INIT_TXN_ID;
                    }
                }

                let hash_value = intern_cobra_value(
                    value_ids,
                    next_value_id,
                    cobra_value_identity(write_id, write_txn_id, value, unique_value),
                );
                if write_txn_id == COBRA_INIT_TXN_ID
                    && (write_id == key || write_id == COBRA_INIT_WRITE_ID)
                {
                    init_values.entry(key).or_insert(Some(hash_value));
                }
                let transaction = transactions
                    .get_mut(&txn_id)
                    .ok_or_else(|| anyhow!("missing cobra transaction {txn_id}"))?;
                transaction.events.push(ParsedEvent {
                    key,
                    value: Some(hash_value),
                    query_result_elle: None,
                    event_type: ParsedEventType::Read,
                });
            }
            other => bail!(
                "invalid cobra op byte 0x{other:02x} while parsing {}",
                path.display()
            ),
        }
    }

    Ok(())
}

fn cobra_value_identity(
    write_id: i64,
    write_txn_id: i64,
    value: i64,
    unique_value: bool,
) -> (i64, i64, i64) {
    let normalized_txn_id = if unique_value
        || matches!(write_txn_id, COBRA_INIT_TXN_ID | COBRA_NULL_TXN_ID)
    {
        write_txn_id
    } else {
        COBRA_UNIVERSAL_TXN_ID
    };
    (write_id, normalized_txn_id, value)
}

fn intern_cobra_value(
    value_ids: &mut HashMap<(i64, i64, i64), i64>,
    next_value_id: &mut i64,
    key: (i64, i64, i64),
) -> i64 {
    if let Some(existing) = value_ids.get(&key) {
        *existing
    } else {
        let value = *next_value_id;
        *next_value_id += 1;
        value_ids.insert(key, value);
        value
    }
}
