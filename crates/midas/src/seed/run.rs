//! Seed execution, locking, transactions, and summaries.

use std::panic::{
  catch_unwind,
  AssertUnwindSafe,
};

use serde::Serialize;

use crate::config::EnvSource;
use crate::seed::config::{
  SeedFile,
  SeedSettings,
};
use crate::seed::plan::{
  self,
  Existing,
  PlanInput,
};
use crate::seed::reader::SeedDialect;
use crate::seed::schema::SeedSchema;
use crate::seed::{
  emit,
  SeedBackend,
};
use crate::{
  Error,
  Result,
};

/// Options for one seed run.
pub struct RunOptions<'a> {
  /// Command name used in the summary (`faker` or `setup`).
  pub command: &'a str,
  /// Parsed seed file.
  pub file: &'a SeedFile,
  /// Resolved metadata.
  pub schema: &'a SeedSchema,
  /// Resolved settings.
  pub settings: &'a SeedSettings,
  /// Managed schemas.
  pub managed_schemas: &'a [String],
  /// Default schema for unqualified names.
  pub default_schema: Option<&'a str>,
  /// Table filters.
  pub table_filters: &'a [String],
  /// `--rows` override for generated entries.
  pub rows_override: Option<u64>,
  /// Clear selected tables before inserting.
  pub reset: bool,
  /// Skip the plan when any selected table already has rows.
  pub skip_existing: bool,
  /// Emit SQL without writing.
  pub dry_run: bool,
  /// Skip the advisory lock.
  pub no_lock: bool,
  /// `--seed` override.
  pub master_seed: Option<u64>,
  /// Target dialect.
  pub dialect: SeedDialect,
  /// Metadata warnings to include in the summary.
  pub warnings: &'a [String],
}

/// Per-table summary entry.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct TableSummary {
  /// Qualified table name.
  pub table: String,
  /// `rows` or `generated`.
  pub mode: String,
  /// Planned rows.
  pub rows: u64,
}

/// Machine-readable seed summary.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Summary {
  /// Command name.
  pub command: String,
  /// Resolved master seed.
  pub seed: u64,
  /// Reference time.
  pub reference_time: String,
  /// Whether this was a dry run.
  pub dry_run: bool,
  /// Tables cleared before inserting.
  pub reset: Vec<String>,
  /// Total inserted rows.
  pub rows: u64,
  /// Per-table rows.
  pub tables: Vec<TableSummary>,
  /// Tables skipped because they already had rows.
  pub skipped: Vec<String>,
  /// Non-fatal warnings.
  pub warnings: Vec<String>,
  /// Exact emitted SQL for dry runs.
  #[serde(skip_serializing_if = "Option::is_none")]
  pub sql: Option<String>,
}

impl Summary {
  /// Render the summary as JSON.
  pub fn to_json(&self) -> Result<String> {
    serde_json::to_string(self).map_err(|error| Error::seed(format!("failed to serialize summary: {error}")))
  }
}

/// Run a seed plan.
///
/// `backend` may be `None` only for dry runs against a self-contained plan.
pub fn run(mut backend: Option<&mut dyn SeedBackend>, options: &RunOptions<'_>) -> Result<Summary> {
  let mut settings = options.settings.clone();
  if let Some(master_seed) = options.master_seed {
    settings.master_seed = master_seed;
  }

  let input = PlanInput {
    schema: options.schema,
    file: options.file,
    settings: &settings,
    managed_schemas: options.managed_schemas,
    default_schema: options.default_schema,
    table_filters: options.table_filters,
    rows_override: options.rows_override,
    reset: options.reset,
    skip_existing: options.skip_existing,
  };
  let selected = plan::select(&input)?;
  if options.rows_override.is_some() && !selected.iter().any(|entry| entry.entry.rows.is_none()) {
    return Err(Error::seed(
      "--rows requires at least one generated [[seed]] entry; every selected entry uses explicit rows",
    ));
  }
  let existing = match backend.as_deref_mut() {
    Some(backend) => plan::load_existing(&input, &selected, backend)?,
    None => Existing::default(),
  };
  let plan = plan::build(&input, &selected, &existing)?;

  let statements = emit::statements(&plan, options.schema, options.dialect, settings.batch_size)?;

  let mut summary = Summary {
    command: options.command.to_string(),
    seed: settings.master_seed,
    reference_time: settings.reference_time.clone(),
    dry_run: options.dry_run,
    reset: plan.reset.iter().map(|table| table.qualified()).collect(),
    rows: plan.total_rows,
    tables: plan
      .tables
      .iter()
      .map(|table| TableSummary {
        table: table.name.qualified(),
        mode: table.mode.as_str().to_string(),
        rows: table.rows.len() as u64,
      })
      .collect(),
    skipped: plan.skipped.iter().map(|table| table.qualified()).collect(),
    warnings: options
      .warnings
      .iter()
      .chain(plan.warnings.iter())
      .cloned()
      .collect(),
    sql: None,
  };

  if options.dry_run {
    summary.sql = Some(emit::render(&statements));
    return Ok(summary);
  }
  if statements.is_empty() {
    return Ok(summary);
  }

  let Some(backend) = backend else {
    return Err(Error::seed(
      "seed execution requires a live database; pass --dry-run for offline SQL",
    ));
  };

  if !options.no_lock {
    backend.lock()?;
  }
  let outcome = catch_unwind(AssertUnwindSafe(|| -> Result<()> {
    backend.begin()?;
    for statement in &statements {
      if let Err(error) = backend.execute(&statement.sql) {
        let _ = backend.rollback();
        return Err(Error::seed(format!("{} failed: {error}", statement.label)));
      }
    }
    backend.commit()?;
    Ok(())
  }));
  let unlock = if options.no_lock { Ok(()) } else { backend.unlock() };
  match outcome {
    Ok(result) => {
      result?;
      unlock?;
      Ok(summary)
    },
    Err(payload) => {
      // Preserve the panic after releasing the advisory lock.
      let _ = unlock;
      std::panic::resume_unwind(payload)
    },
  }
}

/// Refuse production-looking environments unless explicitly allowed.
pub fn check_production(env: &dyn EnvSource, allow_production: bool, dry_run: bool) -> Result<()> {
  if allow_production || dry_run {
    return Ok(());
  }
  for key in ["MIDAS_ENV", "APP_ENV"] {
    if let Some(value) = env.var(key) {
      let value = value.trim().to_ascii_lowercase();
      if matches!(value.as_str(), "production" | "prod" | "staging") {
        return Err(Error::seed(format!(
          "refusing to seed a {value}-like environment; pass --allow-production to override"
        )));
      }
    }
  }
  Ok(())
}

#[cfg(test)]
mod tests {
  use std::collections::BTreeMap;

  use super::*;

  #[test]
  fn production_guard_reads_both_variables() {
    let mut env = BTreeMap::new();
    env.insert("APP_ENV".to_string(), "Production".to_string());
    assert!(check_production(&env, false, false).is_err());
    assert!(check_production(&env, true, false).is_ok());
    assert!(check_production(&env, false, true).is_ok());

    let mut env = BTreeMap::new();
    env.insert("MIDAS_ENV".to_string(), "staging".to_string());
    assert!(check_production(&env, false, false).is_err());

    let mut env = BTreeMap::new();
    env.insert("MIDAS_ENV".to_string(), "development".to_string());
    assert!(check_production(&env, false, false).is_ok());
  }

  #[test]
  fn summaries_serialize_stably() {
    let summary = Summary {
      command: "faker".to_string(),
      seed: 1,
      reference_time: "2025-01-01T00:00:00Z".to_string(),
      dry_run: true,
      reset: vec!["public.users".to_string()],
      rows: 3,
      tables: vec![TableSummary {
        table: "public.users".to_string(),
        mode: "generated".to_string(),
        rows: 3,
      }],
      skipped: Vec::new(),
      warnings: Vec::new(),
      sql: Some("select 1;\n".to_string()),
    };
    let json = summary.to_json().expect("json");
    assert_eq!(
      json,
      r#"{"command":"faker","seed":1,"reference_time":"2025-01-01T00:00:00Z","dry_run":true,"reset":["public.users"],"rows":3,"tables":[{"table":"public.users","mode":"generated","rows":3}],"skipped":[],"warnings":[],"sql":"select 1;\n"}"#
    );
  }
}
