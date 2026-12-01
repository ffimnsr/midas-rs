//! Object-by-object diffing.

use std::collections::{
  BTreeMap,
  BTreeSet,
};

use super::changes::{
  default_privilege_key,
  grant_key,
};
use super::Change;
use crate::schema::ir;
use crate::schema::ir::QualifiedName;
use crate::{
  Error,
  Result,
};

pub(super) fn diff_schemas(current: &ir::Schema, desired: &ir::Schema, changes: &mut Vec<Change>) {
  for (name, item) in &desired.schemas {
    if name == "public" || name == "midas" {
      continue;
    }
    match current.schemas.get(name) {
      None => changes.push(Change::CreateSchema(item.clone())),
      Some(before) if before != item => changes.push(Change::AlterSchema(before.clone(), item.clone())),
      Some(_) => {},
    }
  }
  for (name, item) in &current.schemas {
    if name == "public" || name == "midas" {
      continue;
    }
    if !desired.schemas.contains_key(name) {
      changes.push(Change::DropSchema(item.clone()));
    }
  }
}

pub(super) fn diff_extensions(current: &ir::Schema, desired: &ir::Schema, changes: &mut Vec<Change>) {
  for (name, item) in &desired.extensions {
    match current.extensions.get(name) {
      None => changes.push(Change::CreateExtension(item.clone())),
      Some(before) if !extension_equal(before, item) => {
        changes.push(Change::AlterExtension(before.clone(), item.clone()))
      },
      Some(_) => {},
    }
  }
  for (name, item) in &current.extensions {
    if !desired.extensions.contains_key(name) {
      changes.push(Change::DropExtension(item.clone()));
    }
  }
}

pub(super) fn diff_enums(current: &ir::Schema, desired: &ir::Schema, changes: &mut Vec<Change>) {
  for (name, item) in &desired.enums {
    match current.enums.get(name) {
      None => changes.push(Change::CreateEnum(item.clone())),
      Some(before) if before == item => {},
      Some(before) => diff_enum(before, item, changes),
    }
  }
  for (name, item) in &current.enums {
    if !desired.enums.contains_key(name) {
      changes.push(Change::DropEnum(item.clone()));
    }
  }
}

fn diff_enum(before: &ir::EnumType, after: &ir::EnumType, changes: &mut Vec<Change>) {
  if before.on_remove_value != after.on_remove_value {
    changes.push(Change::AlterEnum(before.clone(), after.clone()));
  }

  let mut cursor = 0;
  let mut additions = Vec::new();
  for value in &after.values {
    if before.values.get(cursor) == Some(value) {
      cursor += 1;
    } else if before.values.contains(value) {
      // Reordering existing values is not expressible with `alter type`.
      changes.push(Change::RecreateEnum(before.clone(), after.clone()));
      return;
    } else {
      additions.push(value.clone());
    }
  }
  if cursor != before.values.len() {
    changes.push(Change::RecreateEnum(before.clone(), after.clone()));
    return;
  }

  for value in additions {
    let index = after
      .values
      .iter()
      .position(|candidate| candidate == &value)
      .unwrap_or(0);
    let after_value = index
      .checked_sub(1)
      .and_then(|index| after.values.get(index))
      .cloned();
    changes.push(Change::AddEnumValue {
      enumeration: after.clone(),
      value,
      after: after_value,
    });
  }
  if before.comment != after.comment {
    changes.push(Change::AlterEnum(before.clone(), after.clone()));
  }
}

pub(super) fn diff_domains(current: &ir::Schema, desired: &ir::Schema, changes: &mut Vec<Change>) {
  for (name, item) in &desired.domains {
    match current.domains.get(name) {
      None => changes.push(Change::CreateDomain(item.clone())),
      Some(before) if before != item => changes.push(Change::AlterDomain(before.clone(), item.clone())),
      Some(_) => {},
    }
  }
  for (name, item) in &current.domains {
    if !desired.domains.contains_key(name) {
      changes.push(Change::DropDomain(item.clone()));
    }
  }
}

pub(super) fn diff_composites(current: &ir::Schema, desired: &ir::Schema, changes: &mut Vec<Change>) {
  for (name, item) in &desired.composites {
    match current.composites.get(name) {
      None => changes.push(Change::CreateComposite(item.clone())),
      Some(before) if before != item => changes.push(Change::AlterComposite(before.clone(), item.clone())),
      Some(_) => {},
    }
  }
  for (name, item) in &current.composites {
    if !desired.composites.contains_key(name) {
      changes.push(Change::DropComposite(item.clone()));
    }
  }
}

pub(super) fn diff_ranges(current: &ir::Schema, desired: &ir::Schema, changes: &mut Vec<Change>) {
  for (name, item) in &desired.ranges {
    match current.ranges.get(name) {
      None => changes.push(Change::CreateRange(item.clone())),
      Some(before) if before != item => changes.push(Change::AlterRange(before.clone(), item.clone())),
      Some(_) => {},
    }
  }
  for (name, item) in &current.ranges {
    if !desired.ranges.contains_key(name) {
      changes.push(Change::DropRange(item.clone()));
    }
  }
}

pub(super) fn diff_collations(current: &ir::Schema, desired: &ir::Schema, changes: &mut Vec<Change>) {
  for (name, item) in &desired.collations {
    match current.collations.get(name) {
      None => changes.push(Change::CreateCollation(item.clone())),
      Some(before) if before != item => changes.push(Change::AlterCollation(before.clone(), item.clone())),
      Some(_) => {},
    }
  }
  for (name, item) in &current.collations {
    if !desired.collations.contains_key(name) {
      changes.push(Change::DropCollation(item.clone()));
    }
  }
}

pub(super) fn diff_sequences(current: &ir::Schema, desired: &ir::Schema, changes: &mut Vec<Change>) {
  for (name, item) in &desired.sequences {
    match current.sequences.get(name) {
      None => changes.push(Change::CreateSequence(item.clone())),
      Some(before) if before != item => changes.push(Change::AlterSequence(before.clone(), item.clone())),
      Some(_) => {},
    }
  }
  for (name, item) in &current.sequences {
    if !desired.sequences.contains_key(name) {
      changes.push(Change::DropSequence(item.clone()));
    }
  }
}

pub(super) fn diff_views(current: &ir::Schema, desired: &ir::Schema, changes: &mut Vec<Change>) {
  for (name, item) in &desired.views {
    match current.views.get(name) {
      None => changes.push(Change::CreateView(item.clone())),
      Some(before) if before != item => changes.push(Change::ReplaceView(before.clone(), item.clone())),
      Some(_) => {},
    }
  }
  for (name, item) in &current.views {
    if !desired.views.contains_key(name) {
      changes.push(Change::DropView(item.clone()));
    }
  }
}

pub(super) fn diff_functions(current: &ir::Schema, desired: &ir::Schema, changes: &mut Vec<Change>) {
  for (key, item) in &desired.functions {
    match current.functions.get(key) {
      None => changes.push(Change::CreateFunction(item.clone())),
      Some(before) if !function_equal(before, item) => {
        changes.push(Change::ReplaceFunction(before.clone(), item.clone()))
      },
      Some(_) => {},
    }
  }
  for (key, item) in &current.functions {
    if !desired.functions.contains_key(key) {
      changes.push(Change::DropFunction(item.clone()));
    }
  }
}

pub(super) fn diff_procedures(current: &ir::Schema, desired: &ir::Schema, changes: &mut Vec<Change>) {
  for (key, item) in &desired.procedures {
    match current.procedures.get(key) {
      None => changes.push(Change::CreateProcedure(item.clone())),
      Some(before) if before != item => changes.push(Change::ReplaceProcedure(before.clone(), item.clone())),
      Some(_) => {},
    }
  }
  for (key, item) in &current.procedures {
    if !desired.procedures.contains_key(key) {
      changes.push(Change::DropProcedure(item.clone()));
    }
  }
}

pub(super) fn diff_triggers(current: &ir::Schema, desired: &ir::Schema, changes: &mut Vec<Change>) {
  for (name, item) in &desired.triggers {
    match current.triggers.get(name) {
      None => changes.push(Change::CreateTrigger(item.clone())),
      Some(before) if !trigger_equal(before, item) => {
        changes.push(Change::AlterTrigger(before.clone(), item.clone()))
      },
      Some(_) => {},
    }
  }
  for (name, item) in &current.triggers {
    if !desired.triggers.contains_key(name) {
      changes.push(Change::DropTrigger(item.clone()));
    }
  }
}

pub(super) fn diff_policies(current: &ir::Schema, desired: &ir::Schema, changes: &mut Vec<Change>) {
  for (name, item) in &desired.policies {
    match current.policies.get(name) {
      None => changes.push(Change::CreatePolicy(item.clone())),
      Some(before) if before != item => changes.push(Change::AlterPolicy(before.clone(), item.clone())),
      Some(_) => {},
    }
  }
  for (name, item) in &current.policies {
    if !desired.policies.contains_key(name) {
      changes.push(Change::DropPolicy(item.clone()));
    }
  }
}

pub(super) fn diff_roles(current: &ir::Schema, desired: &ir::Schema, changes: &mut Vec<Change>) {
  for (name, item) in &desired.roles {
    match current.roles.get(name) {
      None => changes.push(Change::CreateRole(item.clone())),
      Some(before) if before != item => changes.push(Change::AlterRole(before.clone(), item.clone())),
      Some(_) => {},
    }
  }
  for (name, item) in &current.roles {
    if !desired.roles.contains_key(name) {
      changes.push(Change::DropRole(item.clone()));
    }
  }
}

pub(super) fn diff_grants(current: &ir::Schema, desired: &ir::Schema, changes: &mut Vec<Change>) {
  let current_grants = current
    .grants
    .iter()
    .map(|grant| (grant_key(grant), grant))
    .collect::<BTreeMap<_, _>>();
  let desired_grants = desired
    .grants
    .iter()
    .map(|grant| (grant_key(grant), grant))
    .collect::<BTreeMap<_, _>>();
  for (key, grant) in &desired_grants {
    if !current_grants.contains_key(key) {
      changes.push(Change::Grant((*grant).clone()));
    }
  }
  for (key, grant) in &current_grants {
    if !desired_grants.contains_key(key) {
      changes.push(Change::Revoke((*grant).clone()));
    }
  }

  let current_privileges = current
    .default_privileges
    .iter()
    .map(|privilege| (default_privilege_key(privilege), privilege))
    .collect::<BTreeMap<_, _>>();
  let desired_privileges = desired
    .default_privileges
    .iter()
    .map(|privilege| (default_privilege_key(privilege), privilege))
    .collect::<BTreeMap<_, _>>();
  for (key, privilege) in &desired_privileges {
    if !current_privileges.contains_key(key) {
      changes.push(Change::CreateDefaultPrivilege((*privilege).clone()));
    }
  }
  for (key, privilege) in &current_privileges {
    if !desired_privileges.contains_key(key) {
      changes.push(Change::DropDefaultPrivilege((*privilege).clone()));
    }
  }
}

pub(super) fn diff_publications(current: &ir::Schema, desired: &ir::Schema, changes: &mut Vec<Change>) {
  for (name, item) in &desired.publications {
    match current.publications.get(name) {
      None => changes.push(Change::CreatePublication(item.clone())),
      Some(before) if before != item => changes.push(Change::AlterPublication(before.clone(), item.clone())),
      Some(_) => {},
    }
  }
  for (name, item) in &current.publications {
    if !desired.publications.contains_key(name) {
      changes.push(Change::DropPublication(item.clone()));
    }
  }
}

pub(super) fn diff_subscriptions(current: &ir::Schema, desired: &ir::Schema, changes: &mut Vec<Change>) {
  for (name, item) in &desired.subscriptions {
    match current.subscriptions.get(name) {
      None => changes.push(Change::CreateSubscription(item.clone())),
      Some(before) if before != item => changes.push(Change::AlterSubscription(before.clone(), item.clone())),
      Some(_) => {},
    }
  }
  for (name, item) in &current.subscriptions {
    if !desired.subscriptions.contains_key(name) {
      changes.push(Change::DropSubscription(item.clone()));
    }
  }
}

pub(super) fn diff_statistics(current: &ir::Schema, desired: &ir::Schema, changes: &mut Vec<Change>) {
  for (name, item) in &desired.statistics {
    match current.statistics.get(name) {
      None => changes.push(Change::CreateStatistics(item.clone())),
      Some(before) if before != item => changes.push(Change::AlterStatistics(before.clone(), item.clone())),
      Some(_) => {},
    }
  }
  for (name, item) in &current.statistics {
    if !desired.statistics.contains_key(name) {
      changes.push(Change::DropStatistics(item.clone()));
    }
  }
}

pub(super) fn diff_raw(current: &ir::Schema, desired: &ir::Schema, changes: &mut Vec<Change>) {
  let current_raw = current
    .raw
    .iter()
    .map(|raw| (raw.name.clone(), raw))
    .collect::<BTreeMap<_, _>>();
  let desired_raw = desired
    .raw
    .iter()
    .map(|raw| (raw.name.clone(), raw))
    .collect::<BTreeMap<_, _>>();
  for (name, raw) in &desired_raw {
    match current_raw.get(name) {
      None => changes.push(Change::RawAppend((*raw).clone())),
      Some(before) if *before != *raw => {
        changes.push(Change::RawRemove((*before).clone()));
        changes.push(Change::RawAppend((*raw).clone()));
      },
      Some(_) => {},
    }
  }
  for (name, raw) in &current_raw {
    if !desired_raw.contains_key(name) {
      changes.push(Change::RawRemove((*raw).clone()));
    }
  }
}

pub(super) fn diff_tables(current: &ir::Schema, desired: &ir::Schema, changes: &mut Vec<Change>) {
  let mut matched = BTreeSet::new();
  for (name, table) in &desired.tables {
    let existing = match current.tables.get(name) {
      Some(existing) => Some((name.clone(), existing)),
      None => match table.was.as_deref() {
        Some(was) => current.tables.iter().find_map(|(current_name, current_table)| {
          (current_name.schema == name.schema && current_name.name == was && !matched.contains(current_name))
            .then_some((current_name.clone(), current_table))
        }),
        None => None,
      },
    };

    match existing {
      Some((current_name, before)) => {
        matched.insert(current_name.clone());
        if current_name != *name {
          changes.push(Change::RenameTable {
            table: table.clone(),
            from: current_name.clone(),
          });
        }
        diff_table(changes, before, table, name);
      },
      None => create_table(changes, table, name),
    }
  }

  for (name, table) in &current.tables {
    if !matched.contains(name) {
      changes.push(Change::DropTable(table.clone()));
    }
  }
}

fn create_table(changes: &mut Vec<Change>, table: &ir::Table, name: &QualifiedName) {
  let mut created = table.clone();
  created.was = None;
  created.indexes.clear();
  let foreign_keys = created
    .constraints
    .iter()
    .filter(|constraint| matches!(constraint.kind, ir::ConstraintType::ForeignKey))
    .cloned()
    .collect::<Vec<_>>();
  created
    .constraints
    .retain(|constraint| !matches!(constraint.kind, ir::ConstraintType::ForeignKey));
  changes.push(Change::CreateTable(created));
  for foreign_key in foreign_keys {
    changes.push(Change::AddConstraint(name.clone(), foreign_key));
  }
  for index in &table.indexes {
    changes.push(Change::CreateIndex(index.clone()));
  }
}

fn diff_table(changes: &mut Vec<Change>, before: &ir::Table, after: &ir::Table, name: &QualifiedName) {
  if before.partition_by != after.partition_by {
    changes.push(Change::DropTable(before.clone()));
    create_table(changes, after, name);
    return;
  }

  let mut before_settings = before.clone();
  before_settings.columns.clear();
  before_settings.constraints.clear();
  before_settings.indexes.clear();
  before_settings.partitions.clear();
  before_settings.was = None;
  before_settings.partition_by = None;
  let mut after_settings = after.clone();
  after_settings.columns.clear();
  after_settings.constraints.clear();
  after_settings.indexes.clear();
  after_settings.partitions.clear();
  after_settings.was = None;
  after_settings.partition_by = None;
  for settings in [&mut before_settings, &mut after_settings] {
    if settings.replica_identity.as_deref() == Some("default") {
      settings.replica_identity = None;
    }
    if settings.access_method.as_deref() == Some("heap") {
      settings.access_method = None;
    }
  }
  if after_settings.comment.is_none() {
    before_settings.comment = None;
  }
  if after_settings.tablespace.is_none() {
    before_settings.tablespace = None;
  }
  if after_settings.options.is_empty() {
    before_settings.options.clear();
  }
  if before_settings != after_settings {
    changes.push(Change::AlterTable(before.clone(), after.clone()));
  }

  diff_columns(changes, before, after, name);

  if before.primary_key != after.primary_key {
    match &after.primary_key {
      Some(columns) => changes.push(Change::SetPrimaryKey(
        name.clone(),
        before.primary_key.clone(),
        columns.clone(),
      )),
      None => {
        if let Some(columns) = &before.primary_key {
          changes.push(Change::DropPrimaryKey(name.clone(), columns.clone()));
        }
      },
    }
  }

  let before_constraints = before
    .constraints
    .iter()
    .map(|constraint| (constraint.name.clone(), constraint))
    .collect::<BTreeMap<_, _>>();
  let after_constraints = after
    .constraints
    .iter()
    .map(|constraint| (constraint.name.clone(), constraint))
    .collect::<BTreeMap<_, _>>();
  for (constraint_name, constraint) in &after_constraints {
    match before_constraints.get(constraint_name) {
      None => changes.push(Change::AddConstraint(name.clone(), (*constraint).clone())),
      Some(existing) if !constraint_equal(existing, constraint) => {
        changes.push(Change::DropConstraint(name.clone(), (*existing).clone()));
        changes.push(Change::AddConstraint(name.clone(), (*constraint).clone()));
      },
      Some(_) => {},
    }
  }
  for (constraint_name, constraint) in &before_constraints {
    if !after_constraints.contains_key(constraint_name) {
      changes.push(Change::DropConstraint(name.clone(), (*constraint).clone()));
    }
  }

  let before_indexes = before
    .indexes
    .iter()
    .map(|index| (index.name.clone(), index))
    .collect::<BTreeMap<_, _>>();
  let after_indexes = after
    .indexes
    .iter()
    .map(|index| (index.name.clone(), index))
    .collect::<BTreeMap<_, _>>();
  for (index_name, index) in &after_indexes {
    match before_indexes.get(index_name) {
      None => changes.push(Change::CreateIndex((*index).clone())),
      Some(existing) if !index_equal(existing, index) => {
        changes.push(Change::DropIndex((*existing).clone()));
        changes.push(Change::CreateIndex((*index).clone()));
      },
      Some(_) => {},
    }
  }
  for (index_name, index) in &before_indexes {
    if !after_indexes.contains_key(index_name) {
      changes.push(Change::DropIndex((*index).clone()));
    }
  }

  let before_partitions = before
    .partitions
    .iter()
    .map(|partition| (partition.name.clone(), partition))
    .collect::<BTreeMap<_, _>>();
  let after_partitions = after
    .partitions
    .iter()
    .map(|partition| (partition.name.clone(), partition))
    .collect::<BTreeMap<_, _>>();
  for (partition_name, partition) in &after_partitions {
    match before_partitions.get(partition_name) {
      None => changes.push(Change::CreatePartition(after.clone(), (*partition).clone())),
      Some(existing) if *existing != *partition => {
        changes.push(Change::DropPartition(before.clone(), (*existing).clone()));
        changes.push(Change::CreatePartition(after.clone(), (*partition).clone()));
      },
      Some(_) => {},
    }
  }
  for (partition_name, partition) in &before_partitions {
    if !after_partitions.contains_key(partition_name) {
      changes.push(Change::DropPartition(before.clone(), (*partition).clone()));
    }
  }
}

fn diff_columns(changes: &mut Vec<Change>, before: &ir::Table, after: &ir::Table, name: &QualifiedName) {
  let mut matched = BTreeSet::new();
  for (column_name, column) in &after.columns {
    let existing = match before.columns.get(column_name) {
      Some(existing) => Some((column_name.clone(), existing)),
      None => match column.was.as_deref() {
        Some(was) => before.columns.iter().find_map(|(current_name, current_column)| {
          (current_name == was && !matched.contains(current_name))
            .then_some((current_name.clone(), current_column))
        }),
        None => None,
      },
    };

    match existing {
      Some((current_name, existing)) => {
        matched.insert(current_name.clone());
        if current_name != *column_name {
          changes.push(Change::RenameColumn {
            table: name.clone(),
            from: current_name,
            column: column.clone(),
          });
        }
        if column_changed(existing, column) {
          changes.push(Change::AlterColumn(
            name.clone(),
            existing.clone(),
            column.clone(),
          ));
        }
      },
      None => changes.push(Change::AddColumn(name.clone(), column.clone())),
    }
  }

  for (column_name, column) in &before.columns {
    if !matched.contains(column_name) {
      changes.push(Change::DropColumn(name.clone(), column.clone()));
    }
  }
}

fn column_changed(before: &ir::Column, after: &ir::Column) -> bool {
  let mut before = before.clone();
  let mut after = after.clone();
  for column in [&mut before, &mut after] {
    column.name.clear();
    column.was = None;
    column.using = None;
    column.default = column.default.as_ref().map(normalize_default);
    column.generated = column.generated.as_ref().map(|generated| ir::Generated {
      expr: crate::schema::expr::SqlExpr::statement(sql_key(generated.expr.as_str())),
      stored: generated.stored,
    });
    if column.storage.is_some() && column.storage.as_deref() == Some("extended") {
      column.storage = None;
    }
    if column.storage.is_some() && column.storage.as_deref() == Some("plain") {
      column.storage = None;
    }
    if column.compression.is_some() && column.compression.as_deref() == Some("pglz") {
      column.compression = None;
    }
    column.identity = column.identity.as_ref().map(|identity| ir::Identity {
      always: identity.always,
      start: None,
      increment: None,
      min_value: None,
      max_value: None,
      cache: None,
      cycle: identity.cycle,
    });
  }
  before != after
}

fn extension_equal(before: &ir::Extension, after: &ir::Extension) -> bool {
  before.name == after.name
    && after
      .schema
      .as_ref()
      .is_none_or(|schema| before.schema.as_ref() == Some(schema))
    && after.comment.is_none()
    && match &after.version {
      Some(version) => before.version.as_ref() == Some(version),
      None => true,
    }
}

fn constraint_equal(before: &ir::Constraint, after: &ir::Constraint) -> bool {
  let mut before = before.clone();
  let mut after = after.clone();
  for constraint in [&mut before, &mut after] {
    if matches!(constraint.kind, ir::ConstraintType::Check) {
      constraint.columns.clear();
    }
    constraint.expr = constraint
      .expr
      .as_ref()
      .map(|expr| crate::schema::expr::SqlExpr::statement(sql_key(expr.as_str())));
    constraint.where_clause = constraint
      .where_clause
      .as_ref()
      .map(|expr| crate::schema::expr::SqlExpr::statement(sql_key(expr.as_str())));
  }
  before == after
}

fn index_equal(before: &ir::Index, after: &ir::Index) -> bool {
  let mut before = before.clone();
  let mut after = after.clone();
  for index in [&mut before, &mut after] {
    if index.method.is_some() && index.method.as_deref() == Some("btree") {
      index.method = None;
    }
    index.where_clause = index
      .where_clause
      .as_ref()
      .map(|expr| crate::schema::expr::SqlExpr::statement(sql_key(expr.as_str())));
    for element in &mut index.columns {
      element.expr = element
        .expr
        .as_ref()
        .map(|expr| crate::schema::expr::SqlExpr::statement(sql_key(expr.as_str())));
      if element.nulls.is_none() {
        element.nulls = Some(
          if element.order.as_deref() == Some("desc") {
            "first"
          } else {
            "last"
          }
          .to_string(),
        );
      }
      element.order = element.order.as_ref().map(|order| order.to_ascii_lowercase());
    }
  }
  before == after
}

fn normalize_default(value: &ir::DefaultValue) -> ir::DefaultValue {
  match value {
    ir::DefaultValue::Expr(expr) => {
      ir::DefaultValue::Expr(crate::schema::expr::SqlExpr::statement(sql_key(expr.as_str())))
    },
    ir::DefaultValue::String(value) => ir::DefaultValue::Expr(crate::schema::expr::SqlExpr::statement(
      sql_key(&format!("'{value}'")),
    )),
    ir::DefaultValue::Array(values) => {
      ir::DefaultValue::Array(values.iter().map(normalize_default).collect())
    },
    other => other.clone(),
  }
}

fn sql_key(sql: &str) -> String {
  let mut text = String::new();
  let mut chars = sql.chars().peekable();
  while let Some(character) = chars.next() {
    if character == ':' && chars.peek() == Some(&':') {
      chars.next();
      while let Some(next) = chars.peek() {
        if next.is_ascii_alphanumeric() || matches!(next, '_' | '.' | '[' | ']' | '(' | ')' | ' ') {
          chars.next();
        } else {
          break;
        }
      }
      continue;
    }
    if character.is_ascii_alphanumeric() || character == '\'' {
      text.push(character.to_ascii_lowercase());
    }
  }
  text
}

/// Reject explicit renames that collide with an existing object.
pub(crate) fn validate_renames(current: &ir::Schema, desired: &ir::Schema) -> Result<()> {
  for (name, table) in &desired.tables {
    let Some(was) = table.was.as_deref() else {
      continue;
    };
    if was == name.name {
      continue;
    }
    let previous = QualifiedName::new(name.schema.clone(), was);
    if current.tables.contains_key(name) && current.tables.contains_key(&previous) {
      return Err(Error::Schema(format!(
        "rename conflict: table `{}` cannot be renamed from `{was}` because both names already exist",
        name
      )));
    }
    let Some(before) = current.tables.get(name).or_else(|| current.tables.get(&previous)) else {
      continue;
    };
    for (column_name, column) in &table.columns {
      let Some(column_was) = column.was.as_deref() else {
        continue;
      };
      if column_was == column_name {
        continue;
      }
      if before.columns.contains_key(column_name) && before.columns.contains_key(column_was) {
        return Err(Error::Schema(format!(
          "rename conflict: column `{}.{column_name}` cannot be renamed from `{column_was}` because both names already exist",
          name
        )));
      }
    }
  }
  Ok(())
}

fn function_equal(before: &ir::Function, after: &ir::Function) -> bool {
  let clear_parallel = after.parallel.is_none();
  let clear_set = after.set.is_empty();
  let clear_security = after.security.is_none();
  let mut before = before.clone();
  let mut after = after.clone();
  for function in [&mut before, &mut after] {
    function.body = crate::schema::expr::SqlExpr::statement(sql_key(function.body.as_str()));
    function.cost = None;
    function.rows = None;
    function.comment = None;
    for argument in &mut function.args {
      argument.name = None;
    }
    if clear_parallel {
      function.parallel = None;
    }
    if clear_set {
      function.set.clear();
    }
    if clear_security {
      function.security = None;
    }
  }
  before == after
}

fn trigger_equal(before: &ir::Trigger, after: &ir::Trigger) -> bool {
  let mut before = before.clone();
  let mut after = after.clone();
  for trigger in [&mut before, &mut after] {
    trigger.when_clause = None;
    trigger.comment = None;
  }
  if after.execute.function.schema.is_none() {
    before.execute.function = ir::QualifiedName::new(None, before.execute.function.name.clone());
    after.execute.function = ir::QualifiedName::new(None, after.execute.function.name.clone());
  }
  before == after
}
