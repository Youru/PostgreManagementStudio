//! Reads a table page by page and saves the changes made to its rows.
//!
//! Names and types put into the SQL come from the catalog, never from the caller; values
//! always travel as text parameters, cast to the type of their column.

use std::fmt::Write as _;

use serde::{Deserialize, Serialize};
use specta::Type;
use tokio_postgres::{Client, Row, types::ToSql};

use crate::{CoreError, query::query_error};

/// Rows read at most at once.
pub const MAX_PAGE: u32 = 1000;

#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct TableRef {
    pub schema: String,
    pub relation: String,
}

/// A page of rows, filtered and sorted.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct TableQuery {
    pub table: TableRef,
    /// All must hold.
    pub filters: Vec<Filter>,
    /// By the primary key when empty, so that pages do not overlap.
    pub sort: Vec<Sort>,
    pub offset: u32,
    pub limit: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct Filter {
    pub column: String,
    pub operator: FilterOperator,
    /// Ignored by the operators about `NULL`.
    pub value: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize, Type)]
#[serde(rename_all = "kebab-case")]
pub enum FilterOperator {
    Equals,
    NotEquals,
    Less,
    LessOrEqual,
    Greater,
    GreaterOrEqual,
    /// Case-insensitive, on the text of the value.
    Contains,
    StartsWith,
    IsNull,
    IsNotNull,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct Sort {
    pub column: String,
    pub descending: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct TablePage {
    pub columns: Vec<TableColumn>,
    /// Values as PostgreSQL prints them, in the order of `columns`; `None` is `NULL`.
    pub rows: Vec<Vec<Option<String>>>,
    /// Whether rows follow this page.
    pub has_more: bool,
    /// Rows can be changed: a table with a primary key.
    pub editable: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Type)]
#[serde(rename_all = "camelCase")]
#[allow(
    clippy::struct_excessive_bools,
    reason = "independent facts sent to the UI"
)]
pub struct TableColumn {
    pub name: String,
    /// As written in SQL, for example `character varying(20)`.
    pub data_type: String,
    pub nullable: bool,
    pub primary_key: bool,
    /// Filled by the server when left out of an insert.
    pub has_default: bool,
    /// Computed by the server: never written.
    pub generated: bool,
}

/// Changes to save together.
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct TableChanges {
    pub updates: Vec<RowUpdate>,
    /// Columns left out get their default.
    pub inserts: Vec<Vec<CellValue>>,
    /// Primary keys of the rows to delete.
    pub deletes: Vec<Vec<CellValue>>,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct RowUpdate {
    /// Every column of the primary key, with its value when the row was read.
    pub key: Vec<CellValue>,
    pub values: Vec<CellValue>,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct CellValue {
    pub column: String,
    /// `None` is `NULL`.
    pub value: Option<String>,
}

/// What a table is made of, read from the catalog.
struct Table {
    /// Schema and name, quoted.
    name: String,
    columns: Vec<TableColumn>,
    editable: bool,
}

impl Table {
    fn column(&self, name: &str) -> Result<&TableColumn, CoreError> {
        self.columns
            .iter()
            .find(|column| column.name == name)
            .ok_or_else(|| CoreError::UnknownColumn(name.to_owned()))
    }

    fn key(&self) -> impl Iterator<Item = &TableColumn> {
        self.columns.iter().filter(|column| column.primary_key)
    }
}

/// Quotes a name so that PostgreSQL takes it as written.
fn quote(name: &str) -> String {
    format!("\"{}\"", name.replace('"', "\"\""))
}

/// SQL and its text parameters, built together so that the numbers match.
#[derive(Default)]
struct Statement {
    sql: String,
    params: Vec<String>,
}

impl Statement {
    /// A parameter cast to the type of the column.
    fn value(&mut self, column: &TableColumn, value: Option<&str>) -> String {
        match value {
            None => "NULL".to_owned(),
            Some(value) => format!("{}::{}", self.text(value), column.data_type),
        }
    }

    fn text(&mut self, value: &str) -> String {
        self.params.push(value.to_owned());
        format!("${}::text", self.params.len())
    }

    async fn query(&self, client: &Client) -> Result<Vec<Row>, CoreError> {
        let params: Vec<_> = self
            .params
            .iter()
            .map(|p| p as &(dyn ToSql + Sync))
            .collect();
        client
            .query(&self.sql, &params)
            .await
            .map_err(|e| query_error(e, 0))
    }

    async fn execute(&self, client: &Client) -> Result<u64, CoreError> {
        let params: Vec<_> = self
            .params
            .iter()
            .map(|p| p as &(dyn ToSql + Sync))
            .collect();
        client
            .execute(&self.sql, &params)
            .await
            .map_err(|e| query_error(e, 0))
    }
}

async fn describe(client: &Client, table: &TableRef) -> Result<Table, CoreError> {
    let sql = "SELECT c.relkind::text, a.attname::text,
                      pg_catalog.format_type(a.atttypid, a.atttypmod),
                      NOT a.attnotnull,
                      COALESCE(a.attnum = ANY (pk.indkey::int2[]), false),
                      (a.atthasdef AND a.attgenerated = '') OR a.attidentity <> '',
                      a.attgenerated <> '' OR a.attidentity = 'a'
               FROM pg_catalog.pg_class c
               JOIN pg_catalog.pg_namespace n ON n.oid = c.relnamespace
               JOIN pg_catalog.pg_attribute a
                   ON a.attrelid = c.oid AND a.attnum > 0 AND NOT a.attisdropped
               LEFT JOIN pg_catalog.pg_index pk ON pk.indrelid = c.oid AND pk.indisprimary
               WHERE n.nspname = $1 AND c.relname = $2
                 AND c.relkind IN ('r', 'p', 'f', 'v', 'm')
               ORDER BY a.attnum";
    let rows = client.query(sql, &[&table.schema, &table.relation]).await?;
    let Some(first) = rows.first() else {
        return Err(CoreError::TableNotFound(format!(
            "{}.{}",
            table.schema, table.relation
        )));
    };
    let kind: String = first.try_get(0)?;
    let columns = rows
        .iter()
        .map(|row| {
            Ok(TableColumn {
                name: row.try_get(1)?,
                data_type: row.try_get(2)?,
                nullable: row.try_get(3)?,
                primary_key: row.try_get(4)?,
                has_default: row.try_get(5)?,
                generated: row.try_get(6)?,
            })
        })
        .collect::<Result<Vec<_>, CoreError>>()?;
    let editable =
        ["r", "p", "f"].contains(&kind.as_str()) && columns.iter().any(|c| c.primary_key);
    Ok(Table {
        name: format!("{}.{}", quote(&table.schema), quote(&table.relation)),
        columns,
        editable,
    })
}

/// Reads a page of a table, view or materialized view.
///
/// # Errors
/// - [`CoreError::TableNotFound`] or [`CoreError::UnknownColumn`] when it changed since read;
/// - [`CoreError::Query`] when the server refused, for instance a value of the wrong type.
pub async fn read_page(client: &Client, query: &TableQuery) -> Result<TablePage, CoreError> {
    let table = describe(client, &query.table).await?;
    let mut statement = Statement::default();
    let list = table
        .columns
        .iter()
        .map(|column| format!("t.{}::text", quote(&column.name)))
        .collect::<Vec<_>>()
        .join(", ");
    // Qualified names: unqualified, ORDER BY would take the text columns of the result.
    statement.sql = format!("SELECT {list} FROM {} AS t", table.name);

    let mut conditions = Vec::new();
    for filter in &query.filters {
        let column = table.column(&filter.column)?;
        conditions.push(condition(&mut statement, column, filter));
    }
    if !conditions.is_empty() {
        write!(statement.sql, " WHERE {}", conditions.join(" AND ")).ok();
    }

    let mut order = Vec::new();
    for sort in &query.sort {
        let column = format!("t.{}", quote(&table.column(&sort.column)?.name));
        order.push(if sort.descending {
            format!("{column} DESC")
        } else {
            column
        });
    }
    // Ties keep the same order from one page to the next.
    order.extend(
        table
            .key()
            .map(|column| format!("t.{}", quote(&column.name))),
    );
    if !order.is_empty() {
        write!(statement.sql, " ORDER BY {}", order.join(", ")).ok();
    }
    let limit = query.limit.clamp(1, MAX_PAGE);
    write!(
        statement.sql,
        " LIMIT {} OFFSET {}",
        limit + 1,
        query.offset
    )
    .ok();

    let rows = statement.query(client).await?;
    let has_more = rows.len() > limit as usize;
    let rows = rows
        .iter()
        .take(limit as usize)
        .map(|row| (0..row.len()).map(|i| row.try_get(i)).collect())
        .collect::<Result<_, _>>()?;
    Ok(TablePage {
        columns: table.columns,
        rows,
        has_more,
        editable: table.editable,
    })
}

fn condition(statement: &mut Statement, column: &TableColumn, filter: &Filter) -> String {
    let name = format!("t.{}", quote(&column.name));
    let comparison = |op: &str, statement: &mut Statement| {
        format!(
            "{name} {op} {}",
            statement.value(column, Some(&filter.value))
        )
    };
    match filter.operator {
        FilterOperator::Equals => comparison("=", statement),
        FilterOperator::NotEquals => comparison("IS DISTINCT FROM", statement),
        FilterOperator::Less => comparison("<", statement),
        FilterOperator::LessOrEqual => comparison("<=", statement),
        FilterOperator::Greater => comparison(">", statement),
        FilterOperator::GreaterOrEqual => comparison(">=", statement),
        FilterOperator::Contains => format!(
            "strpos(lower({name}::text), lower({})) > 0",
            statement.text(&filter.value)
        ),
        FilterOperator::StartsWith => {
            format!(
                "starts_with({name}::text, {})",
                statement.text(&filter.value)
            )
        }
        FilterOperator::IsNull => format!("{name} IS NULL"),
        FilterOperator::IsNotNull => format!("{name} IS NOT NULL"),
    }
}

/// Saves all the changes in one transaction: none is kept when one fails.
/// Deletes go first, then updates, then inserts.
///
/// Returns the number of rows changed.
///
/// # Errors
/// - [`CoreError::ReadOnlyTable`] for a view or a table without primary key;
/// - [`CoreError::RowChanged`] when a row to update or delete is no longer there;
/// - [`CoreError::Query`] when the server refused a change.
pub async fn save(
    client: &Client,
    target: &TableRef,
    changes: &TableChanges,
) -> Result<u64, CoreError> {
    let table = describe(client, target).await?;
    if !table.editable {
        return Err(CoreError::ReadOnlyTable);
    }
    let mut statements = Vec::new();
    for key in &changes.deletes {
        let mut statement = Statement::default();
        let condition = key_condition(&mut statement, &table, key)?;
        statement.sql = format!("DELETE FROM {} WHERE {condition}", table.name);
        statements.push((statement, true));
    }
    for update in &changes.updates {
        if update.values.is_empty() {
            continue;
        }
        let mut statement = Statement::default();
        let mut assignments = Vec::new();
        for cell in &update.values {
            let column = writable(&table, &cell.column)?;
            let value = statement.value(column, cell.value.as_deref());
            assignments.push(format!("{} = {value}", quote(&column.name)));
        }
        let condition = key_condition(&mut statement, &table, &update.key)?;
        statement.sql = format!(
            "UPDATE {} SET {} WHERE {condition}",
            table.name,
            assignments.join(", ")
        );
        statements.push((statement, true));
    }
    for cells in &changes.inserts {
        let mut statement = Statement::default();
        let mut names = Vec::new();
        let mut values = Vec::new();
        for cell in cells {
            let column = writable(&table, &cell.column)?;
            names.push(quote(&column.name));
            values.push(statement.value(column, cell.value.as_deref()));
        }
        statement.sql = if names.is_empty() {
            format!("INSERT INTO {} DEFAULT VALUES", table.name)
        } else {
            format!(
                "INSERT INTO {} ({}) VALUES ({})",
                table.name,
                names.join(", "),
                values.join(", ")
            )
        };
        statements.push((statement, false));
    }

    client.batch_execute("BEGIN").await?;
    let result = apply(client, &statements).await;
    match result {
        Ok(count) => {
            client
                .batch_execute("COMMIT")
                .await
                .map_err(|e| query_error(e, 0))?;
            Ok(count)
        }
        Err(error) => {
            // Lost with the connection anyway when this fails.
            let _ = client.batch_execute("ROLLBACK").await;
            Err(error)
        }
    }
}

async fn apply(client: &Client, statements: &[(Statement, bool)]) -> Result<u64, CoreError> {
    let mut count = 0;
    for (statement, one_row) in statements {
        let changed = statement.execute(client).await?;
        if *one_row && changed != 1 {
            return Err(CoreError::RowChanged);
        }
        count += changed;
    }
    Ok(count)
}

fn writable<'a>(table: &'a Table, name: &str) -> Result<&'a TableColumn, CoreError> {
    let column = table.column(name)?;
    if column.generated {
        return Err(CoreError::UnknownColumn(name.to_owned()));
    }
    Ok(column)
}

/// Matches one row by its whole primary key.
fn key_condition(
    statement: &mut Statement,
    table: &Table,
    key: &[CellValue],
) -> Result<String, CoreError> {
    let mut conditions = Vec::new();
    for column in table.key() {
        let cell = key
            .iter()
            .find(|cell| cell.column == column.name)
            .ok_or(CoreError::RowChanged)?;
        let value = statement.value(column, cell.value.as_deref());
        conditions.push(format!("{} = {value}", quote(&column.name)));
    }
    Ok(conditions.join(" AND "))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quote_doubles_quotes() {
        assert_eq!(quote(r#"a "b""#), r#""a ""b""""#);
    }

    #[test]
    fn statement_numbers_parameters_and_casts_them() {
        let column = TableColumn {
            name: "n".into(),
            data_type: "integer".into(),
            nullable: true,
            primary_key: false,
            has_default: false,
            generated: false,
        };
        let mut statement = Statement::default();

        assert_eq!(statement.value(&column, Some("1")), "$1::text::integer");
        assert_eq!(statement.value(&column, None), "NULL");
        assert_eq!(statement.text("x"), "$2::text");
        assert_eq!(statement.params, ["1", "x"]);
    }
}
