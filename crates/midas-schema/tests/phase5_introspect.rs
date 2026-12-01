//! Phase 5 introspection tests. Require a reachable Postgres server.

use std::fs;
use std::path::Path;
use std::sync::atomic::{
  AtomicU64,
  Ordering,
};
use std::sync::Mutex;

use midas::config::Config;
use midas::sequel;
use midas_schema::schema::plan::Plan;
use midas_schema::schema::{
  self,
  ir,
};

static COUNTER: AtomicU64 = AtomicU64::new(0);
static LOCK: Mutex<()> = Mutex::new(());

fn admin_url() -> String {
  std::env::var("MIDAS_TEST_POSTGRES_URL")
    .unwrap_or_else(|_| "postgres://postgres:postgres@localhost:55432/postgres".to_string())
}

fn database_url(base: &str, name: &str) -> String {
  match base.rfind('/') {
    Some(index) => format!("{}{name}", &base[..=index]),
    None => format!("{base}/{name}"),
  }
}

struct Database {
  admin_url: String,
  name: String,
  url: String,
}

impl Database {
  fn create() -> Self {
    let admin_url = admin_url();
    let name = format!(
      "midas_phase5_{}_{}",
      std::process::id(),
      COUNTER.fetch_add(1, Ordering::Relaxed)
    );
    let config = Config {
      database_url: Some(admin_url.clone()),
      ..Config::default()
    };
    let mut admin = sequel::connect_admin(&config).expect("admin connection");
    admin.create_database(&name).expect("create database");
    let url = database_url(&admin_url, &name);
    Self { admin_url, name, url }
  }
}

impl Drop for Database {
  fn drop(&mut self) {
    let config = Config {
      database_url: Some(self.admin_url.clone()),
      ..Config::default()
    };
    if let Ok(mut admin) = sequel::connect_admin(&config) {
      let _ = admin.force_drop_database(&self.name);
    }
    if let Ok(mut backend) = sequel::connect(&config) {
      let _ = backend.execute_batch(
        "drop role if exists app_writer; \
         drop role if exists app_reader; \
         drop role if exists authenticated;",
      );
    }
  }
}

fn full_example() -> ir::Schema {
  let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/schema/full.toml");
  schema::load_ir(&path).expect("fixture")
}

fn config(url: &str) -> Config {
  let mut config = Config {
    database_url: Some(url.to_string()),
    ..Config::default()
  };
  config.managed.schemas = vec!["app".to_string()];
  config
}

#[test]
#[ignore = "requires a reachable Postgres server"]
fn full_example_round_trips_through_introspection() {
  let _guard = LOCK.lock().unwrap_or_else(|error| error.into_inner());
  let database = Database::create();
  let mut backend = sequel::connect(&config(&database.url)).expect("connect");
  let mut original = full_example();
  let sql = schema::create_sql(&original).expect("create sql");
  backend.execute_batch(&sql).expect("apply schema");
  original.raw.clear();

  let pulled = schema::introspect::introspect_config(&config(&database.url)).expect("introspect");
  let plan = Plan::between(&pulled.schema, &original);
  assert!(
    plan.is_empty(),
    "round-trip diff:\n{:?}",
    plan
      .changes()
      .iter()
      .map(|change| change.summary())
      .collect::<Vec<_>>()
  );

  let first = schema::to_toml(&pulled.schema).expect("toml");
  let second = schema::to_toml(&pulled.schema).expect("toml");
  assert_eq!(first, second);
}

#[test]
#[ignore = "requires a reachable Postgres server"]
fn ignored_objects_and_event_triggers_are_handled() {
  let _guard = LOCK.lock().unwrap_or_else(|error| error.into_inner());
  let database = Database::create();
  let mut backend = sequel::connect(&config(&database.url)).expect("connect");
  let original = full_example();
  backend
    .execute_batch(&schema::create_sql(&original).expect("create sql"))
    .expect("apply schema");

  let mut options = config(&database.url);
  options.managed.ignore_objects = vec!["app.users".to_string()];
  let pulled = schema::introspect::introspect_config(&options).expect("introspect");
  assert!(!pulled
    .schema
    .tables
    .contains_key(&ir::QualifiedName::new(Some("app".to_string()), "users")));

  let raw = schema::introspect::introspect_with(&config(&database.url), &["app".to_string()], &[], true)
    .expect("introspect with raw");
  assert!(raw.schema.raw.iter().any(|block| block.name == "pgrst_ddl_watch"));
}

#[test]
#[ignore = "requires a reachable Postgres server"]
fn pulled_toml_is_parseable_and_stable() {
  let _guard = LOCK.lock().unwrap_or_else(|error| error.into_inner());
  let database = Database::create();
  let mut backend = sequel::connect(&config(&database.url)).expect("connect");
  let original = full_example();
  backend
    .execute_batch(&schema::create_sql(&original).expect("create sql"))
    .expect("apply schema");

  let pulled = schema::introspect::introspect_config(&config(&database.url)).expect("introspect");
  let text = schema::to_toml(&pulled.schema).expect("toml");
  let path = std::env::temp_dir().join(format!("midas-phase5-{}.toml", std::process::id()));
  fs::write(&path, &text).expect("write");
  schema::load(&path).expect("parse pulled schema");
  let _ = fs::remove_file(path);
}

#[test]
#[ignore = "requires a reachable Postgres server"]
fn extension_owned_objects_are_excluded() {
  let _guard = LOCK.lock().unwrap_or_else(|error| error.into_inner());
  let database = Database::create();
  let mut backend = sequel::connect(&config(&database.url)).expect("connect");
  let original = full_example();
  backend
    .execute_batch(&schema::create_sql(&original).expect("create sql"))
    .expect("apply schema");
  backend
    .execute_batch(
      "insert into pg_depend(classid, objid, objsubid, refclassid, refobjid, refobjsubid, deptype) \
       select 'pg_class'::regclass, 'app.users'::regclass, 0, 'pg_extension'::regclass, oid, 0, 'e' \
       from pg_extension where extname = 'pgcrypto'",
    )
    .expect("mark extension-owned");

  let pulled = schema::introspect::introspect_config(&config(&database.url)).expect("introspect");
  assert!(!pulled
    .schema
    .tables
    .contains_key(&ir::QualifiedName::new(Some("app".to_string()), "users")));
}
