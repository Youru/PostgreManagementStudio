//! Writes every row of a query to a file.

use std::{
    ffi::OsString,
    fmt::Write as _,
    path::{Path, PathBuf},
    sync::atomic::{AtomicBool, AtomicU32, Ordering},
    time::Instant,
};

use serde::{Deserialize, Serialize};
use specta::Type;
use tokio::{
    fs::{self, File},
    io::{AsyncWriteExt as _, BufWriter},
};
use tokio_postgres::{Client, SimpleQueryMessage, SimpleQueryRow};

use crate::{CoreError, query::query_error};

const BATCH: u32 = 1_000;
const DECLARE: &str = "BEGIN READ ONLY; DECLARE pgv_export NO SCROLL CURSOR FOR ";

/// The kind of file to write, and its options.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Type)]
#[serde(
    tag = "format",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum ExportFormat {
    /// A header line, then one line per row; `NULL` is an empty field.
    Csv {
        separator: char,
        /// Starts the file with a byte order mark, which Excel needs to read UTF-8.
        bom: bool,
    },
    /// An array of objects, one per line.
    Json,
    /// One `INSERT` per row.
    Sql {
        /// Inserted as written: the caller quotes it when needed.
        table: String,
    },
}

/// What a finished export reports.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct ExportSummary {
    pub rows: u32,
    pub elapsed_ms: u32,
}

/// Shared with the caller while an export or an import runs.
#[derive(Debug, Default)]
pub struct Progress {
    rows: AtomicU32,
    cancelled: AtomicBool,
}

impl Progress {
    /// Rows written so far.
    #[must_use]
    pub fn rows(&self) -> u32 {
        self.rows.load(Ordering::Relaxed)
    }

    pub(crate) fn add_rows(&self, rows: u32) {
        self.rows.fetch_add(rows, Ordering::Relaxed);
    }

    pub(crate) fn is_cancelled(&self) -> bool {
        self.cancelled.load(Ordering::Relaxed)
    }

    /// Stops the transfer before the next batch of rows. Cancelling the running statement
    /// on the server stops it sooner.
    pub fn cancel(&self) {
        self.cancelled.store(true, Ordering::Relaxed);
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kind {
    Number,
    Bool,
    Json,
    Text,
}

impl Kind {
    fn of(type_name: &str) -> Self {
        match type_name {
            "int2" | "int4" | "int8" | "oid" | "float4" | "float8" | "numeric" => Self::Number,
            "bool" => Self::Bool,
            "json" | "jsonb" => Self::Json,
            _ => Self::Text,
        }
    }
}

struct Column {
    name: String,
    kind: Kind,
}

/// Runs a query returning rows in a read-only transaction of the client, and writes all of
/// them to `path`. The file is first written next to it, and replaces it only once complete.
///
/// # Errors
/// - [`CoreError::ExportWithoutRows`] when the statement returns no rows;
/// - [`CoreError::Query`] or [`CoreError::QueryCancelled`] when the server refused or gave up;
/// - [`CoreError::QueryInterrupted`] when the connection was lost;
/// - [`CoreError::ExportFile`] when the file cannot be written.
pub async fn export(
    client: &Client,
    sql: &str,
    format: &ExportFormat,
    path: &Path,
    progress: &Progress,
) -> Result<ExportSummary, CoreError> {
    let start = Instant::now();
    let sql = sql.trim_end_matches(|c: char| c.is_whitespace() || c == ';');
    let statement = client.prepare(sql).await.map_err(|e| query_error(e, 0))?;
    let columns: Vec<_> = statement
        .columns()
        .iter()
        .map(|column| Column {
            name: column.name().to_owned(),
            kind: Kind::of(column.type_().name()),
        })
        .collect();
    if columns.is_empty() {
        return Err(CoreError::ExportWithoutRows);
    }

    let mut partial = OsString::from(path.as_os_str());
    partial.push(".part");
    let partial = PathBuf::from(partial);
    let written = write(client, sql, format, &columns, &partial, progress).await;
    let result = match written {
        Ok(()) => fs::rename(&partial, path)
            .await
            .map_err(CoreError::ExportFile),
        Err(e) => Err(e),
    };
    if let Err(e) = result {
        // The transaction may already be over; the connection is of no further use anyway.
        let _ = client.batch_execute("ROLLBACK").await;
        let _ = fs::remove_file(&partial).await;
        return Err(e);
    }
    Ok(ExportSummary {
        rows: progress.rows(),
        elapsed_ms: u32::try_from(start.elapsed().as_millis()).unwrap_or(u32::MAX),
    })
}

async fn write(
    client: &Client,
    sql: &str,
    format: &ExportFormat,
    columns: &[Column],
    path: &Path,
    progress: &Progress,
) -> Result<(), CoreError> {
    // The line break ends a comment closing the query.
    let offset = u32::try_from(DECLARE.len()).unwrap_or(0);
    client
        .batch_execute(&format!("{DECLARE}{sql}\n"))
        .await
        .map_err(|e| interrupted(query_error(e, offset)))?;
    let file = File::create(path).await.map_err(CoreError::ExportFile)?;
    let mut file = BufWriter::new(file);
    let mut text = String::new();
    match format {
        ExportFormat::Csv { separator, bom } => {
            if *bom {
                text.push('\u{feff}');
            }
            let names = columns.iter().map(|c| Some(c.name.as_str()));
            csv_line(&mut text, *separator, names);
        }
        ExportFormat::Json => text.push('['),
        ExportFormat::Sql { .. } => {}
    }

    loop {
        if progress.cancelled.load(Ordering::Relaxed) {
            return Err(CoreError::QueryCancelled("export cancelled".to_owned()));
        }
        let rows = fetch(client).await?;
        if rows.is_empty() {
            break;
        }
        for row in &rows {
            let values = (0..row.len()).map(|i| row.get(i));
            match format {
                ExportFormat::Csv { separator, .. } => csv_line(&mut text, *separator, values),
                ExportFormat::Json => {
                    if progress.rows() > 0 {
                        text.push(',');
                    }
                    text.push('\n');
                    json_object(&mut text, columns, values);
                }
                ExportFormat::Sql { table } => insert(&mut text, table, columns, values),
            }
            progress.rows.fetch_add(1, Ordering::Relaxed);
        }
        file.write_all(text.as_bytes())
            .await
            .map_err(CoreError::ExportFile)?;
        text.clear();
    }

    if *format == ExportFormat::Json {
        text.push_str(if progress.rows() > 0 { "\n]\n" } else { "]\n" });
    }
    file.write_all(text.as_bytes())
        .await
        .map_err(CoreError::ExportFile)?;
    file.flush().await.map_err(CoreError::ExportFile)?;
    client
        .batch_execute("COMMIT")
        .await
        .map_err(|e| interrupted(query_error(e, 0)))
}

async fn fetch(client: &Client) -> Result<Vec<SimpleQueryRow>, CoreError> {
    let messages = client
        .simple_query(&format!("FETCH {BATCH} FROM pgv_export"))
        .await
        .map_err(|e| interrupted(query_error(e, 0)))?;
    Ok(messages
        .into_iter()
        .filter_map(|message| match message {
            SimpleQueryMessage::Row(row) => Some(row),
            _ => None,
        })
        .collect())
}

fn interrupted(error: CoreError) -> CoreError {
    match error {
        CoreError::ConnectionClosed => CoreError::QueryInterrupted,
        other => other,
    }
}

fn csv_line<'a>(text: &mut String, separator: char, values: impl Iterator<Item = Option<&'a str>>) {
    for (index, value) in values.enumerate() {
        if index > 0 {
            text.push(separator);
        }
        let value = value.unwrap_or_default();
        if value.contains([separator, '"', '\n', '\r']) {
            text.push('"');
            text.push_str(&value.replace('"', "\"\""));
            text.push('"');
        } else {
            text.push_str(value);
        }
    }
    text.push_str("\r\n");
}

fn is_finite_number(value: &str) -> bool {
    value.parse::<f64>().is_ok_and(f64::is_finite)
}

fn json_object<'a>(
    text: &mut String,
    columns: &[Column],
    values: impl Iterator<Item = Option<&'a str>>,
) {
    text.push('{');
    for (index, (column, value)) in columns.iter().zip(values).enumerate() {
        if index > 0 {
            text.push_str(", ");
        }
        json_string(text, &column.name);
        text.push_str(": ");
        match (column.kind, value) {
            (_, None) => text.push_str("null"),
            (Kind::Number, Some(value)) if is_finite_number(value) => text.push_str(value),
            (Kind::Bool, Some(value)) => text.push_str(if value == "t" { "true" } else { "false" }),
            (Kind::Json, Some(value)) => text.push_str(value),
            (_, Some(value)) => json_string(text, value),
        }
    }
    text.push('}');
}

fn json_string(text: &mut String, value: &str) {
    // Writing a string to JSON cannot fail.
    text.push_str(&serde_json::Value::from(value).to_string());
}

fn insert<'a>(
    text: &mut String,
    table: &str,
    columns: &[Column],
    values: impl Iterator<Item = Option<&'a str>>,
) {
    let _ = write!(text, "INSERT INTO {table} (");
    for (index, column) in columns.iter().enumerate() {
        if index > 0 {
            text.push_str(", ");
        }
        text.push('"');
        text.push_str(&column.name.replace('"', "\"\""));
        text.push('"');
    }
    text.push_str(") VALUES (");
    for (index, (column, value)) in columns.iter().zip(values).enumerate() {
        if index > 0 {
            text.push_str(", ");
        }
        match (column.kind, value) {
            (_, None) => text.push_str("NULL"),
            (Kind::Number, Some(value)) if is_finite_number(value) => text.push_str(value),
            (Kind::Bool, Some(value)) => text.push_str(if value == "t" { "TRUE" } else { "FALSE" }),
            // Needs standard_conforming_strings, on by default since PostgreSQL 9.1.
            (_, Some(value)) => {
                text.push('\'');
                text.push_str(&value.replace('\'', "''"));
                text.push('\'');
            }
        }
    }
    text.push_str(");\n");
}

#[cfg(test)]
mod tests {
    use pretty_assertions::assert_eq;

    use super::*;

    fn columns() -> Vec<Column> {
        [
            ("id", "int4"),
            ("ok", "bool"),
            ("data", "jsonb"),
            ("note", "text"),
            ("x", "float8"),
        ]
        .into_iter()
        .map(|(name, kind)| Column {
            name: name.to_owned(),
            kind: Kind::of(kind),
        })
        .collect()
    }

    const ROW: [Option<&str>; 5] = [
        Some("1"),
        Some("t"),
        Some("{\"a\": 1}"),
        Some("l'été \"x\""),
        Some("NaN"),
    ];

    #[test]
    fn csv_line_quotes_only_when_needed() {
        let mut text = String::new();

        csv_line(
            &mut text,
            ';',
            [Some("a,b"), None, Some("c;d"), Some("e\"f"), Some("g\nh")].into_iter(),
        );

        assert_eq!(text, "a,b;;\"c;d\";\"e\"\"f\";\"g\nh\"\r\n");
    }

    #[test]
    fn json_object_keeps_types() {
        let mut text = String::new();

        json_object(&mut text, &columns(), ROW.into_iter());

        assert_eq!(
            text,
            r#"{"id": 1, "ok": true, "data": {"a": 1}, "note": "l'été \"x\"", "x": "NaN"}"#
        );
        assert!(serde_json::from_str::<serde_json::Value>(&text).is_ok());
    }

    #[test]
    fn insert_quotes_names_and_texts() {
        let mut text = String::new();
        let mut columns = columns();
        columns[0].name = "my \"id\"".to_owned();

        insert(
            &mut text,
            "public.t",
            &columns,
            [None, Some("f"), Some("{}"), Some("l'été"), Some("1.5")].into_iter(),
        );

        assert_eq!(
            text,
            "INSERT INTO public.t (\"my \"\"id\"\"\", \"ok\", \"data\", \"note\", \"x\") VALUES (NULL, FALSE, '{}', 'l''été', 1.5);\n"
        );
    }
}
