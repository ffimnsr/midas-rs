//! Schema DSL: parse, resolve, validate, format, and emit Postgres DDL.

pub mod ast;
pub mod diff;
pub mod emit;
pub mod expr;
pub mod format;
pub mod introspect;
pub mod ir;
pub mod lint;
pub mod midas;
pub mod naming;
pub mod parse;
pub mod plan;
pub mod resolve;
pub mod shadow;
pub mod state;
pub mod types;
pub mod validate;
pub mod write;

use std::path::Path;

use crate::{
  Error,
  Result,
};

/// A loaded and validated schema.
#[derive(Debug, Clone)]
pub struct LoadedSchema {
  /// Parsed schema AST (TOML or `schema.midas`).
  pub ast: ast::File,
  /// Resolved IR.
  pub ir: ir::Schema,
  /// Validation diagnostics.
  pub diagnostics: validate::Diagnostics,
}

/// Load a schema file or directory and validate it.
pub fn load(path: &Path) -> Result<LoadedSchema> {
  let ast = parse_path(path)?;
  let ir = resolve::resolve(ast.clone())?;
  let diagnostics = validate::validate(&ir)?;
  Ok(LoadedSchema { ast, ir, diagnostics })
}

/// Load only the resolved IR.
pub fn load_ir(path: &Path) -> Result<ir::Schema> {
  Ok(load(path)?.ir)
}

/// Parse a file or directory.
///
/// Files are parsed by extension: `.midas` uses the `schema.midas` front-end,
/// everything else is treated as TOML. Directories merge `*.toml` files only.
pub fn parse_path(path: &Path) -> Result<ast::File> {
  if path.is_dir() {
    parse::parse_dir(path)
  } else if path.is_file() {
    if path.extension().and_then(|extension| extension.to_str()) == Some("midas") {
      Ok(midas::parse_file(path)?.ast)
    } else {
      parse::parse_file(path)
    }
  } else {
    Err(Error::Schema(format!(
      "schema path `{}` does not exist",
      path.to_string_lossy()
    )))
  }
}

/// Render the IR as canonical TOML.
pub fn to_toml(schema: &ir::Schema) -> Result<String> {
  write::to_toml(schema)
}

/// Emit create-from-empty SQL for a specific dialect.
///
/// Only Postgres is implemented today. Other dialects return
/// [`Error::UnsupportedFeature`] so callers can surface a precise diagnostic.
pub fn create_sql_for(dialect: &str, schema: &ir::Schema) -> Result<String> {
  match dialect {
    "postgres" => create_sql(schema),
    "sqlite" => Err(Error::unsupported_feature("sqlite", "schema DSL emission")),
    "mysql" => Err(Error::unsupported_feature("mysql", "schema DSL emission")),
    other => Err(Error::Unsupported(format!(
      "unsupported schema dialect `{other}`"
    ))),
  }
}

/// Emit create-from-empty SQL.
pub fn create_sql(schema: &ir::Schema) -> Result<String> {
  emit::create_sql(schema)
}

/// Compute changes between two schemas.
pub fn diff(current: &ir::Schema, desired: &ir::Schema) -> Vec<diff::Change> {
  diff::diff(current, desired)
}

/// Compute an ordered plan between two schemas.
pub fn plan(current: &ir::Schema, desired: &ir::Schema) -> plan::Plan {
  plan::Plan::between(current, desired)
}

/// Emit UP and DOWN SQL for a plan.
pub fn migration_sql(plan: &plan::Plan) -> String {
  emit::alter::migration(plan)
}

/// Return the JSON Schema for the TOML DSL.
pub fn json_schema() -> Result<serde_json::Value> {
  let schema = schemars::schema_for!(ast::File);
  let mut value = serde_json::to_value(schema)
    .map_err(|error| Error::Schema(format!("failed to serialize JSON schema: {error}")))?;
  let object = value
    .as_object_mut()
    .ok_or_else(|| Error::Schema("JSON schema root must be an object".to_string()))?;
  object.insert(
    "$id".to_string(),
    serde_json::Value::String("https://github.com/ffimnsr/midas-rs/schemas/schema.schema.json".to_string()),
  );
  object.insert(
    "title".to_string(),
    serde_json::Value::String("Midas schema file".to_string()),
  );
  object.insert("x-midas-dsl-version".to_string(), serde_json::Value::from(1));
  Ok(value)
}
