//! Runs SQL written by the user.

use std::{pin::pin, time::Instant};

use futures_util::TryStreamExt;
use serde::Serialize;
use specta::Type;
use tokio_postgres::{
    Client, SimpleQueryMessage, Statement,
    error::{ErrorPosition, SqlState},
};

use crate::CoreError;

// Beyond this size the window would freeze while receiving the rows.
const MAX_BYTES: usize = 32 * 1024 * 1024;

/// Outcome of one statement.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct QueryResult {
    /// Empty when the statement returns no rows, such as an `UPDATE`.
    pub columns: Vec<ResultColumn>,
    /// Values as PostgreSQL prints them; `None` is `NULL`.
    pub rows: Vec<Vec<Option<String>>>,
    /// True when there were more rows than returned.
    pub truncated: bool,
    /// Rows returned or changed, as reported by the server.
    pub row_count: u32,
    pub elapsed_ms: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct ResultColumn {
    pub name: String,
    /// Short name of the type, for example `int4` or `text[]`.
    pub data_type: String,
}

/// What the server says about a statement it refused.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct SqlError {
    pub sql_state: String,
    pub message: String,
    pub detail: Option<String>,
    pub hint: Option<String>,
    /// Character of the statement the error points to, starting at 1.
    pub position: Option<u32>,
}

/// Runs a single statement and returns at most `max_rows` rows.
///
/// # Errors
/// - [`CoreError::ConnectionClosed`] when the connection was lost before running anything;
/// - [`CoreError::QueryInterrupted`] when it was lost meanwhile: the statement may have run;
/// - [`CoreError::QueryCancelled`] or [`CoreError::Query`] when the server gave up or refused.
pub async fn run(client: &Client, sql: &str, max_rows: u32) -> Result<QueryResult, CoreError> {
    if is_client_copy(sql) {
        return Err(CoreError::UnsupportedCopy);
    }
    let start = Instant::now();
    // Preparing gives the column types, which the text protocol used below does not, and
    // makes sure there is a single statement.
    let statement = client.prepare(sql).await.map_err(|e| query_error(e, 0))?;
    let columns = result_columns(&statement);

    let (text, offset) = if !columns.is_empty() && is_plain_select(sql) {
        with_cursor(sql, max_rows)
    } else {
        (sql.to_owned(), 0)
    };
    let mut result =
        read(client, &text, max_rows)
            .await
            .map_err(|e| match query_error(e, offset) {
                CoreError::ConnectionClosed => CoreError::QueryInterrupted,
                other => other,
            })?;
    result.columns = columns;
    result.elapsed_ms = u32::try_from(start.elapsed().as_millis()).unwrap_or(u32::MAX);
    Ok(result)
}

fn result_columns(statement: &Statement) -> Vec<ResultColumn> {
    statement
        .columns()
        .iter()
        .map(|column| {
            let name = column.type_().name();
            ResultColumn {
                name: column.name().to_owned(),
                data_type: name
                    .strip_prefix('_')
                    .map_or_else(|| name.to_owned(), |item| format!("{item}[]")),
            }
        })
        .collect()
}

/// Wraps a query so that the server stops once enough rows are read, rather than sending
/// them all. Sent as one message, the three commands share a transaction: the one the user
/// opened, or else an implicit one.
///
/// Returns the text and the number of characters added before the query.
fn with_cursor(sql: &str, max_rows: u32) -> (String, u32) {
    const DECLARE: &str = "DECLARE pgv_cursor NO SCROLL CURSOR FOR ";
    // One more row tells whether the result is truncated. The line break ends a comment.
    let rows = u64::from(max_rows) + 1;
    let text = format!("{DECLARE}{sql}\n; FETCH {rows} FROM pgv_cursor; CLOSE pgv_cursor");
    (text, u32::try_from(DECLARE.len()).unwrap_or(0))
}

async fn read(
    client: &Client,
    sql: &str,
    max_rows: u32,
) -> Result<QueryResult, tokio_postgres::Error> {
    let mut result = QueryResult {
        columns: Vec::new(),
        rows: Vec::new(),
        truncated: false,
        row_count: 0,
        elapsed_ms: 0,
    };
    let mut bytes = 0;
    let mut stream = pin!(client.simple_query_raw(sql).await?);
    while let Some(message) = stream.try_next().await? {
        match message {
            SimpleQueryMessage::Row(row) => {
                if result.rows.len() >= max_rows as usize || bytes > MAX_BYTES {
                    result.truncated = true;
                    continue;
                }
                let values: Vec<_> = (0..row.len())
                    .map(|i| row.get(i).map(str::to_owned))
                    .collect();
                bytes += values.iter().flatten().map(String::len).sum::<usize>();
                result.rows.push(values);
            }
            SimpleQueryMessage::CommandComplete(count) => {
                // DECLARE and CLOSE report zero.
                let count = u32::try_from(count).unwrap_or(u32::MAX);
                result.row_count = result.row_count.max(count);
            }
            _ => {}
        }
    }
    Ok(result)
}

fn words(sql: &str) -> impl Iterator<Item = String> {
    sql.split(|c: char| !c.is_alphanumeric() && c != '_')
        .filter(|word| !word.is_empty())
        .map(str::to_lowercase)
}

/// Whether the statement can be read through a cursor. May wrongly say no, for instance
/// because of the word "delete" in a string: the rows are then all sent by the server.
fn is_plain_select(sql: &str) -> bool {
    let is_select = words(sql)
        .next()
        .is_some_and(|word| ["select", "with", "values", "table"].contains(&word.as_str()));
    // Cursors refuse data-modifying CTEs.
    is_select
        && !words(sql)
            .any(|word| ["insert", "update", "delete", "merge", "into"].contains(&word.as_str()))
}

/// `COPY` from or to the client needs a data exchange that is not implemented here.
fn is_client_copy(sql: &str) -> bool {
    words(sql).next().is_some_and(|word| word == "copy")
        && words(sql).any(|word| word == "stdin" || word == "stdout")
}

pub(crate) fn query_error(error: tokio_postgres::Error, offset: u32) -> CoreError {
    let Some(db) = error.as_db_error() else {
        return error.into();
    };
    if [SqlState::ADMIN_SHUTDOWN, SqlState::CRASH_SHUTDOWN].contains(db.code()) {
        return CoreError::ConnectionClosed;
    }
    if *db.code() == SqlState::QUERY_CANCELED {
        return CoreError::QueryCancelled(db.message().to_owned());
    }
    let position = match db.position() {
        Some(ErrorPosition::Original(position)) => position.checked_sub(offset),
        _ => None,
    };
    CoreError::Query(Box::new(SqlError {
        sql_state: db.code().code().to_owned(),
        message: db.message().to_owned(),
        detail: db.detail().map(str::to_owned),
        hint: db.hint().map(str::to_owned),
        position: position.filter(|position| *position > 0),
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn is_plain_select_accepts_only_queries_without_changes() {
        for sql in [
            "select 1",
            "(SELECT updated_at FROM t)",
            "WITH a AS (SELECT 1) TABLE a",
        ] {
            assert!(is_plain_select(sql), "{sql}");
        }
        for sql in [
            "SHOW ALL",
            "WITH d AS (DELETE FROM t RETURNING *) SELECT * FROM d",
            "SELECT * INTO copy FROM t",
            "",
        ] {
            assert!(!is_plain_select(sql), "{sql}");
        }
    }

    #[test]
    fn is_client_copy_ignores_server_side_files() {
        assert!(is_client_copy("COPY t FROM stdin"));
        assert!(!is_client_copy("COPY t FROM '/tmp/t.csv'"));
        assert!(!is_client_copy("SELECT stdin FROM copy"));
    }
}
