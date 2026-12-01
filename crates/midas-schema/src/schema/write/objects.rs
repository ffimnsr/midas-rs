use toml::Value;

use super::*;

pub(super) fn enum_value(item: &ir::EnumType) -> Value {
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

pub(super) fn domain_value(item: &ir::DomainType) -> Value {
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

pub(super) fn composite_value(item: &ir::CompositeType) -> Value {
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

pub(super) fn range_value(item: &ir::RangeType) -> Value {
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
      "canonical",
      item
        .canonical
        .as_ref()
        .map(|name| string(&name.display_name()))
        .unwrap_or_else(empty),
    ),
    (
      "subtype_diff",
      item
        .subtype_diff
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

pub(super) fn collation_value(item: &ir::Collation) -> Value {
  table(vec![
    ("schema", optional_string(item.name.schema.as_deref())),
    ("name", string(&item.name.name)),
    ("locale", string(&item.locale)),
    ("provider", optional_string(item.provider.as_deref())),
    ("deterministic", Value::Boolean(item.deterministic)),
    ("comment", optional_string(item.comment.as_deref())),
  ])
}

pub(super) fn sequence_value(item: &ir::Sequence) -> Value {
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
