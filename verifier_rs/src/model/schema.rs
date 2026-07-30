use std::collections::{BTreeMap, HashMap};
use std::fs;
use std::path::Path;

use anyhow::{Context, Result, anyhow};
use serde::Deserialize;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Deserialize)]
pub enum DataType {
    Int,
    String,
    Float,
    Bool,
}

#[derive(Clone, Debug, Deserialize)]
pub struct ColumnSchema {
    pub name: String,
    #[serde(rename = "type")]
    pub dtype: DataType,
}

#[derive(Clone, Debug)]
pub struct TableSchema {
    table_name: String,
    columns: Vec<ColumnSchema>,
    index: HashMap<String, usize>,
    row_id_columns: Vec<String>,
    row_id_indices: Vec<usize>,
}

#[derive(Clone, Debug)]
pub struct DatabaseSchema {
    tables: BTreeMap<String, TableSchema>,
}

impl TableSchema {
    pub fn new(
        table_name: impl Into<String>,
        columns: Vec<ColumnSchema>,
        row_id_columns: Vec<String>,
    ) -> Result<Self> {
        let table_name = table_name.into();
        if row_id_columns.is_empty() {
            return Err(anyhow!("schema must define at least one row-id column"));
        }
        let index: HashMap<String, usize> = columns
            .iter()
            .enumerate()
            .map(|(idx, col)| (col.name.clone(), idx))
            .collect();

        let mut row_id_indices = Vec::with_capacity(row_id_columns.len());
        for row_id_column in &row_id_columns {
            let row_id_index = index
                .get(row_id_column)
                .copied()
                .ok_or_else(|| anyhow!("row-id column {row_id_column} is not in schema"))?;
            if row_id_indices.contains(&row_id_index) {
                return Err(anyhow!("duplicate row-id column {row_id_column}"));
            }
            row_id_indices.push(row_id_index);
        }

        Ok(Self {
            table_name,
            columns,
            index,
            row_id_columns,
            row_id_indices,
        })
    }

    pub fn table_name(&self) -> &str {
        &self.table_name
    }

    pub fn column_index(&self, name: &str) -> Option<usize> {
        self.index.get(name).copied()
    }

    pub fn columns(&self) -> &[ColumnSchema] {
        &self.columns
    }

    pub fn len(&self) -> usize {
        self.columns.len()
    }

    pub fn row_id_columns(&self) -> &[String] {
        &self.row_id_columns
    }

    pub fn row_id_indices(&self) -> &[usize] {
        &self.row_id_indices
    }

    pub fn is_row_id_column(&self, name: &str) -> bool {
        self.row_id_columns.iter().any(|column| column == name)
    }

    pub fn is_row_id_index(&self, idx: usize) -> bool {
        self.row_id_indices.contains(&idx)
    }

    pub fn has_write_id_columns(&self) -> bool {
        self.index.contains_key("write_id_curr") && self.index.contains_key("write_id_last")
    }
}

impl DatabaseSchema {
    pub fn new(tables: BTreeMap<String, TableSchema>) -> Result<Self> {
        if tables.is_empty() {
            return Err(anyhow!("schema json must define at least one table"));
        }
        Ok(Self { tables })
    }

    pub fn table(&self, table_name: &str) -> Option<&TableSchema> {
        self.tables.get(table_name)
    }

    pub fn table_names(&self) -> impl Iterator<Item = &String> {
        self.tables.keys()
    }

    pub fn tables(&self) -> &BTreeMap<String, TableSchema> {
        &self.tables
    }

    pub fn len(&self) -> usize {
        self.tables.len()
    }

    pub fn is_single_table(&self) -> bool {
        self.tables.len() == 1
    }

    pub fn single_table(&self) -> Option<&TableSchema> {
        if self.tables.len() == 1 {
            self.tables.values().next()
        } else {
            None
        }
    }
}

#[derive(Deserialize)]
struct RawTableSchema {
    columns: Vec<ColumnSchema>,
    #[serde(default)]
    row_id_column: Option<String>,
    #[serde(default)]
    row_id_columns: Option<Vec<String>>,
}

fn row_id_columns_from_raw(raw_schema: RawTableSchema) -> Result<(Vec<ColumnSchema>, Vec<String>)> {
    let row_id_columns = match (raw_schema.row_id_columns, raw_schema.row_id_column) {
        (Some(columns), None) => columns,
        (None, Some(column)) => vec![column],
        (Some(columns), Some(column)) => {
            if columns == [column.clone()] {
                columns
            } else {
                return Err(anyhow!(
                    "schema json cannot define conflicting row_id_column and row_id_columns"
                ));
            }
        }
        (None, None) => return Err(anyhow!("schema json must define row_id_columns")),
    };
    Ok((raw_schema.columns, row_id_columns))
}

pub fn read_database_schema<P: AsRef<Path>>(path: P) -> Result<DatabaseSchema> {
    let path_ref = path.as_ref();
    let content = fs::read_to_string(path_ref)
        .with_context(|| format!("failed to read schema file {}", path_ref.display()))?;
    let raw: HashMap<String, RawTableSchema> = serde_json::from_str(&content)
        .with_context(|| format!("failed to parse schema json from {}", path_ref.display()))?;
    let mut tables = BTreeMap::new();
    for (table_name, raw_schema) in raw {
        let (columns, row_id_columns) = row_id_columns_from_raw(raw_schema)?;
        let schema = TableSchema::new(table_name.clone(), columns, row_id_columns)?;
        tables.insert(table_name, schema);
    }
    DatabaseSchema::new(tables)
}

pub fn read_schema<P: AsRef<Path>>(path: P) -> Result<TableSchema> {
    let database = read_database_schema(path)?;
    if database.len() != 1 {
        return Err(anyhow!("schema json must contain exactly one table"));
    }
    database
        .tables
        .into_values()
        .next()
        .ok_or_else(|| anyhow!("schema json must contain one table entry"))
}
