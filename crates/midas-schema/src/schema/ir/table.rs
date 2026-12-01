//! Table, column, constraint, index, and partition IR.

use std::collections::BTreeMap;

use indexmap::IndexMap;

use serde::{
  Deserialize,
  Serialize,
};

use super::names::QualifiedName;
use super::values::{
  DefaultValue,
  Scalar,
};
use crate::schema::expr::SqlExpr;
use crate::schema::types::PgType;

/// A table.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
#[serde(deny_unknown_fields)]
pub struct Table {
  /// Qualified name.
  pub name: QualifiedName,
  /// Comment.
  pub comment: Option<String>,
  /// Primary-key columns.
  pub primary_key: Option<Vec<String>>,
  /// Unlogged.
  pub unlogged: bool,
  /// Row-level security.
  pub row_level_security: bool,
  /// Forced row-level security.
  pub force_row_level_security: bool,
  /// Replica identity.
  pub replica_identity: Option<String>,
  /// Tablespace.
  pub tablespace: Option<String>,
  /// Access method.
  pub access_method: Option<String>,
  /// Storage options.
  pub options: BTreeMap<String, Scalar>,
  /// Parent tables.
  pub inherits: Vec<QualifiedName>,
  /// Columns in order.
  pub columns: IndexMap<String, Column>,
  /// Constraints.
  pub constraints: Vec<Constraint>,
  /// Indexes.
  pub indexes: Vec<Index>,
  /// Partition strategy.
  pub partition_by: Option<PartitionBy>,
  /// Partitions.
  pub partitions: Vec<Partition>,
  /// Previous name.
  pub was: Option<String>,
}

/// A table column.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
#[serde(deny_unknown_fields)]
pub struct Column {
  /// Column name.
  pub name: String,
  /// Type.
  pub ty: PgType,
  /// Nullability.
  pub nullable: bool,
  /// Default.
  pub default: Option<DefaultValue>,
  /// Identity settings.
  pub identity: Option<Identity>,
  /// Generated expression.
  pub generated: Option<Generated>,
  /// Expression used for an explicit type change.
  pub using: Option<SqlExpr>,
  /// Collation.
  pub collation: Option<QualifiedName>,
  /// Compression.
  pub compression: Option<String>,
  /// Storage.
  pub storage: Option<String>,
  /// Comment.
  pub comment: Option<String>,
  /// Previous name.
  pub was: Option<String>,
}

/// Identity column settings.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
#[serde(deny_unknown_fields)]
pub struct Identity {
  /// Generated always.
  pub always: bool,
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
}

/// Generated column.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
#[serde(deny_unknown_fields)]
pub struct Generated {
  /// Expression.
  pub expr: SqlExpr,
  /// Stored flag.
  pub stored: bool,
}

/// A table constraint.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
#[serde(deny_unknown_fields)]
pub struct Constraint {
  /// Constraint name.
  pub name: String,
  /// Kind.
  pub kind: ConstraintType,
  /// Columns.
  pub columns: Vec<String>,
  /// Foreign-key target.
  pub references: Option<ForeignKey>,
  /// ON DELETE.
  pub on_delete: Option<String>,
  /// ON UPDATE.
  pub on_update: Option<String>,
  /// MATCH.
  pub match_type: Option<String>,
  /// Deferrable.
  pub deferrable: bool,
  /// Initially deferred.
  pub initially_deferred: bool,
  /// Not valid.
  pub not_valid: bool,
  /// Check expression.
  pub expr: Option<SqlExpr>,
  /// Nulls not distinct.
  pub nulls_not_distinct: bool,
  /// No inherit.
  pub no_inherit: bool,
  /// Exclusion method.
  pub method: Option<String>,
  /// Exclusion elements.
  pub elements: Vec<ExcludeElement>,
  /// Partial predicate.
  pub where_clause: Option<SqlExpr>,
}

/// Constraint kind.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub enum ConstraintType {
  /// Primary key.
  PrimaryKey,
  /// Unique.
  Unique,
  /// Check.
  Check,
  /// Foreign key.
  ForeignKey,
  /// Exclusion.
  Exclude,
}

/// A foreign-key reference.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
#[serde(deny_unknown_fields)]
pub struct ForeignKey {
  /// Target table.
  pub table: QualifiedName,
  /// Target columns.
  pub columns: Vec<String>,
}

/// One exclusion element.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
#[serde(deny_unknown_fields)]
pub struct ExcludeElement {
  /// Column.
  pub column: Option<String>,
  /// Expression.
  pub expr: Option<SqlExpr>,
  /// Operator.
  pub operator: String,
  /// Opclass.
  pub opclass: Option<String>,
}

/// An index.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
#[serde(deny_unknown_fields)]
pub struct Index {
  /// Qualified name.
  pub name: QualifiedName,
  /// Table or materialized view.
  pub table: QualifiedName,
  /// Method.
  pub method: Option<String>,
  /// Unique.
  pub unique: bool,
  /// Elements.
  pub columns: Vec<IndexElement>,
  /// Included columns.
  pub include: Vec<String>,
  /// Predicate.
  pub where_clause: Option<SqlExpr>,
  /// Storage parameters.
  pub with: BTreeMap<String, Scalar>,
  /// Tablespace.
  pub tablespace: Option<String>,
  /// Concurrent build.
  pub concurrent: bool,
  /// Nulls not distinct.
  pub nulls_not_distinct: bool,
}

/// One index element.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
#[serde(deny_unknown_fields)]
pub struct IndexElement {
  /// Column.
  pub column: Option<String>,
  /// Expression.
  pub expr: Option<SqlExpr>,
  /// Order.
  pub order: Option<String>,
  /// Null ordering.
  pub nulls: Option<String>,
  /// Opclass.
  pub opclass: Option<String>,
  /// Collation.
  pub collation: Option<QualifiedName>,
}

/// Partition strategy.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
#[serde(deny_unknown_fields)]
pub struct PartitionBy {
  /// Strategy.
  pub strategy: String,
  /// Columns.
  pub columns: Vec<String>,
}

/// A partition.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
#[serde(deny_unknown_fields)]
pub struct Partition {
  /// Name.
  pub name: String,
  /// Bound.
  pub bound: PartitionBound,
}

/// Partition bound.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
#[serde(deny_unknown_fields)]
pub struct PartitionBound {
  /// Range start.
  pub from: Option<Scalar>,
  /// Range end.
  pub to: Option<Scalar>,
  /// Minvalue.
  pub min: bool,
  /// Maxvalue.
  pub max: bool,
  /// Default.
  pub default: bool,
  /// List values.
  pub values: Vec<Scalar>,
  /// Hash modulus.
  pub modulus: Option<i64>,
  /// Hash remainder.
  pub remainder: Option<i64>,
}
