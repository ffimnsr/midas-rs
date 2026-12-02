//! Provider value generation and value-format helpers.

use crate::seed::generator::data;
use crate::seed::rng::Rng;
use crate::seed::schema::SeedType;
use crate::seed::time::CivilTime;
use crate::seed::value::{
  normalize_decimal,
  SeedValue,
};
use crate::{
  Error,
  Result,
};

use super::Provider;

impl Provider {
  /// Produce one value.
  pub fn generate(&mut self, rng: &mut Rng, reference: CivilTime, ty: &SeedType) -> Result<SeedValue> {
    let value = match self {
      Self::UuidV4 => SeedValue::Uuid(uuid_v4(rng)),
      Self::UuidV7 => SeedValue::Uuid(uuid_v7(rng, reference)),
      Self::Sequence { next, step } => {
        let value = *next;
        *next = next.saturating_add(*step);
        SeedValue::Int(value)
      },
      Self::FirstName => SeedValue::Text(pick(rng, data::FIRST_NAMES).to_string()),
      Self::LastName => SeedValue::Text(pick(rng, data::LAST_NAMES).to_string()),
      Self::Name => SeedValue::Text(format!(
        "{} {}",
        pick(rng, data::FIRST_NAMES),
        pick(rng, data::LAST_NAMES)
      )),
      Self::Username => SeedValue::Text(format!(
        "{}{}",
        pick(rng, data::FIRST_NAMES),
        rng.range_usize(1, 9_999)
      )),
      Self::Email | Self::SafeEmail => SeedValue::Text(format!(
        "{}.{}@example.com",
        pick(rng, data::FIRST_NAMES),
        rng.range_usize(1, 9_999)
      )),
      Self::Phone => SeedValue::Text(format!("+1-555-{:04}", rng.range_usize(0, 9_999))),
      Self::Company => SeedValue::Text(pick(rng, data::COMPANIES).to_string()),
      Self::JobTitle => SeedValue::Text(pick(rng, data::JOB_TITLES).to_string()),
      Self::Country => SeedValue::Text(pick_one(rng, data::COUNTRIES).0.to_string()),
      Self::CountryCode => SeedValue::Text(pick_one(rng, data::COUNTRIES).1.to_string()),
      Self::City => SeedValue::Text(pick(rng, data::CITIES).to_string()),
      Self::Address => SeedValue::Text(format!(
        "{} {}",
        rng.range_usize(1, 9_999),
        pick(rng, data::STREETS)
      )),
      Self::PostalCode => SeedValue::Text(format!("{:05}", rng.range_usize(0, 99_999))),
      Self::Latitude => SeedValue::Float(round6(rng.next_f64() * 180.0 - 90.0)),
      Self::Longitude => SeedValue::Float(round6(rng.next_f64() * 360.0 - 180.0)),
      Self::Word => SeedValue::Text(pick(rng, data::WORDS).to_string()),
      Self::Words { min, max } => {
        let count = rng.range_usize(*min, *max);
        let words = (0..count)
          .map(|_| pick(rng, data::WORDS))
          .collect::<Vec<_>>()
          .join(" ");
        SeedValue::Text(words)
      },
      Self::Text { min, max } => {
        let count = rng.range_usize(*min, *max);
        let text = (0..count)
          .map(|_| (b'a' + rng.range_usize(0, 25) as u8) as char)
          .collect::<String>();
        SeedValue::Text(text)
      },
      Self::Sentence => SeedValue::Text(format!(
        "{}{}.",
        capitalize(pick(rng, data::WORDS)),
        (1..rng.range_usize(3, 9))
          .map(|_| format!(" {}", pick(rng, data::WORDS)))
          .collect::<String>()
      )),
      Self::Paragraph => {
        let sentences = rng.range_usize(2, 4);
        let mut text = String::new();
        for index in 0..sentences {
          if index > 0 {
            text.push(' ');
          }
          text.push_str(&capitalize(pick(rng, data::WORDS)));
          text.push_str(
            &(1..rng.range_usize(3, 9))
              .map(|_| format!(" {}", pick(rng, data::WORDS)))
              .collect::<String>(),
          );
          text.push('.');
        }
        SeedValue::Text(text)
      },
      Self::Slug => SeedValue::Text(
        (0..rng.range_usize(2, 3))
          .map(|_| pick(rng, data::WORDS))
          .collect::<Vec<_>>()
          .join("-"),
      ),
      Self::Url => SeedValue::Text(format!(
        "https://example.com/{}-{}",
        pick(rng, data::WORDS),
        rng.range_usize(1, 9_999)
      )),
      Self::Domain => SeedValue::Text(format!("{}.example.com", pick(rng, data::WORDS))),
      Self::Ipv4 => SeedValue::Text(format!(
        "{}.{}.{}.{}",
        rng.range_usize(1, 223),
        rng.range_usize(0, 255),
        rng.range_usize(0, 255),
        rng.range_usize(1, 254)
      )),
      Self::Ipv6 => SeedValue::Text(
        (0..8)
          .map(|_| format!("{:x}", rng.range_usize(0, 0xffff)))
          .collect::<Vec<_>>()
          .join(":"),
      ),
      Self::Macaddr => {
        let groups = if matches!(ty, SeedType::Macaddr8) { 8 } else { 6 };
        SeedValue::Text(
          (0..groups)
            .map(|_| format!("{:02x}", rng.range_usize(0, 255)))
            .collect::<Vec<_>>()
            .join(":"),
        )
      },
      Self::Now => SeedValue::Timestamp(reference.to_rfc3339()),
      Self::PastDatetime { days } => {
        let offset = rng.range_i64(0, i64::from(*days) * 86_400);
        SeedValue::Timestamp(reference.add_seconds(-offset)?.to_rfc3339())
      },
      Self::FutureDatetime { days } => {
        let offset = rng.range_i64(0, i64::from(*days) * 86_400);
        SeedValue::Timestamp(reference.add_seconds(offset)?.to_rfc3339())
      },
      Self::Date => {
        let offset = rng.range_i64(0, 365);
        SeedValue::Date(reference.add_days(-offset)?.to_date())
      },
      Self::Time => SeedValue::Time(format!(
        "{:02}:{:02}:{:02}",
        rng.range_usize(0, 23),
        rng.range_usize(0, 59),
        rng.range_usize(0, 59)
      )),
      Self::Timestamp => {
        let offset = rng.range_i64(0, 365 * 86_400);
        SeedValue::Timestamp(reference.add_seconds(-offset)?.to_rfc3339())
      },
      Self::Bool => SeedValue::Bool(rng.chance_bp(5_000)),
      Self::Int { min, max } => SeedValue::Int(rng.range_i64(*min, *max)),
      Self::Float { min, max } => SeedValue::Float(*min + rng.next_f64() * (*max - *min)),
      Self::Decimal {
        precision,
        scale,
        min,
        max,
      } => {
        let value = *min + rng.next_f64() * (*max - *min);
        let scale_value = *scale as usize;
        let text = format!("{value:.scale_value$}");
        let text = if let Some(precision) = precision {
          let integer_digits = precision.saturating_sub(*scale) as usize;
          let (integer, fraction) = text.split_once('.').unwrap_or((&text, ""));
          if integer.len() > integer_digits {
            let start = integer.len() - integer_digits;
            format!("{}.{}", &integer[start..], fraction)
          } else {
            text
          }
        } else {
          text
        };
        SeedValue::Decimal(normalize_decimal(&text)?)
      },
      Self::Bytes { length } => {
        let bytes = (0..*length).map(|_| rng.range_usize(0, 255) as u8).collect();
        SeedValue::Bytes(bytes)
      },
      Self::Json => {
        let id = rng.range_i64(1, 1_000_000);
        let name = pick(rng, data::WORDS).to_string();
        let active = rng.chance_bp(5_000);
        SeedValue::Json(serde_json::json!({
          "id": id,
          "name": name,
          "active": active,
        }))
      },
      Self::Bit { length } => SeedValue::Text(
        (0..*length)
          .map(|_| if rng.chance_bp(5_000) { '1' } else { '0' })
          .collect(),
      ),
      Self::OneOf(values) => pick_one(rng, values).clone(),
      Self::Constant(value) => value.clone(),
      Self::Null => SeedValue::Null,
      Self::Skip => SeedValue::Null,
      Self::Reference { .. } => {
        return Err(Error::seed(
          "references providers are resolved by the planner, not generated directly",
        ));
      },
      Self::Array { element, min, max } => {
        let SeedType::Array(element_ty) = ty else {
          return Err(Error::seed("array provider used on a non-array column"));
        };
        let count = rng.range_usize(*min, *max);
        let mut values = Vec::with_capacity(count);
        for _ in 0..count {
          values.push(element.generate(rng, reference, element_ty)?);
        }
        SeedValue::Array(values)
      },
    };
    Ok(truncate_text(value, ty))
  }
}

fn truncate_text(value: SeedValue, ty: &SeedType) -> SeedValue {
  let SeedType::Text {
    max_len: Some(max_len),
  } = ty
  else {
    return value;
  };
  match value {
    SeedValue::Text(mut text) => {
      if text.chars().count() > *max_len as usize {
        text = text.chars().take(*max_len as usize).collect();
      }
      SeedValue::Text(text)
    },
    other => other,
  }
}

fn pick<'a>(rng: &mut Rng, values: &'a [&'a str]) -> &'a str {
  values[rng.range_usize(0, values.len() - 1)]
}

fn pick_one<'a, T>(rng: &mut Rng, values: &'a [T]) -> &'a T {
  &values[rng.range_usize(0, values.len() - 1)]
}

fn capitalize(word: &str) -> String {
  let mut chars = word.chars();
  match chars.next() {
    Some(first) => first.to_uppercase().chain(chars).collect(),
    None => String::new(),
  }
}

fn round6(value: f64) -> f64 {
  (value * 1_000_000.0).round() / 1_000_000.0
}

fn uuid_v4(rng: &mut Rng) -> String {
  let mut bytes = [0u8; 16];
  for chunk in bytes.chunks_mut(8) {
    let value = rng.next_u64().to_be_bytes();
    chunk.copy_from_slice(&value[..chunk.len()]);
  }
  bytes[6] = (bytes[6] & 0x0f) | 0x40;
  bytes[8] = (bytes[8] & 0x3f) | 0x80;
  format_uuid(&bytes)
}

fn uuid_v7(rng: &mut Rng, reference: CivilTime) -> String {
  let millis = reference.epoch_seconds().saturating_mul(1_000) + rng.range_i64(0, 365 * 86_400_000);
  let millis = millis.max(0) as u64;
  let mut bytes = [0u8; 16];
  let timestamp = millis.to_be_bytes();
  bytes[..6].copy_from_slice(&timestamp[2..]);
  let rand_a = rng.next_u64() as u16;
  bytes[6] = 0x70 | ((rand_a >> 8) as u8 & 0x0f);
  bytes[7] = rand_a as u8;
  let rand_b = rng.next_u64();
  bytes[8] = 0x80 | ((rand_b >> 56) as u8 & 0x3f);
  bytes[9..16].copy_from_slice(&rand_b.to_be_bytes()[1..8]);
  format_uuid(&bytes)
}

fn format_uuid(bytes: &[u8; 16]) -> String {
  format!(
    "{:02x}{:02x}{:02x}{:02x}-{:02x}{:02x}-{:02x}{:02x}-{:02x}{:02x}-{:02x}{:02x}{:02x}{:02x}{:02x}{:02x}",
    bytes[0],
    bytes[1],
    bytes[2],
    bytes[3],
    bytes[4],
    bytes[5],
    bytes[6],
    bytes[7],
    bytes[8],
    bytes[9],
    bytes[10],
    bytes[11],
    bytes[12],
    bytes[13],
    bytes[14],
    bytes[15]
  )
}
