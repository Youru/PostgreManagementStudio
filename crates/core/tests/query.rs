//! Running statements against a real PostgreSQL. Needs Docker.
#![allow(clippy::unwrap_used)]

mod common;

use std::{
    sync::Arc,
    time::{Duration, Instant},
};

use pgv_core::{
    CoreError,
    connection::{ConnectionId, Password, Sessions},
    query::{self, QueryResult},
};
use pretty_assertions::assert_eq;
use tokio_postgres::Client;

fn values(result: &QueryResult) -> Vec<Vec<Option<&str>>> {
    let rows = result.rows.iter();
    rows.map(|row| row.iter().map(Option::as_deref).collect())
        .collect()
}

async fn run(client: &Client, sql: &str) -> QueryResult {
    query::run(client, sql, 10).await.unwrap()
}

// One container for all the scenarios: starting it is by far the slowest part.
#[tokio::test]
async fn run_handles_results_limits_transactions_and_errors() {
    let (_container, settings) = common::start().await;
    let sessions = Arc::new(Sessions::default());
    let id = ConnectionId::random();
    let password = Password::new(common::PASSWORD);
    sessions.open(id, settings, Some(&password)).await.unwrap();
    let client = sessions.client(id).unwrap();

    returns_text_values_and_types(&client).await;
    reports_changes(&client).await;
    stops_at_the_limit_without_reading_everything(&client).await;
    keeps_the_transaction_of_the_user(&client).await;
    locates_errors(&client).await;
    cancels(&sessions, id, &client).await;
}

async fn returns_text_values_and_types(client: &Client) {
    let sql = "SELECT 1.50 AS n, NULL::text AS n, ARRAY[1,2] AS a, true AS b -- end";

    let result = run(client, sql).await;

    let columns = result.columns.iter();
    let columns: Vec<_> = columns.map(|c| (&*c.name, &*c.data_type)).collect();
    assert_eq!(
        columns,
        [
            ("n", "numeric"),
            ("n", "text"),
            ("a", "int4[]"),
            ("b", "bool")
        ]
    );
    assert_eq!(
        values(&result),
        [[Some("1.50"), None, Some("{1,2}"), Some("t")]]
    );
    assert_eq!((result.row_count, result.truncated), (1, false));
}

async fn reports_changes(client: &Client) {
    let created = run(client, "CREATE TABLE t (id int PRIMARY KEY)").await;
    let inserted = run(client, "INSERT INTO t SELECT generate_series(1, 30)").await;
    let returned = run(client, "DELETE FROM t WHERE id > 5 RETURNING id").await;
    let empty = run(client, "SELECT * FROM t WHERE false").await;

    assert_eq!((created.row_count, created.columns.len()), (0, 0));
    assert_eq!(inserted.row_count, 30);
    assert_eq!(
        (returned.row_count, returned.rows.len(), returned.truncated),
        (25, 10, true)
    );
    assert_eq!((empty.columns.len(), empty.rows.len()), (1, 0));
    assert_eq!(run(client, "SELECT * FROM t").await.rows.len(), 5);
}

async fn stops_at_the_limit_without_reading_everything(client: &Client) {
    let start = Instant::now();

    // Reading it all would take minutes.
    let sql = "SELECT a.n FROM generate_series(1, 1000) a(n), generate_series(1, 1000000) b";
    let result = run(client, sql).await;

    assert_eq!((result.rows.len(), result.truncated), (10, true));
    assert!(start.elapsed() < Duration::from_secs(20));
    let exact = run(client, "SELECT generate_series(1, 10)").await;
    assert_eq!((exact.rows.len(), exact.truncated), (10, false));
}

async fn keeps_the_transaction_of_the_user(client: &Client) {
    run(client, "BEGIN").await;
    run(client, "DELETE FROM t").await;
    assert_eq!(run(client, "SELECT * FROM t").await.rows.len(), 0);
    run(client, "ROLLBACK").await;

    assert_eq!(run(client, "SELECT * FROM t").await.rows.len(), 5);
}

async fn locates_errors(client: &Client) {
    let cases = [
        ("SELECT é, nope FROM t", "42703", Some(8)),
        ("SELECT 1; SELECT 2", "42601", None),
        ("SELECT 1 / (id - id) FROM t", "22012", None),
    ];
    for (sql, state, position) in cases {
        match query::run(client, sql, 10).await.unwrap_err() {
            CoreError::Query(e) => {
                assert_eq!((&*e.sql_state, e.position), (state, position), "{sql}");
            }
            other => panic!("{sql}: {other}"),
        }
    }
    let copy = query::run(client, "COPY t FROM STDIN", 10).await;
    assert_eq!(copy.unwrap_err().code(), "query.unsupported_copy");
    assert_eq!(run(client, "SELECT 1").await.rows.len(), 1);
}

async fn cancels(sessions: &Arc<Sessions>, id: ConnectionId, client: &Client) {
    let canceller = Arc::clone(sessions);
    let cancel = tokio::spawn(async move {
        tokio::time::sleep(Duration::from_millis(500)).await;
        canceller.cancel(id).await
    });

    let error = query::run(client, "SELECT pg_sleep(60)", 10).await;

    assert_eq!(error.unwrap_err().code(), "query.cancelled");
    cancel.await.unwrap().unwrap();
    assert_eq!(run(client, "SELECT 1").await.rows.len(), 1);
}

#[tokio::test]
async fn run_tells_whether_a_lost_connection_may_have_run_the_statement() {
    let (container, settings) = common::start().await;
    let sessions = Sessions::default();
    let id = ConnectionId::random();
    let password = Password::new(common::PASSWORD);
    sessions.open(id, settings, Some(&password)).await.unwrap();
    let client = sessions.client(id).unwrap();

    let sleep = query::run(&client, "SELECT pg_sleep(60)", 10);
    let stop = async {
        tokio::time::sleep(Duration::from_millis(500)).await;
        container.stop().await.unwrap();
    };
    let (during, ()) = tokio::join!(sleep, stop);
    let after = query::run(&client, "SELECT 1", 10).await;

    assert_eq!(during.unwrap_err().code(), "query.interrupted");
    assert_eq!(after.unwrap_err().code(), "connection.closed");
}
