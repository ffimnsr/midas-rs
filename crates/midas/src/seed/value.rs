//! Typed seed values and their TOML, database-text, and canonical forms.

use crate::seed::schema::SeedType;
use crate::seed::time;
use crate::{
  Error,
  Result,
};

/// A single generated or explicit seed value.
#[derive(Debug, Clone, PartialEq)]
pub enum SeedValue {
  /// SQL `NULL`.
  Null,
  /// Boolean value.
  Bool(bool),
  /// Integer value.
  Int(i64),
  /// Floating-point value.
  Float(f64),
  /// Exact decimal value, kept as a canonical string.
  Decimal(String),
  /// Text value.
  Text(String),
  /// Binary value.
  Bytes(Vec<u8>),
  /// JSON value.
  Json(serde_json::Value),
  /// Canonical RFC 3339 timestamp.
  Timestamp(String),
  /// Canonical date.
  Date(String),
  /// Canonical time.
  Time(String),
  /// Canonical lowercase UUID.
  Uuid(String),
  /// Array value, one level deep.
  Array(Vec<SeedValue>),
}

impl SeedValue {
  /// Parse an explicit seed-file value for a column type.
  pub fn from_toml(ty: &SeedType, value: &toml::Value) -> Result<Self> {
    match ty {
      SeedType::Bool => value
        .as_bool()
        .map(Self::Bool)
        .ok_or_else(|| type_error(ty, value)),
      SeedType::Int => value
        .as_integer()
        .map(Self::Int)
        .ok_or_else(|| type_error(ty, value)),
      SeedType::Float => toml_number(value)
        .map(Self::Float)
        .ok_or_else(|| type_error(ty, value)),
      SeedType::Decimal { .. } => {
        let raw = match value {
          toml::Value::String(text) => text.clone(),
          toml::Value::Integer(number) => number.to_string(),
          toml::Value::Float(number) => number.to_string(),
          _ => return Err(type_error(ty, value)),
        };
        Ok(Self::Decimal(normalize_decimal(&raw)?))
      },
      SeedType::Text { .. } | SeedType::Inet | SeedType::Cidr | SeedType::Xml => value
        .as_str()
        .map(|text| Self::Text(text.to_string()))
        .ok_or_else(|| type_error(ty, value)),
      SeedType::Macaddr | SeedType::Macaddr8 => value
        .as_str()
        .map(|text| Self::Text(text.to_ascii_lowercase()))
        .ok_or_else(|| type_error(ty, value)),
      SeedType::Money => {
        let raw = match value {
          toml::Value::String(text) => text.clone(),
          toml::Value::Integer(number) => number.to_string(),
          toml::Value::Float(number) => number.to_string(),
          _ => return Err(type_error(ty, value)),
        };
        Ok(Self::Decimal(normalize_decimal(&raw)?))
      },
      SeedType::Bytes => {
        let raw = value.as_str().ok_or_else(|| type_error(ty, value))?;
        let bytes = hex::decode(raw).map_err(|error| {
          Error::seed(format!(
            "bytea values must be hex strings: `{raw}` is invalid: {error}"
          ))
        })?;
        Ok(Self::Bytes(bytes))
      },
      SeedType::Json { .. } => Ok(Self::Json(toml_to_json(value))),
      SeedType::Uuid => {
        let raw = value.as_str().ok_or_else(|| type_error(ty, value))?;
        Ok(Self::Uuid(normalize_uuid(raw)?))
      },
      SeedType::Timestamp { .. } => {
        let raw = value.as_str().ok_or_else(|| type_error(ty, value))?;
        Ok(Self::Timestamp(time::canonicalize_timestamp(raw)?))
      },
      SeedType::Date => {
        let raw = value.as_str().ok_or_else(|| type_error(ty, value))?;
        Ok(Self::Date(time::canonicalize_date(raw)?))
      },
      SeedType::Time { .. } => {
        let raw = value.as_str().ok_or_else(|| type_error(ty, value))?;
        Ok(Self::Time(time::canonicalize_time(raw)?))
      },
      SeedType::Bit { length, .. } => {
        let raw = value.as_str().ok_or_else(|| type_error(ty, value))?;
        if !raw.bytes().all(|byte| matches!(byte, b'0' | b'1')) {
          return Err(type_error(ty, value));
        }
        if let Some(length) = length {
          if raw.len() as u32 != *length {
            return Err(Error::seed(format!(
              "bit value `{raw}` must be exactly {length} bits"
            )));
          }
        }
        Ok(Self::Text(raw.to_string()))
      },
      SeedType::Enum { values, .. } => {
        let raw = value.as_str().ok_or_else(|| type_error(ty, value))?;
        if !values.iter().any(|value| value == raw) {
          return Err(Error::seed(format!(
            "`{raw}` is not one of the declared enum values: {}",
            values.join(", ")
          )));
        }
        Ok(Self::Text(raw.to_string()))
      },
      SeedType::Array(element) => {
        let items = value.as_array().ok_or_else(|| type_error(ty, value))?;
        let values = items
          .iter()
          .map(|item| Self::from_toml(element, item))
          .collect::<Result<Vec<_>>>()?;
        Ok(Self::Array(values))
      },
      SeedType::Unsupported { name } => Err(Error::seed(format!(
        "type `{name}` does not support explicit seed values"
      ))),
    }
  }

  /// Parse a database text rendering into a comparable value.
  pub fn parse_db_text(ty: &SeedType, raw: &str) -> Result<Self> {
    let trimmed = raw.trim();
    match ty {
      SeedType::Bool => match trimmed.to_ascii_lowercase().as_str() {
        "t" | "true" | "1" => Ok(Self::Bool(true)),
        "f" | "false" | "0" => Ok(Self::Bool(false)),
        other => Err(Error::seed(format!("`{other}` is not a boolean"))),
      },
      SeedType::Int => trimmed
        .parse::<i64>()
        .map(Self::Int)
        .map_err(|_| Error::seed(format!("`{trimmed}` is not an integer"))),
      SeedType::Float => trimmed
        .parse::<f64>()
        .map(Self::Float)
        .map_err(|_| Error::seed(format!("`{trimmed}` is not a float"))),
      SeedType::Decimal { .. } | SeedType::Money => Ok(Self::Decimal(normalize_decimal(trimmed)?)),
      SeedType::Text { .. } => Ok(Self::Text(raw.to_string())),
      SeedType::Inet | SeedType::Cidr | SeedType::Macaddr | SeedType::Macaddr8 | SeedType::Xml => {
        Ok(Self::Text(trimmed.to_string()))
      },
      SeedType::Bytes => {
        let bytes =
          hex::decode(trimmed).map_err(|_| Error::seed(format!("`{trimmed}` is not hexadecimal")))?;
        Ok(Self::Bytes(bytes))
      },
      SeedType::Json { .. } => serde_json::from_str(trimmed)
        .map(Self::Json)
        .map_err(|error| Error::seed(format!("`{trimmed}` is not valid JSON: {error}"))),
      SeedType::Uuid => Ok(Self::Uuid(normalize_uuid(trimmed)?)),
      SeedType::Timestamp { .. } => Ok(Self::Timestamp(time::canonicalize_timestamp(trimmed)?)),
      SeedType::Date => Ok(Self::Date(time::canonicalize_date(trimmed)?)),
      SeedType::Time { .. } => Ok(Self::Time(time::canonicalize_time(trimmed)?)),
      SeedType::Bit { .. } => Ok(Self::Text(trimmed.to_string())),
      SeedType::Enum { .. } => Ok(Self::Text(trimmed.to_string())),
      SeedType::Array(element) => {
        let parsed: serde_json::Value = serde_json::from_str(trimmed)
          .map_err(|error| Error::seed(format!("`{trimmed}` is not a JSON array: {error}")))?;
        let items = parsed
          .as_array()
          .ok_or_else(|| Error::seed(format!("`{trimmed}` is not a JSON array")))?;
        let values = items
          .iter()
          .map(|item| json_text_to_value(element, item))
          .collect::<Result<Vec<_>>>()?;
        Ok(Self::Array(values))
      },
      SeedType::Unsupported { name } => Err(Error::seed(format!(
        "type `{name}` does not support existing-key reads"
      ))),
    }
  }

  /// Stable canonical representation used for uniqueness sets.
  pub fn canonical(&self) -> String {
    match self {
      Self::Null => "null".to_string(),
      Self::Bool(value) => format!("bool:{value}"),
      Self::Int(value) => format!("int:{value}"),
      Self::Float(value) => format!("float:{}", canonical_float(*value)),
      Self::Decimal(value) => format!("decimal:{value}"),
      Self::Text(value) => format!("text:{value}"),
      Self::Bytes(value) => format!("bytes:{}", hex::encode(value)),
      Self::Json(value) => format!("json:{value}"),
      Self::Timestamp(value) => format!("timestamp:{value}"),
      Self::Date(value) => format!("date:{value}"),
      Self::Time(value) => format!("time:{value}"),
      Self::Uuid(value) => format!("uuid:{value}"),
      Self::Array(values) => {
        let rendered = values.iter().map(Self::canonical).collect::<Vec<_>>().join(",");
        format!("array:[{rendered}]")
      },
    }
  }

  /// Whether the value is SQL NULL.
  pub fn is_null(&self) -> bool {
    matches!(self, Self::Null)
  }

  /// Borrow the text form when the value is textual.
  pub fn as_str(&self) -> Option<&str> {
    match self {
      Self::Text(value) => Some(value),
      _ => None,
    }
  }
}

/// Canonicalize a decimal literal: no `+`, no leading zeros, no trailing
/// fractional zeros, and a plain `0` for zero values.
pub fn normalize_decimal(raw: &str) -> Result<String> {
  let trimmed = raw.trim();
  let (negative, unsigned) = match trimmed.strip_prefix('-') {
    Some(rest) => (true, rest),
    None => (false, trimmed.strip_prefix('+').unwrap_or(trimmed)),
  };
  let (integer, fraction) = match unsigned.split_once('.') {
    Some((integer, fraction)) => (integer, Some(fraction)),
    None => (unsigned, None),
  };
  if integer.is_empty() && fraction.is_none() {
    return Err(Error::seed(format!("`{raw}` is not a decimal")));
  }
  if !integer.bytes().all(|byte| byte.is_ascii_digit())
    || fraction.is_some_and(|fraction| !fraction.bytes().all(|byte| byte.is_ascii_digit()))
  {
    return Err(Error::seed(format!("`{raw}` is not a decimal")));
  }
  let integer = integer.trim_start_matches('0');
  let integer = if integer.is_empty() { "0" } else { integer };
  let fraction = fraction.unwrap_or("").trim_end_matches('0');
  let magnitude = if fraction.is_empty() {
    integer.to_string()
  } else {
    format!("{integer}.{fraction}")
  };
  if negative && magnitude != "0" {
    Ok(format!("-{magnitude}"))
  } else {
    Ok(magnitude)
  }
}

/// Canonical lowercase UUID text.
pub fn normalize_uuid(raw: &str) -> Result<String> {
  let value = raw.trim().to_ascii_lowercase();
  let parts: Vec<&str> = value.split('-').collect();
  let valid = parts.len() == 5
    && parts
      .iter()
      .zip([8, 4, 4, 4, 12])
      .all(|(part, size)| part.len() == size && part.bytes().all(|byte| byte.is_ascii_hexdigit()));
  if !valid {
    return Err(Error::seed(format!("`{raw}` is not a UUID")));
  }
  Ok(value)
}

fn canonical_float(value: f64) -> String {
  if value == 0.0 {
    return "0".to_string();
  }
  value.to_string()
}

fn toml_number(value: &toml::Value) -> Option<f64> {
  match value {
    toml::Value::Float(number) => Some(*number),
    toml::Value::Integer(number) => Some(*number as f64),
    _ => None,
  }
}

fn type_error(ty: &SeedType, value: &toml::Value) -> Error {
  Error::seed(format!(
    "seed value `{value}` does not match column type `{}`",
    ty.display_name()
  ))
}

fn toml_to_json(value: &toml::Value) -> serde_json::Value {
  match value {
    toml::Value::String(text) => serde_json::Value::String(text.clone()),
    toml::Value::Integer(number) => serde_json::Value::from(*number),
    toml::Value::Float(number) => serde_json::Number::from_f64(*number)
      .map(serde_json::Value::Number)
      .unwrap_or(serde_json::Value::Null),
    toml::Value::Boolean(value) => serde_json::Value::Bool(*value),
    toml::Value::Datetime(value) => serde_json::Value::String(value.to_string()),
    toml::Value::Array(items) => serde_json::Value::Array(items.iter().map(toml_to_json).collect()),
    toml::Value::Table(table) => serde_json::Value::Object(
      table
        .iter()
        .map(|(key, value)| (key.clone(), toml_to_json(value)))
        .collect(),
    ),
  }
}

fn json_text_to_value(ty: &SeedType, item: &serde_json::Value) -> Result<SeedValue> {
  let raw = match item {
    serde_json::Value::String(text) => text.clone(),
    other => other.to_string(),
  };
  SeedValue::parse_db_text(ty, &raw)
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn decimals_are_canonicalized() {
    assert_eq!(normalize_decimal("+001.500").expect("decimal"), "1.5");
    assert_eq!(normalize_decimal("-0.0").expect("zero"), "0");
    assert_eq!(normalize_decimal("10").expect("integer"), "10");
    assert_eq!(normalize_decimal(".5").expect("fraction"), "0.5");
    assert!(normalize_decimal("1e5").is_err());
    assert!(normalize_decimal("abc").is_err());
    assert!(normalize_decimal("1.2.3").is_err());
  }

  #[test]
  fn uuids_are_validated_and_lowercased() {
    let value = normalize_uuid("550E8400-E29B-41D4-A716-446655440000").expect("uuid");
    assert_eq!(value, "550e8400-e29b-41d4-a716-446655440000");
    assert!(normalize_uuid("not-a-uuid").is_err());
    assert!(normalize_uuid("550e8400e29b41d4a716446655440000").is_err());
  }

  #[test]
  fn toml_values_convert_per_type() {
    let text = SeedValue::from_toml(
      &SeedType::Text { max_len: None },
      &toml::Value::String("hello".to_string()),
    )
    .expect("text");
    assert_eq!(text, SeedValue::Text("hello".to_string()));

    let int = SeedValue::from_toml(&SeedType::Int, &toml::Value::Integer(42)).expect("int");
    assert_eq!(int, SeedValue::Int(42));

    let bytes =
      SeedValue::from_toml(&SeedType::Bytes, &toml::Value::String("deadbeef".to_string())).expect("bytes");
    assert_eq!(bytes, SeedValue::Bytes(vec![0xde, 0xad, 0xbe, 0xef]));

    let date =
      SeedValue::from_toml(&SeedType::Date, &toml::Value::String("2025-02-03".to_string())).expect("date");
    assert_eq!(date, SeedValue::Date("2025-02-03".to_string()));

    let timestamp = SeedValue::from_toml(
      &SeedType::Timestamp { with_time_zone: true },
      &toml::Value::String("2025-02-03T04:05:06+02:00".to_string()),
    )
    .expect("timestamp");
    assert_eq!(
      timestamp,
      SeedValue::Timestamp("2025-02-03T02:05:06Z".to_string())
    );
  }

  #[test]
  fn enum_values_are_checked() {
    let ty = SeedType::Enum {
      name: "job_status".to_string(),
      values: vec!["draft".to_string(), "published".to_string()],
    };
    assert!(SeedValue::from_toml(&ty, &toml::Value::String("draft".to_string())).is_ok());
    let error = SeedValue::from_toml(&ty, &toml::Value::String("closed".to_string())).expect_err("invalid");
    assert!(error.to_string().contains("draft, published"));
  }

  #[test]
  fn arrays_preserve_order() {
    let ty = SeedType::Array(Box::new(SeedType::Int));
    let value = SeedValue::from_toml(
      &ty,
      &toml::Value::Array(vec![toml::Value::Integer(3), toml::Value::Integer(1)]),
    )
    .expect("array");
    assert_eq!(
      value,
      SeedValue::Array(vec![SeedValue::Int(3), SeedValue::Int(1)])
    );
  }

  #[test]
  fn json_values_round_trip() {
    let mut table = toml::map::Map::new();
    table.insert("name".to_string(), toml::Value::String("midas".to_string()));
    table.insert("active".to_string(), toml::Value::Boolean(true));
    let value =
      SeedValue::from_toml(&SeedType::Json { binary: true }, &toml::Value::Table(table)).expect("json");
    let SeedValue::Json(json) = &value else {
      panic!("expected json");
    };
    assert_eq!(json["name"], serde_json::json!("midas"));
    assert_eq!(json["active"], serde_json::json!(true));
  }

  #[test]
  fn database_text_parses_per_type() {
    assert_eq!(
      SeedValue::parse_db_text(&SeedType::Bool, "t").expect("bool"),
      SeedValue::Bool(true)
    );
    assert_eq!(
      SeedValue::parse_db_text(
        &SeedType::Decimal {
          precision: None,
          scale: None
        },
        "1.500"
      )
      .expect("decimal"),
      SeedValue::Decimal("1.5".to_string())
    );
    assert_eq!(
      SeedValue::parse_db_text(
        &SeedType::Timestamp { with_time_zone: true },
        "2025-01-01 00:00:00+00"
      )
      .expect("timestamp"),
      SeedValue::Timestamp("2025-01-01T00:00:00Z".to_string())
    );
    assert_eq!(
      SeedValue::parse_db_text(&SeedType::Array(Box::new(SeedType::Int)), "[1,2,3]").expect("array"),
      SeedValue::Array(vec![SeedValue::Int(1), SeedValue::Int(2), SeedValue::Int(3)])
    );
  }

  #[test]
  fn canonical_forms_distinguish_types() {
    assert_eq!(SeedValue::Int(1).canonical(), "int:1");
    assert_eq!(SeedValue::Text("1".to_string()).canonical(), "text:1");
    assert_ne!(
      SeedValue::Int(1).canonical(),
      SeedValue::Text("1".to_string()).canonical()
    );
    assert_eq!(
      SeedValue::Bytes(vec![0, 255]).canonical(),
      "bytes:00ff".to_string()
    );
    assert_eq!(
      SeedValue::Array(vec![SeedValue::Int(1), SeedValue::Int(2)]).canonical(),
      "array:[int:1,int:2]"
    );
  }
}
