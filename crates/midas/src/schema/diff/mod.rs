//! Desired-state diffing between two resolved schemas.

use super::ir;

/// Ordering phase for a planned change.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Phase {
  /// Schemas.
  Schemas,
  /// Extensions.
  Extensions,
  /// Collations and user-defined types.
  Types,
  /// Sequences.
  Sequences,
  /// Drops of dependent objects, before tables are touched.
  Drops,
  /// Tables.
  Tables,
  /// Columns.
  Columns,
  /// Primary, unique, and check constraints.
  Constraints,
  /// Foreign keys.
  ForeignKeys,
  /// Indexes.
  Indexes,
  /// Views.
  Views,
  /// Functions and procedures.
  Functions,
  /// Triggers.
  Triggers,
  /// Policies.
  Policies,
  /// Grants and default privileges.
  Grants,
  /// Raw blocks.
  Raw,
}

/// Metadata attributed to every change.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ChangeMeta {
  /// Apply phase.
  pub phase: Phase,
  /// Requires `--accept-data-loss`.
  pub destructive: bool,
  /// Cannot be reversed.
  pub irreversible: bool,
  /// The DOWN migration loses changes made after the UP migration.
  pub lossy_down: bool,
}

pub mod changes;
mod objects;

pub use changes::Change;

pub(crate) use self::objects::validate_renames;

use self::objects::{
  diff_collations,
  diff_composites,
  diff_domains,
  diff_enums,
  diff_extensions,
  diff_functions,
  diff_grants,
  diff_policies,
  diff_procedures,
  diff_publications,
  diff_ranges,
  diff_raw,
  diff_roles,
  diff_schemas,
  diff_sequences,
  diff_statistics,
  diff_subscriptions,
  diff_tables,
  diff_triggers,
  diff_views,
};

pub fn diff(current: &ir::Schema, desired: &ir::Schema) -> Vec<Change> {
  let mut changes = Vec::new();
  diff_schemas(current, desired, &mut changes);
  diff_extensions(current, desired, &mut changes);
  diff_enums(current, desired, &mut changes);
  diff_domains(current, desired, &mut changes);
  diff_composites(current, desired, &mut changes);
  diff_ranges(current, desired, &mut changes);
  diff_collations(current, desired, &mut changes);
  diff_sequences(current, desired, &mut changes);
  diff_tables(current, desired, &mut changes);
  diff_views(current, desired, &mut changes);
  diff_functions(current, desired, &mut changes);
  diff_procedures(current, desired, &mut changes);
  diff_triggers(current, desired, &mut changes);
  diff_policies(current, desired, &mut changes);
  diff_roles(current, desired, &mut changes);
  diff_grants(current, desired, &mut changes);
  diff_publications(current, desired, &mut changes);
  diff_subscriptions(current, desired, &mut changes);
  diff_statistics(current, desired, &mut changes);
  diff_raw(current, desired, &mut changes);
  changes
}
