//! Type-level IR objects.

use serde::{
  Deserialize,
  Serialize,
};

use super::names::{
  QualifiedColumn,
  QualifiedName,
};
use super::values::DefaultValue;
use crate::schema::expr::SqlExpr;
use crate::schema::types::PgType;

/// An extension.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
#[serde(deny_unknown_fields)]
pub struct Extension {
  /// Extension name.
  pub name: String,
  /// Target schema.
  pub schema: Option<String>,
  /// Version.
  pub version: Option<String>,
  /// Comment.
  pub comment: Option<String>,
}

/// An enum type.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
#[serde(deny_unknown_fields)]
pub struct EnumType {
  /// Qualified name.
  pub name: QualifiedName,
  /// Values in order.
  pub values: Vec<String>,
  /// Removal behavior.
  pub on_remove_value: Option<String>,
  /// Comment.
  pub comment: Option<String>,
}

/// A domain type.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
#[serde(deny_unknown_fields)]
pub struct DomainType {
  /// Qualified name.
  pub name: QualifiedName,
  /// Underlying type.
  pub ty: PgType,
  /// Not-null flag.
  pub not_null: bool,
  /// Default value.
  pub default: Option<DefaultValue>,
  /// Collation.
  pub collation: Option<QualifiedName>,
  /// Constraints.
  pub constraints: Vec<DomainConstraint>,
  /// Comment.
  pub comment: Option<String>,
}

/// A domain constraint.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
#[serde(deny_unknown_fields)]
pub struct DomainConstraint {
  /// Constraint name.
  pub name: Option<String>,
  /// Expression.
  pub expr: SqlExpr,
}

/// A composite type.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
#[serde(deny_unknown_fields)]
pub struct CompositeType {
  /// Qualified name.
  pub name: QualifiedName,
  /// Fields.
  pub fields: Vec<CompositeField>,
  /// Comment.
  pub comment: Option<String>,
}

/// A composite field.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
#[serde(deny_unknown_fields)]
pub struct CompositeField {
  /// Field name.
  pub name: String,
  /// Field type.
  pub ty: PgType,
  /// Collation.
  pub collation: Option<QualifiedName>,
  /// Comment.
  pub comment: Option<String>,
}

/// A range type.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
#[serde(deny_unknown_fields)]
pub struct RangeType {
  /// Qualified name.
  pub name: QualifiedName,
  /// Subtype.
  pub subtype: PgType,
  /// Subtype opclass.
  pub subtype_opclass: Option<String>,
  /// Collation.
  pub collation: Option<QualifiedName>,
  /// Canonical function.
  pub canonical: Option<QualifiedName>,
  /// Subtype diff function.
  pub subtype_diff: Option<QualifiedName>,
  /// Multirange type name.
  pub multirange_type_name: Option<QualifiedName>,
  /// Comment.
  pub comment: Option<String>,
}

/// A collation.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
#[serde(deny_unknown_fields)]
pub struct Collation {
  /// Qualified name.
  pub name: QualifiedName,
  /// Locale.
  pub locale: String,
  /// Provider.
  pub provider: Option<String>,
  /// Deterministic flag.
  pub deterministic: bool,
  /// Comment.
  pub comment: Option<String>,
}

/// A sequence.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
#[serde(deny_unknown_fields)]
pub struct Sequence {
  /// Qualified name.
  pub name: QualifiedName,
  /// Start.
  pub start: Option<i64>,
  /// Increment.
  pub increment: Option<i64>,
  /// Minimum.
  pub min_value: Option<i64>,
  /// Maximum.
  pub max_value: Option<i64>,
  /// Cache.
  pub cache: Option<i64>,
  /// Cycle.
  pub cycle: bool,
  /// Ownership.
  pub owned_by: Option<QualifiedColumn>,
  /// Comment.
  pub comment: Option<String>,
}
