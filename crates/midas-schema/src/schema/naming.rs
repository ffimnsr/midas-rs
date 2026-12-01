//! Deterministic Postgres-style object names.

use sha2::{
  Digest,
  Sha384,
};

const MAX_IDENT_BYTES: usize = 63;
const HASH_CHARS: usize = 8;
const PREFIX_BYTES: usize = MAX_IDENT_BYTES - HASH_CHARS - 1;

/// Default primary-key name.
pub fn primary_key(table: &str) -> String {
  truncate(format!("{table}_pkey"))
}

/// Default unique-constraint name.
pub fn unique(table: &str, columns: &[String]) -> String {
  truncate(format!("{table}_{}_key", join_columns(columns)))
}

/// Default foreign-key name.
pub fn foreign_key(table: &str, columns: &[String]) -> String {
  truncate(format!("{table}_{}_fkey", join_columns(columns)))
}

/// Default check-constraint name.
pub fn check(table: &str, column: Option<&str>) -> String {
  match column {
    Some(column) => truncate(format!("{table}_{column}_check")),
    None => truncate(format!("{table}_check")),
  }
}

/// Default index name.
pub fn index(table: &str, columns: &[String]) -> String {
  truncate(format!("{table}_{}_idx", join_columns(columns)))
}

/// Default sequence name.
pub fn sequence(table: &str, column: &str) -> String {
  truncate(format!("{table}_{column}_seq"))
}

/// Truncate to Postgres's 63-byte identifier limit with a stable hash suffix.
pub fn truncate(name: impl AsRef<str>) -> String {
  let name = name.as_ref();
  if name.len() <= MAX_IDENT_BYTES {
    return name.to_string();
  }

  let digest = Sha384::digest(name.as_bytes());
  let suffix = format!("{digest:x}");
  let suffix = &suffix[..HASH_CHARS];
  let prefix = truncate_bytes(name, PREFIX_BYTES);
  format!("{prefix}_{suffix}")
}

fn truncate_bytes(value: &str, limit: usize) -> &str {
  if value.len() <= limit {
    return value;
  }
  let mut end = 0;
  for (index, character) in value.char_indices() {
    let next = index + character.len_utf8();
    if next > limit {
      break;
    }
    end = next;
  }
  &value[..end]
}

fn join_columns(columns: &[String]) -> String {
  columns
    .iter()
    .map(|column| column.replace('.', "_"))
    .collect::<Vec<_>>()
    .join("_")
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn defaults_are_postgres_style() {
    assert_eq!(primary_key("users"), "users_pkey");
    assert_eq!(unique("users", &["email".to_string()]), "users_email_key");
    assert_eq!(foreign_key("users", &["org_id".to_string()]), "users_org_id_fkey");
    assert_eq!(check("users", Some("age")), "users_age_check");
    assert_eq!(
      index("users", &["org_id".to_string(), "created_at".to_string()]),
      "users_org_id_created_at_idx"
    );
    assert_eq!(sequence("users", "id"), "users_id_seq");
  }

  #[test]
  fn long_name_snapshots() {
    let long_a = "a".repeat(80);
    snapbox::assert_data_eq!(
      truncate(long_a),
      snapbox::str![[r#"aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa_48d85ee7"#]]
    );

    let long_b = "b".repeat(80);
    snapbox::assert_data_eq!(
      truncate(long_b),
      snapbox::str![[r#"bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb_77019759"#]]
    );
  }

  #[test]
  fn collision_snapshot_keeps_names_distinct() {
    let first = "x".repeat(120);
    let second = format!("{}y", "x".repeat(119));
    snapbox::assert_data_eq!(
      format!("{}|{}", truncate(&first), truncate(&second)),
      snapbox::str![[
        r#"xxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxx_34501b37|xxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxx_75c7a31c"#
      ]]
    );
  }

  #[test]
  fn long_names_are_truncated_with_a_stable_suffix() {
    let name = "a".repeat(80);
    let first = truncate(&name);
    let second = truncate(&name);
    assert_eq!(first, second);
    assert!(first.len() <= MAX_IDENT_BYTES);
    assert!(first.contains('_'));
  }

  #[test]
  fn different_long_names_do_not_collide() {
    let first = truncate("a".repeat(80));
    let second = truncate("b".repeat(80));
    assert_ne!(first, second);
  }

  #[test]
  fn utf8_truncation_stays_on_boundaries() {
    let name = format!("{}é", "a".repeat(60));
    let truncated = truncate(&name);
    assert!(truncated.len() <= MAX_IDENT_BYTES);
    assert!(truncated.is_char_boundary(truncated.len()));
  }
}
