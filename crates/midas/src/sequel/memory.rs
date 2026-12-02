//! In-memory backend used by unit tests.

use std::collections::{
  BTreeMap,
  BTreeSet,
};
use std::time::Duration;

use super::admin::DatabaseAdmin;
use super::dialect::{
  emit_literal_with,
  quote_ident_with,
  quote_literal_with,
  Dialect,
  Feature,
  SqlLiteral,
};
use super::executor::Executor;
use super::introspect::{
  Introspector,
  SchemaSnapshot,
};
use super::store::{
  Locker,
  MigrationStore,
};
use crate::migration::MigrationRecord;
use crate::seed::reader::SeedReader;
use crate::seed::schema::SeedTable;
use crate::seed::SeedValue;
use crate::Result;

/// In-memory migration metadata store.
#[derive(Debug, Default)]
pub struct MemoryStore {
  applied: BTreeMap<i64, MigrationRecord>,
}

impl MemoryStore {
  /// Snapshot of stored rows ordered by version.
  pub fn snapshot(&self) -> Vec<MigrationRecord> {
    self.applied.values().cloned().collect()
  }

  /// Report whether a version is recorded.
  pub fn contains(&self, version: i64) -> bool {
    self.applied.contains_key(&version)
  }
}

impl MigrationStore for MemoryStore {
  fn ensure_table(&mut self) -> Result<()> {
    Ok(())
  }

  fn list_migrations(&mut self) -> Result<Vec<MigrationRecord>> {
    Ok(self.snapshot())
  }

  fn get_last(&mut self) -> Result<Option<MigrationRecord>> {
    Ok(self.applied.values().next_back().cloned())
  }

  fn insert(&mut self, record: &MigrationRecord) -> Result<()> {
    self.applied.insert(record.version, record.clone());
    Ok(())
  }

  fn upsert(&mut self, record: &MigrationRecord) -> Result<()> {
    self.applied.insert(record.version, record.clone());
    Ok(())
  }

  fn delete(&mut self, version: i64) -> Result<()> {
    self.applied.remove(&version);
    Ok(())
  }

  fn set_success(&mut self, version: i64, success: bool) -> Result<()> {
    if let Some(record) = self.applied.get_mut(&version) {
      record.success = success;
    }
    Ok(())
  }

  fn repair(&mut self, record: &MigrationRecord) -> Result<()> {
    if let Some(existing) = self.applied.get_mut(&record.version) {
      existing.description = record.description.clone();
      existing.checksum = record.checksum.clone();
      existing.down_checksum = record.down_checksum.clone();
    }
    Ok(())
  }

  fn drop_table(&mut self) -> Result<()> {
    self.applied.clear();
    Ok(())
  }
}

/// In-memory statement executor.
#[derive(Debug, Default)]
pub struct MemoryExecutor {
  statements: Vec<String>,
  batches: Vec<String>,
  in_transaction: bool,
  commits: usize,
  rollbacks: usize,
}

impl MemoryExecutor {
  /// Statements executed individually.
  pub fn statements(&self) -> &[String] {
    &self.statements
  }

  /// Batches executed in one call.
  pub fn batches(&self) -> &[String] {
    &self.batches
  }

  /// Whether a transaction is currently open.
  pub fn in_transaction(&self) -> bool {
    self.in_transaction
  }

  /// Number of successful commits.
  pub fn commits(&self) -> usize {
    self.commits
  }

  /// Number of rollbacks.
  pub fn rollbacks(&self) -> usize {
    self.rollbacks
  }
}

impl Executor for MemoryExecutor {
  fn execute(&mut self, sql: &str) -> Result<()> {
    self.statements.push(sql.to_string());
    Ok(())
  }

  fn execute_batch(&mut self, sql: &str) -> Result<()> {
    self.batches.push(sql.to_string());
    Ok(())
  }

  fn begin(&mut self) -> Result<()> {
    self.in_transaction = true;
    Ok(())
  }

  fn commit(&mut self) -> Result<()> {
    if self.in_transaction {
      self.in_transaction = false;
      self.commits += 1;
    }
    Ok(())
  }

  fn rollback(&mut self) -> Result<()> {
    if self.in_transaction {
      self.in_transaction = false;
      self.rollbacks += 1;
    }
    Ok(())
  }
}

/// Composite in-memory backend implementing every capability trait.
#[derive(Debug)]
pub struct MemoryBackend {
  store: MemoryStore,
  executor: MemoryExecutor,
  databases: BTreeSet<String>,
  locked: bool,
  lock_timeout: Duration,
  seed_rows: BTreeMap<String, Vec<BTreeMap<String, SeedValue>>>,
}

impl Default for MemoryBackend {
  fn default() -> Self {
    Self {
      store: MemoryStore::default(),
      executor: MemoryExecutor::default(),
      databases: BTreeSet::new(),
      locked: false,
      lock_timeout: Duration::from_secs(1),
      seed_rows: BTreeMap::new(),
    }
  }
}

impl MemoryBackend {
  /// Create an empty backend.
  pub fn new() -> Self {
    Self::default()
  }

  /// Access the metadata store.
  pub fn store(&self) -> &MemoryStore {
    &self.store
  }

  /// Access the statement executor.
  pub fn executor(&self) -> &MemoryExecutor {
    &self.executor
  }

  /// Report whether the migrator lock is held.
  pub fn is_locked(&self) -> bool {
    self.locked
  }

  /// Databases known to this backend.
  pub fn databases(&self) -> &BTreeSet<String> {
    &self.databases
  }

  /// Insert rows used by the seed reader contract tests.
  pub fn insert_seed_rows(&mut self, table: &str, rows: Vec<BTreeMap<String, SeedValue>>) {
    self.seed_rows.insert(table.to_string(), rows);
  }

  /// Seed rows stored for a table.
  pub fn seed_rows(&self, table: &str) -> Option<&Vec<BTreeMap<String, SeedValue>>> {
    self.seed_rows.get(table)
  }
}

impl Executor for MemoryBackend {
  fn execute(&mut self, sql: &str) -> Result<()> {
    self.executor.execute(sql)
  }

  fn execute_batch(&mut self, sql: &str) -> Result<()> {
    self.executor.execute_batch(sql)
  }

  fn begin(&mut self) -> Result<()> {
    self.executor.begin()
  }

  fn commit(&mut self) -> Result<()> {
    self.executor.commit()
  }

  fn rollback(&mut self) -> Result<()> {
    self.executor.rollback()
  }
}

impl MigrationStore for MemoryBackend {
  fn ensure_table(&mut self) -> Result<()> {
    self.store.ensure_table()
  }

  fn list_migrations(&mut self) -> Result<Vec<MigrationRecord>> {
    self.store.list_migrations()
  }

  fn get_last(&mut self) -> Result<Option<MigrationRecord>> {
    self.store.get_last()
  }

  fn insert(&mut self, record: &MigrationRecord) -> Result<()> {
    self.store.insert(record)
  }

  fn upsert(&mut self, record: &MigrationRecord) -> Result<()> {
    self.store.upsert(record)
  }

  fn delete(&mut self, version: i64) -> Result<()> {
    self.store.delete(version)
  }

  fn set_success(&mut self, version: i64, success: bool) -> Result<()> {
    self.store.set_success(version, success)
  }

  fn repair(&mut self, record: &MigrationRecord) -> Result<()> {
    self.store.repair(record)
  }

  fn drop_table(&mut self) -> Result<()> {
    self.store.drop_table()
  }
}

impl Locker for MemoryBackend {
  fn lock(&mut self) -> Result<()> {
    self.locked = true;
    Ok(())
  }

  fn unlock(&mut self) -> Result<()> {
    self.locked = false;
    Ok(())
  }

  fn lock_timeout(&self) -> Duration {
    self.lock_timeout
  }
}

impl Dialect for MemoryBackend {
  fn quote_ident(&self, ident: &str) -> String {
    quote_ident_with(ident, '"')
  }

  fn quote_literal(&self, value: &str) -> String {
    quote_literal_with(value, '\'')
  }

  fn emit_literal(&self, value: &SqlLiteral<'_>) -> String {
    emit_literal_with(value, '\'')
  }

  fn supports(&self, feature: Feature) -> bool {
    matches!(
      feature,
      Feature::Schemas | Feature::TransactionalDdl | Feature::MultiStatementBatch
    )
  }
}

impl Introspector for MemoryBackend {
  fn introspect_schema(&mut self, schema: &str) -> Result<SchemaSnapshot> {
    Ok(SchemaSnapshot {
      schema: schema.to_string(),
      objects: Vec::new(),
    })
  }

  fn list_schemas(&mut self) -> Result<Vec<String>> {
    Ok(self.databases.iter().cloned().collect())
  }
}

impl DatabaseAdmin for MemoryBackend {
  fn create_database(&mut self, name: &str) -> Result<()> {
    self.databases.insert(name.to_string());
    Ok(())
  }

  fn drop_database(&mut self, name: &str) -> Result<()> {
    self.databases.remove(name);
    Ok(())
  }

  fn database_exists(&mut self, name: &str) -> Result<bool> {
    Ok(self.databases.contains(name))
  }

  fn force_drop_database(&mut self, name: &str) -> Result<()> {
    self.drop_database(name)
  }
}

impl SeedReader for MemoryBackend {
  fn count_rows(&mut self, table: &SeedTable) -> Result<u64> {
    Ok(
      self
        .seed_rows
        .get(&table.qualified())
        .map_or(0, |rows| rows.len() as u64),
    )
  }

  fn select_keys(
    &mut self,
    table: &SeedTable,
    columns: &[String],
    limit: usize,
  ) -> Result<Vec<Vec<SeedValue>>> {
    Ok(seed_key_rows(self, table, columns, limit))
  }

  fn select_unique_values(
    &mut self,
    table: &SeedTable,
    columns: &[String],
    limit: usize,
  ) -> Result<Vec<Vec<SeedValue>>> {
    let mut rows = seed_key_rows(self, table, columns, limit);
    let mut seen = BTreeSet::new();
    rows.retain(|row| seen.insert(row.iter().map(SeedValue::canonical).collect::<Vec<_>>()));
    Ok(rows)
  }
}

fn seed_key_rows(
  backend: &MemoryBackend,
  table: &SeedTable,
  columns: &[String],
  limit: usize,
) -> Vec<Vec<SeedValue>> {
  let Some(rows) = backend.seed_rows.get(&table.qualified()) else {
    return Vec::new();
  };
  let mut values: Vec<Vec<SeedValue>> = rows
    .iter()
    .map(|row| {
      columns
        .iter()
        .map(|column| row.get(column).cloned().unwrap_or(SeedValue::Null))
        .collect()
    })
    .collect();
  values.sort_by(|left, right| {
    let left: Vec<String> = left.iter().map(SeedValue::canonical).collect();
    let right: Vec<String> = right.iter().map(SeedValue::canonical).collect();
    left.cmp(&right)
  });
  values.truncate(limit);
  values
}

#[cfg(test)]
mod tests {
  use super::*;

  fn record(version: i64) -> MigrationRecord {
    MigrationRecord::applied(version, "init", vec![7; 48], None, 42)
  }

  #[test]
  fn store_tracks_applied_migrations() {
    let mut store = MemoryStore::default();
    store.insert(&record(1)).expect("insert");
    assert!(store.contains(1));
    assert_eq!(store.get_last().expect("last").map(|row| row.version), Some(1));

    store.set_success(1, false).expect("mark failed");
    assert!(!store.snapshot()[0].success);

    store.repair(&record(1)).expect("repair");
    assert_eq!(store.snapshot()[0].checksum, vec![7; 48]);

    store.delete(1).expect("delete");
    assert!(!store.contains(1));
  }

  #[test]
  fn executor_tracks_transactions() {
    let mut executor = MemoryExecutor::default();
    executor.begin().expect("begin");
    assert!(executor.in_transaction());
    executor.commit().expect("commit");
    assert!(!executor.in_transaction());
    assert_eq!(executor.commits(), 1);

    executor.begin().expect("begin");
    executor.rollback().expect("rollback");
    assert_eq!(executor.rollbacks(), 1);
  }

  #[test]
  fn backend_supports_lifecycle() {
    let mut backend = MemoryBackend::new();
    backend.lock().expect("lock");
    assert!(backend.is_locked());
    backend.unlock().expect("unlock");
    assert!(!backend.is_locked());

    backend.create_database("app").expect("create");
    assert!(backend.database_exists("app").expect("exists"));
    backend.force_drop_database("app").expect("drop");
    assert!(!backend.database_exists("app").expect("exists"));
  }

  fn seed_table() -> SeedTable {
    let mut table = SeedTable::new(crate::seed::SeedTableName::new(
      Some("public".to_string()),
      "users",
    ));
    table.columns.insert(
      "id".to_string(),
      crate::seed::SeedColumn::required("id", crate::seed::SeedType::Int),
    );
    table.columns.insert(
      "email".to_string(),
      crate::seed::SeedColumn::required("email", crate::seed::SeedType::Text { max_len: None }),
    );
    table
  }

  #[test]
  fn seed_reader_orders_dedupes_and_limits() {
    let mut backend = MemoryBackend::new();
    let table = seed_table();
    assert_eq!(backend.count_rows(&table).expect("count"), 0);
    assert!(backend
      .select_keys(&table, &["id".to_string()], 10)
      .expect("keys")
      .is_empty());

    let mut rows = Vec::new();
    for (id, email) in [(3i64, "c"), (1, "a"), (2, "b"), (1, "a")] {
      let mut row = BTreeMap::new();
      row.insert("id".to_string(), SeedValue::Int(id));
      row.insert("email".to_string(), SeedValue::Text(email.to_string()));
      rows.push(row);
    }
    backend.insert_seed_rows("public.users", rows);
    assert_eq!(backend.count_rows(&table).expect("count"), 4);

    let keys = backend
      .select_keys(&table, &["id".to_string()], 10)
      .expect("keys");
    assert_eq!(
      keys,
      vec![
        vec![SeedValue::Int(1)],
        vec![SeedValue::Int(1)],
        vec![SeedValue::Int(2)],
        vec![SeedValue::Int(3)],
      ]
    );
    let distinct = backend
      .select_unique_values(&table, &["id".to_string()], 10)
      .expect("unique");
    assert_eq!(distinct.len(), 3);

    let bounded = backend
      .select_keys(&table, &["id".to_string()], 2)
      .expect("bounded");
    assert_eq!(bounded.len(), 2);

    let email = backend
      .select_keys(&table, &["email".to_string()], 10)
      .expect("email");
    assert_eq!(email[0], vec![SeedValue::Text("a".to_string())]);
  }
}
