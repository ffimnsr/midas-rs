//! SQLite live metadata for seeding.
//!
//! Uses `sqlite_master` and `pragma_*` table-valued functions so no driver SQL
//! is duplicated from the migration backend. Only the `main` schema is
//! seedable, and internal tables are excluded.

use std::collections::BTreeMap;

use rusqlite::Connection;

use crate::config::Config;
use crate::seed::schema::{
  SeedColumn,
  SeedForeignKey,
  SeedSchema,
  SeedTable,
  SeedTableName,
  SeedType,
  SeedUnique,
};
use crate::{
  Error,
  Result,
};

/// Introspection output with non-fatal warnings.
#[derive(Debug, Clone)]
pub struct Output {
  /// Resolved metadata.
  pub schema: SeedSchema,
  /// Non-fatal findings.
  pub warnings: Vec<String>,
}

/// Introspect the configured SQLite database.
pub fn introspect(config: &Config) -> Result<Output> {
  let url = config.require_database_url()?;
  let mut backend = crate::sequel::sqlite::Sqlite::open_existing(config, url)?;
  introspect_connection(
    backend.raw_connection(),
    &config.metadata_table,
    &config.managed.schemas,
  )
}

/// Introspect an open connection.
pub fn introspect_connection(
  conn: &Connection,
  metadata_table: &str,
  managed_schemas: &[String],
) -> Result<Output> {
  if managed_schemas.is_empty() {
    return Err(Error::seed(
      "no managed schemas configured; add `[managed] schemas = [\"main\"]` to midas.toml",
    ));
  }
  if !managed_schemas.iter().any(|schema| schema == "main") {
    return Err(Error::seed(
      "SQLite only exposes the `main` schema; set `[managed] schemas = [\"main\"]` in midas.toml",
    ));
  }

  let mut warnings = Vec::new();
  let mut schema = SeedSchema::default();

  let mut statement = conn.prepare(
    "select name, sql from sqlite_master \
     where type = 'table' and name not like 'sqlite_%' order by name",
  )?;
  let tables = statement
    .query_map([], |row| {
      Ok((row.get::<_, String>(0)?, row.get::<_, Option<String>>(1)?))
    })?
    .collect::<rusqlite::Result<Vec<_>>>()?;

  for (name, ddl) in tables {
    if name == metadata_table || name == "_sqlx_migrations" {
      continue;
    }
    let autoincrement = ddl
      .as_deref()
      .is_some_and(|ddl| ddl.to_ascii_uppercase().contains("AUTOINCREMENT"));

    let mut table = SeedTable::new(SeedTableName::new(None, name.clone()));
    let mut pk: Vec<(i64, String)> = Vec::new();

    let mut columns = conn.prepare(
      "select cid, name, type, \"notnull\", dflt_value, pk, hidden \
       from pragma_table_xinfo(?1) order by cid",
    )?;
    let rows = columns
      .query_map([&name], |row| {
        Ok((
          row.get::<_, i64>(0)?,
          row.get::<_, String>(1)?,
          row.get::<_, String>(2)?,
          row.get::<_, i64>(3)?,
          row.get::<_, Option<String>>(4)?,
          row.get::<_, i64>(5)?,
          row.get::<_, i64>(6)?,
        ))
      })?
      .collect::<rusqlite::Result<Vec<_>>>()?;
    let column_count = rows.len();

    for (_, column_name, raw_type, not_null, default, pk_order, hidden) in rows {
      let generated = hidden >= 2;
      let identity = !generated
        && raw_type.eq_ignore_ascii_case("INTEGER")
        && pk_order == 1
        && column_count > 0
        && pk.len() < 2
        && rows_is_single_pk(conn, &name)?;
      table.columns.insert(
        column_name.clone(),
        SeedColumn {
          name: column_name.clone(),
          ty: map_type(&raw_type),
          nullable: not_null == 0 && pk_order == 0,
          has_default: default.is_some(),
          identity,
          identity_always: false,
          autoincrement: identity && autoincrement,
          identity_increment: 1,
          generated,
        },
      );
      if pk_order > 0 {
        pk.push((pk_order, column_name));
      }
    }

    pk.sort_by_key(|(order, _)| *order);
    table.primary_key = pk.into_iter().map(|(_, name)| name).collect();

    load_uniques(conn, &name, &mut table, &mut warnings)?;
    load_foreign_keys(conn, &name, &mut table)?;

    schema.insert(table);
  }

  Ok(Output { schema, warnings })
}

fn rows_is_single_pk(conn: &Connection, table: &str) -> Result<bool> {
  let count: i64 = conn.query_row(
    "select count(*) from pragma_table_xinfo(?1) where pk > 0",
    [table],
    |row| row.get(0),
  )?;
  Ok(count == 1)
}

fn load_uniques(
  conn: &Connection,
  table_name: &str,
  table: &mut SeedTable,
  warnings: &mut Vec<String>,
) -> Result<()> {
  let mut statement =
    conn.prepare("select name, \"unique\", origin, partial from pragma_index_list(?1) order by seq")?;
  let indexes = statement
    .query_map([table_name], |row| {
      Ok((
        row.get::<_, String>(0)?,
        row.get::<_, i64>(1)?,
        row.get::<_, String>(2)?,
        row.get::<_, i64>(3)?,
      ))
    })?
    .collect::<rusqlite::Result<Vec<_>>>()?;

  for (name, unique, origin, _partial) in indexes {
    if unique == 0 || origin == "pk" {
      continue;
    }
    let mut columns = conn.prepare("select name from pragma_index_info(?1) order by seqno")?;
    let names = columns
      .query_map([&name], |row| row.get::<_, Option<String>>(0))?
      .collect::<rusqlite::Result<Vec<_>>>()?;
    if names.iter().any(Option::is_none) {
      warnings.push(format!(
        "unique expression index `{name}` on `{table_name}` cannot be planned by column value; database validation applies"
      ));
      continue;
    }
    table.uniques.push(SeedUnique {
      name: name.clone(),
      columns: names.into_iter().flatten().collect(),
      nulls_not_distinct: false,
    });
  }
  Ok(())
}

fn load_foreign_keys(conn: &Connection, table_name: &str, table: &mut SeedTable) -> Result<()> {
  let mut statement = conn.prepare(
    "select id, seq, \"table\", \"from\", \"to\", on_update, on_delete, \"match\" \
     from pragma_foreign_key_list(?1) order by id, seq",
  )?;
  let rows = statement
    .query_map([table_name], |row| {
      Ok((
        row.get::<_, i64>(0)?,
        row.get::<_, i64>(1)?,
        row.get::<_, String>(2)?,
        row.get::<_, String>(3)?,
        row.get::<_, Option<String>>(4)?,
        row.get::<_, String>(5)?,
        row.get::<_, String>(6)?,
        row.get::<_, String>(7)?,
      ))
    })?
    .collect::<rusqlite::Result<Vec<_>>>()?;

  type ForeignKeyRow = (i64, String, String, Option<String>, String, String, String);
  let mut grouped: BTreeMap<i64, Vec<ForeignKeyRow>> = BTreeMap::new();
  for (id, seq, target, from, to, on_update, on_delete, match_type) in rows {
    grouped
      .entry(id)
      .or_default()
      .push((seq, target, from, to, on_update, on_delete, match_type));
  }

  for (id, mut group) in grouped {
    group.sort_by_key(|(seq, ..)| *seq);
    let target_name = group
      .first()
      .map(|(_, target, ..)| target.clone())
      .unwrap_or_default();
    let target_columns: Vec<String> = group.iter().filter_map(|(_, _, _, to, ..)| to.clone()).collect();
    let target_columns = if target_columns.len() == group.len() {
      target_columns
    } else {
      primary_key(conn, &target_name)?
    };
    table.foreign_keys.push(SeedForeignKey {
      name: format!("{table_name}_fkey_{id}"),
      columns: group.iter().map(|(_, _, from, ..)| from.clone()).collect(),
      target: SeedTableName::new(None, target_name),
      target_columns,
      on_delete: group
        .first()
        .map(|(_, _, _, _, _, on_delete, _)| on_delete.to_ascii_uppercase())
        .filter(|action| !action.is_empty() && action != "NO ACTION"),
    });
  }
  Ok(())
}

fn primary_key(conn: &Connection, table: &str) -> Result<Vec<String>> {
  let mut statement = conn.prepare("select name from pragma_table_xinfo(?1) where pk > 0 order by pk")?;
  let names = statement
    .query_map([table], |row| row.get::<_, String>(0))?
    .collect::<rusqlite::Result<Vec<_>>>()?;
  Ok(names)
}

fn map_type(raw: &str) -> SeedType {
  let upper = raw.trim().to_ascii_uppercase();
  if upper.contains("INT") {
    SeedType::Int
  } else if upper.contains("CHAR") || upper.contains("CLOB") || upper.contains("TEXT") {
    SeedType::Text { max_len: None }
  } else if upper.contains("BLOB") {
    SeedType::Bytes
  } else if upper.contains("REAL") || upper.contains("FLOA") || upper.contains("DOUB") {
    SeedType::Float
  } else if upper.contains("BOOL") {
    SeedType::Bool
  } else if upper.contains("TIMESTAMP") || upper.contains("DATETIME") {
    SeedType::Timestamp {
      with_time_zone: false,
    }
  } else if upper.contains("DATE") {
    SeedType::Date
  } else if upper.contains("TIME") {
    SeedType::Time {
      with_time_zone: false,
    }
  } else if upper.contains("UUID") {
    SeedType::Uuid
  } else if upper.contains("JSON") {
    SeedType::Json { binary: false }
  } else if upper.contains("DECIMAL") || upper.contains("NUMERIC") || upper.contains("MONEY") {
    SeedType::Decimal {
      precision: None,
      scale: None,
    }
  } else {
    SeedType::Text { max_len: None }
  }
}

#[cfg(test)]
mod tests {
  use super::*;

  fn connection() -> Connection {
    let conn = Connection::open_in_memory().expect("memory");
    conn
      .execute_batch(
        "create table orgs (
           id integer primary key autoincrement,
           name text not null
         );
         create table users (
           id integer primary key,
           org_id integer not null references orgs(id) on delete cascade,
           email text not null,
           score real,
           blob_data blob,
           inserted_at text
         );
         create unique index users_email_idx on users(email);",
      )
      .expect("ddl");
    conn
  }

  #[test]
  fn introspects_tables_columns_keys_and_foreign_keys() {
    let conn = connection();
    let output =
      introspect_connection(&conn, "__schema_migrations", &["main".to_string()]).expect("introspect");
    let orgs = output.schema.table("orgs").expect("orgs");
    assert_eq!(orgs.primary_key, vec!["id".to_string()]);
    let id = orgs.column("id").expect("id");
    assert!(id.identity);
    assert!(id.autoincrement);
    assert_eq!(id.ty, SeedType::Int);

    let users = output.schema.table("users").expect("users");
    let org_id = users.column("org_id").expect("org_id");
    assert!(!org_id.nullable);
    assert_eq!(users.foreign_keys.len(), 1);
    let foreign_key = &users.foreign_keys[0];
    assert_eq!(foreign_key.target.qualified(), "orgs");
    assert_eq!(foreign_key.target_columns, vec!["id".to_string()]);
    assert_eq!(foreign_key.on_delete.as_deref(), Some("CASCADE"));
    assert!(users
      .uniques
      .iter()
      .any(|unique| unique.name == "users_email_idx" && unique.columns == vec!["email".to_string()]));
    assert_eq!(users.column("score").expect("score").ty, SeedType::Float);
    assert_eq!(users.column("blob_data").expect("blob").ty, SeedType::Bytes);
  }

  #[test]
  fn metadata_tables_are_excluded() {
    let conn = connection();
    let output = introspect_connection(&conn, "orgs", &["main".to_string()]).expect("introspect");
    assert!(output.schema.table("orgs").is_none());
    assert!(output.schema.table("users").is_some());
  }

  #[test]
  fn unique_expression_indexes_warn() {
    let conn = connection();
    conn
      .execute_batch("create unique index users_lower_email_idx on users(lower(email));")
      .expect("ddl");
    let output =
      introspect_connection(&conn, "__schema_migrations", &["main".to_string()]).expect("introspect");
    assert!(
      output
        .warnings
        .iter()
        .any(|warning| warning.contains("unique expression index")),
      "{:?}",
      output.warnings
    );
  }

  #[test]
  fn managed_schemas_are_enforced() {
    let conn = connection();
    assert!(introspect_connection(&conn, "__m", &[]).is_err());
    assert!(introspect_connection(&conn, "__m", &["public".to_string()]).is_err());
  }

  #[test]
  fn sqlite_affinities_map_to_seed_types() {
    for (raw, expected) in [
      ("INTEGER", SeedType::Int),
      ("VARCHAR(20)", SeedType::Text { max_len: None }),
      ("TEXT", SeedType::Text { max_len: None }),
      ("BLOB", SeedType::Bytes),
      ("REAL", SeedType::Float),
      ("BOOLEAN", SeedType::Bool),
      ("DATE", SeedType::Date),
      (
        "TIMESTAMP",
        SeedType::Timestamp {
          with_time_zone: false,
        },
      ),
      ("JSON", SeedType::Json { binary: false }),
      (
        "DECIMAL(10,2)",
        SeedType::Decimal {
          precision: None,
          scale: None,
        },
      ),
    ] {
      assert_eq!(map_type(raw), expected, "`{raw}`");
    }
  }
}
