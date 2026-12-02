//! Shared seed metadata resolution for `faker` and `setup`.

use std::path::Path;

use anyhow::{
  Context as _,
  Result,
};
use midas::config::Config;
use midas::seed::{
  SeedDialect,
  SeedSchema,
};
use midas::sequel::DatabaseEngine;

/// Resolved seed metadata.
#[derive(Debug, Clone)]
pub struct Resolved {
  /// Metadata used by the planner.
  pub schema: SeedSchema,
  /// Non-fatal findings.
  pub warnings: Vec<String>,
}

/// Dialect used by seed emission.
pub fn dialect(config: &Config) -> Result<SeedDialect> {
  let engine = DatabaseEngine::from_url(config.require_database_url()?)?;
  Ok(match engine {
    DatabaseEngine::Postgres | DatabaseEngine::CockroachDb => SeedDialect::Postgres,
    DatabaseEngine::Sqlite => SeedDialect::Sqlite,
  })
}

/// Whether the configured engine is Postgres-wire compatible.
pub fn is_postgres(config: &Config) -> Result<bool> {
  let engine = DatabaseEngine::from_url(config.require_database_url()?)?;
  Ok(matches!(
    engine,
    DatabaseEngine::Postgres | DatabaseEngine::CockroachDb
  ))
}

/// Introspect the live target database into seed metadata.
pub fn live(config: &Config) -> Result<Resolved> {
  let engine = DatabaseEngine::from_url(config.require_database_url()?)?;
  match engine {
    DatabaseEngine::Postgres | DatabaseEngine::CockroachDb => {
      let introspection = midas_schema::schema::introspect::introspect_config(config)
        .context("failed to introspect the target database")?;
      let output = midas_schema::seed::from_ir(
        &introspection.schema,
        &config.managed.schemas,
        config.search_path.as_deref(),
        Some(&config.metadata_table),
      )?;
      Ok(Resolved {
        schema: output.schema,
        warnings: introspection
          .warnings
          .into_iter()
          .chain(output.warnings)
          .collect(),
      })
    },
    DatabaseEngine::Sqlite => sqlite_live(config),
  }
}

#[cfg(feature = "sqlite")]
fn sqlite_live(config: &Config) -> Result<Resolved> {
  let output = midas::seed::sqlite::introspect(config)?;
  Ok(Resolved {
    schema: output.schema,
    warnings: output.warnings,
  })
}

#[cfg(not(feature = "sqlite"))]
fn sqlite_live(_: &Config) -> Result<Resolved> {
  anyhow::bail!("SQLite seeding support is not enabled in this build")
}

/// Build seed metadata from a schema source without a database connection.
pub fn offline(config: &Config, path: &Path) -> Result<Resolved> {
  let schema = midas_schema::schema::load_ir(path)
    .with_context(|| format!("failed to load schema `{}`", path.to_string_lossy()))?;
  let output = midas_schema::seed::from_ir(
    &schema,
    &config.managed.schemas,
    config.search_path.as_deref(),
    Some(&config.metadata_table),
  )?;
  Ok(Resolved {
    schema: output.schema,
    warnings: output.warnings,
  })
}
