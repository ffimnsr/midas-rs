//! Deterministic ordering and summary for schema changes.

use serde::Serialize;

use super::diff::{
  self,
  Change,
};
use super::ir;

/// A deterministic set of ordered changes.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Plan {
  changes: Vec<Change>,
}

/// Machine-readable plan summary.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct PlanSummary {
  /// Total number of changes.
  pub total: usize,
  /// Changes that require `--accept-data-loss`.
  pub destructive: usize,
  /// Changes that cannot be reversed.
  pub irreversible: usize,
  /// Changes whose DOWN migration is lossy.
  pub lossy_down: usize,
  /// Per-phase change counts.
  pub phases: Vec<PhaseSummary>,
}

/// Change count for one phase.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct PhaseSummary {
  /// Phase name.
  pub phase: String,
  /// Number of changes.
  pub changes: usize,
}

impl Plan {
  /// Build a plan from unordered changes.
  pub fn new(mut changes: Vec<Change>) -> Self {
    changes.sort_by(|left, right| {
      left
        .meta()
        .phase
        .cmp(&right.meta().phase)
        .then_with(|| left.sort_key().cmp(&right.sort_key()))
    });
    Self { changes }
  }

  /// Compute a plan between two schemas.
  pub fn between(current: &ir::Schema, desired: &ir::Schema) -> Self {
    Self::new(diff::diff(current, desired))
  }

  /// Compute a plan, rejecting conflicting explicit renames.
  pub fn try_between(current: &ir::Schema, desired: &ir::Schema) -> crate::Result<Self> {
    diff::validate_renames(current, desired)?;
    Ok(Self::between(current, desired))
  }

  /// Ordered changes.
  pub fn changes(&self) -> &[Change] {
    &self.changes
  }

  /// Whether the plan contains no changes.
  pub fn is_empty(&self) -> bool {
    self.changes.is_empty()
  }

  /// Whether any change requires `--accept-data-loss`.
  pub fn requires_data_loss(&self) -> bool {
    self
      .changes
      .iter()
      .any(|change| change.meta().destructive || change.meta().irreversible)
  }

  /// Whether any change cannot be reversed.
  pub fn is_irreversible(&self) -> bool {
    self.changes.iter().any(|change| change.meta().irreversible)
  }

  /// Whether any index must be built concurrently.
  pub fn requires_no_transaction(&self) -> bool {
    self.changes.iter().any(|change| match change {
      Change::CreateIndex(index) => index.concurrent,
      _ => false,
    })
  }

  /// Summarize the plan.
  pub fn summary(&self) -> PlanSummary {
    let mut phases = Vec::new();
    for phase in [
      super::diff::Phase::Schemas,
      super::diff::Phase::Extensions,
      super::diff::Phase::Types,
      super::diff::Phase::Sequences,
      super::diff::Phase::Drops,
      super::diff::Phase::Tables,
      super::diff::Phase::Columns,
      super::diff::Phase::Constraints,
      super::diff::Phase::ForeignKeys,
      super::diff::Phase::Indexes,
      super::diff::Phase::Views,
      super::diff::Phase::Functions,
      super::diff::Phase::Triggers,
      super::diff::Phase::Policies,
      super::diff::Phase::Grants,
      super::diff::Phase::Raw,
    ] {
      let count = self
        .changes
        .iter()
        .filter(|change| change.meta().phase == phase)
        .count();
      if count > 0 {
        phases.push(PhaseSummary {
          phase: format!("{phase:?}").to_ascii_lowercase(),
          changes: count,
        });
      }
    }

    PlanSummary {
      total: self.changes.len(),
      destructive: self
        .changes
        .iter()
        .filter(|change| change.meta().destructive)
        .count(),
      irreversible: self
        .changes
        .iter()
        .filter(|change| change.meta().irreversible)
        .count(),
      lossy_down: self
        .changes
        .iter()
        .filter(|change| change.meta().lossy_down)
        .count(),
      phases,
    }
  }
}

#[cfg(test)]
mod tests {
  use super::*;
  use crate::schema::parse::parse_str;
  use crate::schema::resolve::resolve;

  fn schema(raw: &str) -> ir::Schema {
    resolve(parse_str(raw, std::path::Path::new("schema.toml")).expect("parse")).expect("resolve")
  }

  #[test]
  fn identical_schemas_produce_an_empty_plan() {
    let schema = schema(
      "version = 1\n[[table]]\nname = \"users\"\n[[table.column]]\nname = \"id\"\ntype = \"bigint\"\n",
    );
    assert!(Plan::between(&schema, &schema).is_empty());
  }

  #[test]
  fn foreign_keys_are_ordered_after_tables_and_dropped_before_them() {
    let current = schema(
      r#"
version = 1
[[table]]
name = "orgs"
primary_key = ["id"]
[[table.column]]
name = "id"
type = "bigint"
[[table]]
name = "users"
[[table.column]]
name = "org_id"
type = "bigint"
[[table.constraint]]
name = "users_org_fk"
type = "foreign_key"
columns = ["org_id"]
references = { table = "orgs", columns = ["id"] }
"#,
    );
    let desired = schema(
      r#"
version = 1
[[table]]
name = "orgs"
primary_key = ["id"]
[[table.column]]
name = "id"
type = "bigint"
[[table]]
name = "users"
[[table.column]]
name = "org_id"
type = "bigint"
"#,
    );
    let plan = Plan::between(&current, &desired);
    let drops = plan
      .changes()
      .iter()
      .filter(|change| matches!(change, Change::DropConstraint(_, _)))
      .collect::<Vec<_>>();
    assert_eq!(drops.len(), 1);
    assert_eq!(drops[0].meta().phase, super::super::diff::Phase::Drops);

    let plan = Plan::between(&ir::Schema::default(), &current);
    let table_index = plan
      .changes()
      .iter()
      .position(|change| matches!(change, Change::CreateTable(_)))
      .expect("table create");
    let fk_index = plan
      .changes()
      .iter()
      .position(|change| matches!(change, Change::AddConstraint(_, constraint) if matches!(constraint.kind, ir::ConstraintType::ForeignKey)))
      .expect("fk create");
    assert!(table_index < fk_index);
  }

  #[test]
  fn cyclic_foreign_keys_sort_deterministically() {
    let desired = schema(
      r#"
version = 1
[[table]]
name = "a"
primary_key = ["id"]
[[table.column]]
name = "id"
type = "bigint"
[[table.column]]
name = "b_id"
type = "bigint"
[[table.constraint]]
name = "a_b_fk"
type = "foreign_key"
columns = ["b_id"]
references = { table = "b", columns = ["id"] }
[[table]]
name = "b"
primary_key = ["id"]
[[table.column]]
name = "id"
type = "bigint"
[[table.column]]
name = "a_id"
type = "bigint"
[[table.constraint]]
name = "b_a_fk"
type = "foreign_key"
columns = ["a_id"]
references = { table = "a", columns = ["id"] }
"#,
    );
    let empty = ir::Schema::default();
    let first = Plan::between(&empty, &desired);
    let second = Plan::between(&empty, &desired);
    assert_eq!(first, second);
    assert!(first.changes().iter().any(|change| matches!(
      change,
      Change::AddConstraint(_, constraint)
        if matches!(constraint.kind, ir::ConstraintType::ForeignKey)
    )));
  }
}
