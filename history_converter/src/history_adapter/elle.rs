use std::collections::{BTreeMap, HashMap};
use std::fs;
use std::path::Path;

use anyhow::{Context, Result, anyhow, bail};

use super::types::{
    InitValue, ParsedEvent, ParsedEventType, ParsedHistoryStats, ParsedHistoryWorkload,
    ParsedSession, ParsedTransaction,
};
use super::workload::build_workload;

pub fn parse_elle_history_file(path: &Path) -> Result<ParsedHistoryWorkload> {
    let input =
        fs::read_to_string(path).with_context(|| format!("failed to read {}", path.display()))?;
    parse_elle_history_text(&input)
}

pub fn parse_elle_history_text(input: &str) -> Result<ParsedHistoryWorkload> {
    let mut session_order = Vec::new();
    let mut session_transactions: HashMap<i64, Vec<i64>> = HashMap::new();
    let mut transactions = Vec::new();

    for raw_line in input.lines() {
        let line = raw_line.trim();
        if line.is_empty() {
            continue;
        }

        let Some((session_id, events)) = parse_elle_line(line)? else {
            continue;
        };

        if !session_transactions.contains_key(&session_id) {
            session_order.push(session_id);
            session_transactions.insert(session_id, Vec::new());
        }

        let txn_id = transactions.len() as i64;
        session_transactions
            .get_mut(&session_id)
            .expect("session must exist")
            .push(txn_id);
        transactions.push(ParsedTransaction {
            id: txn_id,
            session_id,
            events,
        });
    }

    let mut transactions_by_id = transactions
        .into_iter()
        .map(|txn| (txn.id, txn))
        .collect::<HashMap<_, _>>();
    let mut sessions = Vec::new();
    for session_id in session_order {
        let txn_ids = session_transactions
            .remove(&session_id)
            .ok_or_else(|| anyhow!("missing elle session {session_id}"))?;
        let mut session = ParsedSession {
            id: session_id,
            transactions: Vec::new(),
        };
        for txn_id in txn_ids {
            let transaction = transactions_by_id
                .remove(&txn_id)
                .ok_or_else(|| anyhow!("missing elle transaction {txn_id}"))?;
            session.transactions.push(transaction);
        }
        sessions.push(session);
    }

    let init_value = InitValue::Null;
    let stats = ParsedHistoryStats::from_sessions(&sessions);
    let workload = build_workload(&sessions, init_value, &BTreeMap::new());
    Ok(ParsedHistoryWorkload {
        stats,
        init_value,
        workload,
    })
}

fn parse_elle_line(line: &str) -> Result<Option<(i64, Vec<ParsedEvent>)>> {
    if parse_line_log_type(line)? != LogType::Ok {
        return Ok(None);
    }

    let mut parser = EdnParser::new(line);
    let value = parser.parse_value()?;
    parser.finish()?;

    let EdnValue::Map(entries) = value else {
        bail!("elle line must be an edn map: {line:?}");
    };

    let mut log_type = None;
    let mut process = None;
    let mut transaction_value = None;

    for (key, value) in entries {
        match key.as_str() {
            ":type" => log_type = Some(parse_log_type(&value)?),
            ":f" => parse_elle_function(&value)?,
            ":value" => transaction_value = Some(parse_transaction_value(&value)?),
            ":time" => {
                let _ = expect_int(&value)?;
            }
            ":process" => process = Some(expect_int(&value)?),
            ":index" => {
                let _ = expect_int(&value)?;
            }
            other => bail!("unknown elle key {other:?} in line {line:?}"),
        }
    }

    if log_type != Some(LogType::Ok) {
        return Ok(None);
    }

    let process = process.ok_or_else(|| anyhow!("missing :process in elle line {line:?}"))?;
    let transaction_value =
        transaction_value.ok_or_else(|| anyhow!("missing :value in elle line {line:?}"))?;
    Ok(Some((process, transaction_value)))
}

fn parse_line_log_type(line: &str) -> Result<LogType> {
    let mut parser = EdnParser::new(line);
    parser.expect_byte(b'{')?;
    loop {
        parser.skip_separators();
        if parser.try_consume_byte(b'}') {
            bail!("missing :type in elle line {line:?}");
        }

        let key = parser.parse_keyword()?;
        if key == ":type" {
            return parse_log_type(&parser.parse_value()?);
        }
        parser.skip_value()?;
    }
}

fn parse_log_type(value: &EdnValue) -> Result<LogType> {
    match expect_keyword(value)? {
        ":invoke" => Ok(LogType::Invoke),
        ":ok" => Ok(LogType::Ok),
        ":fail" => Ok(LogType::Fail),
        ":info" => Ok(LogType::Info),
        other => bail!("unknown elle :type {other:?}"),
    }
}

fn parse_elle_function(value: &EdnValue) -> Result<()> {
    let function = expect_keyword(value)?;
    if function != ":txn" {
        bail!("unknown elle :f {function:?}");
    }
    Ok(())
}

fn parse_transaction_value(value: &EdnValue) -> Result<Vec<ParsedEvent>> {
    let events = expect_vector(value)?;
    let mut parsed = Vec::with_capacity(events.len());
    for event in events {
        parsed.push(parse_event(event)?);
    }
    Ok(parsed)
}

fn parse_event(value: &EdnValue) -> Result<ParsedEvent> {
    let fields = expect_vector(value)?;
    if fields.len() != 3 {
        bail!("invalid elle event {value:?}");
    }

    match expect_keyword(&fields[0])? {
        ":r" => {
            let key = expect_int(&fields[1])?;
            let list = parse_read_list(&fields[2])?;
            Ok(ParsedEvent {
                key,
                value: list.last().copied(),
                query_result_elle: Some(list),
                event_type: ParsedEventType::Read,
            })
        }
        ":append" => Ok(ParsedEvent {
            key: expect_int(&fields[1])?,
            value: Some(expect_int(&fields[2])?),
            query_result_elle: None,
            event_type: ParsedEventType::Write,
        }),
        other => bail!("unknown elle event kind {other:?}"),
    }
}

fn parse_read_list(value: &EdnValue) -> Result<Vec<i64>> {
    match value {
        EdnValue::Nil => Ok(Vec::new()),
        EdnValue::Vector(values) => values.iter().map(expect_int).collect(),
        other => bail!("invalid elle read value {other:?}"),
    }
}

fn expect_keyword(value: &EdnValue) -> Result<&str> {
    match value {
        EdnValue::Keyword(keyword) => Ok(keyword),
        other => bail!("expected keyword, found {other:?}"),
    }
}

fn expect_int(value: &EdnValue) -> Result<i64> {
    match value {
        EdnValue::Int(value) => Ok(*value),
        other => bail!("expected integer, found {other:?}"),
    }
}

fn expect_vector(value: &EdnValue) -> Result<&[EdnValue]> {
    match value {
        EdnValue::Vector(values) => Ok(values),
        other => bail!("expected vector, found {other:?}"),
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum LogType {
    Invoke,
    Ok,
    Fail,
    Info,
}

#[derive(Debug, Clone, PartialEq)]
enum EdnValue {
    Map(Vec<(String, EdnValue)>),
    Vector(Vec<EdnValue>),
    Keyword(String),
    Int(i64),
    Nil,
}

struct EdnParser<'a> {
    input: &'a [u8],
    pos: usize,
}

impl<'a> EdnParser<'a> {
    fn new(input: &'a str) -> Self {
        Self {
            input: input.as_bytes(),
            pos: 0,
        }
    }

    fn parse_value(&mut self) -> Result<EdnValue> {
        self.skip_separators();
        match self.peek_byte() {
            Some(b'{') => self.parse_map(),
            Some(b'[') => self.parse_vector(),
            Some(b':') => self.parse_keyword().map(EdnValue::Keyword),
            Some(b'-' | b'0'..=b'9') => self.parse_int().map(EdnValue::Int),
            Some(b'n') => self.parse_nil(),
            Some(other) => bail!("unexpected elle token byte 0x{other:02x}"),
            None => bail!("unexpected end of elle input"),
        }
    }

    fn skip_value(&mut self) -> Result<()> {
        self.skip_separators();
        match self.peek_byte() {
            Some(b'{') => self.skip_map(),
            Some(b'[') => self.skip_vector(),
            Some(b'#') => self.skip_set(),
            Some(b':') => {
                let _ = self.parse_keyword()?;
                Ok(())
            }
            Some(b'"') => self.skip_string(),
            Some(b'-' | b'0'..=b'9') => {
                let _ = self.parse_int()?;
                Ok(())
            }
            Some(b'n') => {
                let _ = self.parse_nil()?;
                Ok(())
            }
            Some(other) if is_symbol_start(other) => self.skip_symbol(),
            Some(other) => bail!("unexpected elle token byte 0x{other:02x}"),
            None => bail!("unexpected end of elle input"),
        }
    }

    fn parse_map(&mut self) -> Result<EdnValue> {
        self.expect_byte(b'{')?;
        let mut entries = Vec::new();
        loop {
            self.skip_separators();
            if self.try_consume_byte(b'}') {
                break;
            }
            let key = self.parse_keyword()?;
            let value = self.parse_value()?;
            entries.push((key, value));
        }
        Ok(EdnValue::Map(entries))
    }

    fn skip_map(&mut self) -> Result<()> {
        self.expect_byte(b'{')?;
        loop {
            self.skip_separators();
            if self.try_consume_byte(b'}') {
                return Ok(());
            }
            self.skip_value()?;
            self.skip_value()?;
        }
    }

    fn parse_vector(&mut self) -> Result<EdnValue> {
        self.expect_byte(b'[')?;
        let mut values = Vec::new();
        loop {
            self.skip_separators();
            if self.try_consume_byte(b']') {
                break;
            }
            values.push(self.parse_value()?);
        }
        Ok(EdnValue::Vector(values))
    }

    fn skip_vector(&mut self) -> Result<()> {
        self.expect_byte(b'[')?;
        loop {
            self.skip_separators();
            if self.try_consume_byte(b']') {
                return Ok(());
            }
            self.skip_value()?;
        }
    }

    fn skip_set(&mut self) -> Result<()> {
        self.expect_byte(b'#')?;
        self.expect_byte(b'{')?;
        loop {
            self.skip_separators();
            if self.try_consume_byte(b'}') {
                return Ok(());
            }
            self.skip_value()?;
        }
    }

    fn parse_keyword(&mut self) -> Result<String> {
        self.expect_byte(b':')?;
        let start = self.pos - 1;
        while matches!(self.peek_byte(), Some(byte) if !is_delimiter(byte)) {
            self.pos += 1;
        }
        std::str::from_utf8(&self.input[start..self.pos])
            .map(str::to_owned)
            .map_err(Into::into)
    }

    fn parse_int(&mut self) -> Result<i64> {
        let start = self.pos;
        if self.try_consume_byte(b'-') && !matches!(self.peek_byte(), Some(b'0'..=b'9')) {
            bail!("invalid elle integer");
        }
        while matches!(self.peek_byte(), Some(b'0'..=b'9')) {
            self.pos += 1;
        }
        std::str::from_utf8(&self.input[start..self.pos])?
            .parse()
            .map_err(Into::into)
    }

    fn parse_nil(&mut self) -> Result<EdnValue> {
        if self.remaining().starts_with(b"nil") {
            self.pos += 3;
            Ok(EdnValue::Nil)
        } else {
            bail!("invalid elle token")
        }
    }

    fn skip_string(&mut self) -> Result<()> {
        self.expect_byte(b'"')?;
        loop {
            match self.peek_byte() {
                Some(b'"') => {
                    self.pos += 1;
                    return Ok(());
                }
                Some(b'\\') => {
                    self.pos += 1;
                    if self.peek_byte().is_none() {
                        bail!("unterminated elle string escape");
                    }
                    self.pos += 1;
                }
                Some(_) => self.pos += 1,
                None => bail!("unterminated elle string"),
            }
        }
    }

    fn skip_symbol(&mut self) -> Result<()> {
        let start = self.pos;
        while matches!(self.peek_byte(), Some(byte) if !is_delimiter(byte)) {
            self.pos += 1;
        }
        if self.pos == start {
            bail!("invalid elle symbol");
        }
        Ok(())
    }

    fn finish(&mut self) -> Result<()> {
        self.skip_separators();
        if self.pos != self.input.len() {
            bail!("unexpected trailing elle input");
        }
        Ok(())
    }

    fn skip_separators(&mut self) {
        while matches!(self.peek_byte(), Some(b' ' | b'\t' | b'\r' | b'\n' | b',')) {
            self.pos += 1;
        }
    }

    fn peek_byte(&self) -> Option<u8> {
        self.input.get(self.pos).copied()
    }

    fn try_consume_byte(&mut self, byte: u8) -> bool {
        if self.peek_byte() == Some(byte) {
            self.pos += 1;
            true
        } else {
            false
        }
    }

    fn expect_byte(&mut self, byte: u8) -> Result<()> {
        match self.peek_byte() {
            Some(found) if found == byte => {
                self.pos += 1;
                Ok(())
            }
            Some(found) => bail!("expected byte 0x{byte:02x}, found 0x{found:02x}"),
            None => bail!("unexpected end of elle input"),
        }
    }

    fn remaining(&self) -> &'a [u8] {
        &self.input[self.pos..]
    }
}

fn is_delimiter(byte: u8) -> bool {
    matches!(
        byte,
        b' ' | b'\t' | b'\r' | b'\n' | b',' | b'{' | b'}' | b'[' | b']' | b'"'
    )
}

fn is_symbol_start(byte: u8) -> bool {
    byte.is_ascii_alphabetic()
        || matches!(
            byte,
            b'*' | b'+' | b'!' | b'?' | b'<' | b'>' | b'=' | b'_' | b'/' | b'.'
        )
}
