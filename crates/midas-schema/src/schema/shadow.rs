//! Temporary shadow databases for migration replay and drift checks.

use std::sync::atomic::{
  AtomicU64,
  Ordering,
};

use crate::config::Config;
use crate::{
  migration,
  sequel,
  Error,
  Result,
};

static COUNTER: AtomicU64 = AtomicU64::new(0);

/// A unique temporary database that drops itself on scope exit.
pub struct ShadowDb {
  config: Config,
  name: String,
  url: String,
}

impl ShadowDb {
  /// Create a new shadow database using the maintenance connection.
  ///
  /// When `shadow_database_url` is configured the shadow database is created on
  /// that server instead of next to the development database, which keeps
  /// replay/DDL load off production hosts.
  pub fn create(config: &Config) -> Result<Self> {
    let name = unique_name();
    let base_url = shadow_base_url(config)?.to_string();
    let base = Config {
      database_url: Some(base_url.clone()),
      ..config.clone()
    };
    let mut admin = sequel::connect_admin(&base)?;
    admin.create_database(&name)?;
    let url = replace_database(&base_url, &name)?;
    Ok(Self {
      config: base,
      name,
      url,
    })
  }

  /// Shadow database connection URL.
  pub fn url(&self) -> &str {
    &self.url
  }

  /// Build a config that points at the shadow database.
  pub fn config(&self) -> Config {
    let mut config = self.config.clone();
    config.database_url = Some(self.url.clone());
    config
  }

  /// Replay every migration file into the shadow database.
  pub fn replay(&self) -> Result<()> {
    let config = self.config();
    let migrations = migration::discover(&config.migrations_dir)?;
    if migrations.is_empty() {
      return Ok(());
    }
    let backend = sequel::connect(&config)?;
    let mut migrator = crate::commander::Migrator::new(backend, migrations);
    migrator.up(None)?;
    Ok(())
  }
}

impl Drop for ShadowDb {
  fn drop(&mut self) {
    if let Ok(mut admin) = sequel::connect_admin(&self.config) {
      let _ = admin.force_drop_database(&self.name);
    }
  }
}

fn unique_name() -> String {
  let counter = COUNTER.fetch_add(1, Ordering::Relaxed);
  format!("midas_shadow_{}_{}", std::process::id(), counter)
}

/// Server URL that hosts shadow databases.
fn shadow_base_url(config: &Config) -> Result<&str> {
  match config.shadow_database_url.as_deref() {
    Some(url) if !url.trim().is_empty() => Ok(url),
    _ => config.require_database_url(),
  }
}

fn replace_database(raw: &str, name: &str) -> Result<String> {
  let mut url =
    url::Url::parse(raw).map_err(|error| Error::config(format!("invalid database URL: {error}")))?;
  let mut segments = url
    .path_segments_mut()
    .map_err(|_| Error::config("database URL cannot hold a path"))?;
  segments.pop_if_empty();
  segments.pop();
  segments.push(name);
  drop(segments);
  Ok(url.to_string())
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn shadow_names_are_unique() {
    assert_ne!(unique_name(), unique_name());
  }

  #[test]
  fn concurrent_shadow_names_do_not_collide() {
    let handles = (0..8)
      .map(|_| std::thread::spawn(|| (0..32).map(|_| unique_name()).collect::<Vec<_>>()))
      .collect::<Vec<_>>();
    let mut names = std::collections::BTreeSet::new();
    for handle in handles {
      for name in handle.join().expect("thread") {
        assert!(names.insert(name));
      }
    }
  }

  #[test]
  fn database_name_is_replaced() {
    let url = replace_database("postgres://user:pass@localhost:5432/app", "shadow").expect("url");
    assert!(url.ends_with("/shadow"), "{url}");
  }

  #[test]
  fn shadow_server_can_differ_from_the_development_database() {
    let config = Config {
      database_url: Some("postgres://user:pass@prod/app".to_string()),
      shadow_database_url: Some("postgres://user:pass@shadow-host/app".to_string()),
      ..Config::default()
    };
    assert_eq!(
      shadow_base_url(&config).expect("url"),
      "postgres://user:pass@shadow-host/app"
    );
  }

  #[test]
  fn shadow_server_defaults_to_the_development_database() {
    let config = Config {
      database_url: Some("postgres://user:pass@prod/app".to_string()),
      ..Config::default()
    };
    assert_eq!(
      shadow_base_url(&config).expect("url"),
      "postgres://user:pass@prod/app"
    );
  }
}
