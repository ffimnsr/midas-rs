//! SQL emission for the schema IR.

pub mod alter;
pub mod postgres;

use crate::Result;

use super::ir;

/// Emit create-from-empty SQL for the configured dialect.
pub fn create_sql(schema: &ir::Schema) -> Result<String> {
  match schema.project.dialect.as_str() {
    "postgres" => Ok(postgres::create_from_empty(schema)),
    other => Err(crate::Error::Unsupported(format!(
      "schema emission for dialect `{other}`"
    ))),
  }
}
