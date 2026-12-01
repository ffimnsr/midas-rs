//! Phase 8 stability tests: DSL v1 fixtures, state/IR contracts, and JSON Schema.

use std::fs;
use std::path::{
  Path,
  PathBuf,
};

use midas_schema::schema::plan::Plan;
use midas_schema::schema::{
  self,
  ir,
  state,
};
use midas_schema::Error;

fn v1_dir() -> PathBuf {
  PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/dsl/v1")
}

fn fixture(name: &str) -> PathBuf {
  v1_dir().join(name)
}

fn repo_root() -> PathBuf {
  PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn state_fixture() -> PathBuf {
  PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/state/v1.json")
}

fn toml_json(path: &Path) -> serde_json::Value {
  let raw = fs::read_to_string(path).expect("read fixture");
  let value: toml::Value = toml::from_str(&raw).expect("parse TOML");
  serde_json::to_value(value).expect("TOML to JSON")
}

fn assert_json_schema(path: &Path) {
  let json_schema = schema::json_schema().expect("json schema");
  let validator = jsonschema::validator_for(&json_schema).expect("valid JSON Schema");
  let instance = toml_json(path);
  let errors = validator
    .iter_errors(&instance)
    .map(|error| error.to_string())
    .collect::<Vec<_>>();
  assert!(
    errors.is_empty(),
    "`{}` failed JSON Schema validation: {errors:?}",
    path.to_string_lossy()
  );
}

fn assert_canonical(raw: &str) {
  let first = schema::format::format_str(raw).expect("format");
  let second = schema::format::format_str(&first).expect("format");
  assert_eq!(first, raw, "fixture must be canonical");
  assert_eq!(first, second, "formatting must be idempotent");
  assert!(!first.contains('\r'), "canonical output must use LF");
  assert!(first.ends_with('\n'), "canonical output needs a newline");
  assert!(!first.ends_with("\n\n"), "exactly one trailing newline");
  assert!(
    first.lines().all(|line| !line.starts_with('\t')),
    "canonical output must not use tab indentation"
  );
  let mut in_multiline = false;
  for line in first.lines() {
    if in_multiline {
      if line.contains("\"\"\"") || line.contains("'''") {
        in_multiline = false;
      }
      continue;
    }
    if line.contains("= \"\"\"") || line.contains("= '''") {
      in_multiline = true;
      continue;
    }
    let spaces = line.len() - line.trim_start_matches(' ').len();
    assert_eq!(spaces % 2, 0, "odd indentation in `{line}`");
  }
}

#[test]
fn v1_fixtures_parse_validate_format_and_emit() {
  let mut checked = 0;
  for entry in fs::read_dir(v1_dir()).expect("fixture dir") {
    let path = entry.expect("entry").path();
    if path.extension().and_then(|extension| extension.to_str()) != Some("toml") {
      continue;
    }
    let raw = fs::read_to_string(&path).expect("read fixture");
    assert_canonical(&raw);

    let loaded = schema::load(&path).unwrap_or_else(|error| panic!("{}: {error}", path.to_string_lossy()));
    let formatted = schema::format::format_str(&raw).expect("format");
    let reparsed = schema::parse::parse_str(&formatted, &path)
      .and_then(schema::resolve::resolve)
      .expect("parse canonical form");
    assert_eq!(loaded.ir, reparsed, "formatting must not change the IR");

    let sql = schema::create_sql(&loaded.ir).expect("emit SQL");
    assert_eq!(sql, schema::create_sql(&loaded.ir).expect("emit SQL again"));
    assert_json_schema(&path);
    checked += 1;
  }
  assert!(checked >= 2, "expected full and minimal fixtures");
}

#[test]
fn full_v1_fixture_covers_every_top_level_object_kind() {
  let loaded = schema::load(&fixture("full.toml")).expect("full fixture");
  let ir = &loaded.ir;
  assert!(!ir.schemas.is_empty());
  assert!(!ir.extensions.is_empty());
  assert!(!ir.enums.is_empty());
  assert!(!ir.domains.is_empty());
  assert!(!ir.composites.is_empty());
  assert!(!ir.ranges.is_empty());
  assert!(!ir.collations.is_empty());
  assert!(!ir.sequences.is_empty());
  assert!(!ir.tables.is_empty());
  assert!(!ir.views.is_empty());
  assert!(!ir.functions.is_empty());
  assert!(!ir.procedures.is_empty());
  assert!(!ir.triggers.is_empty());
  assert!(!ir.policies.is_empty());
  assert!(!ir.roles.is_empty());
  assert!(!ir.grants.is_empty());
  assert!(!ir.default_privileges.is_empty());
  assert!(!ir.publications.is_empty());
  assert!(!ir.subscriptions.is_empty());
  assert!(!ir.statistics.is_empty());
  assert!(!ir.raw.is_empty());
  assert!(!ir.ignores.is_empty());
}

#[test]
fn missing_version_is_rejected() {
  let error = schema::parse::parse_str("[[table]]\nname = \"users\"\n", Path::new("schema.toml"))
    .expect_err("missing version");
  assert!(error.to_string().contains("missing `version`"), "{error}");
}

#[test]
fn future_versions_are_unsupported() {
  let error = schema::parse::parse_str("version = 2\n", Path::new("schema.toml")).expect_err("version");
  assert!(matches!(error, Error::Unsupported(_)), "{error}");
  assert!(error.to_string().contains("version 2"), "{error}");
}

#[test]
fn unknown_fields_report_the_field_and_line() {
  let error = schema::parse::parse_str(
    "version = 1\n[[table]]\nname = \"users\"\nbogus = true\n",
    Path::new("schema.toml"),
  )
  .expect_err("unknown field");
  let text = error.to_string();
  assert!(text.contains("bogus"), "{text}");
  assert!(text.contains("line 4"), "{text}");
}

#[test]
fn missing_optional_fields_get_documented_defaults() {
  let loaded = schema::load(&fixture("minimal.toml")).expect("minimal");
  assert_eq!(loaded.ir.project.dialect, "postgres");
  assert_eq!(loaded.ir.project.default_schema, "public");
  assert!(!loaded.ir.project.create_default_schema);
  assert!(loaded.ir.tables.is_empty());
}

#[test]
fn directory_merge_is_deterministic_and_rejects_duplicates() {
  for entry in fs::read_dir(fixture("directory")).expect("directory fixture") {
    let path = entry.expect("entry").path();
    let raw = fs::read_to_string(&path).expect("read directory fixture");
    assert_canonical(&raw);
    assert_json_schema(&path);
  }

  let loaded = schema::load(&fixture("directory")).expect("directory");
  let names = loaded
    .ir
    .tables
    .keys()
    .map(|name| name.name.as_str())
    .collect::<Vec<_>>();
  assert_eq!(names, ["users", "posts"]);

  let error = schema::parse::parse_dir(&fixture("duplicate")).expect_err("duplicate table");
  let text = error.to_string();
  assert!(text.contains("duplicate table"), "{text}");
  assert!(text.contains("00_users.toml"), "{text}");
  assert!(text.contains("10_users_again.toml"), "{text}");
}

#[test]
fn canonicalization_preserves_semantic_array_order() {
  let raw = "version = 1\n\n[[enum]]\nname = \"status\"\nvalues = [\"z\", \"a\", \"m\"]\n\n[[table]]\nname = \"items\"\n\n[[table.column]]\nname = \"second\"\ntype = \"text\"\n\n[[table.column]]\nname = \"first\"\ntype = \"text\"\n";
  let formatted = schema::format::format_str(raw).expect("format");
  let z = formatted.find("\"z\"").expect("z");
  let a = formatted.find("\"a\"").expect("a");
  let m = formatted.find("\"m\"").expect("m");
  assert!(z < a && a < m, "{formatted}");

  let names = schema::parse::parse_str(&formatted, Path::new("schema.toml"))
    .and_then(schema::resolve::resolve)
    .expect("resolve")
    .tables
    .into_values()
    .next()
    .expect("table")
    .columns
    .keys()
    .cloned()
    .collect::<Vec<_>>();
  assert_eq!(names, ["second", "first"]);
}

#[test]
fn formatter_rejects_comments_instead_of_dropping_them() {
  let path = fixture("comments/commented.toml");
  let raw = fs::read_to_string(&path).expect("read");
  schema::load(&path).expect("parser accepts comments");
  assert_json_schema(&path);

  let error = schema::format::format_str(&raw).expect_err("comments");
  assert!(error.to_string().contains("cannot preserve comments"), "{error}");
}

#[test]
fn ir_serialization_round_trips_and_is_deterministic() {
  let loaded = schema::load(&fixture("full.toml")).expect("full fixture");
  let first = serde_json::to_string(&loaded.ir).expect("serialize IR");
  let roundtrip: ir::Schema = serde_json::from_str(&first).expect("deserialize IR");
  assert_eq!(roundtrip, loaded.ir);
  assert_eq!(first, serde_json::to_string(&roundtrip).expect("serialize IR"));
  assert!(Plan::between(&loaded.ir, &roundtrip).is_empty());
}

#[test]
fn ir_rejects_unknown_and_missing_fields() {
  let loaded = schema::load(&fixture("minimal.toml")).expect("minimal");
  let mut value = serde_json::to_value(&loaded.ir).expect("serialize IR");
  value
    .as_object_mut()
    .expect("object")
    .insert("bogus".to_string(), serde_json::Value::Bool(true));
  let error = serde_json::from_value::<ir::Schema>(value).expect_err("unknown IR field");
  assert!(error.to_string().contains("unknown field"), "{error}");

  let mut value = serde_json::to_value(&loaded.ir).expect("serialize IR");
  value.as_object_mut().expect("object").remove("project");
  let error = serde_json::from_value::<ir::Schema>(value).expect_err("missing IR field");
  assert!(error.to_string().contains("missing field"), "{error}");

  let value = serde_json::json!({ "expr": "now()", "extra": true });
  let error = serde_json::from_value::<ir::DefaultValue>(value).expect_err("unknown default field");
  assert!(!error.to_string().is_empty(), "{error}");
}

#[test]
fn json_schema_is_versioned_and_deterministic() {
  let value = schema::json_schema().expect("json schema");
  assert_eq!(
    value["$id"].as_str(),
    Some("https://github.com/ffimnsr/midas-rs/schemas/schema.schema.json")
  );
  assert_eq!(value["title"].as_str(), Some("Midas schema file"));
  assert_eq!(value["x-midas-dsl-version"].as_u64(), Some(1));

  let first = serde_json::to_vec(&value).expect("serialize");
  let second = serde_json::to_vec(&schema::json_schema().expect("json schema")).expect("serialize");
  assert_eq!(first, second);
}

#[test]
fn checked_in_v1_state_fixture_loads() {
  let snapshot = state::read(&state_fixture()).expect("v1 state fixture");
  assert_eq!(snapshot.state_version, state::STATE_FORMAT_VERSION);
  assert!(!snapshot.schema_hash.is_empty());
  assert!(!snapshot.schema.tables.is_empty());
}

#[test]
fn published_schemas_are_canonical_and_validate() {
  let root = repo_root();
  for path in [
    root.join("schemas/todo-app.toml"),
    root.join("contrib/todo-app/schema.toml"),
  ] {
    let raw = fs::read_to_string(&path).expect("read published schema");
    assert_canonical(&raw);
    schema::load(&path).expect("published schema validates");
    assert_json_schema(&path);
  }
}
