use std::collections::{BTreeMap, HashMap};
use std::fs;
use std::path::Path;

use anyhow::{Context, Result, anyhow, bail};

use super::types::{
    InitValue, ParsedEvent, ParsedEventType, ParsedHistoryStats, ParsedHistoryWorkload,
    ParsedSession, ParsedTransaction,
};
use super::workload::build_workload;

pub fn parse_text_history_file(path: &Path) -> Result<ParsedHistoryWorkload> {
    let input =
        fs::read_to_string(path).with_context(|| format!("failed to read {}", path.display()))?;
    parse_text_history_text(&input)
}

pub fn parse_text_history_text(input: &str) -> Result<ParsedHistoryWorkload> {
    let mut session_order = Vec::new();
    let mut session_transactions: HashMap<i64, Vec<i64>> = HashMap::new();
    let mut transactions = HashMap::new();

    for raw_line in input.lines() {
        let line = raw_line.trim();
        if line.is_empty() {
            continue;
        }

        let (event_type, key, value, session_id, transaction_id) = parse_text_history_line(line)?;

        if !session_transactions.contains_key(&session_id) {
            session_order.push(session_id);
            session_transactions.insert(session_id, Vec::new());
        }

        let transaction = transactions.entry(transaction_id).or_insert_with(|| {
            session_transactions
                .get_mut(&session_id)
                .expect("session must be present")
                .push(transaction_id);
            ParsedTransaction {
                id: transaction_id,
                session_id,
                events: Vec::new(),
            }
        });

        transaction.events.push(ParsedEvent {
            key,
            value: Some(value),
            query_result_elle: None,
            event_type,
        });
    }

    let mut sessions = Vec::new();
    for session_id in session_order {
        let txn_ids = session_transactions
            .remove(&session_id)
            .ok_or_else(|| anyhow!("missing text-history session {session_id}"))?;
        let mut session = ParsedSession {
            id: session_id,
            transactions: Vec::new(),
        };
        for txn_id in txn_ids {
            let transaction = transactions
                .remove(&txn_id)
                .ok_or_else(|| anyhow!("missing text-history transaction {txn_id}"))?;
            session.transactions.push(transaction);
        }
        sessions.push(session);
    }

    let init_value = InitValue::Zero;
    let stats = ParsedHistoryStats::from_sessions(&sessions);
    let workload = build_workload(&sessions, init_value, &BTreeMap::new());
    Ok(ParsedHistoryWorkload {
        stats,
        init_value,
        workload,
    })
}

fn parse_text_history_line(line: &str) -> Result<(ParsedEventType, i64, i64, i64, i64)> {
    let (op, payload) = line
        .split_once('(')
        .ok_or_else(|| anyhow!("invalid text history line {line:?}"))?;
    let payload = payload
        .strip_suffix(')')
        .ok_or_else(|| anyhow!("invalid text history line {line:?}"))?;
    let fields = payload.split(',').map(str::trim).collect::<Vec<_>>();
    if fields.len() != 4 {
        bail!("invalid text history line {line:?}");
    }

    let event_type = match op {
        "r" => ParsedEventType::Read,
        "w" => ParsedEventType::Write,
        _ => bail!("unknown text history op {op:?} in line {line:?}"),
    };

    Ok((
        event_type,
        fields[0].parse().context("invalid key")?,
        fields[1].parse().context("invalid value")?,
        fields[2].parse().context("invalid session id")?,
        fields[3].parse().context("invalid transaction id")?,
    ))
}
