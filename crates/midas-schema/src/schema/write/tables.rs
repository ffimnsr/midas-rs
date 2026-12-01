use toml::Value;

use super::*;

pub(super) fn table_value(item: &ir::Table) -> Value {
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

pub(super) fn column_value(item: &ir::Column) -> Value {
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
      "using",
      item
        .using
        .as_ref()
        .map(|expr| string(expr.as_str()))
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

pub(super) fn constraint_value(item: &ir::Constraint) -> Value {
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

pub(super) fn index_value(item: &ir::Index) -> Value {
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

pub(super) fn index_element_value(item: &ir::IndexElement) -> Value {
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

pub(super) fn partition_value(item: &ir::Partition) -> Value {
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
