//! Explicit row validation and planning.

use std::collections::BTreeMap;

use indexmap::IndexMap;

use super::{
  check_unique,
  record_identity_bounds,
  uniqueness_sets,
  Existing,
  PlannedRow,
  PlannedTable,
  RowMode,
  Selected,
};
use crate::seed::value::SeedValue;
use crate::{
  Error,
  Result,
};

/// Plan explicit rows from `seed.toml`.
pub(crate) fn plan(
  selected: &Selected<'_>,
  raw_rows: &[IndexMap<String, toml::Value>],
  existing: &Existing,
) -> Result<PlannedTable> {
  let table = selected.table;
  let qualified = table.qualified();
  let mut rows: Vec<PlannedRow> = Vec::new();
  let mut used = uniqueness_sets(table, existing);

  let mut identity_columns: Vec<String> = Vec::new();
  let mut autoincrement_columns: Vec<String> = Vec::new();
  let mut identity_max: BTreeMap<String, i64> = BTreeMap::new();

  for (index, raw_row) in raw_rows.iter().enumerate() {
    let mut values = IndexMap::new();
    let mut omitted = Vec::new();
    for column in table.columns.values() {
      match raw_row.get(&column.name) {
        Some(value) => {
          if column.generated {
            return Err(Error::seed(format!(
              "row {index} of `{qualified}` sets generated column `{}`",
              column.name
            )));
          }
          if !column.ty.is_supported() {
            return Err(Error::seed(format!(
              "row {index} of `{qualified}` sets unsupported column `{}` of type `{}`",
              column.name,
              column.ty.display_name()
            )));
          }
          let parsed = SeedValue::from_toml(&column.ty, value).map_err(|error| {
            Error::seed(format!(
              "row {index} of `{qualified}` column `{}`: {error}",
              column.name
            ))
          })?;
          if parsed.is_null() && !column.nullable {
            return Err(Error::seed(format!(
              "row {index} of `{qualified}` sets NULL for non-null column `{}`",
              column.name
            )));
          }
          values.insert(column.name.clone(), parsed);
        },
        None => {
          if column.generated {
            continue;
          }
          if column.identity || column.has_default || column.nullable {
            omitted.push(column.name.clone());
            continue;
          }
          return Err(Error::seed(format!(
            "row {index} of `{qualified}` omits required column `{}` with no default",
            column.name
          )));
        },
      }
    }
    let row = PlannedRow { values, omitted };
    check_unique(table, &row, &mut used).map_err(|error| {
      Error::seed(format!(
        "row {index} of `{qualified}` violates uniqueness: {error}"
      ))
    })?;
    rows.push(row);
  }

  record_identity_bounds(
    table,
    &rows,
    &mut identity_columns,
    &mut autoincrement_columns,
    &mut identity_max,
  );

  Ok(PlannedTable {
    name: table.name.clone(),
    mode: RowMode::Rows,
    rows,
    identity_columns,
    autoincrement_columns,
    identity_max,
  })
}
