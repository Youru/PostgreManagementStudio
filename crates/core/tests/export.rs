//! Exporting queries from a real PostgreSQL. Needs Docker.
#![allow(clippy::unwrap_used)]

mod common;

use std::{fs, path::Path};

use pgv_core::{
    CoreError,
    connection::{Password, SessionId, Sessions},
    export::{ExportFormat, Progress, export},
};
use pretty_assertions::assert_eq;
use tempfile::TempDir;
use tokio_postgres::Client;

const SETUP: &str = "
    CREATE TABLE items (id int PRIMARY KEY, name text, price numeric, tags text[], data jsonb);
    INSERT INTO items
    SELECT n, CASE WHEN n = 2 THEN NULL ELSE 'item ''' || n || ', \"é\"' END, n * 1.5,
           ARRAY['a', 'b'], jsonb_build_object('n', n)
    FROM generate_series(1, 2500) n;
";

async fn run(
    client: &Client,
    sql: &str,
    format: &ExportFormat,
    path: &Path,
) -> Result<u32, CoreError> {
    Ok(export(client, sql, format, path, &Progress::default())
        .await?
        .rows)
}

#[tokio::test]
async fn export_writes_every_row_in_each_format() {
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
    let sql = "SELECT * FROM items ORDER BY id -- all of them\n;";

    let csv = dir.path().join("items.csv");
    let format = ExportFormat::Csv {
        separator: ';',
        bom: false,
    };
    assert_eq!(run(&client, sql, &format, &csv).await.unwrap(), 2500);
    let text = fs::read_to_string(&csv).unwrap();
    let lines: Vec<_> = text.lines().take(3).collect();
    assert_eq!(
        lines,
        [
            "id;name;price;tags;data",
            "1;\"item '1, \"\"é\"\"\";1.5;{a,b};\"{\"\"n\"\": 1}\"",
            "2;;3.0;{a,b};\"{\"\"n\"\": 2}\"",
        ]
    );

    let json = dir.path().join("items.json");
    assert_eq!(
        run(&client, sql, &ExportFormat::Json, &json).await.unwrap(),
        2500
    );
    let value: serde_json::Value = serde_json::from_slice(&fs::read(&json).unwrap()).unwrap();
    assert_eq!(
        value[1],
        serde_json::json!({"id": 2, "name": null, "price": 3.0, "tags": "{a,b}", "data": {"n": 2}})
    );

    // The INSERT statements, run again, give back the same rows.
    let sql_file = dir.path().join("items.sql");
    let format = ExportFormat::Sql {
        table: "copy".to_owned(),
    };
    assert_eq!(run(&client, sql, &format, &sql_file).await.unwrap(), 2500);
    client
        .batch_execute("CREATE TABLE copy (LIKE items)")
        .await
        .unwrap();
    client
        .batch_execute(&fs::read_to_string(&sql_file).unwrap())
        .await
        .unwrap();
    let differences = client
        .query_one(
            "SELECT count(*) FROM ((TABLE items EXCEPT TABLE copy) UNION (TABLE copy EXCEPT TABLE items)) d",
            &[],
        )
        .await
        .unwrap();
    assert_eq!(differences.get::<_, i64>(0), 0);

    let empty = dir.path().join("empty.json");
    let none = "SELECT * FROM items WHERE false";
    assert_eq!(
        run(&client, none, &ExportFormat::Json, &empty)
            .await
            .unwrap(),
        0
    );
    assert_eq!(fs::read_to_string(&empty).unwrap(), "[]\n");

    // Refused statements leave no file, nor a transaction in progress.
    let refused = dir.path().join("refused.csv");
    for (sql, code) in [
        ("DELETE FROM items", "export.without_rows"),
        (
            "WITH d AS (DELETE FROM items RETURNING *) SELECT * FROM d",
            "query.failed",
        ),
        ("SELECT * FROM missing", "query.failed"),
    ] {
        let error = run(&client, sql, &ExportFormat::Json, &refused)
            .await
            .unwrap_err();
        assert_eq!(error.code(), code, "{sql}");
    }
    assert!(fs::read_dir(dir.path()).unwrap().all(|f| {
        !f.unwrap()
            .file_name()
            .to_string_lossy()
            .starts_with("refused")
    }));
    let count = client
        .query_one("SELECT count(*) FROM items", &[])
        .await
        .unwrap();
    assert_eq!(count.get::<_, i64>(0), 2500);

    let progress = Progress::default();
    progress.cancel();
    let error = export(&client, sql, &ExportFormat::Json, &refused, &progress)
        .await
        .unwrap_err();
    assert_eq!(error.code(), "query.cancelled");
    assert!(!refused.exists());
    client.batch_execute("SELECT 1").await.unwrap();
}
