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
