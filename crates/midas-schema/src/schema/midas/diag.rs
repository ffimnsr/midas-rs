//! Spans and diagnostics for the `schema.midas` front-end.

use std::path::Path;

use crate::{
  Error,
  Result,
};

/// Maximum accepted source size in bytes.
pub const MAX_FILE_BYTES: usize = 4 * 1024 * 1024;

/// Maximum number of lexical tokens.
pub const MAX_TOKENS: usize = 200_000;

/// Maximum nesting depth for blocks, arrays, objects, and attribute arguments.
pub const MAX_DEPTH: usize = 64;

/// A byte offset plus one-based line and column.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Span {
  /// Start byte offset.
  pub start: usize,
  /// End byte offset.
  pub end: usize,
  /// One-based line of the start offset.
  pub line: usize,
  /// One-based column of the start offset.
  pub column: usize,
}

impl Span {
  /// Build a span.
  pub fn new(start: usize, end: usize, line: usize, column: usize) -> Self {
    Self {
      start,
      end,
      line,
      column,
    }
  }
}

/// Build a schema error that names the file, position, and offending token.
pub fn error(path: &Path, span: Span, token: &str, message: impl Into<String>) -> Error {
  Error::Schema(format!(
    "{}:{}:{}: {}; found `{}`",
    path.to_string_lossy(),
    span.line,
    span.column,
    message.into(),
    token
  ))
}

/// Validate the source size before lexing.
pub fn check_size(raw: &str, path: &Path) -> Result<()> {
  if raw.len() > MAX_FILE_BYTES {
    return Err(Error::Schema(format!(
      "{}: schema.midas source is {} bytes; the limit is {MAX_FILE_BYTES}",
      path.to_string_lossy(),
      raw.len()
    )));
  }
  Ok(())
}
