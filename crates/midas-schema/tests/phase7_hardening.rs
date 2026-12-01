//! Phase 7: hardening, security, and property tests.

use std::fs;
use std::path::PathBuf;

use midas::config::Config;
use midas::migration::{
  checksum,
  create_migration_file,
};
use midas::Error;
use midas_schema::schema;

fn fixture(name: &str) -> PathBuf {
  PathBuf::from(env!("CARGO_MANIFEST_DIR"))
    .join("../midas/tests/fixtures")
    .join(name)
}

fn temp_schema(contents: &str) -> (tempfile::TempDir, PathBuf) {
  let directory = tempfile::tempdir().expect("temp dir");
  let path = directory.path().join("schema.toml");
  fs::write(&path, contents).expect("write schema");
  (directory, path)
}

#[test]
fn crlf_and_lf_migration_checksums_match() {
  let bytes = fs::read(fixture("crlf/1_windows.sql")).expect("crlf fixture");
  assert!(bytes.windows(2).any(|window| window == b"\r\n"));
  let crlf = String::from_utf8(bytes).expect("utf8");
  let lf = crlf.replace("\r\n", "\n");
  assert_eq!(checksum(&crlf), checksum(&lf));
}

#[test]
fn scalar_expressions_reject_semicolons() {
  let (_directory, path) = temp_schema(
    "version = 1\n[[table]]\nname = \"items\"\n\
     [[table.column]]\nname = \"id\"\ntype = \"text\"\ndefault = { expr = \"drop table x;\" }\n",
  );
  let error = schema::load(&path).expect_err("semicolon must fail");
  assert!(error.to_string().contains("must not contain"), "{error}");
}

#[test]
fn raw_blocks_allow_multi_statement_sql() {
  let (_directory, path) = temp_schema(
    "version = 1\n[[raw]]\nname = \"seed\"\nup = \"insert into a values (1);\\ninsert into b values (2);\\n\"\n",
  );
  let loaded = schema::load(&path).expect("raw blocks allow semicolons");
  let sql = schema::create_sql(&loaded.ir).expect("emit");
  assert!(sql.contains("insert into a values (1);"));
}

#[test]
#[cfg(feature = "postgres")]
fn metadata_ddl_never_grants_public_access() {
  let sql = midas::sequel::postgres::metadata_table_ddl("\"midas\".\"__schema_migrations\"");
  assert!(!sql.to_lowercase().contains("grant"));
  assert!(!sql.to_lowercase().contains("to public"));
}

#[test]
fn config_redacts_database_passwords() {
  let config = Config {
    database_url: Some("postgres://user:super-secret@localhost:5432/app".to_string()),
    ..Config::default()
  };
  let redacted = config.redacted_database_url().expect("url");
  assert!(!redacted.contains("super-secret"));
  assert!(redacted.contains("***"));
}

#[test]
fn create_rejects_path_traversal_slugs() {
  let directory = tempfile::tempdir().expect("temp dir");
  for slug in ["../../etc/passwd", "a/b", "a\\b"] {
    let error = create_migration_file(directory.path(), slug, false).expect_err("traversal");
    assert!(error.to_string().contains("invalid"), "{error}");
  }
}

#[test]
fn unsupported_schema_dialects_return_unsupported_feature() {
  let loaded = schema::load(&fixture("offline/schema.toml")).expect("schema");
  for dialect in ["sqlite", "mysql"] {
    let error = schema::create_sql_for(dialect, &loaded.ir).expect_err(dialect);
    assert!(
      matches!(error, Error::UnsupportedFeature { .. }),
      "{dialect}: {error}"
    );
  }
}

#[test]
fn diff_of_a_schema_against_itself_is_empty() {
  let loaded = schema::load(&fixture("codegen/schema.toml")).expect("schema");
  assert!(schema::diff(&loaded.ir, &loaded.ir).is_empty());
}

#[test]
fn canonical_formatting_is_idempotent() {
  let raw = fs::read_to_string(fixture("codegen/schema.toml")).expect("schema");
  let first = schema::format::format_str(&raw).expect("format");
  let second = schema::format::format_str(&first).expect("format");
  assert_eq!(first, second);
}

#[cfg(feature = "postgres")]
mod postgres {
  use std::panic::{
    catch_unwind,
    AssertUnwindSafe,
  };

  use midas::config::Config;
  use midas::migration::LockGuard;
  use midas::sequel;

  fn database_url() -> Option<String> {
    std::env::var("MIDAS_TEST_POSTGRES_URL").ok()
  }

  #[test]
  #[ignore = "requires a PostgreSQL database in MIDAS_TEST_POSTGRES_URL"]
  fn panic_inside_a_migration_releases_the_advisory_lock() {
    let Some(url) = database_url() else {
      return;
    };
    let config = Config {
      database_url: Some(url.clone()),
      lock_timeout: std::time::Duration::from_secs(2),
      ..Config::default()
    };
    let mut backend = sequel::connect(&config).expect("connect");
    let result = catch_unwind(AssertUnwindSafe(|| {
      let _guard = LockGuard::acquire(backend.as_mut()).expect("lock");
      panic!("simulated migration panic");
    }));
    assert!(result.is_err());

    // A second backend must acquire the advisory lock immediately.
    let mut second = sequel::connect(&config).expect("second connect");
    second.as_mut().lock().expect("lock released after panic");
    second.as_mut().unlock().expect("unlock");
  }
}
