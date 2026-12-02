//! Views, routines, triggers, policies, roles, and security objects.

use std::collections::BTreeMap;

use indexmap::IndexMap;
use schemars::JsonSchema;
use serde::{
  Deserialize,
  Serialize,
};

use super::tables::Index;
use super::types::{
  FunctionArg,
  Scalar,
  Secret,
};

/// A view or materialized view.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct View {
  /// Schema.
  #[serde(default)]
  pub schema: Option<String>,
  /// View name.
  pub name: String,
  /// Materialized view.
  #[serde(default)]
  pub materialized: Option<bool>,
  /// SELECT definition.
  pub definition: String,
  /// Ordered CTE definitions composed into `definition` at resolve time.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  #[schemars(with = "Option<std::collections::BTreeMap<String, String>>")]
  pub with: Option<IndexMap<String, String>>,
  /// Mark the composed `WITH` clause recursive.
  #[serde(default)]
  pub recursive: Option<bool>,
  /// Populate materialized view with data.
  #[serde(default)]
  pub with_data: Option<bool>,
  /// Storage options.
  #[serde(default)]
  pub options: BTreeMap<String, Scalar>,
  /// Check option.
  #[serde(default)]
  pub check_option: Option<String>,
  /// Indexes (materialized views).
  #[serde(default)]
  pub index: Vec<Index>,
  /// Comment.
  #[serde(default)]
  pub comment: Option<String>,
}

/// A function.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Function {
  /// Schema.
  #[serde(default)]
  pub schema: Option<String>,
  /// Function name.
  pub name: String,
  /// Arguments.
  #[serde(default)]
  pub args: Vec<FunctionArg>,
  /// Return type.
  #[serde(default)]
  pub returns: Option<String>,
  /// Language.
  pub language: String,
  /// Body.
  pub body: String,
  /// Volatility.
  #[serde(default)]
  pub volatility: Option<String>,
  /// Security mode.
  #[serde(default)]
  pub security: Option<String>,
  /// Strict flag.
  #[serde(default)]
  pub strict: Option<bool>,
  /// Leakproof flag.
  #[serde(default)]
  pub leakproof: Option<bool>,
  /// Parallel safety.
  #[serde(default)]
  pub parallel: Option<String>,
  /// Planner cost.
  #[serde(default)]
  pub cost: Option<f64>,
  /// Estimated rows.
  #[serde(default)]
  pub rows: Option<f64>,
  /// Configuration parameters.
  #[serde(default)]
  pub set: Vec<String>,
  /// Comment.
  #[serde(default)]
  pub comment: Option<String>,
}

/// A procedure. Same shape as a function without a return type.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Procedure {
  /// Schema.
  #[serde(default)]
  pub schema: Option<String>,
  /// Procedure name.
  pub name: String,
  /// Arguments.
  #[serde(default)]
  pub args: Vec<FunctionArg>,
  /// Language.
  pub language: String,
  /// Body.
  pub body: String,
  /// Security mode.
  #[serde(default)]
  pub security: Option<String>,
  /// Strict flag.
  #[serde(default)]
  pub strict: Option<bool>,
  /// Leakproof flag.
  #[serde(default)]
  pub leakproof: Option<bool>,
  /// Parallel safety.
  #[serde(default)]
  pub parallel: Option<String>,
  /// Planner cost.
  #[serde(default)]
  pub cost: Option<f64>,
  /// Configuration parameters.
  #[serde(default)]
  pub set: Vec<String>,
  /// Comment.
  #[serde(default)]
  pub comment: Option<String>,
}

/// A trigger.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Trigger {
  /// Schema.
  #[serde(default)]
  pub schema: Option<String>,
  /// Trigger name.
  pub name: String,
  /// Table name.
  pub table: String,
  /// Timing.
  pub timing: String,
  /// Events.
  pub events: Vec<String>,
  /// Row or statement.
  #[serde(default)]
  pub for_each: Option<String>,
  /// WHEN condition.
  #[serde(default, rename = "when")]
  pub when_clause: Option<String>,
  /// Executed function.
  pub execute: TriggerExecute,
  /// Transition tables.
  #[serde(default)]
  pub referencing: Option<TriggerReferencing>,
  /// Constraint-trigger settings.
  #[serde(default)]
  pub constraint: Option<TriggerConstraint>,
  /// Comment.
  #[serde(default)]
  pub comment: Option<String>,
}

/// Trigger function invocation.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct TriggerExecute {
  /// Function name.
  pub function: String,
  /// Function arguments.
  #[serde(default)]
  pub args: Vec<String>,
}

/// Trigger transition tables.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct TriggerReferencing {
  /// Old transition table.
  #[serde(default)]
  pub old_table: Option<String>,
  /// New transition table.
  #[serde(default)]
  pub new_table: Option<String>,
}

/// Constraint trigger settings.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct TriggerConstraint {
  /// Deferrable flag.
  #[serde(default)]
  pub deferrable: Option<bool>,
  /// Initially deferred flag.
  #[serde(default)]
  pub initially_deferred: Option<bool>,
}

/// A row-level security policy.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Policy {
  /// Schema.
  #[serde(default)]
  pub schema: Option<String>,
  /// Policy name.
  pub name: String,
  /// Table name.
  pub table: String,
  /// Command.
  #[serde(default)]
  pub command: Option<String>,
  /// Permissive or restrictive.
  #[serde(default)]
  pub permissive: Option<bool>,
  /// Roles.
  #[serde(default)]
  pub roles: Vec<String>,
  /// USING expression.
  #[serde(default)]
  pub using: Option<String>,
  /// WITH CHECK expression.
  #[serde(default)]
  pub with_check: Option<String>,
  /// Comment.
  #[serde(default)]
  pub comment: Option<String>,
}

/// A role or group.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Role {
  /// Role name.
  pub name: String,
  /// Login privilege.
  #[serde(default)]
  pub login: Option<bool>,
  /// Inherit privilege.
  #[serde(default)]
  pub inherit: Option<bool>,
  /// Superuser.
  #[serde(default)]
  pub superuser: Option<bool>,
  /// Create databases.
  #[serde(default)]
  pub createdb: Option<bool>,
  /// Create roles.
  #[serde(default)]
  pub createrole: Option<bool>,
  /// Replication.
  #[serde(default)]
  pub replication: Option<bool>,
  /// Connection limit.
  #[serde(default)]
  pub connection_limit: Option<i32>,
  /// Password or environment reference.
  #[serde(default)]
  pub password: Option<Secret>,
  /// Parent roles.
  #[serde(default)]
  pub member_of: Vec<String>,
  /// Comment.
  #[serde(default)]
  pub comment: Option<String>,
}

/// A privilege grant.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Grant {
  /// Object grammar string.
  pub on: String,
  /// Grantees.
  pub to: Vec<String>,
  /// Privileges.
  pub privileges: Vec<String>,
  /// Column-level privileges.
  #[serde(default)]
  pub columns: Vec<String>,
}

/// A default privilege.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct DefaultPrivilege {
  /// Schema.
  pub in_schema: String,
  /// Object type.
  pub on_type: String,
  /// Grantees.
  pub to: Vec<String>,
  /// Privileges.
  pub privileges: Vec<String>,
}

/// A publication.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Publication {
  /// Publication name.
  pub name: String,
  /// Publish all tables.
  #[serde(default)]
  pub all_tables: Option<bool>,
  /// Published tables.
  #[serde(default)]
  pub tables: Vec<String>,
  /// Published operations.
  #[serde(default)]
  pub publish: Vec<String>,
  /// Publish via partition root.
  #[serde(default)]
  pub publish_via_partition_root: Option<bool>,
}

/// A subscription.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Subscription {
  /// Subscription name.
  pub name: String,
  /// Connection string or environment reference.
  pub connection: Secret,
  /// Publications.
  pub publications: Vec<String>,
  /// Enabled flag.
  #[serde(default)]
  pub enabled: Option<bool>,
}

/// Extended statistics.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Statistics {
  /// Schema.
  #[serde(default)]
  pub schema: Option<String>,
  /// Statistics name.
  pub name: String,
  /// Table name.
  pub table: String,
  /// Statistics kinds.
  #[serde(default)]
  pub kinds: Vec<String>,
  /// Columns.
  pub columns: Vec<String>,
  /// Comment.
  #[serde(default)]
  pub comment: Option<String>,
}

/// A raw SQL block.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Raw {
  /// Block name.
  pub name: String,
  /// Dialects this block applies to.
  #[serde(default)]
  pub dialects: Vec<String>,
  /// Run outside a transaction.
  #[serde(default)]
  pub transaction: Option<bool>,
  /// Ordering hint.
  #[serde(default)]
  pub order: Option<i64>,
  /// UP SQL.
  pub up: String,
  /// DOWN SQL.
  #[serde(default)]
  pub down: Option<String>,
}

/// An ignore rule.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Ignore {
  /// Object kind.
  pub object: String,
  /// Schema.
  #[serde(default)]
  pub schema: Option<String>,
  /// Shell-style name pattern.
  pub name: String,
  /// Human-readable reason.
  #[serde(default)]
  pub reason: Option<String>,
}
