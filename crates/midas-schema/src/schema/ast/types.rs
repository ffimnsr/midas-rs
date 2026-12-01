//! Shorthand enums and shared scalar types.

use schemars::JsonSchema;
use serde::{
  Deserialize,
  Serialize,
};

/// Column shorthand for a unique constraint.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(untagged)]
pub enum BoolOrUnique {
  /// `unique = true`.
  Bool(bool),
  /// Inline constraint settings.
  Table(UniqueShorthand),
}

/// Inline unique settings.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct UniqueShorthand {
  /// Constraint name.
  #[serde(default)]
  pub name: Option<String>,
  /// Treat nulls as equal.
  #[serde(default)]
  pub nulls_not_distinct: Option<bool>,
}

/// Column shorthand for an index.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(untagged)]
pub enum BoolOrIndex {
  /// `index = true`.
  Bool(bool),
  /// Inline index settings.
  Table(IndexShorthand),
}

/// Inline index settings.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct IndexShorthand {
  /// Index name.
  #[serde(default)]
  pub name: Option<String>,
  /// Unique index.
  #[serde(default)]
  pub unique: Option<bool>,
  /// Index method.
  #[serde(default)]
  pub method: Option<String>,
  /// Included columns.
  #[serde(default)]
  pub include: Option<Vec<String>>,
  /// Partial-index predicate.
  #[serde(default, rename = "where")]
  pub where_clause: Option<String>,
}

/// A foreign-key reference.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Reference {
  /// Schema.
  #[serde(default)]
  pub schema: Option<String>,
  /// Table.
  pub table: String,
  /// Referenced columns.
  #[serde(default)]
  pub columns: Vec<String>,
  /// Referenced column for single-column shorthand.
  #[serde(default)]
  pub column: Option<String>,
  /// ON DELETE action.
  #[serde(default)]
  pub on_delete: Option<String>,
  /// ON UPDATE action.
  #[serde(default)]
  pub on_update: Option<String>,
  /// MATCH mode.
  #[serde(default, rename = "match")]
  pub match_type: Option<String>,
}

/// Column `references` shorthand.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(untagged)]
pub enum StringOrReference {
  /// `references = "table(column)"`.
  String(String),
  /// Structured reference.
  Table(Reference),
}

/// Column `check` shorthand.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(untagged)]
pub enum CheckShorthand {
  /// Single expression.
  String(String),
  /// Multiple expressions.
  List(Vec<String>),
  /// Named check constraint.
  Table(CheckOptions),
}

/// Named check constraint.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CheckOptions {
  /// Constraint name.
  #[serde(default)]
  pub name: Option<String>,
  /// SQL expression.
  pub expr: String,
  /// Do not inherit to children.
  #[serde(default)]
  pub no_inherit: Option<bool>,
  /// Do not validate existing rows.
  #[serde(default)]
  pub not_valid: Option<bool>,
}

/// Identity column shorthand.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(untagged)]
pub enum BoolOrIdentity {
  /// `identity = true`.
  Bool(bool),
  /// Identity settings.
  Table(Identity),
}

/// Identity column settings.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Identity {
  /// Use `GENERATED ALWAYS`.
  #[serde(default)]
  pub always: Option<bool>,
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
}

/// Generated column settings.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Generated {
  /// SQL expression.
  pub expr: String,
  /// Stored flag. Defaults to true.
  #[serde(default)]
  pub stored: Option<bool>,
}

/// Typed default literal or explicit SQL expression.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(untagged)]
pub enum DefaultValue {
  /// Boolean literal.
  Bool(bool),
  /// Integer literal.
  Integer(i64),
  /// Floating-point literal.
  Float(f64),
  /// String literal.
  String(String),
  /// Array literal.
  Array(Vec<DefaultValue>),
  /// Explicit expression.
  Expr(Expr),
}

/// An explicit SQL expression.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Expr {
  /// SQL text.
  pub expr: String,
}

/// A TOML scalar used in option maps and partition bounds.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(untagged)]
pub enum Scalar {
  /// Boolean.
  Bool(bool),
  /// Integer.
  Integer(i64),
  /// Float.
  Float(f64),
  /// String.
  String(String),
}

impl Scalar {
  /// Render as a SQL-safe literal.
  pub fn to_sql(&self) -> String {
    match self {
      Self::Bool(value) => {
        if *value {
          "true".to_string()
        } else {
          "false".to_string()
        }
      },
      Self::Integer(value) => value.to_string(),
      Self::Float(value) => value.to_string(),
      Self::String(value) => crate::sequel::dialect::quote_literal_with(value, '\''),
    }
  }
}

/// A function or procedure argument.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct FunctionArg {
  /// Argument name.
  #[serde(default)]
  pub name: Option<String>,
  /// Argument type.
  #[serde(rename = "type")]
  pub ty: String,
  /// Default value.
  #[serde(default)]
  pub default: Option<DefaultValue>,
  /// Argument mode.
  #[serde(default)]
  pub mode: Option<String>,
}

/// A literal secret or an environment variable reference.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(untagged)]
pub enum Secret {
  /// Literal value.
  Value(String),
  /// Environment variable reference.
  Env(EnvSecret),
}

/// Environment variable reference.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct EnvSecret {
  /// Environment variable name.
  pub env: String,
}
