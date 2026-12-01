//! Scalar and default-value IR.

use serde::{
  Deserialize,
  Serialize,
};

use crate::schema::expr::SqlExpr;
use crate::sequel::dialect::quote_literal_with;

/// A scalar value.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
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
  /// Render as SQL.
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
      Self::String(value) => quote_literal_with(value, '\''),
    }
  }
}

/// A default value.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum DefaultValue {
  /// Boolean.
  Bool(bool),
  /// Integer.
  Integer(i64),
  /// Float.
  Float(f64),
  /// String.
  String(String),
  /// Array.
  Array(Vec<DefaultValue>),
  /// Expression.
  Expr(SqlExpr),
}

impl DefaultValue {
  /// Render as a SQL literal or expression.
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
      Self::String(value) => quote_literal_with(value, '\''),
      Self::Array(values) => format!(
        "array[{}]",
        values
          .iter()
          .map(DefaultValue::to_sql)
          .collect::<Vec<_>>()
          .join(", ")
      ),
      Self::Expr(expr) => expr.0.clone(),
    }
  }
}
