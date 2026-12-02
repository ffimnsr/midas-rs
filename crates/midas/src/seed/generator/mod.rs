//! Deterministic generator composition.

pub mod builtin;
mod data;

pub use builtin::Provider;

use crate::seed::rng::Rng;
use crate::seed::schema::SeedType;
use crate::seed::time::CivilTime;
use crate::seed::value::SeedValue;
use crate::{
  Error,
  Result,
};

/// Whether a generator name is part of the v1 contract.
pub fn is_known_generator(name: &str) -> bool {
  builtin::is_known(name)
}

/// A column-bound generator with nullability applied.
#[derive(Debug, Clone)]
pub struct ColumnGenerator {
  /// Qualified table name for error context.
  pub table: String,
  /// Column name for error context.
  pub column: String,
  /// Column type.
  pub ty: SeedType,
  /// NULL probability in basis points. Zero for non-null columns.
  pub null_bp: u32,
  /// Value provider.
  pub provider: Provider,
  /// Deterministic reference time.
  pub reference: CivilTime,
}

impl ColumnGenerator {
  /// Build a column generator.
  pub fn new(
    table: impl Into<String>,
    column: impl Into<String>,
    ty: SeedType,
    null_bp: u32,
    provider: Provider,
    reference: CivilTime,
  ) -> Self {
    Self {
      table: table.into(),
      column: column.into(),
      ty,
      null_bp,
      provider,
      reference,
    }
  }

  /// Produce one value, honoring NULL probability.
  pub fn generate(&mut self, rng: &mut Rng) -> Result<SeedValue> {
    if self.provider.skips() {
      return Err(Error::seed(format!(
        "column `{}.{}` uses the skip provider and must not be generated",
        self.table, self.column
      )));
    }
    if self.provider.forces_null() {
      return Ok(SeedValue::Null);
    }
    if self.null_bp > 0 && rng.chance_bp(self.null_bp) {
      return Ok(SeedValue::Null);
    }
    self.provider.generate(rng, self.reference, &self.ty)
  }
}

#[cfg(test)]
mod tests {
  use super::*;
  use crate::seed::config::GeneratorSpec;

  fn reference() -> CivilTime {
    crate::seed::time::parse_rfc3339("2025-01-01T00:00:00Z").expect("reference")
  }

  #[test]
  fn null_probability_is_applied() {
    let ty = SeedType::Int;
    let provider = Provider::from_spec(&GeneratorSpec::named("int"), &ty).expect("int");
    let mut generator = ColumnGenerator::new("t", "c", ty, 10_000, provider, reference());
    let mut rng = Rng::stream(1, &["t", "c"]);
    for _ in 0..10 {
      assert_eq!(generator.generate(&mut rng).expect("value"), SeedValue::Null);
    }

    let ty = SeedType::Int;
    let provider = Provider::from_spec(&GeneratorSpec::named("int"), &ty).expect("int");
    let mut generator = ColumnGenerator::new("t", "c", ty, 0, provider, reference());
    for _ in 0..10 {
      assert!(!generator.generate(&mut rng).expect("value").is_null());
    }
  }

  #[test]
  fn forced_null_ignores_zero_probability() {
    let ty = SeedType::Int;
    let provider = Provider::from_spec(&GeneratorSpec::named("null"), &ty).expect("null");
    let mut generator = ColumnGenerator::new("t", "c", ty, 0, provider, reference());
    let mut rng = Rng::stream(1, &["t", "c"]);
    assert_eq!(generator.generate(&mut rng).expect("value"), SeedValue::Null);
  }

  #[test]
  fn skipped_columns_error_when_generated() {
    let ty = SeedType::Int;
    let provider = Provider::from_spec(&GeneratorSpec::named("skip"), &ty).expect("skip");
    let mut generator = ColumnGenerator::new("t", "c", ty, 0, provider, reference());
    let mut rng = Rng::stream(1, &["t", "c"]);
    assert!(generator.generate(&mut rng).is_err());
  }
}
