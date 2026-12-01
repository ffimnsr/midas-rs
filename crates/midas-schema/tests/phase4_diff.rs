//! Phase 4 diff and alter emission tests.

use std::path::Path;

use midas_schema::schema::plan::Plan;
use midas_schema::schema::{
  self,
  ir,
};

fn schema(raw: &str) -> ir::Schema {
  let file = schema::parse::parse_str(raw, Path::new("schema.toml")).expect("parse");
  schema::resolve::resolve(file).expect("resolve")
}

fn empty() -> ir::Schema {
  schema("version = 1\n")
}

fn script(current: &ir::Schema, desired: &ir::Schema) -> String {
  schema::migration_sql(&Plan::between(current, desired))
}

#[test]
fn add_and_drop_table_snapshot() {
  let desired =
    schema("version = 1\n[[table]]\nname = \"widget\"\n[[table.column]]\nname = \"id\"\ntype = \"bigint\"\n");
  let sql = script(&empty(), &desired);
  snapbox::assert_data_eq!(
    sql.trim_end(),
    snapbox::str![[r#"
-- !UP
create table "public"."widget" (
  "id" bigint
);

-- !DOWN
drop table if exists "public"."widget";
"#]]
  );
}

#[test]
fn add_and_drop_column_snapshot() {
  let current =
    schema("version = 1\n[[table]]\nname = \"widget\"\n[[table.column]]\nname = \"id\"\ntype = \"bigint\"\n");
  let desired = schema(
    "version = 1\n[[table]]\nname = \"widget\"\n[[table.column]]\nname = \"id\"\ntype = \"bigint\"\n[[table.column]]\nname = \"name\"\ntype = \"text\"\n",
  );
  let sql = script(&current, &desired);
  snapbox::assert_data_eq!(
    sql.trim_end(),
    snapbox::str![[r#"
-- !UP
alter table "public"."widget" add column "name" text;

-- !DOWN
alter table "public"."widget" drop column "name";
"#]]
  );
}

#[test]
fn index_and_constraint_snapshot() {
  let current =
    schema("version = 1\n[[table]]\nname = \"widget\"\n[[table.column]]\nname = \"id\"\ntype = \"bigint\"\n");
  let desired = schema(
    r#"
version = 1
[[table]]
name = "widget"
primary_key = ["id"]
[[table.column]]
name = "id"
type = "bigint"
[[table.column]]
name = "email"
type = "text"
unique = true
check = "length(email) > 3"
[[table.index]]
name = "widget_email_idx"
columns = ["email"]
"#,
  );
  let sql = script(&current, &desired);
  snapbox::assert_data_eq!(
    sql.trim_end(),
    snapbox::str![[r#"
-- !UP
alter table "public"."widget" add column "email" text;

alter table "public"."widget" add constraint "widget_pkey" primary key ("id");

alter table "public"."widget" add constraint "widget_email_check" check (length(email) > 3);

alter table "public"."widget" add constraint "widget_email_key" unique ("email");

create index "widget_email_idx" on "public"."widget" ("email");

-- !DOWN
drop index if exists "public"."widget_email_idx";

alter table "public"."widget" drop constraint "widget_email_key";

alter table "public"."widget" drop constraint "widget_email_check";

alter table "public"."widget" drop constraint "widget_pkey";

alter table "public"."widget" drop column "email";
"#]]
  );
}

#[test]
fn foreign_key_snapshot() {
  let current = schema(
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
type = "bigint"
"#,
  );
  let desired = schema(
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
type = "bigint"
references = { table = "orgs", columns = ["id"] }
"#,
  );
  let sql = script(&current, &desired);
  snapbox::assert_data_eq!(
    sql.trim_end(),
    snapbox::str![[r#"
-- !UP
alter table "public"."users" add constraint "users_org_id_fkey" foreign key ("org_id") references "public"."orgs" ("id");

-- !DOWN
alter table "public"."users" drop constraint "users_org_id_fkey";
"#]]
  );
}

#[test]
fn type_change_with_using_snapshot() {
  let current =
    schema("version = 1\n[[table]]\nname = \"widget\"\n[[table.column]]\nname = \"id\"\ntype = \"text\"\n");
  let desired = schema(
    "version = 1\n[[table]]\nname = \"widget\"\n[[table.column]]\nname = \"id\"\ntype = \"bigint\"\nusing = \"id::bigint\"\n",
  );
  let sql = script(&current, &desired);
  snapbox::assert_data_eq!(
    sql.trim_end(),
    snapbox::str![[r#"
-- !UP
alter table "public"."widget" alter column "id" type bigint using id::bigint;

-- !DOWN
alter table "public"."widget" alter column "id" type text;
"#]]
  );
}

#[test]
fn narrowing_type_change_without_using_fails() {
  let current =
    schema("version = 1\n[[table]]\nname = \"widget\"\n[[table.column]]\nname = \"id\"\ntype = \"bigint\"\n");
  let desired = schema(
    "version = 1\n[[table]]\nname = \"widget\"\n[[table.column]]\nname = \"id\"\ntype = \"integer\"\n",
  );
  let sql = script(&current, &desired);
  assert!(
    sql.contains("refusing narrowing type change"),
    "narrowing change must refuse without using:\n{sql}"
  );
}

#[test]
fn rename_table_and_column_snapshot() {
  let current = schema(
    "version = 1\n[[table]]\nname = \"users\"\n[[table.column]]\nname = \"id\"\ntype = \"bigint\"\n[[table.column]]\nname = \"email\"\ntype = \"text\"\n",
  );
  let desired = schema(
    "version = 1\n[[table]]\nname = \"people\"\nwas = \"users\"\n[[table.column]]\nname = \"id\"\ntype = \"bigint\"\n[[table.column]]\nname = \"email_address\"\nwas = \"email\"\ntype = \"text\"\n",
  );
  let sql = script(&current, &desired);
  snapbox::assert_data_eq!(
    sql.trim_end(),
    snapbox::str![[r#"
-- !UP
alter table "public"."users" rename to "people";

alter table "public"."people" rename column "email" to "email_address";

-- !DOWN
alter table "public"."people" rename column "email_address" to "email";

alter table "public"."people" rename to "users";
"#]]
  );
}

#[test]
fn enum_add_value_and_removal_snapshot() {
  let current = schema("version = 1\n[[enum]]\nname = \"status\"\nvalues = [\"draft\", \"published\"]\n");
  let desired =
    schema("version = 1\n[[enum]]\nname = \"status\"\nvalues = [\"draft\", \"published\", \"archived\"]\n");
  let sql = script(&current, &desired);
  snapbox::assert_data_eq!(
    sql.trim_end(),
    snapbox::str![[r#"
-- !UP
alter type "public"."status" add value if not exists 'archived' after 'published';

-- !DOWN
-- midas: cannot remove enum value 'archived' in DOWN
"#]]
  );

  let removed = schema("version = 1\n[[enum]]\nname = \"status\"\nvalues = [\"draft\"]\n");
  let plan = Plan::between(&desired, &removed);
  assert!(plan.requires_data_loss());
  assert!(plan.is_irreversible());
  let sql = schema::migration_sql(&plan);
  assert!(
    sql.contains("drop type if exists \"public\".\"status\";"),
    "{sql}"
  );
  assert!(
    sql.contains("create type \"public\".\"status\" as enum ('draft');"),
    "{sql}"
  );
}

#[test]
fn plan_summary_is_stable() {
  let desired =
    schema("version = 1\n[[table]]\nname = \"widget\"\n[[table.column]]\nname = \"id\"\ntype = \"bigint\"\n");
  let plan = Plan::between(&empty(), &desired);
  let summary = plan.summary();
  assert_eq!(summary.total, 1);
  assert!(!plan.requires_data_loss());
  assert_eq!(summary.phases[0].phase, "tables");
}

#[cfg(feature = "sqlite")]
#[test]
fn apply_up_then_down_returns_to_the_original_sqlite_schema() {
  use midas::sequel::sqlite::Sqlite;
  use midas::sequel::Executor;

  let dir = tempfile::tempdir().expect("temp dir");
  let path = dir.path().join("phase4.db3");
  let mut backend = Sqlite::new(&path.to_string_lossy()).expect("open sqlite");

  let current = schema(
    "version = 1\n[project]\ndefault_schema = \"\"\n[[table]]\nname = \"widget\"\n[[table.column]]\nname = \"id\"\ntype = \"bigint\"\n",
  );
  let desired = schema(
    "version = 1\n[project]\ndefault_schema = \"\"\n[[table]]\nname = \"widget\"\n[[table.column]]\nname = \"id\"\ntype = \"bigint\"\n[[table.column]]\nname = \"name\"\ntype = \"text\"\n[[table]]\nname = \"extra\"\n[[table.column]]\nname = \"id\"\ntype = \"bigint\"\n",
  );
  let baseline = Plan::between(&ir::Schema::default(), &current);
  backend
    .execute_batch(&schema::emit::alter::up(&baseline))
    .expect("create baseline");

  let plan = Plan::between(&current, &desired);
  backend
    .execute_batch(&schema::emit::alter::up(&plan))
    .unwrap_or_else(|error| panic!("{error}\n{}", schema::emit::alter::up(&plan)));
  backend
    .execute("insert into \"widget\" (\"id\", \"name\") values (1, 'a')")
    .expect("insert after up");
  backend
    .execute("insert into \"extra\" (\"id\") values (1)")
    .expect("insert extra after up");

  backend
    .execute_batch(&schema::emit::alter::down(&plan))
    .expect("apply down");
  assert!(
    backend
      .execute("insert into \"widget\" (\"id\", \"name\") values (2, 'b')")
      .is_err(),
    "dropped column must not accept inserts"
  );
  backend
    .execute("insert into \"widget\" (\"id\") values (2)")
    .expect("original column remains");

  backend
    .execute_batch(&schema::emit::alter::up(&plan))
    .expect("re-apply up");
  backend
    .execute("insert into \"widget\" (\"id\", \"name\") values (3, 'c')")
    .expect("recreated column accepts inserts");
}

#[test]
fn conflicting_renames_are_rejected() {
  let current = schema(
    "version = 1\n[[table]]\nname = \"users\"\n[[table.column]]\nname = \"id\"\ntype = \"bigint\"\n[[table]]\nname = \"people\"\n[[table.column]]\nname = \"id\"\ntype = \"bigint\"\n",
  );
  let desired = schema(
    "version = 1\n[[table]]\nname = \"people\"\nwas = \"users\"\n[[table.column]]\nname = \"id\"\ntype = \"bigint\"\n",
  );
  let error = Plan::try_between(&current, &desired).expect_err("rename conflict");
  assert!(error.to_string().contains("rename conflict"), "{error}");
}
