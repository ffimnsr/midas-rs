//! `seed.toml` contract, strict parsing, and resolved seed settings.
//!
//! Seeds are data, not schema. The file never contains DDL or executable
//! expressions, and every semantic error names the file, line, column, and
//! offending key.

use std::collections::BTreeMap;
use std::path::{
  Path,
  PathBuf,
};

use indexmap::IndexMap;
use serde::{
  de,
  Deserialize,
  Deserializer,
  Serialize,
  Serializer,
};
use toml::Spanned;

use crate::seed::schema::SeedTableName;
use crate::seed::time;
use crate::{
  Error,
  Result,
};

/// Default seed file name.
pub const DEFAULT_SEED_FILE: &str = "seed.toml";
/// Default master seed.
pub const DEFAULT_MASTER_SEED: u64 = 1;
/// Default deterministic reference time.
pub const DEFAULT_REFERENCE_TIME: &str = "2025-01-01T00:00:00Z";
/// Default NULL probability in basis points.
pub const DEFAULT_NULL_PROBABILITY_BP: u32 = 1_000;
/// Default generated rows per table.
pub const DEFAULT_ROWS_PER_TABLE: u64 = 10_000;
/// Default generated rows across the whole plan.
pub const DEFAULT_TOTAL_ROWS: u64 = 100_000;
/// Default insert batch size.
pub const DEFAULT_BATCH_SIZE: usize = 500;
/// Default uniqueness retry budget.
pub const DEFAULT_RETRY_BUDGET: usize = 100;
/// Default bound on existing key rows sampled from a target table.
pub const DEFAULT_EXISTING_BOUND: usize = 100_000;
/// Maximum accepted seed file size.
pub const MAX_SEED_FILE_SIZE: u64 = 1024 * 1024;

/// Resolved `[seed]` settings.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SeedSettings {
  /// Seed file path.
  pub file: PathBuf,
  /// Master seed.
  pub master_seed: u64,
  /// Canonical reference time.
  pub reference_time: String,
  /// NULL probability in basis points.
  pub null_probability_bp: u32,
  /// Generated row limit per table.
  pub max_rows_per_table: u64,
  /// Generated row limit for the whole plan.
  pub max_total_rows: u64,
  /// Insert batch size.
  pub batch_size: usize,
  /// Uniqueness retry budget.
  pub retry_budget: usize,
  /// Existing key sample bound.
  pub existing_bound: usize,
}

impl Default for SeedSettings {
  fn default() -> Self {
    Self {
      file: PathBuf::from(DEFAULT_SEED_FILE),
      master_seed: DEFAULT_MASTER_SEED,
      reference_time: DEFAULT_REFERENCE_TIME.to_string(),
      null_probability_bp: DEFAULT_NULL_PROBABILITY_BP,
      max_rows_per_table: DEFAULT_ROWS_PER_TABLE,
      max_total_rows: DEFAULT_TOTAL_ROWS,
      batch_size: DEFAULT_BATCH_SIZE,
      retry_budget: DEFAULT_RETRY_BUDGET,
      existing_bound: DEFAULT_EXISTING_BOUND,
    }
  }
}

impl SeedSettings {
  /// Parse the configured reference time.
  pub fn reference(&self) -> Result<time::CivilTime> {
    time::parse_rfc3339(&self.reference_time)
  }

  /// Validate resolved settings.
  pub fn validate(&self) -> Result<()> {
    if self.null_probability_bp > 10_000 {
      return Err(Error::config("seed null_probability must be between 0.0 and 1.0"));
    }
    if self.max_rows_per_table == 0 {
      return Err(Error::config("seed max_rows_per_table must be greater than zero"));
    }
    if self.max_total_rows == 0 {
      return Err(Error::config("seed max_total_rows must be greater than zero"));
    }
    if self.batch_size == 0 {
      return Err(Error::config("seed batch_size must be greater than zero"));
    }
    time::parse_rfc3339(&self.reference_time)
      .map_err(|error| Error::config(format!("seed reference_time is invalid: {error}")))?;
    Ok(())
  }
}

/// Raw `[seed]` table in `midas.toml`.
///
/// The probability is stored as basis points internally so [`crate::config::Config`]
/// can stay `Eq`; it is read and written as a decimal fraction.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SeedConfig {
  /// Seed file path.
  pub file: Option<PathBuf>,
  /// Master seed.
  pub seed: Option<u64>,
  /// Reference time in RFC 3339 form.
  pub reference_time: Option<String>,
  /// NULL probability, `0.0..=1.0`.
  #[serde(
    default,
    deserialize_with = "deserialize_basis_points",
    serialize_with = "serialize_basis_points"
  )]
  pub null_probability: Option<u32>,
  /// Generated row limit per table.
  pub max_rows_per_table: Option<u64>,
  /// Generated row limit for the whole plan.
  pub max_total_rows: Option<u64>,
  /// Insert batch size.
  pub batch_size: Option<usize>,
}

impl SeedConfig {
  /// Merge this table over the resolved defaults.
  pub fn apply_to(&self, settings: &mut SeedSettings) {
    if let Some(file) = &self.file {
      settings.file = file.clone();
    }
    if let Some(seed) = self.seed {
      settings.master_seed = seed;
    }
    if let Some(reference_time) = &self.reference_time {
      settings.reference_time = reference_time.clone();
    }
    if let Some(probability) = self.null_probability {
      settings.null_probability_bp = probability;
    }
    if let Some(limit) = self.max_rows_per_table {
      settings.max_rows_per_table = limit;
    }
    if let Some(limit) = self.max_total_rows {
      settings.max_total_rows = limit;
    }
    if let Some(batch_size) = self.batch_size {
      settings.batch_size = batch_size;
    }
  }

  /// Validate the table in isolation.
  pub fn validate(&self) -> Result<()> {
    if self.null_probability.is_some_and(|value| value > 10_000) {
      return Err(Error::config("seed null_probability must be between 0.0 and 1.0"));
    }
    if self.max_rows_per_table.is_some_and(|value| value == 0) {
      return Err(Error::config("seed max_rows_per_table must be greater than zero"));
    }
    if self.max_total_rows.is_some_and(|value| value == 0) {
      return Err(Error::config("seed max_total_rows must be greater than zero"));
    }
    if self.batch_size.is_some_and(|value| value == 0) {
      return Err(Error::config("seed batch_size must be greater than zero"));
    }
    if let Some(reference_time) = &self.reference_time {
      time::parse_rfc3339(reference_time)
        .map_err(|error| Error::config(format!("seed reference_time is invalid: {error}")))?;
    }
    Ok(())
  }
}

fn deserialize_basis_points<'de, D>(deserializer: D) -> std::result::Result<Option<u32>, D::Error>
where
  D: Deserializer<'de>,
{
  struct ProbabilityVisitor;

  impl<'de> de::Visitor<'de> for ProbabilityVisitor {
    type Value = Option<u32>;

    fn expecting(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
      formatter.write_str("a probability between 0.0 and 1.0")
    }

    fn visit_none<E>(self) -> std::result::Result<Self::Value, E> {
      Ok(None)
    }

    fn visit_some<D>(self, deserializer: D) -> std::result::Result<Self::Value, D::Error>
    where
      D: Deserializer<'de>,
    {
      deserializer.deserialize_any(self)
    }

    fn visit_unit<E>(self) -> std::result::Result<Self::Value, E> {
      Ok(None)
    }

    fn visit_f64<E>(self, value: f64) -> std::result::Result<Self::Value, E>
    where
      E: de::Error,
    {
      if !(0.0..=1.0).contains(&value) {
        return Err(E::custom("null_probability must be between 0.0 and 1.0"));
      }
      Ok(Some((value * 10_000.0).round() as u32))
    }

    fn visit_i64<E>(self, value: i64) -> std::result::Result<Self::Value, E>
    where
      E: de::Error,
    {
      self.visit_f64(value as f64)
    }

    fn visit_u64<E>(self, value: u64) -> std::result::Result<Self::Value, E>
    where
      E: de::Error,
    {
      self.visit_f64(value as f64)
    }
  }

  deserializer.deserialize_option(ProbabilityVisitor)
}

fn serialize_basis_points<S>(value: &Option<u32>, serializer: S) -> std::result::Result<S::Ok, S::Error>
where
  S: Serializer,
{
  match value {
    Some(basis_points) => serializer.serialize_f64(f64::from(*basis_points) / 10_000.0),
    None => serializer.serialize_none(),
  }
}

/// A duplicate-free `seed.toml`.
#[derive(Debug, Clone, PartialEq)]
pub struct SeedFile {
  /// DSL version. Always 1 after validation.
  pub version: u32,
  /// Entries in file order.
  pub entries: Vec<SeedEntry>,
}

impl SeedFile {
  /// Load and validate a seed file.
  pub fn load(path: &Path, settings: &SeedSettings) -> Result<Self> {
    let metadata = std::fs::metadata(path).map_err(|error| {
      if error.kind() == std::io::ErrorKind::NotFound {
        Error::seed(format!("seed file `{}` does not exist", path.to_string_lossy()))
      } else {
        Error::Io(error)
      }
    })?;
    if metadata.len() > MAX_SEED_FILE_SIZE {
      return Err(Error::seed(format!(
        "seed file `{}` is larger than the {MAX_SEED_FILE_SIZE}-byte limit",
        path.to_string_lossy()
      )));
    }
    let raw = std::fs::read_to_string(path)?;
    Self::parse_str(&raw, path, settings)
  }

  /// Parse and validate seed text.
  pub fn parse_str(raw: &str, path: &Path, settings: &SeedSettings) -> Result<Self> {
    let parsed: RawSeedFile =
      toml::from_str(raw).map_err(|error| Error::seed(format!("{}: {error}", path.to_string_lossy())))?;
    if parsed.version != 1 {
      return Err(Error::Unsupported(format!(
        "seed file version {} is not supported; expected version 1",
        parsed.version
      )));
    }

    let mut entries = Vec::with_capacity(parsed.seed.len());
    let mut seen: BTreeMap<String, usize> = BTreeMap::new();
    for raw_entry in parsed.seed {
      let span = span_of(raw, &raw_entry.table);
      let table_text = raw_entry.table.get_ref().clone();
      if let Some(previous_line) = seen.insert(table_text.clone(), span.line) {
        return Err(attributed(
          path,
          span,
          format!("duplicate seed entry for table `{table_text}` (already defined on line {previous_line})"),
        ));
      }

      let rows = raw_entry.rows.map(|rows| rows.get_ref().clone());
      let count = raw_entry.count.map(|count| *count.get_ref());
      match (&rows, &count) {
        (Some(_), Some(_)) => {
          return Err(attributed(
            path,
            span,
            format!("seed entry `{table_text}` must set exactly one of `rows` or `count`"),
          ));
        },
        (None, None) => {
          return Err(attributed(
            path,
            span,
            format!("seed entry `{table_text}` must set exactly one of `rows` or `count`"),
          ));
        },
        _ => {},
      }
      if count == Some(0) {
        return Err(attributed(
          path,
          span,
          format!("seed entry `{table_text}` count must be greater than zero"),
        ));
      }
      if rows.as_ref().is_some_and(Vec::is_empty) {
        return Err(attributed(
          path,
          span,
          format!("seed entry `{table_text}` rows must not be empty"),
        ));
      }
      if let Some(rows) = &rows {
        if rows.len() as u64 > settings.max_rows_per_table {
          return Err(attributed(
            path,
            span,
            format!(
              "seed entry `{table_text}` has {} explicit rows, above the {} row limit",
              rows.len(),
              settings.max_rows_per_table
            ),
          ));
        }
      }

      let mut faker = BTreeMap::new();
      if let Some(raw_faker) = raw_entry.faker {
        for (column, value) in raw_faker.get_ref() {
          if column.trim().is_empty() {
            return Err(attributed(
              path,
              span,
              format!("seed entry `{table_text}` has an empty faker column name"),
            ));
          }
          let spec = GeneratorSpec::parse(value.get_ref(), span_of(raw, value)).map_err(|message| {
            attributed(
              path,
              span,
              format!("seed entry `{table_text}` column `{column}`: {message}"),
            )
          })?;
          if faker.insert(column.clone(), spec).is_some() {
            return Err(attributed(
              path,
              span,
              format!("seed entry `{table_text}` repeats faker column `{column}`"),
            ));
          }
        }
      }

      let mut nulls = BTreeMap::new();
      if let Some(raw_nulls) = raw_entry.nulls {
        for (column, probability) in raw_nulls {
          let value = *probability.get_ref();
          if !(0.0..=1.0).contains(&value) {
            let location = span_of(raw, &probability);
            return Err(attributed(
              path,
              location,
              format!("seed entry `{table_text}` nulls.{column} must be between 0.0 and 1.0, got {value}"),
            ));
          }
          nulls.insert(column, (value * 10_000.0).round() as u32);
        }
      }

      entries.push(SeedEntry {
        table_text,
        name: SeedTableName::parse(&raw_entry.table.get_ref().clone()),
        rows,
        count,
        faker,
        fill_defaults: raw_entry.fill_defaults.unwrap_or(false),
        nulls,
        span,
      });
    }

    Ok(Self {
      version: parsed.version,
      entries,
    })
  }

  /// Find the entry for a qualified table name.
  pub fn entry(&self, qualified: &str) -> Option<&SeedEntry> {
    self
      .entries
      .iter()
      .find(|entry| entry.name.qualified() == qualified)
  }
}

/// One `[[seed]]` entry.
#[derive(Debug, Clone, PartialEq)]
pub struct SeedEntry {
  /// Table spelling as written.
  pub table_text: String,
  /// Parsed table reference. Unqualified names are resolved against the
  /// default schema by the planner.
  pub name: SeedTableName,
  /// Explicit rows.
  pub rows: Option<Vec<IndexMap<String, toml::Value>>>,
  /// Generated row count.
  pub count: Option<u64>,
  /// Column generator overrides.
  pub faker: BTreeMap<String, GeneratorSpec>,
  /// Generate database defaults for unnamed defaulted columns.
  pub fill_defaults: bool,
  /// Column NULL probabilities in basis points.
  pub nulls: BTreeMap<String, u32>,
  /// Location of the entry.
  pub span: SeedSpan,
}

/// A byte-position-derived source location.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SeedSpan {
  /// One-based line.
  pub line: usize,
  /// One-based column.
  pub column: usize,
}

/// A generator specification.
#[derive(Debug, Clone, PartialEq)]
pub struct GeneratorSpec {
  /// Provider name.
  pub name: String,
  /// Structured configuration when the spec used a table form.
  pub config: Option<toml::Value>,
  /// Location of the spec.
  pub span: SeedSpan,
}

impl GeneratorSpec {
  fn parse(value: &toml::Value, span: SeedSpan) -> std::result::Result<Self, String> {
    match value {
      toml::Value::String(name) => {
        if name.trim().is_empty() {
          return Err("generator name must not be empty".to_string());
        }
        if !super::generator::is_known_generator(name) {
          return Err(format!("unknown generator `{name}`"));
        }
        Ok(Self {
          name: name.clone(),
          config: None,
          span,
        })
      },
      toml::Value::Table(table) => {
        if table.len() != 1 {
          return Err("generator table specs must have exactly one key".to_string());
        }
        let Some((name, config)) = table.iter().next() else {
          return Err("generator table specs must have exactly one key".to_string());
        };
        if !super::generator::is_known_generator(name) {
          return Err(format!("unknown generator `{name}`"));
        }
        Ok(Self {
          name: name.clone(),
          config: Some(config.clone()),
          span,
        })
      },
      other => Err(format!(
        "generator specs must be a string or single-key table, got `{other}`"
      )),
    }
  }

  /// Parse a nested spec value without its own span.
  pub(crate) fn from_value(value: &toml::Value) -> std::result::Result<Self, String> {
    Self::parse(value, SeedSpan { line: 0, column: 0 })
  }

  /// Build a spec directly; used by tests and inference.
  pub fn named(name: impl Into<String>) -> Self {
    Self {
      name: name.into(),
      config: None,
      span: SeedSpan { line: 0, column: 0 },
    }
  }

  /// Build a configured spec directly.
  pub fn configured(name: impl Into<String>, config: toml::Value) -> Self {
    Self {
      name: name.into(),
      config: Some(config),
      span: SeedSpan { line: 0, column: 0 },
    }
  }
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct RawSeedFile {
  version: u32,
  #[serde(default)]
  seed: Vec<RawSeedEntry>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct RawSeedEntry {
  table: Spanned<String>,
  rows: Option<Spanned<Vec<IndexMap<String, toml::Value>>>>,
  count: Option<Spanned<u64>>,
  faker: Option<Spanned<IndexMap<String, Spanned<toml::Value>>>>,
  fill_defaults: Option<bool>,
  nulls: Option<IndexMap<String, Spanned<f64>>>,
}

fn span_of<T>(raw: &str, value: &Spanned<T>) -> SeedSpan {
  let offset = value.span().start.min(raw.len());
  let prefix = &raw[..offset];
  let line = prefix.bytes().filter(|byte| *byte == b'\n').count() + 1;
  let column = prefix
    .rsplit_once('\n')
    .map_or(prefix.chars().count() + 1, |(_, tail)| tail.chars().count() + 1);
  SeedSpan { line, column }
}

fn attributed(path: &Path, span: SeedSpan, message: impl std::fmt::Display) -> Error {
  Error::seed(format!(
    "{}:{}:{}: {message}",
    path.to_string_lossy(),
    span.line,
    span.column
  ))
}

#[cfg(test)]
mod tests {
  use std::path::Path;

  use super::*;

  fn settings() -> SeedSettings {
    SeedSettings::default()
  }

  fn parse(raw: &str) -> Result<SeedFile> {
    SeedFile::parse_str(raw, Path::new("seed.toml"), &settings())
  }

  #[test]
  fn full_example_parses() {
    let raw = r#"
version = 1

[[seed]]
table = "public.countries"
rows = [
  { id = 1, code = "US", name = "United States" },
]

[[seed]]
table = "public.orgs"
count = 10
[seed.faker]
public_id = "uuid_v7"
name = "company"
created_at = { past_datetime = { days = 365 } }

[[seed]]
table = "public.users"
count = 100
fill_defaults = true
[seed.faker]
email = "safe_email"
age = { int = { min = 18, max = 90 } }
status = { enum = ["active", "invited"] }
org_id = { references = "public.orgs.id" }
[seed.nulls]
bio = 0.25
"#;
    let file = parse(raw).expect("valid seed file");
    assert_eq!(file.version, 1);
    assert_eq!(file.entries.len(), 3);
    assert_eq!(file.entries[1].count, Some(10));
    assert!(file.entries[1].faker.contains_key("public_id"));
    assert_eq!(file.entries[2].nulls["bio"], 2_500);
    assert!(file.entries[2].fill_defaults);
    assert_eq!(
      file.entries[0].rows.as_ref().expect("rows")[0]["name"],
      toml::Value::String("United States".to_string())
    );
  }

  #[test]
  fn unknown_fields_are_rejected_with_a_location() {
    let raw = "version = 1\n[[seed]]\ntable = \"users\"\ncount = 1\nunexpected = true\n";
    let error = parse(raw).expect_err("unknown field");
    let message = error.to_string();
    assert!(message.contains("seed.toml"), "{message}");
    assert!(message.contains("unexpected"), "{message}");
    assert!(message.contains("line"), "{message}");
  }

  #[test]
  fn versions_other_than_one_are_unsupported() {
    let error = parse("version = 2\n").expect_err("version");
    assert!(matches!(error, Error::Unsupported(_)), "{error}");
  }

  #[test]
  fn rows_and_count_are_mutually_exclusive() {
    let raw = "version = 1\n[[seed]]\ntable = \"users\"\nrows = [{ id = 1 }]\ncount = 1\n";
    let error = parse(raw).expect_err("both");
    assert!(error.to_string().contains("exactly one of"));
  }

  #[test]
  fn one_of_rows_or_count_is_required() {
    let raw = "version = 1\n[[seed]]\ntable = \"users\"\n";
    let error = parse(raw).expect_err("neither");
    assert!(error.to_string().contains("exactly one of"));
  }

  #[test]
  fn zero_counts_and_empty_rows_are_rejected() {
    assert!(parse("version = 1\n[[seed]]\ntable = \"users\"\ncount = 0\n")
      .expect_err("zero")
      .to_string()
      .contains("greater than zero"));
    assert!(parse("version = 1\n[[seed]]\ntable = \"users\"\nrows = []\n")
      .expect_err("empty")
      .to_string()
      .contains("must not be empty"));
  }

  #[test]
  fn duplicate_tables_report_both_lines() {
    let raw =
      "version = 1\n\n[[seed]]\ntable = \"users\"\ncount = 1\n\n[[seed]]\ntable = \"users\"\ncount = 2\n";
    let error = parse(raw).expect_err("duplicate");
    let message = error.to_string();
    assert!(message.contains("duplicate seed entry"));
    assert!(message.contains("line 4"), "{message}");
    assert!(message.contains("8:"), "{message}");
  }

  #[test]
  fn unknown_and_malformed_generators_are_rejected() {
    let raw = "version = 1\n[[seed]]\ntable = \"users\"\ncount = 1\nfaker = { email = \"nope\" }\n";
    assert!(parse(raw)
      .expect_err("unknown")
      .to_string()
      .contains("unknown generator `nope`"));

    let raw = "version = 1\n[[seed]]\ntable = \"users\"\ncount = 1\nfaker = { email = { int = { min = 1 }, float = {} } }\n";
    assert!(parse(raw)
      .expect_err("multi-key")
      .to_string()
      .contains("exactly one key"));
  }

  #[test]
  fn null_probabilities_are_validated() {
    let raw = "version = 1\n[[seed]]\ntable = \"users\"\ncount = 1\nnulls = { bio = 1.5 }\n";
    let error = parse(raw).expect_err("probability");
    assert!(error.to_string().contains("nulls.bio"));
    assert!(error.to_string().contains("between 0.0 and 1.0"));
  }

  #[test]
  fn explicit_row_limits_are_enforced() {
    let settings = SeedSettings {
      max_rows_per_table: 1,
      ..SeedSettings::default()
    };
    let raw = "version = 1\n[[seed]]\ntable = \"users\"\nrows = [{ id = 1 }, { id = 2 }]\n";
    let error = SeedFile::parse_str(raw, Path::new("seed.toml"), &settings).expect_err("limit");
    assert!(error.to_string().contains("explicit rows"));
    assert!(error.to_string().contains("row limit"));
  }

  #[test]
  fn seed_settings_validate_reference_time_and_limits() {
    assert!(SeedConfig::default().validate().is_ok());
    let invalid = SeedConfig {
      reference_time: Some("yesterday".to_string()),
      ..SeedConfig::default()
    };
    assert!(invalid.validate().is_err());
    let zero = SeedConfig {
      batch_size: Some(0),
      ..SeedConfig::default()
    };
    assert!(zero.validate().is_err());
  }

  #[test]
  fn probability_round_trips_through_serde() {
    let raw = "null_probability = 0.125\n";
    let parsed = toml::from_str::<SeedConfig>(raw).expect("parse");
    assert_eq!(parsed.null_probability, Some(1_250));
    let text = toml::to_string(&parsed).expect("serialize");
    assert!(text.contains("0.125"), "{text}");
  }
}
