//! Resolver unit tests.

use super::*;

use crate::schema::parse::parse_str;

fn resolve_str(raw: &str) -> crate::Result<ir::Schema> {
  resolve(parse_str(raw, std::path::Path::new("schema.toml"))?)
}

#[test]
fn duplicate_columns_are_rejected() {
  let error = resolve_str(
    "version = 1\n[[table]]\nname = \"t\"\n\
     [[table.column]]\nname = \"id\"\ntype = \"bigint\"\n\
     [[table.column]]\nname = \"id\"\ntype = \"text\"\n",
  )
  .expect_err("duplicate column");
  assert!(error.to_string().contains("duplicate column"));
}

#[test]
fn column_shorthands_become_constraints_and_indexes() {
  let schema = resolve_str(
    r#"
version = 1
[project]
default_schema = "app"

[[table]]
name = "users"
[[table.column]]
name = "id"
type = "bigint"
primary_key = true
[[table.column]]
name = "email"
type = "text"
unique = true
index = true
"#,
  )
  .expect("resolve");

  let table = schema.tables.values().next().expect("table");
  assert_eq!(table.primary_key, Some(vec!["id".to_string()]));
  assert!(table
    .constraints
    .iter()
    .any(|constraint| constraint.kind == ir::ConstraintType::Unique));
  assert_eq!(table.indexes.len(), 1);
}

#[test]
fn foreign_keys_default_to_the_target_primary_key() {
  let schema = resolve_str(
    r#"
version = 1
[project]
default_schema = "app"

[[table]]
name = "orgs"
primary_key = ["id"]
[[table.column]]
name = "id"
type = "bigint"

[[table]]
name = "users"
[[table.column]]
name = "org_id"
type = "bigint"
references = { table = "orgs" }
"#,
  )
  .expect("resolve");
  let users = schema
    .tables
    .get(&ir::QualifiedName::new(Some("app".to_string()), "users"))
    .expect("users");
  let foreign = users
    .constraints
    .iter()
    .find(|constraint| constraint.kind == ir::ConstraintType::ForeignKey)
    .expect("foreign key");
  assert_eq!(
    foreign.references.as_ref().expect("reference").columns,
    vec!["id".to_string()]
  );
}

#[test]
fn scalar_expressions_cannot_smuggle_statements() {
  let error = resolve_str(
    r#"
version = 1
[[table]]
name = "users"
[[table.column]]
name = "id"
type = "bigint"
default = { expr = "drop table users;" }
"#,
  )
  .expect_err("semicolon");
  assert!(error.to_string().contains("must not contain"));
}

#[test]
fn view_with_clause_composes_in_insertion_order() {
  let schema = resolve_str(
    r#"
version = 1
[[view]]
name = "monthly_rollup"
with = { monthly = "select 1 as m", active = "select 2 as a" }
definition = "select m from monthly"
"#,
  )
  .expect("view");
  let view = schema
    .views
    .values()
    .find(|view| view.name.name == "monthly_rollup")
    .expect("view ir");
  assert_eq!(
    view.definition.as_str(),
    "with monthly as (select 1 as m), active as (select 2 as a) select m from monthly"
  );
}

#[test]
fn recursive_views_emit_the_keyword() {
  let schema = resolve_str(
    r#"
version = 1
[[view]]
name = "tree"
recursive = true
with = { walk = "select 1" }
definition = "select * from walk"
"#,
  )
  .expect("view");
  let view = schema
    .views
    .values()
    .find(|view| view.name.name == "tree")
    .expect("view");
  assert_eq!(
    view.definition.as_str(),
    "with recursive walk as (select 1) select * from walk"
  );
}

#[test]
fn view_with_validation_errors_are_actionable() {
  let semicolon = resolve_str(
    r#"
version = 1
[[view]]
name = "v"
with = { bad = "select 1;" }
definition = "select * from bad"
"#,
  )
  .expect_err("semicolon");
  assert!(semicolon.to_string().contains("CTE `bad`"), "{semicolon}");
  assert!(semicolon.to_string().contains("must not contain"), "{semicolon}");

  let conflict = resolve_str(
    r#"
version = 1
[[view]]
name = "v"
with = { a = "select 1" }
definition = "with b as (select 2) select * from a"
"#,
  )
  .expect_err("conflict");
  assert!(
    conflict.to_string().contains("already starts with `with`"),
    "{conflict}"
  );

  let orphan = resolve_str(
    r#"
version = 1
[[view]]
name = "v"
recursive = true
definition = "select 1"
"#,
  )
  .expect_err("recursive");
  assert!(
    orphan.to_string().contains("without a non-empty `with`"),
    "{orphan}"
  );

  let reserved = resolve_str(
    r#"
version = 1
[[view]]
name = "v"
with = { recursive = "select 1" }
definition = "select * from recursive"
"#,
  )
  .expect_err("reserved");
  assert!(
    reserved.to_string().contains("cannot name a CTE `recursive`"),
    "{reserved}"
  );

  let invalid = resolve_str(
    r#"
version = 1
[[view]]
name = "v"
with = { "bad-name" = "select 1" }
definition = "select 1"
"#,
  )
  .expect_err("invalid name");
  assert!(invalid.to_string().contains("[A-Za-z_]"), "{invalid}");
}

#[test]
fn materialized_views_compose_with_clauses() {
  let schema = resolve_str(
    r#"
version = 1
[[view]]
name = "m"
materialized = true
with = { x = "select 1" }
definition = "select * from x"
"#,
  )
  .expect("view");
  let view = schema
    .views
    .values()
    .find(|view| view.name.name == "m")
    .expect("view");
  assert!(view.materialized);
  assert_eq!(view.definition.as_str(), "with x as (select 1) select * from x");
}
