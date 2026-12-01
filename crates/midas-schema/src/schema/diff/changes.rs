//! Change variants and their metadata.

use super::{
  ChangeMeta,
  Phase,
};
use crate::schema::ir::{
  self,
  QualifiedName,
};

#[derive(Debug, Clone, PartialEq)]
pub enum Change {
  /// Create a schema.
  CreateSchema(ir::SchemaDef),
  /// Drop a schema.
  DropSchema(ir::SchemaDef),
  /// Alter schema metadata.
  AlterSchema(ir::SchemaDef, ir::SchemaDef),
  /// Create an extension.
  CreateExtension(ir::Extension),
  /// Drop an extension.
  DropExtension(ir::Extension),
  /// Update an extension.
  AlterExtension(ir::Extension, ir::Extension),
  /// Create an enum.
  CreateEnum(ir::EnumType),
  /// Drop an enum.
  DropEnum(ir::EnumType),
  /// Alter enum metadata.
  AlterEnum(ir::EnumType, ir::EnumType),
  /// Add an enum value.
  AddEnumValue {
    /// Desired enum.
    enumeration: ir::EnumType,
    /// New value.
    value: String,
    /// Value to insert after, if any.
    after: Option<String>,
  },
  /// Recreate an enum, losing removed values.
  RecreateEnum(ir::EnumType, ir::EnumType),
  /// Create a domain.
  CreateDomain(ir::DomainType),
  /// Drop a domain.
  DropDomain(ir::DomainType),
  /// Alter a domain.
  AlterDomain(ir::DomainType, ir::DomainType),
  /// Create a composite type.
  CreateComposite(ir::CompositeType),
  /// Drop a composite type.
  DropComposite(ir::CompositeType),
  /// Alter a composite type.
  AlterComposite(ir::CompositeType, ir::CompositeType),
  /// Create a range type.
  CreateRange(ir::RangeType),
  /// Drop a range type.
  DropRange(ir::RangeType),
  /// Recreate a range type.
  AlterRange(ir::RangeType, ir::RangeType),
  /// Create a collation.
  CreateCollation(ir::Collation),
  /// Drop a collation.
  DropCollation(ir::Collation),
  /// Recreate a collation.
  AlterCollation(ir::Collation, ir::Collation),
  /// Create a sequence.
  CreateSequence(ir::Sequence),
  /// Drop a sequence.
  DropSequence(ir::Sequence),
  /// Alter a sequence.
  AlterSequence(ir::Sequence, ir::Sequence),
  /// Create a table.
  CreateTable(ir::Table),
  /// Drop a table.
  DropTable(ir::Table),
  /// Rename a table.
  RenameTable {
    /// Desired table.
    table: ir::Table,
    /// Previous qualified name.
    from: QualifiedName,
  },
  /// Alter table-level settings.
  AlterTable(ir::Table, ir::Table),
  /// Add a column.
  AddColumn(QualifiedName, ir::Column),
  /// Drop a column.
  DropColumn(QualifiedName, ir::Column),
  /// Rename a column.
  RenameColumn {
    /// Table.
    table: QualifiedName,
    /// Previous column name.
    from: String,
    /// Desired column.
    column: ir::Column,
  },
  /// Alter a column.
  AlterColumn(QualifiedName, ir::Column, ir::Column),
  /// Set a primary key.
  SetPrimaryKey(QualifiedName, Option<Vec<String>>, Vec<String>),
  /// Drop a primary key.
  DropPrimaryKey(QualifiedName, Vec<String>),
  /// Add a constraint.
  AddConstraint(QualifiedName, ir::Constraint),
  /// Drop a constraint.
  DropConstraint(QualifiedName, ir::Constraint),
  /// Create an index.
  CreateIndex(ir::Index),
  /// Drop an index.
  DropIndex(ir::Index),
  /// Create a partition.
  CreatePartition(ir::Table, ir::Partition),
  /// Drop a partition.
  DropPartition(ir::Table, ir::Partition),
  /// Create a view.
  CreateView(ir::View),
  /// Drop a view.
  DropView(ir::View),
  /// Replace a view.
  ReplaceView(ir::View, ir::View),
  /// Create a function.
  CreateFunction(ir::Function),
  /// Drop a function.
  DropFunction(ir::Function),
  /// Replace a function.
  ReplaceFunction(ir::Function, ir::Function),
  /// Create a procedure.
  CreateProcedure(ir::Procedure),
  /// Drop a procedure.
  DropProcedure(ir::Procedure),
  /// Replace a procedure.
  ReplaceProcedure(ir::Procedure, ir::Procedure),
  /// Create a trigger.
  CreateTrigger(ir::Trigger),
  /// Drop a trigger.
  DropTrigger(ir::Trigger),
  /// Alter a trigger by dropping and recreating it.
  AlterTrigger(ir::Trigger, ir::Trigger),
  /// Create a policy.
  CreatePolicy(ir::Policy),
  /// Drop a policy.
  DropPolicy(ir::Policy),
  /// Alter a policy.
  AlterPolicy(ir::Policy, ir::Policy),
  /// Create a role.
  CreateRole(ir::Role),
  /// Drop a role.
  DropRole(ir::Role),
  /// Alter a role.
  AlterRole(ir::Role, ir::Role),
  /// Grant privileges.
  Grant(ir::Grant),
  /// Revoke privileges.
  Revoke(ir::Grant),
  /// Create a default privilege.
  CreateDefaultPrivilege(ir::DefaultPrivilege),
  /// Drop a default privilege.
  DropDefaultPrivilege(ir::DefaultPrivilege),
  /// Create a publication.
  CreatePublication(ir::Publication),
  /// Drop a publication.
  DropPublication(ir::Publication),
  /// Alter a publication.
  AlterPublication(ir::Publication, ir::Publication),
  /// Create a subscription.
  CreateSubscription(ir::Subscription),
  /// Drop a subscription.
  DropSubscription(ir::Subscription),
  /// Alter a subscription.
  AlterSubscription(ir::Subscription, ir::Subscription),
  /// Create extended statistics.
  CreateStatistics(ir::Statistics),
  /// Drop extended statistics.
  DropStatistics(ir::Statistics),
  /// Recreate extended statistics.
  AlterStatistics(ir::Statistics, ir::Statistics),
  /// Append raw SQL.
  RawAppend(ir::Raw),
  /// Remove raw SQL.
  RawRemove(ir::Raw),
}

impl Change {
  /// Metadata for this change.
  pub fn meta(&self) -> ChangeMeta {
    let (phase, destructive, irreversible, lossy_down) = match self {
      Self::CreateSchema(_) => (Phase::Schemas, false, false, false),
      Self::DropSchema(_) => (Phase::Drops, true, true, true),
      Self::AlterSchema(_, _) => (Phase::Schemas, false, false, false),
      Self::CreateExtension(_) => (Phase::Extensions, false, false, false),
      Self::DropExtension(_) => (Phase::Drops, true, false, false),
      Self::AlterExtension(_, _) => (Phase::Extensions, false, false, false),
      Self::CreateEnum(_) => (Phase::Types, false, false, false),
      Self::DropEnum(_) => (Phase::Drops, true, false, false),
      Self::AlterEnum(_, _) => (Phase::Types, false, false, false),
      Self::AddEnumValue { .. } => (Phase::Types, false, false, false),
      Self::RecreateEnum(_, _) => (Phase::Types, true, true, true),
      Self::CreateDomain(_) => (Phase::Types, false, false, false),
      Self::DropDomain(_) => (Phase::Drops, true, false, false),
      Self::AlterDomain(_, _) => (Phase::Types, false, false, false),
      Self::CreateComposite(_) => (Phase::Types, false, false, false),
      Self::DropComposite(_) => (Phase::Drops, true, false, false),
      Self::AlterComposite(_, _) => (Phase::Types, false, false, false),
      Self::CreateRange(_) => (Phase::Types, false, false, false),
      Self::DropRange(_) => (Phase::Drops, true, false, false),
      Self::AlterRange(_, _) => (Phase::Types, true, true, true),
      Self::CreateCollation(_) => (Phase::Types, false, false, false),
      Self::DropCollation(_) => (Phase::Drops, true, false, false),
      Self::AlterCollation(_, _) => (Phase::Types, true, true, true),
      Self::CreateSequence(_) => (Phase::Sequences, false, false, false),
      Self::DropSequence(_) => (Phase::Drops, true, false, false),
      Self::AlterSequence(_, _) => (Phase::Sequences, false, false, false),
      Self::CreateTable(_) => (Phase::Tables, false, false, false),
      Self::DropTable(_) => (Phase::Drops, true, true, true),
      Self::RenameTable { .. } => (Phase::Tables, false, false, false),
      Self::AlterTable(_, _) => (Phase::Tables, false, false, false),
      Self::AddColumn(_, _) => (Phase::Columns, false, false, false),
      Self::DropColumn(_, _) => (Phase::Columns, true, true, true),
      Self::RenameColumn { .. } => (Phase::Columns, false, false, false),
      Self::AlterColumn(_, _, _) => (Phase::Columns, false, false, false),
      Self::SetPrimaryKey(_, _, _) => (Phase::Constraints, false, false, false),
      Self::DropPrimaryKey(_, _) => (Phase::Drops, true, true, true),
      Self::AddConstraint(_, constraint) => {
        if matches!(constraint.kind, ir::ConstraintType::ForeignKey) {
          (Phase::ForeignKeys, false, false, false)
        } else {
          (Phase::Constraints, false, false, false)
        }
      },
      Self::DropConstraint(_, _) => (Phase::Drops, true, true, true),
      Self::CreateIndex(_) => (Phase::Indexes, false, false, false),
      Self::DropIndex(_) => (Phase::Drops, true, false, false),
      Self::CreatePartition(_, _) => (Phase::Tables, false, false, false),
      Self::DropPartition(_, _) => (Phase::Drops, true, true, true),
      Self::CreateView(_) => (Phase::Views, false, false, false),
      Self::DropView(_) => (Phase::Drops, true, false, false),
      Self::ReplaceView(_, _) => (Phase::Views, false, false, false),
      Self::CreateFunction(_) => (Phase::Functions, false, false, false),
      Self::DropFunction(_) => (Phase::Drops, true, true, true),
      Self::ReplaceFunction(_, _) => (Phase::Functions, false, false, false),
      Self::CreateProcedure(_) => (Phase::Functions, false, false, false),
      Self::DropProcedure(_) => (Phase::Drops, true, true, true),
      Self::ReplaceProcedure(_, _) => (Phase::Functions, false, false, false),
      Self::CreateTrigger(_) => (Phase::Triggers, false, false, false),
      Self::DropTrigger(_) => (Phase::Drops, true, false, false),
      Self::AlterTrigger(_, _) => (Phase::Triggers, false, false, false),
      Self::CreatePolicy(_) => (Phase::Policies, false, false, false),
      Self::DropPolicy(_) => (Phase::Drops, true, false, false),
      Self::AlterPolicy(_, _) => (Phase::Policies, false, false, false),
      Self::CreateRole(_) => (Phase::Grants, false, false, false),
      Self::DropRole(_) => (Phase::Drops, true, true, true),
      Self::AlterRole(_, _) => (Phase::Grants, false, false, false),
      Self::Grant(_) => (Phase::Grants, false, false, false),
      Self::Revoke(_) => (Phase::Grants, true, false, false),
      Self::CreateDefaultPrivilege(_) => (Phase::Grants, false, false, false),
      Self::DropDefaultPrivilege(_) => (Phase::Drops, true, false, false),
      Self::CreatePublication(_) => (Phase::Grants, false, false, false),
      Self::DropPublication(_) => (Phase::Drops, true, false, false),
      Self::AlterPublication(_, _) => (Phase::Grants, false, false, false),
      Self::CreateSubscription(_) => (Phase::Grants, false, false, false),
      Self::DropSubscription(_) => (Phase::Drops, true, true, true),
      Self::AlterSubscription(_, _) => (Phase::Grants, false, false, false),
      Self::CreateStatistics(_) => (Phase::Grants, false, false, false),
      Self::DropStatistics(_) => (Phase::Drops, true, false, false),
      Self::AlterStatistics(_, _) => (Phase::Grants, true, false, true),
      Self::RawAppend(_) => (Phase::Raw, false, false, false),
      Self::RawRemove(_) => (Phase::Drops, true, false, false),
    };
    ChangeMeta {
      phase,
      destructive,
      irreversible,
      lossy_down,
    }
  }

  /// Stable sort key within a phase.
  pub fn sort_key(&self) -> String {
    let (rank, name) = match self {
      Self::CreateSchema(item) | Self::DropSchema(item) => (0, item.name.clone()),
      Self::AlterSchema(item, _) => (0, item.name.clone()),
      Self::CreateExtension(item) | Self::DropExtension(item) | Self::AlterExtension(item, _) => {
        (1, item.name.clone())
      },
      Self::CreateEnum(item) | Self::DropEnum(item) | Self::AlterEnum(item, _) => {
        (0, item.name.display_name())
      },
      Self::AddEnumValue { enumeration, .. } => (0, enumeration.name.display_name()),
      Self::RecreateEnum(item, _) => (0, item.name.display_name()),
      Self::CreateDomain(item) | Self::DropDomain(item) | Self::AlterDomain(item, _) => {
        (1, item.name.display_name())
      },
      Self::CreateComposite(item) | Self::DropComposite(item) | Self::AlterComposite(item, _) => {
        (2, item.name.display_name())
      },
      Self::CreateRange(item) | Self::DropRange(item) | Self::AlterRange(item, _) => {
        (3, item.name.display_name())
      },
      Self::CreateCollation(item) | Self::DropCollation(item) | Self::AlterCollation(item, _) => {
        (4, item.name.display_name())
      },
      Self::CreateSequence(item) | Self::DropSequence(item) | Self::AlterSequence(item, _) => {
        (0, item.name.display_name())
      },
      Self::CreateTable(item) | Self::DropTable(item) | Self::AlterTable(item, _) => {
        (5, item.name.display_name())
      },
      Self::RenameTable { table, .. } => (5, table.name.display_name()),
      Self::AddColumn(table, column)
      | Self::DropColumn(table, column)
      | Self::AlterColumn(table, _, column) => (6, format!("{}.{}", table.display_name(), column.name)),
      Self::RenameColumn { table, column, .. } => (6, format!("{}.{}", table.display_name(), column.name)),
      Self::SetPrimaryKey(table, _, _) | Self::DropPrimaryKey(table, _) => (7, table.display_name()),
      Self::AddConstraint(table, constraint) | Self::DropConstraint(table, constraint) => {
        (8, format!("{}.{}", table.display_name(), constraint.name))
      },
      Self::CreateIndex(item) | Self::DropIndex(item) => (9, item.name.display_name()),
      Self::CreatePartition(table, partition) | Self::DropPartition(table, partition) => {
        (5, format!("{}.{}", table.name.display_name(), partition.name))
      },
      Self::CreateView(item) | Self::DropView(item) | Self::ReplaceView(item, _) => {
        (10, item.name.display_name())
      },
      Self::CreateFunction(item) | Self::DropFunction(item) | Self::ReplaceFunction(item, _) => {
        (11, item.key.to_string())
      },
      Self::CreateProcedure(item) | Self::DropProcedure(item) | Self::ReplaceProcedure(item, _) => {
        (11, item.key.to_string())
      },
      Self::CreateTrigger(item) | Self::DropTrigger(item) | Self::AlterTrigger(item, _) => {
        (12, item.name.display_name())
      },
      Self::CreatePolicy(item) | Self::DropPolicy(item) | Self::AlterPolicy(item, _) => {
        (13, item.name.display_name())
      },
      Self::CreateRole(item) | Self::DropRole(item) | Self::AlterRole(item, _) => (14, item.name.clone()),
      Self::Grant(item) | Self::Revoke(item) => (14, grant_key(item)),
      Self::CreateDefaultPrivilege(item) | Self::DropDefaultPrivilege(item) => {
        (14, default_privilege_key(item))
      },
      Self::CreatePublication(item) | Self::DropPublication(item) | Self::AlterPublication(item, _) => {
        (14, item.name.clone())
      },
      Self::CreateSubscription(item) | Self::DropSubscription(item) | Self::AlterSubscription(item, _) => {
        (14, item.name.clone())
      },
      Self::CreateStatistics(item) | Self::DropStatistics(item) | Self::AlterStatistics(item, _) => {
        (14, item.name.display_name())
      },
      Self::RawAppend(item) | Self::RawRemove(item) => (15, item.name.clone()),
    };
    let rank = if self.meta().phase == Phase::Drops {
      drop_rank(self)
    } else {
      rank
    };
    format!("{rank:02}:{name}")
  }

  /// Human-readable summary.
  pub fn summary(&self) -> String {
    match self {
      Self::CreateSchema(item) => format!("create schema {}", item.name),
      Self::DropSchema(item) => format!("drop schema {}", item.name),
      Self::AlterSchema(item, _) => format!("alter schema {}", item.name),
      Self::CreateExtension(item) => format!("create extension {}", item.name),
      Self::DropExtension(item) => format!("drop extension {}", item.name),
      Self::AlterExtension(item, _) => format!("alter extension {}", item.name),
      Self::CreateEnum(item) => format!("create enum {}", item.name),
      Self::DropEnum(item) => format!("drop enum {}", item.name),
      Self::AlterEnum(item, _) => format!("alter enum {}", item.name),
      Self::AddEnumValue {
        enumeration, value, ..
      } => format!("add value `{value}` to enum {}", enumeration.name),
      Self::RecreateEnum(item, _) => format!("recreate enum {}", item.name),
      Self::CreateDomain(item) => format!("create domain {}", item.name),
      Self::DropDomain(item) => format!("drop domain {}", item.name),
      Self::AlterDomain(item, _) => format!("alter domain {}", item.name),
      Self::CreateComposite(item) => format!("create composite type {}", item.name),
      Self::DropComposite(item) => format!("drop composite type {}", item.name),
      Self::AlterComposite(item, _) => format!("alter composite type {}", item.name),
      Self::CreateRange(item) => format!("create range type {}", item.name),
      Self::DropRange(item) => format!("drop range type {}", item.name),
      Self::AlterRange(item, _) => format!("recreate range type {}", item.name),
      Self::CreateCollation(item) => format!("create collation {}", item.name),
      Self::DropCollation(item) => format!("drop collation {}", item.name),
      Self::AlterCollation(item, _) => format!("recreate collation {}", item.name),
      Self::CreateSequence(item) => format!("create sequence {}", item.name),
      Self::DropSequence(item) => format!("drop sequence {}", item.name),
      Self::AlterSequence(item, _) => format!("alter sequence {}", item.name),
      Self::CreateTable(item) => format!("create table {}", item.name),
      Self::DropTable(item) => format!("drop table {}", item.name),
      Self::RenameTable { table, from } => {
        format!("rename table {from} to {}", table.name)
      },
      Self::AlterTable(item, _) => format!("alter table {}", item.name),
      Self::AddColumn(table, column) => {
        format!("add column {}.{}", table.display_name(), column.name)
      },
      Self::DropColumn(table, column) => {
        format!("drop column {}.{}", table.display_name(), column.name)
      },
      Self::RenameColumn { table, from, column } => {
        format!("rename column {}.{from} to {}", table.display_name(), column.name)
      },
      Self::AlterColumn(table, _, column) => {
        format!("alter column {}.{}", table.display_name(), column.name)
      },
      Self::SetPrimaryKey(table, _, _) => format!("set primary key on {}", table.display_name()),
      Self::DropPrimaryKey(table, _) => format!("drop primary key on {}", table.display_name()),
      Self::AddConstraint(table, constraint) => {
        format!("add constraint {} on {}", constraint.name, table.display_name())
      },
      Self::DropConstraint(table, constraint) => {
        format!("drop constraint {} on {}", constraint.name, table.display_name())
      },
      Self::CreateIndex(item) => format!("create index {}", item.name),
      Self::DropIndex(item) => format!("drop index {}", item.name),
      Self::CreatePartition(table, partition) => {
        format!(
          "create partition {}.{}",
          table.name.display_name(),
          partition.name
        )
      },
      Self::DropPartition(table, partition) => {
        format!("drop partition {}.{}", table.name.display_name(), partition.name)
      },
      Self::CreateView(item) => format!("create view {}", item.name),
      Self::DropView(item) => format!("drop view {}", item.name),
      Self::ReplaceView(item, _) => format!("replace view {}", item.name),
      Self::CreateFunction(item) => format!("create function {}", item.key),
      Self::DropFunction(item) => format!("drop function {}", item.key),
      Self::ReplaceFunction(item, _) => format!("replace function {}", item.key),
      Self::CreateProcedure(item) => format!("create procedure {}", item.key),
      Self::DropProcedure(item) => format!("drop procedure {}", item.key),
      Self::ReplaceProcedure(item, _) => format!("replace procedure {}", item.key),
      Self::CreateTrigger(item) => format!("create trigger {}", item.name),
      Self::DropTrigger(item) => format!("drop trigger {}", item.name),
      Self::AlterTrigger(item, _) => format!("alter trigger {}", item.name),
      Self::CreatePolicy(item) => format!("create policy {}", item.name),
      Self::DropPolicy(item) => format!("drop policy {}", item.name),
      Self::AlterPolicy(item, _) => format!("alter policy {}", item.name),
      Self::CreateRole(item) => format!("create role {}", item.name),
      Self::DropRole(item) => format!("drop role {}", item.name),
      Self::AlterRole(item, _) => format!("alter role {}", item.name),
      Self::Grant(item) => format!("grant on {}", item.on),
      Self::Revoke(item) => format!("revoke on {}", item.on),
      Self::CreateDefaultPrivilege(item) => {
        format!("create default privilege in {}", item.in_schema)
      },
      Self::DropDefaultPrivilege(item) => {
        format!("drop default privilege in {}", item.in_schema)
      },
      Self::CreatePublication(item) => format!("create publication {}", item.name),
      Self::DropPublication(item) => format!("drop publication {}", item.name),
      Self::AlterPublication(item, _) => format!("alter publication {}", item.name),
      Self::CreateSubscription(item) => format!("create subscription {}", item.name),
      Self::DropSubscription(item) => format!("drop subscription {}", item.name),
      Self::AlterSubscription(item, _) => format!("alter subscription {}", item.name),
      Self::CreateStatistics(item) => format!("create statistics {}", item.name),
      Self::DropStatistics(item) => format!("drop statistics {}", item.name),
      Self::AlterStatistics(item, _) => format!("recreate statistics {}", item.name),
      Self::RawAppend(item) => format!("append raw block {}", item.name),
      Self::RawRemove(item) => format!("remove raw block {}", item.name),
    }
  }
}

fn drop_rank(change: &Change) -> usize {
  match change {
    Change::DropConstraint(_, _) | Change::DropPrimaryKey(_, _) => 0,
    Change::DropIndex(_) | Change::DropView(_) | Change::DropTrigger(_) | Change::DropPolicy(_) => 1,
    Change::DropColumn(_, _) | Change::DropPartition(_, _) => 2,
    Change::DropTable(_) => 3,
    Change::DropFunction(_) | Change::DropProcedure(_) => 4,
    Change::DropEnum(_)
    | Change::DropDomain(_)
    | Change::DropComposite(_)
    | Change::DropRange(_)
    | Change::DropCollation(_)
    | Change::DropSequence(_)
    | Change::DropExtension(_) => 5,
    Change::DropSchema(_) => 6,
    _ => 7,
  }
}

pub(super) fn grant_key(grant: &ir::Grant) -> String {
  let mut privileges = grant
    .privileges
    .iter()
    .map(|privilege| privilege.to_ascii_lowercase())
    .collect::<Vec<_>>();
  privileges.sort();
  let mut roles = grant.to.clone();
  roles.sort();
  format!(
    "{}|{}|{}",
    grant.on.to_ascii_lowercase(),
    roles.join(","),
    privileges.join(",")
  )
}

pub(super) fn default_privilege_key(privilege: &ir::DefaultPrivilege) -> String {
  let mut privileges = privilege
    .privileges
    .iter()
    .map(|item| item.to_ascii_lowercase())
    .collect::<Vec<_>>();
  privileges.sort();
  let mut roles = privilege.to.clone();
  roles.sort();
  format!(
    "{}|{}|{}|{}",
    privilege.in_schema,
    privilege.on_type.to_ascii_lowercase(),
    roles.join(","),
    privileges.join(",")
  )
}
