//! Lossless concrete syntax records for `schema.midas`.
//!
//! The lexer produces tokens with spans and comment trivia; the parser records
//! comments on canonical paths. Together they form the lossless representation
//! the formatter re-emits. Lowering never reads the CST; it reads the AST.

use super::diag::Span;

/// A preserved comment.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Comment {
  /// Raw comment text including `//` or `/* ... */`.
  pub text: String,
  /// Source position.
  pub span: Span,
}

/// Token kinds produced by the lexer.
#[derive(Debug, Clone, PartialEq)]
pub enum TokenKind {
  /// Bare identifier.
  Ident(String),
  /// Double-quoted string with escapes decoded.
  Str(String),
  /// Triple-quoted raw string.
  RawStr(String),
  /// Raw `sql` heredoc content.
  SqlFence(String),
  /// Integer literal.
  Int(i64),
  /// Floating-point literal.
  Float(f64),
  /// `{`
  LBrace,
  /// `}`
  RBrace,
  /// `[`
  LBracket,
  /// `]`
  RBracket,
  /// `(`
  LParen,
  /// `)`
  RParen,
  /// `=`
  Equals,
  /// `:`
  Colon,
  /// `,`
  Comma,
  /// `@`
  At,
  /// `.`
  Dot,
  /// `?`
  Question,
  /// End of input.
  Eof,
}

/// One token with its source text and attached comments.
#[derive(Debug, Clone, PartialEq)]
pub struct Token {
  /// Token kind.
  pub kind: TokenKind,
  /// Raw token text, empty for EOF.
  pub text: String,
  /// Source position.
  pub span: Span,
  /// Comments that precede this token.
  pub leading: Vec<Comment>,
  /// Comments that trail the previous token on the same line.
  pub trailing: Vec<Comment>,
}

impl Token {
  /// Human-readable description used in diagnostics.
  pub fn describe(&self) -> String {
    match &self.kind {
      TokenKind::Eof => "end of file".to_string(),
      TokenKind::Str(_) => "string".to_string(),
      TokenKind::RawStr(_) => "multi-line string".to_string(),
      TokenKind::SqlFence(_) => "sql heredoc".to_string(),
      _ => self.text.clone(),
    }
  }
}

/// A comment entry keyed by its canonical formatter path.
#[derive(Debug, Clone)]
struct CommentEntry {
  /// Canonical path, for example `top/model/0/field/id`.
  path: String,
  /// Raw comment text.
  text: String,
  /// `true` when the comment trailed an item on the same line.
  trailing: bool,
}

/// Comments collected while parsing, keyed by formatter path.
#[derive(Debug, Clone, Default)]
pub struct Comments {
  entries: Vec<CommentEntry>,
  /// Whether the source contained an explicit `project` block.
  pub project_present: bool,
}

impl Comments {
  pub(super) fn push(&mut self, path: &str, text: String, trailing: bool) {
    self.entries.push(CommentEntry {
      path: path.to_string(),
      text,
      trailing,
    });
  }

  /// Drain the comments that precede `path`, preserving order.
  pub fn take_before(&mut self, path: &str) -> Vec<String> {
    self.take(path, false)
  }

  /// Drain the comments that trailed `path`, preserving order.
  pub fn take_trailing(&mut self, path: &str) -> Vec<String> {
    self.take(path, true)
  }

  fn take(&mut self, path: &str, trailing: bool) -> Vec<String> {
    let mut taken = Vec::new();
    self.entries.retain(|entry| {
      if entry.path == path && entry.trailing == trailing {
        taken.push(entry.text.clone());
        false
      } else {
        true
      }
    });
    taken
  }

  /// Check whether any comment is registered for `path`.
  pub fn has(&self, path: &str) -> bool {
    self.entries.iter().any(|entry| entry.path == path)
  }

  /// Emit any comments not consumed by the writer, preserving order.
  pub fn drain_leftover(&mut self) -> Vec<String> {
    self.entries.drain(..).map(|entry| entry.text).collect()
  }
}
