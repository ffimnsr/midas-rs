#[allow(dead_code)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, sqlx::Type)]
#[sqlx(type_name = "status")]
pub enum Status {
    #[sqlx(rename = "active")]
    Active,
    #[sqlx(rename = "in-progress")]
    InProgress,
    #[sqlx(rename = "done")]
    Done,
}
#[allow(dead_code)]
#[derive(Debug, Clone, PartialEq, sqlx::Type)]
#[sqlx(transparent)]
pub struct Email(pub String);
#[allow(dead_code)]
#[derive(Debug, Clone, sqlx::FromRow)]
pub struct Accounts {
    pub id: i64,
    pub status: Status,
    pub email: Option<Email>,
    pub tags: Vec<String>,
    pub metadata: Option<serde_json::Value>,
    pub external_id: Option<uuid::Uuid>,
    pub balance: rust_decimal::Decimal,
    pub created_at: chrono::DateTime<chrono::Utc>,
    pub birthday: Option<chrono::NaiveDate>,
}
#[allow(dead_code)]
#[derive(Debug, Clone, sqlx::FromRow)]
pub struct Notes {
    pub id: i32,
    pub body: Option<String>,
}
