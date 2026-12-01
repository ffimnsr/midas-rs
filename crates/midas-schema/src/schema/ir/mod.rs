//! Dialect-neutral, fully resolved schema IR.
//!
//! The Rust types in this module are internal. They are public so the workspace
//! crates and tests can share them, but they are not a semver-stable API. The
//! stable contract is the versioned serialized shape in `.midas/state.json`; see
//! `docs/stability.md`.
//!
//! Types are split across submodules and re-exported from here.

pub mod names;
pub mod routines;
pub mod table;
pub mod types;
pub mod values;

pub use names::*;
pub use routines::*;
pub use table::*;
pub use types::*;
pub use values::*;

use indexmap::IndexMap;
use serde::{
  Deserialize,
  Serialize,
};

/// Project settings in resolved form.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
#[serde(deny_unknown_fields)]
pub struct Project {
  /// Target dialect.
  pub dialect: String,
  /// Default schema for unqualified objects.
  pub default_schema: String,
  /// Create the default schema.
  pub create_default_schema: bool,
}

/// A schema.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
#[serde(deny_unknown_fields)]
pub struct SchemaDef {
  /// Schema name.
  pub name: String,
  /// Owner.
  pub authorization: Option<String>,
  /// Comment.
  pub comment: Option<String>,
}

/// The complete resolved schema.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
#[non_exhaustive]
pub struct Schema {
  /// DSL version.
  pub version: u32,
  /// Project settings.
  pub project: Project,
  /// Schemas in declaration order.
  pub schemas: IndexMap<String, SchemaDef>,
  /// Extensions.
  pub extensions: IndexMap<String, Extension>,
  /// Enums.
  #[serde(with = "qualified_map")]
  pub enums: IndexMap<QualifiedName, EnumType>,
  /// Domains.
  #[serde(with = "qualified_map")]
  pub domains: IndexMap<QualifiedName, DomainType>,
  /// Composites.
  #[serde(with = "qualified_map")]
  pub composites: IndexMap<QualifiedName, CompositeType>,
  /// Ranges.
  #[serde(with = "qualified_map")]
  pub ranges: IndexMap<QualifiedName, RangeType>,
  /// Collations.
  #[serde(with = "qualified_map")]
  pub collations: IndexMap<QualifiedName, Collation>,
  /// Sequences.
  #[serde(with = "qualified_map")]
  pub sequences: IndexMap<QualifiedName, Sequence>,
  /// Tables.
  #[serde(with = "qualified_map")]
  pub tables: IndexMap<QualifiedName, Table>,
  /// Views.
  #[serde(with = "qualified_map")]
  pub views: IndexMap<QualifiedName, View>,
  /// Functions.
  #[serde(with = "function_map")]
  pub functions: IndexMap<FunctionKey, Function>,
  /// Procedures.
  #[serde(with = "function_map")]
  pub procedures: IndexMap<FunctionKey, Procedure>,
  /// Triggers.
  #[serde(with = "qualified_map")]
  pub triggers: IndexMap<QualifiedName, Trigger>,
  /// Policies.
  #[serde(with = "qualified_map")]
  pub policies: IndexMap<QualifiedName, Policy>,
  /// Roles.
  pub roles: IndexMap<String, Role>,
  /// Grants.
  pub grants: Vec<Grant>,
  /// Default privileges.
  pub default_privileges: Vec<DefaultPrivilege>,
  /// Publications.
  pub publications: IndexMap<String, Publication>,
  /// Subscriptions.
  pub subscriptions: IndexMap<String, Subscription>,
  /// Statistics.
  #[serde(with = "qualified_map")]
  pub statistics: IndexMap<QualifiedName, Statistics>,
  /// Raw blocks.
  pub raw: Vec<Raw>,
  /// Ignore rules.
  pub ignores: Vec<Ignore>,
}

impl Default for Project {
  fn default() -> Self {
    Self {
      dialect: "postgres".to_string(),
      default_schema: "public".to_string(),
      create_default_schema: false,
    }
  }
}

impl Schema {
  /// Whether any raw block requires leaving the transaction.
  pub fn requires_no_transaction(&self) -> bool {
    self.raw.iter().any(|raw| !raw.transaction)
  }
}

/// Serialize maps keyed by `QualifiedName` as a list of pairs.
pub mod qualified_map {
  use std::hash::Hash;

  use indexmap::IndexMap;
  use serde::{
    Deserialize,
    Deserializer,
    Serialize,
    Serializer,
  };

  /// Serialize an ordered map with non-string keys.
  pub fn serialize<S, V>(map: &IndexMap<super::QualifiedName, V>, serializer: S) -> Result<S::Ok, S::Error>
  where
    S: Serializer,
    V: Serialize,
  {
    map.iter().collect::<Vec<_>>().serialize(serializer)
  }

  /// Deserialize an ordered map with non-string keys.
  pub fn deserialize<'de, D, V>(deserializer: D) -> Result<IndexMap<super::QualifiedName, V>, D::Error>
  where
    D: Deserializer<'de>,
    V: Deserialize<'de>,
  {
    let entries = Vec::<(super::QualifiedName, V)>::deserialize(deserializer)?;
    Ok(entries.into_iter().collect())
  }

  /// Serialize maps keyed by any hashable key.
  pub fn serialize_keyed<S, K, V>(map: &IndexMap<K, V>, serializer: S) -> Result<S::Ok, S::Error>
  where
    S: Serializer,
    K: Serialize + Hash + Eq,
    V: Serialize,
  {
    map.iter().collect::<Vec<_>>().serialize(serializer)
  }

  /// Deserialize maps keyed by any hashable key.
  pub fn deserialize_keyed<'de, D, K, V>(deserializer: D) -> Result<IndexMap<K, V>, D::Error>
  where
    D: Deserializer<'de>,
    K: Deserialize<'de> + Hash + Eq,
    V: Deserialize<'de>,
  {
    let entries = Vec::<(K, V)>::deserialize(deserializer)?;
    Ok(entries.into_iter().collect())
  }
}

/// Serialize maps keyed by `FunctionKey` as a list of pairs.
pub mod function_map {
  use indexmap::IndexMap;
  use serde::{
    Deserialize,
    Deserializer,
    Serialize,
    Serializer,
  };

  /// Serialize an ordered map.
  pub fn serialize<S, V>(map: &IndexMap<super::FunctionKey, V>, serializer: S) -> Result<S::Ok, S::Error>
  where
    S: Serializer,
    V: Serialize,
  {
    map.iter().collect::<Vec<_>>().serialize(serializer)
  }

  /// Deserialize an ordered map.
  pub fn deserialize<'de, D, V>(deserializer: D) -> Result<IndexMap<super::FunctionKey, V>, D::Error>
  where
    D: Deserializer<'de>,
    V: Deserialize<'de>,
  {
    let entries = Vec::<(super::FunctionKey, V)>::deserialize(deserializer)?;
    Ok(entries.into_iter().collect())
  }
}
