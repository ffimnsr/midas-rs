//! Deterministic SQL emission for seed plans.

use crate::seed::plan::{
  PlannedRow,
  PlannedTable,
  SeedPlan,
};
use crate::seed::reader::SeedDialect;
use crate::seed::schema::{
  SeedColumn,
  SeedSchema,
  SeedType,
};
use crate::seed::value::SeedValue;
use crate::{
  Error,
  Result,
};

/// One executable statement with an operator-facing label.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SqlStatement {
  /// Label such as `insert public.users batch 2`.
  pub label: String,
  /// Statement text without a trailing semicolon.
  pub sql: String,
}

impl SqlStatement {
  /// Render the statement with a trailing semicolon.
  pub fn to_sql(&self) -> String {
    format!("{};", self.sql)
  }
}

/// Build every statement for a plan.
pub fn statements(
  plan: &SeedPlan,
  schema: &SeedSchema,
  dialect: SeedDialect,
  batch_size: usize,
) -> Result<Vec<SqlStatement>> {
  if batch_size == 0 {
    return Err(Error::seed("seed batch size must be greater than zero"));
  }
  let mut statements = Vec::new();

  for table_name in &plan.reset {
    let table = schema.table(&table_name.qualified()).ok_or_else(|| {
      Error::seed(format!(
        "plan references unknown table `{}`",
        table_name.qualified()
      ))
    })?;
    statements.push(SqlStatement {
      label: format!("reset {}", table.qualified()),
      sql: format!(
        "delete from {}",
        crate::seed::reader::qualified_table(dialect, table)
      ),
    });
    for column in table.columns.values() {
      if !column.identity {
        continue;
      }
      match dialect {
        SeedDialect::Postgres => statements.push(SqlStatement {
          label: format!("reset sequence {}.{}", table.qualified(), column.name),
          sql: format!(
            "select setval(pg_get_serial_sequence({}, {}), 1, false)",
            quote_literal(&table.qualified()),
            quote_literal(&column.name)
          ),
        }),
        SeedDialect::Sqlite if column.autoincrement => statements.push(SqlStatement {
          label: format!("reset sequence {}", table.qualified()),
          sql: format!(
            "delete from sqlite_sequence where name = {}",
            quote_literal(&table.name.name)
          ),
        }),
        SeedDialect::Sqlite => {},
      }
    }
  }

  for planned in &plan.tables {
    if planned.rows.is_empty() {
      continue;
    }
    let table = schema.table(&planned.name.qualified()).ok_or_else(|| {
      Error::seed(format!(
        "plan references unknown table `{}`",
        planned.name.qualified()
      ))
    })?;
    emit_table(planned, table, dialect, batch_size, &mut statements)?;
  }

  for planned in &plan.tables {
    let table = schema.table(&planned.name.qualified()).ok_or_else(|| {
      Error::seed(format!(
        "plan references unknown table `{}`",
        planned.name.qualified()
      ))
    })?;
    sync_sequences(planned, table, dialect, &mut statements);
  }

  Ok(statements)
}

/// Join statements into one script.
pub fn render(statements: &[SqlStatement]) -> String {
  let mut sql = String::new();
  for statement in statements {
    sql.push_str(&statement.to_sql());
    sql.push('\n');
  }
  sql
}

fn emit_table(
  planned: &PlannedTable,
  table: &crate::seed::schema::SeedTable,
  dialect: SeedDialect,
  batch_size: usize,
  statements: &mut Vec<SqlStatement>,
) -> Result<()> {
  let mut batch: Vec<&PlannedRow> = Vec::new();
  let mut batch_columns: Vec<String> = Vec::new();
  let mut batch_index = 0usize;

  for row in &planned.rows {
    let columns = row_columns(table, row);
    if !batch.is_empty() && (columns != batch_columns || batch.len() >= batch_size) {
      statements.push(insert_statement(
        table,
        &batch_columns,
        &batch,
        dialect,
        batch_index,
      )?);
      batch.clear();
      batch_index += 1;
    }
    batch_columns = columns;
    batch.push(row);
  }
  if !batch.is_empty() {
    statements.push(insert_statement(
      table,
      &batch_columns,
      &batch,
      dialect,
      batch_index,
    )?);
  }
  Ok(())
}

fn row_columns(table: &crate::seed::schema::SeedTable, row: &PlannedRow) -> Vec<String> {
  table
    .columns
    .keys()
    .filter(|name| row.values.contains_key(*name))
    .cloned()
    .collect()
}

fn insert_statement(
  table: &crate::seed::schema::SeedTable,
  columns: &[String],
  rows: &[&PlannedRow],
  dialect: SeedDialect,
  batch_index: usize,
) -> Result<SqlStatement> {
  let qualified = crate::seed::reader::qualified_table(dialect, table);
  let label = format!("insert {} batch {}", table.qualified(), batch_index);
  if columns.is_empty() {
    let values = vec!["default values"; rows.len()].join("; ");
    return Ok(SqlStatement {
      label,
      sql: format!("insert into {qualified} {values}"),
    });
  }
  let mut column_types = Vec::with_capacity(columns.len());
  for name in columns {
    column_types.push(
      table
        .column(name)
        .ok_or_else(|| Error::seed(format!("table `{}` has no column `{name}`", table.qualified())))?,
    );
  }

  let override_identity =
    matches!(dialect, SeedDialect::Postgres) && column_types.iter().any(|column| column.identity_always);

  let mut tuples = Vec::with_capacity(rows.len());
  for row in rows {
    let mut values = Vec::with_capacity(columns.len());
    for (name, column) in columns.iter().zip(&column_types) {
      let value = row.values.get(name).ok_or_else(|| {
        Error::seed(format!(
          "row for `{}` is missing column `{name}`",
          table.qualified()
        ))
      })?;
      values.push(
        literal(dialect, column, value)
          .map_err(|error| Error::seed(format!("table `{}.{name}`: {error}", table.qualified())))?,
      );
    }
    tuples.push(format!("({})", values.join(", ")));
  }

  let column_list = columns
    .iter()
    .map(|name| crate::seed::reader::quote_ident(dialect, name))
    .collect::<Vec<_>>()
    .join(", ");
  let override_clause = if override_identity {
    " overriding system value"
  } else {
    ""
  };
  Ok(SqlStatement {
    label,
    sql: format!(
      "insert into {qualified} ({column_list}){override_clause} values {}",
      tuples.join(", ")
    ),
  })
}

fn sync_sequences(
  planned: &PlannedTable,
  table: &crate::seed::schema::SeedTable,
  dialect: SeedDialect,
  statements: &mut Vec<SqlStatement>,
) {
  for (column, maximum) in &planned.identity_max {
    let Some(metadata) = table.column(column) else {
      continue;
    };
    match dialect {
      SeedDialect::Postgres if metadata.identity => statements.push(SqlStatement {
        label: format!("sync sequence {}.{column}", table.qualified()),
        sql: format!(
          "select setval(pg_get_serial_sequence({}, {}), greatest({maximum}, 1), true)",
          quote_literal(&table.qualified()),
          quote_literal(column)
        ),
      }),
      SeedDialect::Sqlite if metadata.autoincrement => statements.push(SqlStatement {
        label: format!("sync sequence {}", table.qualified()),
        sql: format!(
          "update sqlite_sequence set seq = max(seq, {maximum}) where name = {}",
          quote_literal(&table.name.name)
        ),
      }),
      _ => {},
    }
  }
}

fn literal(dialect: SeedDialect, column: &SeedColumn, value: &SeedValue) -> Result<String> {
  if value.is_null() {
    if !column.nullable {
      return Err(Error::seed(format!(
        "non-null column `{}` cannot receive NULL",
        column.name
      )));
    }
    return Ok("null".to_string());
  }
  match dialect {
    SeedDialect::Postgres => postgres_literal(&column.ty, value),
    SeedDialect::Sqlite => sqlite_literal(&column.ty, value),
  }
}

fn postgres_literal(ty: &SeedType, value: &SeedValue) -> Result<String> {
  let text = match (ty, value) {
    (SeedType::Bool, SeedValue::Bool(value)) => {
      return Ok(if *value { "true" } else { "false" }.to_string());
    },
    (SeedType::Int, SeedValue::Int(value)) => return Ok(value.to_string()),
    (SeedType::Float, SeedValue::Float(value)) => return Ok(value.to_string()),
    (SeedType::Float, SeedValue::Int(value)) => return Ok(value.to_string()),
    (SeedType::Decimal { .. }, SeedValue::Decimal(value)) => {
      return Ok(format!("{}::numeric", quote_literal(value)));
    },
    (SeedType::Decimal { .. }, SeedValue::Int(value)) => {
      return Ok(format!("{}::numeric", quote_literal(&value.to_string())));
    },
    (SeedType::Decimal { .. }, SeedValue::Float(value)) => {
      return Ok(format!("{}::numeric", quote_literal(&value.to_string())));
    },
    (SeedType::Money, SeedValue::Decimal(value)) => {
      return Ok(format!("{}::money", quote_literal(value)));
    },
    (SeedType::Text { .. }, SeedValue::Text(value)) => value.as_str(),
    (SeedType::Text { .. }, SeedValue::Uuid(value)) => {
      return Ok(quote_literal(value));
    },
    (SeedType::Uuid, SeedValue::Uuid(value)) => {
      return Ok(format!("{}::uuid", quote_literal(value)));
    },
    (SeedType::Json { binary }, SeedValue::Json(value)) => {
      return Ok(format!(
        "{}::{}",
        quote_literal(&value.to_string()),
        if *binary { "jsonb" } else { "json" }
      ));
    },
    (SeedType::Bytes, SeedValue::Bytes(value)) => {
      return Ok(format!("decode({}, 'hex')", quote_literal(&hex::encode(value))));
    },
    (SeedType::Timestamp { with_time_zone }, SeedValue::Timestamp(value)) => {
      return Ok(format!(
        "{}::{}",
        quote_literal(value),
        if *with_time_zone {
          "timestamptz"
        } else {
          "timestamp"
        }
      ));
    },
    (SeedType::Date, SeedValue::Date(value)) => {
      return Ok(format!("{}::date", quote_literal(value)));
    },
    (SeedType::Time { with_time_zone }, SeedValue::Time(value)) => {
      return Ok(format!(
        "{}::{}",
        quote_literal(value),
        if *with_time_zone { "timetz" } else { "time" }
      ));
    },
    (SeedType::Inet, SeedValue::Text(value)) => {
      return Ok(format!("{}::inet", quote_literal(value)));
    },
    (SeedType::Cidr, SeedValue::Text(value)) => {
      return Ok(format!("{}::cidr", quote_literal(value)));
    },
    (SeedType::Macaddr, SeedValue::Text(value)) => {
      return Ok(format!("{}::macaddr", quote_literal(value)));
    },
    (SeedType::Macaddr8, SeedValue::Text(value)) => {
      return Ok(format!("{}::macaddr8", quote_literal(value)));
    },
    (SeedType::Xml, SeedValue::Text(value)) => {
      return Ok(format!("{}::xml", quote_literal(value)));
    },
    (SeedType::Bit { varying, length }, SeedValue::Text(value)) => {
      let mut type_name = if *varying {
        "bit varying".to_string()
      } else {
        "bit".to_string()
      };
      if let Some(length) = length {
        type_name.push_str(&format!("({length})"));
      }
      return Ok(format!("{}::{type_name}", quote_literal(value)));
    },
    (SeedType::Enum { .. }, SeedValue::Text(value)) => value.as_str(),
    (SeedType::Array(element), SeedValue::Array(values)) => {
      let items = values
        .iter()
        .map(|value| postgres_literal(element, value))
        .collect::<Result<Vec<_>>>()?;
      return Ok(format!(
        "array[{}]::{}[]",
        items.join(", "),
        pg_type_name(element)
      ));
    },
    (SeedType::Text { .. }, SeedValue::Int(value)) => {
      return Ok(quote_literal(&value.to_string()));
    },
    (SeedType::Text { .. }, SeedValue::Float(value)) => {
      return Ok(quote_literal(&value.to_string()));
    },
    (SeedType::Text { .. }, SeedValue::Decimal(value)) => return Ok(quote_literal(value)),
    _ => {
      return Err(type_mismatch(ty, value));
    },
  };
  Ok(quote_literal(text))
}

fn sqlite_literal(ty: &SeedType, value: &SeedValue) -> Result<String> {
  match (ty, value) {
    (SeedType::Bool, SeedValue::Bool(value)) => Ok(if *value { "1" } else { "0" }.to_string()),
    (SeedType::Int, SeedValue::Int(value)) => Ok(value.to_string()),
    (SeedType::Float, SeedValue::Float(value)) => Ok(value.to_string()),
    (SeedType::Float, SeedValue::Int(value)) => Ok(value.to_string()),
    (SeedType::Decimal { .. }, SeedValue::Decimal(value)) => Ok(value.clone()),
    (SeedType::Decimal { .. }, SeedValue::Int(value)) => Ok(value.to_string()),
    (SeedType::Decimal { .. }, SeedValue::Float(value)) => Ok(value.to_string()),
    (SeedType::Money, SeedValue::Decimal(value)) => Ok(value.clone()),
    (SeedType::Text { .. }, SeedValue::Text(value)) => Ok(quote_literal(value)),
    (SeedType::Text { .. }, SeedValue::Uuid(value)) => Ok(quote_literal(value)),
    (SeedType::Uuid, SeedValue::Uuid(value)) => Ok(quote_literal(value)),
    (SeedType::Json { .. }, SeedValue::Json(value)) => Ok(quote_literal(&value.to_string())),
    (SeedType::Bytes, SeedValue::Bytes(value)) => Ok(format!("X'{}'", hex::encode(value))),
    (SeedType::Timestamp { .. }, SeedValue::Timestamp(value)) => Ok(quote_literal(value)),
    (SeedType::Date, SeedValue::Date(value)) => Ok(quote_literal(value)),
    (SeedType::Time { .. }, SeedValue::Time(value)) => Ok(quote_literal(value)),
    (SeedType::Inet, SeedValue::Text(value))
    | (SeedType::Cidr, SeedValue::Text(value))
    | (SeedType::Macaddr, SeedValue::Text(value))
    | (SeedType::Macaddr8, SeedValue::Text(value))
    | (SeedType::Xml, SeedValue::Text(value))
    | (SeedType::Bit { .. }, SeedValue::Text(value))
    | (SeedType::Enum { .. }, SeedValue::Text(value)) => Ok(quote_literal(value)),
    (SeedType::Array(_), SeedValue::Array(values)) => {
      let items = values.iter().map(sqlite_json).collect::<Result<Vec<_>>>()?;
      Ok(quote_literal(&format!("[{}]", items.join(","))))
    },
    (SeedType::Text { .. }, SeedValue::Int(value)) => Ok(quote_literal(&value.to_string())),
    (SeedType::Text { .. }, SeedValue::Float(value)) => Ok(quote_literal(&value.to_string())),
    (SeedType::Text { .. }, SeedValue::Decimal(value)) => Ok(quote_literal(value)),
    _ => Err(type_mismatch(ty, value)),
  }
}

fn sqlite_json(value: &SeedValue) -> Result<String> {
  match value {
    SeedValue::Json(value) => Ok(value.to_string()),
    SeedValue::Text(value) => Ok(serde_json::Value::String(value.clone()).to_string()),
    SeedValue::Int(value) => Ok(value.to_string()),
    SeedValue::Float(value) => Ok(value.to_string()),
    SeedValue::Bool(value) => Ok(value.to_string()),
    SeedValue::Uuid(value) => Ok(serde_json::Value::String(value.clone()).to_string()),
    SeedValue::Timestamp(value) | SeedValue::Date(value) | SeedValue::Time(value) => {
      Ok(serde_json::Value::String(value.clone()).to_string())
    },
    SeedValue::Decimal(value) => Ok(value.clone()),
    SeedValue::Bytes(value) => Ok(serde_json::Value::String(hex::encode(value)).to_string()),
    SeedValue::Null => Ok("null".to_string()),
    SeedValue::Array(values) => {
      let items = values.iter().map(sqlite_json).collect::<Result<Vec<_>>>()?;
      Ok(format!("[{}]", items.join(",")))
    },
  }
}

fn type_mismatch(ty: &SeedType, value: &SeedValue) -> Error {
  Error::seed(format!(
    "value `{}` does not match column type `{}`",
    value.canonical(),
    ty.display_name()
  ))
}

fn pg_type_name(ty: &SeedType) -> String {
  match ty {
    SeedType::Bool => "boolean".to_string(),
    SeedType::Int => "bigint".to_string(),
    SeedType::Float => "double precision".to_string(),
    SeedType::Decimal { precision, scale } => match (precision, scale) {
      (Some(precision), Some(scale)) => format!("numeric({precision},{scale})"),
      (Some(precision), None) => format!("numeric({precision})"),
      _ => "numeric".to_string(),
    },
    SeedType::Money => "money".to_string(),
    SeedType::Text {
      max_len: Some(max_len),
    } => format!("varchar({max_len})"),
    SeedType::Text { max_len: None } => "text".to_string(),
    SeedType::Bytes => "bytea".to_string(),
    SeedType::Json { binary } => {
      if *binary {
        "jsonb".to_string()
      } else {
        "json".to_string()
      }
    },
    SeedType::Uuid => "uuid".to_string(),
    SeedType::Timestamp { with_time_zone } => {
      if *with_time_zone {
        "timestamptz".to_string()
      } else {
        "timestamp".to_string()
      }
    },
    SeedType::Date => "date".to_string(),
    SeedType::Time { with_time_zone } => {
      if *with_time_zone {
        "timetz".to_string()
      } else {
        "time".to_string()
      }
    },
    SeedType::Inet => "inet".to_string(),
    SeedType::Cidr => "cidr".to_string(),
    SeedType::Macaddr => "macaddr".to_string(),
    SeedType::Macaddr8 => "macaddr8".to_string(),
    SeedType::Xml => "xml".to_string(),
    SeedType::Bit { varying, length } => {
      let mut name = if *varying {
        "bit varying".to_string()
      } else {
        "bit".to_string()
      };
      if let Some(length) = length {
        name.push_str(&format!("({length})"));
      }
      name
    },
    SeedType::Enum { name, .. } => name
      .split('.')
      .map(|part| format!("\"{}\"", part.replace('"', "\"\"")))
      .collect::<Vec<_>>()
      .join("."),
    SeedType::Array(element) => format!("{}[]", pg_type_name(element)),
    SeedType::Unsupported { name } => name.clone(),
  }
}

fn quote_literal(value: &str) -> String {
  crate::sequel::dialect::quote_literal_with(value, '\'')
}

#[cfg(test)]
mod tests {
  use super::*;
  use crate::seed::plan::{
    PlannedRow,
    PlannedTable,
    RowMode,
    SeedPlan,
  };
  use crate::seed::schema::{
    SeedColumn,
    SeedTable,
    SeedTableName,
  };
  use indexmap::IndexMap;
  use std::collections::BTreeMap;

  fn table() -> SeedTable {
    let mut table = SeedTable::new(SeedTableName::new(Some("public".to_string()), "users"));
    table.columns.insert(
      "id".to_string(),
      SeedColumn {
        identity: true,
        identity_always: true,
        ..SeedColumn::required("id", SeedType::Int)
      },
    );
    table.columns.insert(
      "email".to_string(),
      SeedColumn::required("email", SeedType::Text { max_len: None }),
    );
    table.columns.insert(
      "active".to_string(),
      SeedColumn::required("active", SeedType::Bool),
    );
    table.columns.insert(
      "payload".to_string(),
      SeedColumn::required("payload", SeedType::Bytes),
    );
    table.primary_key.push("id".to_string());
    table
  }

  fn row(id: i64, email: &str, active: bool, bytes: &[u8]) -> PlannedRow {
    let mut values = IndexMap::new();
    values.insert("id".to_string(), SeedValue::Int(id));
    values.insert("email".to_string(), SeedValue::Text(email.to_string()));
    values.insert("active".to_string(), SeedValue::Bool(active));
    values.insert("payload".to_string(), SeedValue::Bytes(bytes.to_vec()));
    PlannedRow {
      values,
      omitted: Vec::new(),
    }
  }

  #[test]
  fn postgres_inserts_are_deterministic_and_escape_values() {
    let table = table();
    let mut schema = SeedSchema::default();
    schema.insert(table.clone());
    let plan = SeedPlan {
      tables: vec![PlannedTable {
        name: table.name.clone(),
        mode: RowMode::Rows,
        rows: vec![row(1, "it's", true, &[0xde, 0xad]), row(2, "b", false, &[])],
        identity_columns: vec!["id".to_string()],
        autoincrement_columns: Vec::new(),
        identity_max: [(("id".to_string()), 2)].into_iter().collect(),
      }],
      reset: vec![table.name.clone()],
      skipped: Vec::new(),
      total_rows: 2,
      warnings: Vec::new(),
    };
    let statements = build(&plan, &schema, SeedDialect::Postgres, 10).expect("statements");
    let first = render(&statements);
    let second = render(&build(&plan, &schema, SeedDialect::Postgres, 10).expect("again"));
    assert_eq!(first, second);
    assert!(first.contains("delete from \"public\".\"users\";"));
    assert!(first.contains("overriding system value"));
    assert!(first.contains("'it''s'"));
    assert!(first.contains("decode('dead', 'hex')"));
    assert!(first.contains("setval(pg_get_serial_sequence('public.users', 'id'), greatest(2, 1), true)"));
  }

  #[test]
  fn sqlite_inserts_use_plain_literals() {
    let table = table();
    let mut schema = SeedSchema::default();
    schema.insert(table.clone());
    let plan = SeedPlan {
      tables: vec![PlannedTable {
        name: table.name.clone(),
        mode: RowMode::Generated,
        rows: vec![row(1, "a", true, &[0xff])],
        identity_columns: Vec::new(),
        autoincrement_columns: Vec::new(),
        identity_max: BTreeMap::new(),
      }],
      reset: Vec::new(),
      skipped: Vec::new(),
      total_rows: 1,
      warnings: Vec::new(),
    };
    let sql = render(&build(&plan, &schema, SeedDialect::Sqlite, 10).expect("statements"));
    assert!(sql.contains("insert into \"users\""));
    assert!(sql.contains("X'ff'"));
    assert!(!sql.contains("overriding"));
  }

  fn build(
    plan: &SeedPlan,
    schema: &SeedSchema,
    dialect: SeedDialect,
    batch_size: usize,
  ) -> Result<Vec<SqlStatement>> {
    super::statements(plan, schema, dialect, batch_size)
  }
}
