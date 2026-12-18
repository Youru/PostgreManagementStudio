//! Importing files into a real PostgreSQL. Needs Docker.
#![allow(clippy::unwrap_used)]

mod common;

use std::{fmt::Write as _, fs, path::Path};

use pgv_core::{
    connection::{Password, SessionId, Sessions},
    export::Progress,
    import::{ColumnMapping, RowFormat, import_rows, run_script},
};
use pretty_assertions::assert_eq;
use tempfile::TempDir;
use tokio_postgres::Client;

const SETUP: &str = r#"
    CREATE SCHEMA "Ventes";
    CREATE TABLE "Ventes"."Lignes" (id int PRIMARY KEY, label text, price numeric, ok bool,
                                     data jsonb, created date DEFAULT '2000-01-01');
"#;

fn mapping(pairs: &[(&str, &str)]) -> Vec<ColumnMapping> {
    pairs
        .iter()
        .map(|(source, target)| ColumnMapping {
            source: (*source).to_owned(),
            target: (*target).to_owned(),
        })
        .collect()
}

async fn rows(client: &Client) -> Vec<String> {
    let sql = r#"SELECT concat_ws('|', id, coalesce(label, 'NULL'), price, ok, data, created) FROM "Ventes"."Lignes" ORDER BY id"#;
    let rows = client.query(sql, &[]).await.unwrap();
    rows.iter().map(|row| row.get(0)).collect()
}

#[tokio::test]
async fn import_loads_files_in_one_transaction() {
    let (_container, settings) = common::start().await;
    let sessions = Sessions::default();
    let id = SessionId::random();
    sessions
        .open(id, settings, Some(&Password::new(common::PASSWORD)))
        .await
        .unwrap();
    let client = sessions.client(id).unwrap();
    client.batch_execute(SETUP).await.unwrap();
    let dir = TempDir::new().unwrap();
    let table = ("Ventes", "Lignes");

    // CSV: columns in another order, one ignored, one left to its default.
    let csv = dir.path().join("a.csv");
    let mut content = String::from("\u{feff}ignored;price;label;id;ok\r\n");
    for n in 1..=3000 {
        write!(content, "x;{n}.5;\"l'{n}; \"\"q\"\"\";{n};t\r\n").unwrap();
    }
    content.push_str("x;;;3001;\r\n");
    fs::write(&csv, content).unwrap();
    let columns = mapping(&[
        ("price", "price"),
        ("label", "label"),
        ("id", "id"),
        ("ok", "ok"),
    ]);
    let summary = import_rows(
        &client,
        &csv,
        &RowFormat::Csv { separator: ';' },
        table,
        &columns,
        &Progress::default(),
    )
    .await
    .unwrap();
    assert_eq!(summary.rows, Some(3001));
    let all = rows(&client).await;
    assert_eq!(all[0], "1|l'1; \"q\"|1.5|t|2000-01-01");
    assert_eq!(all[3000], "3001|NULL|2000-01-01");

    // JSON, with a value the server refuses on its second row: nothing is kept.
    let json = dir.path().join("b.json");
    fs::write(
        &json,
        r#"[{"id": 5000, "data": {"a": [1]}}, {"id": "five", "data": null}]"#,
    )
    .unwrap();
    let columns = mapping(&[("id", "id"), ("data", "data")]);
    let error = import_rows(
        &client,
        &json,
        &RowFormat::Json,
        table,
        &columns,
        &Progress::default(),
    )
    .await
    .unwrap_err();
    assert_eq!(error.code(), "query.failed");
    assert!(format!("{error:?}").contains("line 2"), "{error:?}");
    assert_eq!(rows(&client).await.len(), 3001);

    fs::write(&json, r#"[{"id": 5000, "data": {"a": [1]}}]"#).unwrap();
    import_rows(
        &client,
        &json,
        &RowFormat::Json,
        table,
        &columns,
        &Progress::default(),
    )
    .await
    .unwrap();
    assert_eq!(
        rows(&client).await.last().unwrap(),
        r#"5000|NULL|{"a": [1]}|2000-01-01"#
    );

    // Cancelled before the first chunk: nothing is inserted, the session stays usable.
    let progress = Progress::default();
    progress.cancel();
    let error = import_rows(
        &client,
        &csv,
        &RowFormat::Csv { separator: ';' },
        table,
        &mapping(&[("id", "id")]),
        &progress,
    )
    .await
    .unwrap_err();
    assert_eq!(error.code(), "query.cancelled");
    assert_eq!(rows(&client).await.len(), 3002);

    runs_scripts(&client, dir.path()).await;
}

async fn runs_scripts(client: &Client, dir: &Path) {
    // Scripts apply entirely, or not at all.
    let script = dir.join("c.sql");
    fs::write(
        &script,
        "CREATE TABLE s1 (a int);\nINSERT INTO s1 VALUES (1);",
    )
    .unwrap();
    assert_eq!(run_script(client, &script).await.unwrap().rows, None);
    fs::write(
        &script,
        "CREATE TABLE s2 (a int);\nINSERT INTO s2 VALUES ('x');",
    )
    .unwrap();
    assert_eq!(
        run_script(client, &script).await.unwrap_err().code(),
        "query.failed"
    );
    fs::write(&script, "COPY s1 (a) FROM stdin;\n2\n\\.\n").unwrap();
    assert_eq!(
        run_script(client, &script).await.unwrap_err().code(),
        "import.psql_script"
    );
    let tables = client
        .query_one(
            "SELECT count(*) FROM pg_tables WHERE tablename IN ('s1', 's2')",
            &[],
        )
        .await
        .unwrap();
    assert_eq!(tables.get::<_, i64>(0), 1);
}
