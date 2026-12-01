//! PostgreSQL type parsing and canonicalization.

use std::fmt;
use std::str::FromStr;

use serde::{
  Deserialize,
  Serialize,
};

use super::ir::QualifiedName;
use crate::{
  Error,
  Result,
};

/// A parsed Postgres type, optionally an array.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[non_exhaustive]
#[serde(deny_unknown_fields)]
pub struct PgType {
  /// Base type.
  pub base: TypeBase,
  /// Whether the type is an array.
  pub array: bool,
}

/// Base type before array decoration.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[non_exhaustive]
pub enum TypeBase {
  /// Built-in type.
  Builtin(BuiltinType),
  /// User-defined, extension, or schema-qualified type.
  Custom(QualifiedName),
}

/// Canonical built-in type.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[non_exhaustive]
pub enum BuiltinType {
  /// `smallint`.
  SmallInt,
  /// `integer`.
  Integer,
  /// `bigint`.
  BigInt,
  /// `boolean`.
  Boolean,
  /// `text`.
  Text,
  /// `bytea`.
  Bytea,
  /// `uuid`.
  Uuid,
  /// `json`.
  Json,
  /// `jsonb`.
  Jsonb,
  /// `xml`.
  Xml,
  /// `inet`.
  Inet,
  /// `cidr`.
  Cidr,
  /// `macaddr`.
  Macaddr,
  /// `macaddr8`.
  Macaddr8,
  /// `money`.
  Money,
  /// `tsvector`.
  TsVector,
  /// `tsquery`.
  TsQuery,
  /// `real`.
  Real,
  /// `double precision`.
  DoublePrecision,
  /// `numeric(p,s)`.
  Numeric {
    /// Optional precision.
    precision: Option<u32>,
    /// Optional scale.
    scale: Option<u32>,
  },
  /// `varchar(n)`.
  Varchar(Option<u32>),
  /// `char(n)`.
  Char(Option<u32>),
  /// `bit(n)`.
  Bit(Option<u32>),
  /// `bit varying(n)`.
  BitVarying(Option<u32>),
  /// `date`.
  Date,
  /// `time(p) with/without time zone`.
  Time {
    /// Optional precision.
    precision: Option<u32>,
    /// Whether a time zone is included.
    with_time_zone: bool,
  },
  /// `timestamp(p) with/without time zone`.
  Timestamp {
    /// Optional precision.
    precision: Option<u32>,
    /// Whether a time zone is included.
    with_time_zone: bool,
  },
  /// `interval [fields]`.
  Interval(Option<String>),
  /// Any other canonical built-in name such as `oid`, `regclass`, or `int8range`.
  Named(String),
}

impl PgType {
  /// Build a non-array built-in type.
  pub fn builtin(builtin: BuiltinType) -> Self {
    Self {
      base: TypeBase::Builtin(builtin),
      array: false,
    }
  }

  /// Build a custom type.
  pub fn custom(name: QualifiedName) -> Self {
    Self {
      base: TypeBase::Custom(name),
      array: false,
    }
  }

  /// Parse a type string.
  pub fn parse(raw: &str) -> Result<Self> {
    raw.parse()
  }

  /// SQL spelling with quoted identifiers for custom types.
  pub fn to_sql(&self) -> String {
    let base = match &self.base {
      TypeBase::Builtin(builtin) => builtin.to_sql(),
      TypeBase::Custom(name) => name.to_sql(),
    };
    if self.array {
      format!("{base}[]")
    } else {
      base
    }
  }

  /// Qualified type name for custom types.
  pub fn custom_name(&self) -> Option<&QualifiedName> {
    match &self.base {
      TypeBase::Custom(name) => Some(name),
      TypeBase::Builtin(_) => None,
    }
  }
}

impl FromStr for PgType {
  type Err = Error;

  fn from_str(raw: &str) -> Result<Self> {
    let mut text = raw.trim();
    let mut array = false;
    while let Some(stripped) = text.strip_suffix("[]") {
      text = stripped.trim_end();
      array = true;
    }
    if text.is_empty() {
      return Err(Error::Schema("empty type name".to_string()));
    }

    let base = parse_base(text)?;
    Ok(Self { base, array })
  }
}

impl fmt::Display for PgType {
  fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
    let base = match &self.base {
      TypeBase::Builtin(builtin) => builtin.to_sql(),
      TypeBase::Custom(name) => name.display_name(),
    };
    if self.array {
      write!(formatter, "{base}[]")
    } else {
      formatter.write_str(&base)
    }
  }
}

impl BuiltinType {
  fn to_sql(&self) -> String {
    match self {
      Self::SmallInt => "smallint".to_string(),
      Self::Integer => "integer".to_string(),
      Self::BigInt => "bigint".to_string(),
      Self::Boolean => "boolean".to_string(),
      Self::Text => "text".to_string(),
      Self::Bytea => "bytea".to_string(),
      Self::Uuid => "uuid".to_string(),
      Self::Json => "json".to_string(),
      Self::Jsonb => "jsonb".to_string(),
      Self::Xml => "xml".to_string(),
      Self::Inet => "inet".to_string(),
      Self::Cidr => "cidr".to_string(),
      Self::Macaddr => "macaddr".to_string(),
      Self::Macaddr8 => "macaddr8".to_string(),
      Self::Money => "money".to_string(),
      Self::TsVector => "tsvector".to_string(),
      Self::TsQuery => "tsquery".to_string(),
      Self::Real => "real".to_string(),
      Self::DoublePrecision => "double precision".to_string(),
      Self::Numeric { precision, scale } => match (precision, scale) {
        (Some(precision), Some(scale)) => format!("numeric({precision}, {scale})"),
        (Some(precision), None) => format!("numeric({precision})"),
        _ => "numeric".to_string(),
      },
      Self::Varchar(size) => size.map_or_else(|| "varchar".to_string(), |size| format!("varchar({size})")),
      Self::Char(size) => size.map_or_else(|| "char".to_string(), |size| format!("char({size})")),
      Self::Bit(size) => size.map_or_else(|| "bit".to_string(), |size| format!("bit({size})")),
      Self::BitVarying(size) => size.map_or_else(
        || "bit varying".to_string(),
        |size| format!("bit varying({size})"),
      ),
      Self::Date => "date".to_string(),
      Self::Time {
        precision,
        with_time_zone,
      } => {
        let precision = precision.map_or_else(String::new, |precision| format!("({precision})"));
        let zone = if *with_time_zone {
          " with time zone"
        } else {
          " without time zone"
        };
        format!("time{precision}{zone}")
      },
      Self::Timestamp {
        precision,
        with_time_zone,
      } => {
        let precision = precision.map_or_else(String::new, |precision| format!("({precision})"));
        let zone = if *with_time_zone {
          " with time zone"
        } else {
          " without time zone"
        };
        format!("timestamp{precision}{zone}")
      },
      Self::Interval(field) => field
        .as_ref()
        .map_or_else(|| "interval".to_string(), |field| format!("interval {field}")),
      Self::Named(name) => name.clone(),
    }
  }
}

fn parse_base(text: &str) -> Result<TypeBase> {
  let lower = text.to_ascii_lowercase();

  if let Some(builtin) = parse_zoned_precision(&lower, text)? {
    return Ok(TypeBase::Builtin(builtin));
  }

  // Names with arguments.
  if let Some((name, args)) = split_arguments(text) {
    let name = name.trim().to_ascii_lowercase();
    let args = parse_arguments(args)?;
    return match name.as_str() {
      "numeric" | "decimal" => Ok(TypeBase::Builtin(match args.as_slice() {
        [] => BuiltinType::Numeric {
          precision: None,
          scale: None,
        },
        [precision] => BuiltinType::Numeric {
          precision: Some(*precision),
          scale: None,
        },
        [precision, scale] => BuiltinType::Numeric {
          precision: Some(*precision),
          scale: Some(*scale),
        },
        _ => {
          return Err(Error::Schema(format!(
            "numeric type takes at most two arguments: `{text}`"
          )))
        },
      })),
      "varchar" | "character varying" => Ok(TypeBase::Builtin(BuiltinType::Varchar(Some(only_argument(
        &args, text,
      )?)))),
      "char" | "character" => Ok(TypeBase::Builtin(BuiltinType::Char(Some(only_argument(
        &args, text,
      )?)))),
      "bit" => Ok(TypeBase::Builtin(BuiltinType::Bit(Some(only_argument(
        &args, text,
      )?)))),
      "bit varying" | "varbit" => Ok(TypeBase::Builtin(BuiltinType::BitVarying(Some(only_argument(
        &args, text,
      )?)))),
      "time" | "timetz" => Ok(TypeBase::Builtin(BuiltinType::Time {
        precision: Some(only_argument(&args, text)?),
        with_time_zone: name == "timetz",
      })),
      "timestamp" | "timestamptz" => Ok(TypeBase::Builtin(BuiltinType::Timestamp {
        precision: Some(only_argument(&args, text)?),
        with_time_zone: name == "timestamptz",
      })),
      _ => Err(Error::Schema(format!("type `{text}` does not take arguments"))),
    };
  }

  let base = match lower.as_str() {
    "int" | "int4" | "integer" | "serial" | "serial4" => BuiltinType::Integer,
    "int2" | "smallint" | "smallserial" | "serial2" => BuiltinType::SmallInt,
    "int8" | "bigint" | "bigserial" | "serial8" => BuiltinType::BigInt,
    "bool" | "boolean" => BuiltinType::Boolean,
    "text" => BuiltinType::Text,
    "bytea" => BuiltinType::Bytea,
    "uuid" => BuiltinType::Uuid,
    "json" => BuiltinType::Json,
    "jsonb" => BuiltinType::Jsonb,
    "xml" => BuiltinType::Xml,
    "inet" => BuiltinType::Inet,
    "cidr" => BuiltinType::Cidr,
    "macaddr" => BuiltinType::Macaddr,
    "macaddr8" => BuiltinType::Macaddr8,
    "money" => BuiltinType::Money,
    "tsvector" => BuiltinType::TsVector,
    "tsquery" => BuiltinType::TsQuery,
    "real" | "float4" => BuiltinType::Real,
    "double precision" | "float8" => BuiltinType::DoublePrecision,
    "numeric" | "decimal" => BuiltinType::Numeric {
      precision: None,
      scale: None,
    },
    "varchar" | "character varying" => BuiltinType::Varchar(None),
    "char" | "character" => BuiltinType::Char(None),
    "bit" => BuiltinType::Bit(None),
    "bit varying" | "varbit" => BuiltinType::BitVarying(None),
    "date" => BuiltinType::Date,
    "time" => BuiltinType::Time {
      precision: None,
      with_time_zone: false,
    },
    "timetz" => BuiltinType::Time {
      precision: None,
      with_time_zone: true,
    },
    "timestamp" => BuiltinType::Timestamp {
      precision: None,
      with_time_zone: false,
    },
    "timestamptz" => BuiltinType::Timestamp {
      precision: None,
      with_time_zone: true,
    },
    "interval" => BuiltinType::Interval(None),
    _ if lower == "timestamp with time zone" => BuiltinType::Timestamp {
      precision: None,
      with_time_zone: true,
    },
    _ if lower == "timestamp without time zone" => BuiltinType::Timestamp {
      precision: None,
      with_time_zone: false,
    },
    _ if lower == "time with time zone" => BuiltinType::Time {
      precision: None,
      with_time_zone: true,
    },
    _ if lower == "time without time zone" => BuiltinType::Time {
      precision: None,
      with_time_zone: false,
    },
    _ if lower.starts_with("interval ") => {
      BuiltinType::Interval(Some(text["interval ".len()..].trim().to_ascii_lowercase()))
    },
    "oid" | "regclass" | "regtype" | "regproc" | "regprocedure" | "regoper" | "regoperator"
    | "regnamespace" | "regconfig" | "regdictionary" | "name" | "pg_lsn" | "txid_snapshot" | "xid"
    | "xid8" | "cid" | "tid" | "point" | "line" | "lseg" | "box" | "path" | "polygon" | "circle"
    | "int4range" | "int8range" | "numrange" | "tsrange" | "tstzrange" | "daterange" | "int4multirange"
    | "int8multirange" | "nummultirange" | "tsmultirange" | "tstzmultirange" | "datemultirange" => {
      BuiltinType::Named(lower)
    },
    _ => return Ok(TypeBase::Custom(QualifiedName::parse(text)?)),
  };
  Ok(TypeBase::Builtin(base))
}

fn parse_zoned_precision(lower: &str, text: &str) -> Result<Option<BuiltinType>> {
  for (prefix, is_timestamp) in [("timestamp(", true), ("time(", false)] {
    let Some(rest) = lower.strip_prefix(prefix) else {
      continue;
    };
    let Some(close) = rest.find(')') else {
      continue;
    };
    let precision = rest[..close]
      .trim()
      .parse::<u32>()
      .map_err(|_| Error::Schema(format!("invalid type precision in `{text}`")))?;
    let suffix = rest[close + 1..].trim();
    let with_time_zone = match suffix {
      "with time zone" => true,
      "" | "without time zone" => false,
      _ => return Err(Error::Schema(format!("invalid time zone suffix in `{text}`"))),
    };
    return Ok(Some(if is_timestamp {
      BuiltinType::Timestamp {
        precision: Some(precision),
        with_time_zone,
      }
    } else {
      BuiltinType::Time {
        precision: Some(precision),
        with_time_zone,
      }
    }));
  }
  Ok(None)
}

fn split_arguments(text: &str) -> Option<(&str, &str)> {
  let open = text.find('(')?;
  if !text.ends_with(')') {
    return None;
  }
  Some((&text[..open], &text[open + 1..text.len() - 1]))
}

fn parse_arguments(raw: &str) -> Result<Vec<u32>> {
  raw
    .split(',')
    .map(|part| {
      part.trim().parse::<u32>().map_err(|_| {
        Error::Schema(format!(
          "type argument `{}` must be an unsigned integer",
          part.trim()
        ))
      })
    })
    .collect()
}

fn only_argument(args: &[u32], text: &str) -> Result<u32> {
  match args {
    [value] => Ok(*value),
    _ => Err(Error::Schema(format!(
      "type `{text}` requires exactly one argument"
    ))),
  }
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn every_builtin_and_common_alias_normalizes() {
    for (input, expected) in [
      ("smallint", "smallint"),
      ("int2", "smallint"),
      ("smallserial", "smallint"),
      ("serial2", "smallint"),
      ("integer", "integer"),
      ("int", "integer"),
      ("int4", "integer"),
      ("serial", "integer"),
      ("serial4", "integer"),
      ("bigint", "bigint"),
      ("int8", "bigint"),
      ("bigserial", "bigint"),
      ("serial8", "bigint"),
      ("boolean", "boolean"),
      ("bool", "boolean"),
      ("text", "text"),
      ("bytea", "bytea"),
      ("uuid", "uuid"),
      ("json", "json"),
      ("jsonb", "jsonb"),
      ("xml", "xml"),
      ("inet", "inet"),
      ("cidr", "cidr"),
      ("macaddr", "macaddr"),
      ("macaddr8", "macaddr8"),
      ("money", "money"),
      ("tsvector", "tsvector"),
      ("tsquery", "tsquery"),
      ("real", "real"),
      ("float4", "real"),
      ("double precision", "double precision"),
      ("float8", "double precision"),
      ("numeric", "numeric"),
      ("decimal", "numeric"),
      ("numeric(10)", "numeric(10)"),
      ("numeric(10, 2)", "numeric(10, 2)"),
      ("decimal(10,2)", "numeric(10, 2)"),
      ("varchar", "varchar"),
      ("character varying", "varchar"),
      ("varchar(42)", "varchar(42)"),
      ("character varying(42)", "varchar(42)"),
      ("char", "char"),
      ("character", "char"),
      ("char(5)", "char(5)"),
      ("character(5)", "char(5)"),
      ("bit", "bit"),
      ("bit(3)", "bit(3)"),
      ("bit varying", "bit varying"),
      ("varbit", "bit varying"),
      ("varbit(4)", "bit varying(4)"),
      ("date", "date"),
      ("time", "time without time zone"),
      ("time(3)", "time(3) without time zone"),
      ("timetz", "time with time zone"),
      ("timetz(3)", "time(3) with time zone"),
      ("time with time zone", "time with time zone"),
      ("time without time zone", "time without time zone"),
      ("timestamp", "timestamp without time zone"),
      ("timestamp(6)", "timestamp(6) without time zone"),
      ("timestamptz", "timestamp with time zone"),
      ("timestamptz(2)", "timestamp(2) with time zone"),
      ("timestamp with time zone", "timestamp with time zone"),
      ("timestamp without time zone", "timestamp without time zone"),
      ("interval", "interval"),
      ("interval day to second", "interval day to second"),
      ("oid", "oid"),
      ("regclass", "regclass"),
      ("int4range", "int4range"),
      ("tstzmultirange", "tstzmultirange"),
    ] {
      let parsed = PgType::parse(input).unwrap_or_else(|error| panic!("{input}: {error}"));
      assert_eq!(parsed.to_string(), expected, "input `{input}`");
    }
  }

  #[test]
  fn malformed_type_arguments_are_rejected() {
    for input in [
      "numeric(1, 2, 3)",
      "varchar(a)",
      "char(1, 2)",
      "text(1)",
      "timestamp(x)",
      "",
    ] {
      assert!(PgType::parse(input).is_err(), "`{input}` must be rejected");
    }
  }

  #[test]
  fn aliases_normalize() {
    for (input, expected) in [
      ("int", "integer"),
      ("int4", "integer"),
      ("serial", "integer"),
      ("bool", "boolean"),
      ("float8", "double precision"),
      ("float4", "real"),
      ("decimal(12, 2)", "numeric(12, 2)"),
      ("timestamptz(3)", "timestamp(3) with time zone"),
      ("timestamp(3) with time zone", "timestamp(3) with time zone"),
      ("timetz", "time with time zone"),
      ("varchar(300)", "varchar(300)"),
      ("character varying(30)", "varchar(30)"),
      ("bit varying(8)", "bit varying(8)"),
      ("interval day to second", "interval day to second"),
    ] {
      assert_eq!(PgType::parse(input).expect("type").to_string(), expected);
    }
  }

  #[test]
  fn arrays_are_decoded_once() {
    let ty = PgType::parse("bigint[][]").expect("type");
    assert!(ty.array);
    assert_eq!(ty.to_string(), "bigint[]");
  }

  #[test]
  fn custom_types_keep_schema() {
    let ty = PgType::parse("app.job_status[]").expect("type");
    assert_eq!(ty.custom_name().expect("custom").schema.as_deref(), Some("app"));
    assert_eq!(ty.custom_name().expect("custom").name.as_str(), "job_status");
    assert_eq!(ty.to_string(), "app.job_status[]");
  }

  #[test]
  fn unqualified_unknown_types_are_custom() {
    let ty = PgType::parse("citext").expect("type");
    assert_eq!(ty.to_string(), "citext");
  }
}
