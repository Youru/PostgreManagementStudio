//! Structure of a database: schemas, relations and columns.

use std::{collections::BTreeMap, time::Duration};

use serde::Serialize;
use specta::Type;
use tokio_postgres::{Client, Row};

use crate::CoreError;

const LOAD_TIMEOUT: Duration = Duration::from_secs(30);

/// A schema and its relations, sorted by name.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Type)]
pub struct Schema {
    pub name: String,
    pub relations: Vec<Relation>,
}

/// Anything that can be queried like a table.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Type)]
pub struct Relation {
    pub name: String,
    pub kind: RelationKind,
    /// In declaration order.
    pub columns: Vec<Column>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Type)]
#[serde(rename_all = "kebab-case")]
pub enum RelationKind {
    Table,
    PartitionedTable,
    ForeignTable,
    View,
    MaterializedView,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct Column {
    pub name: String,
    /// As written in SQL, for example `character varying(20)`.
    pub data_type: String,
    pub nullable: bool,
    pub primary_key: bool,
}

/// Reads all the user schemas; the system ones are left out.
///
/// # Errors
/// Fails when the connection is lost or the server does not answer in time.
pub async fn load(client: &Client) -> Result<Vec<Schema>, CoreError> {
    tokio::time::timeout(LOAD_TIMEOUT, read_catalog(client))
        .await
        .map_err(|_| CoreError::Timeout)?
}

async fn read_catalog(client: &Client) -> Result<Vec<Schema>, CoreError> {
    let rows = client.query(include_str!("catalog.sql"), &[]).await?;
    let mut schemas = BTreeMap::<String, Vec<Relation>>::new();
    for row in &rows {
        let relations = schemas.entry(row.try_get("schema")?).or_default();
        // Schemas without relations, and relations without columns, yield a row of nulls.
        let Some(name) = row.try_get::<_, Option<String>>("relation")? else {
            continue;
        };
        // Rows are sorted, so the columns of a relation follow each other.
        if relations.last().is_none_or(|last| last.name != name) {
            relations.push(Relation {
                name,
                kind: relation_kind(row.try_get("kind")?),
                columns: Vec::new(),
            });
        }
        if let (Some(relation), Some(column)) = (relations.last_mut(), read_column(row)?) {
            relation.columns.push(column);
        }
    }
    Ok(schemas
        .into_iter()
        .map(|(name, relations)| Schema { name, relations })
        .collect())
}

fn read_column(row: &Row) -> Result<Option<Column>, CoreError> {
    let Some(name) = row.try_get("column")? else {
        return Ok(None);
    };
    Ok(Some(Column {
        name,
        data_type: row.try_get("data_type")?,
        nullable: row.try_get("nullable")?,
        primary_key: row.try_get("primary_key")?,
    }))
}

// Values of pg_class.relkind kept by catalog.sql.
fn relation_kind(code: &str) -> RelationKind {
    match code {
        "p" => RelationKind::PartitionedTable,
        "f" => RelationKind::ForeignTable,
        "v" => RelationKind::View,
        "m" => RelationKind::MaterializedView,
        _ => RelationKind::Table,
    }
}
