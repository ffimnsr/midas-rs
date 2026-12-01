//! Render the resolved IR back to canonical TOML.

use std::collections::BTreeMap;

use toml::map::Map;
use toml::Value;

use super::ir;
use crate::{
  Error,
  Result,
};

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

  let text = toml::to_string_pretty(&Value::Table(ordered))
    .map_err(|error| Error::Schema(format!("failed to render TOML: {error}")))?;
  super::format::format_str(&text)
}

fn enum_value(item: &ir::EnumType) -> Value {
  table(vec![
    ("schema", optional_string(item.name.schema.as_deref())),
    ("name", string(&item.name.name)),
    (
      "values",
      Value::Array(item.values.iter().map(|v| string(v)).collect()),
    ),
    (
      "on_remove_value",
      optional_string(item.on_remove_value.as_deref()),
    ),
    ("comment", optional_string(item.comment.as_deref())),
  ])
}

fn domain_value(item: &ir::DomainType) -> Value {
  table(vec![
    ("schema", optional_string(item.name.schema.as_deref())),
    ("name", string(&item.name.name)),
    ("type", string(&item.ty.to_string())),
    ("not_null", Value::Boolean(item.not_null)),
    (
      "default",
      item.default.as_ref().map(default_value).unwrap_or_else(empty),
    ),
    (
      "collation",
      item
        .collation
        .as_ref()
        .map(|name| string(&name.display_name()))
        .unwrap_or_else(empty),
    ),
    (
      "constraint",
      Value::Array(
        item
          .constraints
          .iter()
          .map(|constraint| {
            table(vec![
              ("name", optional_string(constraint.name.as_deref())),
              ("expr", string(constraint.expr.as_str())),
            ])
          })
          .collect(),
      ),
    ),
    ("comment", optional_string(item.comment.as_deref())),
  ])
}

fn composite_value(item: &ir::CompositeType) -> Value {
  table(vec![
    ("schema", optional_string(item.name.schema.as_deref())),
    ("name", string(&item.name.name)),
    (
      "field",
      Value::Array(
        item
          .fields
          .iter()
          .map(|field| {
            table(vec![
              ("name", string(&field.name)),
              ("type", string(&field.ty.to_string())),
              (
                "collation",
                field
                  .collation
                  .as_ref()
                  .map(|name| string(&name.display_name()))
                  .unwrap_or_else(empty),
              ),
              ("comment", optional_string(field.comment.as_deref())),
            ])
          })
          .collect(),
      ),
    ),
    ("comment", optional_string(item.comment.as_deref())),
  ])
}

fn range_value(item: &ir::RangeType) -> Value {
  table(vec![
    ("schema", optional_string(item.name.schema.as_deref())),
    ("name", string(&item.name.name)),
    ("subtype", string(&item.subtype.to_string())),
    (
      "subtype_opclass",
      optional_string(item.subtype_opclass.as_deref()),
    ),
    (
      "collation",
      item
        .collation
        .as_ref()
        .map(|name| string(&name.display_name()))
        .unwrap_or_else(empty),
    ),
    (
      "multirange_type_name",
      item
        .multirange_type_name
        .as_ref()
        .map(|name| string(&name.display_name()))
        .unwrap_or_else(empty),
    ),
    ("comment", optional_string(item.comment.as_deref())),
  ])
}

fn collation_value(item: &ir::Collation) -> Value {
  table(vec![
    ("schema", optional_string(item.name.schema.as_deref())),
    ("name", string(&item.name.name)),
    ("locale", string(&item.locale)),
    ("provider", optional_string(item.provider.as_deref())),
    ("deterministic", Value::Boolean(item.deterministic)),
    ("comment", optional_string(item.comment.as_deref())),
  ])
}

fn sequence_value(item: &ir::Sequence) -> Value {
  table(vec![
    ("schema", optional_string(item.name.schema.as_deref())),
    ("name", string(&item.name.name)),
    ("start", optional_integer(item.start)),
    ("increment", optional_integer(item.increment)),
    ("min", optional_integer(item.min_value)),
    ("max", optional_integer(item.max_value)),
    ("cache", optional_integer(item.cache)),
    ("cycle", Value::Boolean(item.cycle)),
    (
      "owned_by",
      item
        .owned_by
        .as_ref()
        .map(|owned| {
          table(vec![
            ("schema", optional_string(owned.table.schema.as_deref())),
            ("table", string(&owned.table.name)),
            ("column", string(&owned.column)),
          ])
        })
        .unwrap_or_else(empty),
    ),
    ("comment", optional_string(item.comment.as_deref())),
  ])
}

fn table_value(item: &ir::Table) -> Value {
  table(vec![
    ("schema", optional_string(item.name.schema.as_deref())),
    ("name", string(&item.name.name)),
    ("comment", optional_string(item.comment.as_deref())),
    (
      "primary_key",
      item
        .primary_key
        .as_ref()
        .map(|columns| Value::Array(columns.iter().map(|c| string(c)).collect()))
        .unwrap_or_else(empty),
    ),
    ("unlogged", Value::Boolean(item.unlogged)),
    ("row_level_security", Value::Boolean(item.row_level_security)),
    (
      "force_row_level_security",
      Value::Boolean(item.force_row_level_security),
    ),
    (
      "replica_identity",
      optional_string(item.replica_identity.as_deref()),
    ),
    ("tablespace", optional_string(item.tablespace.as_deref())),
    ("access_method", optional_string(item.access_method.as_deref())),
    ("options", scalar_map(&item.options)),
    (
      "inherits",
      Value::Array(item.inherits.iter().map(|n| string(&n.display_name())).collect()),
    ),
    (
      "column",
      Value::Array(item.columns.values().map(column_value).collect()),
    ),
    (
      "constraint",
      Value::Array(item.constraints.iter().map(constraint_value).collect()),
    ),
    (
      "index",
      Value::Array(item.indexes.iter().map(index_value).collect()),
    ),
    (
      "partition_by",
      item
        .partition_by
        .as_ref()
        .map(|partition| {
          table(vec![
            ("strategy", string(&partition.strategy)),
            (
              "columns",
              Value::Array(partition.columns.iter().map(|c| string(c)).collect()),
            ),
          ])
        })
        .unwrap_or_else(empty),
    ),
    (
      "partition",
      Value::Array(item.partitions.iter().map(partition_value).collect()),
    ),
    ("was", optional_string(item.was.as_deref())),
  ])
}

fn column_value(item: &ir::Column) -> Value {
  table(vec![
    ("name", string(&item.name)),
    ("type", string(&item.ty.to_string())),
    ("nullable", Value::Boolean(item.nullable)),
    (
      "default",
      item.default.as_ref().map(default_value).unwrap_or_else(empty),
    ),
    (
      "identity",
      item
        .identity
        .as_ref()
        .map(|identity| {
          table(vec![
            ("always", Value::Boolean(identity.always)),
            ("start", optional_integer(identity.start)),
            ("increment", optional_integer(identity.increment)),
            ("min", optional_integer(identity.min_value)),
            ("max", optional_integer(identity.max_value)),
            ("cache", optional_integer(identity.cache)),
            ("cycle", Value::Boolean(identity.cycle)),
          ])
        })
        .unwrap_or_else(empty),
    ),
    (
      "generated",
      item
        .generated
        .as_ref()
        .map(|generated| {
          table(vec![
            ("expr", string(generated.expr.as_str())),
            ("stored", Value::Boolean(generated.stored)),
          ])
        })
        .unwrap_or_else(empty),
    ),
    (
      "collation",
      item
        .collation
        .as_ref()
        .map(|name| string(&name.display_name()))
        .unwrap_or_else(empty),
    ),
    ("compression", optional_string(item.compression.as_deref())),
    ("storage", optional_string(item.storage.as_deref())),
    ("comment", optional_string(item.comment.as_deref())),
    ("was", optional_string(item.was.as_deref())),
  ])
}

fn constraint_value(item: &ir::Constraint) -> Value {
  let kind = match item.kind {
    ir::ConstraintType::PrimaryKey => "primary_key",
    ir::ConstraintType::Unique => "unique",
    ir::ConstraintType::Check => "check",
    ir::ConstraintType::ForeignKey => "foreign_key",
    ir::ConstraintType::Exclude => "exclude",
  };
  let mut entries = vec![
    ("name", string(&item.name)),
    ("type", string(kind)),
    (
      "columns",
      Value::Array(item.columns.iter().map(|c| string(c)).collect()),
    ),
    (
      "references",
      item
        .references
        .as_ref()
        .map(|reference| {
          table(vec![
            ("schema", optional_string(reference.table.schema.as_deref())),
            ("table", string(&reference.table.name)),
            (
              "columns",
              Value::Array(reference.columns.iter().map(|c| string(c)).collect()),
            ),
          ])
        })
        .unwrap_or_else(empty),
    ),
    ("on_delete", optional_string(item.on_delete.as_deref())),
    ("on_update", optional_string(item.on_update.as_deref())),
    ("match", optional_string(item.match_type.as_deref())),
    ("deferrable", Value::Boolean(item.deferrable)),
    ("initially_deferred", Value::Boolean(item.initially_deferred)),
    ("not_valid", Value::Boolean(item.not_valid)),
    (
      "expr",
      item
        .expr
        .as_ref()
        .map(|e| string(e.as_str()))
        .unwrap_or_else(empty),
    ),
    ("nulls_not_distinct", Value::Boolean(item.nulls_not_distinct)),
    ("no_inherit", Value::Boolean(item.no_inherit)),
    ("method", optional_string(item.method.as_deref())),
    (
      "elements",
      Value::Array(
        item
          .elements
          .iter()
          .map(|element| {
            table(vec![
              (
                "column",
                element.column.as_deref().map(string).unwrap_or_else(empty),
              ),
              (
                "expr",
                element
                  .expr
                  .as_ref()
                  .map(|e| string(e.as_str()))
                  .unwrap_or_else(empty),
              ),
              ("operator", string(&element.operator)),
              ("opclass", optional_string(element.opclass.as_deref())),
            ])
          })
          .collect(),
      ),
    ),
    (
      "where",
      item
        .where_clause
        .as_ref()
        .map(|e| string(e.as_str()))
        .unwrap_or_else(empty),
    ),
  ];
  entries.retain(|(_, value)| !matches!(value, Value::String(value) if value.is_empty()));
  table(entries)
}

fn index_value(item: &ir::Index) -> Value {
  table(vec![
    ("name", string(&item.name.name)),
    ("method", optional_string(item.method.as_deref())),
    ("unique", Value::Boolean(item.unique)),
    (
      "columns",
      Value::Array(item.columns.iter().map(index_element_value).collect()),
    ),
    (
      "include",
      Value::Array(item.include.iter().map(|c| string(c)).collect()),
    ),
    (
      "where",
      item
        .where_clause
        .as_ref()
        .map(|e| string(e.as_str()))
        .unwrap_or_else(empty),
    ),
    ("with", scalar_map(&item.with)),
    ("tablespace", optional_string(item.tablespace.as_deref())),
    ("concurrent", Value::Boolean(item.concurrent)),
    ("nulls_not_distinct", Value::Boolean(item.nulls_not_distinct)),
  ])
}

fn index_element_value(item: &ir::IndexElement) -> Value {
  if let Some(column) = &item.column {
    if item.order.is_none() && item.nulls.is_none() && item.opclass.is_none() && item.collation.is_none() {
      return string(column);
    }
  }
  table(vec![
    ("column", item.column.as_deref().map(string).unwrap_or_else(empty)),
    (
      "expr",
      item
        .expr
        .as_ref()
        .map(|e| string(e.as_str()))
        .unwrap_or_else(empty),
    ),
    ("order", optional_string(item.order.as_deref())),
    ("nulls", optional_string(item.nulls.as_deref())),
    ("opclass", optional_string(item.opclass.as_deref())),
    (
      "collation",
      item
        .collation
        .as_ref()
        .map(|name| string(&name.display_name()))
        .unwrap_or_else(empty),
    ),
  ])
}

fn partition_value(item: &ir::Partition) -> Value {
  table(vec![
    ("name", string(&item.name)),
    (
      "bound",
      table(vec![
        ("from", optional_scalar(item.bound.from.as_ref())),
        ("to", optional_scalar(item.bound.to.as_ref())),
        ("min", Value::Boolean(item.bound.min)),
        ("max", Value::Boolean(item.bound.max)),
        ("default", Value::Boolean(item.bound.default)),
        (
          "values",
          Value::Array(item.bound.values.iter().map(scalar).collect()),
        ),
        ("modulus", optional_integer(item.bound.modulus)),
        ("remainder", optional_integer(item.bound.remainder)),
      ]),
    ),
  ])
}

fn view_value(item: &ir::View) -> Value {
  table(vec![
    ("schema", optional_string(item.name.schema.as_deref())),
    ("name", string(&item.name.name)),
    ("materialized", Value::Boolean(item.materialized)),
    ("definition", string(item.definition.as_str())),
    ("with_data", Value::Boolean(item.with_data)),
    ("options", scalar_map(&item.options)),
    ("check_option", optional_string(item.check_option.as_deref())),
    (
      "index",
      Value::Array(item.indexes.iter().map(index_value).collect()),
    ),
    ("comment", optional_string(item.comment.as_deref())),
  ])
}

fn function_value(item: &ir::Function) -> Value {
  table(vec![
    ("schema", optional_string(item.key.name.schema.as_deref())),
    ("name", string(&item.key.name.name)),
    (
      "args",
      Value::Array(item.args.iter().map(function_arg_value).collect()),
    ),
    (
      "returns",
      item
        .returns
        .as_ref()
        .map(|ty| string(&ty.to_string()))
        .unwrap_or_else(empty),
    ),
    ("language", string(&item.language)),
    ("body", string(item.body.as_str())),
    ("volatility", optional_string(item.volatility.as_deref())),
    ("security", optional_string(item.security.as_deref())),
    ("strict", Value::Boolean(item.strict)),
    ("leakproof", Value::Boolean(item.leakproof)),
    ("parallel", optional_string(item.parallel.as_deref())),
    ("cost", optional_float(item.cost)),
    ("rows", optional_float(item.rows)),
    ("set", Value::Array(item.set.iter().map(|s| string(s)).collect())),
    ("comment", optional_string(item.comment.as_deref())),
  ])
}

fn procedure_value(item: &ir::Procedure) -> Value {
  table(vec![
    ("schema", optional_string(item.key.name.schema.as_deref())),
    ("name", string(&item.key.name.name)),
    (
      "args",
      Value::Array(item.args.iter().map(function_arg_value).collect()),
    ),
    ("language", string(&item.language)),
    ("body", string(item.body.as_str())),
    ("security", optional_string(item.security.as_deref())),
    ("strict", Value::Boolean(item.strict)),
    ("leakproof", Value::Boolean(item.leakproof)),
    ("parallel", optional_string(item.parallel.as_deref())),
    ("cost", optional_float(item.cost)),
    ("set", Value::Array(item.set.iter().map(|s| string(s)).collect())),
    ("comment", optional_string(item.comment.as_deref())),
  ])
}

fn function_arg_value(item: &ir::FunctionArg) -> Value {
  table(vec![
    ("name", optional_string(item.name.as_deref())),
    ("type", string(&item.ty.to_string())),
    (
      "default",
      item.default.as_ref().map(default_value).unwrap_or_else(empty),
    ),
    ("mode", optional_string(item.mode.as_deref())),
  ])
}

fn trigger_value(item: &ir::Trigger) -> Value {
  table(vec![
    ("schema", optional_string(item.name.schema.as_deref())),
    ("name", string(&item.name.name)),
    ("table", string(&item.table.display_name())),
    ("timing", string(&item.timing)),
    (
      "events",
      Value::Array(item.events.iter().map(|e| string(e)).collect()),
    ),
    ("for_each", string(&item.for_each)),
    (
      "when",
      item
        .when_clause
        .as_ref()
        .map(|e| string(e.as_str()))
        .unwrap_or_else(empty),
    ),
    (
      "execute",
      table(vec![
        ("function", string(&item.execute.function.display_name())),
        (
          "args",
          Value::Array(item.execute.args.iter().map(|a| string(a)).collect()),
        ),
      ]),
    ),
    (
      "referencing",
      item
        .referencing
        .as_ref()
        .map(|referencing| {
          table(vec![
            ("old_table", optional_string(referencing.old_table.as_deref())),
            ("new_table", optional_string(referencing.new_table.as_deref())),
          ])
        })
        .unwrap_or_else(empty),
    ),
    ("comment", optional_string(item.comment.as_deref())),
  ])
}

fn policy_value(item: &ir::Policy) -> Value {
  table(vec![
    ("schema", optional_string(item.name.schema.as_deref())),
    ("name", string(&item.name.name)),
    ("table", string(&item.table.display_name())),
    ("command", string(&item.command)),
    ("permissive", Value::Boolean(item.permissive)),
    (
      "roles",
      Value::Array(item.roles.iter().map(|r| string(r)).collect()),
    ),
    (
      "using",
      item
        .using
        .as_ref()
        .map(|e| string(e.as_str()))
        .unwrap_or_else(empty),
    ),
    (
      "with_check",
      item
        .with_check
        .as_ref()
        .map(|e| string(e.as_str()))
        .unwrap_or_else(empty),
    ),
    ("comment", optional_string(item.comment.as_deref())),
  ])
}

fn role_value(item: &ir::Role) -> Value {
  table(vec![
    ("name", string(&item.name)),
    ("login", Value::Boolean(item.login)),
    ("inherit", Value::Boolean(item.inherit)),
    ("superuser", Value::Boolean(item.superuser)),
    ("createdb", Value::Boolean(item.createdb)),
    ("createrole", Value::Boolean(item.createrole)),
    ("replication", Value::Boolean(item.replication)),
    (
      "connection_limit",
      optional_integer(item.connection_limit.map(i64::from)),
    ),
    (
      "member_of",
      Value::Array(item.member_of.iter().map(|r| string(r)).collect()),
    ),
    ("comment", optional_string(item.comment.as_deref())),
  ])
}

fn grant_value(item: &ir::Grant) -> Value {
  table(vec![
    ("on", string(&item.on)),
    ("to", Value::Array(item.to.iter().map(|r| string(r)).collect())),
    (
      "privileges",
      Value::Array(item.privileges.iter().map(|p| string(p)).collect()),
    ),
    (
      "columns",
      Value::Array(item.columns.iter().map(|c| string(c)).collect()),
    ),
  ])
}

fn default_privilege_value(item: &ir::DefaultPrivilege) -> Value {
  table(vec![
    ("in_schema", string(&item.in_schema)),
    ("on_type", string(&item.on_type)),
    ("to", Value::Array(item.to.iter().map(|r| string(r)).collect())),
    (
      "privileges",
      Value::Array(item.privileges.iter().map(|p| string(p)).collect()),
    ),
  ])
}

fn publication_value(item: &ir::Publication) -> Value {
  table(vec![
    ("name", string(&item.name)),
    ("all_tables", Value::Boolean(item.all_tables)),
    (
      "tables",
      Value::Array(item.tables.iter().map(|t| string(&t.display_name())).collect()),
    ),
    (
      "publish",
      Value::Array(item.publish.iter().map(|p| string(p)).collect()),
    ),
    (
      "publish_via_partition_root",
      Value::Boolean(item.publish_via_partition_root),
    ),
  ])
}

fn subscription_value(item: &ir::Subscription) -> Value {
  let connection = match &item.connection {
    ir::Secret::Value(value) => string(value),
    ir::Secret::Env(env) => table(vec![("env", string(&env.env))]),
  };
  table(vec![
    ("name", string(&item.name)),
    ("connection", connection),
    (
      "publications",
      Value::Array(item.publications.iter().map(|p| string(p)).collect()),
    ),
    ("enabled", Value::Boolean(item.enabled)),
  ])
}

fn statistics_value(item: &ir::Statistics) -> Value {
  table(vec![
    ("schema", optional_string(item.name.schema.as_deref())),
    ("name", string(&item.name.name)),
    ("table", string(&item.table.display_name())),
    (
      "kinds",
      Value::Array(item.kinds.iter().map(|k| string(k)).collect()),
    ),
    (
      "columns",
      Value::Array(item.columns.iter().map(|c| string(c)).collect()),
    ),
    ("comment", optional_string(item.comment.as_deref())),
  ])
}

fn raw_value(item: &ir::Raw) -> Value {
  table(vec![
    ("name", string(&item.name)),
    (
      "dialects",
      Value::Array(item.dialects.iter().map(|d| string(d)).collect()),
    ),
    ("transaction", Value::Boolean(item.transaction)),
    ("order", optional_integer(item.order)),
    ("up", string(item.up.as_str())),
    (
      "down",
      item
        .down
        .as_ref()
        .map(|d| string(d.as_str()))
        .unwrap_or_else(empty),
    ),
  ])
}

fn default_value(value: &ir::DefaultValue) -> Value {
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

fn scalar(value: &ir::Scalar) -> Value {
  match value {
    ir::Scalar::Bool(value) => Value::Boolean(*value),
    ir::Scalar::Integer(value) => Value::Integer(*value),
    ir::Scalar::Float(value) => Value::Float(*value),
    ir::Scalar::String(value) => string(value),
  }
}

fn optional_scalar(value: Option<&ir::Scalar>) -> Value {
  value.map(scalar).unwrap_or_else(empty)
}

fn scalar_map(values: &BTreeMap<String, ir::Scalar>) -> Value {
  Value::Table(
    values
      .iter()
      .map(|(key, value)| (key.clone(), scalar(value)))
      .collect(),
  )
}

fn insert_or_empty(root: &mut Map<String, Value>, key: &str, values: Vec<Value>) {
  if !values.is_empty() {
    root.insert(
      key.to_string(),
      Value::Array(values.into_iter().map(prune).collect()),
    );
  }
}

fn prune(value: Value) -> Value {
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

fn table(entries: Vec<(&'static str, Value)>) -> Value {
  Value::Table(
    entries
      .into_iter()
      .map(|(key, value)| (key.to_string(), value))
      .collect(),
  )
}

fn string(value: &str) -> Value {
  Value::String(value.to_string())
}

fn optional_string(value: Option<&str>) -> Value {
  value.map(string).unwrap_or_else(empty)
}

fn optional_integer(value: Option<i64>) -> Value {
  value.map(Value::Integer).unwrap_or_else(empty)
}

fn optional_float(value: Option<f64>) -> Value {
  value.map(Value::Float).unwrap_or_else(empty)
}

fn empty() -> Value {
  Value::String(String::new())
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn full_fixture_round_trips_through_toml() {
    let raw = include_str!("../../tests/fixtures/schema/full.toml");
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
