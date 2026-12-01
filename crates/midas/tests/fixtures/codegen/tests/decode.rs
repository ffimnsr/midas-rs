//! Runtime decoding tests for generated SQLx models.

use midas_codegen_fixture::{
  Accounts,
  Notes,
  Status,
};
use sqlx::sqlite::SqlitePool;
use sqlx::{
  PgPool,
  Row,
};

#[tokio::test]
async fn sqlite_from_row_handles_nullable_columns() {
  let pool = SqlitePool::connect("sqlite::memory:").await.expect("connect");
  sqlx::query("create table notes (id integer primary key, body text)")
    .execute(&pool)
    .await
    .expect("create");
  sqlx::query("insert into notes (id, body) values (1, null), (2, 'hello')")
    .execute(&pool)
    .await
    .expect("insert");

  let rows = sqlx::query_as::<_, Notes>("select id, body from notes order by id")
    .fetch_all(&pool)
    .await
    .expect("decode");
  assert_eq!(rows.len(), 2);
  assert_eq!(rows[0].body, None);
  assert_eq!(rows[1].body.as_deref(), Some("hello"));
}

#[tokio::test]
#[ignore = "requires a PostgreSQL database in DATABASE_URL"]
async fn postgres_from_row_handles_arrays_enums_json_and_uuid() {
  let url = std::env::var("DATABASE_URL").expect("DATABASE_URL");
  let pool = PgPool::connect(&url).await.expect("connect");
  sqlx::query("create schema if not exists codegen_fixture")
    .execute(&pool)
    .await
    .expect("schema");
  sqlx::query("drop table if exists public.accounts")
    .execute(&pool)
    .await
    .expect("drop table");
  sqlx::query("drop type if exists public.status")
    .execute(&pool)
    .await
    .expect("drop type");
  sqlx::query("drop domain if exists public.email")
    .execute(&pool)
    .await
    .expect("drop domain");
  sqlx::query("create type public.status as enum ('active', 'in-progress', 'done')")
    .execute(&pool)
    .await
    .expect("enum");
  sqlx::query("create domain public.email as text")
    .execute(&pool)
    .await
    .expect("domain");
  sqlx::query(
    "create table public.accounts (\
       id bigint primary key,\
       status public.status not null,\
       email public.email,\
       tags text[] not null,\
       metadata jsonb,\
       external_id uuid,\
       balance numeric(12,2) not null,\
       created_at timestamptz not null,\
       birthday date\
     )",
  )
  .execute(&pool)
  .await
  .expect("table");
  sqlx::query(
    "insert into public.accounts \
       (id, status, email, tags, metadata, external_id, balance, created_at, birthday) \
     values (1, 'active', 'a@example.com', array['x','y'], '{\"a\":1}', \
             '00000000-0000-0000-0000-000000000001', 12.50, now(), '2000-01-02')",
  )
  .execute(&pool)
  .await
  .expect("insert");

  let account = sqlx::query_as::<_, Accounts>(
    "select id, status, email, tags, metadata, external_id, balance, created_at, birthday \
     from public.accounts",
  )
  .fetch_one(&pool)
  .await
  .expect("decode");

  assert_eq!(account.status, Status::Active);
  assert_eq!(account.email.as_ref().map(|email| email.0.as_str()), Some("a@example.com"));
  assert_eq!(account.tags, vec!["x".to_string(), "y".to_string()]);
  assert!(account.metadata.is_some());
  assert!(account.external_id.is_some());
  assert_eq!(account.balance.to_string(), "12.50");

  let _ = sqlx::query("drop table public.accounts")
    .execute(&pool)
    .await;
  let _ = sqlx::query("drop type public.status").execute(&pool).await;
  let _ = sqlx::query("drop domain public.email").execute(&pool).await;
}

#[allow(dead_code)]
fn _row_type_check(row: &sqlx::postgres::PgRow) -> i64 {
  row.get::<i64, _>("id")
}
