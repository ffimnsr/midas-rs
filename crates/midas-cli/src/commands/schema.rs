//! Schema DSL commands.

use std::fs;

use anyhow::{
  Context as _,
  Result,
};
use clap::{
  Arg,
  ArgMatches,
  Command,
};
use midas_schema::schema;

use crate::commands::{
  source,
  Context,
};

/// Register the `schema` command group.
pub fn register(app: Command) -> Command {
  app.subcommand(
    Command::new("schema")
      .about("Validate, format, and emit the schema DSL")
      .arg_required_else_help(true)
      .subcommand(
        Command::new("validate")
          .about("Parse and validate the schema DSL")
          .arg(path_arg())
          .arg(
            Arg::new("json")
              .long("json")
              .help("Emit machine-readable diagnostics")
              .action(clap::ArgAction::SetTrue),
          ),
      )
      .subcommand(
        Command::new("lint")
          .about("Warn about unknown table and column references in view SQL")
          .arg(path_arg())
          .arg(
            Arg::new("json")
              .long("json")
              .help("Emit machine-readable warnings")
              .action(clap::ArgAction::SetTrue),
          ),
      )
      .subcommand(
        Command::new("sql")
          .about("Emit create-from-empty Postgres SQL")
          .arg(path_arg())
          .arg(
            Arg::new("output")
              .long("output")
              .short('o')
              .value_name("file")
              .help("Write SQL to a file instead of stdout")
              .num_args(1),
          )
          .arg(
            Arg::new("dialect")
              .long("dialect")
              .value_name("dialect")
              .help("Target SQL dialect")
              .value_parser(["postgres", "sqlite", "mysql"])
              .default_value("postgres")
              .num_args(1),
          ),
      )
      .subcommand(
        Command::new("format")
          .visible_alias("fmt")
          .about("Write canonical TOML or schema.midas")
          .arg(path_arg())
          .arg(
            Arg::new("check")
              .long("check")
              .help("Fail when the file is not already canonical")
              .action(clap::ArgAction::SetTrue),
          ),
      )
      .subcommand(
        Command::new("convert")
          .about("Convert between TOML and schema.midas")
          .arg(path_arg())
          .arg(
            Arg::new("from")
              .long("from")
              .value_name("format")
              .help("Source format; inferred from the extension when omitted")
              .value_parser(["toml", "midas"])
              .num_args(1),
          )
          .arg(
            Arg::new("to")
              .long("to")
              .value_name("format")
              .help("Target format")
              .value_parser(["toml", "midas"])
              .required(true)
              .num_args(1),
          )
          .arg(
            Arg::new("output")
              .long("output")
              .short('o')
              .value_name("file")
              .help("Write the converted schema to a file instead of stdout")
              .num_args(1),
          ),
      )
      .subcommand(
        Command::new("json-schema")
          .about("Print the JSON Schema for the TOML DSL")
          .arg(
            Arg::new("output")
              .long("output")
              .short('o')
              .value_name("file")
              .help("Write the schema to a file instead of stdout")
              .num_args(1),
          ),
      ),
  )
}

fn path_arg() -> Arg {
  Arg::new("path")
    .value_name("path")
    .help("Schema file or directory (defaults to the project schema source)")
    .num_args(1)
}

/// Whether this module owns the given subcommand name.
pub fn owns(name: &str) -> bool {
  name == "schema"
}

/// Dispatch the command.
pub fn dispatch(name: &str, matches: &ArgMatches, _: &Context) -> Result<()> {
  let Some((subcommand, sub)) = matches.subcommand() else {
    anyhow::bail!("`{name}` requires a subcommand");
  };
  match subcommand {
    "validate" => validate(sub),
    "lint" => lint(sub),
    "sql" => sql(sub),
    "format" | "fmt" => format(sub),
    "convert" => convert(sub),
    "json-schema" => json_schema(sub),
    other => anyhow::bail!("unknown schema subcommand `{other}`"),
  }
}

fn validate(matches: &ArgMatches) -> Result<()> {
  let path = source::resolve(matches.get_one::<String>("path").map(String::as_str))?;
  let json = matches.get_flag("json");
  match schema::load(&path) {
    Ok(loaded) => {
      if json {
        let output = serde_json::json!({
          "valid": true,
          "warnings": loaded.diagnostics.warnings,
          "objects": object_counts(&loaded.ir),
        });
        println!("{}", serde_json::to_string(&output)?);
      } else {
        for warning in &loaded.diagnostics.warnings {
          eprintln!("warning: {warning}");
        }
        println!(
          "schema valid: {} table(s), {} type(s), {} function(s)",
          loaded.ir.tables.len(),
          loaded.ir.enums.len()
            + loaded.ir.domains.len()
            + loaded.ir.composites.len()
            + loaded.ir.ranges.len(),
          loaded.ir.functions.len() + loaded.ir.procedures.len()
        );
      }
      Ok(())
    },
    Err(error) => {
      if json {
        let output = serde_json::json!({
          "valid": false,
          "error": error.to_string(),
        });
        println!("{}", serde_json::to_string(&output)?);
      }
      Err(error.into())
    },
  }
}

fn lint(matches: &ArgMatches) -> Result<()> {
  let path = source::resolve(matches.get_one::<String>("path").map(String::as_str))?;
  anyhow::ensure!(path.is_file(), "`schema lint` expects a file");
  let warnings = schema::lint::lint_path(&path)?;
  if matches.get_flag("json") {
    println!(
      "{}",
      serde_json::to_string(&serde_json::json!({
        "valid": true,
        "warnings": warnings,
      }))?
    );
  } else {
    for warning in &warnings {
      eprintln!(
        "warning: {}:{}:{}: {}",
        warning.file, warning.line, warning.column, warning.message
      );
    }
    println!("lint complete: {} warning(s)", warnings.len());
  }
  Ok(())
}

fn sql(matches: &ArgMatches) -> Result<()> {
  let path = source::resolve(matches.get_one::<String>("path").map(String::as_str))?;
  let dialect = matches.get_one::<String>("dialect").expect("dialect");
  let loaded = schema::load(&path)?;
  for warning in &loaded.diagnostics.warnings {
    eprintln!("warning: {warning}");
  }
  let sql = schema::create_sql_for(dialect, &loaded.ir)?;
  write_or_print(matches.get_one::<String>("output"), &sql)
}

fn format(matches: &ArgMatches) -> Result<()> {
  let path = source::resolve(matches.get_one::<String>("path").map(String::as_str))?;
  anyhow::ensure!(path.is_file(), "`schema format` expects a file");
  let raw =
    fs::read_to_string(&path).with_context(|| format!("failed to read `{}`", path.to_string_lossy()))?;
  let formatted = if path.extension().and_then(|extension| extension.to_str()) == Some("midas") {
    schema::midas::format_str(&raw, &path)?
  } else {
    schema::format::format_str(&raw)?
  };
  if matches.get_flag("check") {
    anyhow::ensure!(
      raw == formatted,
      "`{}` is not canonically formatted",
      path.to_string_lossy()
    );
    return Ok(());
  }
  print!("{formatted}");
  Ok(())
}

fn convert(matches: &ArgMatches) -> Result<()> {
  let path = source::resolve(matches.get_one::<String>("path").map(String::as_str))?;
  anyhow::ensure!(path.is_file(), "`schema convert` expects a file");
  let from = match matches.get_one::<String>("from").map(String::as_str) {
    Some(value) => value.to_string(),
    None => match path.extension().and_then(|extension| extension.to_str()) {
      Some("midas") => "midas".to_string(),
      Some("toml") => "toml".to_string(),
      _ => anyhow::bail!("cannot infer `--from`; pass `--from toml|midas`"),
    },
  };
  let to = matches.get_one::<String>("to").context("--to is required")?;
  let text = match (from.as_str(), to.as_str()) {
    ("toml", "midas") => {
      let ast = schema::parse::parse_file(&path)?;
      schema::midas::write_ast(&ast, &schema::midas::Comments::default())
    },
    ("midas", "midas") => {
      let raw = fs::read_to_string(&path)?;
      schema::midas::format_str(&raw, &path)?
    },
    ("toml", "toml") => {
      let raw = fs::read_to_string(&path)?;
      schema::format::format_str(&raw)?
    },
    ("midas", "toml") => {
      let ast = schema::midas::parse_file(&path)?.ast;
      let ir = schema::resolve::resolve(ast)?;
      schema::to_toml(&ir)?
    },
    _ => anyhow::bail!("unsupported conversion `{from}` -> `{to}`"),
  };
  write_or_print(matches.get_one::<String>("output"), &text)
}

fn json_schema(matches: &ArgMatches) -> Result<()> {
  let schema = schema::json_schema()?;
  let mut text = serde_json::to_string_pretty(&schema)?;
  text.push('\n');
  write_or_print(matches.get_one::<String>("output"), &text)
}

fn write_or_print(output: Option<&String>, text: &str) -> Result<()> {
  match output {
    Some(path) => fs::write(path, text).with_context(|| format!("failed to write `{path}`"))?,
    None => print!("{text}"),
  }
  Ok(())
}

fn object_counts(schema: &schema::ir::Schema) -> serde_json::Value {
  serde_json::json!({
    "schemas": schema.schemas.len(),
    "extensions": schema.extensions.len(),
    "enums": schema.enums.len(),
    "domains": schema.domains.len(),
    "composites": schema.composites.len(),
    "ranges": schema.ranges.len(),
    "collations": schema.collations.len(),
    "sequences": schema.sequences.len(),
    "tables": schema.tables.len(),
    "views": schema.views.len(),
    "functions": schema.functions.len(),
    "procedures": schema.procedures.len(),
    "triggers": schema.triggers.len(),
    "policies": schema.policies.len(),
    "roles": schema.roles.len(),
    "grants": schema.grants.len(),
    "default_privileges": schema.default_privileges.len(),
    "publications": schema.publications.len(),
    "subscriptions": schema.subscriptions.len(),
    "statistics": schema.statistics.len(),
    "raw": schema.raw.len(),
    "ignores": schema.ignores.len(),
  })
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn owns_only_schema() {
    assert!(owns("schema"));
    assert!(!owns("generate"));
  }

  #[test]
  fn command_group_has_expected_subcommands() {
    let app = register(Command::new("midas"));
    let schema = app
      .get_subcommands()
      .find(|command| command.get_name() == "schema")
      .expect("schema command");
    let names = schema
      .get_subcommands()
      .map(|command| command.get_name())
      .collect::<Vec<_>>();
    for expected in ["validate", "lint", "sql", "format", "convert", "json-schema"] {
      assert!(names.contains(&expected), "missing `{expected}`");
    }
  }
}
