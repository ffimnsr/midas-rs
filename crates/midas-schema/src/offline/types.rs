//! SQLx `Describe` metadata for Postgres types.

use serde_json::{
  json,
  Value,
};

use crate::schema::ir::{
  QualifiedName,
  Schema,
};
use crate::schema::types::{
  BuiltinType,
  PgType,
  TypeBase,
};

pub(super) fn type_info(schema: &Schema, pg_type: &PgType) -> Value {
  let base = match &pg_type.base {
    TypeBase::Builtin(builtin) => builtin_type_info(builtin),
    TypeBase::Custom(name) => custom_type_info(schema, name),
  };
  if !pg_type.array {
    return base;
  }
  match &pg_type.base {
    TypeBase::Builtin(builtin) => builtin_array_info(builtin),
    TypeBase::Custom(name) => json!({
      "Custom": {
        "name": format!("{}[]", name.display_name()),
        "kind": { "Array": base },
      }
    }),
  }
}

fn builtin_type_info(builtin: &BuiltinType) -> Value {
  let name = match builtin {
    BuiltinType::SmallInt => "Int2",
    BuiltinType::Integer => "Int4",
    BuiltinType::BigInt => "Int8",
    BuiltinType::Boolean => "Bool",
    BuiltinType::Text => "Text",
    BuiltinType::Bytea => "Bytea",
    BuiltinType::Uuid => "Uuid",
    BuiltinType::Json => "Json",
    BuiltinType::Jsonb => "Jsonb",
    BuiltinType::Xml => "Text",
    BuiltinType::Inet => "Inet",
    BuiltinType::Cidr => "Cidr",
    BuiltinType::Macaddr => "Macaddr",
    BuiltinType::Macaddr8 => "Macaddr8",
    BuiltinType::Money => "Money",
    BuiltinType::TsVector | BuiltinType::TsQuery => "Text",
    BuiltinType::Real => "Float4",
    BuiltinType::DoublePrecision => "Float8",
    BuiltinType::Numeric { .. } => "Numeric",
    BuiltinType::Varchar(_) => "Varchar",
    BuiltinType::Char(_) => "Bpchar",
    BuiltinType::Bit(_) => "Bit",
    BuiltinType::BitVarying(_) => "Varbit",
    BuiltinType::Date => "Date",
    BuiltinType::Time { with_time_zone, .. } => {
      if *with_time_zone {
        "Timetz"
      } else {
        "Time"
      }
    },
    BuiltinType::Timestamp { with_time_zone, .. } => {
      if *with_time_zone {
        "Timestamptz"
      } else {
        "Timestamp"
      }
    },
    BuiltinType::Interval(_) => "Interval",
    BuiltinType::Named(name) => return named_type_info(name),
  };
  Value::String(name.to_string())
}

fn builtin_array_info(builtin: &BuiltinType) -> Value {
  let name = match builtin {
    BuiltinType::SmallInt => Some("Int2Array"),
    BuiltinType::Integer => Some("Int4Array"),
    BuiltinType::BigInt => Some("Int8Array"),
    BuiltinType::Boolean => Some("BoolArray"),
    BuiltinType::Text => Some("TextArray"),
    BuiltinType::Bytea => Some("ByteaArray"),
    BuiltinType::Uuid => Some("UuidArray"),
    BuiltinType::Json => Some("JsonArray"),
    BuiltinType::Jsonb => Some("JsonbArray"),
    BuiltinType::Real => Some("Float4Array"),
    BuiltinType::DoublePrecision => Some("Float8Array"),
    BuiltinType::Numeric { .. } => Some("NumericArray"),
    BuiltinType::Varchar(_) => Some("VarcharArray"),
    BuiltinType::Char(_) => Some("BpcharArray"),
    BuiltinType::Date => Some("DateArray"),
    BuiltinType::Time {
      with_time_zone: false,
      ..
    } => Some("TimeArray"),
    BuiltinType::Time {
      with_time_zone: true, ..
    } => Some("TimetzArray"),
    BuiltinType::Timestamp {
      with_time_zone: false,
      ..
    } => Some("TimestampArray"),
    BuiltinType::Timestamp {
      with_time_zone: true, ..
    } => Some("TimestamptzArray"),
    BuiltinType::Interval(_) => Some("IntervalArray"),
    BuiltinType::Inet => Some("InetArray"),
    BuiltinType::Cidr => Some("CidrArray"),
    BuiltinType::Macaddr => Some("MacaddrArray"),
    BuiltinType::Macaddr8 => Some("Macaddr8Array"),
    BuiltinType::Money => Some("MoneyArray"),
    BuiltinType::Bit(_) => Some("BitArray"),
    BuiltinType::BitVarying(_) => Some("VarbitArray"),
    _ => None,
  };
  name.map_or_else(
    || {
      let inner = builtin_type_info(builtin);
      json!({
        "Custom": {
          "name": format!("{}[]", PgType {
            base: TypeBase::Builtin(builtin.clone()),
            array: false,
          }),
          "kind": { "Array": inner },
        }
      })
    },
    |name| Value::String(name.to_string()),
  )
}

fn named_type_info(name: &str) -> Value {
  let variant = match name {
    "oid" => Some("Oid"),
    "int4range" => Some("Int4Range"),
    "int8range" => Some("Int8Range"),
    "numrange" => Some("NumRange"),
    "tsrange" => Some("TsRange"),
    "tstzrange" => Some("TstzRange"),
    "daterange" => Some("DateRange"),
    _ => None,
  };
  variant.map_or_else(
    || {
      json!({
        "Custom": {
          "name": name,
          "kind": "Simple",
        }
      })
    },
    |variant| Value::String(variant.to_string()),
  )
}

fn custom_type_info(schema: &Schema, name: &QualifiedName) -> Value {
  let qualified = if name.schema.is_some() {
    name.clone()
  } else {
    QualifiedName::new(Some(schema.project.default_schema.clone()), &name.name)
  };
  // SQLx records `pg_type.typname`, which is not schema-qualified.
  if let Some(enum_type) = schema.enums.get(&qualified) {
    return json!({
      "Custom": {
        "name": qualified.name,
        "kind": { "Enum": enum_type.values },
      }
    });
  }
  if let Some(domain) = schema.domains.get(&qualified) {
    return json!({
      "Custom": {
        "name": qualified.name,
        "kind": { "Domain": type_info(schema, &domain.ty) },
      }
    });
  }
  json!({
    "Custom": {
      "name": qualified.name,
      "kind": "Simple",
    }
  })
}

#[cfg(test)]
mod tests {
  use std::path::Path;

  use super::*;
  use crate::schema::parse::parse_str;
  use crate::schema::resolve::resolve;

  #[test]
  fn custom_enum_metadata_uses_the_unqualified_typname() {
    let schema = resolve(
      parse_str(
        "version = 1\n[[enum]]\nschema = \"public\"\nname = \"todo_status\"\nvalues = [\"pending\"]\n",
        Path::new("schema.toml"),
      )
      .expect("parse"),
    )
    .expect("resolve");
    let ty = PgType {
      base: TypeBase::Custom(QualifiedName::new(Some("public".to_string()), "todo_status")),
      array: false,
    };

    let info = type_info(&schema, &ty);
    assert_eq!(info["Custom"]["name"].as_str(), Some("todo_status"));
  }
}
