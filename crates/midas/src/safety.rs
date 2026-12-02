//! Guards for destructive operations.

use crate::config::EnvSource;

/// Return the first production-like value from `MIDAS_ENV` or `APP_ENV`.
///
/// Matching is case-insensitive after trimming. `production`, `prod`, and
/// `staging` are treated as production-like.
pub fn production_like_environment(env: &dyn EnvSource) -> Option<String> {
  ["MIDAS_ENV", "APP_ENV"].iter().find_map(|key| {
    let value = env.var(key)?;
    let value = value.trim().to_ascii_lowercase();
    matches!(value.as_str(), "production" | "prod" | "staging").then_some(value)
  })
}

#[cfg(test)]
mod tests {
  use std::collections::BTreeMap;

  use super::*;

  #[test]
  fn detects_production_like_values() {
    let mut env = BTreeMap::new();
    env.insert("APP_ENV".to_string(), " Production ".to_string());
    assert_eq!(production_like_environment(&env).as_deref(), Some("production"));

    let mut env = BTreeMap::new();
    env.insert("MIDAS_ENV".to_string(), "STAGING".to_string());
    assert_eq!(production_like_environment(&env).as_deref(), Some("staging"));

    let mut env = BTreeMap::new();
    env.insert("APP_ENV".to_string(), "development".to_string());
    assert!(production_like_environment(&env).is_none());
  }
}
