//! Table, column, constraint, index, and partition definitions.

use std::collections::BTreeMap;

use schemars::JsonSchema;
use serde::{
  Deserialize,
  Serialize,
};

use super::types::{
  BoolOrIdentity,
  BoolOrIndex,
  BoolOrUnique,
  CheckShorthand,
  DefaultValue,
  Generated,
  Reference,
  Scalar,
  StringOrReference,
};

/// A table.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Table {
  /// Schema.
  #[serde(default)]
  pub schema: Option<String>,
  /// Table name.
  pub name: String,
  /// Comment.
  #[serde(default)]
  pub comment: Option<String>,
  /// Primary-key columns.
  #[serde(default)]
  pub primary_key: Option<Vec<String>>,
  /// Create as unlogged.
  #[serde(default)]
  pub unlogged: Option<bool>,
  /// Enable row-level security.
  #[serde(default)]
  pub row_level_security: Option<bool>,
  /// Force row-level security.
  #[serde(default)]
  pub force_row_level_security: Option<bool>,
  /// Replica identity.
  #[serde(default)]
  pub replica_identity: Option<String>,
  /// Tablespace.
  #[serde(default)]
  pub tablespace: Option<String>,
  /// Access method.
  #[serde(default)]
  pub access_method: Option<String>,
  /// Storage options.
  #[serde(default)]
  pub options: BTreeMap<String, Scalar>,
  /// Parent tables.
  #[serde(default)]
  pub inherits: Vec<String>,
  /// Columns in declaration order.
  #[serde(default)]
  pub column: Vec<Column>,
  /// Table constraints.
  #[serde(default)]
  pub constraint: Vec<Constraint>,
  /// Indexes.
  #[serde(default)]
  pub index: Vec<Index>,
  /// Partition strategy.
  #[serde(default)]
  pub partition_by: Option<PartitionBy>,
  /// Partitions.
  #[serde(default)]
  pub partition: Vec<Partition>,
  /// Previous table name.
  #[serde(default)]
  pub was: Option<String>,
}

/// A table column.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Column {
  /// Column name.
  pub name: String,
  /// Column type.
  #[serde(rename = "type")]
  pub ty: String,
  /// Nullability. Defaults to true.
  #[serde(default)]
  pub nullable: Option<bool>,
  /// Default value.
  #[serde(default)]
  pub default: Option<DefaultValue>,
  /// Shorthand primary key.
  #[serde(default)]
  pub primary_key: Option<bool>,
  /// Shorthand unique constraint.
  #[serde(default)]
  pub unique: Option<BoolOrUnique>,
  /// Shorthand index.
  #[serde(default)]
  pub index: Option<BoolOrIndex>,
  /// Shorthand foreign key.
  #[serde(default)]
  pub references: Option<StringOrReference>,
  /// Shorthand check constraint.
  #[serde(default)]
  pub check: Option<CheckShorthand>,
  /// Identity column settings.
  #[serde(default)]
  pub identity: Option<BoolOrIdentity>,
  /// Generated column.
  #[serde(default)]
  pub generated: Option<Generated>,
  /// SQL expression used when changing this column's type.
  #[serde(default)]
  pub using: Option<String>,
  /// Collation.
  #[serde(default)]
  pub collation: Option<String>,
  /// Compression method.
  #[serde(default)]
  pub compression: Option<String>,
  /// Storage mode.
  #[serde(default)]
  pub storage: Option<String>,
  /// Comment.
  #[serde(default)]
  pub comment: Option<String>,
  /// Previous column name.
  #[serde(default)]
  pub was: Option<String>,
}

/// A table constraint.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Constraint {
  /// Constraint name.
  #[serde(default)]
  pub name: Option<String>,
  /// Constraint kind.
  #[serde(rename = "type")]
  pub kind: ConstraintType,
  /// Constrained columns.
  #[serde(default)]
  pub columns: Vec<String>,
  /// Foreign-key target.
  #[serde(default)]
  pub references: Option<Reference>,
  /// ON DELETE action.
  #[serde(default)]
  pub on_delete: Option<String>,
  /// ON UPDATE action.
  #[serde(default)]
  pub on_update: Option<String>,
  /// MATCH mode.
  #[serde(default, rename = "match")]
  pub match_type: Option<String>,
  /// Deferrable flag.
  #[serde(default)]
  pub deferrable: Option<bool>,
  /// Initially deferred flag.
  #[serde(default)]
  pub initially_deferred: Option<bool>,
  /// Do not validate existing rows.
  #[serde(default)]
  pub not_valid: Option<bool>,
  /// SQL expression for checks.
  #[serde(default)]
  pub expr: Option<String>,
  /// Treat nulls as equal for unique constraints.
  #[serde(default)]
  pub nulls_not_distinct: Option<bool>,
  /// Do not inherit to children.
  #[serde(default)]
  pub no_inherit: Option<bool>,
  /// Exclusion method.
  #[serde(default)]
  pub method: Option<String>,
  /// Exclusion elements.
  #[serde(default)]
  pub elements: Vec<ExcludeElement>,
  /// Partial-index predicate for exclusion constraints.
  #[serde(default, rename = "where")]
  pub where_clause: Option<String>,
}

/// Constraint kind.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum ConstraintType {
  /// Primary key.
  PrimaryKey,
  /// Unique constraint.
  Unique,
  /// Check constraint.
  Check,
  /// Foreign key.
  ForeignKey,
  /// Exclusion constraint.
  Exclude,
}

/// One exclusion-constraint element.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ExcludeElement {
  /// Column name.
  #[serde(default)]
  pub column: Option<String>,
  /// SQL expression.
  #[serde(default)]
  pub expr: Option<String>,
  /// Operator.
  pub operator: String,
  /// Operator class.
  #[serde(default)]
  pub opclass: Option<String>,
}

/// A table index.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Index {
  /// Index name.
  #[serde(default)]
  pub name: Option<String>,
  /// Index method.
  #[serde(default)]
  pub method: Option<String>,
  /// Unique index.
  #[serde(default)]
  pub unique: Option<bool>,
  /// Index elements.
  pub columns: Vec<IndexColumn>,
  /// Included columns.
  #[serde(default)]
  pub include: Vec<String>,
  /// Partial-index predicate.
  #[serde(default, rename = "where")]
  pub where_clause: Option<String>,
  /// Storage parameters.
  #[serde(default)]
  pub with: BTreeMap<String, Scalar>,
  /// Tablespace.
  #[serde(default)]
  pub tablespace: Option<String>,
  /// Build concurrently.
  #[serde(default)]
  pub concurrent: Option<bool>,
  /// Treat nulls as equal.
  #[serde(default)]
  pub nulls_not_distinct: Option<bool>,
}

/// One index element.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(untagged)]
pub enum IndexColumn {
  /// Plain column.
  String(String),
  /// Expression or ordered column.
  Table(IndexColumnSpec),
}

/// Index element settings.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct IndexColumnSpec {
  /// Column name.
  #[serde(default)]
  pub column: Option<String>,
  /// SQL expression.
  #[serde(default)]
  pub expr: Option<String>,
  /// Sort order.
  #[serde(default)]
  pub order: Option<String>,
  /// Null ordering.
  #[serde(default)]
  pub nulls: Option<String>,
  /// Operator class.
  #[serde(default)]
  pub opclass: Option<String>,
  /// Collation.
  #[serde(default)]
  pub collation: Option<String>,
}

/// Table partitioning strategy.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct PartitionBy {
  /// `range`, `list`, or `hash`.
  pub strategy: String,
  /// Partition key columns.
  pub columns: Vec<String>,
}

/// One partition.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Partition {
  /// Partition name.
  pub name: String,
  /// Partition bound.
  pub bound: PartitionBound,
}

/// Partition bounds. Exactly one shape is meaningful per strategy.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct PartitionBound {
  /// Range start.
  #[serde(default)]
  pub from: Option<Scalar>,
  /// Range end.
  #[serde(default)]
  pub to: Option<Scalar>,
  /// `minvalue`.
  #[serde(default)]
  pub min: Option<bool>,
  /// `maxvalue`.
  #[serde(default)]
  pub max: Option<bool>,
  /// Default partition.
  #[serde(default)]
  pub default: Option<bool>,
  /// List values.
  #[serde(default)]
  pub values: Vec<Scalar>,
  /// Hash modulus.
  #[serde(default)]
  pub modulus: Option<i64>,
  /// Hash remainder.
  #[serde(default)]
  pub remainder: Option<i64>,
}
