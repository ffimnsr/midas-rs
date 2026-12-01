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
/// Current on-disk state format version.
pub const STATE_FORMAT_VERSION: u32 = 1;

/// A schema snapshot written after a successful migration.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct State {
  /// On-disk state format version. Independent of the DSL `version`.
  #[serde(default = "default_state_version")]
  pub state_version: u32,
  /// SHA-256 of the serialized schema.
  pub schema_hash: String,
  /// Resolved schema.
  pub schema: ir::Schema,
}

fn default_state_version() -> u32 {
  // Snapshots written before Phase 8 have no `state_version`; they are v1.
  1
}

impl State {
  /// Build a snapshot from a schema.
  pub fn new(schema: ir::Schema) -> Result<Self> {
    let schema_hash = schema_hash(&schema)?;
    Ok(Self {
      state_version: STATE_FORMAT_VERSION,
      schema,
      schema_hash,
    })
  }

  /// Verify the stored hash and format version.
  pub fn verify(&self) -> Result<()> {
    if self.state_version != STATE_FORMAT_VERSION {
      return Err(Error::Unsupported(format!(
        "schema state format version {} is not supported; this binary supports version {}",
        self.state_version, STATE_FORMAT_VERSION
      )));
    }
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
    assert_eq!(state.state_version, STATE_FORMAT_VERSION);
    assert!(!state.schema_hash.is_empty());
  }

  #[test]
  fn legacy_state_without_a_version_loads_as_v1() {
    let dir = tempfile::tempdir().expect("temp dir");
    let path = dir.path().join(STATE_FILE);
    let state = State::new(schema()).expect("state");
    let mut value = serde_json::to_value(&state).expect("serialize");
    value.as_object_mut().expect("object").remove("state_version");
    std::fs::write(&path, serde_json::to_vec_pretty(&value).expect("json")).expect("write");

    let loaded = read(&path).expect("legacy state");
    assert_eq!(loaded.state_version, 1);
    assert_eq!(loaded.schema, schema());
  }

  #[test]
  fn newer_state_versions_are_rejected_without_rewriting() {
    let dir = tempfile::tempdir().expect("temp dir");
    let path = dir.path().join(STATE_FILE);
    let mut state = State::new(schema()).expect("state");
    state.state_version = STATE_FORMAT_VERSION + 1;
    let text = serde_json::to_vec_pretty(&state).expect("serialize");
    std::fs::write(&path, &text).expect("write");

    let error = read(&path).expect_err("unsupported version");
    assert!(matches!(error, Error::Unsupported(_)), "{error}");
    assert_eq!(std::fs::read(&path).expect("read"), text);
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
  fn unknown_state_fields_are_rejected() {
    let dir = tempfile::tempdir().expect("temp dir");
    let path = dir.path().join(STATE_FILE);
    let state = State::new(schema()).expect("state");
    let mut value = serde_json::to_value(&state).expect("serialize");
    value
      .as_object_mut()
      .expect("object")
      .insert("unexpected".to_string(), serde_json::Value::Bool(true));
    std::fs::write(&path, serde_json::to_vec(&value).expect("json")).expect("write");

    let error = read(&path).expect_err("unknown field");
    assert!(error.to_string().contains("corrupt schema state"));
  }

  #[test]
  fn state_round_trip_produces_an_empty_diff() {
    let state = State::new(schema()).expect("state");
    let plan = super::super::plan::Plan::between(&state.schema, &schema());
    assert!(plan.is_empty());
  }

  #[test]
  fn missing_state_is_optional() {
    let dir = tempfile::tempdir().expect("temp dir");
    assert!(read_optional(&dir.path().join(STATE_FILE))
      .expect("read")
      .is_none());
  }
}
