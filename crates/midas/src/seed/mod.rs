//! Deterministic, schema-aware seed data generation and developer setup.
//!
//! Seeds are data, not schema. The generator is owned by Midas: no `rand`,
//! `faker`, or `fake` dependency. Every value is derived from the master seed
//! plus stable table and column names, so the same project produces the same
//! rows on every machine.

pub mod config;
mod emit;
mod generator;
pub mod plan;
pub mod reader;
mod rng;
pub mod run;
pub mod schema;
#[cfg(feature = "sqlite")]
pub mod sqlite;
mod time;
mod value;

pub use config::{
  SeedConfig,
  SeedFile,
  SeedSettings,
};
pub use plan::{
  PlanInput,
  RowMode,
  SeedPlan,
};
pub use reader::{
  SeedDialect,
  SeedReader,
};
pub use run::{
  check_production,
  run,
  RunOptions,
  Summary,
  TableSummary,
};
pub use schema::{
  SeedColumn,
  SeedForeignKey,
  SeedSchema,
  SeedTable,
  SeedTableName,
  SeedType,
  SeedUnique,
};
pub use value::SeedValue;

use crate::config::Config;
use crate::sequel::{
  Backend,
  DatabaseEngine,
};
use crate::Result;

/// Composite capability set required by seed execution.
///
/// The trait intentionally extends [`Backend`] and [`SeedReader`] so the planner
/// and executor share one connection without changing the migration engine.
pub trait SeedBackend: Backend + SeedReader {}

impl<T> SeedBackend for T where T: Backend + SeedReader {}

/// Open a backend with seed-reading capabilities.
///
/// Mirrors [`crate::sequel::connect`] engine dispatch and never changes the
/// migration backend contract.
pub fn connect(config: &Config) -> Result<Box<dyn SeedBackend>> {
  let url = config.require_database_url()?.to_string();
  match DatabaseEngine::from_url(&url)? {
    DatabaseEngine::Postgres | DatabaseEngine::CockroachDb => connect_postgres(config),
    DatabaseEngine::Sqlite => connect_sqlite(config, &url),
  }
}

#[cfg(feature = "postgres")]
fn connect_postgres(config: &Config) -> Result<Box<dyn SeedBackend>> {
  Ok(Box::new(crate::sequel::postgres::Postgres::with_config(config)?))
}

#[cfg(not(feature = "postgres"))]
fn connect_postgres(_: &Config) -> Result<Box<dyn SeedBackend>> {
  Err(crate::Error::unsupported_feature("postgres", "seed driver"))
}

#[cfg(feature = "sqlite")]
fn connect_sqlite(config: &Config, url: &str) -> Result<Box<dyn SeedBackend>> {
  Ok(Box::new(crate::sequel::sqlite::Sqlite::with_config(config, url)?))
}

#[cfg(not(feature = "sqlite"))]
fn connect_sqlite(_: &Config, _: &str) -> Result<Box<dyn SeedBackend>> {
  Err(crate::Error::unsupported_feature("sqlite", "seed driver"))
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn memory_backend_satisfies_seed_backend() {
    fn assert_seed_backend<T: SeedBackend>() {}
    assert_seed_backend::<crate::sequel::memory::MemoryBackend>();
  }

  #[test]
  fn connect_without_a_url_reports_configuration() {
    let config = Config::default();
    let error = match connect(&config) {
      Ok(_) => panic!("missing URL must fail"),
      Err(error) => error,
    };
    assert!(error.to_string().contains("no database URL"));
  }
}
