//! Built-in deterministic providers.

use crate::seed::config::GeneratorSpec;
mod generate;
use crate::seed::schema::SeedType;
use crate::seed::value::SeedValue;
use crate::{
  Error,
  Result,
};

/// Provider name list accepted by `seed.toml`.
pub const KNOWN_PROVIDERS: &[&str] = &[
  "uuid_v4",
  "uuid_v7",
  "sequence",
  "first_name",
  "last_name",
  "name",
  "username",
  "email",
  "safe_email",
  "phone",
  "company",
  "job_title",
  "country",
  "country_code",
  "city",
  "address",
  "postal_code",
  "latitude",
  "longitude",
  "word",
  "words",
  "text",
  "sentence",
  "paragraph",
  "slug",
  "url",
  "domain",
  "ipv4",
  "ipv6",
  "macaddr",
  "now",
  "past_datetime",
  "future_datetime",
  "date",
  "time",
  "timestamp",
  "bool",
  "int",
  "float",
  "decimal",
  "bytes",
  "json",
  "bit",
  "enum",
  "one_of",
  "constant",
  "null",
  "skip",
  "references",
  "array",
];

/// Whether a generator name is part of the v1 contract.
pub fn is_known(name: &str) -> bool {
  KNOWN_PROVIDERS.contains(&name)
}

/// A stateful value provider.
#[derive(Debug, Clone, PartialEq)]
pub enum Provider {
  /// Random version 4 UUID.
  UuidV4,
  /// Version 7 UUID derived from the reference time.
  UuidV7,
  /// Deterministic integer sequence.
  Sequence {
    /// Next value.
    next: i64,
    /// Step.
    step: i64,
  },
  /// First name.
  FirstName,
  /// Last name.
  LastName,
  /// Full name.
  Name,
  /// Username.
  Username,
  /// Email address.
  Email,
  /// Reserved-domain email address.
  SafeEmail,
  /// Phone number.
  Phone,
  /// Company name.
  Company,
  /// Job title.
  JobTitle,
  /// Country name.
  Country,
  /// ISO country code.
  CountryCode,
  /// City name.
  City,
  /// Street address.
  Address,
  /// Postal code.
  PostalCode,
  /// Latitude.
  Latitude,
  /// Longitude.
  Longitude,
  /// Single word.
  Word,
  /// Space-separated words.
  Words {
    /// Minimum words.
    min: usize,
    /// Maximum words.
    max: usize,
  },
  /// Plain text with an 8-24 character default.
  Text {
    /// Minimum characters.
    min: usize,
    /// Maximum characters.
    max: usize,
  },
  /// Sentence.
  Sentence,
  /// Paragraph.
  Paragraph,
  /// URL slug.
  Slug,
  /// URL.
  Url,
  /// Domain.
  Domain,
  /// IPv4 address.
  Ipv4,
  /// IPv6 address.
  Ipv6,
  /// MAC address.
  Macaddr,
  /// Deterministic reference time.
  Now,
  /// Reference time minus a bounded random offset.
  PastDatetime {
    /// Maximum days in the past.
    days: u32,
  },
  /// Reference time plus a bounded random offset.
  FutureDatetime {
    /// Maximum days in the future.
    days: u32,
  },
  /// Past date.
  Date,
  /// Random time of day.
  Time,
  /// Past timestamp.
  Timestamp,
  /// Boolean.
  Bool,
  /// Integer in an inclusive range.
  Int {
    /// Minimum.
    min: i64,
    /// Maximum.
    max: i64,
  },
  /// Float in a range.
  Float {
    /// Minimum.
    min: f64,
    /// Maximum.
    max: f64,
  },
  /// Decimal in a range.
  Decimal {
    /// Precision.
    precision: Option<u32>,
    /// Scale.
    scale: u32,
    /// Minimum.
    min: f64,
    /// Maximum.
    max: f64,
  },
  /// Random bytes.
  Bytes {
    /// Byte length.
    length: usize,
  },
  /// JSON object.
  Json,
  /// Bit string.
  Bit {
    /// Bit length.
    length: usize,
  },
  /// One of a fixed set of typed values.
  OneOf(Vec<SeedValue>),
  /// Constant value.
  Constant(SeedValue),
  /// Always NULL.
  Null,
  /// Omit the column.
  Skip,
  /// Foreign-key reference resolved by the planner.
  Reference {
    /// Target table spelling.
    table: String,
    /// Target column.
    column: String,
  },
  /// Array with a nested element provider.
  Array {
    /// Element provider.
    element: Box<Provider>,
    /// Minimum elements.
    min: usize,
    /// Maximum elements.
    max: usize,
  },
}

impl Provider {
  /// Build a provider from a seed-file spec.
  pub fn from_spec(spec: &GeneratorSpec, ty: &SeedType) -> Result<Self> {
    let config = spec.config.as_ref();
    let provider = match spec.name.as_str() {
      "uuid_v4" => Self::UuidV4,
      "uuid_v7" => Self::UuidV7,
      "sequence" => {
        let table = config_table(config, &["start", "step"])?;
        Self::Sequence {
          next: table
            .and_then(|table| table.get("start"))
            .map(toml_i64)
            .transpose()?
            .unwrap_or(1),
          step: table
            .and_then(|table| table.get("step"))
            .map(toml_i64)
            .transpose()?
            .unwrap_or(1),
        }
      },
      "first_name" => Self::FirstName,
      "last_name" => Self::LastName,
      "name" => Self::Name,
      "username" => Self::Username,
      "email" => Self::Email,
      "safe_email" => Self::SafeEmail,
      "phone" => Self::Phone,
      "company" => Self::Company,
      "job_title" => Self::JobTitle,
      "country" => Self::Country,
      "country_code" => Self::CountryCode,
      "city" => Self::City,
      "address" => Self::Address,
      "postal_code" => Self::PostalCode,
      "latitude" => Self::Latitude,
      "longitude" => Self::Longitude,
      "word" => Self::Word,
      "words" => {
        let table = config_table(config, &["min", "max"])?;
        let min = table
          .and_then(|table| table.get("min"))
          .map(toml_usize)
          .transpose()?
          .unwrap_or(1);
        let max = table
          .and_then(|table| table.get("max"))
          .map(toml_usize)
          .transpose()?
          .unwrap_or(3);
        if min == 0 || max < min {
          return Err(spec_error(spec, "words requires 1 <= min <= max"));
        }
        Self::Words { min, max }
      },
      "text" => {
        let table = config_table(config, &["min", "max"])?;
        let min = table
          .and_then(|table| table.get("min"))
          .map(toml_usize)
          .transpose()?
          .unwrap_or(8);
        let max = table
          .and_then(|table| table.get("max"))
          .map(toml_usize)
          .transpose()?
          .unwrap_or(24);
        if min == 0 || max < min {
          return Err(spec_error(spec, "text requires 1 <= min <= max"));
        }
        Self::Text { min, max }
      },
      "sentence" => Self::Sentence,
      "paragraph" => Self::Paragraph,
      "slug" => Self::Slug,
      "url" => Self::Url,
      "domain" => Self::Domain,
      "ipv4" => Self::Ipv4,
      "ipv6" => Self::Ipv6,
      "macaddr" => Self::Macaddr,
      "now" => Self::Now,
      "past_datetime" => Self::PastDatetime {
        days: days_config(spec, config, 365)?,
      },
      "future_datetime" => Self::FutureDatetime {
        days: days_config(spec, config, 365)?,
      },
      "date" => Self::Date,
      "time" => Self::Time,
      "timestamp" => Self::Timestamp,
      "bool" => Self::Bool,
      "int" => {
        let table = config_table(config, &["min", "max"])?;
        let min = table
          .and_then(|table| table.get("min"))
          .map(toml_i64)
          .transpose()?
          .unwrap_or(0);
        let max = table
          .and_then(|table| table.get("max"))
          .map(toml_i64)
          .transpose()?
          .unwrap_or(1_000_000);
        if max < min {
          return Err(spec_error(spec, "int requires min <= max"));
        }
        Self::Int { min, max }
      },
      "float" => {
        let table = config_table(config, &["min", "max"])?;
        let min = table
          .and_then(|table| table.get("min"))
          .map(toml_f64)
          .transpose()?
          .unwrap_or(0.0);
        let max = table
          .and_then(|table| table.get("max"))
          .map(toml_f64)
          .transpose()?
          .unwrap_or(1_000.0);
        if max < min {
          return Err(spec_error(spec, "float requires min <= max"));
        }
        Self::Float { min, max }
      },
      "decimal" => {
        let (ty_precision, ty_scale) = match ty {
          SeedType::Decimal { precision, scale } => (*precision, *scale),
          SeedType::Money => (None, Some(2)),
          _ => (None, None),
        };
        let table = config_table(config, &["precision", "scale", "min", "max"])?;
        let precision = table
          .and_then(|table| table.get("precision"))
          .map(toml_u32)
          .transpose()?
          .or(ty_precision);
        let scale = table
          .and_then(|table| table.get("scale"))
          .map(toml_u32)
          .transpose()?
          .or(ty_scale)
          .unwrap_or(2);
        if scale > 38 || precision.is_some_and(|precision| precision > 38) {
          return Err(spec_error(spec, "decimal precision and scale must be <= 38"));
        }
        if let Some(precision) = precision {
          if scale > precision {
            return Err(spec_error(spec, "decimal scale must not exceed precision"));
          }
        }
        let min = table
          .and_then(|table| table.get("min"))
          .map(toml_f64)
          .transpose()?
          .unwrap_or(0.0);
        let max = table
          .and_then(|table| table.get("max"))
          .map(toml_f64)
          .transpose()?
          .unwrap_or(1_000.0);
        if max < min {
          return Err(spec_error(spec, "decimal requires min <= max"));
        }
        Self::Decimal {
          precision,
          scale,
          min,
          max,
        }
      },
      "bytes" => {
        let table = config_table(config, &["length"])?;
        let length = table
          .and_then(|table| table.get("length"))
          .map(toml_usize)
          .transpose()?
          .unwrap_or(16);
        if length == 0 || length > 1_048_576 {
          return Err(spec_error(spec, "bytes length must be between 1 and 1048576"));
        }
        Self::Bytes { length }
      },
      "json" => Self::Json,
      "bit" => {
        let table = config_table(config, &["length"])?;
        let default_length = match ty {
          SeedType::Bit { length, .. } => length.map_or(8, |length| length as usize),
          _ => 8,
        };
        let length = table
          .and_then(|table| table.get("length"))
          .map(toml_usize)
          .transpose()?
          .unwrap_or(default_length);
        if length == 0 || length > 65_535 {
          return Err(spec_error(spec, "bit length must be between 1 and 65535"));
        }
        Self::Bit { length }
      },
      "enum" => {
        let values = config
          .and_then(toml::Value::as_array)
          .ok_or_else(|| spec_error(spec, "enum expects an array of values"))?;
        if values.is_empty() {
          return Err(spec_error(spec, "enum requires at least one value"));
        }
        let values = values
          .iter()
          .map(|value| SeedValue::from_toml(ty, value).map_err(|error| spec_error(spec, error.to_string())))
          .collect::<Result<Vec<_>>>()?;
        Self::OneOf(values)
      },
      "one_of" => {
        let values = config
          .and_then(toml::Value::as_array)
          .ok_or_else(|| spec_error(spec, "one_of expects an array of values"))?;
        if values.is_empty() {
          return Err(spec_error(spec, "one_of requires at least one value"));
        }
        let values = values
          .iter()
          .map(|value| SeedValue::from_toml(ty, value).map_err(|error| spec_error(spec, error.to_string())))
          .collect::<Result<Vec<_>>>()?;
        Self::OneOf(values)
      },
      "constant" => {
        let value = config.ok_or_else(|| spec_error(spec, "constant requires a value"))?;
        Self::Constant(SeedValue::from_toml(ty, value)?)
      },
      "null" => Self::Null,
      "skip" => Self::Skip,
      "references" => {
        let target = config
          .and_then(toml::Value::as_str)
          .ok_or_else(|| spec_error(spec, "references expects a string like `public.orgs.id`"))?;
        let (table, column) = target
          .rsplit_once('.')
          .ok_or_else(|| spec_error(spec, "references expects a string like `public.orgs.id`"))?;
        Self::Reference {
          table: table.to_string(),
          column: column.to_string(),
        }
      },
      "array" => {
        let table = config
          .and_then(toml::Value::as_table)
          .ok_or_else(|| spec_error(spec, "array expects a table with `element`"))?;
        for key in table.keys() {
          if !matches!(key.as_str(), "element" | "min" | "max") {
            return Err(spec_error(spec, format!("unknown array option `{key}`")));
          }
        }
        let element_value = table
          .get("element")
          .ok_or_else(|| spec_error(spec, "array requires an `element` spec"))?;
        let element_spec =
          GeneratorSpec::from_value(element_value).map_err(|error| spec_error(spec, error.to_string()))?;
        let SeedType::Array(element_ty) = ty else {
          return Err(spec_error(spec, "array provider requires an array column"));
        };
        if matches!(element_spec.name.as_str(), "array" | "references") {
          return Err(spec_error(spec, "array elements support value generators only"));
        }
        let element = Self::from_spec(&element_spec, element_ty)?;
        let min = table.get("min").map(toml_usize).transpose()?.unwrap_or(1);
        let max = table.get("max").map(toml_usize).transpose()?.unwrap_or(3);
        if min == 0 || max < min || max > 1_000 {
          return Err(spec_error(spec, "array requires 1 <= min <= max <= 1000"));
        }
        Self::Array {
          element: Box::new(element),
          min,
          max,
        }
      },
      other => return Err(spec_error(spec, format!("unknown generator `{other}`"))),
    };
    provider.ensure_compatible(spec, ty)?;
    Ok(provider)
  }

  /// Pick a deterministic provider from the column name and type.
  pub fn infer(column: &str, ty: &SeedType) -> Result<Self> {
    let lower = column.to_ascii_lowercase();
    let textish = matches!(
      ty,
      SeedType::Text { .. }
        | SeedType::Inet
        | SeedType::Cidr
        | SeedType::Macaddr
        | SeedType::Macaddr8
        | SeedType::Xml
    );
    let provider = if textish {
      match lower.as_str() {
        "email" | "e_mail" => Some(Self::SafeEmail),
        "first_name" | "given_name" => Some(Self::FirstName),
        "last_name" | "family_name" | "surname" => Some(Self::LastName),
        "name" | "full_name" | "display_name" => Some(Self::Name),
        "username" | "user_name" | "handle" | "login" => Some(Self::Username),
        "phone" | "phone_number" | "telephone" | "mobile" => Some(Self::Phone),
        "company" | "organisation" | "organization" => Some(Self::Company),
        "job_title" | "title" => Some(Self::JobTitle),
        "country" => Some(Self::Country),
        "country_code" | "iso_country" => Some(Self::CountryCode),
        "city" | "town" => Some(Self::City),
        "address" | "street" | "street_address" => Some(Self::Address),
        "postal_code" | "zip" | "zip_code" | "postcode" => Some(Self::PostalCode),
        "slug" => Some(Self::Slug),
        "url" | "website" | "homepage" => Some(Self::Url),
        "domain" => Some(Self::Domain),
        _ => None,
      }
    } else {
      None
    };
    if let Some(provider) = provider {
      if provider.is_compatible(ty) {
        return Ok(provider);
      }
    }

    let provider = match ty {
      SeedType::Bool => Self::Bool,
      SeedType::Int => {
        if lower.ends_with("_id") || lower == "id" {
          Self::Int {
            min: 1,
            max: 1_000_000,
          }
        } else {
          Self::Int {
            min: 0,
            max: 1_000_000,
          }
        }
      },
      SeedType::Float => {
        if lower.contains("lat") {
          Self::Latitude
        } else if lower.contains("lon") || lower.contains("lng") {
          Self::Longitude
        } else {
          Self::Float {
            min: 0.0,
            max: 1_000.0,
          }
        }
      },
      SeedType::Decimal { precision, scale } => Self::Decimal {
        precision: *precision,
        scale: scale.unwrap_or(2),
        min: 0.0,
        max: 1_000.0,
      },
      SeedType::Money => Self::Decimal {
        precision: None,
        scale: 2,
        min: 0.0,
        max: 1_000.0,
      },
      SeedType::Text { .. } | SeedType::Xml => Self::Text { min: 8, max: 24 },
      SeedType::Bytes => Self::Bytes { length: 16 },
      SeedType::Json { .. } => Self::Json,
      SeedType::Uuid => Self::UuidV4,
      SeedType::Timestamp { .. } => Self::PastDatetime { days: 365 },
      SeedType::Date => Self::Date,
      SeedType::Time { .. } => Self::Time,
      SeedType::Inet | SeedType::Cidr => Self::Ipv4,
      SeedType::Macaddr | SeedType::Macaddr8 => Self::Macaddr,
      SeedType::Bit { length, .. } => Self::Bit {
        length: length.map_or(8, |length| length as usize),
      },
      SeedType::Enum { values, .. } => Self::OneOf(
        values
          .iter()
          .map(|value| SeedValue::Text(value.clone()))
          .collect(),
      ),
      SeedType::Array(element) => Self::Array {
        element: Box::new(Self::infer(column, element)?),
        min: 1,
        max: 3,
      },
      SeedType::Unsupported { name } => {
        return Err(Error::seed(format!(
          "cannot infer a generator for unsupported type `{name}`"
        )));
      },
    };
    Ok(provider)
  }

  /// Whether the provider skips the column entirely.
  pub fn skips(&self) -> bool {
    matches!(self, Self::Skip)
  }

  /// Whether the provider forces NULL.
  pub fn forces_null(&self) -> bool {
    matches!(self, Self::Null)
  }

  /// Whether the provider can ever produce this column type.
  pub fn is_compatible(&self, ty: &SeedType) -> bool {
    match self {
      Self::UuidV4 | Self::UuidV7 => matches!(ty, SeedType::Uuid | SeedType::Text { .. }),
      Self::Sequence { .. } | Self::Int { .. } => matches!(ty, SeedType::Int),
      Self::Float { .. } | Self::Latitude | Self::Longitude => {
        matches!(ty, SeedType::Float | SeedType::Decimal { .. } | SeedType::Money)
      },
      Self::Decimal { .. } => matches!(ty, SeedType::Decimal { .. } | SeedType::Money | SeedType::Float),
      Self::FirstName
      | Self::LastName
      | Self::Name
      | Self::Username
      | Self::Email
      | Self::SafeEmail
      | Self::Phone
      | Self::Company
      | Self::JobTitle
      | Self::Country
      | Self::CountryCode
      | Self::City
      | Self::Address
      | Self::PostalCode
      | Self::Word
      | Self::Words { .. }
      | Self::Text { .. }
      | Self::Sentence
      | Self::Paragraph
      | Self::Slug
      | Self::Url
      | Self::Domain => matches!(ty, SeedType::Text { .. } | SeedType::Xml),
      Self::Ipv4 | Self::Ipv6 => matches!(ty, SeedType::Inet | SeedType::Cidr),
      Self::Macaddr => matches!(ty, SeedType::Macaddr | SeedType::Macaddr8),
      Self::Now | Self::PastDatetime { .. } | Self::FutureDatetime { .. } | Self::Timestamp => {
        matches!(ty, SeedType::Timestamp { .. })
      },
      Self::Date => matches!(ty, SeedType::Date),
      Self::Time => matches!(ty, SeedType::Time { .. }),
      Self::Bool => matches!(ty, SeedType::Bool),
      Self::Bytes { .. } => matches!(ty, SeedType::Bytes),
      Self::Json => matches!(ty, SeedType::Json { .. }),
      Self::Bit { .. } => matches!(ty, SeedType::Bit { .. }),
      Self::OneOf(_) | Self::Constant(_) | Self::Null | Self::Skip => true,
      Self::Reference { .. } => true,
      Self::Array { element, .. } => match ty {
        SeedType::Array(element_ty) => element.is_compatible(element_ty),
        _ => false,
      },
    }
  }

  fn ensure_compatible(&self, spec: &GeneratorSpec, ty: &SeedType) -> Result<()> {
    if self.is_compatible(ty) {
      return Ok(());
    }
    Err(spec_error(
      spec,
      format!(
        "generator `{}` cannot produce values for column type `{}`",
        spec.name,
        ty.display_name()
      ),
    ))
  }
}

fn config_table<'a>(
  config: Option<&'a toml::Value>,
  allowed: &[&str],
) -> Result<Option<&'a toml::map::Map<String, toml::Value>>> {
  match config {
    None => Ok(None),
    Some(toml::Value::Table(table)) => {
      for key in table.keys() {
        if !allowed.contains(&key.as_str()) {
          return Err(Error::seed(format!(
            "unknown generator option `{key}`; expected one of {}",
            allowed.join(", ")
          )));
        }
      }
      Ok(Some(table))
    },
    Some(_) => Err(Error::seed("generator options must be a table")),
  }
}

fn days_config(spec: &GeneratorSpec, config: Option<&toml::Value>, default: u32) -> Result<u32> {
  let table = config_table(config, &["days"])?;
  let days = table
    .and_then(|table| table.get("days"))
    .map(toml_u32)
    .transpose()?
    .unwrap_or(default);
  if days == 0 || days > 36_500 {
    return Err(spec_error(spec, "days must be between 1 and 36500"));
  }
  Ok(days)
}

fn spec_error(spec: &GeneratorSpec, message: impl std::fmt::Display) -> Error {
  Error::seed(format!(
    "generator `{}` at line {}: {message}",
    spec.name, spec.span.line
  ))
}

fn toml_i64(value: &toml::Value) -> Result<i64> {
  value
    .as_integer()
    .ok_or_else(|| Error::seed("expected an integer generator option"))
}

fn toml_u32(value: &toml::Value) -> Result<u32> {
  let value = toml_i64(value)?;
  u32::try_from(value).map_err(|_| Error::seed("generator option must be a non-negative integer"))
}

fn toml_usize(value: &toml::Value) -> Result<usize> {
  let value = toml_i64(value)?;
  usize::try_from(value).map_err(|_| Error::seed("generator option must be a non-negative integer"))
}

fn toml_f64(value: &toml::Value) -> Result<f64> {
  match value {
    toml::Value::Float(value) => Ok(*value),
    toml::Value::Integer(value) => Ok(*value as f64),
    toml::Value::String(value) => value
      .parse::<f64>()
      .map_err(|_| Error::seed(format!("`{value}` is not a number"))),
    _ => Err(Error::seed("expected a number generator option")),
  }
}

#[cfg(test)]
mod tests;
