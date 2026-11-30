//! Schema-level object definitions.

use schemars::JsonSchema;
use serde::{
  Deserialize,
  Serialize,
};

use super::types::DefaultValue;

/// A schema object.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SchemaDef {
  /// Schema name.
  pub name: String,
  /// Schema owner.
  #[serde(default)]
  pub authorization: Option<String>,
  /// Comment.
  #[serde(default)]
  pub comment: Option<String>,
}

/// An extension.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Extension {
  /// Extension name.
  pub name: String,
  /// Target schema.
  #[serde(default)]
  pub schema: Option<String>,
  /// Requested extension version.
  #[serde(default)]
  pub version: Option<String>,
  /// Comment.
  #[serde(default)]
  pub comment: Option<String>,
}

/// An enum type.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct EnumDef {
  /// Schema.
  #[serde(default)]
  pub schema: Option<String>,
  /// Type name.
  pub name: String,
  /// Values in declaration order.
  pub values: Vec<String>,
  /// Behavior when a value is removed.
  #[serde(default)]
  pub on_remove_value: Option<String>,
  /// Comment.
  #[serde(default)]
  pub comment: Option<String>,
}

/// A domain type.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Domain {
  /// Schema.
  #[serde(default)]
  pub schema: Option<String>,
  /// Domain name.
  pub name: String,
  /// Underlying type.
  #[serde(rename = "type")]
  pub ty: String,
  /// Add `not null`.
  #[serde(default)]
  pub not_null: Option<bool>,
  /// Default value.
  #[serde(default)]
  pub default: Option<DefaultValue>,
  /// Collation.
  #[serde(default)]
  pub collation: Option<String>,
  /// Domain constraints.
  #[serde(default)]
  pub constraint: Vec<DomainConstraint>,
  /// Comment.
  #[serde(default)]
  pub comment: Option<String>,
}

/// A domain check constraint.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct DomainConstraint {
  /// Constraint name.
  #[serde(default)]
  pub name: Option<String>,
  /// SQL expression.
  pub expr: String,
}

/// A composite type.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Composite {
  /// Schema.
  #[serde(default)]
  pub schema: Option<String>,
  /// Type name.
  pub name: String,
  /// Ordered fields.
  #[serde(default)]
  pub field: Vec<CompositeField>,
  /// Comment.
  #[serde(default)]
  pub comment: Option<String>,
}

/// A composite field.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CompositeField {
  /// Field name.
  pub name: String,
  /// Field type.
  #[serde(rename = "type")]
  pub ty: String,
  /// Collation.
  #[serde(default)]
  pub collation: Option<String>,
  /// Comment.
  #[serde(default)]
  pub comment: Option<String>,
}

/// A range type.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct RangeType {
  /// Schema.
  #[serde(default)]
  pub schema: Option<String>,
  /// Type name.
  pub name: String,
  /// Subtype.
  pub subtype: String,
  /// Subtype operator class.
  #[serde(default)]
  pub subtype_opclass: Option<String>,
  /// Collation.
  #[serde(default)]
  pub collation: Option<String>,
  /// Canonical function.
  #[serde(default)]
  pub canonical: Option<String>,
  /// Subtype diff function.
  #[serde(default)]
  pub subtype_diff: Option<String>,
  /// Multirange type name.
  #[serde(default)]
  pub multirange_type_name: Option<String>,
  /// Comment.
  #[serde(default)]
  pub comment: Option<String>,
}

/// A collation.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Collation {
  /// Schema.
  #[serde(default)]
  pub schema: Option<String>,
  /// Collation name.
  pub name: String,
  /// Locale.
  pub locale: String,
  /// Provider (`libc`, `icu`, `builtin`).
  #[serde(default)]
  pub provider: Option<String>,
  /// Deterministic flag.
  #[serde(default)]
  pub deterministic: Option<bool>,
  /// Comment.
  #[serde(default)]
  pub comment: Option<String>,
}

/// A standalone sequence.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Sequence {
  /// Schema.
  #[serde(default)]
  pub schema: Option<String>,
  /// Sequence name.
  pub name: String,
  /// Start value.
  #[serde(default)]
  pub start: Option<i64>,
  /// Increment.
  #[serde(default)]
  pub increment: Option<i64>,
  /// Minimum value.
  #[serde(default, rename = "min")]
  pub min_value: Option<i64>,
  /// Maximum value.
  #[serde(default, rename = "max")]
  pub max_value: Option<i64>,
  /// Cache size.
  #[serde(default)]
  pub cache: Option<i64>,
  /// Cycle flag.
  #[serde(default)]
  pub cycle: Option<bool>,
  /// Column that owns the sequence.
  #[serde(default)]
  pub owned_by: Option<OwnedBy>,
  /// Comment.
  #[serde(default)]
  pub comment: Option<String>,
}

/// Sequence ownership.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct OwnedBy {
  /// Schema.
  #[serde(default)]
  pub schema: Option<String>,
  /// Table.
  pub table: String,
  /// Column.
  pub column: String,
}
