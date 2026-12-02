//! Read-only database capabilities required by the seed planner.

use crate::seed::schema::{
  SeedColumn,
  SeedTable,
  SeedType,
};
use crate::seed::value::SeedValue;
use crate::{
  Error,
  Result,
};

/// Dialect-specific SQL rendering for metadata queries.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SeedDialect {
  /// Postgres and CockroachDB.
  Postgres,
  /// SQLite.
  Sqlite,
}

/// Read-only queries against an existing database.
pub trait SeedReader {
  /// Count rows in a table.
  fn count_rows(&mut self, table: &SeedTable) -> Result<u64>;

  /// Load existing key tuples in key order, bounded by `limit`.
  fn select_keys(
    &mut self,
    table: &SeedTable,
    columns: &[String],
    limit: usize,
  ) -> Result<Vec<Vec<SeedValue>>>;

  /// Load distinct existing key tuples in key order, bounded by `limit`.
  fn select_unique_values(
    &mut self,
    table: &SeedTable,
    columns: &[String],
    limit: usize,
  ) -> Result<Vec<Vec<SeedValue>>>;
}

/// Quote one identifier for a seed dialect.
pub fn quote_ident(dialect: SeedDialect, ident: &str) -> String {
  match dialect {
    SeedDialect::Postgres | SeedDialect::Sqlite => crate::sequel::dialect::quote_ident_with(ident, '"'),
  }
}

/// Render a qualified table name.
pub fn qualified_table(dialect: SeedDialect, table: &SeedTable) -> String {
  match (dialect, &table.name.schema) {
    (SeedDialect::Postgres, Some(schema)) => {
      format!(
        "{}.{}",
        quote_ident(dialect, schema),
        quote_ident(dialect, &table.name.name)
      )
    },
    _ => quote_ident(dialect, &table.name.name),
  }
}

/// Build a bounded count query.
pub fn count_sql(dialect: SeedDialect, table: &SeedTable) -> String {
  format!("select count(*) from {}", qualified_table(dialect, table))
}

/// Build a key query.
///
/// The expressions render values as canonical text so the planner can compare
/// typed values without depending on a driver's row decoding.
pub fn key_sql(
  dialect: SeedDialect,
  table: &SeedTable,
  columns: &[String],
  distinct: bool,
  limit: usize,
) -> Result<String> {
  if columns.is_empty() {
    return Err(Error::seed(format!(
      "table `{}` key selection requires at least one column",
      table.qualified()
    )));
  }
  let mut expressions = Vec::with_capacity(columns.len());
  for name in columns {
    let column = table.column(name).ok_or_else(|| {
      Error::seed(format!(
        "table `{}` has no column `{name}` for key selection",
        table.qualified()
      ))
    })?;
    expressions.push(key_expression(dialect, column));
  }
  let order = (1..=columns.len())
    .map(|index| index.to_string())
    .collect::<Vec<_>>()
    .join(", ");
  Ok(format!(
    "select {}{} from {} order by {order} limit {limit}",
    if distinct { "distinct " } else { "" },
    expressions.join(", "),
    qualified_table(dialect, table)
  ))
}

fn key_expression(dialect: SeedDialect, column: &SeedColumn) -> String {
  let ident = quote_ident(dialect, &column.name);
  match dialect {
    SeedDialect::Postgres => match &column.ty {
      SeedType::Bool => format!("case when {ident} then 'true' else 'false' end"),
      SeedType::Bytes => format!("encode({ident}, 'hex')"),
      SeedType::Timestamp { with_time_zone: true } => {
        format!("to_char({ident} at time zone 'UTC', 'YYYY-MM-DD\"T\"HH24:MI:SS.US') || 'Z'")
      },
      SeedType::Timestamp {
        with_time_zone: false,
      } => {
        format!("to_char({ident}, 'YYYY-MM-DD\"T\"HH24:MI:SS.US')")
      },
      SeedType::Date => format!("to_char({ident}, 'YYYY-MM-DD')"),
      SeedType::Time { .. } => format!("to_char({ident}, 'HH24:MI:SS.US')"),
      SeedType::Array(_) => format!("to_json({ident})::text"),
      _ => format!("{ident}::text"),
    },
    SeedDialect::Sqlite => match &column.ty {
      SeedType::Bool => format!("case when {ident} then 'true' else 'false' end"),
      SeedType::Bytes => format!("hex({ident})"),
      _ => format!("cast({ident} as text)"),
    },
  }
}

/// Parse one nullable key cell into a seed value.
pub fn parse_key_value(column: &SeedColumn, raw: Option<&str>) -> Result<SeedValue> {
  match raw {
    None => Ok(SeedValue::Null),
    Some(raw) => SeedValue::parse_db_text(&column.ty, raw).map_err(|error| {
      Error::seed(format!(
        "cannot read existing key column `{}`: {error}",
        column.name
      ))
    }),
  }
}

/// Build a row from already-fetched raw text cells.
pub fn parse_key_row(
  table: &SeedTable,
  columns: &[String],
  cells: &[Option<String>],
) -> Result<Vec<SeedValue>> {
  columns
    .iter()
    .zip(cells)
    .map(|(name, cell)| {
      let column = table
        .column(name)
        .ok_or_else(|| Error::seed(format!("table `{}` has no column `{name}`", table.qualified())))?;
      parse_key_value(column, cell.as_deref())
    })
    .collect()
}

#[cfg(test)]
mod tests {
  use super::*;
  use crate::seed::schema::{
    SeedColumn,
    SeedTable,
    SeedTableName,
    SeedType,
  };

  fn table() -> SeedTable {
    let mut table = SeedTable::new(SeedTableName::new(Some("app".to_string()), "users"));
    table
      .columns
      .insert("id".to_string(), SeedColumn::required("id", SeedType::Int));
    table.columns.insert(
      "email".to_string(),
      SeedColumn {
        nullable: true,
        ..SeedColumn::required("email", SeedType::Text { max_len: Some(90) })
      },
    );
    table
  }

  #[test]
  fn identifiers_are_quoted() {
    assert_eq!(quote_ident(SeedDialect::Postgres, "we\"ird"), "\"we\"\"ird\"");
    assert_eq!(
      qualified_table(SeedDialect::Postgres, &table()),
      "\"app\".\"users\""
    );
    let sqlite = SeedTable::new(SeedTableName::new(None, "users"));
    assert_eq!(qualified_table(SeedDialect::Sqlite, &sqlite), "\"users\"");
  }

  #[test]
  fn key_sql_orders_and_limits() {
    let sql = key_sql(
      SeedDialect::Postgres,
      &table(),
      &["id".to_string(), "email".to_string()],
      false,
      25,
    )
    .expect("sql");
    assert!(sql.contains("\"id\"::text"));
    assert!(sql.contains("order by 1, 2"));
    assert!(sql.ends_with("limit 25"));
    let distinct = key_sql(SeedDialect::Postgres, &table(), &["id".to_string()], true, 10).expect("sql");
    assert!(distinct.starts_with("select distinct "));
  }

  #[test]
  fn unknown_key_columns_are_rejected() {
    let error = key_sql(
      SeedDialect::Postgres,
      &table(),
      &["missing".to_string()],
      false,
      10,
    )
    .expect_err("missing");
    assert!(error.to_string().contains("app.users"));
    assert!(error.to_string().contains("missing"));
  }

  #[test]
  fn key_cells_parse_to_typed_values() {
    let table = table();
    let row = parse_key_row(
      &table,
      &["id".to_string(), "email".to_string()],
      &[Some("7".to_string()), None],
    )
    .expect("row");
    assert_eq!(row, vec![SeedValue::Int(7), SeedValue::Null]);
  }
}
