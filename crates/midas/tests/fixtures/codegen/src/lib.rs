//! Compile fixture for Midas-generated SQLx models.
//!
//! `models.rs` is produced by `midas generate --sqlx --out src` from
//! `schema.toml`. The integration test asserts the checked-in file matches the
//! generator output byte for byte.

include!("models.rs");

#[allow(dead_code)]
pub fn assert_models_are_public() {
  let _ = std::any::type_name::<Accounts>();
}
