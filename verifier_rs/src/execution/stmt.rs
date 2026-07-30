use std::collections::HashMap;

use anyhow::{Result, anyhow};

use crate::sql::InsertStmt;
use crate::values::ScalarValue;

pub fn extract_insert_values(stmt: &InsertStmt) -> Result<Vec<HashMap<String, ScalarValue>>> {
    if stmt.columns.is_empty() {
        return Err(anyhow!(
            "insert statement without explicit columns is unsupported"
        ));
    }

    let mut rows = Vec::new();
    for row_exprs in &stmt.rows {
        if row_exprs.len() != stmt.columns.len() {
            return Err(anyhow!("insert values length does not match column list"));
        }

        let mut row_map = HashMap::new();
        for (col, expr) in stmt.columns.iter().zip(row_exprs.iter()) {
            let literal = expr
                .as_literal()
                .ok_or_else(|| anyhow!("insert values must be literals"))?;
            row_map.insert(col.clone(), ScalarValue::from_literal(&literal));
        }
        rows.push(row_map);
    }

    Ok(rows)
}
