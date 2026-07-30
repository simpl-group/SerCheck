use anyhow::{Result, anyhow, bail};
use sqlparser::ast::{
    AssignmentTarget, BinaryOperator, Delete as SqlDelete, Expr, FromTable, GroupByExpr,
    Insert as SqlInsert, JoinConstraint, JoinOperator, ObjectName, ObjectNamePart, Select,
    SelectItem, SelectItemQualifiedWildcardKind, SetExpr, Statement, TableFactor, TableObject,
    TableWithJoins, Value, Values, WildcardAdditionalOptions,
};
use sqlparser::dialect::GenericDialect;
use sqlparser::parser::Parser;

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct ColumnRef {
    pub qualifier: Option<String>,
    pub name: String,
}

#[derive(Clone, Debug)]
pub enum SimpleExpr {
    Column(ColumnRef),
    Number(i64),
    Real(f64),
    String(String),
    Bool(bool),
    Null,
    Binary {
        op: BinaryOp,
        left: Box<SimpleExpr>,
        right: Box<SimpleExpr>,
    },
    Not(Box<SimpleExpr>),
    IsNull(Box<SimpleExpr>),
    IsNotNull(Box<SimpleExpr>),
}

#[derive(Clone, Debug)]
pub enum LiteralValue {
    Int(i64),
    Real(f64),
    String(String),
    Bool(bool),
    Null,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BinaryOp {
    Add,
    Sub,
    Mul,
    Div,
    Mod,
    Eq,
    NotEq,
    Lt,
    Lte,
    Gt,
    Gte,
    And,
    Or,
}

#[derive(Clone, Debug)]
pub struct Assignment {
    pub column: String,
    pub value: SimpleExpr,
}

#[derive(Clone, Debug)]
pub enum ProjectionItem {
    All,
    QualifiedAll(String),
    Expr {
        expr: SimpleExpr,
        alias: Option<String>,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum JoinKind {
    Inner,
    Left,
    Right,
    Full,
    Cross,
}

#[derive(Clone, Debug)]
pub enum FromNode {
    Table {
        name: String,
        alias: Option<String>,
    },
    Join {
        left: Box<FromNode>,
        right: Box<FromNode>,
        kind: JoinKind,
        on: Option<SimpleExpr>,
    },
}

#[derive(Clone, Debug)]
pub struct UpdateStmt {
    pub table: Option<String>,
    pub assignments: Vec<Assignment>,
    pub selection: Option<SimpleExpr>,
    pub returning: Option<Vec<ProjectionItem>>,
}

#[derive(Clone, Debug)]
pub struct SelectStmt {
    pub from: Vec<FromNode>,
    pub projection: Vec<ProjectionItem>,
    pub selection: Option<SimpleExpr>,
}

#[derive(Clone, Debug)]
pub struct InsertStmt {
    pub table: Option<String>,
    pub columns: Vec<String>,
    pub rows: Vec<Vec<SimpleExpr>>,
    pub returning: Option<Vec<ProjectionItem>>,
}

#[derive(Clone, Debug)]
pub struct DeleteStmt {
    pub table: Option<String>,
    pub selection: Option<SimpleExpr>,
    pub returning: Option<Vec<ProjectionItem>>,
}

#[derive(Clone, Debug)]
pub enum StatementKind {
    Update(UpdateStmt),
    Select(SelectStmt),
    Insert(InsertStmt),
    Delete(DeleteStmt),
}

impl ColumnRef {
    pub fn unqualified(name: impl Into<String>) -> Self {
        Self {
            qualifier: None,
            name: name.into(),
        }
    }
}

impl SimpleExpr {
    pub fn as_literal(&self) -> Option<LiteralValue> {
        match self {
            SimpleExpr::Number(n) => Some(LiteralValue::Int(*n)),
            SimpleExpr::Real(r) => Some(LiteralValue::Real(*r)),
            SimpleExpr::String(s) => Some(LiteralValue::String(s.clone())),
            SimpleExpr::Bool(b) => Some(LiteralValue::Bool(*b)),
            SimpleExpr::Null => Some(LiteralValue::Null),
            SimpleExpr::Binary { .. }
            | SimpleExpr::Column(_)
            | SimpleExpr::Not(_)
            | SimpleExpr::IsNull(_)
            | SimpleExpr::IsNotNull(_) => None,
        }
    }
}

pub fn parse_statement(sql: &str) -> Result<StatementKind> {
    let dialect = GenericDialect {};
    let mut statements = Parser::parse_sql(&dialect, sql)?;
    if statements.len() != 1 {
        bail!("expected a single statement, found {}", statements.len());
    }
    let statement = statements.remove(0);
    match statement {
        Statement::Update {
            table,
            assignments,
            selection,
            returning,
            ..
        } => {
            let mut assigns = Vec::with_capacity(assignments.len());
            for assignment in assignments {
                let column = match assignment.target {
                    AssignmentTarget::ColumnName(name) => last_name_from_object(&name)?,
                    AssignmentTarget::Tuple(_) => {
                        bail!("tuple assignments are unsupported")
                    }
                };
                let value = expr_from_sql(&assignment.value)?;
                assigns.push(Assignment { column, value });
            }
            Ok(StatementKind::Update(UpdateStmt {
                table: simple_table_name_from_table_with_joins(&table)?,
                assignments: assigns,
                selection: selection.map(|expr| expr_from_sql(&expr)).transpose()?,
                returning: returning
                    .map(|items| projection_items_from_sql(items, false))
                    .transpose()?,
            }))
        }
        Statement::Query(query) => {
            if query.with.is_some()
                || query.order_by.is_some()
                || query.limit_clause.is_some()
                || query.fetch.is_some()
                || !query.locks.is_empty()
                || query.for_clause.is_some()
                || query.settings.is_some()
                || query.format_clause.is_some()
                || !query.pipe_operators.is_empty()
            {
                bail!("unsupported query clause in SELECT");
            }

            match *query.body {
                SetExpr::Select(select) => select_stmt_from_sql(*select).map(StatementKind::Select),
                _ => bail!("unsupported query body"),
            }
        }
        Statement::Insert(insert) => {
            let SqlInsert {
                table,
                columns,
                source,
                assignments,
                returning,
                ..
            } = insert;
            if !assignments.is_empty() {
                bail!("INSERT ... SET syntax is unsupported");
            }
            let cols = columns.into_iter().map(|ident| ident.value).collect();
            let mut rows = Vec::new();
            let source = source.ok_or_else(|| anyhow!("insert without values is unsupported"))?;
            match *source.body {
                SetExpr::Values(Values {
                    rows: value_rows, ..
                }) => {
                    for tuple in value_rows {
                        let mut row_exprs = Vec::with_capacity(tuple.len());
                        for expr in tuple {
                            row_exprs.push(expr_from_sql(&expr)?);
                        }
                        rows.push(row_exprs);
                    }
                }
                _ => bail!("unsupported insert source"),
            }
            Ok(StatementKind::Insert(InsertStmt {
                table: table_name_from_table_object(&table)?,
                columns: cols,
                rows,
                returning: returning
                    .map(|items| projection_items_from_sql(items, false))
                    .transpose()?,
            }))
        }
        Statement::Delete(delete) => {
            let SqlDelete {
                selection,
                from,
                returning,
                ..
            } = delete;
            Ok(StatementKind::Delete(DeleteStmt {
                table: simple_table_name_from_from_table(&from)?,
                selection: selection.map(|expr| expr_from_sql(&expr)).transpose()?,
                returning: returning
                    .map(|items| projection_items_from_sql(items, false))
                    .transpose()?,
            }))
        }
        other => bail!("unsupported statement type: {:?}", other),
    }
}

fn select_stmt_from_sql(select: Select) -> Result<SelectStmt> {
    if select.distinct.is_some()
        || select.top.is_some()
        || select.exclude.is_some()
        || select.into.is_some()
        || !select.lateral_views.is_empty()
        || select.prewhere.is_some()
        || !matches!(select.group_by, GroupByExpr::Expressions(ref exprs, ref modifiers) if exprs.is_empty() && modifiers.is_empty())
        || !select.cluster_by.is_empty()
        || !select.distribute_by.is_empty()
        || !select.sort_by.is_empty()
        || select.having.is_some()
        || !select.named_window.is_empty()
        || select.qualify.is_some()
        || select.value_table_mode.is_some()
        || select.connect_by.is_some()
    {
        bail!("unsupported SELECT clause");
    }
    if select.from.is_empty() {
        bail!("SELECT without FROM is unsupported");
    }

    let from = select
        .from
        .iter()
        .map(from_node_from_table_with_joins)
        .collect::<Result<Vec<_>>>()?;
    Ok(SelectStmt {
        from,
        projection: projection_items_from_sql(select.projection, true)?,
        selection: select
            .selection
            .map(|expr| expr_from_sql(&expr))
            .transpose()?,
    })
}

fn simple_table_name_from_table_with_joins(table: &TableWithJoins) -> Result<Option<String>> {
    if !table.joins.is_empty() {
        bail!("joined write targets are unsupported");
    }
    match &table.relation {
        TableFactor::Table {
            name, alias, args, ..
        } => {
            if alias.is_some() || args.is_some() {
                bail!("aliased or function write targets are unsupported");
            }
            Ok(Some(table_name_from_object(name)))
        }
        _ => bail!("unsupported write target"),
    }
}

fn simple_table_name_from_from_table(from: &FromTable) -> Result<Option<String>> {
    match from {
        FromTable::WithFromKeyword(list) | FromTable::WithoutKeyword(list) => {
            if list.len() != 1 {
                bail!("DELETE from multiple tables is unsupported");
            }
            match list.first() {
                Some(table) => simple_table_name_from_table_with_joins(table),
                None => Ok(None),
            }
        }
    }
}

fn table_name_from_table_object(table: &TableObject) -> Result<Option<String>> {
    match table {
        TableObject::TableName(name) => Ok(Some(table_name_from_object(name))),
        TableObject::TableFunction(_) => bail!("table functions are unsupported"),
    }
}

fn table_name_from_object(name: &ObjectName) -> String {
    name.to_string()
}

fn last_name_from_object(name: &ObjectName) -> Result<String> {
    name.0
        .last()
        .and_then(ObjectNamePart::as_ident)
        .map(|ident| ident.value.clone())
        .ok_or_else(|| anyhow!("object name has no identifier"))
}

fn from_node_from_table_with_joins(table: &TableWithJoins) -> Result<FromNode> {
    let mut node = from_node_from_table_factor(&table.relation)?;
    for join in &table.joins {
        let right = from_node_from_table_factor(&join.relation)?;
        let (kind, on) = join_kind_and_on(&join.join_operator)?;
        node = FromNode::Join {
            left: Box::new(node),
            right: Box::new(right),
            kind,
            on,
        };
    }
    Ok(node)
}

fn from_node_from_table_factor(table: &TableFactor) -> Result<FromNode> {
    match table {
        TableFactor::Table {
            name,
            alias,
            args,
            with_hints,
            version,
            partitions,
            json_path,
            sample,
            index_hints,
            ..
        } => {
            if args.is_some()
                || !with_hints.is_empty()
                || version.is_some()
                || !partitions.is_empty()
                || json_path.is_some()
                || sample.is_some()
                || !index_hints.is_empty()
            {
                bail!("unsupported table factor options");
            }
            Ok(FromNode::Table {
                name: table_name_from_object(name),
                alias: alias.as_ref().map(|alias| alias.name.value.clone()),
            })
        }
        TableFactor::NestedJoin {
            table_with_joins,
            alias,
        } => {
            if alias.is_some() {
                bail!("aliases on nested join expressions are unsupported");
            }
            from_node_from_table_with_joins(table_with_joins)
        }
        _ => bail!("unsupported table factor"),
    }
}

fn join_kind_and_on(operator: &JoinOperator) -> Result<(JoinKind, Option<SimpleExpr>)> {
    let (kind, constraint) = match operator {
        JoinOperator::Join(constraint) | JoinOperator::Inner(constraint) => {
            (JoinKind::Inner, constraint)
        }
        JoinOperator::Left(constraint) | JoinOperator::LeftOuter(constraint) => {
            (JoinKind::Left, constraint)
        }
        JoinOperator::Right(constraint) | JoinOperator::RightOuter(constraint) => {
            (JoinKind::Right, constraint)
        }
        JoinOperator::FullOuter(constraint) => (JoinKind::Full, constraint),
        JoinOperator::CrossJoin(constraint) => (JoinKind::Cross, constraint),
        _ => bail!("unsupported join operator: {:?}", operator),
    };

    let on = match constraint {
        JoinConstraint::On(expr) => Some(expr_from_sql(expr)?),
        JoinConstraint::None => None,
        JoinConstraint::Using(_) => bail!("JOIN USING is unsupported"),
        JoinConstraint::Natural => bail!("NATURAL JOIN is unsupported"),
    };
    if kind == JoinKind::Cross && on.is_some() {
        bail!("CROSS JOIN with ON is unsupported");
    }
    Ok((kind, on))
}

fn projection_items_from_sql(
    items: Vec<SelectItem>,
    allow_alias: bool,
) -> Result<Vec<ProjectionItem>> {
    let mut projection = Vec::with_capacity(items.len());
    for item in items {
        match item {
            SelectItem::Wildcard(options) => {
                ensure_plain_wildcard(&options)?;
                projection.push(ProjectionItem::All);
            }
            SelectItem::QualifiedWildcard(kind, options) => {
                ensure_plain_wildcard(&options)?;
                match kind {
                    SelectItemQualifiedWildcardKind::ObjectName(name) => {
                        projection
                            .push(ProjectionItem::QualifiedAll(table_name_from_object(&name)));
                    }
                    SelectItemQualifiedWildcardKind::Expr(_) => {
                        bail!("expression qualified wildcards are unsupported")
                    }
                }
            }
            SelectItem::UnnamedExpr(expr) => {
                projection.push(ProjectionItem::Expr {
                    expr: expr_from_sql(&expr)?,
                    alias: None,
                });
            }
            SelectItem::ExprWithAlias { expr, alias } => {
                if !allow_alias {
                    bail!("RETURNING aliases are unsupported");
                }
                projection.push(ProjectionItem::Expr {
                    expr: expr_from_sql(&expr)?,
                    alias: Some(alias.value),
                });
            }
        }
    }
    Ok(projection)
}

fn ensure_plain_wildcard(options: &WildcardAdditionalOptions) -> Result<()> {
    if options.opt_ilike.is_some()
        || options.opt_exclude.is_some()
        || options.opt_except.is_some()
        || options.opt_replace.is_some()
        || options.opt_rename.is_some()
    {
        bail!("wildcard options are unsupported");
    }
    Ok(())
}

fn column_ref_from_idents(idents: &[sqlparser::ast::Ident]) -> Result<ColumnRef> {
    match idents {
        [] => bail!("empty compound identifier"),
        [ident] => Ok(ColumnRef::unqualified(ident.value.clone())),
        _ => {
            let name = idents
                .last()
                .expect("identifier list is non-empty")
                .value
                .clone();
            let qualifier = idents[..idents.len() - 1]
                .iter()
                .map(|ident| ident.value.as_str())
                .collect::<Vec<_>>()
                .join(".");
            Ok(ColumnRef {
                qualifier: Some(qualifier),
                name,
            })
        }
    }
}

fn expr_from_sql(expr: &Expr) -> Result<SimpleExpr> {
    match expr {
        Expr::Identifier(ident) => Ok(SimpleExpr::Column(ColumnRef::unqualified(
            ident.value.clone(),
        ))),
        Expr::CompoundIdentifier(idents) => Ok(SimpleExpr::Column(column_ref_from_idents(idents)?)),
        Expr::Value(value_with_span) => match &value_with_span.value {
            Value::Number(value, _) => {
                if value.contains('.') || value.contains('e') || value.contains('E') {
                    let parsed: f64 = value.parse()?;
                    Ok(SimpleExpr::Real(parsed))
                } else {
                    let parsed: i64 = value.parse()?;
                    Ok(SimpleExpr::Number(parsed))
                }
            }
            Value::SingleQuotedString(s) | Value::DoubleQuotedString(s) => {
                Ok(SimpleExpr::String(s.clone()))
            }
            Value::Boolean(b) => Ok(SimpleExpr::Bool(*b)),
            Value::Null => Ok(SimpleExpr::Null),
            other => bail!("unsupported literal value: {other:?}"),
        },
        Expr::UnaryOp { op, expr } => match op {
            sqlparser::ast::UnaryOperator::Not => {
                Ok(SimpleExpr::Not(Box::new(expr_from_sql(expr)?)))
            }
            sqlparser::ast::UnaryOperator::Minus => match expr_from_sql(expr)? {
                SimpleExpr::Number(n) => Ok(SimpleExpr::Number(-n)),
                SimpleExpr::Real(r) => Ok(SimpleExpr::Real(-r)),
                other => bail!("unsupported unary minus on expression: {:?}", other),
            },
            sqlparser::ast::UnaryOperator::Plus => expr_from_sql(expr),
            _ => bail!("unsupported unary operator"),
        },
        Expr::BinaryOp { left, op, right } => {
            let left_expr = expr_from_sql(left)?;
            let right_expr = expr_from_sql(right)?;
            let bin_op = match op {
                BinaryOperator::Plus => BinaryOp::Add,
                BinaryOperator::Minus => BinaryOp::Sub,
                BinaryOperator::Multiply => BinaryOp::Mul,
                BinaryOperator::Divide => BinaryOp::Div,
                BinaryOperator::Modulo => BinaryOp::Mod,
                BinaryOperator::Eq => BinaryOp::Eq,
                BinaryOperator::NotEq => BinaryOp::NotEq,
                BinaryOperator::Lt => BinaryOp::Lt,
                BinaryOperator::LtEq => BinaryOp::Lte,
                BinaryOperator::Gt => BinaryOp::Gt,
                BinaryOperator::GtEq => BinaryOp::Gte,
                BinaryOperator::And => BinaryOp::And,
                BinaryOperator::Or => BinaryOp::Or,
                _ => bail!("unsupported binary operator: {:?}", op),
            };
            Ok(SimpleExpr::Binary {
                op: bin_op,
                left: Box::new(left_expr),
                right: Box::new(right_expr),
            })
        }
        Expr::IsNull(expr) => Ok(SimpleExpr::IsNull(Box::new(expr_from_sql(expr)?))),
        Expr::IsNotNull(expr) => Ok(SimpleExpr::IsNotNull(Box::new(expr_from_sql(expr)?))),
        Expr::Nested(expr) => expr_from_sql(expr),
        other => bail!("unsupported expression: {:?}", other),
    }
}
