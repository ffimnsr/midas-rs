//! Validation rule tests.

use super::*;
use crate::schema::parse::parse_str;
use crate::schema::resolve::resolve;

fn schema(raw: &str) -> ir::Schema {
  resolve(parse_str(raw, std::path::Path::new("schema.toml")).expect("parse")).expect("resolve")
}

#[test]
fn empty_enum_is_rejected() {
  let error =
    validate(&schema("version = 1\n[[enum]]\nname = \"empty\"\nvalues = []\n")).expect_err("empty enum");
  assert!(error.to_string().contains("no values"));
}

#[test]
fn foreign_key_target_must_be_unique() {
  let error = validate(&schema(
    r#"
version = 1
[project]
default_schema = "app"
[[table]]
name = "orgs"
[[table.column]]
name = "id"
type = "bigint"
[[table]]
name = "users"
[[table.column]]
name = "org_id"
type = "bigint"
[[table.constraint]]
name = "users_org_fk"
type = "foreign_key"
columns = ["org_id"]
references = { table = "orgs", columns = ["id"] }
"#,
  ))
  .expect_err("target has no key");
  assert!(error
    .to_string()
    .contains("does not have a primary or unique key"));
}

#[test]
fn valid_full_schema_passes() {
  let diagnostics = validate(&schema(
    r#"
version = 1
[project]
default_schema = "app"
[[schema]]
name = "app"
[[enum]]
schema = "app"
name = "status"
values = ["draft", "published"]
[[table]]
schema = "app"
name = "users"
primary_key = ["id"]
[[table.column]]
name = "id"
type = "bigint"
[[table.index]]
name = "users_id_idx"
columns = ["id"]
"#,
  ))
  .expect("valid");
  assert!(diagnostics.warnings.is_empty());
}

#[test]
fn duplicate_enum_values_are_rejected() {
  let error = validate(&schema(
    "version = 1\n[[enum]]\nname = \"status\"\nvalues = [\"a\", \"a\"]\n",
  ))
  .expect_err("duplicate enum");
  assert!(error.to_string().contains("duplicate value"));
}

#[test]
fn missing_foreign_key_target_is_rejected() {
  let error = validate(&schema(
    r#"
version = 1
[[table]]
name = "users"
[[table.column]]
name = "org_id"
type = "bigint"
[[table.constraint]]
name = "users_org_fk"
type = "foreign_key"
columns = ["org_id"]
references = { table = "orgs", columns = ["id"] }
"#,
  ))
  .expect_err("missing target");
  assert!(error.to_string().contains("references missing table"));
}

#[test]
fn foreign_key_column_counts_and_types_must_match() {
  let counts = validate(&schema(
    r#"
version = 1
[[table]]
name = "orgs"
primary_key = ["id"]
[[table.column]]
name = "id"
type = "bigint"
[[table.column]]
name = "tenant"
type = "bigint"
[[table]]
name = "users"
[[table.column]]
name = "org_id"
type = "bigint"
[[table.constraint]]
name = "users_org_fk"
type = "foreign_key"
columns = ["org_id"]
references = { table = "orgs", columns = ["id", "tenant"] }
"#,
  ))
  .expect_err("count mismatch");
  assert!(counts
    .to_string()
    .contains("different source and target column counts"));

  let types = validate(&schema(
    r#"
version = 1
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
type = "text"
[[table.constraint]]
name = "users_org_fk"
type = "foreign_key"
columns = ["org_id"]
references = { table = "orgs", columns = ["id"] }
"#,
  ))
  .expect_err("type mismatch");
  assert!(types.to_string().contains("incompatible column types"));
}

#[test]
fn primary_key_and_constraints_must_reference_existing_columns() {
  let primary = validate(&schema(
    "version = 1\n[[table]]\nname = \"users\"\nprimary_key = [\"id\"]\n",
  ))
  .expect_err("missing pk column");
  assert!(primary
    .to_string()
    .contains("primary key references missing column"));

  let constraint = validate(&schema(
      "version = 1\n[[table]]\nname = \"users\"\n[[table.constraint]]\nname = \"c\"\ntype = \"unique\"\ncolumns = [\"missing\"]\n",
    ))
    .expect_err("missing constraint column");
  assert!(constraint.to_string().contains("references missing column"));
}

#[test]
fn empty_unique_and_index_definitions_are_rejected() {
  let unique = validate(&schema(
      "version = 1\n[[table]]\nname = \"t\"\n[[table.constraint]]\nname = \"c\"\ntype = \"unique\"\ncolumns = []\n",
    ))
    .expect_err("empty unique");
  assert!(unique.to_string().contains("has no columns"));

  let index = validate(&schema(
    "version = 1\n[[table]]\nname = \"t\"\n[[table.index]]\nname = \"i\"\ncolumns = []\n",
  ))
  .expect_err("empty index");
  assert!(index.to_string().contains("index `public.i` has no columns"));
}

#[test]
fn undeclared_index_columns_are_reported_as_warnings() {
  let diagnostics = validate(&schema(
    r#"
version = 1
[[table]]
schema = "app"
name = "t"
[[table.column]]
name = "id"
type = "bigint"
[[table.index]]
name = "t_created_idx"
columns = ["created_at"]
"#,
  ))
  .expect("valid with warning");
  assert!(
    diagnostics
      .warnings
      .iter()
      .any(|warning| warning.contains("created_at")),
    "{diagnostics:?}"
  );
}

#[test]
fn unqualified_types_in_the_default_schema_are_resolved() {
  let diagnostics = validate(&schema(
    r#"
version = 1
[[enum]]
name = "status"
values = ["draft", "published"]
[[table]]
name = "articles"
[[table.column]]
name = "status"
type = "status"
"#,
  ))
  .expect("valid");
  assert!(
    !diagnostics
      .warnings
      .iter()
      .any(|warning| warning.contains("unknown type")),
    "{diagnostics:?}"
  );
}

#[test]
fn unknown_custom_types_and_long_identifiers_are_reported() {
  let diagnostics = validate(&schema(
    r#"
version = 1
[[table]]
name = "t"
[[table.column]]
name = "value"
type = "citext"
[[table.column]]
name = "this_identifier_is_far_too_long_and_postgres_will_reject_it_completely"
type = "text"
"#,
  ))
  .expect("valid with warnings");
  assert!(
    diagnostics
      .warnings
      .iter()
      .any(|warning| warning.contains("unknown type")),
    "{diagnostics:?}"
  );
  assert!(
    diagnostics
      .warnings
      .iter()
      .any(|warning| warning.contains("longer than 63 bytes")),
    "{diagnostics:?}"
  );
}

#[test]
fn partition_bounds_are_validated() {
  let no_strategy = validate(&schema(
    "version = 1\n[[table]]\nname = \"t\"\n[[table.partition]]\nname = \"p\"\nbound = { default = true }\n",
  ))
  .expect_err("no strategy");
  assert!(no_strategy.to_string().contains("without `partition_by`"));

  let overlap = validate(&schema(
    r#"
version = 1
[[table]]
name = "events"
partition_by = { strategy = "range", columns = ["created_at"] }
[[table.column]]
name = "created_at"
type = "timestamptz"
[[table.partition]]
name = "a"
bound = { from = "2025-01-01", to = "2026-01-01" }
[[table.partition]]
name = "b"
bound = { from = "2025-06-01", to = "2027-01-01" }
"#,
  ))
  .expect_err("overlap");
  assert!(overlap.to_string().contains("overlap"));

  let missing_bound = validate(&schema(
    r#"
version = 1
[[table]]
name = "events"
partition_by = { strategy = "range", columns = ["created_at"] }
[[table.column]]
name = "created_at"
type = "timestamptz"
[[table.partition]]
name = "a"
bound = { from = "2025-01-01" }
"#,
  ))
  .expect_err("missing end");
  assert!(missing_bound.to_string().contains("no end bound"));

  let bad_hash = validate(&schema(
    r#"
version = 1
[[table]]
name = "events"
partition_by = { strategy = "hash", columns = ["id"] }
[[table.column]]
name = "id"
type = "bigint"
[[table.partition]]
name = "a"
bound = { modulus = 4, remainder = 4 }
"#,
  ))
  .expect_err("bad remainder");
  assert!(bad_hash.to_string().contains("invalid modulus/remainder"));
}

#[test]
fn unbalanced_raw_dollar_quotes_are_rejected() {
  let error = validate(&schema(
    "version = 1\n[[raw]]\nname = \"x\"\nup = \"create function f() as $$ select 1\"\n",
  ))
  .expect_err("unbalanced");
  assert!(error.to_string().contains("unbalanced dollar quotes"));
}

#[test]
fn invalid_grant_privilege_is_rejected() {
  let error = validate(&schema(
    "version = 1\n[[grant]]\non = \"table app.users\"\nto = [\"reader\"]\nprivileges = [\"execute\"]\n",
  ))
  .expect_err("invalid privilege");
  assert!(error.to_string().contains("not valid"));
}
