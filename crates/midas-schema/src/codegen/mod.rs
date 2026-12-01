//! Rust and SQLx code generation from the resolved schema IR.
//!
//! Generation never reads a live database. Every emitted model is derived from
//! [`crate::schema::ir::Schema`] so `midas generate` is deterministic.

pub mod naming;
pub mod rust;
pub mod types;

pub use rust::{
  generate,
  Generated,
  GeneratedWarning,
};
pub use types::{
  map_type,
  MappedType,
};
