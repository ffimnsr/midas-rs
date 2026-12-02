//! Database lifecycle commands composed under `midas db`.

use std::io::{
  self,
  IsTerminal,
  Write,
};

use anyhow::{
  bail,
  Context as _,
  Result,
};
use clap::{
  Arg,
  ArgMatches,
  Command,
};
use midas::commander::{
  Migrator,
  MigratorOptions,
};
use midas::config::{
  Config,
  ProcessEnv,
};
use midas::safety::production_like_environment;
use midas::{
  migration,
  sequel,
};

use crate::commands::Context;

/// Subcommands owned by the lifecycle module.
pub fn subcommands() -> Vec<Command> {
  vec![
    Command::new("create")
      .about("Create the configured database")
      .arg(
        Arg::new("from-migrations")
          .long("from-migrations")
          .value_name("dir")
          .help("Apply migrations from this directory after creating the database")
          .num_args(1),
      )
      .arg(
        Arg::new("from-schema")
          .long("from-schema")
          .value_name("path")
          .help("Apply the schema DSL create-from-empty SQL")
          .num_args(1),
      ),
    with_drop_flags(Command::new("drop").about("Drop the configured database")),
    with_drop_flags(Command::new("reset").about("Drop and recreate the configured database")),
    Command::new("exists").about("Check whether the configured database exists"),
  ]
}

fn with_drop_flags(command: Command) -> Command {
  command
    .arg(
      Arg::new("yes")
        .short('y')
        .long("yes")
        .help("Confirm the destructive operation")
        .action(clap::ArgAction::SetTrue),
    )
    .arg(
      Arg::new("force")
        .long("force")
        .help("Terminate active connections before dropping (Postgres)")
        .action(clap::ArgAction::SetTrue),
    )
    .arg(
      Arg::new("allow-production")
        .long("allow-production")
        .help("Allow dropping production-like environments")
        .action(clap::ArgAction::SetTrue),
    )
}

#[derive(Debug, Clone, Copy)]
struct DropOptions {
  yes: bool,
  force: bool,
  allow_production: bool,
}

impl DropOptions {
  fn from_matches(matches: &ArgMatches) -> Self {
    Self {
      yes: matches.get_flag("yes"),
      force: matches.get_flag("force"),
      allow_production: matches.get_flag("allow-production"),
    }
  }
}

/// Whether this module owns the given subcommand name.
pub fn owns(name: &str) -> bool {
  matches!(name, "create" | "drop" | "reset" | "exists")
}

/// Dispatch a lifecycle subcommand.
pub fn dispatch(name: &str, matches: &ArgMatches, context: &Context) -> Result<()> {
  match name {
    "create" => create(
      context,
      matches.get_one::<String>("from-migrations"),
      matches.get_one::<String>("from-schema"),
    ),
    "drop" => drop_database(context, DropOptions::from_matches(matches)),
    "reset" => reset_database(context, DropOptions::from_matches(matches)),
    "exists" => exists(context),
    other => anyhow::bail!("unknown db lifecycle subcommand `{other}`"),
  }
}

fn create(context: &Context, from_migrations: Option<&String>, from_schema: Option<&String>) -> Result<()> {
  ensure_database(context)?;

  if let Some(dir) = from_migrations {
    let mut config = context.config.clone();
    config.migrations_dir = dir.into();
    apply_migrations(&config, context)?;
  }

  if let Some(path) = from_schema {
    let desired = midas_schema::schema::load_ir(std::path::Path::new(path))?;
    let sql = midas_schema::schema::create_sql(&desired)?;
    if !context.dry_run {
      let mut backend = sequel::connect(&context.config)?;
      backend.execute_batch(&sql)?;
    }
    println!("Applied schema DSL from `{path}`.");
  }

  Ok(())
}

/// Ensure the configured database exists, reporting whether it was created.
pub(crate) fn ensure_database(context: &Context) -> Result<bool> {
  let name = configured_database_name(context)?;
  let mut admin = sequel::connect_admin(&context.config)?;

  if admin.database_exists(&name)? {
    println!("Database `{name}` already exists.");
    return Ok(false);
  }

  if context.dry_run {
    println!("Would create database `{name}`.");
    return Ok(false);
  }

  admin
    .create_database(&name)
    .with_context(|| format!("failed to create database `{name}`"))?;
  println!("Created database `{name}`.");
  Ok(true)
}

fn drop_database(context: &Context, options: DropOptions) -> Result<()> {
  check_production(options, context.dry_run)?;
  let name = configured_database_name(context)?;
  let mut admin = sequel::connect_admin(&context.config)?;

  if !admin.database_exists(&name)? {
    println!("Database `{name}` does not exist.");
    return Ok(());
  }

  if context.dry_run {
    if options.force {
      println!("Would force drop database `{name}`.");
    } else {
      println!("Would drop database `{name}`.");
    }
    return Ok(());
  }

  confirm_drop(&name, options.yes)?;

  if options.force {
    admin.force_drop_database(&name)
  } else {
    admin.drop_database(&name)
  }
  .with_context(|| format!("failed to drop database `{name}`"))?;
  println!("Dropped database `{name}`.");
  Ok(())
}

fn reset_database(context: &Context, options: DropOptions) -> Result<()> {
  if context.dry_run {
    drop_database(context, options)?;
    let name = configured_database_name(context)?;
    println!("Would create database `{name}`.");
    return Ok(());
  }

  drop_database(context, options)?;
  create(context, None, None)
}

fn check_production(options: DropOptions, dry_run: bool) -> Result<()> {
  if options.allow_production || dry_run {
    return Ok(());
  }
  if let Some(value) = production_like_environment(&ProcessEnv) {
    bail!("refusing to drop a {value}-like environment; pass --allow-production to override");
  }
  Ok(())
}

fn confirm_drop(name: &str, yes: bool) -> Result<()> {
  if yes {
    return Ok(());
  }

  if !io::stdin().is_terminal() {
    bail!("dropping database `{name}` requires confirmation; pass --yes in non-interactive mode");
  }

  eprint!("Drop database `{name}`? This cannot be undone. [y/N] ");
  io::stderr()
    .flush()
    .context("failed to write confirmation prompt")?;

  let mut answer = String::new();
  io::stdin()
    .read_line(&mut answer)
    .context("failed to read confirmation")?;

  if matches!(answer.trim().to_ascii_lowercase().as_str(), "y" | "yes") {
    Ok(())
  } else {
    bail!("database drop cancelled")
  }
}

fn configured_database_name(context: &Context) -> Result<String> {
  let database_url = context.config.require_database_url()?;
  Ok(sequel::database_name(database_url)?)
}

fn exists(context: &Context) -> Result<()> {
  let name = configured_database_name(context)?;
  let mut admin = sequel::connect_admin(&context.config)?;
  let exists = admin.database_exists(&name)?;
  if exists {
    println!("Database `{name}` exists.");
  } else {
    println!("Database `{name}` does not exist.");
  }
  Ok(())
}

fn apply_migrations(config: &Config, context: &Context) -> Result<()> {
  let migrations = migration::discover(&config.migrations_dir)?;
  let backend = sequel::connect(config)?;
  let options = MigratorOptions {
    dry_run: context.dry_run,
    no_lock: context.no_lock,
    transaction: config.transaction,
    quiet: false,
    ignore_missing: context.ignore_missing,
  };
  let mut migrator = Migrator::new(backend, migrations).with_options(options);
  migrator.up(None)?;
  Ok(())
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn owns_lifecycle_commands() {
    for name in ["create", "drop", "reset", "exists"] {
      assert!(owns(name));
    }
    assert!(!owns("pull"));
  }
}
