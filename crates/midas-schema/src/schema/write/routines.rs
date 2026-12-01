use toml::Value;

use super::*;

pub(super) fn view_value(item: &ir::View) -> Value {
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

pub(super) fn function_value(item: &ir::Function) -> Value {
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

pub(super) fn procedure_value(item: &ir::Procedure) -> Value {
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

pub(super) fn function_arg_value(item: &ir::FunctionArg) -> Value {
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

pub(super) fn trigger_value(item: &ir::Trigger) -> Value {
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
    (
      "constraint",
      item
        .constraint
        .as_ref()
        .map(|constraint| {
          table(vec![
            ("deferrable", Value::Boolean(constraint.deferrable)),
            (
              "initially_deferred",
              Value::Boolean(constraint.initially_deferred),
            ),
          ])
        })
        .unwrap_or_else(empty),
    ),
    ("comment", optional_string(item.comment.as_deref())),
  ])
}

pub(super) fn policy_value(item: &ir::Policy) -> Value {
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

pub(super) fn role_value(item: &ir::Role) -> Value {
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
      "password",
      item
        .password
        .as_ref()
        .map(|secret| match secret {
          ir::Secret::Value(value) => string(value),
          ir::Secret::Env(env) => table(vec![("env", string(&env.env))]),
        })
        .unwrap_or_else(empty),
    ),
    (
      "member_of",
      Value::Array(item.member_of.iter().map(|r| string(r)).collect()),
    ),
    ("comment", optional_string(item.comment.as_deref())),
  ])
}

pub(super) fn grant_value(item: &ir::Grant) -> Value {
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

pub(super) fn default_privilege_value(item: &ir::DefaultPrivilege) -> Value {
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

pub(super) fn publication_value(item: &ir::Publication) -> Value {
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

pub(super) fn subscription_value(item: &ir::Subscription) -> Value {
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

pub(super) fn statistics_value(item: &ir::Statistics) -> Value {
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

pub(super) fn raw_value(item: &ir::Raw) -> Value {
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

pub(super) fn ignore_value(item: &ir::Ignore) -> Value {
  table(vec![
    ("object", string(&item.object)),
    ("schema", optional_string(item.schema.as_deref())),
    ("name", string(&item.name)),
    ("reason", optional_string(item.reason.as_deref())),
  ])
}
