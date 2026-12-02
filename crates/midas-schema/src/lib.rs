//! Schema DSL, code generation, and offline SQLx metadata.
//!
//! This crate owns everything that compiles a TOML schema into SQL, Rust models,
//! or `.sqlx` metadata. It depends on the [`midas`] core crate for shared
//! configuration, errors, and database access, but the core migration engine
//! does not depend on this crate. That keeps schema/codegen churn out of the
//! migration engine's rebuild path and lets their dependency graphs compile in
//! parallel with the core.
#![forbid(unsafe_code)]

pub use midas::{
  commander,
  config,
  error,
  migration,
  sequel,
  Error,
  Result,
};

pub mod codegen;
pub mod offline;
pub mod schema;
pub mod seed;
