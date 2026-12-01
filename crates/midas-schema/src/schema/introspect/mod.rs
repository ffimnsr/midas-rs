//! Config-driven introspection entry point.

#[cfg(feature = "postgres")]
pub mod postgres;

use crate::config::Config;
use crate::schema::ir;
use crate::Result;

/// Introspection output with non-fatal warnings.
#[derive(Debug, Clone)]
pub struct Output {
  /// Resolved IR.
  pub schema: ir::Schema,
  /// Unsupported objects and other non-fatal findings.
  pub warnings: Vec<String>,
}

/// Introspect the configured database using `[managed]` settings.
#[cfg(feature = "postgres")]
pub fn introspect_config(config: &Config) -> Result<Output> {
  introspect_with(
    config,
    &config.managed.schemas,
    &config.managed.ignore_objects,
    false,
  )
}

/// Introspect with explicit schema and ignore overrides.
#[cfg(feature = "postgres")]
pub fn introspect_with(
  config: &Config,
  schemas: &[String],
  ignore: &[String],
  include_raw: bool,
) -> Result<Output> {
  use crate::sequel::postgres::Postgres;

  let mut backend = Postgres::open_existing(config)?;
  let options = postgres::Options {
    schemas: schemas.to_vec(),
    ignore: ignore.to_vec(),
    include_raw,
  };
  let output = postgres::introspect(backend.client(), &options)?;
  Ok(Output {
    schema: output.schema,
    warnings: output.warnings,
  })
}

/// Introspect is only implemented for Postgres.
#[cfg(not(feature = "postgres"))]
pub fn introspect_config(_: &Config) -> Result<Output> {
  Err(crate::Error::Unsupported(
    "introspection requires the postgres feature".to_string(),
  ))
}

/// Introspect is only implemented for Postgres.
#[cfg(not(feature = "postgres"))]
pub fn introspect_with(_: &Config, _: &[String], _: &[String], _: bool) -> Result<Output> {
  Err(crate::Error::Unsupported(
    "introspection requires the postgres feature".to_string(),
  ))
}

#[cfg(all(test, feature = "postgres"))]
mod tests {
  use super::*;

  #[test]
  fn glob_matching_handles_wildcards() {
    assert!(postgres::glob_match_for_tests("app.*", "app.users"));
    assert!(postgres::glob_match_for_tests("*_audit", "app_audit"));
    assert!(!postgres::glob_match_for_tests("app.*", "public.users"));
    assert!(postgres::glob_match_for_tests("app.user?", "app.users"));
  }
}
