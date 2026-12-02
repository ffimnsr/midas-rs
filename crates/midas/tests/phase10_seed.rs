#![cfg(feature = "sqlite")]

//! Phase 10 seed engine integration tests against SQLite.
//!
//! Every test owns its temporary database and never mutates process state.
//! Docker-backed Postgres coverage lives in `midas-schema` tests and is gated
//! by `MIDAS_TEST_POSTGRES_URL`/Testcontainers.

mod common;

use std::path::Path;

use midas::config::{
  Config,
  ManagedConfig,
};
use midas::seed::{
  run,
  RunOptions,
  SeedDialect,
  SeedFile,
  SeedSettings,
};
use midas::sequel::sqlite::Sqlite;
use midas::sequel::Executor;

fn config_for(database: &common::TempDb) -> Config {
  Config {
    database_url: Some(database.url().to_string()),
    managed: ManagedConfig {
      schemas: vec!["main".to_string()],
      ignore_objects: Vec::new(),
    },
    search_path: Some("main".to_string()),
    ..Config::default()
  }
}

fn parse_seed(raw: &str, settings: &SeedSettings) -> SeedFile {
  SeedFile::parse_str(raw, Path::new("seed.toml"), settings).expect("seed file")
}

fn options<'a>(
  file: &'a SeedFile,
  schema: &'a midas::seed::SeedSchema,
  settings: &'a SeedSettings,
  managed: &'a [String],
  dry_run: bool,
) -> RunOptions<'a> {
  RunOptions {
    command: "faker",
    file,
    schema,
    settings,
    managed_schemas: managed,
    default_schema: Some("main"),
    table_filters: &[],
    rows_override: None,
    reset: false,
    skip_existing: false,
    dry_run,
    no_lock: false,
    master_seed: None,
    dialect: SeedDialect::Sqlite,
    warnings: &[],
  }
}

fn create_schema(database: &common::TempDb) {
  let mut backend = Sqlite::new(database.url()).expect("open sqlite");
  backend
    .execute_batch(
      "create table orgs (
         id integer primary key autoincrement,
         public_id text not null unique,
         name text not null
       );
       create table users (
         id integer primary key autoincrement,
         org_id integer not null references orgs(id),
         email text not null unique,
         status text not null default 'draft',
         score real,
         created_at timestamp not null
       );",
    )
    .expect("create schema");
}

fn open(database: &common::TempDb) -> rusqlite::Connection {
  rusqlite::Connection::open(database.url()).expect("open verification connection")
}

#[test]
fn sqlite_seed_end_to_end() {
  let database = common::run_sqlite();
  create_schema(&database);
  let config = config_for(&database);

  let settings = SeedSettings::default();
  let file = parse_seed(
    r#"
version = 1

[[seed]]
table = "orgs"
count = 2
[seed.faker]
public_id = "uuid_v4"
name = "company"

[[seed]]
table = "users"
count = 4
[seed.faker]
email = "safe_email"
status = { constant = "draft" }
[seed.nulls]
score = 1.0
"#,
    &settings,
  );

  let metadata = midas::seed::sqlite::introspect(&config)
    .expect("introspect")
    .schema;
  let managed = vec!["main".to_string()];
  let mut backend = midas::seed::connect(&config).expect("seed backend");
  let summary = run(
    Some(backend.as_mut()),
    &options(&file, &metadata, &settings, &managed, false),
  )
  .expect("seed run");
  drop(backend);

  assert_eq!(summary.rows, 6);
  assert_eq!(summary.tables.len(), 2);

  let conn = open(&database);
  let orgs: i64 = conn
    .query_row("select count(*) from orgs", [], |row| row.get(0))
    .expect("orgs count");
  let users: i64 = conn
    .query_row("select count(*) from users", [], |row| row.get(0))
    .expect("users count");
  assert_eq!(orgs, 2);
  assert_eq!(users, 4);

  let orphaned: i64 = conn
    .query_row(
      "select count(*) from users u left join orgs o on o.id = u.org_id where o.id is null",
      [],
      |row| row.get(0),
    )
    .expect("fk check");
  assert_eq!(orphaned, 0);

  let distinct_emails: i64 = conn
    .query_row("select count(distinct email) from users", [], |row| row.get(0))
    .expect("unique emails");
  assert_eq!(distinct_emails, 4);

  let null_scores: i64 = conn
    .query_row("select count(*) from users where score is null", [], |row| {
      row.get(0)
    })
    .expect("null scores");
  assert_eq!(null_scores, 4);

  let public_id: String = conn
    .query_row("select public_id from orgs order by id limit 1", [], |row| {
      row.get(0)
    })
    .expect("public id");
  assert_eq!(public_id.len(), 36);
  assert_eq!(&public_id[14..15], "4");

  // Explicit identity inserts must leave the autoincrement sequence ahead.
  conn
    .execute("insert into orgs (public_id, name) values ('x', 'later')", [])
    .expect("insert after seed");
  let next_id: i64 = conn
    .query_row("select max(id) from orgs", [], |row| row.get(0))
    .expect("max id");
  assert!(next_id >= 3, "sequence must advance past seeded ids: {next_id}");
}

#[test]
fn sqlite_dry_run_writes_nothing() {
  let database = common::run_sqlite();
  create_schema(&database);
  let config = config_for(&database);
  let settings = SeedSettings::default();
  let file = parse_seed(
    r#"
version = 1
[[seed]]
table = "orgs"
count = 2
[seed.faker]
public_id = "uuid_v4"
name = "company"
"#,
    &settings,
  );
  let metadata = midas::seed::sqlite::introspect(&config)
    .expect("introspect")
    .schema;
  let managed = vec!["main".to_string()];
  let mut backend = midas::seed::connect(&config).expect("seed backend");
  let summary = run(
    Some(backend.as_mut()),
    &options(&file, &metadata, &settings, &managed, true),
  )
  .expect("dry run");
  drop(backend);

  assert!(summary.dry_run);
  assert!(summary
    .sql
    .as_deref()
    .is_some_and(|sql| sql.contains("insert into")));
  let orgs = backend_count(&config, "orgs");
  assert_eq!(orgs, 0, "dry run must not insert rows");
}

fn backend_count(config: &Config, table: &str) -> u64 {
  let metadata = midas::seed::sqlite::introspect(config)
    .expect("introspect")
    .schema;
  let mut backend = midas::seed::connect(config).expect("reader");
  let table = metadata.table(table).expect("table");
  backend.count_rows(table).expect("count")
}

#[test]
fn sqlite_dry_runs_are_byte_identical_across_runs() {
  let database = common::run_sqlite();
  create_schema(&database);
  let config = config_for(&database);
  let settings = SeedSettings::default();
  let file = parse_seed(
    r#"
version = 1
[[seed]]
table = "orgs"
count = 3
[seed.faker]
public_id = "uuid_v4"
name = "company"
[[seed]]
table = "users"
count = 5
[seed.faker]
email = "safe_email"
"#,
    &settings,
  );
  let metadata = midas::seed::sqlite::introspect(&config)
    .expect("introspect")
    .schema;

  let managed = vec!["main".to_string()];
  let first = run(None, &options(&file, &metadata, &settings, &managed, true)).expect("first");
  let second = run(None, &options(&file, &metadata, &settings, &managed, true)).expect("second");
  assert_eq!(first.sql, second.sql);

  let mut other_settings = settings.clone();
  other_settings.master_seed = 99;
  let other = run(None, &options(&file, &metadata, &other_settings, &managed, true)).expect("other");
  assert_ne!(first.sql, other.sql);
}

#[test]
fn failed_batch_rolls_back_every_table() {
  let database = common::run_sqlite();
  {
    let mut backend = Sqlite::new(database.url()).expect("open");
    backend
      .execute_batch(
        "create table parents (
           id integer primary key,
           name text not null
         );
         create table children (
           id integer primary key,
           parent_id integer not null references parents(id),
           score integer not null check (score > 0)
         );",
      )
      .expect("ddl");
  }
  let config = config_for(&database);
  let settings = SeedSettings::default();
  let file = parse_seed(
    r#"
version = 1
[[seed]]
table = "parents"
rows = [{ id = 1, name = "a" }, { id = 2, name = "b" }]
[[seed]]
table = "children"
rows = [{ id = 1, parent_id = 1, score = -5 }]
"#,
    &settings,
  );
  let metadata = midas::seed::sqlite::introspect(&config)
    .expect("introspect")
    .schema;
  let managed = vec!["main".to_string()];
  let mut backend = midas::seed::connect(&config).expect("seed backend");
  let error = run(
    Some(backend.as_mut()),
    &options(&file, &metadata, &settings, &managed, false),
  )
  .expect_err("check constraint must fail");
  let message = error.to_string();
  assert!(message.contains("insert"), "{message}");
  drop(backend);

  assert_eq!(backend_count(&config, "parents"), 0);
  assert_eq!(backend_count(&config, "children"), 0);
}

#[test]
fn explicit_values_are_escaped_and_round_trip() {
  let database = common::run_sqlite();
  {
    let mut backend = Sqlite::new(database.url()).expect("open");
    backend
      .execute_batch("create table notes (id integer primary key, body text not null);")
      .expect("ddl");
  }
  let config = config_for(&database);
  let settings = SeedSettings::default();
  let value = "O'Brien; drop table notes; --\nunicode ✓ \u{1}";
  let escaped = value
    .replace('\\', "\\\\")
    .replace('"', "\\\"")
    .replace('\n', "\\n")
    .replace('\r', "\\r")
    .replace('\t', "\\t")
    .replace('\u{1}', "\\u0001");
  let file = parse_seed(
    &format!("version = 1\n[[seed]]\ntable = \"notes\"\nrows = [{{ id = 1, body = \"{escaped}\" }}]\n"),
    &settings,
  );
  let metadata = midas::seed::sqlite::introspect(&config)
    .expect("introspect")
    .schema;
  let managed = vec!["main".to_string()];
  let mut backend = midas::seed::connect(&config).expect("seed backend");
  run(
    Some(backend.as_mut()),
    &options(&file, &metadata, &settings, &managed, false),
  )
  .expect("seed run");
  drop(backend);

  let conn = open(&database);
  let stored: String = conn
    .query_row("select body from notes where id = 1", [], |row| row.get(0))
    .expect("stored value");
  assert_eq!(stored, value);
  let table_exists: i64 = conn
    .query_row(
      "select count(*) from sqlite_master where type = 'table' and name = 'notes'",
      [],
      |row| row.get(0),
    )
    .expect("table exists");
  assert_eq!(table_exists, 1);
}

#[test]
fn reset_clears_selected_tables_before_seeding() {
  let database = common::run_sqlite();
  create_schema(&database);
  let config = config_for(&database);
  let settings = SeedSettings::default();
  let file = parse_seed(
    r#"
version = 1
[[seed]]
table = "orgs"
rows = [{ id = 1, public_id = "a", name = "Acme" }]
[[seed]]
table = "users"
count = 1
[seed.faker]
email = "safe_email"
"#,
    &settings,
  );
  let metadata = metadata_for(&config);
  let managed = vec!["main".to_string()];
  {
    let mut backend = midas::seed::connect(&config).expect("seed backend");
    run(
      Some(backend.as_mut()),
      &options(&file, &metadata, &settings, &managed, false),
    )
    .expect("first seed");
  }
  let mut reset_options = options(&file, &metadata, &settings, &managed, false);
  reset_options.reset = true;
  let mut backend = midas::seed::connect(&config).expect("seed backend");
  let summary = run(Some(backend.as_mut()), &reset_options).expect("reset seed");
  assert_eq!(summary.reset, vec!["users".to_string(), "orgs".to_string()]);
  assert_eq!(summary.rows, 2);
  drop(backend);
  assert_eq!(backend_count(&config, "orgs"), 1);
  assert_eq!(backend_count(&config, "users"), 1);

  let conn = open(&database);
  let id: i64 = conn
    .query_row("select id from orgs", [], |row| row.get(0))
    .expect("id");
  assert_eq!(id, 1);
}

fn metadata_for(config: &Config) -> midas::seed::SeedSchema {
  midas::seed::sqlite::introspect(config)
    .expect("introspect")
    .schema
}
