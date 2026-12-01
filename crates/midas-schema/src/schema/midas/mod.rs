//! `schema.midas` front-end.
//!
//! Parses the Prisma-like authoring format into [`crate::schema::ast::File`].
//! TOML remains the canonical format; this module is an alternate parser and
//! formatter over the same AST and IR.

/// Diagnostics, spans, and resource bounds.
pub mod diag;

mod cst;
mod format;
mod lexer;
mod lower;
mod model;
mod parser;

pub use cst::Comments;
pub use diag::Span;
pub use format::{
  format_str,
  write_ast,
};
pub use parser::{
  parse_file,
  parse_str,
  Parsed,
};
