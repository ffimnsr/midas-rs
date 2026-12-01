//! Phase 3 schema DSL CLI tests.

mod common;

use std::fs;
use std::path::PathBuf;

use predicates::prelude::*;

fn full_example() -> PathBuf {
  PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../midas-schema/tests/fixtures/schema/full.toml")
}

fn write_schema(dir: &std::path::Path, contents: &str) -> PathBuf {
  let path = dir.join("schema.toml");
  fs::write(&path, contents).expect("write schema");
  path
}

#[test]
fn schema_validate_succeeds_on_the_full_example() {
  let temp = assert_fs::TempDir::new().expect("temp dir");
  let path = full_example();
  common::run_midas(&["schema", "validate", &path.to_string_lossy()], temp.path())
    .success()
    .stdout(predicate::str::contains("schema valid: 4 table(s)"));
}

#[test]
fn schema_validate_json_has_a_stable_shape() {
  let temp = assert_fs::TempDir::new().expect("temp dir");
  let path = write_schema(
    temp.path(),
    "version = 1\n[[table]]\nname = \"widget\"\n[[table.column]]\nname = \"id\"\ntype = \"bigint\"\n",
  );
  let assert = common::run_midas(
    &["schema", "validate", "--json", &path.to_string_lossy()],
    temp.path(),
  )
  .success();
  let value: serde_json::Value = serde_json::from_slice(&assert.get_output().stdout).expect("json output");
  assert_eq!(value["valid"], serde_json::json!(true));
  assert_eq!(value["warnings"], serde_json::json!([]));
  assert_eq!(value["objects"]["tables"], serde_json::json!(1));
  assert_eq!(value["objects"]["enums"], serde_json::json!(0));
  assert_eq!(value.as_object().expect("object").len(), 3);
}

#[test]
fn schema_sql_matches_snapshot() {
  let temp = assert_fs::TempDir::new().expect("temp dir");
  let path = write_schema(
    temp.path(),
    "version = 1\n[[table]]\nname = \"widget\"\n[[table.column]]\nname = \"id\"\ntype = \"bigint\"\n",
  );
  let assert = common::run_midas(&["schema", "sql", &path.to_string_lossy()], temp.path()).success();
  let stdout = String::from_utf8_lossy(&assert.get_output().stdout).into_owned();
  snapbox::assert_data_eq!(
    stdout.trim_end(),
    snapbox::str![[r#"
create table "public"."widget" (
  "id" bigint
);
"#]]
  );
}

#[test]
fn schema_sql_writes_to_output_file() {
  let temp = assert_fs::TempDir::new().expect("temp dir");
  let path = write_schema(
    temp.path(),
    "version = 1\n[[table]]\nname = \"widget\"\n[[table.column]]\nname = \"id\"\ntype = \"bigint\"\n",
  );
  let output = temp.path().join("schema.sql");
  common::run_midas(
    &[
      "schema",
      "sql",
      "--output",
      &output.to_string_lossy(),
      &path.to_string_lossy(),
    ],
    temp.path(),
  )
  .success()
  .stdout(predicate::str::is_empty());
  let sql = fs::read_to_string(output).expect("sql output");
  assert!(sql.contains("create table \"public\".\"widget\""));
}

#[test]
fn schema_format_check_fails_on_non_canonical_input() {
  let temp = assert_fs::TempDir::new().expect("temp dir");
  let path = write_schema(
    temp.path(),
    "version = 1\n[[table]]\nname    = \"widget\"\n[[table.column]]\nname = \"id\"\ntype = \"bigint\"\n",
  );
  common::run_midas(
    &["schema", "format", "--check", &path.to_string_lossy()],
    temp.path(),
  )
  .failure()
  .stderr(predicate::str::contains("not canonically formatted"));
}

#[test]
fn schema_format_check_passes_on_canonical_input() {
  let temp = assert_fs::TempDir::new().expect("temp dir");
  let path = write_schema(
    temp.path(),
    "version = 1\n[[table]]\nname = \"widget\"\n[[table.column]]\nname = \"id\"\ntype = \"bigint\"\n",
  );
  common::run_midas(&["schema", "format", &path.to_string_lossy()], temp.path()).success();
  // The formatter prints to stdout; writing it back makes the file canonical.
  let formatted = common::run_midas(&["schema", "format", &path.to_string_lossy()], temp.path())
    .success()
    .get_output()
    .stdout
    .clone();
  fs::write(&path, &formatted).expect("write canonical");
  common::run_midas(
    &["schema", "format", "--check", &path.to_string_lossy()],
    temp.path(),
  )
  .success();
}
