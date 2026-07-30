use std::cmp::Ordering;

use anyhow::{Result, anyhow};
use ordered_float::OrderedFloat;

use crate::schema::TableSchema;
use crate::sql::{BinaryOp, ColumnRef, SimpleExpr};

use super::{RowSnapshot, RowValue, values_cmp, values_equal};

fn predicate_value(value: RowValue) -> Result<Option<bool>> {
    match value {
        RowValue::Bool(b) => Ok(Some(b)),
        RowValue::Null => Ok(None),
        other => Err(anyhow!("expected boolean value, found {other:?}")),
    }
}

fn numeric_value(value: RowValue) -> Result<Option<f64>> {
    match value {
        RowValue::Int(value) => Ok(Some(value as f64)),
        RowValue::Real(value) => Ok(Some(value.into_inner())),
        RowValue::Null => Ok(None),
        other => Err(anyhow!("expected numeric value, found {other:?}")),
    }
}

fn numeric_binary_op(op: BinaryOp, left: RowValue, right: RowValue) -> Result<RowValue> {
    if matches!(left, RowValue::Null) || matches!(right, RowValue::Null) {
        return Ok(RowValue::Null);
    }

    match (op, left, right) {
        (BinaryOp::Add, RowValue::Int(left), RowValue::Int(right)) => left
            .checked_add(right)
            .map(RowValue::Int)
            .ok_or_else(|| anyhow!("integer addition overflow")),
        (BinaryOp::Sub, RowValue::Int(left), RowValue::Int(right)) => left
            .checked_sub(right)
            .map(RowValue::Int)
            .ok_or_else(|| anyhow!("integer subtraction overflow")),
        (BinaryOp::Mul, RowValue::Int(left), RowValue::Int(right)) => left
            .checked_mul(right)
            .map(RowValue::Int)
            .ok_or_else(|| anyhow!("integer multiplication overflow")),
        (BinaryOp::Mod, RowValue::Int(left), RowValue::Int(right)) => left
            .checked_rem(right)
            .map(RowValue::Int)
            .ok_or_else(|| anyhow!("integer modulo by zero or overflow")),
        // MySQL like here. 10 / 4 = 2.5, not 2.
        (BinaryOp::Div, left, right) => {
            let left = numeric_value(left)?.expect("NULL handled above");
            let right = numeric_value(right)?.expect("NULL handled above");
            if right == 0.0 {
                return Err(anyhow!("division by zero"));
            }
            Ok(RowValue::Real(OrderedFloat(left / right)))
        }
        (BinaryOp::Mod, left, right) => {
            let left = numeric_value(left)?.expect("NULL handled above");
            let right = numeric_value(right)?.expect("NULL handled above");
            if right == 0.0 {
                return Err(anyhow!("modulo by zero"));
            }
            Ok(RowValue::Real(OrderedFloat(left % right)))
        }
        (BinaryOp::Add | BinaryOp::Sub | BinaryOp::Mul, left, right) => {
            let left = numeric_value(left)?.expect("NULL handled above");
            let right = numeric_value(right)?.expect("NULL handled above");
            let value = match op {
                BinaryOp::Add => left + right,
                BinaryOp::Sub => left - right,
                BinaryOp::Mul => left * right,
                _ => unreachable!(),
            };
            Ok(RowValue::Real(OrderedFloat(value)))
        }
        _ => unreachable!("non-arithmetic operator passed to numeric_binary_op"),
    }
}

pub(super) fn eval_expr_to_value_with<F>(expr: &SimpleExpr, resolve: &F) -> Result<RowValue>
where
    F: Fn(&ColumnRef) -> Result<RowValue>,
{
    match expr {
        SimpleExpr::Column(column) => resolve(column),
        SimpleExpr::Number(n) => Ok(RowValue::Int(*n)),
        SimpleExpr::Real(r) => Ok(RowValue::Real(OrderedFloat(*r))),
        SimpleExpr::String(s) => Ok(RowValue::String(s.clone())),
        SimpleExpr::Bool(b) => Ok(RowValue::Bool(*b)),
        SimpleExpr::Null => Ok(RowValue::Null),
        SimpleExpr::Binary { op, left, right } => match op {
            BinaryOp::Add | BinaryOp::Sub | BinaryOp::Mul | BinaryOp::Div | BinaryOp::Mod => {
                let lhs = eval_expr_to_value_with(left, resolve)?;
                let rhs = eval_expr_to_value_with(right, resolve)?;
                numeric_binary_op(*op, lhs, rhs)
            }
            BinaryOp::Eq => {
                let lhs = eval_expr_to_value_with(left, resolve)?;
                let rhs = eval_expr_to_value_with(right, resolve)?;
                if matches!(lhs, RowValue::Null) || matches!(rhs, RowValue::Null) {
                    return Ok(RowValue::Null);
                }
                Ok(RowValue::Bool(values_equal(&lhs, &rhs)))
            }
            BinaryOp::NotEq => {
                let lhs = eval_expr_to_value_with(left, resolve)?;
                let rhs = eval_expr_to_value_with(right, resolve)?;
                if matches!(lhs, RowValue::Null) || matches!(rhs, RowValue::Null) {
                    return Ok(RowValue::Null);
                }
                Ok(RowValue::Bool(!values_equal(&lhs, &rhs)))
            }
            BinaryOp::Lt | BinaryOp::Lte | BinaryOp::Gt | BinaryOp::Gte => {
                let lhs = eval_expr_to_value_with(left, resolve)?;
                let rhs = eval_expr_to_value_with(right, resolve)?;
                if matches!(lhs, RowValue::Null) || matches!(rhs, RowValue::Null) {
                    return Ok(RowValue::Null);
                }
                let cmp = values_cmp(&lhs, &rhs).ok_or_else(|| {
                    anyhow!(
                        "cannot compare values {:?} and {:?} with {:?}",
                        lhs,
                        rhs,
                        op
                    )
                })?;
                let result = match op {
                    BinaryOp::Lt => cmp == Ordering::Less,
                    BinaryOp::Lte => cmp == Ordering::Less || cmp == Ordering::Equal,
                    BinaryOp::Gt => cmp == Ordering::Greater,
                    BinaryOp::Gte => cmp == Ordering::Greater || cmp == Ordering::Equal,
                    _ => unreachable!(),
                };
                Ok(RowValue::Bool(result))
            }
            BinaryOp::And => {
                let left_bool = predicate_value(eval_expr_to_value_with(left, resolve)?)?;
                match left_bool {
                    Some(false) => Ok(RowValue::Bool(false)),
                    Some(true) => {
                        match predicate_value(eval_expr_to_value_with(right, resolve)?)? {
                            Some(value) => Ok(RowValue::Bool(value)),
                            None => Ok(RowValue::Null),
                        }
                    }
                    None => match predicate_value(eval_expr_to_value_with(right, resolve)?)? {
                        Some(false) => Ok(RowValue::Bool(false)),
                        Some(true) | None => Ok(RowValue::Null),
                    },
                }
            }
            BinaryOp::Or => {
                let left_bool = predicate_value(eval_expr_to_value_with(left, resolve)?)?;
                match left_bool {
                    Some(true) => Ok(RowValue::Bool(true)),
                    Some(false) => {
                        match predicate_value(eval_expr_to_value_with(right, resolve)?)? {
                            Some(value) => Ok(RowValue::Bool(value)),
                            None => Ok(RowValue::Null),
                        }
                    }
                    None => match predicate_value(eval_expr_to_value_with(right, resolve)?)? {
                        Some(true) => Ok(RowValue::Bool(true)),
                        Some(false) | None => Ok(RowValue::Null),
                    },
                }
            }
        },
        SimpleExpr::Not(inner) => {
            match predicate_value(eval_expr_to_value_with(inner, resolve)?)? {
                Some(value) => Ok(RowValue::Bool(!value)),
                None => Ok(RowValue::Null),
            }
        }
        SimpleExpr::IsNull(inner) => Ok(RowValue::Bool(matches!(
            eval_expr_to_value_with(inner, resolve)?,
            RowValue::Null
        ))),
        SimpleExpr::IsNotNull(inner) => Ok(RowValue::Bool(!matches!(
            eval_expr_to_value_with(inner, resolve)?,
            RowValue::Null
        ))),
    }
}

pub(super) fn eval_expr_to_value(
    expr: &SimpleExpr,
    schema: &TableSchema,
    row: &RowSnapshot,
) -> Result<RowValue> {
    eval_expr_to_value_with(expr, &|column| {
        if let Some(qualifier) = &column.qualifier {
            if qualifier != schema.table_name() {
                return Err(anyhow!(
                    "unknown table qualifier {qualifier} for column {}",
                    column.name
                ));
            }
        }
        row.value_by_name(schema, &column.name)
    })
}

pub fn eval_expr_to_bool(
    expr: &SimpleExpr,
    schema: &TableSchema,
    row: &RowSnapshot,
) -> Result<bool> {
    let value = eval_expr_to_value(expr, schema, row)?;
    value.as_bool()
}

pub(super) fn eval_expr_to_bool_with<F>(expr: &SimpleExpr, resolve: &F) -> Result<bool>
where
    F: Fn(&ColumnRef) -> Result<RowValue>,
{
    let value = eval_expr_to_value_with(expr, resolve)?;
    value.as_bool()
}

pub(super) fn row_matches_where(
    schema: &TableSchema,
    snapshot: &RowSnapshot,
    where_clause: &Option<SimpleExpr>,
) -> Result<bool> {
    if !snapshot.exists() {
        return Ok(false);
    }
    if let Some(expr) = where_clause {
        eval_expr_to_bool(expr, schema, snapshot)
    } else {
        Ok(true)
    }
}
