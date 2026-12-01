//! TOML parsing and multi-file schema merging.

use std::collections::BTreeMap;
use std::path::{
  Path,
  PathBuf,
};

use super::ast::{
  File,
  Function,
  Procedure,
  Project,
};
use crate::{
  Error,
  Result,
};

/// Parse one TOML schema file.
pub fn parse_file(path: &Path) -> Result<File> {
  let raw = std::fs::read_to_string(path)?;
  parse_str(&raw, path)
}

/// Parse schema text with diagnostics attributed to `path`.
pub fn parse_str(raw: &str, path: &Path) -> Result<File> {
  let file: File =
    toml::from_str(raw).map_err(|error| Error::Schema(format!("{}: {error}", path.to_string_lossy())))?;
  check_version(file.version, path)?;
  Ok(file)
}

/// Parse every `*.toml` file in a directory in filename order and merge them.
pub fn parse_dir(path: &Path) -> Result<File> {
  let mut entries = std::fs::read_dir(path)?
    .filter_map(|entry| entry.ok())
    .map(|entry| entry.path())
    .filter(|path| path.extension().and_then(|extension| extension.to_str()) == Some("toml"))
    .collect::<Vec<_>>();
  entries.sort();

  let mut merged = File {
    version: 0,
    ..File::default()
  };
  let mut seen: BTreeMap<(&'static str, String), PathBuf> = BTreeMap::new();
  let mut project: Option<(Project, PathBuf)> = None;
  let mut version: Option<(u32, PathBuf)> = None;

  for entry in entries {
    let file = parse_file(&entry)?;

    match &version {
      Some((value, source)) if *value != file.version => {
        return Err(Error::Schema(format!(
          "schema version {} in `{}` conflicts with version {} in `{}`",
          file.version,
          entry.to_string_lossy(),
          value,
          source.to_string_lossy()
        )));
      },
      Some(_) => {},
      None => version = Some((file.version, entry.clone())),
    }

    if file.project != Project::default() {
      if let Some((_, source)) = &project {
        return Err(Error::Schema(format!(
          "duplicate [project] in `{}` and `{}`",
          source.to_string_lossy(),
          entry.to_string_lossy()
        )));
      }
      project = Some((file.project.clone(), entry.clone()));
    }

    merge(
      &mut merged.schema,
      file.schema,
      "schema",
      &mut seen,
      &entry,
      |item| Ok(item.name.clone()),
    )?;
    merge(
      &mut merged.extension,
      file.extension,
      "extension",
      &mut seen,
      &entry,
      |item| Ok(item.name.clone()),
    )?;
    merge(&mut merged.enums, file.enums, "enum", &mut seen, &entry, |item| {
      Ok(full_name(item.schema.as_deref(), &item.name))
    })?;
    merge(
      &mut merged.domain,
      file.domain,
      "domain",
      &mut seen,
      &entry,
      |item| Ok(full_name(item.schema.as_deref(), &item.name)),
    )?;
    merge(
      &mut merged.composite,
      file.composite,
      "composite",
      &mut seen,
      &entry,
      |item| Ok(full_name(item.schema.as_deref(), &item.name)),
    )?;
    merge(
      &mut merged.range,
      file.range,
      "range",
      &mut seen,
      &entry,
      |item| Ok(full_name(item.schema.as_deref(), &item.name)),
    )?;
    merge(
      &mut merged.collation,
      file.collation,
      "collation",
      &mut seen,
      &entry,
      |item| Ok(full_name(item.schema.as_deref(), &item.name)),
    )?;
    merge(
      &mut merged.sequence,
      file.sequence,
      "sequence",
      &mut seen,
      &entry,
      |item| Ok(full_name(item.schema.as_deref(), &item.name)),
    )?;
    merge(
      &mut merged.table,
      file.table,
      "table",
      &mut seen,
      &entry,
      |item| Ok(full_name(item.schema.as_deref(), &item.name)),
    )?;
    merge(&mut merged.view, file.view, "view", &mut seen, &entry, |item| {
      Ok(full_name(item.schema.as_deref(), &item.name))
    })?;
    merge(
      &mut merged.function,
      file.function,
      "function",
      &mut seen,
      &entry,
      function_key,
    )?;
    merge(
      &mut merged.procedure,
      file.procedure,
      "procedure",
      &mut seen,
      &entry,
      procedure_key,
    )?;
    merge(
      &mut merged.trigger,
      file.trigger,
      "trigger",
      &mut seen,
      &entry,
      |item| Ok(full_name(item.schema.as_deref(), &item.name)),
    )?;
    merge(
      &mut merged.policy,
      file.policy,
      "policy",
      &mut seen,
      &entry,
      |item| Ok(full_name(item.schema.as_deref(), &item.name)),
    )?;
    merge(&mut merged.role, file.role, "role", &mut seen, &entry, |item| {
      Ok(item.name.clone())
    })?;
    merge(
      &mut merged.grant,
      file.grant,
      "grant",
      &mut seen,
      &entry,
      |item| Ok(format!("{}->{}", item.on, item.to.join(","))),
    )?;
    merge(
      &mut merged.default_privilege,
      file.default_privilege,
      "default_privilege",
      &mut seen,
      &entry,
      |item| {
        Ok(format!(
          "{}:{}->{}",
          item.in_schema,
          item.on_type,
          item.to.join(",")
        ))
      },
    )?;
    merge(
      &mut merged.publication,
      file.publication,
      "publication",
      &mut seen,
      &entry,
      |item| Ok(item.name.clone()),
    )?;
    merge(
      &mut merged.subscription,
      file.subscription,
      "subscription",
      &mut seen,
      &entry,
      |item| Ok(item.name.clone()),
    )?;
    merge(
      &mut merged.statistics,
      file.statistics,
      "statistics",
      &mut seen,
      &entry,
      |item| Ok(full_name(item.schema.as_deref(), &item.name)),
    )?;
    merge(&mut merged.raw, file.raw, "raw", &mut seen, &entry, |item| {
      Ok(item.name.clone())
    })?;
    merge(
      &mut merged.ignore,
      file.ignore,
      "ignore",
      &mut seen,
      &entry,
      |item| Ok(format!("{}:{}", item.object, item.name)),
    )?;
  }

  let (version, _) = version.ok_or_else(|| Error::Schema("schema directory is empty".to_string()))?;
  merged.version = version;
  if let Some((project, _)) = project {
    merged.project = project;
  }
  check_version(merged.version, path)?;
  Ok(merged)
}

fn merge<T>(
  target: &mut Vec<T>,
  incoming: Vec<T>,
  kind: &'static str,
  seen: &mut BTreeMap<(&'static str, String), PathBuf>,
  path: &Path,
  key: impl Fn(&T) -> Result<String>,
) -> Result<()> {
  for item in incoming {
    let key = key(&item)?;
    if let Some(previous) = seen.insert((kind, key.clone()), path.to_path_buf()) {
      return Err(Error::Schema(format!(
        "duplicate {kind} `{key}` in `{}` and `{}`",
        previous.to_string_lossy(),
        path.to_string_lossy()
      )));
    }
    target.push(item);
  }
  Ok(())
}

fn full_name(schema: Option<&str>, name: &str) -> String {
  match schema {
    Some(schema) if !name.contains('.') => format!("{schema}.{name}"),
    _ => name.to_string(),
  }
}

fn function_key(function: &Function) -> Result<String> {
  Ok(format!(
    "{}({})",
    full_name(function.schema.as_deref(), &function.name),
    function
      .args
      .iter()
      .map(|arg| arg.ty.as_str())
      .collect::<Vec<_>>()
      .join(",")
  ))
}

fn procedure_key(procedure: &Procedure) -> Result<String> {
  Ok(format!(
    "{}({})",
    full_name(procedure.schema.as_deref(), &procedure.name),
    procedure
      .args
      .iter()
      .map(|arg| arg.ty.as_str())
      .collect::<Vec<_>>()
      .join(",")
  ))
}

fn check_version(version: u32, path: &Path) -> Result<()> {
  if version == 1 {
    return Ok(());
  }
  if version == 0 {
    return Err(Error::Unsupported(format!(
      "schema in `{}` is missing `version`; supported version is 1",
      path.to_string_lossy()
    )));
  }
  Err(Error::Unsupported(format!(
    "schema version {version} in `{}`; supported version is 1",
    path.to_string_lossy()
  )))
}

#[cfg(test)]
mod tests {
  use super::*;

  fn write(dir: &Path, name: &str, contents: &str) {
    std::fs::write(dir.join(name), contents).expect("write schema file");
  }

  #[test]
  fn file_parses() {
    let dir = tempfile::tempdir().expect("temp dir");
    let path = dir.path().join("schema.toml");
    write(
      dir.path(),
      "schema.toml",
      "version = 1\n[[table]]\nname = \"users\"\nschema = \"app\"\n[[table.column]]\nname = \"id\"\ntype = \"bigint\"\n",
    );
    let file = parse_file(&path).expect("parse");
    assert_eq!(file.table.len(), 1);
    assert_eq!(file.table[0].column[0].name, "id");
  }

  #[test]
  fn unknown_fields_report_the_field_and_line() {
    let dir = tempfile::tempdir().expect("temp dir");
    let path = dir.path().join("schema.toml");
    write(
      dir.path(),
      "schema.toml",
      "version = 1\n[[table]]\nname = \"users\"\nbogus = true\n",
    );
    let error = parse_file(&path).expect_err("unknown field");
    let message = error.to_string();
    assert!(message.contains("bogus"), "{message}");
    assert!(message.contains("line 4"), "{message}");
  }

  #[test]
  fn directory_merge_preserves_order_and_rejects_duplicates() {
    let dir = tempfile::tempdir().expect("temp dir");
    write(
      dir.path(),
      "00_schema.toml",
      "version = 1\n[[table]]\nschema = \"app\"\nname = \"users\"\n[[table.column]]\nname = \"first\"\ntype = \"text\"\n",
    );
    write(
      dir.path(),
      "10_columns.toml",
      "version = 1\n[[table]]\nschema = \"app\"\nname = \"users\"\n[[table.column]]\nname = \"second\"\ntype = \"text\"\n",
    );
    let error = parse_dir(dir.path()).expect_err("duplicate table");
    let message = error.to_string();
    assert!(message.contains("00_schema.toml"), "{message}");
    assert!(message.contains("10_columns.toml"), "{message}");
  }

  #[test]
  fn versions_other_than_one_are_unsupported() {
    let error = parse_str("version = 2\n", Path::new("schema.toml")).expect_err("version");
    assert!(matches!(error, Error::Unsupported(_)));
    assert!(error.to_string().contains("version 2"));
  }

  #[test]
  fn duplicate_top_level_keys_are_rejected() {
    let error = parse_str("version = 1\nversion = 1\n", Path::new("schema.toml")).expect_err("duplicate key");
    let message = error.to_string();
    assert!(message.contains("duplicate key"), "{message}");
    assert!(message.contains("schema.toml"), "{message}");
  }

  #[test]
  fn a_missing_version_is_rejected() {
    let error =
      parse_str("[[table]]\nname = \"users\"\n", Path::new("schema.toml")).expect_err("missing version");
    assert!(matches!(error, Error::Unsupported(_)));
    assert!(error.to_string().contains("missing `version`"), "{error}");
  }

  #[test]
  fn directory_merge_preserves_file_order_and_column_order() {
    let dir = tempfile::tempdir().expect("temp dir");
    write(
      dir.path(),
      "10_events.toml",
      "version = 1\n[[table]]\nschema = \"app\"\nname = \"events\"\n\
       [[table.column]]\nname = \"second\"\ntype = \"text\"\n\
       [[table.column]]\nname = \"first\"\ntype = \"text\"\n",
    );
    write(
      dir.path(),
      "20_users.toml",
      "version = 1\n[[table]]\nschema = \"app\"\nname = \"users\"\n\
       [[table.column]]\nname = \"id\"\ntype = \"bigint\"\n",
    );
    let file = parse_dir(dir.path()).expect("merge");
    let names = file
      .table
      .iter()
      .map(|table| table.name.as_str())
      .collect::<Vec<_>>();
    assert_eq!(names, ["events", "users"]);
    let columns = file.table[0]
      .column
      .iter()
      .map(|column| column.name.as_str())
      .collect::<Vec<_>>();
    assert_eq!(columns, ["second", "first"]);
  }
}
