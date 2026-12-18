//! Structure of a database: schemas, relations and columns.

use std::{
    collections::{BTreeMap, HashMap},
    time::Duration,
};

use serde::Serialize;
use specta::Type;
use tokio_postgres::{Client, Row};

use crate::CoreError;

const LOAD_TIMEOUT: Duration = Duration::from_secs(30);

/// A schema and its relations, sorted by name.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct Schema {
    pub name: String,
    /// Position in the search path, or `None` when its relations must be qualified.
    pub search_rank: Option<i32>,
    pub relations: Vec<Relation>,
}

/// Anything that can be queried like a table.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct Relation {
    pub name: String,
    pub kind: RelationKind,
    /// In declaration order.
    pub columns: Vec<Column>,
    pub foreign_keys: Vec<ForeignKey>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct ForeignKey {
    pub columns: Vec<String>,
    pub target_schema: String,
    pub target_relation: String,
    /// Matches `columns`, position by position.
    pub target_columns: Vec<String>,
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

/// Lists the databases of the server the user may connect to, sorted by name.
///
/// # Errors
/// Fails when the connection is lost or the server does not answer in time.
pub async fn list_databases(client: &Client) -> Result<Vec<String>, CoreError> {
    let sql = "SELECT datname FROM pg_database
               WHERE datallowconn AND NOT datistemplate
                 AND has_database_privilege(datname, 'CONNECT')
               ORDER BY datname";
    let rows = tokio::time::timeout(LOAD_TIMEOUT, client.query(sql, &[]))
        .await
        .map_err(|_| CoreError::Timeout)??;
    rows.iter().map(|row| Ok(row.try_get(0)?)).collect()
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
    let mut foreign_keys = read_foreign_keys(client).await?;
    let rows = client.query(include_str!("catalog.sql"), &[]).await?;
    let mut schemas = BTreeMap::<String, Schema>::new();
    for row in &rows {
        let schema_name: String = row.try_get("schema")?;
        let search_rank = row.try_get("search_rank")?;
        let schema = schemas
            .entry(schema_name.clone())
            .or_insert_with(|| Schema {
                name: schema_name.clone(),
                search_rank,
                relations: Vec::new(),
            });
        let relations = &mut schema.relations;
        // Schemas without relations, and relations without columns, yield a row of nulls.
        let Some(name) = row.try_get::<_, Option<String>>("relation")? else {
            continue;
        };
        // Rows are sorted, so the columns of a relation follow each other.
        if relations.last().is_none_or(|last| last.name != name) {
            let key = (schema_name, name.clone());
            relations.push(Relation {
                name,
                kind: relation_kind(row.try_get("kind")?),
                columns: Vec::new(),
                foreign_keys: foreign_keys.remove(&key).unwrap_or_default(),
            });
        }
        if let (Some(relation), Some(column)) = (relations.last_mut(), read_column(row)?) {
            relation.columns.push(column);
        }
    }
    Ok(schemas.into_values().collect())
}

/// Foreign keys by schema and relation.
async fn read_foreign_keys(
    client: &Client,
) -> Result<HashMap<(String, String), Vec<ForeignKey>>, CoreError> {
    let rows = client.query(include_str!("foreign_keys.sql"), &[]).await?;
    let mut keys = HashMap::<_, Vec<_>>::new();
    for row in &rows {
        keys.entry((row.try_get("schema")?, row.try_get("relation")?))
            .or_default()
            .push(ForeignKey {
                columns: row.try_get("columns")?,
                target_schema: row.try_get("target_schema")?,
                target_relation: row.try_get("target_relation")?,
                target_columns: row.try_get("target_columns")?,
            });
    }
    Ok(keys)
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
