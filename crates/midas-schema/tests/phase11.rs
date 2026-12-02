//! Phase 11 heredoc, CTE, and lint integration tests.

use std::path::Path;

use midas_schema::schema::{
  self,
  ir,
};

fn resolve_midas(raw: &str) -> midas::Result<ir::Schema> {
  let ast = schema::midas::parse_str(raw, Path::new("schema.midas"))?.ast;
  schema::resolve::resolve(ast)
}

#[test]
fn scalar_heredocs_reject_semicolons() {
  let error = resolve_midas(
    "version 1\n\
     view v {\n\
       definition = sql`\n\
         select 1;\n\
         `\n\
     }\n",
  )
  .expect_err("scalar semicolon");
  assert!(error.to_string().contains("must not contain"), "{error}");
}

#[test]
fn routine_and_raw_heredocs_allow_semicolons() {
  let schema = resolve_midas(
    "version 1\n\
     function f {\n\
       language = \"sql\"\n\
       body = sql`\n\
         select 1;\n\
         select 2;\n\
         `\n\
     }\n\
     raw refresh {\n\
       up = sql`\n\
         select 1;\n\
         select 2;\n\
         `\n\
     }\n",
  )
  .expect("statement semicolons");
  let function = schema.functions.values().next().expect("function");
  assert!(function.body.as_str().contains(';'));
  assert!(schema.raw[0].up.as_str().contains(';'));
}

#[test]
fn heredocs_work_in_defaults_and_model_attributes() {
  let schema = resolve_midas(
    "version 1\n\
     model m {\n\
       id BigInt @id\n\
       created_at DateTime @default(expr(sql`\n\
         current_timestamp\n\
         `))\n\
       state String @default(sql`\n\
         'draft'\n\
         `)\n\
       @@check(sql`\n\
         id > 0\n\
         `, name: \"m_id_check\")\n\
       @@schema(\"app\")\n\
     }\n",
  )
  .expect("fenced defaults");
  let table = schema.tables.values().next().expect("table");
  assert!(table.columns.contains_key("created_at"));
  assert!(table.columns.contains_key("state"));
}

#[test]
fn cte_heredocs_reject_semicolons() {
  let error = resolve_midas(
    "version 1\n\
     view v {\n\
       with = { cte = sql`\n\
         select 1;\n\
         ` }\n\
       definition = \"select * from cte\"\n\
     }\n",
  )
  .expect_err("cte semicolon");
  assert!(error.to_string().contains("CTE `cte`"), "{error}");
}

#[test]
fn fenced_checks_and_defaults_reject_semicolons() {
  let check = resolve_midas(
    "version 1\n\
     model m {\n\
       id BigInt @id @check(sql`\n\
         id > 0;\n\
         `)\n\
     }\n",
  )
  .expect_err("check semicolon");
  assert!(check.to_string().contains("must not contain"), "{check}");

  let default = resolve_midas(
    "version 1\n\
     model m {\n\
       id BigInt @id\n\
       created_at DateTime @default(expr(sql`\n\
         now();\n\
         `))\n\
     }\n",
  )
  .expect_err("default semicolon");
  assert!(default.to_string().contains("must not contain"), "{default}");
}

#[test]
fn emitting_the_same_fixture_twice_is_byte_identical() {
  let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/parity/v1/views.toml");
  let schema = schema::load_ir(&path).expect("load views fixture");
  let first = schema::create_sql(&schema).expect("sql");
  let second = schema::create_sql(&schema).expect("sql again");
  assert_eq!(first, second);
}

#[test]
fn lint_reports_unknown_relations_without_failing() {
  let raw = "\
version = 1\n\
[[view]]\n\
name = \"public.broken\"\n\
definition = \"select * from public.missing\"\n";
  let warnings = schema::lint::lint_source(raw, Path::new("schema.toml")).expect("lint succeeds");
  assert_eq!(warnings.len(), 1, "{warnings:?}");
  assert!(warnings[0].message.contains("unknown table"));
  assert_eq!(warnings[0].line, 3);
  assert_eq!(warnings[0].file, "schema.toml");
}

#[test]
fn lint_prefers_warnings_over_errors_for_body_sql() {
  let raw = "\
version = 1\n\
[[view]]\n\
name = \"public.broken\"\n\
definition = \"select * from (\"\n";
  let warnings = schema::lint::lint_source(raw, Path::new("schema.toml")).expect("lint");
  assert_eq!(warnings.len(), 1);
  assert!(warnings[0].message.contains("could not be parsed"));
}
