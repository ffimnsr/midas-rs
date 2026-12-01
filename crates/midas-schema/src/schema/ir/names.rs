//! Qualified names and routine keys.

use std::fmt;

use serde::{
  Deserialize,
  Serialize,
};

use crate::schema::types::PgType;
use crate::sequel::dialect::quote_ident_with;
use crate::{
  Error,
  Result,
};

/// A fully qualified object name.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[non_exhaustive]
#[serde(deny_unknown_fields)]
pub struct QualifiedName {
  /// Optional schema.
  pub schema: Option<String>,
  /// Object name.
  pub name: String,
}

impl QualifiedName {
  /// Build a qualified name from a schema and name.
  pub fn new(schema: Option<String>, name: impl Into<String>) -> Self {
    Self {
      schema,
      name: name.into(),
    }
  }

  /// Parse `schema.name`, `"Schema"."Name"`, or a plain name.
  pub fn parse(raw: &str) -> Result<Self> {
    let raw = raw.trim();
    if raw.is_empty() {
      return Err(Error::Schema("object name must not be empty".to_string()));
    }

    let mut parts = Vec::new();
    let mut current = String::new();
    let mut in_quotes = false;
    let mut characters = raw.chars().peekable();
    while let Some(character) = characters.next() {
      match character {
        '"' if in_quotes => {
          if characters.peek() == Some(&'"') {
            characters.next();
            current.push('"');
          } else {
            in_quotes = false;
          }
        },
        '"' => in_quotes = true,
        '.' if !in_quotes => {
          if current.is_empty() {
            return Err(Error::Schema(format!("invalid qualified name `{raw}`")));
          }
          parts.push(std::mem::take(&mut current));
        },
        _ => current.push(character),
      }
    }
    if in_quotes || current.is_empty() || parts.len() > 1 {
      return Err(Error::Schema(format!("invalid qualified name `{raw}`")));
    }
    parts.push(current);

    match parts.as_slice() {
      [name] => Ok(Self::new(None, name.clone())),
      [schema, name] => Ok(Self::new(Some(schema.clone()), name.clone())),
      _ => Err(Error::Schema(format!("invalid qualified name `{raw}`"))),
    }
  }

  /// SQL spelling with every identifier quoted.
  pub fn to_sql(&self) -> String {
    let name = quote_ident_with(&self.name, '"');
    match &self.schema {
      Some(schema) => format!("{}.{}", quote_ident_with(schema, '"'), name),
      None => name,
    }
  }

  /// Human-readable spelling without quoting.
  pub fn display_name(&self) -> String {
    match &self.schema {
      Some(schema) => format!("{schema}.{}", self.name),
      None => self.name.clone(),
    }
  }
}

impl fmt::Display for QualifiedName {
  fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
    formatter.write_str(&self.display_name())
  }
}

/// A table column reference.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[non_exhaustive]
#[serde(deny_unknown_fields)]
pub struct QualifiedColumn {
  /// Table name.
  pub table: QualifiedName,
  /// Column name.
  pub column: String,
}

/// A function key.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[non_exhaustive]
#[serde(deny_unknown_fields)]
pub struct FunctionKey {
  /// Name.
  pub name: QualifiedName,
  /// Argument types.
  pub arg_types: Vec<PgType>,
}

impl fmt::Display for FunctionKey {
  fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
    write!(
      formatter,
      "{}({})",
      self.name,
      self
        .arg_types
        .iter()
        .map(ToString::to_string)
        .collect::<Vec<_>>()
        .join(",")
    )
  }
}
