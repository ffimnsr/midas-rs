//! Generated row planning and uniqueness repair.

use std::collections::{
  BTreeMap,
  BTreeSet,
};

use super::{
  check_unique,
  identity_start,
  record_identity_bounds,
  uniqueness_sets,
  Existing,
  PlanInput,
  PlannedRow,
  PlannedTable,
  RowMode,
  Selected,
};
use crate::seed::generator::{
  ColumnGenerator,
  Provider,
};
use crate::seed::rng::Rng;
use crate::seed::schema::{
  SeedForeignKey,
  SeedType,
};
use crate::seed::time::CivilTime;
use crate::seed::value::{
  normalize_decimal,
  SeedValue,
};
use crate::{
  Error,
  Result,
};

/// Plan generated rows for one table.
#[allow(clippy::too_many_arguments)]
pub(crate) fn plan(
  input: &PlanInput<'_>,
  selected: &Selected<'_>,
  count: u64,
  existing: &Existing,
  reference: CivilTime,
  available: &mut BTreeMap<String, Vec<Vec<SeedValue>>>,
  referenced_groups: &[Vec<String>],
  broken: &BTreeSet<(String, String)>,
) -> Result<PlannedTable> {
  let table = selected.table;
  let qualified = table.qualified();
  let entry = selected.entry;

  let materialized: BTreeSet<String> = referenced_groups
    .iter()
    .flat_map(|group| group.iter().cloned())
    .collect();

  validate_entries(selected)?;
  validate_references(selected)?;

  let mut generators: BTreeMap<String, ColumnGenerator> = BTreeMap::new();
  let mut omitted: Vec<String> = Vec::new();

  for column in table.columns.values() {
    if column.generated {
      omitted.push(column.name.clone());
      continue;
    }
    let null_bp = if column.nullable {
      entry
        .nulls
        .get(&column.name)
        .copied()
        .unwrap_or(input.settings.null_probability_bp)
    } else {
      0
    };

    if let Some(spec) = entry.faker.get(&column.name) {
      let provider = Provider::from_spec(spec, &column.ty)?;
      if provider.skips() {
        omitted.push(column.name.clone());
        continue;
      }
      if provider.forces_null() && !column.nullable {
        return Err(Error::seed(format!(
          "column `{}.{}` is non-null and cannot use the null generator",
          qualified, column.name
        )));
      }
      generators.insert(
        column.name.clone(),
        ColumnGenerator::new(
          qualified.clone(),
          column.name.clone(),
          column.ty.clone(),
          null_bp,
          provider,
          reference,
        ),
      );
      continue;
    }

    let materialize = materialized.contains(&column.name);
    if column.identity {
      if materialize {
        let start = identity_start(table, &column.name, existing);
        generators.insert(
          column.name.clone(),
          ColumnGenerator::new(
            qualified.clone(),
            column.name.clone(),
            column.ty.clone(),
            0,
            Provider::Sequence {
              next: start,
              step: column.identity_increment.max(1),
            },
            reference,
          ),
        );
      } else {
        omitted.push(column.name.clone());
      }
      continue;
    }
    if column.has_default {
      if entry.fill_defaults || materialize {
        let provider = Provider::infer(&column.name, &column.ty)?;
        generators.insert(
          column.name.clone(),
          ColumnGenerator::new(
            qualified.clone(),
            column.name.clone(),
            column.ty.clone(),
            if materialize { 0 } else { null_bp },
            provider,
            reference,
          ),
        );
      } else {
        omitted.push(column.name.clone());
      }
      continue;
    }
    if column.ty.is_supported() {
      let provider = Provider::infer(&column.name, &column.ty)?;
      generators.insert(
        column.name.clone(),
        ColumnGenerator::new(
          qualified.clone(),
          column.name.clone(),
          column.ty.clone(),
          null_bp,
          provider,
          reference,
        ),
      );
    } else if column.nullable {
      omitted.push(column.name.clone());
    } else {
      return Err(Error::seed(format!(
        "column `{}.{}` uses unsupported type `{}` and has no default",
        qualified,
        column.name,
        column.ty.display_name()
      )));
    }
  }

  let mut used = uniqueness_sets(table, existing);
  let mut rows: Vec<PlannedRow> = Vec::with_capacity(count.min(1_000_000) as usize);
  let fk_columns: BTreeSet<String> = table
    .foreign_keys
    .iter()
    .flat_map(|foreign_key| foreign_key.columns.iter().cloned())
    .collect();

  // Self-references may only point at earlier rows of the same table, so track
  // newly materialized key tuples per row rather than after the whole table.
  let self_groups: Vec<Vec<String>> = table
    .foreign_keys
    .iter()
    .filter(|foreign_key| {
      foreign_key.target.schema == table.name.schema
        && foreign_key.target.name == table.name.name
        && !foreign_key.target_columns.is_empty()
    })
    .map(|foreign_key| foreign_key.target_columns.clone())
    .collect();
  let mut local_available = available.clone();

  for row_index in 0..count {
    let mut candidate: Option<PlannedRow> = None;
    let mut last_error = String::new();
    for attempt in 0..=input.settings.retry_budget {
      let mut row = assemble_row(
        input,
        selected,
        &mut generators,
        &omitted,
        &local_available,
        broken,
        row_index,
        attempt,
      )?;
      if attempt > 0 {
        repair_single_columns(table, &mut row, attempt, &qualified, &fk_columns)?;
      }
      match check_unique(table, &row, &mut used) {
        Ok(()) => {
          candidate = Some(row);
          break;
        },
        Err(message) => last_error = message,
      }
    }
    let Some(row) = candidate else {
      return Err(Error::seed(format!(
        "could not satisfy unique constraints for `{qualified}` after {} attempts: {last_error}",
        input.settings.retry_budget
      )));
    };
    for group in &self_groups {
      if let Some(tuple) = super::row_tuple(&row, group) {
        if !tuple.iter().any(SeedValue::is_null) {
          let signature = Existing::signature(&qualified, group);
          let list = local_available.entry(signature).or_default();
          if !list.contains(&tuple) {
            list.push(tuple);
          }
        }
      }
    }
    rows.push(row);
  }

  for column in &materialized {
    if !table.columns.contains_key(column) {
      continue;
    }
    if !rows.is_empty() && rows.iter().any(|row| !row.values.contains_key(column)) {
      return Err(Error::seed(format!(
        "table `{qualified}` must materialize column `{column}` because a child table references it"
      )));
    }
  }

  let mut identity_columns: Vec<String> = Vec::new();
  let mut autoincrement_columns: Vec<String> = Vec::new();
  let mut identity_max: BTreeMap<String, i64> = BTreeMap::new();
  record_identity_bounds(
    table,
    &rows,
    &mut identity_columns,
    &mut autoincrement_columns,
    &mut identity_max,
  );

  Ok(PlannedTable {
    name: table.name.clone(),
    mode: RowMode::Generated,
    rows,
    identity_columns,
    autoincrement_columns,
    identity_max,
  })
}

fn validate_entries(selected: &Selected<'_>) -> Result<()> {
  let table = selected.table;
  let entry = selected.entry;
  for (column_name, spec) in &entry.faker {
    let column = table.column(column_name).ok_or_else(|| {
      Error::seed(format!(
        "seed entry `{}` configures unknown column `{column_name}`",
        entry.table_text
      ))
    })?;
    if column.generated {
      return Err(Error::seed(format!(
        "seed entry `{}` configures generated column `{column_name}`",
        entry.table_text
      )));
    }
    if !column.ty.is_supported() {
      return Err(Error::seed(format!(
        "column `{}.{column_name}` uses unsupported type `{}`",
        table.qualified(),
        column.ty.display_name()
      )));
    }
    if spec.name == "null" && !column.nullable {
      return Err(Error::seed(format!(
        "column `{}.{column_name}` is non-null and cannot use the null generator",
        table.qualified()
      )));
    }
  }
  for column_name in entry.nulls.keys() {
    if table.column(column_name).is_none() {
      return Err(Error::seed(format!(
        "seed entry `{}` configures unknown column `{column_name}`",
        entry.table_text
      )));
    }
  }
  Ok(())
}

fn validate_references(selected: &Selected<'_>) -> Result<()> {
  let table = selected.table;
  for (column_name, spec) in &selected.entry.faker {
    if spec.name != "references" {
      continue;
    }
    let Some(target) = spec.config.as_ref().and_then(toml::Value::as_str) else {
      return Err(Error::seed(format!(
        "column `{}.{column_name}` references generator needs a string target",
        table.qualified()
      )));
    };
    let (target_table, target_column) = target.rsplit_once('.').ok_or_else(|| {
      Error::seed(format!(
        "column `{}.{column_name}` references target `{target}` must look like `schema.table.column` or `table.column`",
        table.qualified()
      ))
    })?;
    let target_table = match target_table.split_once('.') {
      Some(_) => target_table.to_string(),
      None => match &table.name.schema {
        Some(schema) => format!("{schema}.{target_table}"),
        None => target_table.to_string(),
      },
    };
    let matches = table.foreign_keys.iter().any(|foreign_key| {
      foreign_key.target.qualified() == target_table
        && foreign_key
          .target_columns
          .iter()
          .any(|name| name == target_column)
        && foreign_key.columns.iter().any(|name| name == column_name)
    });
    if !matches {
      return Err(Error::seed(format!(
        "column `{}.{column_name}` references `{target}`, which does not match any foreign key on the table",
        table.qualified()
      )));
    }
  }
  Ok(())
}

#[allow(clippy::too_many_arguments)]
fn assemble_row(
  input: &PlanInput<'_>,
  selected: &Selected<'_>,
  generators: &mut BTreeMap<String, ColumnGenerator>,
  omitted: &[String],
  available: &BTreeMap<String, Vec<Vec<SeedValue>>>,
  broken: &BTreeSet<(String, String)>,
  row_index: u64,
  attempt: usize,
) -> Result<PlannedRow> {
  let table = selected.table;
  let qualified = table.qualified();
  let row_text = row_index.to_string();
  let attempt_text = attempt.to_string();

  let mut values = indexmap::IndexMap::new();

  for foreign_key in &table.foreign_keys {
    if broken.contains(&(qualified.clone(), foreign_key.name.clone())) {
      for column in &foreign_key.columns {
        values.insert(column.clone(), SeedValue::Null);
      }
      continue;
    }
    let explicit: Vec<&String> = foreign_key
      .columns
      .iter()
      .filter(|name| {
        selected
          .entry
          .faker
          .get(*name)
          .is_some_and(|spec| spec.name != "references")
      })
      .collect();
    if !explicit.is_empty() {
      if explicit.len() != foreign_key.columns.len() {
        return Err(Error::seed(format!(
          "foreign key `{}` on `{qualified}` mixes explicit and automatic columns; configure every column or none",
          foreign_key.name
        )));
      }
      continue;
    }

    let signature = super::Existing::signature(&foreign_key.target.qualified(), &foreign_key.target_columns);
    let tuples = available.get(&signature).map(Vec::as_slice).unwrap_or(&[]);
    let nullable = foreign_key.is_nullable(table);
    let null_bp = foreign_key
      .columns
      .iter()
      .find_map(|name| selected.entry.nulls.get(name).copied())
      .unwrap_or(input.settings.null_probability_bp);

    let mut rng = Rng::stream(
      input.settings.master_seed,
      &[&qualified, "fk", &foreign_key.name, &row_text, &attempt_text],
    );
    if nullable && rng.chance_bp(null_bp) {
      for column in &foreign_key.columns {
        values.insert(column.clone(), SeedValue::Null);
      }
      continue;
    }
    if tuples.is_empty() {
      if nullable {
        for column in &foreign_key.columns {
          values.insert(column.clone(), SeedValue::Null);
        }
        continue;
      }
      return Err(Error::seed(format!(
        "table `{qualified}` foreign key `{}` needs rows in `{}`, but none are planned or present; seed the parent table first, provide explicit rows, or make the foreign key nullable",
        foreign_key.name,
        foreign_key.target.qualified()
      )));
    }
    let index = rng.range_usize(0, tuples.len() - 1);
    let tuple = &tuples[index];
    for (column, value) in foreign_key.columns.iter().zip(tuple) {
      values.insert(column.clone(), value.clone());
    }
  }

  for column in table.columns.values() {
    if values.contains_key(&column.name) {
      continue;
    }
    let Some(generator) = generators.get_mut(&column.name) else {
      continue;
    };
    let mut rng = Rng::stream(
      input.settings.master_seed,
      &[&qualified, &column.name, &row_text, &attempt_text],
    );
    let value = generator
      .generate(&mut rng)
      .map_err(|error| Error::seed(format!("column `{}.{}`: {error}", qualified, column.name)))?;
    if value.is_null() && !column.nullable {
      return Err(Error::seed(format!(
        "column `{}.{}` is non-null but generated NULL",
        qualified, column.name
      )));
    }
    values.insert(column.name.clone(), value);
  }

  Ok(PlannedRow {
    values,
    omitted: omitted.to_vec(),
  })
}

fn repair_single_columns(
  table: &crate::seed::schema::SeedTable,
  row: &mut PlannedRow,
  attempt: usize,
  qualified: &str,
  fk_columns: &BTreeSet<String>,
) -> Result<()> {
  for (_, columns, _) in table.key_groups() {
    if columns.len() != 1 {
      continue;
    }
    let name = &columns[0];
    if fk_columns.contains(name) {
      continue;
    }
    let Some(column) = table.column(name) else {
      continue;
    };
    let Some(value) = row.values.get(name).cloned() else {
      continue;
    };
    if value.is_null() {
      continue;
    }
    let repaired = uniquify(&value, attempt, &column.ty, qualified)?;
    row.values.insert(name.clone(), repaired);
  }
  Ok(())
}

fn uniquify(value: &SeedValue, attempt: usize, ty: &SeedType, qualified: &str) -> Result<SeedValue> {
  let suffix = format!("-{attempt}");
  match (value, ty) {
    (SeedValue::Text(text), SeedType::Text { max_len }) => {
      let max_len = max_len.unwrap_or(u32::MAX) as usize;
      if max_len <= suffix.len() {
        return Err(Error::seed(format!(
          "cannot make a text key unique within {max_len} characters for `{qualified}`"
        )));
      }
      let base: String = text.chars().take(max_len - suffix.len()).collect();
      Ok(SeedValue::Text(format!("{base}{suffix}")))
    },
    (SeedValue::Int(value), SeedType::Int) => Ok(SeedValue::Int(value.saturating_add(attempt as i64))),
    (SeedValue::Float(value), SeedType::Float) => Ok(SeedValue::Float(value + attempt as f64)),
    (SeedValue::Decimal(value), SeedType::Decimal { .. } | SeedType::Money) => {
      let parsed = value.parse::<f64>().unwrap_or(0.0) + attempt as f64;
      Ok(SeedValue::Decimal(normalize_decimal(&parsed.to_string())?))
    },
    (value, _) => Ok(value.clone()),
  }
}

#[allow(dead_code)]
fn warn_unused(foreign_key: &SeedForeignKey) -> &str {
  &foreign_key.name
}
