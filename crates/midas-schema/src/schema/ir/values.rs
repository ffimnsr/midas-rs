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
#[non_exhaustive]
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
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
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

/// Serialization helper that keeps expressions distinguishable from strings.
impl Serialize for DefaultValue {
  fn serialize<S>(&self, serializer: S) -> std::result::Result<S::Ok, S::Error>
  where
    S: serde::Serializer,
  {
    match self {
      Self::Bool(value) => serializer.serialize_bool(*value),
      Self::Integer(value) => serializer.serialize_i64(*value),
      Self::Float(value) => serializer.serialize_f64(*value),
      Self::String(value) => serializer.serialize_str(value),
      Self::Array(values) => values.serialize(serializer),
      Self::Expr(expr) => {
        use serde::ser::SerializeMap as _;
        let mut map = serializer.serialize_map(Some(1))?;
        map.serialize_entry("expr", expr.as_str())?;
        map.end()
      },
    }
  }
}

impl<'de> Deserialize<'de> for DefaultValue {
  fn deserialize<D>(deserializer: D) -> std::result::Result<Self, D::Error>
  where
    D: serde::Deserializer<'de>,
  {
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum Repr {
      Bool(bool),
      Integer(i64),
      Float(f64),
      String(String),
      Array(Vec<DefaultValue>),
      Expr(ExprRepr),
    }

    #[derive(Deserialize)]
    #[serde(deny_unknown_fields)]
    struct ExprRepr {
      expr: String,
    }

    Ok(match Repr::deserialize(deserializer)? {
      Repr::Bool(value) => Self::Bool(value),
      Repr::Integer(value) => Self::Integer(value),
      Repr::Float(value) => Self::Float(value),
      Repr::String(value) => Self::String(value),
      Repr::Array(values) => Self::Array(values),
      Repr::Expr(expr) => Self::Expr(SqlExpr(expr.expr)),
    })
  }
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
