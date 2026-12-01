//! Views, routines, triggers, policies, roles, and security IR.

use std::collections::BTreeMap;

use serde::{
  Deserialize,
  Serialize,
};

use super::names::{
  FunctionKey,
  QualifiedName,
};
use super::table::Index;
use super::values::{
  DefaultValue,
  Scalar,
};
use crate::schema::expr::SqlExpr;
use crate::schema::types::PgType;

/// A view.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
#[serde(deny_unknown_fields)]
pub struct View {
  /// Qualified name.
  pub name: QualifiedName,
  /// Materialized.
  pub materialized: bool,
  /// Definition.
  pub definition: SqlExpr,
  /// With data.
  pub with_data: bool,
  /// Options.
  pub options: BTreeMap<String, Scalar>,
  /// Check option.
  pub check_option: Option<String>,
  /// Indexes.
  pub indexes: Vec<Index>,
  /// Comment.
  pub comment: Option<String>,
}

/// A function.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
#[serde(deny_unknown_fields)]
pub struct Function {
  /// Key.
  pub key: FunctionKey,
  /// Arguments.
  pub args: Vec<FunctionArg>,
  /// Return type.
  pub returns: Option<PgType>,
  /// Language.
  pub language: String,
  /// Body.
  pub body: SqlExpr,
  /// Volatility.
  pub volatility: Option<String>,
  /// Security.
  pub security: Option<String>,
  /// Strict.
  pub strict: bool,
  /// Leakproof.
  pub leakproof: bool,
  /// Parallel safety.
  pub parallel: Option<String>,
  /// Cost.
  pub cost: Option<f64>,
  /// Rows.
  pub rows: Option<f64>,
  /// Configuration.
  pub set: Vec<String>,
  /// Comment.
  pub comment: Option<String>,
}

/// A procedure.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
#[serde(deny_unknown_fields)]
pub struct Procedure {
  /// Key.
  pub key: FunctionKey,
  /// Arguments.
  pub args: Vec<FunctionArg>,
  /// Language.
  pub language: String,
  /// Body.
  pub body: SqlExpr,
  /// Security.
  pub security: Option<String>,
  /// Strict.
  pub strict: bool,
  /// Leakproof.
  pub leakproof: bool,
  /// Parallel safety.
  pub parallel: Option<String>,
  /// Cost.
  pub cost: Option<f64>,
  /// Configuration.
  pub set: Vec<String>,
  /// Comment.
  pub comment: Option<String>,
}

/// A function argument.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
#[serde(deny_unknown_fields)]
pub struct FunctionArg {
  /// Name.
  pub name: Option<String>,
  /// Type.
  pub ty: PgType,
  /// Default.
  pub default: Option<DefaultValue>,
  /// Mode.
  pub mode: Option<String>,
}

/// A trigger.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
#[serde(deny_unknown_fields)]
pub struct Trigger {
  /// Qualified name.
  pub name: QualifiedName,
  /// Table.
  pub table: QualifiedName,
  /// Timing.
  pub timing: String,
  /// Events.
  pub events: Vec<String>,
  /// Level.
  pub for_each: String,
  /// WHEN clause.
  pub when_clause: Option<SqlExpr>,
  /// Executed function.
  pub execute: TriggerExecute,
  /// Transition tables.
  pub referencing: Option<TriggerReferencing>,
  /// Constraint settings.
  pub constraint: Option<TriggerConstraint>,
  /// Comment.
  pub comment: Option<String>,
}

/// Trigger function invocation.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
#[serde(deny_unknown_fields)]
pub struct TriggerExecute {
  /// Function.
  pub function: QualifiedName,
  /// Args.
  pub args: Vec<String>,
}

/// Transition tables.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
#[serde(deny_unknown_fields)]
pub struct TriggerReferencing {
  /// Old table.
  pub old_table: Option<String>,
  /// New table.
  pub new_table: Option<String>,
}

/// Constraint trigger settings.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
#[serde(deny_unknown_fields)]
pub struct TriggerConstraint {
  /// Deferrable.
  pub deferrable: bool,
  /// Initially deferred.
  pub initially_deferred: bool,
}

/// A policy.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
#[serde(deny_unknown_fields)]
pub struct Policy {
  /// Qualified name.
  pub name: QualifiedName,
  /// Table.
  pub table: QualifiedName,
  /// Command.
  pub command: String,
  /// Permissive.
  pub permissive: bool,
  /// Roles.
  pub roles: Vec<String>,
  /// USING.
  pub using: Option<SqlExpr>,
  /// WITH CHECK.
  pub with_check: Option<SqlExpr>,
  /// Comment.
  pub comment: Option<String>,
}

/// A role.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
#[serde(deny_unknown_fields)]
pub struct Role {
  /// Name.
  pub name: String,
  /// Login.
  pub login: bool,
  /// Inherit.
  pub inherit: bool,
  /// Superuser.
  pub superuser: bool,
  /// Create databases.
  pub createdb: bool,
  /// Create roles.
  pub createrole: bool,
  /// Replication.
  pub replication: bool,
  /// Connection limit.
  pub connection_limit: Option<i32>,
  /// Password.
  pub password: Option<Secret>,
  /// Parent roles.
  pub member_of: Vec<String>,
  /// Comment.
  pub comment: Option<String>,
}

/// A secret value or environment reference.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
#[non_exhaustive]
pub enum Secret {
  /// Literal.
  Value(String),
  /// Environment reference.
  Env(EnvSecret),
}

/// Environment reference.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
#[non_exhaustive]
pub struct EnvSecret {
  /// Variable name.
  pub env: String,
}

/// A grant.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
#[serde(deny_unknown_fields)]
pub struct Grant {
  /// Object grammar.
  pub on: String,
  /// Grantees.
  pub to: Vec<String>,
  /// Privileges.
  pub privileges: Vec<String>,
  /// Columns.
  pub columns: Vec<String>,
}

/// A default privilege.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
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
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
#[serde(deny_unknown_fields)]
pub struct Publication {
  /// Name.
  pub name: String,
  /// All tables.
  pub all_tables: bool,
  /// Tables.
  pub tables: Vec<QualifiedName>,
  /// Operations.
  pub publish: Vec<String>,
  /// Publish via partition root.
  pub publish_via_partition_root: bool,
}

/// A subscription.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
#[serde(deny_unknown_fields)]
pub struct Subscription {
  /// Name.
  pub name: String,
  /// Connection.
  pub connection: Secret,
  /// Publications.
  pub publications: Vec<String>,
  /// Enabled.
  pub enabled: bool,
}

/// Extended statistics.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
#[serde(deny_unknown_fields)]
pub struct Statistics {
  /// Qualified name.
  pub name: QualifiedName,
  /// Table.
  pub table: QualifiedName,
  /// Kinds.
  pub kinds: Vec<String>,
  /// Columns.
  pub columns: Vec<String>,
  /// Comment.
  pub comment: Option<String>,
}

/// A raw SQL block.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
#[serde(deny_unknown_fields)]
pub struct Raw {
  /// Name.
  pub name: String,
  /// Dialects.
  pub dialects: Vec<String>,
  /// Runs outside a transaction.
  pub transaction: bool,
  /// Order.
  pub order: Option<i64>,
  /// UP SQL.
  pub up: SqlExpr,
  /// DOWN SQL.
  pub down: Option<SqlExpr>,
}

/// An ignore rule.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
#[serde(deny_unknown_fields)]
pub struct Ignore {
  /// Object kind.
  pub object: String,
  /// Schema.
  pub schema: Option<String>,
  /// Pattern.
  pub name: String,
  /// Reason.
  pub reason: Option<String>,
}
