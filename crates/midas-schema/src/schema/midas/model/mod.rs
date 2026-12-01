//! Model lowering: Prisma-style `model` blocks into [`ast::Table`].

use std::collections::{
  BTreeMap,
  BTreeSet,
};
use std::path::Path;

use super::diag::{
  error,
  Span,
};
use super::lower::{
  as_bool,
  as_i64,
  as_string,
  as_strings,
  bool_or_default,
  required_string,
  Args,
};
use super::parser::{
  Attr,
  Value,
};
use crate::schema::ast;
use crate::Result;

mod constraints;

use constraints::{
  lower_check,
  lower_exclude,
  lower_foreign_key,
  lower_index,
  lower_partition,
  lower_scalar_map,
  lower_unique,
};

/// A parsed field type expression.
#[derive(Debug, Clone)]
pub(super) struct TypeExpr {
  /// Base type name, possibly schema-qualified.
  pub base: String,
  /// Number of `[]` suffixes.
  pub arrays: usize,
  /// `true` when the field used `?`.
  pub optional: bool,
}

/// One parsed model field.
#[derive(Debug, Clone)]
pub(super) struct ModelField {
  /// Field name.
  pub name: String,
  /// Name token position.
  pub name_span: Span,
  /// Field type.
  pub ty: TypeExpr,
  /// Field attributes.
  pub attrs: Vec<Attr>,
}

/// Lower a model block into a table.
pub(super) fn lower_model(
  path: &Path,
  name: String,
  header_span: Span,
  attrs: Vec<Attr>,
  fields: Vec<ModelField>,
) -> Result<ast::Table> {
  let mut table = ast::Table {
    schema: None,
    name,
    comment: None,
    primary_key: None,
    unlogged: None,
    row_level_security: None,
    force_row_level_security: None,
    replica_identity: None,
    tablespace: None,
    access_method: None,
    options: BTreeMap::new(),
    inherits: Vec::new(),
    column: Vec::new(),
    constraint: Vec::new(),
    index: Vec::new(),
    partition_by: None,
    partition: Vec::new(),
    was: None,
  };
  let mut seen = BTreeSet::new();
  for attr in attrs {
    if !repeatable(&attr.name) && !seen.insert(attr.name.clone()) {
      return Err(error(
        path,
        attr.span,
        &format!("@@{}", attr.name),
        format!("duplicate `@@{}` attribute", attr.name),
      ));
    }
    match attr.name.as_str() {
      "schema" => {
        let mut args = Args::new(path, &attr);
        table.schema = Some(required_string(&mut args, "name", Some(0), path, "@@schema")?);
        args.finish()?;
      },
      "map" => {
        let mut args = Args::new(path, &attr);
        table.name = required_string(&mut args, "name", Some(0), path, "@@map")?;
        args.finish()?;
      },
      "primaryKey" => {
        let mut args = Args::new(path, &attr);
        let columns = take_string_array(&mut args, "columns", Some(0), path, "@@primaryKey")?
          .ok_or_else(|| missing_argument(path, attr.span, "@@primaryKey", "columns"))?;
        let name = take_named_string(&mut args, "name", path, "@@primaryKey")?;
        args.finish()?;
        match name {
          Some(name) => {
            let mut constraint = empty_constraint(ast::ConstraintType::PrimaryKey);
            constraint.columns = columns;
            constraint.name = Some(name);
            table.constraint.push(constraint);
          },
          None => table.primary_key = Some(columns),
        }
      },
      "index" => table.index.push(lower_index(path, &attr)?),
      "unique" => table.constraint.push(lower_unique(path, &attr)?),
      "check" => table.constraint.push(lower_check(path, &attr)?),
      "foreignKey" => table.constraint.push(lower_foreign_key(path, &attr)?),
      "exclude" => table.constraint.push(lower_exclude(path, &attr)?),
      "partitionBy" => {
        let mut args = Args::new(path, &attr);
        let strategy = required_string(&mut args, "strategy", Some(0), path, "@@partitionBy")?;
        let columns = take_string_array(&mut args, "columns", Some(1), path, "@@partitionBy")?
          .ok_or_else(|| missing_argument(path, attr.span, "@@partitionBy", "columns"))?;
        args.finish()?;
        table.partition_by = Some(ast::PartitionBy { strategy, columns });
      },
      "partition" => table.partition.push(lower_partition(path, &attr)?),
      "inherits" => {
        let mut args = Args::new(path, &attr);
        let parents = take_string_array(&mut args, "parents", Some(0), path, "@@inherits")?
          .ok_or_else(|| missing_argument(path, attr.span, "@@inherits", "parents"))?;
        args.finish()?;
        table.inherits = parents;
      },
      "rowLevelSecurity" => {
        table.row_level_security = Some(bool_or_default(&attr, path, "@@rowLevelSecurity")?);
      },
      "forceRowLevelSecurity" => {
        table.force_row_level_security = Some(bool_or_default(&attr, path, "@@forceRowLevelSecurity")?);
      },
      "unlogged" => table.unlogged = Some(bool_or_default(&attr, path, "@@unlogged")?),
      "replicaIdentity" => {
        let mut args = Args::new(path, &attr);
        table.replica_identity = Some(required_string(
          &mut args,
          "value",
          Some(0),
          path,
          "@@replicaIdentity",
        )?);
        args.finish()?;
      },
      "tablespace" => {
        let mut args = Args::new(path, &attr);
        table.tablespace = Some(required_string(&mut args, "name", Some(0), path, "@@tablespace")?);
        args.finish()?;
      },
      "accessMethod" => {
        let mut args = Args::new(path, &attr);
        table.access_method = Some(required_string(
          &mut args,
          "name",
          Some(0),
          path,
          "@@accessMethod",
        )?);
        args.finish()?;
      },
      "options" => {
        table.options = lower_scalar_map(path, &attr)?;
      },
      "comment" => {
        let mut args = Args::new(path, &attr);
        table.comment = Some(required_string(&mut args, "text", Some(0), path, "@@comment")?);
        args.finish()?;
      },
      "was" => {
        let mut args = Args::new(path, &attr);
        table.was = Some(required_string(&mut args, "name", Some(0), path, "@@was")?);
        args.finish()?;
      },
      other => {
        return Err(error(
          path,
          attr.span,
          other,
          format!("unknown model attribute `@@{other}`"),
        ));
      },
    }
  }

  let mut names = BTreeSet::new();
  for field in fields {
    let column = lower_column(path, field)?;
    if !names.insert(column.name.clone()) {
      return Err(error(
        path,
        header_span,
        &column.name,
        format!("duplicate column name `{}` after `@map`", column.name),
      ));
    }
    table.column.push(column);
  }
  Ok(table)
}

fn lower_column(path: &Path, field: ModelField) -> Result<ast::Column> {
  let ty = canonical_type(&field.ty);
  let mut column = ast::Column {
    name: field.name.clone(),
    ty,
    nullable: Some(field.ty.optional),
    default: None,
    primary_key: None,
    unique: None,
    index: None,
    references: None,
    check: None,
    identity: None,
    generated: None,
    using: None,
    collation: None,
    compression: None,
    storage: None,
    comment: None,
    was: None,
  };
  let mut seen = BTreeSet::new();
  for attr in &field.attrs {
    if !seen.insert(attr.name.clone()) {
      return Err(error(
        path,
        attr.span,
        &format!("@{}", attr.name),
        format!("duplicate `@{}` attribute", attr.name),
      ));
    }
    match attr.name.as_str() {
      "id" => column.primary_key = Some(bool_or_default(attr, path, "@id")?),
      "unique" => column.unique = Some(lower_unique_shorthand(path, attr)?),
      "index" => column.index = Some(lower_index_shorthand(path, attr)?),
      "references" => column.references = Some(lower_reference(path, attr)?),
      "check" => column.check = Some(lower_column_check(path, attr)?),
      "default" => {
        let args = Args::new(path, attr);
        let (value, span) = args
          .first()
          .ok_or_else(|| missing_argument(path, attr.span, "@default", "value"))?;
        if args.positional_count() != 1 {
          return Err(error(
            path,
            attr.span,
            "@default",
            "`@default` takes exactly one value",
          ));
        }
        column.default = Some(default_value(path, value, span)?);
        args.finish()?;
      },
      "map" => {
        let mut args = Args::new(path, attr);
        column.name = required_string(&mut args, "name", Some(0), path, "@map")?;
        args.finish()?;
      },
      "type" => {
        let mut args = Args::new(path, attr);
        column.ty = required_string(&mut args, "type", Some(0), path, "@type")?;
        args.finish()?;
      },
      "identity" => column.identity = Some(lower_identity(path, attr)?),
      "generated" => column.generated = Some(lower_generated(path, attr)?),
      "using" => column.using = Some(single_argument_string(path, attr, "@using")?),
      "collation" => column.collation = Some(single_argument_string(path, attr, "@collation")?),
      "compression" => column.compression = Some(single_argument_string(path, attr, "@compression")?),
      "storage" => column.storage = Some(single_argument_string(path, attr, "@storage")?),
      "comment" => column.comment = Some(single_argument_string(path, attr, "@comment")?),
      "was" => column.was = Some(single_argument_string(path, attr, "@was")?),
      other => {
        return Err(error(
          path,
          attr.span,
          other,
          format!("unknown field attribute `@{other}`"),
        ));
      },
    }
  }
  Ok(column)
}

fn repeatable(name: &str) -> bool {
  matches!(
    name,
    "index" | "unique" | "check" | "foreignKey" | "exclude" | "partition"
  )
}

pub(super) fn missing_argument(path: &Path, span: Span, attr: &str, name: &str) -> crate::Error {
  error(path, span, attr, format!("`{attr}` requires a `{name}` argument"))
}

pub(super) fn take_string_array(
  args: &mut Args<'_>,
  name: &str,
  position: Option<usize>,
  path: &Path,
  what: &str,
) -> Result<Option<Vec<String>>> {
  if let Some((value, span)) = args.named(name) {
    return Ok(Some(as_strings(&value, path, span, what)?));
  }
  if let Some(index) = position {
    if let Some((value, span)) = args.at(index) {
      return Ok(Some(as_strings(value, path, span, what)?));
    }
  }
  Ok(None)
}

pub(super) fn take_named_string(
  args: &mut Args<'_>,
  name: &str,
  path: &Path,
  what: &str,
) -> Result<Option<String>> {
  match args.named(name) {
    Some((value, span)) => Ok(Some(as_string(&value, path, span, what)?)),
    None => Ok(None),
  }
}

pub(super) fn take_named_bool(
  args: &mut Args<'_>,
  name: &str,
  path: &Path,
  what: &str,
) -> Result<Option<bool>> {
  match args.named(name) {
    Some((value, span)) => Ok(Some(as_bool(&value, path, span, what)?)),
    None => Ok(None),
  }
}

pub(super) fn take_named_i64(
  args: &mut Args<'_>,
  name: &str,
  path: &Path,
  what: &str,
) -> Result<Option<i64>> {
  match args.named(name) {
    Some((value, span)) => Ok(Some(as_i64(&value, path, span, what)?)),
    None => Ok(None),
  }
}

fn single_argument_string(path: &Path, attr: &Attr, what: &str) -> Result<String> {
  let mut args = Args::new(path, attr);
  let value = required_string(&mut args, "value", Some(0), path, what)?;
  args.finish()?;
  Ok(value)
}

pub(super) fn empty_constraint(kind: ast::ConstraintType) -> ast::Constraint {
  ast::Constraint {
    name: None,
    kind,
    columns: Vec::new(),
    references: None,
    on_delete: None,
    on_update: None,
    match_type: None,
    deferrable: None,
    initially_deferred: None,
    not_valid: None,
    expr: None,
    nulls_not_distinct: None,
    no_inherit: None,
    method: None,
    elements: Vec::new(),
    where_clause: None,
  }
}

fn lower_unique_shorthand(path: &Path, attr: &Attr) -> Result<ast::BoolOrUnique> {
  let args = Args::new(path, attr);
  if args.positional_count() == 0 && attr.args.iter().all(|arg| arg.name.is_none()) {
    args.finish()?;
    return Ok(ast::BoolOrUnique::Bool(true));
  }
  if args.positional_count() == 1 {
    if let Some((value, span)) = args.first() {
      if matches!(value, Value::Bool(_)) {
        let value = as_bool(value, path, span, "@unique")?;
        args.finish()?;
        return Ok(ast::BoolOrUnique::Bool(value));
      }
    }
  }
  let mut args = Args::new(path, attr);
  let name = take_named_string(&mut args, "name", path, "@unique")?;
  let nulls_not_distinct = take_named_bool(&mut args, "nullsNotDistinct", path, "@unique")?;
  args.finish()?;
  Ok(ast::BoolOrUnique::Table(ast::UniqueShorthand {
    name,
    nulls_not_distinct,
  }))
}

fn lower_index_shorthand(path: &Path, attr: &Attr) -> Result<ast::BoolOrIndex> {
  let args = Args::new(path, attr);
  if args.positional_count() == 0 && attr.args.iter().all(|arg| arg.name.is_none()) {
    args.finish()?;
    return Ok(ast::BoolOrIndex::Bool(true));
  }
  if args.positional_count() == 1 {
    if let Some((value, span)) = args.first() {
      if matches!(value, Value::Bool(_)) {
        let value = as_bool(value, path, span, "@index")?;
        args.finish()?;
        return Ok(ast::BoolOrIndex::Bool(value));
      }
    }
  }
  let mut args = Args::new(path, attr);
  let name = take_named_string(&mut args, "name", path, "@index")?;
  let unique = take_named_bool(&mut args, "unique", path, "@index")?;
  let method = take_named_string(&mut args, "method", path, "@index")?;
  let include = take_string_array(&mut args, "include", None, path, "@index")?;
  let where_clause = take_named_string(&mut args, "where", path, "@index")?;
  args.finish()?;
  Ok(ast::BoolOrIndex::Table(ast::IndexShorthand {
    name,
    unique,
    method,
    include,
    where_clause,
  }))
}

fn lower_reference(path: &Path, attr: &Attr) -> Result<ast::StringOrReference> {
  let mut args = Args::new(path, attr);
  let positional = args.first().map(|(value, span)| (value.clone(), span));
  let table_arg = take_named_string(&mut args, "table", path, "@references")?;
  let columns = take_string_array(&mut args, "columns", None, path, "@references")?;
  let column = take_named_string(&mut args, "column", path, "@references")?;
  let schema = take_named_string(&mut args, "schema", path, "@references")?;
  let on_delete = take_named_string(&mut args, "onDelete", path, "@references")?;
  let on_update = take_named_string(&mut args, "onUpdate", path, "@references")?;
  let match_type = take_named_string(&mut args, "match", path, "@references")?;
  args.finish()?;

  let has_named = table_arg.is_some()
    || columns.is_some()
    || column.is_some()
    || schema.is_some()
    || on_delete.is_some()
    || on_update.is_some()
    || match_type.is_some();

  match (positional, has_named) {
    (Some((value, span)), false) => {
      let text = as_string(&value, path, span, "@references")?;
      Ok(ast::StringOrReference::String(text))
    },
    (positional, _) => {
      let (table, mut column) = match (table_arg, positional) {
        (Some(table), _) => (table, column),
        (None, Some((value, span))) => {
          let text = as_string(&value, path, span, "@references")?;
          match text.rsplit_once('.') {
            Some((table, column)) => (table.to_string(), Some(column.to_string())),
            None => (text, column),
          }
        },
        (None, None) => {
          return Err(missing_argument(path, attr.span, "@references", "table"));
        },
      };
      if column.is_none() && columns.as_ref().is_none_or(Vec::is_empty) {
        column = None;
      }
      Ok(ast::StringOrReference::Table(ast::Reference {
        schema,
        table,
        columns: columns.unwrap_or_default(),
        column,
        on_delete,
        on_update,
        match_type,
      }))
    },
  }
}

fn lower_column_check(path: &Path, attr: &Attr) -> Result<ast::CheckShorthand> {
  let args = Args::new(path, attr);
  if args.positional_count() == 1 && attr.args.iter().all(|arg| arg.name.is_none()) {
    if let Some((value, span)) = args.first() {
      match value {
        Value::Str(text) => {
          let text = text.clone();
          args.finish()?;
          return Ok(ast::CheckShorthand::String(text));
        },
        Value::Array(values) => {
          let list = as_strings(&Value::Array(values.clone()), path, span, "@check")?;
          args.finish()?;
          return Ok(ast::CheckShorthand::List(list));
        },
        Value::Object(entries) => {
          let mut options = ast::CheckOptions {
            name: None,
            expr: String::new(),
            no_inherit: None,
            not_valid: None,
          };
          for (key, key_span, value) in entries {
            match key.as_str() {
              "name" => options.name = Some(as_string(value, path, *key_span, "name")?),
              "expr" => options.expr = as_string(value, path, *key_span, "expr")?,
              "noInherit" | "no_inherit" => {
                options.no_inherit = Some(as_bool(value, path, *key_span, "noInherit")?);
              },
              "notValid" | "not_valid" => {
                options.not_valid = Some(as_bool(value, path, *key_span, "notValid")?);
              },
              other => {
                return Err(error(
                  path,
                  *key_span,
                  other,
                  format!("unknown check option `{other}`"),
                ));
              },
            }
          }
          if options.expr.is_empty() {
            return Err(error(
              path,
              attr.span,
              "@check",
              "`@check` requires an `expr` field",
            ));
          }
          args.finish()?;
          return Ok(ast::CheckShorthand::Table(options));
        },
        _ => {},
      }
    }
  }
  let mut args = Args::new(path, attr);
  let expr = required_string(&mut args, "expr", None, path, "@check")?;
  let name = take_named_string(&mut args, "name", path, "@check")?;
  let no_inherit = take_named_bool(&mut args, "noInherit", path, "@check")?;
  let not_valid = take_named_bool(&mut args, "notValid", path, "@check")?;
  args.finish()?;
  Ok(ast::CheckShorthand::Table(ast::CheckOptions {
    name,
    expr,
    no_inherit,
    not_valid,
  }))
}

fn lower_identity(path: &Path, attr: &Attr) -> Result<ast::BoolOrIdentity> {
  let args = Args::new(path, attr);
  if args.positional_count() == 0 && attr.args.iter().all(|arg| arg.name.is_none()) {
    args.finish()?;
    return Ok(ast::BoolOrIdentity::Bool(true));
  }
  if args.positional_count() == 1 {
    if let Some((value, span)) = args.first() {
      if matches!(value, Value::Bool(_)) {
        let value = as_bool(value, path, span, "@identity")?;
        args.finish()?;
        return Ok(ast::BoolOrIdentity::Bool(value));
      }
    }
  }
  let mut args = Args::new(path, attr);
  let always = take_named_bool(&mut args, "always", path, "@identity")?;
  let start = take_named_i64(&mut args, "start", path, "@identity")?;
  let increment = take_named_i64(&mut args, "increment", path, "@identity")?;
  let min_value = take_named_i64(&mut args, "min", path, "@identity")?;
  let max_value = take_named_i64(&mut args, "max", path, "@identity")?;
  let cache = take_named_i64(&mut args, "cache", path, "@identity")?;
  let cycle = take_named_bool(&mut args, "cycle", path, "@identity")?;
  args.finish()?;
  Ok(ast::BoolOrIdentity::Table(ast::Identity {
    always,
    start,
    increment,
    min_value,
    max_value,
    cache,
    cycle,
  }))
}

fn lower_generated(path: &Path, attr: &Attr) -> Result<ast::Generated> {
  let args = Args::new(path, attr);
  if args.positional_count() == 1 && attr.args.iter().all(|arg| arg.name.is_none()) {
    if let Some((value, span)) = args.first() {
      let expr = as_string(value, path, span, "@generated")?;
      args.finish()?;
      return Ok(ast::Generated { expr, stored: None });
    }
  }
  let mut args = Args::new(path, attr);
  let expr = required_string(&mut args, "expr", None, path, "@generated")?;
  let stored = take_named_bool(&mut args, "stored", path, "@generated")?;
  args.finish()?;
  Ok(ast::Generated { expr, stored })
}

fn default_value(path: &Path, value: &Value, span: Span) -> Result<ast::DefaultValue> {
  Ok(match value {
    Value::Str(text) => ast::DefaultValue::String(text.clone()),
    Value::Int(value) => ast::DefaultValue::Integer(*value),
    Value::Float(value) => ast::DefaultValue::Float(*value),
    Value::Bool(value) => ast::DefaultValue::Bool(*value),
    Value::Array(values) => {
      let mut items = Vec::new();
      for value in values {
        items.push(default_value(path, value, span)?);
      }
      ast::DefaultValue::Array(items)
    },
    Value::Expr(expr) => ast::DefaultValue::Expr(ast::Expr { expr: expr.clone() }),
    Value::Object(entries) => {
      if entries.len() == 1 && entries[0].0 == "expr" {
        ast::DefaultValue::Expr(ast::Expr {
          expr: as_string(&entries[0].2, path, entries[0].1, "default expression")?,
        })
      } else {
        return Err(error(
          path,
          span,
          "default",
          "default objects must contain only an `expr` field",
        ));
      }
    },
  })
}

fn canonical_type(ty: &TypeExpr) -> String {
  let mut text = primitive(&ty.base)
    .map(str::to_string)
    .unwrap_or_else(|| ty.base.clone());
  for _ in 0..ty.arrays {
    text.push_str("[]");
  }
  text
}

fn primitive(base: &str) -> Option<&'static str> {
  let value = base.to_ascii_lowercase();
  Some(match value.as_str() {
    "string" | "text" => "text",
    "int" | "integer" => "integer",
    "bigint" => "bigint",
    "smallint" => "smallint",
    "boolean" | "bool" => "boolean",
    "datetime" | "timestamp" => "timestamptz",
    "date" => "date",
    "time" => "time",
    "float" | "double" => "double precision",
    "decimal" | "numeric" => "numeric",
    "json" => "jsonb",
    "uuid" => "uuid",
    "bytes" | "bytea" => "bytea",
    "inet" => "inet",
    "cidr" => "cidr",
    "macaddr" => "macaddr",
    "xml" => "xml",
    "money" => "money",
    "interval" => "interval",
    _ => return None,
  })
}

/// Extract a single positional string argument for enum attributes.
pub(super) fn single_string(attr: &Attr, path: &Path) -> Result<String> {
  super::lower::single_string(attr, path)
}

/// Public-in-crate view of the primitive mapping for the writer.
pub(super) fn primitive_name(sql_type: &str) -> Option<&'static str> {
  Some(match sql_type {
    "text" => "String",
    "integer" => "Int",
    "bigint" => "BigInt",
    "smallint" => "SmallInt",
    "boolean" => "Boolean",
    "timestamptz" => "DateTime",
    "timestamp with time zone" => "DateTime",
    "date" => "Date",
    "time" => "Time",
    "double precision" => "Float",
    "numeric" => "Decimal",
    "jsonb" | "json" => "Json",
    "uuid" => "Uuid",
    "bytea" => "Bytes",
    "inet" => "Inet",
    "cidr" => "Cidr",
    "macaddr" => "MacAddr",
    "xml" => "Xml",
    "money" => "Money",
    "interval" => "Interval",
    _ => return None,
  })
}
