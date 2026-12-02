//! Database lifecycle confirmation and dry-run coverage.

mod common;

use assert_fs::TempDir;
use predicates::prelude::*;

fn sqlite_url(temp: &TempDir) -> String {
  temp.path().join("app.db3").to_string_lossy().into_owned()
}

#[test]
fn drop_requires_confirmation_and_honors_dry_run() {
  let temp = TempDir::new().expect("temp dir");
  let url = sqlite_url(&temp);
  let database = temp.path().join("app.db3");

  common::run_midas(&["--database", &url, "db", "create"], temp.path()).success();
  assert!(database.exists());

  common::run_midas(&["--database", &url, "db", "drop"], temp.path())
    .failure()
    .stderr(predicate::str::contains("requires confirmation"))
    .stderr(predicate::str::contains("--yes"));
  assert!(database.exists());

  common::run_midas(&["--database", &url, "--dry-run", "db", "drop"], temp.path())
    .success()
    .stdout(predicate::str::contains("Would drop database"));
  assert!(database.exists());

  common::run_midas(&["--database", &url, "db", "drop", "--yes"], temp.path())
    .success()
    .stdout(predicate::str::contains("Dropped database"));
  assert!(!database.exists());
}

#[test]
fn reset_requires_confirmation_and_honors_dry_run() {
  let temp = TempDir::new().expect("temp dir");
  let url = sqlite_url(&temp);
  let database = temp.path().join("app.db3");

  common::run_midas(&["--database", &url, "db", "create"], temp.path()).success();
  assert!(database.exists());

  common::run_midas(&["--database", &url, "db", "reset"], temp.path())
    .failure()
    .stderr(predicate::str::contains("requires confirmation"));
  assert!(database.exists());

  common::run_midas(&["--database", &url, "--dry-run", "db", "reset"], temp.path())
    .success()
    .stdout(predicate::str::contains("Would drop database"))
    .stdout(predicate::str::contains("Would create database"));
  assert!(database.exists());

  common::run_midas(&["--database", &url, "db", "reset", "--yes"], temp.path()).success();
  assert!(database.exists());
}

#[test]
fn drop_refuses_production_like_environments() {
  let temp = TempDir::new().expect("temp dir");
  let url = sqlite_url(&temp);
  let database = temp.path().join("app.db3");

  common::run_midas(&["--database", &url, "db", "create"], temp.path()).success();
  assert!(database.exists());

  common::run_midas_with_env(
    &["--database", &url, "db", "drop", "--yes"],
    temp.path(),
    &[("APP_ENV", "production")],
  )
  .failure()
  .stderr(predicate::str::contains("refusing to drop"))
  .stderr(predicate::str::contains("--allow-production"));
  assert!(database.exists());

  common::run_midas_with_env(
    &["--database", &url, "--dry-run", "db", "drop"],
    temp.path(),
    &[("APP_ENV", "production")],
  )
  .success()
  .stdout(predicate::str::contains("Would drop database"));
  assert!(database.exists());

  common::run_midas_with_env(
    &["--database", &url, "db", "drop", "--yes", "--allow-production"],
    temp.path(),
    &[("MIDAS_ENV", "staging")],
  )
  .success();
  assert!(!database.exists());
}
