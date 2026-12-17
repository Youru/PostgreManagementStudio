//! Schema reading against a real PostgreSQL. Needs Docker.
#![allow(clippy::unwrap_used)]

mod common;

use pgv_core::{
    connection::{ConnectionId, Password, Sessions},
    schema::{self, Column, ForeignKey, Relation, RelationKind},
};
use pretty_assertions::assert_eq;

fn column(name: &str, data_type: &str, nullable: bool, primary_key: bool) -> Column {
    Column {
        name: name.into(),
        data_type: data_type.into(),
        nullable,
        primary_key,
    }
}

#[tokio::test]
async fn load_returns_user_schemas_relations_and_columns() {
    let (_container, settings) = common::start().await;
    let sessions = Sessions::default();
    let id = ConnectionId::random();
    let password = Password::new(common::PASSWORD);
    sessions.open(id, settings, Some(&password)).await.unwrap();
    let client = sessions.client(id).unwrap();
    client
        .batch_execute(
            r#"
            CREATE SCHEMA empty;
            CREATE SCHEMA "Sales";
            CREATE TABLE "Sales"."Order Lines" (
                label varchar(20),
                dropped int,
                line int,
                order_id bigint,
                tags text[] NOT NULL,
                PRIMARY KEY (order_id, line)
            );
            ALTER TABLE "Sales"."Order Lines" DROP COLUMN dropped;
            CREATE TABLE no_columns ();
            CREATE TABLE logs (at timestamptz) PARTITION BY RANGE (at);
            CREATE VIEW a_view AS SELECT 1 AS one;
            CREATE MATERIALIZED VIEW a_matview AS SELECT 1 AS one;
            CREATE TABLE returns (
                line_no int,
                order_no bigint,
                FOREIGN KEY (order_no, line_no) REFERENCES "Sales"."Order Lines" (order_id, line)
            );
            "#,
        )
        .await
        .unwrap();

    let schemas = schema::load(&client).await.unwrap();

    let names: Vec<_> = schemas.iter().map(|s| s.name.as_str()).collect();
    assert_eq!(names, ["Sales", "empty", "public"]);
    assert_eq!(
        schemas[0].relations,
        [Relation {
            name: "Order Lines".into(),
            kind: RelationKind::Table,
            columns: vec![
                column("label", "character varying(20)", true, false),
                column("line", "integer", false, true),
                column("order_id", "bigint", false, true),
                column("tags", "text[]", false, false),
            ],
            foreign_keys: vec![],
        }]
    );
    assert_eq!(schemas[1].relations, []);
    let ranks: Vec<_> = schemas.iter().map(|s| s.search_rank).collect();
    assert_eq!(ranks, [None, None, Some(1)]);
    let returns = schemas[2].relations.iter().find(|r| r.name == "returns");
    assert_eq!(
        returns.unwrap().foreign_keys,
        [ForeignKey {
            columns: vec!["order_no".into(), "line_no".into()],
            target_schema: "Sales".into(),
            target_relation: "Order Lines".into(),
            target_columns: vec!["order_id".into(), "line".into()],
        }]
    );
    let public: Vec<_> = schemas[2]
        .relations
        .iter()
        .map(|r| (r.name.as_str(), r.kind, r.columns.len()))
        .collect();
    assert_eq!(
        public,
        [
            ("a_matview", RelationKind::MaterializedView, 1),
            ("a_view", RelationKind::View, 1),
            ("logs", RelationKind::PartitionedTable, 1),
            ("no_columns", RelationKind::Table, 0),
            ("returns", RelationKind::Table, 2),
        ]
    );
}

#[tokio::test]
async fn client_after_close_or_lost_connection_is_closed() {
    let (container, settings) = common::start().await;
    let sessions = Sessions::default();
    let (closed, lost) = (ConnectionId::random(), ConnectionId::random());
    let password = Password::new(common::PASSWORD);
    for id in [closed, lost] {
        let settings = settings.clone();
        sessions.open(id, settings, Some(&password)).await.unwrap();
    }
    let client = sessions.client(lost).unwrap();

    sessions.close(closed);
    container.stop().await.unwrap();
    let load_error = schema::load(&client).await.unwrap_err();

    assert_eq!(load_error.code(), "connection.closed", "{load_error}");
    for id in [closed, lost] {
        let error = sessions.client(id).err().unwrap();
        assert_eq!(error.code(), "connection.closed");
    }
}
