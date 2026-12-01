#![no_main]

use std::path::Path;

use libfuzzer_sys::fuzz_target;
use midas::migration::Migration;

fuzz_target!(|data: &[u8]| {
  let _ = Migration::parse_bytes(Path::new("1_fuzz.sql"), data);
});
