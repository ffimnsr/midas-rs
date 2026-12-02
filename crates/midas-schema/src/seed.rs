//! Convert the resolved schema IR into dialect-neutral seed metadata.
//!
//! Only managed schemas are included. Views, partitions, metadata tables, and
//! unsupported types are handled explicitly so `faker`/`setup` never invent
//! data for objects the seed engine cannot represent.

use std::collections::BTreeSet;

use midas::seed::schema::{
  SeedColumn,
  SeedForeignKey,
  SeedSchema,
  SeedTable,
  SeedTableName,
  SeedType,
  SeedUnique,
};
use midas::{
  Error,
  Result,
};

use crate::schema::ir;
use crate::schema::ir::values::DefaultValue;
use crate::schema::types::{
  BuiltinType,
  PgType,
  TypeBase,
};

/// Conversion output with non-fatal warnings.
#[derive(Debug, Clone)]
pub struct Output {
  /// Resolved seed metadata.
  pub schema: SeedSchema,
  /// Non-fatal findings such as unique expression indexes.
  pub warnings: Vec<String>,
}

/// Build seed metadata from a schema IR.
pub fn from_ir(
  schema: &ir::Schema,
  managed_schemas: &[String],
  default_schema: Option<&str>,
  metadata_table: Option<&str>,
) -> Result<Output> {
  if managed_schemas.is_empty() {
    return Err(Error::seed(
      "no managed schemas configured; add `[managed] schemas = [\"public\"]` to midas.toml",
    ));
  }

  let mut output = Output {
    schema: SeedSchema::default(),
    warnings: Vec::new(),
  };
  for table in schema.tables.values() {
    let schema_name = table
      .name
      .schema
      .clone()
      .or_else(|| default_schema.map(ToString::to_string))
      .unwrap_or_else(|| schema.project.default_schema.clone());
    if !managed_schemas.iter().any(|managed| managed == &schema_name) {
      continue;
    }
    if is_ignored(schema, &schema_name, &table.name.name) {
      continue;
    }
    if is_metadata_table(&table.name.name, metadata_table) {
      continue;
    }
    output
      .schema
      .insert(convert_table(schema, table, &mut output.warnings)?);
  }

  Ok(output)
}

fn convert_table(schema: &ir::Schema, table: &ir::Table, warnings: &mut Vec<String>) -> Result<SeedTable> {
  let name = SeedTableName {
    schema: table.name.schema.clone(),
    name: table.name.name.clone(),
  };
  let mut seed = SeedTable::new(name);

  for column in table.columns.values() {
    let ty = map_type(schema, table, &column.ty)?;
    let serial = matches!(
      &column.default,
      Some(DefaultValue::Expr(expr)) if expr.as_str().contains("nextval(")
    );
    let identity = column.identity.is_some() || serial;
    seed.columns.insert(
      column.name.clone(),
      SeedColumn {
        name: column.name.clone(),
        ty,
        nullable: column.nullable,
        has_default: column.default.is_some(),
        identity,
        identity_always: column.identity.as_ref().is_some_and(|identity| identity.always),
        autoincrement: false,
        identity_increment: column
          .identity
          .as_ref()
          .and_then(|identity| identity.increment)
          .unwrap_or(1),
        generated: column.generated.is_some(),
      },
    );
  }

  seed.primary_key = table.primary_key.clone().unwrap_or_default();

  for constraint in &table.constraints {
    match constraint.kind {
      ir::ConstraintType::Unique => {
        if !constraint.columns.is_empty() {
          seed.uniques.push(SeedUnique {
            name: constraint.name.clone(),
            columns: constraint.columns.clone(),
            nulls_not_distinct: constraint.nulls_not_distinct,
          });
        }
      },
      ir::ConstraintType::ForeignKey => {
        if let Some(reference) = &constraint.references {
          seed.foreign_keys.push(SeedForeignKey {
            name: constraint.name.clone(),
            columns: constraint.columns.clone(),
            target: SeedTableName {
              schema: reference.table.schema.clone(),
              name: reference.table.name.clone(),
            },
            target_columns: reference.columns.clone(),
            on_delete: constraint.on_delete.clone(),
          });
        }
      },
      _ => {},
    }
  }

  for index in &table.indexes {
    if !index.unique {
      continue;
    }
    let columns: Vec<Option<String>> = index
      .columns
      .iter()
      .map(|element| element.column.clone())
      .collect();
    if columns.iter().any(Option::is_none) {
      warnings.push(format!(
        "unique expression index `{}` on `{}` cannot be planned by column value; database validation applies",
        index.name.display_name(),
        table.name.display_name()
      ));
      continue;
    }
    seed.uniques.push(SeedUnique {
      name: index.name.display_name(),
      columns: columns.into_iter().flatten().collect(),
      nulls_not_distinct: index.nulls_not_distinct,
    });
  }

  Ok(seed)
}

fn is_metadata_table(name: &str, metadata_table: Option<&str>) -> bool {
  name == "__schema_migrations"
    || name == "_sqlx_migrations"
    || metadata_table.is_some_and(|metadata| metadata == name)
}

fn is_ignored(schema: &ir::Schema, schema_name: &str, table_name: &str) -> bool {
  schema.ignores.iter().any(|ignore| {
    let object_matches = ignore.object.is_empty()
      || ignore.object.eq_ignore_ascii_case("table")
      || ignore.object.eq_ignore_ascii_case("tables");
    let schema_matches = ignore
      .schema
      .as_deref()
      .is_none_or(|pattern| pattern == schema_name);
    object_matches && schema_matches && glob_match(&ignore.name, table_name)
  })
}

fn glob_match(pattern: &str, value: &str) -> bool {
  let pattern: Vec<char> = pattern.chars().collect();
  let value: Vec<char> = value.chars().collect();
  let mut pattern_index = 0;
  let mut value_index = 0;
  let mut star: Option<usize> = None;
  let mut star_value = 0;
  while value_index < value.len() {
    if pattern_index < pattern.len()
      && (pattern[pattern_index] == '?' || pattern[pattern_index] == value[value_index])
    {
      pattern_index += 1;
      value_index += 1;
    } else if pattern_index < pattern.len() && pattern[pattern_index] == '*' {
      star = Some(pattern_index);
      star_value = value_index;
      pattern_index += 1;
    } else if let Some(star_index) = star {
      pattern_index = star_index + 1;
      star_value += 1;
      value_index = star_value;
    } else {
      return false;
    }
  }
  while pattern_index < pattern.len() && pattern[pattern_index] == '*' {
    pattern_index += 1;
  }
  pattern_index == pattern.len()
}

fn map_type(schema: &ir::Schema, table: &ir::Table, ty: &PgType) -> Result<SeedType> {
  let base = map_base(
    schema,
    table.name.schema.as_deref(),
    &ty.base,
    &mut BTreeSet::new(),
  )?;
  if ty.array {
    Ok(SeedType::Array(Box::new(base)))
  } else {
    Ok(base)
  }
}

fn map_base(
  schema: &ir::Schema,
  table_schema: Option<&str>,
  base: &TypeBase,
  visiting: &mut BTreeSet<String>,
) -> Result<SeedType> {
  match base {
    TypeBase::Builtin(builtin) => Ok(match builtin {
      BuiltinType::SmallInt | BuiltinType::Integer | BuiltinType::BigInt => SeedType::Int,
      BuiltinType::Boolean => SeedType::Bool,
      BuiltinType::Text => SeedType::Text { max_len: None },
      BuiltinType::Varchar(length) | BuiltinType::Char(length) => SeedType::Text { max_len: *length },
      BuiltinType::Bytea => SeedType::Bytes,
      BuiltinType::Uuid => SeedType::Uuid,
      BuiltinType::Json => SeedType::Json { binary: false },
      BuiltinType::Jsonb => SeedType::Json { binary: true },
      BuiltinType::Xml => SeedType::Xml,
      BuiltinType::Inet => SeedType::Inet,
      BuiltinType::Cidr => SeedType::Cidr,
      BuiltinType::Macaddr => SeedType::Macaddr,
      BuiltinType::Macaddr8 => SeedType::Macaddr8,
      BuiltinType::Money => SeedType::Money,
      BuiltinType::Real | BuiltinType::DoublePrecision => SeedType::Float,
      BuiltinType::Numeric { precision, scale } => SeedType::Decimal {
        precision: *precision,
        scale: *scale,
      },
      BuiltinType::Bit(length) => SeedType::Bit {
        varying: false,
        length: *length,
      },
      BuiltinType::BitVarying(length) => SeedType::Bit {
        varying: true,
        length: *length,
      },
      BuiltinType::Date => SeedType::Date,
      BuiltinType::Time { with_time_zone, .. } => SeedType::Time {
        with_time_zone: *with_time_zone,
      },
      BuiltinType::Timestamp { with_time_zone, .. } => SeedType::Timestamp {
        with_time_zone: *with_time_zone,
      },
      BuiltinType::TsVector => SeedType::Unsupported {
        name: "tsvector".to_string(),
      },
      BuiltinType::TsQuery => SeedType::Unsupported {
        name: "tsquery".to_string(),
      },
      BuiltinType::Interval(_) => SeedType::Unsupported {
        name: "interval".to_string(),
      },
      BuiltinType::Named(name) => SeedType::Unsupported { name: name.clone() },
    }),
    TypeBase::Custom(name) => {
      let resolved = resolve_qualified(schema, table_schema, name);
      let key = resolved.display_name();
      if !visiting.insert(key.clone()) {
        return Err(Error::seed(format!("cyclic domain definition for `{key}`")));
      }
      let mapped = if let Some(enum_type) = schema.enums.get(&resolved) {
        SeedType::Enum {
          name: resolved.display_name(),
          values: enum_type.values.clone(),
        }
      } else if let Some(domain) = schema.domains.get(&resolved) {
        map_type_for_domain(schema, table_schema, domain, visiting)?
      } else if schema.composites.contains_key(&resolved) {
        SeedType::Unsupported {
          name: format!("composite {}", resolved.display_name()),
        }
      } else if schema.ranges.contains_key(&resolved) {
        SeedType::Unsupported {
          name: format!("range {}", resolved.display_name()),
        }
      } else {
        SeedType::Unsupported {
          name: resolved.display_name(),
        }
      };
      visiting.remove(&key);
      Ok(mapped)
    },
  }
}

fn map_type_for_domain(
  schema: &ir::Schema,
  table_schema: Option<&str>,
  domain: &ir::DomainType,
  visiting: &mut BTreeSet<String>,
) -> Result<SeedType> {
  let base = map_base(schema, table_schema, &domain.ty.base, visiting)?;
  if domain.ty.array {
    Ok(SeedType::Array(Box::new(base)))
  } else {
    Ok(base)
  }
}

fn resolve_qualified(
  schema: &ir::Schema,
  table_schema: Option<&str>,
  name: &ir::QualifiedName,
) -> ir::QualifiedName {
  if name.schema.is_some() {
    return name.clone();
  }
  if let Some(table_schema) = table_schema {
    let candidate = ir::QualifiedName::new(Some(table_schema.to_string()), name.name.clone());
    if schema.enums.contains_key(&candidate)
      || schema.domains.contains_key(&candidate)
      || schema.composites.contains_key(&candidate)
      || schema.ranges.contains_key(&candidate)
    {
      return candidate;
    }
  }
  name.clone()
}

#[cfg(test)]
mod tests {
  use super::*;
  use crate::schema::ir::{
    Column,
    Constraint,
    ConstraintType,
    EnumType,
    ForeignKey,
    Identity,
    QualifiedName,
    Table,
  };
  use crate::schema::types::BuiltinType;
  use indexmap::IndexMap;

  fn schema_from(raw: &str) -> ir::Schema {
    crate::schema::parse::parse_str(raw, std::path::Path::new("schema.toml"))
      .and_then(crate::schema::resolve::resolve)
      .expect("schema")
  }

  fn column(name: &str, ty: PgType, nullable: bool) -> Column {
    Column {
      name: name.to_string(),
      ty,
      nullable,
      default: None,
      identity: None,
      generated: None,
      using: None,
      collation: None,
      compression: None,
      storage: None,
      comment: None,
      was: None,
    }
  }

  fn table(name: QualifiedName) -> Table {
    Table {
      name,
      comment: None,
      primary_key: None,
      unlogged: false,
      row_level_security: false,
      force_row_level_security: false,
      replica_identity: None,
      tablespace: None,
      access_method: None,
      options: Default::default(),
      inherits: Vec::new(),
      columns: IndexMap::new(),
      constraints: Vec::new(),
      indexes: Vec::new(),
      partition_by: None,
      partitions: Vec::new(),
      was: None,
    }
  }

  fn pg(builtin: BuiltinType) -> PgType {
    PgType {
      base: TypeBase::Builtin(builtin),
      array: false,
    }
  }

  #[test]
  fn managed_schemas_are_filtered() {
    let schema = schema_from(
      "version = 1\n[[table]]\nname = \"app.users\"\n[[table.column]]\nname = \"id\"\ntype = \"bigint\"\n",
    );
    let output = from_ir(&schema, &["app".to_string()], None, None).expect("seed schema");
    assert!(output.schema.table("app.users").is_some());
    let output = from_ir(&schema, &["public".to_string()], None, None).expect("seed schema");
    assert!(output.schema.table("app.users").is_none());
    assert!(from_ir(&schema, &[], None, None).is_err());
  }

  #[test]
  fn columns_identity_defaults_and_types_are_mapped() {
    let mut schema = ir::Schema::default();
    let mut users = table(QualifiedName::new(Some("public".to_string()), "users"));
    let mut id = column("id", pg(BuiltinType::BigInt), false);
    id.identity = Some(Identity {
      always: true,
      start: Some(1),
      increment: Some(2),
      min_value: None,
      max_value: None,
      cache: None,
      cycle: false,
    });
    users.columns.insert("id".to_string(), id);
    let mut email = column("email", pg(BuiltinType::Varchar(Some(90))), false);
    email.default = Some(DefaultValue::String("x".to_string()));
    users.columns.insert("email".to_string(), email);
    let created = column(
      "created_at",
      pg(BuiltinType::Timestamp {
        precision: None,
        with_time_zone: true,
      }),
      false,
    );
    users.columns.insert("created_at".to_string(), created);
    users.primary_key = Some(vec!["id".to_string()]);
    schema.tables.insert(users.name.clone(), users);

    let output = from_ir(&schema, &["public".to_string()], None, None).expect("seed schema");
    let users = output.schema.table("public.users").expect("users");
    let id = users.column("id").expect("id");
    assert!(id.identity);
    assert!(id.identity_always);
    assert_eq!(id.identity_increment, 2);
    assert_eq!(id.ty, SeedType::Int);
    let email = users.column("email").expect("email");
    assert!(email.has_default);
    assert_eq!(email.ty, SeedType::Text { max_len: Some(90) });
    assert_eq!(
      users.column("created_at").expect("created").ty,
      SeedType::Timestamp { with_time_zone: true }
    );
  }

  #[test]
  fn generated_and_serial_columns_are_marked() {
    let mut schema = ir::Schema::default();
    let mut users = table(QualifiedName::new(Some("public".to_string()), "users"));
    let mut computed = column("total", pg(BuiltinType::Integer), true);
    computed.generated = Some(ir::Generated {
      expr: crate::schema::expr::SqlExpr::statement("1"),
      stored: true,
    });
    users.columns.insert("total".to_string(), computed);
    let mut serial = column("seq", pg(BuiltinType::BigInt), false);
    serial.default = Some(DefaultValue::Expr(crate::schema::expr::SqlExpr::statement(
      "nextval('users_seq'::regclass)",
    )));
    users.columns.insert("seq".to_string(), serial);
    schema.tables.insert(users.name.clone(), users);

    let output = from_ir(&schema, &["public".to_string()], None, None).expect("seed schema");
    let users = output.schema.table("public.users").expect("users");
    assert!(users.column("total").expect("total").generated);
    assert!(users.column("seq").expect("seq").identity);
    assert!(!users.column("seq").expect("seq").identity_always);
  }

  #[test]
  fn metadata_tables_are_excluded() {
    let mut schema = ir::Schema::default();
    let mut metadata = table(QualifiedName::new(
      Some("public".to_string()),
      "__schema_migrations",
    ));
    metadata.columns.insert(
      "version".to_string(),
      column("version", pg(BuiltinType::BigInt), false),
    );
    schema.tables.insert(metadata.name.clone(), metadata);
    let output = from_ir(
      &schema,
      &["public".to_string()],
      None,
      Some("__schema_migrations"),
    )
    .expect("seed schema");
    assert!(output.schema.table("public.__schema_migrations").is_none());
  }

  #[test]
  fn enums_domains_and_unsupported_types_are_mapped() {
    let mut schema = ir::Schema::default();
    schema.enums.insert(
      QualifiedName::new(Some("public".to_string()), "status"),
      EnumType {
        name: QualifiedName::new(Some("public".to_string()), "status"),
        values: vec!["draft".to_string(), "live".to_string()],
        on_remove_value: None,
        comment: None,
      },
    );
    schema.domains.insert(
      QualifiedName::new(Some("public".to_string()), "email"),
      ir::DomainType {
        name: QualifiedName::new(Some("public".to_string()), "email"),
        ty: pg(BuiltinType::Text),
        not_null: true,
        default: None,
        collation: None,
        constraints: Vec::new(),
        comment: None,
      },
    );
    schema.composites.insert(
      QualifiedName::new(Some("public".to_string()), "pair"),
      ir::CompositeType {
        name: QualifiedName::new(Some("public".to_string()), "pair"),
        fields: Vec::new(),
        comment: None,
      },
    );

    let mut users = table(QualifiedName::new(Some("public".to_string()), "users"));
    users.columns.insert(
      "status".to_string(),
      column(
        "status",
        PgType {
          base: TypeBase::Custom(QualifiedName::new(None, "status")),
          array: false,
        },
        false,
      ),
    );
    users.columns.insert(
      "email".to_string(),
      column(
        "email",
        PgType {
          base: TypeBase::Custom(QualifiedName::new(None, "email")),
          array: false,
        },
        false,
      ),
    );
    users.columns.insert(
      "pair".to_string(),
      column(
        "pair",
        PgType {
          base: TypeBase::Custom(QualifiedName::new(None, "pair")),
          array: false,
        },
        false,
      ),
    );
    schema.tables.insert(users.name.clone(), users);

    let output = from_ir(&schema, &["public".to_string()], None, None).expect("seed schema");
    let users = output.schema.table("public.users").expect("users");
    assert_eq!(
      users.column("status").expect("status").ty,
      SeedType::Enum {
        name: "public.status".to_string(),
        values: vec!["draft".to_string(), "live".to_string()],
      }
    );
    assert_eq!(
      users.column("email").expect("email").ty,
      SeedType::Text { max_len: None }
    );
    assert!(!users.column("pair").expect("pair").ty.is_supported());
  }

  #[test]
  fn foreign_keys_and_uniques_come_from_constraints() {
    let mut schema = ir::Schema::default();
    let mut orgs = table(QualifiedName::new(Some("public".to_string()), "orgs"));
    orgs
      .columns
      .insert("id".to_string(), column("id", pg(BuiltinType::BigInt), false));
    orgs.primary_key = Some(vec!["id".to_string()]);
    schema.tables.insert(orgs.name.clone(), orgs);

    let mut users = table(QualifiedName::new(Some("public".to_string()), "users"));
    users
      .columns
      .insert("id".to_string(), column("id", pg(BuiltinType::BigInt), false));
    users.columns.insert(
      "org_id".to_string(),
      column("org_id", pg(BuiltinType::BigInt), false),
    );
    users.primary_key = Some(vec!["id".to_string()]);
    users.constraints.push(Constraint {
      name: "users_org_id_fkey".to_string(),
      kind: ConstraintType::ForeignKey,
      columns: vec!["org_id".to_string()],
      references: Some(ForeignKey {
        table: QualifiedName::new(Some("public".to_string()), "orgs"),
        columns: vec!["id".to_string()],
      }),
      on_delete: Some("cascade".to_string()),
      on_update: None,
      match_type: None,
      deferrable: false,
      initially_deferred: false,
      not_valid: false,
      expr: None,
      nulls_not_distinct: false,
      no_inherit: false,
      method: None,
      elements: Vec::new(),
      where_clause: None,
    });
    users.constraints.push(Constraint {
      name: "users_id_key".to_string(),
      kind: ConstraintType::Unique,
      columns: vec!["id".to_string()],
      references: None,
      on_delete: None,
      on_update: None,
      match_type: None,
      deferrable: false,
      initially_deferred: false,
      not_valid: false,
      expr: None,
      nulls_not_distinct: true,
      no_inherit: false,
      method: None,
      elements: Vec::new(),
      where_clause: None,
    });
    schema.tables.insert(users.name.clone(), users);

    let output = from_ir(&schema, &["public".to_string()], None, None).expect("seed schema");
    let users = output.schema.table("public.users").expect("users");
    assert_eq!(users.foreign_keys.len(), 1);
    assert_eq!(users.foreign_keys[0].target.qualified(), "public.orgs");
    assert_eq!(users.foreign_keys[0].target_columns, vec!["id".to_string()]);
    assert_eq!(users.foreign_keys[0].on_delete.as_deref(), Some("cascade"));
    assert!(users
      .uniques
      .iter()
      .any(|unique| unique.name == "users_id_key" && unique.nulls_not_distinct));
  }

  #[test]
  fn ignore_patterns_exclude_tables() {
    let schema = schema_from(
      "version = 1\n[[table]]\nname = \"app.users\"\n[[table.column]]\nname = \"id\"\ntype = \"bigint\"\n[[ignore]]\nobject = \"table\"\nschema = \"app\"\nname = \"use*\"\n",
    );
    let output = from_ir(&schema, &["app".to_string()], None, None).expect("seed schema");
    assert!(output.schema.table("app.users").is_none());
  }

  #[test]
  fn glob_matching_handles_wildcards() {
    assert!(glob_match("app.*", "app.users"));
    assert!(glob_match("*_audit", "app_audit"));
    assert!(!glob_match("app.*", "public.users"));
    assert!(glob_match("app.user?", "app.users"));
  }
}
