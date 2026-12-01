//! Serde structs mirroring the TOML schema DSL.
//!
//! Every struct rejects unknown fields. Values that have shorthand forms use
//! untagged enums so TOML can spell them as a scalar or an inline table.
//!
//! Types are split across submodules; all of them are re-exported from here.

pub mod objects;
pub mod routines;
pub mod tables;
pub mod types;

pub use objects::*;
pub use routines::*;
pub use tables::*;
pub use types::*;

use schemars::JsonSchema;
use serde::{
  Deserialize,
  Serialize,
};

/// A parsed schema file. Directory mode merges several of these.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct File {
  /// DSL version. Must be `1`.
  #[serde(default)]
  pub version: u32,
  /// Project settings.
  #[serde(default)]
  pub project: Project,
  /// Managed schemas.
  #[serde(default)]
  pub schema: Vec<SchemaDef>,
  /// Extensions.
  #[serde(default)]
  pub extension: Vec<Extension>,
  /// Enum types.
  #[serde(default, rename = "enum")]
  pub enums: Vec<EnumDef>,
  /// Domain types.
  #[serde(default)]
  pub domain: Vec<Domain>,
  /// Composite types.
  #[serde(default)]
  pub composite: Vec<Composite>,
  /// Range types.
  #[serde(default)]
  pub range: Vec<RangeType>,
  /// Collations.
  #[serde(default)]
  pub collation: Vec<Collation>,
  /// Sequences.
  #[serde(default)]
  pub sequence: Vec<Sequence>,
  /// Tables.
  #[serde(default)]
  pub table: Vec<Table>,
  /// Views and materialized views.
  #[serde(default)]
  pub view: Vec<View>,
  /// Functions.
  #[serde(default)]
  pub function: Vec<Function>,
  /// Procedures.
  #[serde(default)]
  pub procedure: Vec<Procedure>,
  /// Triggers.
  #[serde(default)]
  pub trigger: Vec<Trigger>,
  /// Row-level security policies.
  #[serde(default)]
  pub policy: Vec<Policy>,
  /// Roles and groups.
  #[serde(default)]
  pub role: Vec<Role>,
  /// Privilege grants.
  #[serde(default)]
  pub grant: Vec<Grant>,
  /// Default privileges.
  #[serde(default)]
  pub default_privilege: Vec<DefaultPrivilege>,
  /// Logical replication publications.
  #[serde(default)]
  pub publication: Vec<Publication>,
  /// Logical replication subscriptions.
  #[serde(default)]
  pub subscription: Vec<Subscription>,
  /// Extended statistics.
  #[serde(default)]
  pub statistics: Vec<Statistics>,
  /// Raw SQL escape hatches.
  #[serde(default)]
  pub raw: Vec<Raw>,
  /// Managed-object exclusions.
  #[serde(default)]
  pub ignore: Vec<Ignore>,
}

/// Project-level settings.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Project {
  /// Target dialect.
  #[serde(default = "default_dialect")]
  pub dialect: String,
  /// Default schema for unqualified objects.
  #[serde(default)]
  pub default_schema: Option<String>,
  /// Single-file schema path relative to the project root.
  #[serde(default)]
  pub schema: Option<String>,
  /// Directory containing schema files.
  #[serde(default)]
  pub schema_dir: Option<String>,
  /// Create the default schema when it does not exist.
  #[serde(default)]
  pub create_default_schema: bool,
}

impl Default for Project {
  fn default() -> Self {
    Self {
      dialect: default_dialect(),
      default_schema: None,
      schema: None,
      schema_dir: None,
      create_default_schema: false,
    }
  }
}

fn default_dialect() -> String {
  "postgres".to_string()
}
