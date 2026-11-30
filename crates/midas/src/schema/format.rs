//! Canonical TOML formatting for schema files.

use crate::Result;

const TOP_ORDER: &[&str] = &[
  "version",
  "project",
  "schema",
  "extension",
  "enum",
  "domain",
  "composite",
  "range",
  "collation",
  "sequence",
  "table",
  "view",
  "function",
  "procedure",
  "trigger",
  "policy",
  "role",
  "grant",
  "default_privilege",
  "publication",
  "subscription",
  "statistics",
  "raw",
  "ignore",
];

const FIELD_ORDER: &[&str] = &[
  "schema",
  "name",
  "type",
  "values",
  "on_remove_value",
  "authorization",
  "comment",
  "dialect",
  "default_schema",
  "schema_dir",
  "create_default_schema",
  "version",
  "materialized",
  "definition",
  "with_data",
  "options",
  "check_option",
  "primary_key",
  "nullable",
  "default",
  "identity",
  "generated",
  "using",
  "collation",
  "compression",
  "storage",
  "was",
  "unique",
  "index",
  "references",
  "check",
  "unlogged",
  "row_level_security",
  "force_row_level_security",
  "replica_identity",
  "tablespace",
  "access_method",
  "inherits",
  "column",
  "constraint",
  "partition_by",
  "partition",
  "columns",
  "include",
  "where",
  "with",
  "concurrent",
  "nulls_not_distinct",
  "method",
  "expr",
  "elements",
  "on_delete",
  "on_update",
  "match",
  "deferrable",
  "initially_deferred",
  "not_valid",
  "no_inherit",
  "start",
  "increment",
  "min",
  "max",
  "cache",
  "cycle",
  "owned_by",
  "table",
  "column",
  "bound",
  "from",
  "to",
  "min",
  "max",
  "default",
  "list",
  "hash",
  "modulus",
  "remainder",
  "up",
  "down",
  "transaction",
  "order",
  "dialects",
  "object",
  "reason",
  "locale",
  "provider",
  "deterministic",
  "subtype",
  "subtype_opclass",
  "canonical",
  "subtype_diff",
  "multirange_type_name",
  "args",
  "returns",
  "language",
  "body",
  "volatility",
  "security",
  "strict",
  "leakproof",
  "parallel",
  "cost",
  "rows",
  "set",
  "timing",
  "events",
  "for_each",
  "when",
  "execute",
  "referencing",
  "constraint",
  "command",
  "permissive",
  "roles",
  "using",
  "with_check",
  "on",
  "to",
  "privileges",
  "in_schema",
  "on_type",
  "all_tables",
  "tables",
  "publish",
  "publish_via_partition_root",
  "connection",
  "publications",
  "enabled",
  "kinds",
  "login",
  "inherit",
  "superuser",
  "createdb",
  "createrole",
  "replication",
  "connection_limit",
  "password",
  "member_of",
  "env",
];

/// Format a TOML schema string deterministically.
pub fn format_str(raw: &str) -> Result<String> {
  let value: toml::Value = toml::from_str(raw)?;
  let value = canonicalize(value, true);
  let text = toml::to_string_pretty(&value)?;
  let mut lines = Vec::new();
  let mut in_multiline = false;
  for line in text.lines() {
    if in_multiline {
      lines.push(line.to_string());
      if line.contains("\"\"\"") || line.contains("'''") {
        in_multiline = false;
      }
      continue;
    }
    if line.contains("= \"\"\"") || line.contains("= '''") {
      lines.push(line.to_string());
      in_multiline = true;
      continue;
    }
    let spaces = line.len() - line.trim_start_matches(' ').len();
    lines.push(format!("{}{}", " ".repeat(spaces / 2), &line[spaces..]));
  }
  let mut output = lines.join("\n");
  if !output.ends_with('\n') {
    output.push('\n');
  }
  Ok(output)
}

fn canonicalize(value: toml::Value, top_level: bool) -> toml::Value {
  match value {
    toml::Value::Table(table) => {
      let mut entries = table.into_iter().collect::<Vec<_>>();
      entries.sort_by_key(|(key, _)| {
        let rank = if top_level {
          rank_of(key, TOP_ORDER)
        } else {
          rank_of(key, FIELD_ORDER)
        };
        (rank, key.clone())
      });
      let mut ordered = toml::map::Map::new();
      for (key, value) in entries {
        ordered.insert(key, canonicalize(value, false));
      }
      toml::Value::Table(ordered)
    },
    toml::Value::Array(values) => toml::Value::Array(
      values
        .into_iter()
        .map(|value| canonicalize(value, false))
        .collect(),
    ),
    other => other,
  }
}

fn rank_of(key: &str, order: &[&str]) -> usize {
  order
    .iter()
    .position(|candidate| *candidate == key)
    .unwrap_or(order.len())
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn formatting_is_idempotent() {
    let raw = r#"
version = 1

[[table]]
name = "users"
schema = "app"
[[table.column]]
type = "bigint"
name = "id"
"#;
    let first = format_str(raw).expect("format");
    let second = format_str(&first).expect("format");
    assert_eq!(first, second);
    assert!(first.starts_with("version = 1\n"));
    assert!(first.contains("schema = \"app\"\nname = \"users\""));
  }

  #[test]
  fn arrays_keep_declaration_order() {
    let raw = "version = 1\n[[enum]]\nname = \"x\"\nvalues = [\"b\", \"a\"]\n";
    let formatted = format_str(raw).expect("format");
    let b = formatted.find("\"b\"").expect("b");
    let a = formatted.find("\"a\"").expect("a");
    assert!(b < a);
    assert!(formatted.contains("\n  \"a\""));
  }
}
