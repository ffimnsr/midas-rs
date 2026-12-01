//! Midas + SQLx SQLite starter demo.
//!
//! SQLite support in Midas is the migration engine. The TOML schema DSL and
//! Rust code generation target Postgres, so this demo keeps its SQLite DDL in a
//! normal `-- !UP` / `-- !DOWN` migration and uses SQLx directly for queries.
//!
//! Run with:
//!
//! ```sh
//! cargo run
//! ```

use std::env;
use std::error::Error;
use std::str::FromStr;

use midas::commander::Migrator;
use midas::config::Config;
use midas::sequel;
use sqlx::sqlite::{
  SqliteConnectOptions,
  SqlitePoolOptions,
};
use sqlx::SqlitePool;

const DEFAULT_DATABASE_URL: &str = "sqlite://todo.db3";

#[allow(dead_code)]
#[derive(Debug, sqlx::FromRow)]
struct Todo {
  id: i64,
  project_id: i64,
  title: String,
  status: String,
  priority: i64,
  tags: String,
  metadata: Option<String>,
  created_at: String,
  updated_at: String,
}

#[tokio::main]
async fn main() -> Result<(), Box<dyn Error>> {
  dotenvy::dotenv().ok();
  let url = env::var("DATABASE_URL").unwrap_or_else(|_| DEFAULT_DATABASE_URL.to_string());

  // The Midas SQLite backend is synchronous; keep it off the async runtime.
  let migration_url = url.clone();
  tokio::task::spawn_blocking(move || apply_migrations(&migration_url)).await??;

  let options = SqliteConnectOptions::from_str(&url)?
    .create_if_missing(true)
    .foreign_keys(true);
  let pool = SqlitePoolOptions::new()
    .max_connections(1)
    .connect_with(options)
    .await?;

  seed(&pool).await?;
  print_todos(&pool).await?;

  Ok(())
}

/// Run every embedded migration through the Midas migrator.
fn apply_migrations(url: &str) -> midas::Result<()> {
  let config = Config {
    database_url: Some(url.to_string()),
    ..Config::default()
  };
  let backend = sequel::connect(&config)?;
  let migrations = midas::migrate!()
    .into_iter()
    .map(|migration| (migration.version, migration))
    .collect();
  let mut migrator = Migrator::new(backend, migrations);
  migrator.up(None)?;
  Ok(())
}

/// Insert a small, idempotent dataset.
async fn seed(pool: &SqlitePool) -> Result<(), sqlx::Error> {
  let existing: Option<i64> = sqlx::query_scalar("select id from projects where name = ?1")
    .bind("demo")
    .fetch_optional(pool)
    .await?;

  let project_id = match existing {
    Some(id) => id,
    None => {
      sqlx::query_scalar("insert into projects (name) values (?1) returning id")
        .bind("demo")
        .fetch_one(pool)
        .await?
    },
  };

  let count: i64 = sqlx::query_scalar("select count(*) from todos where project_id = ?1")
    .bind(project_id)
    .fetch_one(pool)
    .await?;

  if count > 0 {
    return Ok(());
  }

  insert_todo(
    pool,
    project_id,
    "Keep the schema in a migration",
    "done",
    1,
    r#"["sqlite"]"#,
    Some(r#"{"source":"midas"}"#),
  )
  .await?;

  insert_todo(
    pool,
    project_id,
    "Apply it with the midas migrator",
    "in_progress",
    2,
    r#"["migration"]"#,
    Some(r#"{"source":"midas"}"#),
  )
  .await?;

  insert_todo(
    pool,
    project_id,
    "Query the same file with SQLx",
    "pending",
    3,
    r#"["sqlx"]"#,
    None,
  )
  .await?;

  Ok(())
}

async fn insert_todo(
  pool: &SqlitePool,
  project_id: i64,
  title: &str,
  status: &str,
  priority: i64,
  tags: &str,
  metadata: Option<&str>,
) -> Result<(), sqlx::Error> {
  sqlx::query(
    r#"
      insert into todos (project_id, title, status, priority, tags, metadata)
      values (?1, ?2, ?3, ?4, ?5, ?6)
    "#,
  )
  .bind(project_id)
  .bind(title)
  .bind(status)
  .bind(priority)
  .bind(tags)
  .bind(metadata)
  .execute(pool)
  .await?;

  Ok(())
}

async fn print_todos(pool: &SqlitePool) -> Result<(), sqlx::Error> {
  let todos = sqlx::query_as::<_, Todo>(
    r#"
      select
        id,
        project_id,
        title,
        status,
        priority,
        tags,
        metadata,
        created_at,
        updated_at
      from todos
      order by priority, id
    "#,
  )
  .fetch_all(pool)
  .await?;

  println!("todos: {}", todos.len());
  for todo in todos {
    println!(
      "  [{}] {} (priority {}, tags {})",
      todo.status, todo.title, todo.priority, todo.tags
    );
  }

  Ok(())
}
