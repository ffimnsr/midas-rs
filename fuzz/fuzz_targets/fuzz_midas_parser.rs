#![no_main]

use std::path::Path;

use libfuzzer_sys::fuzz_target;
use midas_schema::schema::midas;

fuzz_target!(|data: &[u8]| {
  if let Ok(text) = std::str::from_utf8(data) {
    let _ = midas::parse_str(text, Path::new("schema.midas"));
  }
});
