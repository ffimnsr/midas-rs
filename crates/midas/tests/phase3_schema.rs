//! Phase 3 schema DSL integration tests.

use std::fs;
use std::path::PathBuf;

use midas::schema;

fn fixture(name: &str) -> PathBuf {
  PathBuf::from(env!("CARGO_MANIFEST_DIR"))
    .join("tests/fixtures/schema")
    .join(name)
}

#[test]
fn full_docs_example_parses_validates_and_emits() {
  let loaded = schema::load(&fixture("full.toml")).expect("full example");
  assert!(!loaded.ir.tables.is_empty());
  assert!(!loaded.ir.enums.is_empty());
  assert!(!loaded.ir.functions.is_empty());
  assert!(!loaded.ir.roles.is_empty());
  assert!(!loaded.ir.raw.is_empty());

  let sql = schema::create_sql(&loaded.ir).expect("emit");
  for expected in [
    "create schema if not exists \"app\";",
    "create extension if not exists \"pgcrypto\";",
    "create type \"app\".\"job_status\" as enum ('draft', 'published', 'closed', 'archived');",
    "create type \"app\".\"salary_detail\" as (",
    "create table \"app\".\"users\"",
    "create index \"app\".\"jobs_fts_idx\" on \"app\".\"jobs\" using gin (\"fts\");",
    "create policy \"jobs_are_publicly_readable\" on \"app\".\"jobs\"",
    "create or replace function \"app\".\"is_org_member\"",
    "create role \"app_reader\"",
    "grant USAGE on schema \"app\" to \"app_reader\", \"app_writer\";",
    "alter default privileges in schema \"app\" grant SELECT on tables to \"app_reader\";",
    "create event trigger pgrst_ddl_watch",
  ] {
    assert!(sql.contains(expected), "missing `{expected}`\n{sql}");
  }
}

#[test]
fn schema_sql_is_deterministic() {
  let loaded = schema::load(&fixture("full.toml")).expect("full example");
  assert_eq!(
    schema::create_sql(&loaded.ir).expect("emit"),
    schema::create_sql(&loaded.ir).expect("emit")
  );
}

#[test]
fn canonical_formatting_is_idempotent_and_parseable() {
  let raw = fs::read_to_string(fixture("full.toml")).expect("read");
  let first = schema::format::format_str(&raw).expect("format");
  let second = schema::format::format_str(&first).expect("format");
  assert_eq!(first, second);

  let dir = tempfile::tempdir().expect("temp dir");
  let path = dir.path().join("schema.toml");
  fs::write(&path, &first).expect("write");
  let loaded = schema::load(&path).expect("formatted schema must parse");
  assert_eq!(loaded.ir.tables.len(), 3);

  let original = schema::load(&fixture("full.toml")).expect("original");
  assert_eq!(original.ir, loaded.ir, "formatting must not change the IR");
}

#[test]
fn json_schema_validates_every_fixture() {
  let json_schema = schema::json_schema().expect("json schema");
  let validator = jsonschema::validator_for(&json_schema).expect("valid JSON Schema");
  let dir = fixture("");
  let mut checked = 0;
  for entry in fs::read_dir(&dir).expect("fixture dir") {
    let path = entry.expect("entry").path();
    if path.extension().and_then(|extension| extension.to_str()) != Some("toml") {
      continue;
    }
    let raw = fs::read_to_string(&path).expect("read fixture");
    let value: toml::Value = toml::from_str(&raw).expect("valid TOML");
    let instance = serde_json::to_value(value).expect("toml to json");
    let errors = validator
      .iter_errors(&instance)
      .map(|error| error.to_string())
      .collect::<Vec<_>>();
    assert!(
      errors.is_empty(),
      "`{}` failed JSON Schema validation: {errors:?}",
      path.to_string_lossy()
    );
    checked += 1;
  }
  assert!(checked > 0, "no fixtures were validated");
}

#[test]
fn json_schema_covers_the_ast() {
  let value = schema::json_schema().expect("json schema");
  assert!(value.get("$defs").is_some() || value.get("definitions").is_some());
  let text = serde_json::to_string(&value).expect("serialize");
  for key in ["table", "column", "constraint", "index", "raw"] {
    assert!(text.contains(key), "missing `{key}` in JSON schema");
  }
}

#[test]
fn directory_mode_rejects_duplicate_tables_across_files() {
  let dir = tempfile::tempdir().expect("temp dir");
  fs::write(
    dir.path().join("00_tables.toml"),
    "version = 1\n[[table]]\nname = \"users\"\n",
  )
  .expect("write");
  fs::write(
    dir.path().join("10_more.toml"),
    "version = 1\n[[table]]\nname = \"users\"\n",
  )
  .expect("write");
  let error = schema::load(dir.path()).expect_err("duplicate");
  let message = error.to_string();
  assert!(message.contains("duplicate table `users`"));
  assert!(message.contains("00_tables.toml"));
  assert!(message.contains("10_more.toml"));
}
