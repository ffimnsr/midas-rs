//! Durable schema state snapshots for offline diffs.

use std::path::{
  Path,
  PathBuf,
};

use serde::{
  Deserialize,
  Serialize,
};
use sha2::{
  Digest,
  Sha256,
};

use super::ir;
use crate::{
  Error,
  Result,
};

/// Default state directory.
pub const STATE_DIR: &str = ".midas";
/// Default state filename.
pub const STATE_FILE: &str = "state.json";

/// A schema snapshot written after a successful migration.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct State {
  /// SHA-256 of the serialized schema.
  pub schema_hash: String,
  /// Resolved schema.
  pub schema: ir::Schema,
}

impl State {
  /// Build a snapshot from a schema.
  pub fn new(schema: ir::Schema) -> Result<Self> {
    let schema_hash = schema_hash(&schema)?;
    Ok(Self { schema, schema_hash })
  }

  /// Verify the stored hash matches the schema.
  pub fn verify(&self) -> Result<()> {
    let actual = schema_hash(&self.schema)?;
    if actual != self.schema_hash {
      return Err(Error::Schema(format!(
        "schema state hash mismatch: expected {}, actual {actual}",
        self.schema_hash
      )));
    }
    Ok(())
  }
}

/// Default state path relative to a project root.
pub fn default_path() -> PathBuf {
  Path::new(STATE_DIR).join(STATE_FILE)
}

/// Read a state snapshot.
pub fn read(path: &Path) -> Result<State> {
  let raw = std::fs::read_to_string(path)?;
  let state: State = serde_json::from_str(&raw).map_err(|error| {
    Error::Schema(format!(
      "corrupt schema state `{}`: {error}",
      path.to_string_lossy()
    ))
  })?;
  state.verify()?;
  Ok(state)
}

/// Read a state snapshot, returning `None` when the file does not exist.
pub fn read_optional(path: &Path) -> Result<Option<State>> {
  match read(path) {
    Ok(state) => Ok(Some(state)),
    Err(Error::Io(error)) if error.kind() == std::io::ErrorKind::NotFound => Ok(None),
    Err(error) => Err(error),
  }
}

/// Write a state snapshot atomically.
pub fn write(path: &Path, schema: &ir::Schema) -> Result<State> {
  let state = State::new(schema.clone())?;
  if let Some(parent) = path.parent() {
    std::fs::create_dir_all(parent)?;
  }
  let mut text = serde_json::to_string_pretty(&state)
    .map_err(|error| Error::Schema(format!("failed to serialize schema state: {error}")))?;
  text.push('\n');
  let temporary = path.with_extension("json.tmp");
  std::fs::write(&temporary, text)?;
  std::fs::rename(&temporary, path)?;
  Ok(state)
}

fn schema_hash(schema: &ir::Schema) -> Result<String> {
  let encoded =
    serde_json::to_vec(schema).map_err(|error| Error::Schema(format!("failed to hash schema: {error}")))?;
  let digest = Sha256::digest(encoded);
  Ok(format!("{digest:x}"))
}

#[cfg(test)]
mod tests {
  use super::*;

  fn schema() -> ir::Schema {
    crate::schema::parse::parse_str(
      "version = 1\n[[table]]\nname = \"users\"\n[[table.column]]\nname = \"id\"\ntype = \"bigint\"\n",
      Path::new("schema.toml"),
    )
    .and_then(crate::schema::resolve::resolve)
    .expect("schema")
  }

  #[test]
  fn state_round_trips_through_json() {
    let dir = tempfile::tempdir().expect("temp dir");
    let path = dir.path().join(STATE_FILE);
    write(&path, &schema()).expect("write");
    let state = read(&path).expect("read");
    assert_eq!(state.schema, schema());
    assert!(!state.schema_hash.is_empty());
  }

  #[test]
  fn corrupt_state_is_rejected() {
    let dir = tempfile::tempdir().expect("temp dir");
    let path = dir.path().join(STATE_FILE);
    std::fs::write(&path, "{ not json").expect("write");
    let error = read(&path).expect_err("corrupt");
    assert!(error.to_string().contains("corrupt schema state"));

    let mut state = State::new(schema()).expect("state");
    state.schema_hash = "deadbeef".to_string();
    std::fs::write(&path, serde_json::to_string(&state).expect("serialize")).expect("write");
    let error = read(&path).expect_err("hash");
    assert!(error.to_string().contains("hash mismatch"));
  }

  #[test]
  fn missing_state_is_optional() {
    let dir = tempfile::tempdir().expect("temp dir");
    assert!(read_optional(&dir.path().join(STATE_FILE))
      .expect("read")
      .is_none());
  }
}
