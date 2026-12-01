//! Render the resolved IR back to canonical TOML.

use std::collections::BTreeMap;

use toml::map::Map;
use toml::Value;

use crate::schema::ir;
use crate::{
  Error,
  Result,
};

mod objects;
mod routines;
mod tables;

use objects::*;
use routines::*;
use tables::*;

/// Render a schema as canonical TOML.
pub fn to_toml(schema: &ir::Schema) -> Result<String> {
  let mut root = Map::new();
  root.insert("version".to_string(), Value::Integer(1));
  root.insert(
    "project".to_string(),
    table(vec![
      ("dialect", string(&schema.project.dialect)),
      ("default_schema", string(&schema.project.default_schema)),
      (
        "create_default_schema",
        Value::Boolean(schema.project.create_default_schema),
      ),
    ]),
  );

  let mut ordered = Map::new();
  ordered.insert("version".to_string(), Value::Integer(1));
  ordered.insert(
    "project".to_string(),
    root.remove("project").unwrap_or(Value::Table(Map::new())),
  );

  insert_or_empty(
    &mut ordered,
    "schema",
    schema
      .schemas
      .values()
      .map(|item| {
        table(vec![
          ("name", string(&item.name)),
          ("authorization", optional_string(item.authorization.as_deref())),
          ("comment", optional_string(item.comment.as_deref())),
        ])
      })
      .collect(),
  );
  insert_or_empty(
    &mut ordered,
    "extension",
    schema
      .extensions
      .values()
      .map(|item| {
        table(vec![
          ("name", string(&item.name)),
          ("schema", optional_string(item.schema.as_deref())),
          ("version", optional_string(item.version.as_deref())),
          ("comment", optional_string(item.comment.as_deref())),
        ])
      })
      .collect(),
  );
  insert_or_empty(
    &mut ordered,
    "enum",
    schema.enums.values().map(enum_value).collect(),
  );
  insert_or_empty(
    &mut ordered,
    "domain",
    schema.domains.values().map(domain_value).collect(),
  );
  insert_or_empty(
    &mut ordered,
    "composite",
    schema.composites.values().map(composite_value).collect(),
  );
  insert_or_empty(
    &mut ordered,
    "range",
    schema.ranges.values().map(range_value).collect(),
  );
  insert_or_empty(
    &mut ordered,
    "collation",
    schema.collations.values().map(collation_value).collect(),
  );
  insert_or_empty(
    &mut ordered,
    "sequence",
    schema.sequences.values().map(sequence_value).collect(),
  );
  insert_or_empty(
    &mut ordered,
    "table",
    schema.tables.values().map(table_value).collect(),
  );
  insert_or_empty(
    &mut ordered,
    "view",
    schema.views.values().map(view_value).collect(),
  );
  insert_or_empty(
    &mut ordered,
    "function",
    schema.functions.values().map(function_value).collect(),
  );
  insert_or_empty(
    &mut ordered,
    "procedure",
    schema.procedures.values().map(procedure_value).collect(),
  );
  insert_or_empty(
    &mut ordered,
    "trigger",
    schema.triggers.values().map(trigger_value).collect(),
  );
  insert_or_empty(
    &mut ordered,
    "policy",
    schema.policies.values().map(policy_value).collect(),
  );
  insert_or_empty(
    &mut ordered,
    "role",
    schema.roles.values().map(role_value).collect(),
  );
  insert_or_empty(
    &mut ordered,
    "grant",
    schema.grants.iter().map(grant_value).collect(),
  );
  insert_or_empty(
    &mut ordered,
    "default_privilege",
    schema
      .default_privileges
      .iter()
      .map(default_privilege_value)
      .collect(),
  );
  insert_or_empty(
    &mut ordered,
    "publication",
    schema.publications.values().map(publication_value).collect(),
  );
  insert_or_empty(
    &mut ordered,
    "subscription",
    schema.subscriptions.values().map(subscription_value).collect(),
  );
  insert_or_empty(
    &mut ordered,
    "statistics",
    schema.statistics.values().map(statistics_value).collect(),
  );
  insert_or_empty(&mut ordered, "raw", schema.raw.iter().map(raw_value).collect());
  insert_or_empty(
    &mut ordered,
    "ignore",
    schema.ignores.iter().map(ignore_value).collect(),
  );

  let text = toml::to_string_pretty(&Value::Table(ordered))
    .map_err(|error| Error::Schema(format!("failed to render TOML: {error}")))?;
  super::format::format_str(&text)
}
pub(super) fn default_value(value: &ir::DefaultValue) -> Value {
  match value {
    ir::DefaultValue::Bool(value) => Value::Boolean(*value),
    ir::DefaultValue::Integer(value) => Value::Integer(*value),
    ir::DefaultValue::Float(value) => Value::Float(*value),
    ir::DefaultValue::String(value) if value.is_empty() => table(vec![("expr", string("''"))]),
    ir::DefaultValue::String(value) => string(value),
    ir::DefaultValue::Array(values) => Value::Array(values.iter().map(default_value).collect()),
    ir::DefaultValue::Expr(expr) => table(vec![("expr", string(expr.as_str()))]),
  }
}

pub(super) fn scalar(value: &ir::Scalar) -> Value {
  match value {
    ir::Scalar::Bool(value) => Value::Boolean(*value),
    ir::Scalar::Integer(value) => Value::Integer(*value),
    ir::Scalar::Float(value) => Value::Float(*value),
    ir::Scalar::String(value) => string(value),
  }
}

pub(super) fn optional_scalar(value: Option<&ir::Scalar>) -> Value {
  value.map(scalar).unwrap_or_else(empty)
}

pub(super) fn scalar_map(values: &BTreeMap<String, ir::Scalar>) -> Value {
  Value::Table(
    values
      .iter()
      .map(|(key, value)| (key.clone(), scalar(value)))
      .collect(),
  )
}

pub(super) fn insert_or_empty(root: &mut Map<String, Value>, key: &str, values: Vec<Value>) {
  if !values.is_empty() {
    root.insert(
      key.to_string(),
      Value::Array(values.into_iter().map(prune).collect()),
    );
  }
}

pub(super) fn prune(value: Value) -> Value {
  match value {
    Value::Table(table) => Value::Table(
      table
        .into_iter()
        .filter_map(|(key, value)| {
          let value = prune(value);
          if matches!(&value, Value::String(text) if text.is_empty())
            || matches!(&value, Value::Array(values) if values.is_empty())
            || matches!(&value, Value::Table(table) if table.is_empty())
          {
            None
          } else {
            Some((key, value))
          }
        })
        .collect(),
    ),
    Value::Array(values) => Value::Array(values.into_iter().map(prune).collect()),
    other => other,
  }
}

pub(super) fn table(entries: Vec<(&'static str, Value)>) -> Value {
  Value::Table(
    entries
      .into_iter()
      .map(|(key, value)| (key.to_string(), value))
      .collect(),
  )
}

pub(super) fn string(value: &str) -> Value {
  Value::String(value.to_string())
}

pub(super) fn optional_string(value: Option<&str>) -> Value {
  value.map(string).unwrap_or_else(empty)
}

pub(super) fn optional_integer(value: Option<i64>) -> Value {
  value.map(Value::Integer).unwrap_or_else(empty)
}

pub(super) fn optional_float(value: Option<f64>) -> Value {
  value.map(Value::Float).unwrap_or_else(empty)
}

pub(super) fn empty() -> Value {
  Value::String(String::new())
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn full_fixture_round_trips_through_toml() {
    let raw = include_str!("../../../tests/fixtures/schema/full.toml");
    let path = std::path::Path::new("schema.toml");
    let first = crate::schema::resolve::resolve(crate::schema::parse::parse_str(raw, path).expect("parse"))
      .expect("resolve");
    let text = to_toml(&first).expect("render");
    let second =
      crate::schema::resolve::resolve(crate::schema::parse::parse_str(&text, path).expect("reparse"))
        .expect("reresolve");
    assert_eq!(first.tables.len(), second.tables.len(), "{text}");
    assert_eq!(first.enums, second.enums, "{text}");
    assert_eq!(first.functions, second.functions, "{text}");
  }
}
