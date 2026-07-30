use std::collections::{BTreeMap, HashMap};

use anyhow::{Context, Result, anyhow, bail};

use super::types::{
    InitValue, ParsedEvent, ParsedEventType, ParsedHistoryStats, ParsedSession,
    ParsedSimpleElleHistory, ParsedTransaction,
};
use super::workload::build_workload;

pub fn parse_simple_elle_history_text(input: &str) -> Result<ParsedSimpleElleHistory> {
    let mut lines = input.lines().filter(|line| !line.trim().is_empty());
    let n_lines = lines
        .next()
        .ok_or_else(|| anyhow!("missing simple-elle line count"))?
        .trim()
        .parse::<usize>()
        .context("invalid simple-elle line count")?;

    let mut transactions = HashMap::new();
    let mut sessions: HashMap<i64, Vec<i64>> = HashMap::new();
    let mut session_order = Vec::new();
    let mut known_ww = Vec::new();

    for line_index in 0..n_lines {
        let line = lines.next().ok_or_else(|| {
            anyhow!("expected {n_lines} simple-elle lines, found only {line_index}")
        })?;
        let mut parts = line.split_whitespace();

        let session_id = parse_i64_token(&mut parts, "session id", line)?;
        let txn_id = parse_i64_token(&mut parts, "transaction id", line)?;
        let op = next_token(&mut parts, "operation type", line)?;
        let key = parse_i64_token(&mut parts, "key", line)?;

        let (event_type, value, query_result_elle) = match op {
            "R" => {
                let list_len = parse_usize_token(&mut parts, "read list length", line)?;
                if list_len == 0 {
                    (ParsedEventType::Read, None, Some(Vec::new()))
                } else {
                    let mut list = Vec::with_capacity(list_len);
                    for _ in 0..list_len {
                        list.push(parse_i64_token(&mut parts, "read list value", line)?);
                    }
                    for window in list.windows(2) {
                        known_ww.push((key, window[0], window[1]));
                    }
                    (
                        ParsedEventType::Read,
                        Some(*list.last().expect("list length is non-zero")),
                        Some(list),
                    )
                }
            }
            "A" => (
                ParsedEventType::Write,
                Some(parse_i64_token(&mut parts, "append value", line)?),
                None,
            ),
            other => bail!("unknown simple-elle operation {other:?} in line {line:?}"),
        };

        if parts.next().is_some() {
            bail!("unexpected extra token in simple-elle line {line:?}");
        }

        let transaction = transactions.entry(txn_id).or_insert_with(|| {
            if !sessions.contains_key(&session_id) {
                session_order.push(session_id);
            }
            sessions.entry(session_id).or_default().push(txn_id);
            ParsedTransaction {
                id: txn_id,
                session_id,
                events: Vec::new(),
            }
        });

        if transaction.session_id != session_id {
            bail!(
                "simple-elle transaction {txn_id} appears in multiple sessions: {} and {}",
                transaction.session_id,
                session_id
            );
        }

        transaction.events.push(ParsedEvent {
            key,
            value,
            query_result_elle,
            event_type,
        });
    }

    if lines.next().is_some() {
        bail!("simple-elle input contains more than the declared {n_lines} lines");
    }

    let mut sessions_vec = Vec::new();
    for session_id in session_order {
        let txn_ids = sessions
            .get(&session_id)
            .ok_or_else(|| anyhow!("missing simple-elle session {session_id}"))?;
        let mut session = ParsedSession {
            id: session_id,
            transactions: Vec::new(),
        };
        for txn_id in txn_ids {
            let transaction = transactions
                .get(txn_id)
                .ok_or_else(|| anyhow!("missing simple-elle transaction {txn_id}"))?;
            session.transactions.push(transaction.clone());
        }
        sessions_vec.push(session);
    }

    let init_value = InitValue::Null;
    let stats = ParsedHistoryStats::from_sessions(&sessions_vec);
    let workload = build_workload(&sessions_vec, init_value, &BTreeMap::new());
    Ok(ParsedSimpleElleHistory {
        stats,
        init_value,
        workload,
        known_ww,
    })
}

fn next_token<'a, I>(parts: &mut I, field_name: &str, line: &str) -> Result<&'a str>
where
    I: Iterator<Item = &'a str>,
{
    parts
        .next()
        .ok_or_else(|| anyhow!("missing {field_name} while parsing simple-elle line {line:?}"))
}

fn parse_i64_token<'a, I>(parts: &mut I, field_name: &str, line: &str) -> Result<i64>
where
    I: Iterator<Item = &'a str>,
{
    next_token(parts, field_name, line)?
        .parse()
        .with_context(|| format!("invalid {field_name} while parsing simple-elle line {line:?}"))
}

fn parse_usize_token<'a, I>(parts: &mut I, field_name: &str, line: &str) -> Result<usize>
where
    I: Iterator<Item = &'a str>,
{
    next_token(parts, field_name, line)?
        .parse()
        .with_context(|| format!("invalid {field_name} while parsing simple-elle line {line:?}"))
}
