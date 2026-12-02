//! Phase 9 parity: TOML and schema.midas produce the same AST, IR, SQL, and
//! diagnostics.

use std::fs;
use std::path::{
  Path,
  PathBuf,
};

use midas_schema::schema::{
  self,
  ast,
  ir,
  midas,
  resolve,
  validate,
};

fn fixture(name: &str) -> PathBuf {
  Path::new(env!("CARGO_MANIFEST_DIR"))
    .join("tests/fixtures/parity/v1")
    .join(name)
}

fn read(name: &str) -> String {
  fs::read_to_string(fixture(name)).expect("read fixture")
}

fn toml_ast(name: &str) -> ast::File {
  schema::parse::parse_file(&fixture(name)).expect("parse TOML")
}

fn midas_ast(name: &str) -> ast::File {
  midas::parse_file(&fixture(name)).expect("parse schema.midas").ast
}

fn toml_ir(name: &str) -> ir::Schema {
  resolve::resolve(toml_ast(name)).expect("resolve TOML")
}

fn midas_ir(name: &str) -> ir::Schema {
  resolve::resolve(midas_ast(name)).expect("resolve schema.midas")
}

fn pairs() -> [&'static str; 4] {
  ["full", "kitchen-sink", "minimal", "views"]
}

#[test]
fn every_pair_produces_the_same_ir_sql_and_diagnostics() {
  for pair in pairs() {
    let toml_name = format!("{pair}.toml");
    let midas_name = format!("{pair}.midas");
    let toml = toml_ir(&toml_name);
    let midas = midas_ir(&midas_name);
    assert_eq!(toml, midas, "IR mismatch for {pair}");

    let toml_sql = schema::create_sql(&toml).expect("toml sql");
    let midas_sql = schema::create_sql(&midas).expect("midas sql");
    assert_eq!(toml_sql, midas_sql, "SQL mismatch for {pair}");

    let toml_diagnostics = validate::validate(&toml).expect("toml diagnostics");
    let midas_diagnostics = validate::validate(&midas).expect("midas diagnostics");
    assert_eq!(
      toml_diagnostics.warnings, midas_diagnostics.warnings,
      "diagnostics mismatch for {pair}"
    );
  }
}

#[test]
fn formatting_is_idempotent_for_every_fixture() {
  for pair in pairs() {
    let name = format!("{pair}.midas");
    let raw = read(&name);
    let first = midas::format_str(&raw, &fixture(&name)).expect("format");
    let second = midas::format_str(&first, &fixture(&name)).expect("format again");
    assert_eq!(first, second, "formatting is not idempotent for {pair}");
    assert_eq!(first, raw, "fixture {pair} is not canonically formatted");
    assert!(first.ends_with('\n'));
    assert!(!first.contains('\r'));
  }
}

#[test]
fn toml_to_midas_to_ir_round_trips() {
  for pair in pairs() {
    let toml_name = format!("{pair}.toml");
    let ast = toml_ast(&toml_name);
    let text = midas::write_ast(&ast, &midas::Comments::default());
    let reparsed = midas::parse_str(&text, Path::new("generated.midas")).expect("reparse");
    let generated = resolve::resolve(reparsed.ast.clone()).expect("resolve generated");
    assert_eq!(toml_ir(&toml_name), generated, "round trip mismatch for {pair}");

    let rewritten = midas::write_ast(&reparsed.ast, &reparsed.comments);
    assert_eq!(text, rewritten, "writer is not idempotent for {pair}");
  }
}

#[test]
fn midas_to_toml_round_trips_through_the_ir() {
  for pair in pairs() {
    let midas_name = format!("{pair}.midas");
    let ir = midas_ir(&midas_name);
    let text = schema::to_toml(&ir).expect("write toml");
    let reparsed = schema::parse::parse_str(&text, Path::new("generated.toml")).expect("parse toml");
    let round_tripped = resolve::resolve(reparsed).expect("resolve round trip");
    assert_eq!(ir, round_tripped, "TOML round trip mismatch for {pair}");
  }
}

#[test]
fn comments_survive_formatting() {
  let raw = "\
version 1

// top-level schema note
schema app

// user model note
model User {
  // identifier note
  id BigInt @id // trailing note
  email String @unique
}

statistics stats {
  table = \"users\"
  columns = [\"id\"] // stats trailing
}
";
  let formatted = midas::format_str(raw, Path::new("schema.midas")).expect("format");
  for comment in [
    "top-level schema note",
    "user model note",
    "identifier note",
    "trailing note",
    "stats trailing",
  ] {
    assert!(formatted.contains(comment), "missing {comment} in {formatted}");
  }
  assert!(
    formatted.contains("columns = [\"id\"] // stats trailing"),
    "{formatted}"
  );
  let again = midas::format_str(&formatted, Path::new("schema.midas")).expect("format again");
  assert_eq!(formatted, again);
}

#[test]
fn kitchen_sink_covers_every_top_level_kind() {
  let file = midas_ast("kitchen-sink.midas");
  assert!(!file.schema.is_empty());
  assert!(!file.extension.is_empty());
  assert!(!file.enums.is_empty());
  assert!(!file.domain.is_empty());
  assert!(!file.composite.is_empty());
  assert!(!file.range.is_empty());
  assert!(!file.collation.is_empty());
  assert!(!file.sequence.is_empty());
  assert!(!file.table.is_empty());
  assert!(!file.view.is_empty());
  assert!(file.view[0].with.is_some());
  assert_eq!(file.view[0].recursive, Some(false));
  assert!(!file.function.is_empty());
  assert!(!file.procedure.is_empty());
  assert!(!file.trigger.is_empty());
  assert!(!file.policy.is_empty());
  assert!(!file.role.is_empty());
  assert!(!file.grant.is_empty());
  assert!(!file.default_privilege.is_empty());
  assert!(!file.publication.is_empty());
  assert!(!file.subscription.is_empty());
  assert!(!file.statistics.is_empty());
  assert!(!file.raw.is_empty());
  assert!(!file.ignore.is_empty());
}

#[test]
fn kitchen_sink_midas_covers_every_ast_field() {
  let file = midas_ast("kitchen-sink.midas");

  assert!(file.project.create_default_schema);
  assert_eq!(file.project.schema.as_deref(), Some("schema.toml"));
  assert_eq!(file.project.schema_dir.as_deref(), Some("schemas"));
  assert_eq!(file.schema[0].authorization.as_deref(), Some("app_owner"));
  assert_eq!(file.schema[0].comment.as_deref(), Some("Kitchen-sink schema"));
  assert_eq!(file.extension[0].schema.as_deref(), Some("app"));
  assert_eq!(file.extension[0].version.as_deref(), Some("1.3"));
  assert_eq!(file.extension[0].comment.as_deref(), Some("Crypto helpers"));
  assert_eq!(file.enums[0].on_remove_value.as_deref(), Some("recreate"));
  assert_eq!(file.enums[0].comment.as_deref(), Some("Kitchen status"));
  assert_eq!(file.domain[0].collation.as_deref(), Some("app.kitchen_coll"));
  assert_eq!(file.domain[0].comment.as_deref(), Some("Kitchen code"));
  assert!(matches!(file.domain[0].default, Some(ast::DefaultValue::Expr(_))));
  assert_eq!(file.composite[0].comment.as_deref(), Some("Kitchen pair"));
  assert_eq!(
    file.composite[0].field[0].collation.as_deref(),
    Some("app.kitchen_coll")
  );
  assert_eq!(file.composite[0].field[0].comment.as_deref(), Some("Left side"));
  assert_eq!(file.range[0].collation.as_deref(), Some("app.kitchen_coll"));
  assert_eq!(
    file.range[0].canonical.as_deref(),
    Some("app.kitchen_range_canonical")
  );
  assert_eq!(
    file.range[0].subtype_diff.as_deref(),
    Some("app.kitchen_range_diff")
  );
  assert_eq!(file.range[0].comment.as_deref(), Some("Kitchen range"));
  assert_eq!(file.collation[0].comment.as_deref(), Some("Kitchen collation"));
  assert_eq!(file.collation[0].deterministic, Some(false));
  assert!(file.sequence[0].owned_by.is_some());
  assert_eq!(file.sequence[0].comment.as_deref(), Some("Kitchen sequence"));

  let table = |name: &str| {
    file
      .table
      .iter()
      .find(|table| table.name == name)
      .unwrap_or_else(|| panic!("table {name}"))
  };
  let kitchen = table("kitchen_a");
  assert_eq!(kitchen.unlogged, Some(true));
  assert_eq!(kitchen.force_row_level_security, Some(true));
  assert_eq!(kitchen.replica_identity.as_deref(), Some("full"));
  assert_eq!(kitchen.tablespace.as_deref(), Some("pg_default"));
  assert_eq!(kitchen.access_method.as_deref(), Some("heap"));
  assert_eq!(kitchen.options.get("fillfactor"), Some(&ast::Scalar::Integer(70)));
  assert_eq!(kitchen.was.as_deref(), Some("kitchen_a_old"));
  assert_eq!(kitchen.comment.as_deref(), Some("Kitchen table"));

  let column = |table_name: &str, name: &str| {
    table(table_name)
      .column
      .iter()
      .find(|column| column.name == name)
      .unwrap_or_else(|| panic!("column {table_name}.{name}"))
  };
  assert!(matches!(
    column("kitchen_a", "id").identity,
    Some(ast::BoolOrIdentity::Table(_))
  ));
  assert!(matches!(
    column("kitchen_a", "slug").unique,
    Some(ast::BoolOrUnique::Table(_))
  ));
  assert!(matches!(
    column("kitchen_a", "code").index,
    Some(ast::BoolOrIndex::Table(_))
  ));
  assert!(matches!(
    column("kitchen_a", "parent_id").references,
    Some(ast::StringOrReference::Table(_))
  ));
  assert!(matches!(
    column("kitchen_a", "score").check,
    Some(ast::CheckShorthand::Table(_))
  ));
  assert!(column("kitchen_a", "payload").generated.is_some());
  assert_eq!(
    column("kitchen_a", "note").collation.as_deref(),
    Some("app.kitchen_coll")
  );
  assert_eq!(column("kitchen_a", "note").compression.as_deref(), Some("pglz"));
  assert_eq!(column("kitchen_a", "note").storage.as_deref(), Some("external"));
  assert_eq!(column("kitchen_a", "note").using.as_deref(), Some("note::text"));
  assert_eq!(
    column("kitchen_a", "renamed_note").was.as_deref(),
    Some("old_note")
  );
  assert!(matches!(
    column("kitchen_a", "multi_check").check,
    Some(ast::CheckShorthand::List(_))
  ));
  assert!(matches!(
    column("kitchen_a", "simple_check").check,
    Some(ast::CheckShorthand::String(_))
  ));
  assert_eq!(column("kitchen_a", "primary_hint").primary_key, Some(false));
  assert!(matches!(
    column("kitchen_a", "unique_off").unique,
    Some(ast::BoolOrUnique::Bool(false))
  ));
  assert!(matches!(
    column("kitchen_a", "index_off").index,
    Some(ast::BoolOrIndex::Bool(false))
  ));

  let target = table("kitchen_target");
  assert_eq!(target.constraint.len(), 4);
  assert_eq!(target.index.len(), 1);
  let index = &target.index[0];
  assert_eq!(index.method.as_deref(), Some("btree"));
  assert_eq!(index.include, ["owner"]);
  assert_eq!(
    index.where_clause.as_deref(),
    Some("owner <> ''\nand owner <> 'system'")
  );
  assert_eq!(index.tablespace.as_deref(), Some("pg_default"));
  assert_eq!(index.concurrent, Some(true));
  assert_eq!(index.nulls_not_distinct, Some(true));
  assert_eq!(index.columns.len(), 2);

  assert_eq!(
    table("kitchen_parts")
      .partition_by
      .as_ref()
      .map(|p| p.strategy.as_str()),
    Some("range")
  );
  assert_eq!(table("kitchen_parts").partition.len(), 2);
  assert_eq!(
    table("kitchen_list").partition[0].bound.values,
    vec![
      ast::Scalar::Integer(1),
      ast::Scalar::Integer(2),
      ast::Scalar::Integer(3)
    ]
  );
  assert_eq!(table("kitchen_list").partition[1].bound.default, Some(true));
  assert_eq!(table("kitchen_hash").partition[0].bound.modulus, Some(4));
  assert_eq!(table("kitchen_inherit").inherits, ["app.kitchen_a"]);
  assert_eq!(
    table("kitchen_inherit").was.as_deref(),
    Some("kitchen_inherit_old")
  );

  let view = |name: &str| {
    file
      .view
      .iter()
      .find(|view| view.name == name)
      .unwrap_or_else(|| panic!("view {name}"))
  };
  assert_eq!(view("kitchen_view").check_option.as_deref(), Some("local"));
  assert_eq!(view("kitchen_view").comment.as_deref(), Some("Kitchen view"));
  assert_eq!(view("kitchen_materialized").with_data, Some(false));
  assert_eq!(view("kitchen_materialized").index.len(), 1);
  assert_eq!(
    view("kitchen_materialized").comment.as_deref(),
    Some("Kitchen materialized view")
  );

  let function = &file.function[0];
  assert_eq!(function.strict, Some(true));
  assert_eq!(function.leakproof, Some(true));
  assert_eq!(function.parallel.as_deref(), Some("safe"));
  assert_eq!(function.cost, Some(10.5));
  assert_eq!(function.rows, Some(1.0));
  assert_eq!(function.set, ["search_path = app, public"]);
  assert_eq!(function.args[0].mode.as_deref(), Some("in"));
  assert!(function.args[0].default.is_some());
  assert_eq!(function.comment.as_deref(), Some("Kitchen function"));

  let procedure = &file.procedure[0];
  assert_eq!(procedure.security.as_deref(), Some("definer"));
  assert_eq!(procedure.strict, Some(false));
  assert_eq!(procedure.leakproof, Some(false));
  assert_eq!(procedure.parallel.as_deref(), Some("unsafe"));
  assert_eq!(procedure.cost, Some(1.5));
  assert_eq!(procedure.args[0].mode.as_deref(), Some("inout"));
  assert_eq!(procedure.comment.as_deref(), Some("Kitchen procedure"));

  let trigger = &file.trigger[0];
  assert_eq!(
    trigger.when_clause.as_deref(),
    Some("new.slug <> ''\nand new.slug is not null")
  );
  assert!(trigger.referencing.is_some());
  assert!(trigger.constraint.is_some());
  assert_eq!(trigger.execute.args, ["slug"]);
  assert_eq!(trigger.comment.as_deref(), Some("Kitchen trigger"));

  let policy = &file.policy[0];
  assert_eq!(policy.command.as_deref(), Some("all"));
  assert_eq!(policy.permissive, Some(false));
  assert_eq!(policy.using.as_deref(), Some("true\nand true"));
  assert_eq!(policy.with_check.as_deref(), Some("true\nor false"));
  assert_eq!(policy.comment.as_deref(), Some("Kitchen policy"));

  let reader = file
    .role
    .iter()
    .find(|role| role.name == "kitchen_reader")
    .expect("reader");
  assert_eq!(reader.login, Some(true));
  assert_eq!(reader.connection_limit, Some(5));
  assert_eq!(reader.member_of, ["kitchen_writer"]);
  assert!(matches!(reader.password, Some(ast::Secret::Value(_))));
  let writer = file
    .role
    .iter()
    .find(|role| role.name == "kitchen_writer")
    .expect("writer");
  assert!(matches!(writer.password, Some(ast::Secret::Env(_))));

  assert_eq!(file.grant[0].columns, ["slug", "code"]);
  assert_eq!(file.default_privilege[0].on_type, "tables");
  assert_eq!(file.publication[0].publish_via_partition_root, Some(true));
  assert_eq!(file.subscription[0].enabled, Some(true));
  assert!(matches!(file.subscription[0].connection, ast::Secret::Env(_)));
  assert_eq!(file.statistics[0].kinds, ["dependencies", "mcv"]);
  assert_eq!(file.statistics[0].comment.as_deref(), Some("Kitchen statistics"));
  assert_eq!(file.raw[0].order, Some(50));
  assert_eq!(file.raw[0].transaction, Some(false));
  assert!(file.raw[0].down.is_some());
  assert_eq!(file.ignore[0].schema.as_deref(), Some("app"));
  assert_eq!(file.ignore[0].reason.as_deref(), Some("owned by another tool"));
}

#[test]
fn missing_and_unsupported_versions_are_rejected() {
  let error = midas::parse_str("", Path::new("schema.midas")).expect_err("missing version");
  assert!(error.to_string().contains("version 1"), "{error}");

  let error = midas::parse_str("version 2\n", Path::new("schema.midas")).expect_err("version");
  assert!(matches!(error, midas_schema::Error::Unsupported(_)));
  assert!(error.to_string().contains("version 2"), "{error}");

  let error = midas::parse_str("version 1\nversion 1\n", Path::new("schema.midas")).expect_err("dup");
  assert!(error.to_string().contains("duplicate"), "{error}");
}

#[test]
fn duplicate_fields_blocks_and_attributes_are_rejected() {
  let error = midas::parse_str(
    "version 1\nmodel User {\n  id BigInt\n  id String\n}\n",
    Path::new("schema.midas"),
  )
  .expect_err("duplicate field");
  assert!(error.to_string().contains("duplicate model field"), "{error}");

  let error = midas::parse_str(
    "version 1\nmodel User {\n  id BigInt @id @id\n}\n",
    Path::new("schema.midas"),
  )
  .expect_err("duplicate attribute");
  assert!(error.to_string().contains("duplicate `@id`"), "{error}");

  let error = midas::parse_str(
    "version 1\nenum Status {\n  a\n  a\n}\n",
    Path::new("schema.midas"),
  )
  .expect_err("duplicate enum value");
  assert!(error.to_string().contains("duplicate enum value"), "{error}");

  let error = midas::parse_str(
    "version 1\nproject {\n}\nproject {\n}\n",
    Path::new("schema.midas"),
  )
  .expect_err("duplicate project");
  assert!(error.to_string().contains("duplicate `project`"), "{error}");
}

#[test]
fn diagnostics_include_file_line_column_and_token() {
  let error = midas::parse_str(
    "version 1\nmodel User {\n  id BigInt @bogus\n}\n",
    Path::new("schema.midas"),
  )
  .expect_err("unknown attribute");
  let message = error.to_string();
  assert!(message.contains("schema.midas:3:"), "{message}");
  assert!(message.contains("bogus"), "{message}");

  let error = midas::parse_str(
    "version 1\ndomain email {\n  type = \"text\"\n  bogus = true\n}\n",
    Path::new("schema.midas"),
  )
  .expect_err("unknown field");
  let message = error.to_string();
  assert!(message.contains("schema.midas:4:"), "{message}");
  assert!(message.contains("bogus"), "{message}");
}

#[test]
fn resource_bounds_are_enforced() {
  let oversized = " ".repeat(midas::diag::MAX_FILE_BYTES + 1);
  let error = midas::parse_str(&oversized, Path::new("schema.midas")).expect_err("size");
  assert!(error.to_string().contains("limit"), "{error}");

  let mut tokens = String::from("version 1\n");
  for _ in 0..midas::diag::MAX_TOKENS {
    tokens.push_str("x ");
  }
  let error = midas::parse_str(&tokens, Path::new("schema.midas")).expect_err("tokens");
  assert!(error.to_string().contains("token limit"), "{error}");

  let depth = 80;
  let nested = format!(
    "version 1\ndomain x {{\n  type = {}{}\n}}\n",
    "[".repeat(depth),
    "]".repeat(depth)
  );
  let error = midas::parse_str(&nested, Path::new("schema.midas")).expect_err("depth");
  assert!(error.to_string().contains("depth"), "{error}");
}

#[test]
fn zero_argument_defaults_use_short_form() {
  let raw = "\
version 1

model Event {
  id BigInt @id
  createdAt DateTime @default(now())
  updatedAt DateTime @default(expr(\"now()\"))
  label String @default(\"now()\")
}

domain stamp {
  type = \"timestamptz\"
  default = now()
}

domain stamp_copy {
  type = \"timestamptz\"
  default = expr(\"now()\")
}

domain keyword_call {
  type = \"text\"
  default = expr(\"false()\")
}
";
  let parsed = midas::parse_str(raw, Path::new("schema.midas")).expect("parse");
  let columns = &parsed.ast.table[0].column;
  assert_eq!(
    columns[1].default,
    Some(ast::DefaultValue::Expr(ast::Expr {
      expr: "now()".to_string()
    }))
  );
  assert_eq!(columns[1].default, columns[2].default);
  assert_eq!(
    columns[3].default,
    Some(ast::DefaultValue::String("now()".to_string()))
  );
  assert_eq!(
    parsed.ast.domain[0].default,
    Some(ast::DefaultValue::Expr(ast::Expr {
      expr: "now()".to_string()
    }))
  );
  assert_eq!(parsed.ast.domain[0].default, parsed.ast.domain[1].default);

  let first = midas::format_str(raw, Path::new("schema.midas")).expect("format");
  assert!(first.contains("createdAt DateTime @default(now())"), "{first}");
  assert!(first.contains("updatedAt DateTime @default(now())"), "{first}");
  assert!(first.contains("label String @default(\"now()\")"), "{first}");
  assert_eq!(first.matches("default = now()").count(), 2, "{first}");
  assert!(first.contains("default = expr(\"false()\")"), "{first}");
  let second = midas::format_str(&first, Path::new("schema.midas")).expect("format again");
  assert_eq!(first, second);
}

#[test]
fn function_call_arguments_require_expr_marker() {
  let raw = "version 1\n\nmodel Event {\n  createdAt DateTime @default(now(1))\n}\n";
  let message = midas::format_str(raw, Path::new("schema.midas"))
    .expect_err("arguments must fail")
    .to_string();
  assert!(message.contains("no arguments"), "{message}");
  assert!(message.contains("expr(\"...\")"), "{message}");
  assert!(message.contains("schema.midas:4:"), "{message}");
}

#[test]
fn midas_comments_inside_inline_calls_are_rejected() {
  let error = midas::parse_str(
    "version 1\nmodel x {\n  at DateTime @default(now(\n    // nope\n  ))\n}\n",
    Path::new("schema.midas"),
  )
  .expect_err("comment in call");
  assert!(
    error.to_string().contains("comments are not supported"),
    "{error}"
  );

  let error = midas::parse_str(
    "version 1\nmodel x {\n  at DateTime @default(now\n    // nope\n  ())\n}\n",
    Path::new("schema.midas"),
  )
  .expect_err("comment before call paren");
  assert!(
    error.to_string().contains("comments are not supported"),
    "{error}"
  );

  let error = midas::parse_str(
    "version 1\nmodel x {\n  at DateTime @default(expr(\n    // nope\n    \"now()\"))\n}\n",
    Path::new("schema.midas"),
  )
  .expect_err("comment inside expr");
  assert!(
    error.to_string().contains("comments are not supported"),
    "{error}"
  );
}

#[test]
fn midas_comments_inside_inline_values_are_rejected() {
  let error = midas::parse_str(
    "version 1\ndomain x {\n  type = [\n    // nope\n    \"text\",\n  ]\n}\n",
    Path::new("schema.midas"),
  )
  .expect_err("comment in value");
  assert!(
    error.to_string().contains("comments are not supported"),
    "{error}"
  );

  let error = midas::parse_str(
    "version 1\ndomain x {\n  type = [\"text\", // nope\n    \"text\"]\n}\n",
    Path::new("schema.midas"),
  )
  .expect_err("trailing comment in value");
  assert!(
    error.to_string().contains("comments are not supported"),
    "{error}"
  );
}
