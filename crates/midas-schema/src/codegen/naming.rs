//! Identifier conversion for generated Rust code.

use heck::{
  ToPascalCase,
  ToSnakeCase,
};

/// Rust keywords that cannot be used as bare field names.
const KEYWORDS: &[&str] = &[
  "as", "async", "await", "break", "const", "continue", "dyn", "else", "enum", "extern", "false", "fn",
  "for", "if", "impl", "in", "let", "loop", "match", "mod", "move", "mut", "pub", "ref", "return", "self",
  "static", "struct", "super", "trait", "true", "type", "unsafe", "use", "where", "while", "abstract",
  "become", "box", "do", "final", "macro", "override", "priv", "try", "typeof", "unsized", "virtual",
  "yield",
];

/// Convert a Postgres identifier to a `PascalCase` Rust type name.
pub fn type_name(raw: &str) -> String {
  let cleaned = sanitize(raw);
  let name = cleaned.to_pascal_case();
  if name.is_empty() {
    "UnnamedType".to_string()
  } else if name.starts_with(|character: char| character.is_ascii_digit()) {
    format!("Type{name}")
  } else {
    name
  }
}

/// Convert a Postgres identifier to a Rust field name, using a raw identifier
/// when the result collides with a keyword.
pub fn field_name(raw: &str) -> String {
  let cleaned = sanitize(raw);
  let mut name = cleaned.to_snake_case();
  if name.is_empty() {
    name = "field".to_string();
  }
  if name.starts_with(|character: char| character.is_ascii_digit()) {
    name = format!("field_{name}");
  }
  if KEYWORDS.contains(&name.as_str()) {
    format!("r#{name}")
  } else {
    name
  }
}

/// Convert an enum label to a Rust variant name.
pub fn variant_name(raw: &str) -> String {
  let cleaned = sanitize(raw);
  let name = cleaned.to_pascal_case();
  if name.is_empty() {
    "Unnamed".to_string()
  } else if name.starts_with(|character: char| character.is_ascii_digit()) {
    format!("Variant{name}")
  } else {
    name
  }
}

/// Whether `name` is a valid Rust identifier without escaping.
pub fn is_plain_identifier(name: &str) -> bool {
  !name.starts_with("r#")
    && !KEYWORDS.contains(&name)
    && name.chars().enumerate().all(|(index, character)| {
      character == '_' || character.is_alphanumeric() && (index > 0 || !character.is_ascii_digit())
    })
}

fn sanitize(raw: &str) -> String {
  raw
    .chars()
    .map(|character| {
      if character.is_alphanumeric() || character == '_' {
        character
      } else {
        '_'
      }
    })
    .collect()
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn type_names_are_pascal_case() {
    assert_eq!(type_name("user_accounts"), "UserAccounts");
    assert_eq!(type_name("order-items"), "OrderItems");
    assert_eq!(type_name("2fa_tokens"), "Type2faTokens");
  }

  #[test]
  fn field_names_escape_keywords() {
    assert_eq!(field_name("user_id"), "user_id");
    assert_eq!(field_name("type"), "r#type");
    assert_eq!(field_name("2fa"), "field_2fa");
    assert_eq!(field_name("first-name"), "first_name");
  }

  #[test]
  fn variant_names_are_pascal_case() {
    assert_eq!(variant_name("in_progress"), "InProgress");
    assert_eq!(variant_name("2fa"), "Variant2fa");
  }
}
