//! Dialect-neutral metadata consumed by the seed planner and generator.
//!
//! The model is intentionally small: it only carries what deterministic row
//! generation needs. It is built either from the schema IR (offline planning)
//! or from live introspection, never from hardcoded knowledge.

use std::collections::BTreeSet;

use indexmap::IndexMap;

use crate::{
  Error,
  Result,
};

/// A fully qualified table reference used by seed metadata.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct SeedTableName {
  /// Optional schema name. SQLite uses `None`.
  pub schema: Option<String>,
  /// Physical table name.
  pub name: String,
}

impl SeedTableName {
  /// Build a table reference.
  pub fn new(schema: Option<String>, name: impl Into<String>) -> Self {
    Self {
      schema,
      name: name.into(),
    }
  }

  /// Parse `schema.table` or a plain name.
  pub fn parse(raw: &str) -> Self {
    match raw.split_once('.') {
      Some((schema, name)) => Self::new(Some(schema.to_string()), name),
      None => Self::new(None, raw),
    }
  }

  /// Fully qualified display name.
  pub fn qualified(&self) -> String {
    match &self.schema {
      Some(schema) => format!("{schema}.{}", self.name),
      None => self.name.clone(),
    }
  }
}

impl std::fmt::Display for SeedTableName {
  fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
    formatter.write_str(&self.qualified())
  }
}

/// Resolved column type used by the generator.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SeedType {
  /// Boolean.
  Bool,
  /// Integer values of any width.
  Int,
  /// Floating-point values.
  Float,
  /// Exact decimal values.
  Decimal {
    /// Optional precision.
    precision: Option<u32>,
    /// Optional scale.
    scale: Option<u32>,
  },
  /// Text values with an optional maximum length.
  Text {
    /// Maximum character length.
    max_len: Option<u32>,
  },
  /// Binary values.
  Bytes,
  /// JSON or JSONB values.
  Json {
    /// Whether the column is `jsonb`.
    binary: bool,
  },
  /// UUID values.
  Uuid,
  /// Timestamp values.
  Timestamp {
    /// Whether the type carries a time zone.
    with_time_zone: bool,
  },
  /// Date values.
  Date,
  /// Time values.
  Time {
    /// Whether the type carries a time zone.
    with_time_zone: bool,
  },
  /// `inet` values.
  Inet,
  /// `cidr` values.
  Cidr,
  /// `macaddr` values.
  Macaddr,
  /// `macaddr8` values.
  Macaddr8,
  /// XML values.
  Xml,
  /// Bit strings.
  Bit {
    /// Whether the length varies.
    varying: bool,
    /// Optional maximum length.
    length: Option<u32>,
  },
  /// Money values rendered as decimals.
  Money,
  /// Enum with its declared values.
  Enum {
    /// Type name for diagnostics.
    name: String,
    /// Allowed values in declaration order.
    values: Vec<String>,
  },
  /// Array of another supported type.
  Array(Box<SeedType>),
  /// A type the v1 generator cannot produce.
  Unsupported {
    /// Type name for diagnostics.
    name: String,
  },
}

impl SeedType {
  /// Whether the generator can produce values for this type.
  pub fn is_supported(&self) -> bool {
    match self {
      Self::Enum { .. } => true,
      Self::Array(element) => element.is_supported(),
      Self::Unsupported { .. } => false,
      _ => true,
    }
  }

  /// Human-readable type name for diagnostics.
  pub fn display_name(&self) -> String {
    match self {
      Self::Bool => "boolean".to_string(),
      Self::Int => "integer".to_string(),
      Self::Float => "float".to_string(),
      Self::Decimal { .. } => "numeric".to_string(),
      Self::Text { .. } => "text".to_string(),
      Self::Bytes => "bytea".to_string(),
      Self::Json { .. } => "json".to_string(),
      Self::Uuid => "uuid".to_string(),
      Self::Timestamp { .. } => "timestamp".to_string(),
      Self::Date => "date".to_string(),
      Self::Time { .. } => "time".to_string(),
      Self::Inet => "inet".to_string(),
      Self::Cidr => "cidr".to_string(),
      Self::Macaddr => "macaddr".to_string(),
      Self::Macaddr8 => "macaddr8".to_string(),
      Self::Xml => "xml".to_string(),
      Self::Bit { .. } => "bit".to_string(),
      Self::Money => "money".to_string(),
      Self::Enum { name, .. } => format!("enum {name}"),
      Self::Array(element) => format!("{}[]", element.display_name()),
      Self::Unsupported { name } => name.clone(),
    }
  }
}

/// A column available for seeding.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SeedColumn {
  /// Physical column name.
  pub name: String,
  /// Resolved type.
  pub ty: SeedType,
  /// Whether the column accepts NULL.
  pub nullable: bool,
  /// Whether the column has a database default.
  pub has_default: bool,
  /// Whether the database assigns the value (identity, serial, autoincrement).
  pub identity: bool,
  /// Whether identity is `GENERATED ALWAYS`.
  pub identity_always: bool,
  /// Whether SQLite uses `AUTOINCREMENT` for this column.
  pub autoincrement: bool,
  /// Identity increment, used for deterministic sequence materialization.
  pub identity_increment: i64,
  /// Whether the column is generated.
  pub generated: bool,
}

impl SeedColumn {
  /// Build a plain required column.
  pub fn required(name: impl Into<String>, ty: SeedType) -> Self {
    Self {
      name: name.into(),
      ty,
      nullable: false,
      has_default: false,
      identity: false,
      identity_always: false,
      autoincrement: false,
      identity_increment: 1,
      generated: false,
    }
  }
}

/// A unique column group that the planner must respect.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SeedUnique {
  /// Constraint or index name.
  pub name: String,
  /// Columns in order.
  pub columns: Vec<String>,
  /// Whether NULL values collide (`NULLS NOT DISTINCT`).
  pub nulls_not_distinct: bool,
}

/// A foreign-key constraint.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SeedForeignKey {
  /// Constraint name.
  pub name: String,
  /// Local columns in order.
  pub columns: Vec<String>,
  /// Target table.
  pub target: SeedTableName,
  /// Target columns in order.
  pub target_columns: Vec<String>,
  /// `ON DELETE` action when declared.
  pub on_delete: Option<String>,
}

impl SeedForeignKey {
  /// Whether the `ON DELETE` action clears the reference.
  pub fn clears_on_delete(&self) -> bool {
    self
      .on_delete
      .as_deref()
      .is_some_and(|action| action.eq_ignore_ascii_case("set null"))
  }

  /// Whether every local column is nullable in the given table.
  pub fn is_nullable(&self, table: &SeedTable) -> bool {
    self
      .columns
      .iter()
      .all(|name| table.columns.get(name).is_some_and(|column| column.nullable))
  }
}

/// A table available for seeding.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SeedTable {
  /// Qualified name.
  pub name: SeedTableName,
  /// Columns in physical order.
  pub columns: IndexMap<String, SeedColumn>,
  /// Primary-key columns in order.
  pub primary_key: Vec<String>,
  /// Unique groups.
  pub uniques: Vec<SeedUnique>,
  /// Foreign keys.
  pub foreign_keys: Vec<SeedForeignKey>,
}

impl SeedTable {
  /// Build an empty table.
  pub fn new(name: SeedTableName) -> Self {
    Self {
      name,
      columns: IndexMap::new(),
      primary_key: Vec::new(),
      uniques: Vec::new(),
      foreign_keys: Vec::new(),
    }
  }

  /// Qualified display name.
  pub fn qualified(&self) -> String {
    self.name.qualified()
  }

  /// Access a column by physical name.
  pub fn column(&self, name: &str) -> Option<&SeedColumn> {
    self.columns.get(name)
  }

  /// Every unique key group including the primary key.
  pub fn key_groups(&self) -> Vec<(String, Vec<String>, bool)> {
    let mut groups = Vec::new();
    if !self.primary_key.is_empty() {
      groups.push(("primary key".to_string(), self.primary_key.clone(), true));
    }
    for unique in &self.uniques {
      groups.push((
        unique.name.clone(),
        unique.columns.clone(),
        unique.nulls_not_distinct,
      ));
    }
    groups
  }

  /// Columns that must be materialized explicitly because a child references
  /// them. Empty groups are ignored.
  pub fn referenced_groups(&self, children: &[SeedForeignKey]) -> Vec<Vec<String>> {
    let mut groups: Vec<Vec<String>> = Vec::new();
    for foreign_key in children {
      if foreign_key.target.name == self.name.name
        && foreign_key.target.schema == self.name.schema
        && !foreign_key.target_columns.is_empty()
        && !groups.contains(&foreign_key.target_columns)
      {
        groups.push(foreign_key.target_columns.clone());
      }
    }
    groups
  }
}

/// All seedable tables in a schema.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SeedSchema {
  /// Tables keyed by qualified display name, in deterministic order.
  pub tables: IndexMap<String, SeedTable>,
}

impl SeedSchema {
  /// Insert or replace a table.
  pub fn insert(&mut self, table: SeedTable) {
    self.tables.insert(table.qualified(), table);
  }

  /// Look up a table by qualified name.
  pub fn table(&self, qualified: &str) -> Option<&SeedTable> {
    if let Some(table) = self.tables.get(qualified) {
      return Some(table);
    }
    // SQLite tables have no schema; accept a `main.` qualifier and vice versa.
    let requested = SeedTableName::parse(qualified);
    self.tables.values().find(|table| {
      table.name.name == requested.name
        && (table.name.schema == requested.schema || table.name.schema.is_none())
    })
  }

  /// Find the table that owns a foreign-key target.
  pub fn target_table(&self, foreign_key: &SeedForeignKey) -> Result<&SeedTable> {
    let qualified = foreign_key.target.qualified();
    self.tables.get(&qualified).ok_or_else(|| {
      Error::seed(format!(
        "foreign key `{}` targets unknown table `{qualified}`",
        foreign_key.name
      ))
    })
  }

  /// Resolve a seed-file table spelling against the default schema.
  pub fn resolve_name(&self, raw: &str, default_schema: Option<&str>) -> Result<SeedTableName> {
    if raw.contains('.') {
      let parsed = SeedTableName::parse(raw);
      if let Some(table) = self.table(&parsed.qualified()) {
        return Ok(table.name.clone());
      }
      return Ok(parsed);
    }
    if let Some(default_schema) = default_schema {
      if let Some(table) = self
        .tables
        .values()
        .find(|table| table.name.name == raw && table.name.schema.as_deref() == Some(default_schema))
      {
        return Ok(table.name.clone());
      }
      // SQLite and other schema-less backends.
      if let Some(table) = self
        .tables
        .values()
        .find(|table| table.name.name == raw && table.name.schema.is_none())
      {
        return Ok(table.name.clone());
      }
      return Ok(SeedTableName::new(Some(default_schema.to_string()), raw));
    }
    if let Some(table) = self.tables.values().find(|table| table.name.name == raw) {
      return Ok(table.name.clone());
    }
    Err(Error::seed(format!(
      "table `{raw}` is unqualified and no default schema is configured"
    )))
  }

  /// Names of every column used by at least one foreign key on any table.
  pub fn referenced_tables(&self) -> BTreeSet<String> {
    self
      .tables
      .values()
      .flat_map(|table| table.foreign_keys.iter())
      .filter(|foreign_key| {
        !foreign_key.target_columns.is_empty()
          && table_has_columns(self, &foreign_key.target, &foreign_key.target_columns)
      })
      .map(|foreign_key| foreign_key.target.qualified())
      .collect()
  }
}

fn table_has_columns(schema: &SeedSchema, target: &SeedTableName, columns: &[String]) -> bool {
  schema
    .table(&target.qualified())
    .is_some_and(|table| columns.iter().all(|column| table.columns.contains_key(column)))
}

/// Validate that a type can be generated, naming the table, column, and type.
pub fn ensure_supported(table: &SeedTable, column: &SeedColumn) -> Result<()> {
  if column.generated {
    return Ok(());
  }
  if column.ty.is_supported() {
    return Ok(());
  }
  Err(Error::seed(format!(
    "column `{}.{}` uses unsupported type `{}`",
    table.qualified(),
    column.name,
    column.ty.display_name()
  )))
}

#[cfg(test)]
mod tests {
  use super::*;

  fn table(name: &str) -> SeedTable {
    let mut table = SeedTable::new(SeedTableName::new(Some("public".to_string()), name));
    table.columns.insert(
      "id".to_string(),
      SeedColumn {
        identity: true,
        ..SeedColumn::required("id", SeedType::Int)
      },
    );
    table.primary_key.push("id".to_string());
    table
  }

  #[test]
  fn table_names_render_and_parse() {
    let name = SeedTableName::parse("app.users");
    assert_eq!(name.schema.as_deref(), Some("app"));
    assert_eq!(name.qualified(), "app.users");
    assert_eq!(SeedTableName::parse("users").qualified(), "users");
  }

  #[test]
  fn resolve_name_uses_the_default_schema() {
    let mut schema = SeedSchema::default();
    schema.insert(table("users"));
    let resolved = schema.resolve_name("users", Some("public")).expect("resolved");
    assert_eq!(resolved.qualified(), "public.users");
    let qualified = schema.resolve_name("app.users", None).expect("resolved");
    assert_eq!(qualified.qualified(), "app.users");
    assert!(schema.resolve_name("missing", Some("public")).is_ok());
    assert!(schema.resolve_name("missing", None).is_err());
  }

  #[test]
  fn referenced_groups_include_foreign_keys() {
    let mut schema = SeedSchema::default();
    schema.insert(table("orgs"));
    let mut child = SeedTable::new(SeedTableName::new(Some("public".to_string()), "users"));
    child.columns.insert(
      "org_id".to_string(),
      SeedColumn::required("org_id", SeedType::Int),
    );
    child.foreign_keys.push(SeedForeignKey {
      name: "users_org_id_fkey".to_string(),
      columns: vec!["org_id".to_string()],
      target: SeedTableName::new(Some("public".to_string()), "orgs"),
      target_columns: vec!["id".to_string()],
      on_delete: None,
    });
    schema.insert(child);

    let orgs = schema.table("public.orgs").expect("table");
    let children = vec![schema
      .table("public.users")
      .expect("child")
      .foreign_keys
      .first()
      .expect("fk")
      .clone()];
    assert_eq!(orgs.referenced_groups(&children), vec![vec!["id".to_string()]]);
    assert!(schema.referenced_tables().contains("public.orgs"));
  }

  #[test]
  fn unsupported_types_are_rejected_with_context() {
    let table = table("users");
    let column = SeedColumn::required(
      "payload",
      SeedType::Unsupported {
        name: "tsvector".to_string(),
      },
    );
    let error = ensure_supported(&table, &column).expect_err("unsupported");
    assert!(error.to_string().contains("public.users"));
    assert!(error.to_string().contains("payload"));
    assert!(error.to_string().contains("tsvector"));
  }

  #[test]
  fn generated_columns_skip_support_checks() {
    let table = table("users");
    let column = SeedColumn {
      generated: true,
      ty: SeedType::Unsupported {
        name: "range".to_string(),
      },
      ..SeedColumn::required("span", SeedType::Int)
    };
    assert!(ensure_supported(&table, &column).is_ok());
  }
}
