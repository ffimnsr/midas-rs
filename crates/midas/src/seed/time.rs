//! Minimal deterministic RFC 3339 timestamp support.
//!
//! The seed engine never reads the wall clock. Reference times and generated
//! timestamps are represented as UTC civil values with second or microsecond
//! precision. No `chrono` or `time` dependency is used.

use crate::{
  Error,
  Result,
};

/// A UTC civil timestamp with microsecond precision.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct CivilTime {
  /// Year.
  pub year: i32,
  /// Month, 1-12.
  pub month: u8,
  /// Day, 1-31.
  pub day: u8,
  /// Hour, 0-23.
  pub hour: u8,
  /// Minute, 0-59.
  pub minute: u8,
  /// Second, 0-59.
  pub second: u8,
  /// Nanosecond fraction.
  pub nanos: u32,
}

impl CivilTime {
  /// Render canonical RFC 3339 with a `Z` suffix and no trailing zero
  /// fractions.
  pub fn to_rfc3339(self) -> String {
    let mut text = format!(
      "{:04}-{:02}-{:02}T{:02}:{:02}:{:02}",
      self.year, self.month, self.day, self.hour, self.minute, self.second
    );
    if self.nanos > 0 {
      let fraction = format!("{:09}", self.nanos);
      text.push('.');
      text.push_str(fraction.trim_end_matches('0'));
    }
    text.push('Z');
    text
  }

  /// Render a canonical date.
  pub fn to_date(self) -> String {
    format!("{:04}-{:02}-{:02}", self.year, self.month, self.day)
  }

  /// Render a canonical time.
  pub fn to_time(self) -> String {
    let mut text = format!("{:02}:{:02}:{:02}", self.hour, self.minute, self.second);
    if self.nanos > 0 {
      let fraction = format!("{:09}", self.nanos);
      text.push('.');
      text.push_str(fraction.trim_end_matches('0'));
    }
    text
  }

  /// Convert to seconds since the Unix epoch.
  pub fn epoch_seconds(self) -> i64 {
    let days = days_from_civil(self.year, self.month, self.day);
    days * 86_400 + i64::from(self.hour) * 3_600 + i64::from(self.minute) * 60 + i64::from(self.second)
  }

  /// Build from seconds since the Unix epoch and a nanosecond fraction.
  pub fn from_epoch(seconds: i64, nanos: u32) -> Result<Self> {
    let days = seconds.div_euclid(86_400);
    let rem = seconds.rem_euclid(86_400);
    let (year, month, day) = civil_from_days(days);
    let mut value = Self {
      year,
      month,
      day,
      hour: (rem / 3_600) as u8,
      minute: ((rem % 3_600) / 60) as u8,
      second: (rem % 60) as u8,
      nanos: nanos.min(999_999_999),
    };
    value.normalize_nanos();
    Ok(value)
  }

  /// Add seconds while staying canonical.
  pub fn add_seconds(self, amount: i64) -> Result<Self> {
    Self::from_epoch(self.epoch_seconds() + amount, self.nanos)
  }

  /// Add whole days.
  pub fn add_days(self, amount: i64) -> Result<Self> {
    self.add_seconds(amount * 86_400)
  }

  /// Midnight at the start of the same day.
  pub fn midnight(self) -> Self {
    Self {
      hour: 0,
      minute: 0,
      second: 0,
      nanos: 0,
      ..self
    }
  }

  fn normalize_nanos(&mut self) {
    if self.nanos >= 1_000_000_000 {
      let extra = self.nanos / 1_000_000_000;
      self.nanos %= 1_000_000_000;
      if let Ok(adjusted) = Self::from_epoch(self.epoch_seconds() + i64::from(extra), self.nanos) {
        *self = adjusted;
      }
    }
  }
}

/// Parse a canonical or offset RFC 3339 timestamp into UTC.
///
/// The accepted subset is `YYYY-MM-DD[T ]HH:MM:SS[.fraction](Z|+HH:MM|-HH:MM)`.
/// A timestamp without an offset is treated as UTC so database text renderings
/// compare deterministically.
pub fn parse_rfc3339(raw: &str) -> Result<CivilTime> {
  let trimmed = raw.trim();
  let (date, rest) = split_date(trimmed)?;
  let rest = rest
    .strip_prefix('T')
    .or_else(|| rest.strip_prefix(' '))
    .ok_or_else(|| invalid(trimmed))?;
  let (clock, offset_minutes) = split_offset(rest)?;
  let (hour, minute, second, nanos) = parse_clock(clock)?;
  let (year, month, day) = parse_date(date)?;

  let mut value = CivilTime {
    year,
    month,
    day,
    hour,
    minute,
    second,
    nanos,
  };
  value = value.add_seconds(-i64::from(offset_minutes) * 60)?;
  Ok(value)
}

/// Parse a `YYYY-MM-DD` date.
pub fn parse_date(raw: &str) -> Result<(i32, u8, u8)> {
  let mut parts = raw.split('-');
  let year = parts
    .next()
    .and_then(|part| part.parse::<i32>().ok())
    .ok_or_else(|| invalid(raw))?;
  let month = parts
    .next()
    .and_then(|part| part.parse::<u8>().ok())
    .ok_or_else(|| invalid(raw))?;
  let day = parts
    .next()
    .and_then(|part| part.parse::<u8>().ok())
    .ok_or_else(|| invalid(raw))?;
  if parts.next().is_some() || !(1..=12).contains(&month) || day == 0 || day > days_in_month(year, month) {
    return Err(invalid(raw));
  }
  Ok((year, month, day))
}

/// Parse a `HH:MM:SS[.fraction]` time.
pub fn parse_time(raw: &str) -> Result<(u8, u8, u8, u32)> {
  let (clock, offset_minutes) = split_offset(raw)?;
  if offset_minutes != 0 {
    return Err(invalid(raw));
  }
  parse_clock(clock)
}

/// Canonicalize a timestamp rendered by a database into RFC 3339 UTC.
pub fn canonicalize_timestamp(raw: &str) -> Result<String> {
  Ok(parse_rfc3339(raw)?.to_rfc3339())
}

/// Canonicalize a database date rendering.
pub fn canonicalize_date(raw: &str) -> Result<String> {
  let (year, month, day) = parse_date(raw.trim())?;
  Ok(format!("{year:04}-{month:02}-{day:02}"))
}

/// Canonicalize a database time rendering.
pub fn canonicalize_time(raw: &str) -> Result<String> {
  let (hour, minute, second, nanos) = parse_time(raw.trim())?;
  let mut text = format!("{hour:02}:{minute:02}:{second:02}");
  if nanos > 0 {
    let fraction = format!("{nanos:09}");
    text.push('.');
    text.push_str(fraction.trim_end_matches('0'));
  }
  Ok(text)
}

fn split_date(raw: &str) -> Result<(&str, &str)> {
  if raw.len() < 10 {
    return Err(invalid(raw));
  }
  let (date, rest) = raw.split_at(10);
  if !date.as_bytes().get(4).is_some_and(|byte| *byte == b'-')
    || !date.as_bytes().get(7).is_some_and(|byte| *byte == b'-')
  {
    return Err(invalid(raw));
  }
  Ok((date, rest))
}

fn split_offset(raw: &str) -> Result<(&str, i32)> {
  let trimmed = raw.trim_end();
  if let Some(clock) = trimmed.strip_suffix('Z').or_else(|| trimmed.strip_suffix('z')) {
    return Ok((clock, 0));
  }
  if let Some((clock, offset)) = trimmed.rsplit_once('+') {
    return Ok((clock, parse_offset(offset)?));
  }
  // A minus sign can only start an offset after the clock, never inside it,
  // because the clock has no minus signs.
  if let Some(index) = trimmed.rfind('-') {
    let (clock, offset) = trimmed.split_at(index);
    return Ok((clock, -parse_offset(&offset[1..])?));
  }
  Ok((trimmed, 0))
}

fn parse_offset(raw: &str) -> Result<i32> {
  let (hour, minute) = match raw.len() {
    2 => (raw, "0"),
    4 => raw.split_at(2),
    5 if raw.as_bytes().get(2) == Some(&b':') => (raw.split_at(2).0, &raw[3..]),
    _ => return Err(invalid(raw)),
  };
  let hour = hour.parse::<i32>().map_err(|_| invalid(raw))?;
  let minute = minute.parse::<i32>().map_err(|_| invalid(raw))?;
  if hour > 23 || minute > 59 {
    return Err(invalid(raw));
  }
  Ok(hour * 60 + minute)
}

fn parse_clock(raw: &str) -> Result<(u8, u8, u8, u32)> {
  let (clock, fraction) = match raw.split_once('.') {
    Some((clock, fraction)) => (clock, Some(fraction)),
    None => (raw, None),
  };
  let mut parts = clock.split(':');
  let hour = parts
    .next()
    .and_then(|part| part.parse::<u8>().ok())
    .ok_or_else(|| invalid(raw))?;
  let minute = parts
    .next()
    .and_then(|part| part.parse::<u8>().ok())
    .ok_or_else(|| invalid(raw))?;
  let second = parts
    .next()
    .and_then(|part| part.parse::<u8>().ok())
    .ok_or_else(|| invalid(raw))?;
  if parts.next().is_some() || hour > 23 || minute > 59 || second > 59 {
    return Err(invalid(raw));
  }
  let nanos = match fraction {
    None => 0,
    Some(fraction) => {
      if fraction.is_empty() || fraction.len() > 9 || !fraction.bytes().all(|byte| byte.is_ascii_digit()) {
        return Err(invalid(raw));
      }
      let padded = format!("{fraction:0<9}");
      padded.parse::<u32>().map_err(|_| invalid(raw))?
    },
  };
  Ok((hour, minute, second, nanos))
}

fn days_in_month(year: i32, month: u8) -> u8 {
  match month {
    1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
    4 | 6 | 9 | 11 => 30,
    2 if is_leap_year(year) => 29,
    2 => 28,
    _ => 0,
  }
}

fn is_leap_year(year: i32) -> bool {
  (year % 4 == 0 && year % 100 != 0) || year % 400 == 0
}

fn days_from_civil(year: i32, month: u8, day: u8) -> i64 {
  let year = i64::from(year) - i64::from(month <= 2);
  let era = if year >= 0 { year } else { year - 399 } / 400;
  let year_of_era = year - era * 400;
  let month = i64::from(month);
  let day = i64::from(day);
  let day_of_year = (153 * (month + if month > 2 { -3 } else { 9 }) + 2) / 5 + day - 1;
  let day_of_era = year_of_era * 365 + year_of_era / 4 - year_of_era / 100 + day_of_year;
  era * 146_097 + day_of_era - 719_468
}

fn civil_from_days(days: i64) -> (i32, u8, u8) {
  let z = days + 719_468;
  let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
  let doe = z - era * 146_097;
  let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
  let year = yoe + era * 400;
  let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
  let mp = (5 * doy + 2) / 153;
  let day = doy - (153 * mp + 2) / 5 + 1;
  let month = mp + if mp < 10 { 3 } else { -9 };
  let year = year + i64::from(month <= 2);
  (year as i32, month as u8, day as u8)
}

fn invalid(raw: &str) -> Error {
  Error::seed(format!("invalid RFC 3339 timestamp or date `{raw}`"))
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn default_reference_time_round_trips() {
    let value = parse_rfc3339("2025-01-01T00:00:00Z").expect("parse");
    assert_eq!(value.to_rfc3339(), "2025-01-01T00:00:00Z");
    assert_eq!(value.epoch_seconds(), 1_735_689_600);
  }

  #[test]
  fn fractions_are_trimmed_but_preserved() {
    let value = parse_rfc3339("2025-01-01T00:00:00.123456789Z").expect("parse");
    assert_eq!(value.nanos, 123_456_789);
    assert_eq!(value.to_rfc3339(), "2025-01-01T00:00:00.123456789Z");
    let value = parse_rfc3339("2025-01-01T00:00:00.500Z").expect("parse");
    assert_eq!(value.to_rfc3339(), "2025-01-01T00:00:00.5Z");
  }

  #[test]
  fn offsets_are_converted_to_utc() {
    let value = parse_rfc3339("2024-12-31T19:00:00-05:00").expect("parse");
    assert_eq!(value.to_rfc3339(), "2025-01-01T00:00:00Z");
    let value = parse_rfc3339("2025-01-01T02:30:00+02:30").expect("parse");
    assert_eq!(value.to_rfc3339(), "2025-01-01T00:00:00Z");
  }

  #[test]
  fn dates_handle_leap_years() {
    let value = parse_rfc3339("2024-02-29T12:00:00Z").expect("leap day");
    assert_eq!(value.to_date(), "2024-02-29");
    let value = value.add_days(1).expect("add");
    assert_eq!(value.to_date(), "2024-03-01");
    let value = value.add_seconds(-86_400 * 365).expect("add");
    assert_eq!(value.to_date(), "2023-03-02");
    assert!(parse_date("2023-02-29").is_err());
    assert!(parse_date("2024-13-01").is_err());
  }

  #[test]
  fn malformed_timestamps_are_rejected() {
    for raw in [
      "",
      "2025-01-01",
      "2025-01-01T00:00",
      "2025-01-01T25:00:00Z",
      "2025-01-01T00:00:60Z",
      "2025-01-01T00:00:00.Z",
      "2025-01-01T00:00:00+24:00",
      "not a date",
    ] {
      assert!(parse_rfc3339(raw).is_err(), "`{raw}` must be rejected");
    }
  }

  #[test]
  fn database_renderings_canonicalize() {
    assert_eq!(
      canonicalize_timestamp("2025-01-01 00:00:00+00").expect("pg"),
      "2025-01-01T00:00:00Z"
    );
    assert_eq!(
      canonicalize_timestamp("2025-01-01 12:00:00.500000").expect("naive"),
      "2025-01-01T12:00:00.5Z"
    );
    assert_eq!(canonicalize_date("2025-01-02").expect("date"), "2025-01-02");
    assert_eq!(canonicalize_time("12:00:00.100").expect("time"), "12:00:00.1");
  }

  #[test]
  fn midnight_clears_the_clock() {
    let value = parse_rfc3339("2025-01-01T12:34:56.7Z").expect("parse");
    assert_eq!(value.midnight().to_rfc3339(), "2025-01-01T00:00:00Z");
  }
}
