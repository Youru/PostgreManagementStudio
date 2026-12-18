//! Loads rows from a file into a table, or runs a SQL script.

use std::{
    collections::HashMap,
    fs,
    path::{Path, PathBuf},
    pin::pin,
    time::Instant,
};

use bytes::Bytes;
use futures_util::SinkExt as _;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use specta::Type;
use tokio::sync::mpsc;
use tokio_postgres::Client;

use crate::{CoreError, export::Progress, query::query_error};

const PREVIEW_ROWS: usize = 20;
const CHUNK_BYTES: usize = 256 * 1024;

/// How the rows of a file are written.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Type)]
#[serde(
    tag = "format",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum RowFormat {
    /// The first line names the columns; an empty field is `NULL`.
    Csv { separator: char },
    /// An array of objects, whose keys name the columns.
    Json,
}

/// The columns found in a file, and its first rows.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct ImportPreview {
    pub columns: Vec<String>,
    pub rows: Vec<Vec<Option<String>>>,
}

/// A column of the file and the column of the table it fills.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct ColumnMapping {
    pub source: String,
    pub target: String,
}

/// What a finished import reports.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct ImportSummary {
    /// Rows inserted; unknown for a script.
    pub rows: Option<u32>,
    pub elapsed_ms: u32,
}

type Row = Vec<Option<String>>;
/// Receives the column names and a row; returns false to stop reading.
type OnRow<'a> = dyn FnMut(&[String], Row) -> Result<bool, CoreError> + 'a;

/// Reads the columns and the first rows of a file. Blocks.
///
/// # Errors
/// Fails when the file cannot be read or is not valid.
pub fn preview(path: &Path, format: &RowFormat) -> Result<ImportPreview, CoreError> {
    let mut rows = Vec::new();
    let columns = read_rows(path, format, &mut |_, row| {
        rows.push(row);
        Ok(rows.len() < PREVIEW_ROWS)
    })?;
    Ok(ImportPreview { columns, rows })
}

/// Reads every row, giving each to `row` with the column names until it returns false.
/// Returns the column names.
fn read_rows(
    path: &Path,
    format: &RowFormat,
    row: &mut OnRow<'_>,
) -> Result<Vec<String>, CoreError> {
    match format {
        RowFormat::Csv { separator } => {
            let separator = u8::try_from(*separator)
                .map_err(|_| CoreError::ImportFile("the separator must be ASCII".to_owned()))?;
            let mut reader = csv::ReaderBuilder::new()
                .delimiter(separator)
                .flexible(true)
                .from_path(path)
                .map_err(|e| csv_error(&e))?;
            let columns: Vec<String> = reader
                .headers()
                .map_err(|e| csv_error(&e))?
                .iter()
                .map(str::to_owned)
                .collect();
            for record in reader.records() {
                let record = record.map_err(|e| csv_error(&e))?;
                let values = (0..columns.len())
                    .map(|i| record.get(i).filter(|v| !v.is_empty()).map(str::to_owned))
                    .collect();
                if !row(&columns, values)? {
                    break;
                }
            }
            Ok(columns)
        }
        RowFormat::Json => {
            let text = fs::read(path).map_err(|e| CoreError::ImportFile(e.to_string()))?;
            let objects: Vec<Map<String, Value>> = serde_json::from_slice(&text)
                .map_err(|e| CoreError::ImportFile(format!("not an array of objects: {e}")))?;
            let mut columns: Vec<String> = Vec::new();
            for object in &objects {
                for key in object.keys() {
                    if !columns.contains(key) {
                        columns.push(key.clone());
                    }
                }
            }
            for object in objects {
                let values = columns
                    .iter()
                    .map(|c| object.get(c).and_then(json_text))
                    .collect();
                if !row(&columns, values)? {
                    break;
                }
            }
            Ok(columns)
        }
    }
}

fn csv_error(error: &csv::Error) -> CoreError {
    let line = error.position().map(|p| format!(" (line {})", p.line()));
    CoreError::ImportFile(format!("{error}{}", line.unwrap_or_default()))
}

fn json_text(value: &Value) -> Option<String> {
    match value {
        Value::Null => None,
        Value::String(text) => Some(text.clone()),
        other => Some(other.to_string()),
    }
}

/// Inserts every row of a file into a table, in one transaction: on failure, nothing is
/// inserted. Columns of the table left out get their default value.
///
/// # Errors
/// - [`CoreError::ImportFile`] when the file cannot be read or is not valid;
/// - [`CoreError::Query`] when the server refuses a value, with the row in the detail;
/// - [`CoreError::QueryCancelled`] or [`CoreError::QueryInterrupted`].
pub async fn import_rows(
    client: &Client,
    path: &Path,
    format: &RowFormat,
    table: (&str, &str),
    columns: &[ColumnMapping],
    progress: &Progress,
) -> Result<ImportSummary, CoreError> {
    let start = Instant::now();
    if columns.is_empty() {
        return Err(CoreError::ImportFile("no column to fill".to_owned()));
    }
    client.batch_execute("BEGIN").await.map_err(copy_error)?;
    let result = copy(client, path, format, table, columns, progress).await;
    let result = match result {
        Ok(()) => client.batch_execute("COMMIT").await.map_err(copy_error),
        Err(e) => Err(e),
    };
    if let Err(e) = result {
        let _ = client.batch_execute("ROLLBACK").await;
        return Err(e);
    }
    Ok(ImportSummary {
        rows: Some(progress.rows()),
        elapsed_ms: elapsed(start),
    })
}

async fn copy(
    client: &Client,
    path: &Path,
    format: &RowFormat,
    (schema, table): (&str, &str),
    columns: &[ColumnMapping],
    progress: &Progress,
) -> Result<(), CoreError> {
    let targets: Vec<_> = columns.iter().map(|c| quote(&c.target)).collect();
    let sql = format!(
        "COPY {}.{} ({}) FROM STDIN (FORMAT csv)",
        quote(schema),
        quote(table),
        targets.join(", ")
    );
    let sink = client.copy_in::<_, Bytes>(&sql).await.map_err(copy_error)?;
    let mut sink = pin!(sink);

    // The file is read on a thread of its own; the channel keeps a few chunks in advance.
    let (sender, mut receiver) = mpsc::channel::<Result<(Bytes, u32), CoreError>>(4);
    let path = PathBuf::from(path);
    let format = format.clone();
    let sources: Vec<String> = columns.iter().map(|c| c.source.clone()).collect();
    let reader = tokio::task::spawn_blocking(move || {
        let result = encode(&path, &format, &sources, &sender);
        if let Err(e) = result {
            let _ = sender.blocking_send(Err(e));
        }
    });

    while let Some(chunk) = receiver.recv().await {
        if progress.is_cancelled() {
            // Dropping the sink unfinished makes the server abort the COPY.
            return Err(CoreError::QueryCancelled("import cancelled".to_owned()));
        }
        let (bytes, rows) = chunk?;
        sink.send(bytes).await.map_err(copy_error)?;
        progress.add_rows(rows);
    }
    reader
        .await
        .map_err(|e| CoreError::ImportFile(e.to_string()))?;
    sink.as_mut().finish().await.map_err(copy_error)?;
    Ok(())
}

/// Turns the rows of the file into the CSV that COPY reads, in chunks.
fn encode(
    path: &Path,
    format: &RowFormat,
    sources: &[String],
    sender: &mpsc::Sender<Result<(Bytes, u32), CoreError>>,
) -> Result<(), CoreError> {
    let mut indexes: Option<Vec<usize>> = None;
    let mut chunk = String::new();
    let mut rows = 0;
    // False once the receiver is gone: the import failed or was cancelled.
    let send = |chunk: &mut String, rows: &mut u32| {
        let bytes = Bytes::from(std::mem::take(chunk));
        sender
            .blocking_send(Ok((bytes, std::mem::take(rows))))
            .is_ok()
    };
    read_rows(path, format, &mut |columns, row| {
        let indexes = match &mut indexes {
            Some(indexes) => indexes,
            None => indexes.insert(positions(columns, sources)?),
        };
        copy_line(&mut chunk, &row, indexes);
        rows += 1;
        Ok(chunk.len() < CHUNK_BYTES || send(&mut chunk, &mut rows))
    })?;
    if !chunk.is_empty() {
        send(&mut chunk, &mut rows);
    }
    Ok(())
}

fn positions(columns: &[String], sources: &[String]) -> Result<Vec<usize>, CoreError> {
    let names: HashMap<_, _> = columns.iter().enumerate().map(|(i, c)| (c, i)).collect();
    sources
        .iter()
        .map(|source| {
            names
                .get(source)
                .copied()
                .ok_or_else(|| CoreError::ImportFile(format!("column {source} not found")))
        })
        .collect()
}

/// Adds a line of COPY's CSV: unquoted empty fields are `NULL`, quoted ones empty strings.
fn copy_line(text: &mut String, row: &[Option<String>], indexes: &[usize]) {
    for (position, index) in indexes.iter().enumerate() {
        if position > 0 {
            text.push(',');
        }
        if let Some(value) = row.get(*index).and_then(Option::as_deref) {
            text.push('"');
            text.push_str(&value.replace('"', "\"\""));
            text.push('"');
        }
    }
    text.push('\n');
}

/// Runs a script in one transaction: on failure, none of it applies.
///
/// # Errors
/// - [`CoreError::ImportFile`] when the file cannot be read;
/// - [`CoreError::PsqlScript`] when it needs psql, like `COPY … FROM stdin` or `\connect`;
/// - [`CoreError::Query`], [`CoreError::QueryCancelled`] or [`CoreError::QueryInterrupted`].
pub async fn run_script(client: &Client, path: &Path) -> Result<ImportSummary, CoreError> {
    let start = Instant::now();
    let script = tokio::fs::read_to_string(path)
        .await
        .map_err(|e| CoreError::ImportFile(e.to_string()))?;
    if needs_psql(&script) {
        return Err(CoreError::PsqlScript);
    }
    client.batch_execute("BEGIN").await.map_err(copy_error)?;
    let result = match client.batch_execute(&script).await {
        Ok(()) => client.batch_execute("COMMIT").await,
        Err(e) => Err(e),
    };
    if let Err(e) = result {
        let _ = client.batch_execute("ROLLBACK").await;
        return Err(copy_error(e));
    }
    Ok(ImportSummary {
        rows: None,
        elapsed_ms: elapsed(start),
    })
}

/// Lines only psql understands, as `pg_dump` writes them.
fn needs_psql(script: &str) -> bool {
    script.lines().map(str::trim_start).any(|line| {
        let upper = line.to_uppercase();
        line.starts_with('\\') || (upper.starts_with("COPY ") && upper.contains("FROM STDIN"))
    })
}

fn quote(name: &str) -> String {
    format!("\"{}\"", name.replace('"', "\"\""))
}

fn elapsed(start: Instant) -> u32 {
    u32::try_from(start.elapsed().as_millis()).unwrap_or(u32::MAX)
}

/// Adds where the server stopped, such as the line of COPY, to what it says.
fn copy_error(error: tokio_postgres::Error) -> CoreError {
    let context = error
        .as_db_error()
        .and_then(|db| db.where_().map(str::to_owned));
    match query_error(error, 0) {
        CoreError::ConnectionClosed => CoreError::QueryInterrupted,
        CoreError::Query(mut sql) => {
            sql.position = None;
            if let Some(context) = context {
                sql.detail = Some(match sql.detail.take() {
                    Some(detail) => format!("{detail}\n{context}"),
                    None => context,
                });
            }
            CoreError::Query(sql)
        }
        other => other,
    }
}

#[cfg(test)]
mod tests {
    use pretty_assertions::assert_eq;
    use tempfile::TempDir;

    use super::*;

    fn file(content: impl AsRef<[u8]>) -> (TempDir, PathBuf) {
        let dir = TempDir::new().unwrap();
        let path = dir.path().join("data");
        fs::write(&path, content).unwrap();
        (dir, path)
    }

    #[test]
    fn preview_reads_csv_with_bom_quotes_and_nulls() {
        let (_dir, path) = file("\u{feff}id;name\r\n1;\"a;\"\"b\"\"\"\r\n2;\r\n3\r\n");

        let preview = preview(&path, &RowFormat::Csv { separator: ';' }).unwrap();

        assert_eq!(preview.columns, ["id", "name"]);
        let some = |v: &str| Some(v.to_owned());
        assert_eq!(
            preview.rows,
            [
                vec![some("1"), some("a;\"b\"")],
                vec![some("2"), None],
                vec![some("3"), None]
            ]
        );
    }

    #[test]
    fn preview_reads_json_keys_in_order_of_appearance() {
        let (_dir, path) = file(r#"[{"a": 1, "b": null}, {"c": {"x": true}, "a": "t"}]"#);

        let preview = preview(&path, &RowFormat::Json).unwrap();

        assert_eq!(preview.columns, ["a", "b", "c"]);
        assert_eq!(
            preview.rows[1],
            [Some("t".to_owned()), None, Some(r#"{"x":true}"#.to_owned())]
        );
    }

    #[test]
    fn preview_rejects_invalid_files() {
        let (_dir, path) = file(r#"{"a": 1}"#);
        let (_other, latin1) = file(b"a\n\xe9t\xe9\n");

        let error = preview(&path, &RowFormat::Json).unwrap_err();
        let encoding = preview(&latin1, &RowFormat::Csv { separator: ',' }).unwrap_err();

        assert_eq!(error.code(), "import.file");
        assert_eq!(encoding.code(), "import.file");
    }

    #[test]
    fn copy_line_quotes_values_and_leaves_nulls_empty() {
        let row = [Some("a\"b".to_owned()), None, Some(String::new())];
        let mut text = String::new();

        copy_line(&mut text, &row, &[0, 1, 2]);
        copy_line(&mut text, &row, &[2, 0]);

        assert_eq!(text, "\"a\"\"b\",,\"\"\n\"\",\"a\"\"b\"\n");
    }

    #[test]
    fn needs_psql_spots_dumps() {
        assert!(needs_psql(
            "SET x = 1;\nCOPY public.t (a) FROM stdin;\n1\n\\.\n"
        ));
        assert!(needs_psql("\\connect db\n"));
        assert!(!needs_psql("INSERT INTO t VALUES ('copy from stdin');"));
    }
}
