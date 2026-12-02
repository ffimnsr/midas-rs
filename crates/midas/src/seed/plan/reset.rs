//! Reset preflight: prove deletes are safe without `CASCADE`.

use std::collections::BTreeSet;

use super::{
  find_cycle,
  Selected,
};
use crate::seed::schema::SeedSchema;
use crate::{
  Error,
  Result,
};

/// Ensure selected tables can be cleared in child-first order.
pub(crate) fn preflight_reset(
  schema: &SeedSchema,
  selected: &[Selected<'_>],
  order: &[String],
) -> Result<()> {
  let selected_names: BTreeSet<String> = selected
    .iter()
    .map(|selected| selected.table.qualified())
    .collect();

  for table in schema.tables.values() {
    if selected_names.contains(&table.qualified()) {
      continue;
    }
    for foreign_key in &table.foreign_keys {
      if selected_names.contains(&foreign_key.target.qualified()) {
        return Err(Error::seed(format!(
          "cannot reset `{}`: unselected table `{}` references it through foreign key `{}`",
          foreign_key.target.qualified(),
          table.qualified(),
          foreign_key.name
        )));
      }
    }
  }

  // Cycles among selected tables are only deletable when every edge clears its
  // reference on delete.
  let names: BTreeSet<String> = order.iter().cloned().collect();
  let mut edges: Vec<super::Edge> = Vec::new();
  for selected in selected {
    let child = selected.table.qualified();
    for foreign_key in &selected.table.foreign_keys {
      let parent = foreign_key.target.qualified();
      if parent != child && names.contains(&parent) {
        edges.push(super::Edge {
          child: child.clone(),
          parent,
          foreign_key: foreign_key.name.clone(),
        });
      }
    }
  }
  if let Some(cycle) = find_cycle(&names, &edges) {
    for edge in &cycle {
      let selected = selected
        .iter()
        .find(|selected| selected.table.qualified() == edge.child)
        .ok_or_else(|| Error::seed(format!("reset cycle references unknown table `{}`", edge.child)))?;
      let foreign_key = selected
        .table
        .foreign_keys
        .iter()
        .find(|foreign_key| foreign_key.name == edge.foreign_key)
        .ok_or_else(|| {
          Error::seed(format!(
            "reset cycle references unknown constraint `{}`",
            edge.foreign_key
          ))
        })?;
      if !foreign_key.clears_on_delete() {
        return Err(Error::seed(format!(
          "cannot reset tables in a foreign-key cycle: `{}` foreign key `{}` does not use `on delete set null`",
          selected.table.qualified(),
          foreign_key.name
        )));
      }
    }
  }

  Ok(())
}
