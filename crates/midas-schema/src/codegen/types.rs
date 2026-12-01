//! Postgres-to-Rust type mapping for generated SQLx models.

use crate::schema::ir::{
  QualifiedName,
  Schema,
};
use crate::schema::types::{
  BuiltinType,
  PgType,
  TypeBase,
};
use crate::{
  Error,
  Result,
};

use super::naming;

/// A mapped Rust type plus an optional diagnostic.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MappedType {
  /// Rust type spelling.
  pub rust: String,
  /// Warning emitted when the mapping is lossy or unsupported.
  pub warning: Option<String>,
}

impl MappedType {
  fn new(rust: impl Into<String>) -> Self {
    Self {
      rust: rust.into(),
      warning: None,
    }
  }

  fn warned(rust: impl Into<String>, warning: impl Into<String>) -> Self {
    Self {
      rust: rust.into(),
      warning: Some(warning.into()),
    }
  }
}

/// Map a Postgres type to Rust, applying array and nullability wrappers.
pub fn map_type(schema: &Schema, ty: &PgType, nullable: bool) -> Result<MappedType> {
  let base = map_base(schema, &ty.base)?;
  let rust = if ty.array {
    format!("Vec<{}>", base.rust)
  } else {
    base.rust
  };
  let rust = if nullable { format!("Option<{rust}>") } else { rust };
  Ok(MappedType {
    rust,
    warning: base.warning,
  })
}

fn map_base(schema: &Schema, base: &TypeBase) -> Result<MappedType> {
  match base {
    TypeBase::Builtin(builtin) => map_builtin(builtin),
    TypeBase::Custom(name) => map_custom(schema, name),
  }
}

fn map_builtin(builtin: &BuiltinType) -> Result<MappedType> {
  let mapped = match builtin {
    BuiltinType::SmallInt => MappedType::new("i16"),
    BuiltinType::Integer => MappedType::new("i32"),
    BuiltinType::BigInt => MappedType::new("i64"),
    BuiltinType::Boolean => MappedType::new("bool"),
    BuiltinType::Text | BuiltinType::Varchar(_) | BuiltinType::Char(_) => MappedType::new("String"),
    BuiltinType::Bytea => MappedType::new("Vec<u8>"),
    BuiltinType::Uuid => {
      require_feature(cfg!(feature = "codegen-uuid"), "uuid")?;
      MappedType::new("uuid::Uuid")
    },
    BuiltinType::Json | BuiltinType::Jsonb => {
      require_feature(cfg!(feature = "codegen-json"), "json")?;
      MappedType::new("serde_json::Value")
    },
    BuiltinType::Numeric { .. } => {
      require_feature(cfg!(feature = "codegen-decimal"), "numeric")?;
      MappedType::new("rust_decimal::Decimal")
    },
    BuiltinType::Timestamp { with_time_zone, .. } => {
      require_feature(cfg!(feature = "codegen-chrono"), "timestamp")?;
      if *with_time_zone {
        MappedType::new("chrono::DateTime<chrono::Utc>")
      } else {
        MappedType::new("chrono::NaiveDateTime")
      }
    },
    BuiltinType::Date => {
      require_feature(cfg!(feature = "codegen-chrono"), "date")?;
      MappedType::new("chrono::NaiveDate")
    },
    BuiltinType::Time { .. } => {
      require_feature(cfg!(feature = "codegen-chrono"), "time")?;
      MappedType::new("chrono::NaiveTime")
    },
    BuiltinType::Real => MappedType::new("f32"),
    BuiltinType::DoublePrecision => MappedType::new("f64"),
    BuiltinType::Interval(_) => MappedType::new("sqlx::postgres::types::PgInterval"),
    BuiltinType::Money => MappedType::warned(
      "String",
      "`money` has no portable SQLx type; generated field uses `String`",
    ),
    BuiltinType::Inet | BuiltinType::Cidr => MappedType::warned(
      "String",
      "network types require the SQLx `ipnetwork` feature; generated field uses `String`",
    ),
    BuiltinType::Macaddr | BuiltinType::Macaddr8 => MappedType::warned(
      "String",
      "MAC address types have no portable SQLx type; generated field uses `String`",
    ),
    BuiltinType::Xml => MappedType::warned("String", "`xml` maps to `String`"),
    BuiltinType::TsVector | BuiltinType::TsQuery => {
      MappedType::warned("String", "text-search types map to `String`")
    },
    BuiltinType::Bit(_) | BuiltinType::BitVarying(_) => {
      MappedType::warned("Vec<u8>", "bit-string types map to `Vec<u8>`")
    },
    BuiltinType::Named(name) => named_builtin(name),
  };
  Ok(mapped)
}

fn named_builtin(name: &str) -> MappedType {
  match name {
    "oid" | "xid" | "cid" => MappedType::new("u32"),
    "regclass" | "regtype" | "regproc" | "regprocedure" | "regnamespace" | "regrole" => {
      MappedType::warned("String", format!("`{name}` maps to `String`"))
    },
    "xml" => MappedType::warned("String", "`xml` maps to `String`"),
    other => MappedType::warned(
      "String",
      format!("no SQLx mapping for built-in type `{other}`; generated field uses `String`"),
    ),
  }
}

fn map_custom(schema: &Schema, name: &QualifiedName) -> Result<MappedType> {
  let key = resolve_key(schema, name);
  if let Some(found) = key.as_ref().and_then(|key| schema.enums.get_key_value(key)) {
    return Ok(MappedType::new(naming::type_name(&found.1.name.name)));
  }
  if let Some(found) = key.as_ref().and_then(|key| schema.domains.get_key_value(key)) {
    return Ok(MappedType::new(naming::type_name(&found.1.name.name)));
  }
  if key
    .as_ref()
    .is_some_and(|key| schema.composites.contains_key(key))
  {
    return Ok(MappedType::warned(
      "String",
      format!(
        "composite type `{}` is not supported by SQLx; generated field uses `String`",
        name.display_name()
      ),
    ));
  }
  Ok(MappedType::warned(
    "String",
    format!(
      "unknown custom type `{}`; generated field uses `String`",
      name.display_name()
    ),
  ))
}

fn resolve_key(schema: &Schema, name: &QualifiedName) -> Option<QualifiedName> {
  if name.schema.is_some() {
    return Some(name.clone());
  }
  let qualified = QualifiedName::new(Some(schema.project.default_schema.clone()), &name.name);
  if schema.enums.contains_key(&qualified)
    || schema.domains.contains_key(&qualified)
    || schema.composites.contains_key(&qualified)
  {
    Some(qualified)
  } else if schema.enums.contains_key(name)
    || schema.domains.contains_key(name)
    || schema.composites.contains_key(name)
  {
    Some(name.clone())
  } else {
    None
  }
}

fn require_feature(enabled: bool, name: &str) -> Result<()> {
  if enabled {
    return Ok(());
  }
  Err(Error::Unsupported(format!(
    "generating `{name}` columns requires the `codegen-{name}` feature"
  )))
}

#[cfg(test)]
mod tests {
  use crate::schema::ir::{
    DefaultValue,
    DomainType,
    EnumType,
    Schema,
  };

  use super::*;

  fn schema() -> Schema {
    let mut schema = Schema::default();
    let status = QualifiedName::new(Some("public".to_string()), "status");
    schema.enums.insert(
      status.clone(),
      EnumType {
        name: status,
        values: vec!["active".to_string()],
        on_remove_value: None,
        comment: None,
      },
    );
    let email = QualifiedName::new(Some("public".to_string()), "email");
    schema.domains.insert(
      email.clone(),
      DomainType {
        name: email,
        ty: PgType::parse("text").expect("type"),
        not_null: true,
        default: None::<DefaultValue>,
        collation: None,
        constraints: Vec::new(),
        comment: None,
      },
    );
    schema
  }

  fn mapped(ty: &str, nullable: bool) -> String {
    map_type(&schema(), &PgType::parse(ty).expect("type"), nullable)
      .expect("mapping")
      .rust
  }

  #[test]
  fn scalar_mappings_match_sqlx() {
    let cases = [
      ("bigint", "i64"),
      ("integer", "i32"),
      ("smallint", "i16"),
      ("boolean", "bool"),
      ("text", "String"),
      ("varchar(40)", "String"),
      ("bytea", "Vec<u8>"),
      ("uuid", "uuid::Uuid"),
      ("json", "serde_json::Value"),
      ("jsonb", "serde_json::Value"),
      ("numeric(10,2)", "rust_decimal::Decimal"),
      ("timestamp", "chrono::NaiveDateTime"),
      ("timestamptz", "chrono::DateTime<chrono::Utc>"),
      ("date", "chrono::NaiveDate"),
      ("time", "chrono::NaiveTime"),
      ("real", "f32"),
      ("double precision", "f64"),
      ("status", "Status"),
      ("email", "Email"),
    ];
    for (pg, rust) in cases {
      assert_eq!(mapped(pg, false), rust, "{pg}");
    }
  }

  #[test]
  fn arrays_and_nullability_wrap_the_base_type() {
    assert_eq!(mapped("integer[]", false), "Vec<i32>");
    assert_eq!(mapped("text[]", true), "Option<Vec<String>>");
    assert_eq!(mapped("uuid", true), "Option<uuid::Uuid>");
  }

  #[test]
  fn alias_types_use_the_canonical_mapping() {
    assert_eq!(mapped("int", false), "i32");
    assert_eq!(mapped("bool", false), "bool");
    assert_eq!(mapped("timestamptz", false), "chrono::DateTime<chrono::Utc>");
  }

  #[test]
  fn unknown_custom_types_fall_back_with_a_warning() {
    let mapped = map_type(&schema(), &PgType::parse("mystery").expect("type"), false).expect("mapping");
    assert_eq!(mapped.rust, "String");
    assert!(mapped.warning.expect("warning").contains("unknown custom type"));
  }
}
