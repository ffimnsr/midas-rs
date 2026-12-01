//! Phase 6: code generation and offline SQLx metadata.

use std::fs;
use std::path::PathBuf;

use midas_schema::{
  codegen,
  offline,
  schema,
};

fn fixture(name: &str) -> PathBuf {
  PathBuf::from(env!("CARGO_MANIFEST_DIR"))
    .join("../midas/tests/fixtures")
    .join(name)
}

#[test]
fn generated_models_match_the_checked_in_fixture() {
  let loaded = schema::load(&fixture("codegen/schema.toml")).expect("schema");
  let generated = codegen::generate(&loaded.ir).expect("generate");
  let checked_in = fs::read_to_string(fixture("codegen/src/models.rs")).expect("models.rs");
  assert_eq!(generated.source, checked_in);
}

#[test]
fn generated_models_parse_as_rust() {
  let loaded = schema::load(&fixture("codegen/schema.toml")).expect("schema");
  let generated = codegen::generate(&loaded.ir).expect("generate");
  let parsed = syn::parse_file(&generated.source).expect("generated Rust must parse");
  assert!(parsed.items.len() >= 3);
}

#[test]
fn offline_metadata_matches_cargo_sqlx_prepare_output() {
  let loaded = schema::load(&fixture("offline/schema.toml")).expect("schema");
  let report = offline::prepare(&loaded.ir, &fixture("offline")).expect("prepare");
  assert_eq!(report.queries.len(), 4, "fixture has four query macros");

  let expected = fixture("offline/expected");
  for entry in fs::read_dir(&expected).expect("expected dir") {
    let path = entry.expect("entry").path();
    let name = path.file_name().expect("name");
    let expected_value: serde_json::Value =
      serde_json::from_str(&fs::read_to_string(&path).expect("read")).expect("json");
    let query = report
      .queries
      .iter()
      .find(|query| query.filename() == name.to_string_lossy())
      .unwrap_or_else(|| panic!("missing generated metadata for {}", name.to_string_lossy()));
    assert_eq!(
      query.data,
      expected_value,
      "{} differs from cargo sqlx prepare",
      name.to_string_lossy()
    );
  }
}

#[test]
fn prepare_check_detects_stale_metadata() {
  let loaded = schema::load(&fixture("offline/schema.toml")).expect("schema");
  let temp = tempfile::tempdir().expect("temp dir");
  fs::create_dir_all(temp.path().join("src")).expect("src dir");
  fs::create_dir_all(temp.path().join(".sqlx")).expect("sqlx dir");
  let source = fs::read_to_string(fixture("offline/src/main.rs")).expect("source");
  let path = temp.path().join("src/main.rs");
  fs::write(&path, &source).expect("write source");

  let report = offline::prepare(&loaded.ir, temp.path()).expect("prepare");
  offline::write(&report, &temp.path().join(".sqlx")).expect("write metadata");
  offline::check(&loaded.ir, temp.path()).expect("fresh metadata");

  fs::write(&path, source.replace("order by id", "order by id desc")).expect("mutate");
  let error = offline::check(&loaded.ir, temp.path()).expect_err("stale metadata");
  assert!(error.to_string().contains("stale"), "{error}");
}

#[test]
fn unknown_column_reports_file_and_line() {
  let loaded = schema::load(&fixture("offline/schema.toml")).expect("schema");
  let temp = tempfile::tempdir().expect("temp dir");
  let path = temp.path().join("query.rs");
  fs::write(
    &path,
    "fn query() {\n  let _ = sqlx::query!(\"select missing from users\");\n}\n",
  )
  .expect("write");
  let error = offline::prepare(&loaded.ir, temp.path()).expect_err("unknown column");
  let message = error.to_string();
  assert!(message.contains("query.rs:2"), "{message}");
  assert!(message.contains("unknown column"), "{message}");
}

#[test]
fn prepare_is_deterministic_across_roots() {
  let loaded = schema::load(&fixture("offline/schema.toml")).expect("schema");
  let first = offline::prepare(&loaded.ir, &fixture("offline")).expect("first");
  let second = offline::prepare(&loaded.ir, &fixture("offline")).expect("second");
  assert_eq!(first, second);
}
