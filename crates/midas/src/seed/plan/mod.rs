//! Deterministic seed planning: table order, row generation, keys, and reset.
//!
//! The planner is split into focused submodules so every file stays small:
//! `existing` loads live facts, `generated` synthesizes rows, `explicit`
//! validates row literals, and `reset` proves deletes are safe.

mod existing;
mod explicit;
mod generated;
mod reset;

pub(crate) use existing::load_existing;
use reset::preflight_reset;

use std::collections::{
  BTreeMap,
  BTreeSet,
};

use indexmap::IndexMap;

use crate::seed::config::{
  SeedEntry,
  SeedFile,
  SeedSettings,
};
use crate::seed::schema::{
  SeedForeignKey,
  SeedSchema,
  SeedTable,
  SeedTableName,
};
use crate::seed::value::SeedValue;
use crate::{
  Error,
  Result,
};

/// How a planned table produces rows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RowMode {
  /// Explicit rows from `seed.toml`.
  Rows,
  /// Generated rows.
  Generated,
}

impl RowMode {
  /// JSON summary spelling.
  pub fn as_str(self) -> &'static str {
    match self {
      Self::Rows => "rows",
      Self::Generated => "generated",
    }
  }
}

/// One planned row.
#[derive(Debug, Clone, PartialEq)]
pub struct PlannedRow {
  /// Values keyed by column, in table column order.
  pub values: IndexMap<String, SeedValue>,
  /// Columns omitted so defaults or identity can supply them.
  pub omitted: Vec<String>,
}

/// One planned table.
#[derive(Debug, Clone, PartialEq)]
pub struct PlannedTable {
  /// Table name.
  pub name: SeedTableName,
  /// Row mode.
  pub mode: RowMode,
  /// Planned rows in insertion order.
  pub rows: Vec<PlannedRow>,
  /// Identity columns inserted explicitly.
  pub identity_columns: Vec<String>,
  /// SQLite autoincrement columns inserted explicitly.
  pub autoincrement_columns: Vec<String>,
  /// Maximum inserted value per identity column.
  pub identity_max: BTreeMap<String, i64>,
}

/// A complete deterministic seed plan.
#[derive(Debug, Clone, PartialEq)]
pub struct SeedPlan {
  /// Tables in parent-first insertion order.
  pub tables: Vec<PlannedTable>,
  /// Tables to clear in child-first order when resetting.
  pub reset: Vec<SeedTableName>,
  /// Tables skipped because `setup` found existing rows.
  pub skipped: Vec<SeedTableName>,
  /// Total planned rows.
  pub total_rows: u64,
  /// Non-fatal planning warnings.
  pub warnings: Vec<String>,
}

impl SeedPlan {
  /// Whether the plan performs no writes.
  pub fn is_empty(&self) -> bool {
    self.tables.iter().all(|table| table.rows.is_empty()) && self.reset.is_empty()
  }
}

/// Planning inputs that do not come from the seed file or metadata.
#[derive(Debug, Clone, Copy)]
pub struct PlanInput<'a> {
  /// Metadata.
  pub schema: &'a SeedSchema,
  /// Parsed seed file.
  pub file: &'a SeedFile,
  /// Resolved settings.
  pub settings: &'a SeedSettings,
  /// Managed schemas.
  pub managed_schemas: &'a [String],
  /// Default schema for unqualified names.
  pub default_schema: Option<&'a str>,
  /// Table filters from the CLI.
  pub table_filters: &'a [String],
  /// `--rows` override for generated entries.
  pub rows_override: Option<u64>,
  /// Whether existing rows are cleared first.
  pub reset: bool,
  /// Skip the whole plan when any selected table already has rows.
  pub skip_existing: bool,
}

/// Existing database facts loaded before planning.
#[derive(Debug, Default, Clone)]
pub(crate) struct Existing {
  /// Row counts per qualified table.
  pub counts: BTreeMap<String, u64>,
  /// Existing key tuples per `table + columns` signature.
  pub keys: BTreeMap<String, Vec<Vec<SeedValue>>>,
}

impl Existing {
  /// Signature for a table key group.
  pub fn signature(table: &str, columns: &[String]) -> String {
    format!("{table}\u{1f}{}", columns.join("\u{1f}"))
  }
}

/// A selected seed entry paired with its metadata.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Selected<'a> {
  /// Seed entry.
  pub entry: &'a SeedEntry,
  /// Metadata table.
  pub table: &'a SeedTable,
}

/// Resolve seed entries against metadata and validate management rules.
pub(crate) fn select<'a>(input: &'a PlanInput<'a>) -> Result<Vec<Selected<'a>>> {
  if input.managed_schemas.is_empty() {
    return Err(Error::seed(
      "no managed schemas configured; add `[managed] schemas = [\"public\"]` (or [\"main\"] for SQLite) to midas.toml",
    ));
  }

  let mut selected: Vec<Selected<'a>> = Vec::new();
  let mut seen: BTreeMap<String, String> = BTreeMap::new();
  for entry in &input.file.entries {
    let resolved = input
      .schema
      .resolve_name(&entry.table_text, input.default_schema)?;
    let table = input.schema.table(&resolved.qualified()).ok_or_else(|| {
      Error::seed(format!(
        "seed entry `{}` names unknown table `{}`",
        entry.table_text,
        resolved.qualified()
      ))
    })?;
    let schema_name = schema_name(table, input.default_schema);
    if !input
      .managed_schemas
      .iter()
      .any(|managed| managed == &schema_name)
    {
      return Err(Error::seed(format!(
        "seed entry `{}` targets schema `{schema_name}`, which is not listed in [managed].schemas",
        entry.table_text
      )));
    }
    if let Some(previous) = seen.insert(table.qualified(), entry.table_text.clone()) {
      return Err(Error::seed(format!(
        "seed entries `{previous}` and `{}` resolve to the same table `{}`",
        entry.table_text,
        table.qualified()
      )));
    }
    selected.push(Selected { entry, table });
  }

  if input.table_filters.is_empty() {
    return Ok(selected);
  }

  let mut filtered: Vec<Selected<'a>> = Vec::new();
  for filter in input.table_filters {
    let resolved = input
      .schema
      .resolve_name(filter, input.default_schema)
      .map_err(|error| Error::seed(format!("table filter `{filter}`: {error}")))?;
    let qualified = resolved.qualified();
    if input.schema.table(&qualified).is_none() {
      return Err(Error::seed(format!(
        "table filter `{filter}` names unknown table `{qualified}`"
      )));
    }
    let Some(found) = selected
      .iter()
      .find(|selected| selected.table.qualified() == qualified)
    else {
      return Err(Error::seed(format!(
        "table filter `{filter}` names table `{qualified}` with no [[seed]] entry"
      )));
    };
    if !filtered
      .iter()
      .any(|existing| existing.table.qualified() == qualified)
    {
      filtered.push(*found);
    }
  }
  Ok(filtered)
}

/// Schema used for management checks.
pub(crate) fn schema_name(table: &SeedTable, default_schema: Option<&str>) -> String {
  table
    .name
    .schema
    .clone()
    .or_else(|| default_schema.map(ToString::to_string))
    .unwrap_or_else(|| "main".to_string())
}

/// Foreign keys that break a cycle and therefore force NULL values.
pub(crate) type BrokenForeignKeys = BTreeSet<(String, String)>;

#[derive(Debug, Clone, PartialEq, Eq)]
struct Edge {
  child: String,
  parent: String,
  foreign_key: String,
}

/// Order tables parent-first and decide which nullable foreign keys break
/// cycles.
pub(crate) fn order_tables(selected: &[Selected<'_>]) -> Result<(Vec<String>, BrokenForeignKeys)> {
  let names: BTreeSet<String> = selected
    .iter()
    .map(|selected| selected.table.qualified())
    .collect();
  let mut edges: Vec<Edge> = Vec::new();
  for selected in selected {
    let child = selected.table.qualified();
    for foreign_key in &selected.table.foreign_keys {
      let parent = foreign_key.target.qualified();
      if parent != child && names.contains(&parent) {
        edges.push(Edge {
          child: child.clone(),
          parent,
          foreign_key: foreign_key.name.clone(),
        });
      }
    }
  }
  edges.sort_by(|left, right| {
    left
      .child
      .cmp(&right.child)
      .then_with(|| left.foreign_key.cmp(&right.foreign_key))
  });

  let mut broken: BTreeSet<(String, String)> = BTreeSet::new();
  loop {
    let remaining: Vec<Edge> = edges
      .iter()
      .filter(|edge| !broken.contains(&(edge.child.clone(), edge.foreign_key.clone())))
      .cloned()
      .collect();
    let Some(cycle) = find_cycle(&names, &remaining) else {
      break;
    };
    let mut candidate: Option<(String, String)> = None;
    for edge in &cycle {
      let selected = selected
        .iter()
        .find(|selected| selected.table.qualified() == edge.child)
        .ok_or_else(|| {
          crate::Error::seed(format!(
            "foreign-key cycle references unknown table `{}`",
            edge.child
          ))
        })?;
      let foreign_key = selected
        .table
        .foreign_keys
        .iter()
        .find(|foreign_key| foreign_key.name == edge.foreign_key)
        .ok_or_else(|| {
          crate::Error::seed(format!(
            "foreign-key cycle references unknown constraint `{}`",
            edge.foreign_key
          ))
        })?;
      if foreign_key.is_nullable(selected.table) {
        let key = (edge.child.clone(), edge.foreign_key.clone());
        if candidate.as_ref().is_none_or(|current| key < *current) {
          candidate = Some(key);
        }
      }
    }
    let Some(candidate) = candidate else {
      let tables = cycle
        .iter()
        .map(|edge| edge.child.clone())
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect::<Vec<_>>()
        .join(", ");
      return Err(Error::seed(format!(
        "foreign-key cycle involving {tables} has no nullable foreign key to break it; provide explicit rows or make a cycle foreign key nullable"
      )));
    };
    broken.insert(candidate);
  }

  let mut order = Vec::new();
  let mut pending: BTreeSet<String> = names.clone();
  while !pending.is_empty() {
    let mut progressed = false;
    for name in pending.clone() {
      let blocked = edges.iter().any(|edge| {
        edge.child == name
          && !broken.contains(&(edge.child.clone(), edge.foreign_key.clone()))
          && pending.contains(&edge.parent)
      });
      if !blocked {
        order.push(name.clone());
        pending.remove(&name);
        progressed = true;
      }
    }
    if !progressed {
      return Err(Error::seed(
        "could not order seed tables; foreign-key dependencies are cyclic",
      ));
    }
  }
  Ok((order, broken))
}

fn find_cycle(names: &BTreeSet<String>, edges: &[Edge]) -> Option<Vec<Edge>> {
  let mut adjacency: BTreeMap<&str, Vec<&Edge>> = BTreeMap::new();
  for edge in edges {
    adjacency.entry(edge.child.as_str()).or_default().push(edge);
  }
  let mut state: BTreeMap<&str, u8> = BTreeMap::new();
  let mut stack: Vec<&str> = Vec::new();
  for name in names {
    if state.get(name.as_str()).copied().unwrap_or(0) == 0 {
      if let Some(cycle) = dfs_cycle(name, &adjacency, &mut state, &mut stack, edges) {
        return Some(cycle);
      }
    }
  }
  None
}

fn dfs_cycle<'a>(
  node: &'a str,
  adjacency: &BTreeMap<&'a str, Vec<&'a Edge>>,
  state: &mut BTreeMap<&'a str, u8>,
  stack: &mut Vec<&'a str>,
  edges: &'a [Edge],
) -> Option<Vec<Edge>> {
  state.insert(node, 1);
  stack.push(node);
  if let Some(neighbors) = adjacency.get(node) {
    for edge in neighbors {
      let parent = edge.parent.as_str();
      match state.get(parent).copied().unwrap_or(0) {
        0 => {
          if let Some(cycle) = dfs_cycle(parent, adjacency, state, stack, edges) {
            return Some(cycle);
          }
        },
        1 => {
          let start = stack.iter().position(|item| *item == parent)?;
          let nodes = stack[start..].to_vec();
          let mut cycle = Vec::new();
          for pair in nodes.windows(2) {
            let child = pair[0];
            let next = pair[1];
            if let Some(found) = edges
              .iter()
              .find(|edge| edge.child == child && edge.parent == next)
            {
              cycle.push(found.clone());
            }
          }
          if let Some(found) = edges
            .iter()
            .find(|edge| edge.child == nodes[nodes.len() - 1] && edge.parent == parent)
          {
            cycle.push(found.clone());
          }
          return Some(cycle);
        },
        _ => {},
      }
    }
  }
  stack.pop();
  state.insert(node, 2);
  None
}

/// Build a deterministic seed plan.
pub(crate) fn build(
  input: &PlanInput<'_>,
  selected: &[Selected<'_>],
  existing: &Existing,
) -> Result<SeedPlan> {
  if input.reset && input.skip_existing {
    return Err(Error::seed("reset and skip-existing are mutually exclusive"));
  }
  if selected.is_empty() {
    return Ok(SeedPlan {
      tables: Vec::new(),
      reset: Vec::new(),
      skipped: Vec::new(),
      total_rows: 0,
      warnings: Vec::new(),
    });
  }

  if input.skip_existing {
    let skipped: Vec<SeedTableName> = selected
      .iter()
      .filter(|selected| {
        existing
          .counts
          .get(&selected.table.qualified())
          .copied()
          .unwrap_or(0)
          > 0
      })
      .map(|selected| selected.table.name.clone())
      .collect();
    if !skipped.is_empty() {
      return Ok(SeedPlan {
        tables: Vec::new(),
        reset: Vec::new(),
        skipped,
        total_rows: 0,
        warnings: Vec::new(),
      });
    }
  }

  let (order, broken) = order_tables(selected)?;

  if input.reset {
    preflight_reset(input.schema, selected, &order)?;
  }

  let reference = input
    .settings
    .reference()
    .map_err(|error| Error::seed(format!("invalid seed reference_time: {error}")))?;
  let mut plan = SeedPlan {
    tables: Vec::new(),
    reset: Vec::new(),
    skipped: Vec::new(),
    total_rows: 0,
    warnings: Vec::new(),
  };

  // Availability of key tuples per target group, seeded from existing rows.
  let mut available: BTreeMap<String, Vec<Vec<SeedValue>>> = existing.keys.clone();
  let mut total: u64 = 0;

  for name in &order {
    let Some(selected_entry) = selected
      .iter()
      .find(|selected| &selected.table.qualified() == name)
    else {
      continue;
    };
    let table = selected_entry.table;

    let children: Vec<SeedForeignKey> = selected
      .iter()
      .flat_map(|other| other.table.foreign_keys.iter())
      .filter(|foreign_key| {
        foreign_key.target.schema == table.name.schema && foreign_key.target.name == table.name.name
      })
      .cloned()
      .collect();
    let referenced_groups = table.referenced_groups(&children);

    let generated_count = selected_entry.entry.count.unwrap_or(0);
    let generated_count = if selected_entry.entry.rows.is_none() {
      input.rows_override.unwrap_or(generated_count)
    } else {
      generated_count
    };
    let planned_rows = if selected_entry.entry.rows.is_some() {
      selected_entry.entry.rows.as_ref().map_or(0, Vec::len) as u64
    } else {
      generated_count
    };
    if planned_rows > input.settings.max_rows_per_table && input.rows_override.is_none() {
      return Err(Error::seed(format!(
        "table `{name}` plans {planned_rows} rows, above the {} row limit",
        input.settings.max_rows_per_table
      )));
    }
    total = total.saturating_add(planned_rows);
    if total > input.settings.max_total_rows && input.rows_override.is_none() {
      return Err(Error::seed(format!(
        "seed plan contains {total} rows, above the {} row limit",
        input.settings.max_total_rows
      )));
    }

    let planned = if let Some(rows) = &selected_entry.entry.rows {
      explicit::plan(selected_entry, rows, existing)?
    } else {
      generated::plan(
        input,
        selected_entry,
        generated_count,
        existing,
        reference,
        &mut available,
        &referenced_groups,
        &broken,
      )?
    };

    for group in &referenced_groups {
      let signature = Existing::signature(name, group);
      let entry = available.entry(signature).or_default();
      for row in &planned.rows {
        if let Some(tuple) = row_tuple(row, group) {
          if !tuple.iter().any(SeedValue::is_null) && !entry.contains(&tuple) {
            entry.push(tuple);
          }
        }
      }
    }

    plan.total_rows = plan.total_rows.saturating_add(planned.rows.len() as u64);
    plan.tables.push(planned);
  }

  if input.reset {
    let mut reset: Vec<SeedTableName> = plan.tables.iter().map(|table| table.name.clone()).collect();
    reset.reverse();
    plan.reset = reset;
  }

  Ok(plan)
}

pub(crate) fn uniqueness_sets(
  table: &SeedTable,
  existing: &Existing,
) -> BTreeMap<String, BTreeSet<Vec<String>>> {
  let mut used = BTreeMap::new();
  for (_, columns, _) in table.key_groups() {
    if columns.is_empty() {
      continue;
    }
    let signature = Existing::signature(&table.qualified(), &columns);
    let set = existing
      .keys
      .get(&signature)
      .map(|rows| {
        rows
          .iter()
          .map(|row| row.iter().map(SeedValue::canonical).collect())
          .collect()
      })
      .unwrap_or_default();
    used.insert(signature, set);
  }
  used
}

/// Check every key group atomically and insert the row's tuples on success.
pub(crate) fn check_unique(
  table: &SeedTable,
  row: &PlannedRow,
  used: &mut BTreeMap<String, BTreeSet<Vec<String>>>,
) -> std::result::Result<(), String> {
  let mut pending: Vec<(String, Vec<String>)> = Vec::new();
  for (name, columns, nulls_not_distinct) in table.key_groups() {
    if columns.is_empty() {
      continue;
    }
    let mut tuple = Vec::with_capacity(columns.len());
    let mut skip = false;
    for column in &columns {
      match row.values.get(column) {
        Some(value) => {
          if value.is_null() && !nulls_not_distinct {
            skip = true;
            break;
          }
          tuple.push(value.canonical());
        },
        None => {
          skip = true;
          break;
        },
      }
    }
    if skip {
      continue;
    }
    let signature = Existing::signature(&table.qualified(), &columns);
    if used.get(&signature).is_some_and(|set| set.contains(&tuple)) {
      let values = columns
        .iter()
        .filter_map(|column| row.values.get(column))
        .map(SeedValue::canonical)
        .collect::<Vec<_>>()
        .join(", ");
      return Err(format!("`{name}` already contains ({values})"));
    }
    pending.push((signature, tuple));
  }
  for (signature, tuple) in pending {
    used.entry(signature).or_default().insert(tuple);
  }
  Ok(())
}

pub(crate) fn row_tuple(row: &PlannedRow, columns: &[String]) -> Option<Vec<SeedValue>> {
  let mut tuple = Vec::with_capacity(columns.len());
  for column in columns {
    tuple.push(row.values.get(column)?.clone());
  }
  Some(tuple)
}

pub(crate) fn record_identity_bounds(
  table: &SeedTable,
  rows: &[PlannedRow],
  identity_columns: &mut Vec<String>,
  autoincrement_columns: &mut Vec<String>,
  identity_max: &mut BTreeMap<String, i64>,
) {
  for row in rows {
    for (name, value) in &row.values {
      let Some(column) = table.column(name) else {
        continue;
      };
      if !column.identity {
        continue;
      }
      if !identity_columns.iter().any(|existing| existing.as_str() == name) {
        identity_columns.push(name.clone());
      }
      if column.autoincrement
        && !autoincrement_columns
          .iter()
          .any(|existing| existing.as_str() == name)
      {
        autoincrement_columns.push(name.clone());
      }
      if let SeedValue::Int(value) = value {
        let entry = identity_max.entry(name.clone()).or_insert(*value);
        *entry = (*entry).max(*value);
      }
    }
  }
}

pub(crate) fn identity_start(table: &SeedTable, column: &str, existing: &Existing) -> i64 {
  let signature = Existing::signature(&table.qualified(), &[column.to_string()]);
  let max = existing
    .keys
    .get(&signature)
    .map(|rows| {
      rows
        .iter()
        .filter_map(|row| row.first())
        .filter_map(|value| match value {
          SeedValue::Int(value) => Some(*value),
          _ => None,
        })
        .max()
        .unwrap_or(0)
    })
    .unwrap_or(0);
  max.saturating_add(1)
}

/// Whether a seed file type can be generated for this table.
#[cfg(test)]
mod tests;
