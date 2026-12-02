//! Loading live counts and key tuples before planning.

use super::{
  Existing,
  PlanInput,
  Selected,
};
use crate::seed::reader::SeedReader;
use crate::seed::schema::{
  SeedTable,
  SeedTableName,
};
use crate::{
  Error,
  Result,
};

/// Load existing counts and key tuples for every table planning may read.
pub(crate) fn load_existing(
  input: &PlanInput<'_>,
  selected: &[Selected<'_>],
  reader: &mut dyn SeedReader,
) -> Result<Existing> {
  let mut existing = Existing::default();

  for selected in selected {
    // Reset clears selected tables, so their existing keys must not constrain
    // the fresh plan.
    if input.reset {
      continue;
    }
    let qualified = selected.table.qualified();
    let count = reader.count_rows(selected.table)?;
    existing.counts.insert(qualified.clone(), count);
    if count as usize > input.settings.existing_bound {
      return Err(Error::seed(format!(
        "table `{qualified}` has {count} rows, above the {} row sample bound; pass --reset to seed from scratch",
        input.settings.existing_bound
      )));
    }
    load_groups(
      &mut existing,
      selected.table,
      reader,
      input.settings.existing_bound,
    )?;
  }

  let mut targets: Vec<(SeedTableName, Vec<String>)> = Vec::new();
  for selected in selected {
    for foreign_key in &selected.table.foreign_keys {
      if foreign_key.target_columns.is_empty() {
        continue;
      }
      let target = SeedTableName {
        schema: foreign_key.target.schema.clone(),
        name: foreign_key.target.name.clone(),
      };
      if !targets
        .iter()
        .any(|(existing, columns)| existing == &target && columns == &foreign_key.target_columns)
      {
        targets.push((target, foreign_key.target_columns.clone()));
      }
    }
  }
  for (target, columns) in targets {
    let Some(table) = input.schema.table(&target.qualified()) else {
      continue;
    };
    if input.reset
      && selected
        .iter()
        .any(|selected| selected.table.qualified() == table.qualified())
    {
      continue;
    }
    if !columns.iter().all(|column| table.columns.contains_key(column)) {
      continue;
    }
    let signature = Existing::signature(&table.qualified(), &columns);
    if existing.keys.contains_key(&signature) {
      continue;
    }
    let rows = reader.select_unique_values(table, &columns, input.settings.existing_bound)?;
    if rows.len() >= input.settings.existing_bound {
      return Err(Error::seed(format!(
        "table `{}` has at least {} distinct key rows, above the sample bound; pass --reset to seed from scratch",
        table.qualified(),
        input.settings.existing_bound
      )));
    }
    existing.keys.insert(signature, rows);
  }

  Ok(existing)
}

fn load_groups(
  existing: &mut Existing,
  table: &SeedTable,
  reader: &mut dyn SeedReader,
  bound: usize,
) -> Result<()> {
  for (_, columns, _) in table.key_groups() {
    if columns.is_empty() {
      continue;
    }
    ensure_key_columns_supported(table, &columns)?;
    let signature = Existing::signature(&table.qualified(), &columns);
    if existing.keys.contains_key(&signature) {
      continue;
    }
    let rows = reader.select_unique_values(table, &columns, bound)?;
    existing.keys.insert(signature, rows);
  }
  Ok(())
}

fn ensure_key_columns_supported(table: &SeedTable, columns: &[String]) -> Result<()> {
  for name in columns {
    let column = table.column(name).ok_or_else(|| {
      Error::seed(format!(
        "table `{}` key references missing column `{name}`",
        table.qualified()
      ))
    })?;
    if !column.ty.is_supported() {
      return Err(Error::seed(format!(
        "table `{}.{}` uses unsupported key type `{}`",
        table.qualified(),
        name,
        column.ty.display_name()
      )));
    }
  }
  Ok(())
}
