#[allow(dead_code)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, sqlx::Type)]
#[sqlx(type_name = "todo_status")]
pub enum TodoStatus {
  #[sqlx(rename = "pending")]
  Pending,
  #[sqlx(rename = "in_progress")]
  InProgress,
  #[sqlx(rename = "done")]
  Done,
}
#[allow(dead_code)]
#[derive(Debug, Clone, sqlx::FromRow)]
pub struct Projects {
  pub id: i64,
  pub name: String,
  pub created_at: chrono::DateTime<chrono::Utc>,
}
#[allow(dead_code)]
#[derive(Debug, Clone, sqlx::FromRow)]
pub struct Todos {
  pub id: i64,
  pub project_id: i64,
  pub title: String,
  pub status: TodoStatus,
  #[sqlx(default)]
  pub priority: i16,
  pub tags: Vec<String>,
  pub metadata: Option<serde_json::Value>,
  pub created_at: chrono::DateTime<chrono::Utc>,
  pub updated_at: chrono::DateTime<chrono::Utc>,
}
