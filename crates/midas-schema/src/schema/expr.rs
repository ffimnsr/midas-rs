//! SQL expression wrapper and scalar-expression safety checks.

use schemars::JsonSchema;
use serde::{
  Deserialize,
  Serialize,
};

use crate::{
  Error,
  Result,
};

/// A trusted SQL expression supplied by the schema author.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize, JsonSchema)]
#[serde(transparent)]
#[non_exhaustive]
pub struct SqlExpr(pub String);

impl SqlExpr {
  /// Validate a scalar expression. Semicolons are rejected because they can
  /// smuggle additional statements into DDL positions.
  pub fn new(sql: impl Into<String>) -> Result<Self> {
    let sql = sql.into();
    if sql.trim().is_empty() {
      return Err(Error::Schema("SQL expression must not be empty".to_string()));
    }
    if sql.contains(';') {
      return Err(Error::Schema(format!(
        "SQL expression must not contain `;`: `{sql}`"
      )));
    }
    Ok(Self(sql))
  }

  /// Wrap statement-level SQL such as a function body or `[[raw]]` block.
  pub fn statement(sql: impl Into<String>) -> Self {
    Self(sql.into())
  }

  /// Borrow the SQL text.
  pub fn as_str(&self) -> &str {
    &self.0
  }
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn scalar_expressions_reject_semicolons() {
    assert!(SqlExpr::new("now()").is_ok());
    let error = SqlExpr::new("drop table x;").expect_err("semicolon must fail");
    assert!(error.to_string().contains("must not contain"));
  }

  #[test]
  fn statement_expressions_allow_semicolons() {
    let expr = SqlExpr::statement("begin\n  perform 1;\nend");
    assert!(expr.as_str().contains(';'));
  }
}
