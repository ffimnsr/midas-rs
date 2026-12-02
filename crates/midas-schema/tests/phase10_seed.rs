//! Phase 10 seed metadata and Postgres integration tests.
//!
//! The fixture tests run everywhere. The Postgres tests are ignored by default
//! and require `MIDAS_TEST_POSTGRES_URL` or a local server on port 55432.

use std::path::Path;
use std::sync::atomic::{
  AtomicU64,
  Ordering,
};

use midas::config::{
  Config,
  ManagedConfig,
};
use midas::seed::{
  run,
  RunOptions,
  SeedDialect,
  SeedFile,
  SeedSchema,
  SeedSettings,
  SeedType,
};
use midas::sequel;
use midas_schema::schema;

static COUNTER: AtomicU64 = AtomicU64::new(0);

fn fixture() -> &'static Path {
  Path::new(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/tests/fixtures/seed/v1/phase10.toml"
  ))
}

fn fixture_schema() -> SeedSchema {
  let loaded = schema::load(fixture()).expect("fixture loads");
  midas_schema::seed::from_ir(&loaded.ir, &["public".to_string()], Some("public"), None)
    .expect("seed metadata")
    .schema
}

#[test]
fn fixture_maps_supported_and_unsupported_types() {
  let seed_schema = fixture_schema();
  let orgs = seed_schema.table("public.orgs").expect("orgs");
  assert_eq!(orgs.primary_key, vec!["id".to_string()]);
  assert!(orgs.column("id").expect("id").identity);
  let public_id = orgs.column("public_id").expect("public_id");
  assert_eq!(public_id.ty, SeedType::Uuid);
  assert!(public_id.has_default);
  assert_eq!(
    orgs.column("labels").expect("labels").ty,
    SeedType::Array(Box::new(SeedType::Text { max_len: None }))
  );
  assert_eq!(
    orgs.column("metadata").expect("metadata").ty,
    SeedType::Json { binary: true }
  );

  let users = seed_schema.table("public.users").expect("users");
  assert_eq!(
    users.column("email").expect("email").ty,
    SeedType::Text { max_len: None }
  );
  assert_eq!(
    users.column("status").expect("status").ty,
    SeedType::Enum {
      name: "public.job_status".to_string(),
      values: vec!["draft".to_string(), "published".to_string()],
    }
  );
  assert_eq!(
    users.column("score").expect("score").ty,
    SeedType::Decimal {
      precision: Some(10),
      scale: Some(2),
    }
  );
  assert_eq!(
    users.column("created_at").expect("created_at").ty,
    SeedType::Timestamp { with_time_zone: true }
  );
  assert!(
    !users.column("pair").expect("pair").ty.is_supported(),
    "composite columns must be unsupported"
  );
  assert!(
    !users.column("spans").expect("spans").ty.is_supported(),
    "range arrays must be unsupported"
  );

  assert_eq!(users.foreign_keys.len(), 1);
  assert_eq!(users.foreign_keys[0].target.qualified(), "public.orgs");
  assert_eq!(users.foreign_keys[0].target_columns, vec!["id".to_string()]);
  assert_eq!(users.foreign_keys[0].on_delete.as_deref(), Some("cascade"));
  assert!(users
    .uniques
    .iter()
    .any(|unique| unique.columns == vec!["email".to_string()]));
}

#[test]
fn unsupported_required_columns_fail_with_context() {
  let seed_schema = fixture_schema();
  let settings = SeedSettings::default();
  let file = SeedFile::parse_str(
    r#"
version = 1
[[seed]]
table = "public.users"
count = 1
[seed.faker]
pair = { constant = "x" }
"#,
    Path::new("seed.toml"),
    &settings,
  )
  .expect("seed file");
  let managed = vec!["public".to_string()];
  let error = run(
    None,
    &RunOptions {
      command: "faker",
      file: &file,
      schema: &seed_schema,
      settings: &settings,
      managed_schemas: &managed,
      default_schema: Some("public"),
      table_filters: &[],
      rows_override: None,
      reset: false,
      skip_existing: false,
      dry_run: true,
      no_lock: false,
      master_seed: None,
      dialect: SeedDialect::Postgres,
      warnings: &[],
    },
  )
  .expect_err("composite columns are unsupported");
  let message = error.to_string();
  assert!(message.contains("public.users"), "{message}");
  assert!(message.contains("pair"), "{message}");
}

struct Database {
  admin_url: String,
  name: String,
  url: String,
}

impl Database {
  fn create() -> Self {
    let admin_url = std::env::var("MIDAS_TEST_POSTGRES_URL")
      .unwrap_or_else(|_| "postgres://postgres:postgres@localhost:55432/postgres".to_string());
    let name = format!(
      "midas_phase10_{}_{}",
      std::process::id(),
      COUNTER.fetch_add(1, Ordering::Relaxed)
    );
    let config = Config {
      database_url: Some(admin_url.clone()),
      ..Config::default()
    };
    let mut admin = sequel::connect_admin(&config).expect("admin connection");
    admin.create_database(&name).expect("create database");
    let url = match admin_url.rfind('/') {
      Some(index) => format!("{}{name}", &admin_url[..=index]),
      None => format!("{admin_url}/{name}"),
    };
    Self { admin_url, name, url }
  }

  fn config(&self) -> Config {
    Config {
      database_url: Some(self.url.clone()),
      managed: ManagedConfig {
        schemas: vec!["public".to_string()],
        ignore_objects: Vec::new(),
      },
      search_path: Some("public".to_string()),
      metadata_schema: Some("public".to_string()),
      ..Config::default()
    }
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
  }
}

fn seed_file() -> SeedFile {
  let settings = SeedSettings::default();
  SeedFile::parse_str(
    r#"
version = 1

[[seed]]
table = "public.orgs"
count = 5
[seed.faker]
public_id = "uuid_v4"
name = "company"

[[seed]]
table = "public.users"
count = 10
[seed.faker]
email = "safe_email"
status = { enum = ["draft", "published"] }
score = { decimal = { precision = 10, scale = 2, min = 0, max = 100 } }
"#,
    Path::new("seed.toml"),
    &settings,
  )
  .expect("seed file")
}

fn seed_options<'a>(
  file: &'a SeedFile,
  schema: &'a SeedSchema,
  settings: &'a SeedSettings,
  managed: &'a [String],
  reset: bool,
  dry_run: bool,
) -> RunOptions<'a> {
  RunOptions {
    command: "faker",
    file,
    schema,
    settings,
    managed_schemas: managed,
    default_schema: Some("public"),
    table_filters: &[],
    rows_override: None,
    reset,
    skip_existing: false,
    dry_run,
    no_lock: true,
    master_seed: None,
    dialect: SeedDialect::Postgres,
    warnings: &[],
  }
}

#[test]
#[ignore = "requires a reachable Postgres server"]
fn postgres_seed_round_trip() {
  let database = Database::create();
  let config = database.config();
  let desired = schema::load_ir(fixture()).expect("fixture");
  let sql = schema::create_sql(&desired).expect("create sql");
  {
    let mut backend = sequel::connect(&config).expect("connect");
    backend.execute_batch(&sql).expect("apply schema");
  }

  let live = midas_schema::schema::introspect::introspect_config(&config).expect("introspect");
  let seed_schema = midas_schema::seed::from_ir(&live.schema, &["public".to_string()], Some("public"), None)
    .expect("seed metadata")
    .schema;
  let settings = SeedSettings::default();
  let managed = vec!["public".to_string()];
  let file = seed_file();

  let mut backend = midas::seed::connect(&config).expect("seed backend");
  let summary = run(
    Some(backend.as_mut()),
    &seed_options(&file, &seed_schema, &settings, &managed, false, false),
  )
  .expect("seed run");
  assert_eq!(summary.rows, 15);

  let mut reader = midas::seed::connect(&config).expect("reader");
  let orgs = seed_schema.table("public.orgs").expect("orgs");
  let users = seed_schema.table("public.users").expect("users");
  assert_eq!(reader.count_rows(orgs).expect("orgs count"), 5);
  assert_eq!(reader.count_rows(users).expect("users count"), 10);
  let org_keys = reader
    .select_unique_values(orgs, &["id".to_string()], 100)
    .expect("org keys");
  assert_eq!(org_keys.len(), 5);
  drop(reader);

  // The same seed and reset produce byte-identical SQL.
  let first = run(
    None,
    &seed_options(&file, &seed_schema, &settings, &managed, true, true),
  )
  .expect("first dry run");
  let second = run(
    None,
    &seed_options(&file, &seed_schema, &settings, &managed, true, true),
  )
  .expect("second dry run");
  assert_eq!(first.sql, second.sql);
  assert!(first
    .sql
    .as_deref()
    .is_some_and(|sql| sql.contains("overriding system value")));
}
