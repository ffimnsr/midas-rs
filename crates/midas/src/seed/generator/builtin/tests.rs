//! Provider unit tests.

use super::*;
use crate::seed::config::GeneratorSpec;
use crate::seed::rng::Rng;
use crate::seed::time::CivilTime;
use crate::seed::value::SeedValue;

fn table(raw: &str) -> toml::Value {
  toml::from_str(raw).expect("toml table")
}

fn reference() -> CivilTime {
  crate::seed::time::parse_rfc3339("2025-01-01T00:00:00Z").expect("reference")
}

fn generate(name: &str, ty: &SeedType) -> SeedValue {
  let spec = GeneratorSpec::named(name);
  let mut provider = Provider::from_spec(&spec, ty).expect("provider");
  let mut rng = Rng::stream(1, &["table", name]);
  provider.generate(&mut rng, reference(), ty).expect("value")
}

#[test]
fn every_value_provider_generates_its_type() {
  let text = || SeedType::Text { max_len: None };
  let timestamp = || SeedType::Timestamp { with_time_zone: true };
  let cases: Vec<(&str, SeedType)> = vec![
    ("uuid_v4", SeedType::Uuid),
    ("uuid_v7", SeedType::Uuid),
    ("sequence", SeedType::Int),
    ("first_name", text()),
    ("last_name", text()),
    ("name", text()),
    ("username", text()),
    ("email", text()),
    ("safe_email", text()),
    ("phone", text()),
    ("company", text()),
    ("job_title", text()),
    ("country", text()),
    ("country_code", text()),
    ("city", text()),
    ("address", text()),
    ("postal_code", text()),
    ("latitude", SeedType::Float),
    ("longitude", SeedType::Float),
    ("word", text()),
    ("words", text()),
    ("text", text()),
    ("sentence", text()),
    ("paragraph", text()),
    ("slug", text()),
    ("url", text()),
    ("domain", text()),
    ("ipv4", SeedType::Inet),
    ("ipv6", SeedType::Inet),
    ("macaddr", SeedType::Macaddr),
    ("now", timestamp()),
    ("past_datetime", timestamp()),
    ("future_datetime", timestamp()),
    ("timestamp", timestamp()),
    ("date", SeedType::Date),
    (
      "time",
      SeedType::Time {
        with_time_zone: false,
      },
    ),
    ("bool", SeedType::Bool),
    ("int", SeedType::Int),
    ("float", SeedType::Float),
    (
      "decimal",
      SeedType::Decimal {
        precision: Some(10),
        scale: Some(2),
      },
    ),
    ("bytes", SeedType::Bytes),
    ("json", SeedType::Json { binary: true }),
    (
      "bit",
      SeedType::Bit {
        varying: false,
        length: Some(8),
      },
    ),
    ("null", SeedType::Int),
    ("skip", SeedType::Int),
  ];
  for (name, ty) in cases {
    let spec = GeneratorSpec::named(name);
    let mut provider =
      Provider::from_spec(&spec, &ty).unwrap_or_else(|error| panic!("`{name}` must build: {error}"));
    let mut rng = Rng::stream(1, &["providers", name]);
    provider
      .generate(&mut rng, reference(), &ty)
      .unwrap_or_else(|error| panic!("`{name}` must generate: {error}"));
  }

  for (name, config, ty) in [
    (
      "enum",
      toml::Value::Array(vec![
        toml::Value::String("a".to_string()),
        toml::Value::String("b".to_string()),
      ]),
      text(),
    ),
    (
      "one_of",
      toml::Value::Array(vec![toml::Value::Integer(1), toml::Value::Integer(2)]),
      SeedType::Int,
    ),
    ("constant", toml::Value::String("fixed".to_string()), text()),
  ] {
    let spec = GeneratorSpec::configured(name, config);
    let mut provider =
      Provider::from_spec(&spec, &ty).unwrap_or_else(|error| panic!("`{name}` must build: {error}"));
    let mut rng = Rng::stream(1, &["providers", name]);
    provider
      .generate(&mut rng, reference(), &ty)
      .unwrap_or_else(|error| panic!("`{name}` must generate: {error}"));
  }
}

#[test]
fn known_provider_list_covers_the_contract() {
  for name in [
    "uuid_v4",
    "uuid_v7",
    "sequence",
    "safe_email",
    "past_datetime",
    "decimal",
    "enum",
    "null",
    "skip",
    "references",
    "array",
  ] {
    assert!(is_known(name), "missing `{name}`");
  }
  assert!(!is_known("nope"));
}

#[test]
fn providers_are_deterministic() {
  for (name, ty) in [
    ("uuid_v4", SeedType::Uuid),
    ("uuid_v7", SeedType::Uuid),
    ("safe_email", SeedType::Text { max_len: None }),
    ("past_datetime", SeedType::Timestamp { with_time_zone: true }),
    ("int", SeedType::Int),
    ("json", SeedType::Json { binary: true }),
    ("ipv4", SeedType::Inet),
  ] {
    assert_eq!(generate(name, &ty), generate(name, &ty), "`{name}`");
  }
}

#[test]
fn uuids_are_structural() {
  let SeedValue::Uuid(uuid) = generate("uuid_v4", &SeedType::Uuid) else {
    panic!("expected uuid");
  };
  assert_eq!(uuid.len(), 36);
  assert_eq!(&uuid[14..15], "4");
  assert!(matches!(&uuid[19..20], "8" | "9" | "a" | "b"));

  let SeedValue::Uuid(uuid) = generate("uuid_v7", &SeedType::Uuid) else {
    panic!("expected uuid");
  };
  assert_eq!(&uuid[14..15], "7");
}

#[test]
fn structured_specs_are_validated_and_respected() {
  let ty = SeedType::Int;
  let spec = GeneratorSpec::configured("int", table("min = 10\nmax = 12"));
  let mut provider = Provider::from_spec(&spec, &ty).expect("provider");
  let mut rng = Rng::stream(3, &["test"]);
  for _ in 0..50 {
    let SeedValue::Int(value) = provider.generate(&mut rng, reference(), &ty).expect("value") else {
      panic!("expected int");
    };
    assert!((10..=12).contains(&value));
  }

  let bad = GeneratorSpec::configured("int", table("min = 5\nmax = 1"));
  assert!(Provider::from_spec(&bad, &ty).is_err());

  let unknown = GeneratorSpec::configured("int", table("minimum = 1"));
  assert!(Provider::from_spec(&unknown, &ty).is_err());
}

#[test]
fn sequence_is_monotonic() {
  let ty = SeedType::Int;
  let spec = GeneratorSpec::configured("sequence", table("start = 5\nstep = 2"));
  let mut provider = Provider::from_spec(&spec, &ty).expect("provider");
  let mut rng = Rng::stream(1, &["sequence"]);
  for expected in [5, 7, 9] {
    assert_eq!(
      provider.generate(&mut rng, reference(), &ty).expect("value"),
      SeedValue::Int(expected)
    );
  }
}

#[test]
fn null_and_skip_are_special() {
  let null = Provider::from_spec(&GeneratorSpec::named("null"), &SeedType::Int).expect("null");
  assert!(null.forces_null());
  let skip = Provider::from_spec(&GeneratorSpec::named("skip"), &SeedType::Int).expect("skip");
  assert!(skip.skips());
}

#[test]
fn type_mismatches_are_rejected() {
  let spec = GeneratorSpec::named("uuid_v4");
  let error = Provider::from_spec(&spec, &SeedType::Int).expect_err("mismatch");
  assert!(error.to_string().contains("cannot produce values"));

  let spec = GeneratorSpec::named("email");
  assert!(Provider::from_spec(&spec, &SeedType::Timestamp { with_time_zone: true }).is_err());
}

#[test]
fn references_parse_qualified_targets() {
  let spec = GeneratorSpec::configured("references", toml::Value::String("public.orgs.id".to_string()));
  let provider = Provider::from_spec(&spec, &SeedType::Int).expect("references");
  assert!(matches!(
    provider,
    Provider::Reference { table, column } if table == "public.orgs" && column == "id"
  ));
  let error = Provider::from_spec(
    &GeneratorSpec::configured("references", toml::Value::String("orgs".to_string())),
    &SeedType::Int,
  )
  .expect_err("missing column");
  assert!(error.to_string().contains("references expects"));
}

#[test]
fn arrays_nest_element_generators() {
  let ty = SeedType::Array(Box::new(SeedType::Int));
  let spec = GeneratorSpec::configured("array", table("element = \"int\"\nmin = 2\nmax = 2"));
  let mut provider = Provider::from_spec(&spec, &ty).expect("array");
  let mut rng = Rng::stream(1, &["array"]);
  let SeedValue::Array(values) = provider.generate(&mut rng, reference(), &ty).expect("value") else {
    panic!("expected array");
  };
  assert_eq!(values.len(), 2);
  assert!(values.iter().all(|value| matches!(value, SeedValue::Int(_))));
}

#[test]
fn inference_covers_common_column_names() {
  let email = Provider::infer("email", &SeedType::Text { max_len: None }).expect("email");
  assert_eq!(email, Provider::SafeEmail);
  let id = Provider::infer("org_id", &SeedType::Int).expect("id");
  assert!(matches!(id, Provider::Int { min: 1, .. }));
  let created =
    Provider::infer("created_at", &SeedType::Timestamp { with_time_zone: true }).expect("created");
  assert!(matches!(created, Provider::PastDatetime { .. }));
  let uuid = Provider::infer("public_id", &SeedType::Uuid).expect("uuid");
  assert_eq!(uuid, Provider::UuidV4);
  let payload = Provider::infer("payload", &SeedType::Json { binary: true }).expect("json");
  assert_eq!(payload, Provider::Json);
}

#[test]
fn text_respects_column_length() {
  let ty = SeedType::Text { max_len: Some(4) };
  let SeedValue::Text(text) = generate("text", &ty) else {
    panic!("expected text");
  };
  assert!(text.chars().count() <= 4);
}

#[test]
fn decimal_respects_requested_scale() {
  let ty = SeedType::Decimal {
    precision: Some(8),
    scale: Some(3),
  };
  let spec = GeneratorSpec::named("decimal");
  let mut provider = Provider::from_spec(&spec, &ty).expect("decimal");
  let mut rng = Rng::stream(2, &["decimal"]);
  let SeedValue::Decimal(text) = provider.generate(&mut rng, reference(), &ty).expect("value") else {
    panic!("expected decimal");
  };
  let fraction = text.split_once('.').map(|(_, fraction)| fraction).unwrap_or("");
  assert_eq!(fraction.len(), 3);
}
