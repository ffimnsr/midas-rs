//! Lexer for the `schema.midas` front-end.
//!
//! The lexer keeps comments in token trivia so the formatter can preserve them.
//! Whitespace is discarded; layout is reconstructed from the token structure.

use std::path::Path;

use super::diag::{
  error,
  Span,
  MAX_TOKENS,
};
use crate::Result;

pub use super::cst::{
  Comment,
  Token,
  TokenKind,
};

struct Scanner<'a> {
  raw: &'a str,
  bytes: &'a [u8],
  index: usize,
  line: usize,
  column: usize,
  path: &'a Path,
}

impl<'a> Scanner<'a> {
  fn new(raw: &'a str, path: &'a Path) -> Self {
    Self {
      raw,
      bytes: raw.as_bytes(),
      index: 0,
      line: 1,
      column: 1,
      path,
    }
  }

  fn peek(&self) -> Option<u8> {
    self.bytes.get(self.index).copied()
  }

  fn peek_at(&self, offset: usize) -> Option<u8> {
    self.bytes.get(self.index + offset).copied()
  }

  fn span_here(&self) -> Span {
    Span::new(self.index, self.index, self.line, self.column)
  }

  fn bump(&mut self) -> Option<char> {
    let ch = self.raw[self.index..].chars().next()?;
    self.index += ch.len_utf8();
    if ch == '\n' {
      self.line += 1;
      self.column = 1;
    } else {
      self.column += 1;
    }
    Some(ch)
  }

  fn skip_whitespace(&mut self) {
    while let Some(byte) = self.peek() {
      if byte == b' ' || byte == b'\t' || byte == b'\r' || byte == b'\n' {
        self.bump();
      } else {
        break;
      }
    }
  }

  fn scan_line_comment(&mut self) -> Comment {
    let span = self.span_here();
    let start = self.index;
    while let Some(byte) = self.peek() {
      if byte == b'\n' {
        break;
      }
      self.bump();
    }
    Comment {
      text: self.raw[start..self.index].trim_end().to_string(),
      span,
    }
  }

  fn scan_block_comment(&mut self) -> Result<Comment> {
    let span = self.span_here();
    let start = self.index;
    self.bump();
    self.bump();
    loop {
      match self.peek() {
        None => {
          return Err(error(self.path, span, "/*", "unterminated block comment"));
        },
        Some(b'*') if self.peek_at(1) == Some(b'/') => {
          self.bump();
          self.bump();
          return Ok(Comment {
            text: self.raw[start..self.index].to_string(),
            span,
          });
        },
        _ => {
          self.bump();
        },
      }
    }
  }

  fn scan_string(&mut self) -> Result<(String, Span)> {
    let span = self.span_here();
    self.bump();
    let mut value = String::new();
    loop {
      match self.peek() {
        None => {
          return Err(error(self.path, span, "\"", "unterminated string"));
        },
        Some(b'"') => {
          self.bump();
          let end = self.span_here();
          let span = Span::new(span.start, end.start, span.line, span.column);
          return Ok((value, span));
        },
        Some(b'\n') => {
          return Err(error(self.path, span, "\n", "unterminated string"));
        },
        Some(b'\\') => {
          let escape_span = self.span_here();
          self.bump();
          match self.bump() {
            Some('\\') => value.push('\\'),
            Some('"') => value.push('"'),
            Some('n') => value.push('\n'),
            Some('r') => value.push('\r'),
            Some('t') => value.push('\t'),
            Some('0') => value.push('\0'),
            Some(other) => {
              return Err(error(
                self.path,
                escape_span,
                &format!("\\{other}"),
                "invalid escape sequence",
              ));
            },
            None => {
              return Err(error(
                self.path,
                escape_span,
                "\\",
                "unterminated escape sequence",
              ));
            },
          }
        },
        Some(_) => {
          if let Some(ch) = self.bump() {
            value.push(ch);
          }
        },
      }
    }
  }

  fn scan_raw_string(&mut self) -> Result<(String, Span)> {
    let span = self.span_here();
    self.bump();
    self.bump();
    self.bump();
    let start = self.index;
    loop {
      match self.peek() {
        None => {
          return Err(error(self.path, span, "\"\"\"", "unterminated multi-line string"));
        },
        Some(b'"') if self.peek_at(1) == Some(b'"') && self.peek_at(2) == Some(b'"') => {
          let value = self.raw[start..self.index].to_string();
          self.bump();
          self.bump();
          self.bump();
          let end = self.span_here();
          let span = Span::new(span.start, end.start, span.line, span.column);
          return Ok((value, span));
        },
        _ => {
          self.bump();
        },
      }
    }
  }

  fn scan_sql_fence(&mut self) -> Result<(String, Span)> {
    let open_span = self.span_here();
    self.bump();
    let content_start = self.index;
    let mut line_start = self.index;
    loop {
      let mut end = line_start;
      while end < self.bytes.len() && self.bytes[end] != b'\n' {
        end += 1;
      }
      let line = &self.raw[line_start..end];
      if line.trim_start().starts_with('`') {
        let closing_indent = line.chars().take_while(|ch| *ch == ' ' || *ch == '\t').count();
        let content = &self.raw[content_start..line_start];
        let normalized = normalize_fence(content, closing_indent);
        let Some(offset) = line.find('`') else {
          return Err(error(self.path, open_span, "`", "unterminated sql heredoc"));
        };
        let target = line_start + offset + 1;
        while self.index < target {
          self.bump();
        }
        let end_span = self.span_here();
        let span = Span::new(open_span.start, end_span.start, open_span.line, open_span.column);
        return Ok((normalized, span));
      }
      if end >= self.bytes.len() {
        return Err(error(self.path, open_span, "`", "unterminated sql heredoc"));
      }
      line_start = end + 1;
    }
  }

  fn scan_number(&mut self) -> Result<(TokenKind, Span)> {
    let span = self.span_here();
    let start = self.index;
    if self.peek() == Some(b'-') {
      self.bump();
    }
    while self.peek().is_some_and(|byte| byte.is_ascii_digit()) {
      self.bump();
    }
    let mut float = false;
    if self.peek() == Some(b'.') && self.peek_at(1).is_some_and(|byte| byte.is_ascii_digit()) {
      float = true;
      self.bump();
      while self.peek().is_some_and(|byte| byte.is_ascii_digit()) {
        self.bump();
      }
    }
    if matches!(self.peek(), Some(b'e') | Some(b'E')) {
      float = true;
      self.bump();
      if matches!(self.peek(), Some(b'+') | Some(b'-')) {
        self.bump();
      }
      while self.peek().is_some_and(|byte| byte.is_ascii_digit()) {
        self.bump();
      }
    }
    let text = &self.raw[start..self.index];
    let end = self.span_here();
    let span = Span::new(span.start, end.start, span.line, span.column);
    if float {
      let value = text
        .parse::<f64>()
        .map_err(|_| error(self.path, span, text, "invalid floating-point literal"))?;
      Ok((TokenKind::Float(value), span))
    } else {
      let value = text
        .parse::<i64>()
        .map_err(|_| error(self.path, span, text, "integer literal out of range"))?;
      Ok((TokenKind::Int(value), span))
    }
  }

  fn scan_ident(&mut self) -> (TokenKind, Span) {
    let span = self.span_here();
    let start = self.index;
    while self
      .peek()
      .is_some_and(|byte| byte.is_ascii_alphanumeric() || byte == b'_')
    {
      self.bump();
    }
    let text = self.raw[start..self.index].to_string();
    let end = self.span_here();
    let span = Span::new(span.start, end.start, span.line, span.column);
    (TokenKind::Ident(text), span)
  }
}

/// Lex a `schema.midas` source string.
pub fn lex(raw: &str, path: &Path) -> Result<Vec<Token>> {
  let mut scanner = Scanner::new(raw, path);
  let mut tokens: Vec<Token> = Vec::new();
  let mut pending: Vec<Comment> = Vec::new();

  loop {
    scanner.skip_whitespace();
    match scanner.peek() {
      None => {
        tokens.push(Token {
          kind: TokenKind::Eof,
          text: String::new(),
          span: scanner.span_here(),
          leading: std::mem::take(&mut pending),
          trailing: Vec::new(),
        });
        return Ok(tokens);
      },
      Some(b'/') if scanner.peek_at(1) == Some(b'/') => {
        let comment = scanner.scan_line_comment();
        attach_comment(&mut tokens, &mut pending, comment);
      },
      Some(b'/') if scanner.peek_at(1) == Some(b'*') => {
        let comment = scanner.scan_block_comment()?;
        attach_comment(&mut tokens, &mut pending, comment);
      },
      _ => {
        let token = match scanner.peek() {
          Some(b'"') => {
            if scanner.peek_at(1) == Some(b'"') && scanner.peek_at(2) == Some(b'"') {
              let (value, span) = scanner.scan_raw_string()?;
              Token {
                kind: TokenKind::RawStr(value),
                text: "\"\"\"".to_string(),
                span,
                leading: Vec::new(),
                trailing: Vec::new(),
              }
            } else {
              let (value, span) = scanner.scan_string()?;
              Token {
                kind: TokenKind::Str(value),
                text: scanner.raw[span.start..span.end].to_string(),
                span,
                leading: Vec::new(),
                trailing: Vec::new(),
              }
            }
          },
          Some(byte) if byte.is_ascii_digit() || byte == b'-' => {
            let (kind, span) = scanner.scan_number()?;
            Token {
              kind,
              text: scanner.raw[span.start..span.end].to_string(),
              span,
              leading: Vec::new(),
              trailing: Vec::new(),
            }
          },
          Some(byte) if byte.is_ascii_alphabetic() || byte == b'_' => {
            let (kind, span) = scanner.scan_ident();
            let is_fence =
              matches!(&kind, TokenKind::Ident(name) if name == "sql") && scanner.peek() == Some(b'`');
            if is_fence {
              let (value, fence_span) = scanner.scan_sql_fence()?;
              Token {
                kind: TokenKind::SqlFence(value),
                text: scanner.raw[span.start..fence_span.end].to_string(),
                span: Span::new(span.start, fence_span.end, span.line, span.column),
                leading: Vec::new(),
                trailing: Vec::new(),
              }
            } else {
              Token {
                kind,
                text: scanner.raw[span.start..span.end].to_string(),
                span,
                leading: Vec::new(),
                trailing: Vec::new(),
              }
            }
          },
          Some(byte) => {
            let span = scanner.span_here();
            scanner.bump();
            let kind = match byte {
              b'{' => TokenKind::LBrace,
              b'}' => TokenKind::RBrace,
              b'[' => TokenKind::LBracket,
              b']' => TokenKind::RBracket,
              b'(' => TokenKind::LParen,
              b')' => TokenKind::RParen,
              b'=' => TokenKind::Equals,
              b':' => TokenKind::Colon,
              b',' => TokenKind::Comma,
              b'@' => TokenKind::At,
              b'.' => TokenKind::Dot,
              b'?' => TokenKind::Question,
              other => {
                return Err(error(
                  path,
                  span,
                  &(other as char).to_string(),
                  "unexpected character",
                ));
              },
            };
            Token {
              kind,
              text: (byte as char).to_string(),
              span,
              leading: Vec::new(),
              trailing: Vec::new(),
            }
          },
          None => {
            return Err(error(
              path,
              scanner.span_here(),
              "end of file",
              "unexpected end of input",
            ));
          },
        };
        if tokens.len() >= MAX_TOKENS {
          return Err(error(
            path,
            token.span,
            &token.describe(),
            format!("token limit of {MAX_TOKENS} exceeded"),
          ));
        }
        tokens.push(Token {
          leading: std::mem::take(&mut pending),
          ..token
        });
      },
    }
  }
}

/// Normalize heredoc content: fold CRLF, drop edge blank lines, dedent by the
/// closing fence column bounded by the minimum content indentation, keep
/// interior blank lines, and trim per-line trailing whitespace.
pub(super) fn normalize_fence(content: &str, closing_indent: usize) -> String {
  let folded = content.replace("\r\n", "\n").replace('\r', "\n");
  let mut lines: Vec<&str> = folded.split('\n').collect();
  while lines.first().is_some_and(|line| line.trim().is_empty()) {
    lines.remove(0);
  }
  while lines.last().is_some_and(|line| line.trim().is_empty()) {
    lines.pop();
  }
  let min_indent = lines
    .iter()
    .filter(|line| !line.trim().is_empty())
    .map(|line| leading_whitespace(line))
    .min()
    .unwrap_or(0);
  let dedent = closing_indent.min(min_indent);
  lines
    .iter()
    .map(|line| {
      if line.trim().is_empty() {
        String::new()
      } else {
        strip_leading(line, dedent)
          .trim_end_matches([' ', '\t'])
          .to_string()
      }
    })
    .collect::<Vec<_>>()
    .join("\n")
}

fn leading_whitespace(line: &str) -> usize {
  line.chars().take_while(|ch| *ch == ' ' || *ch == '\t').count()
}

fn strip_leading(line: &str, count: usize) -> &str {
  let mut index = 0usize;
  for ch in line.chars().take(count) {
    if ch != ' ' && ch != '\t' {
      break;
    }
    index += ch.len_utf8();
  }
  &line[index..]
}

fn attach_comment(tokens: &mut [Token], pending: &mut Vec<Comment>, comment: Comment) {
  if let Some(last) = tokens.last_mut() {
    if last.span.line == comment.span.line && last.kind != TokenKind::Eof {
      last.trailing.push(comment);
      return;
    }
  }
  pending.push(comment);
}

#[cfg(test)]
mod tests {
  use std::path::Path;

  use super::*;

  fn lex_ok(raw: &str) -> Vec<Token> {
    lex(raw, Path::new("schema.midas")).expect("lex")
  }

  #[test]
  fn lexes_tokens_and_attaches_comments() {
    let tokens = lex_ok("version 1\n// lead\nmodel User { id BigInt @id } // tail\n");
    assert_eq!(tokens[0].kind, TokenKind::Ident("version".into()));
    assert_eq!(tokens[1].kind, TokenKind::Int(1));
    let model = tokens
      .iter()
      .find(|token| matches!(&token.kind, TokenKind::Ident(name) if name == "model"))
      .expect("model token");
    assert_eq!(model.leading.len(), 1);
    assert!(model.leading[0].text.contains("lead"));
  }

  #[test]
  fn decodes_string_escapes() {
    let tokens = lex_ok("x = \"a\\n\\\"b\\\"\"");
    match &tokens[2].kind {
      TokenKind::Str(value) => assert_eq!(value, "a\n\"b\""),
      other => panic!("unexpected token {other:?}"),
    }
  }

  #[test]
  fn raw_strings_keep_content_verbatim() {
    let tokens = lex_ok("x = \"\"\"select 1;\nselect 2;\"\"\"");
    match &tokens[2].kind {
      TokenKind::RawStr(value) => assert_eq!(value, "select 1;\nselect 2;"),
      other => panic!("unexpected token {other:?}"),
    }
  }

  #[test]
  fn sql_fences_normalize_content() {
    let tokens = lex_ok("body = sql`\n    select 1\n    select 2\n    `\n");
    match &tokens[2].kind {
      TokenKind::SqlFence(value) => assert_eq!(value, "select 1\nselect 2"),
      other => panic!("unexpected token {other:?}"),
    }

    let tokens = lex_ok("body = sql`\n\r\n    select 1  \r\n\r\n    `\n");
    match &tokens[2].kind {
      TokenKind::SqlFence(value) => assert_eq!(value, "select 1"),
      other => panic!("unexpected token {other:?}"),
    }
  }

  #[test]
  fn sql_fences_respect_the_closing_column() {
    let tokens = lex_ok("body = sql`\n      select 1\n    `\n");
    match &tokens[2].kind {
      TokenKind::SqlFence(value) => assert_eq!(value, "  select 1"),
      other => panic!("unexpected token {other:?}"),
    }
    let tokens = lex_ok("body = sql`\n    select 1\n      `\n");
    match &tokens[2].kind {
      TokenKind::SqlFence(value) => assert_eq!(value, "select 1"),
      other => panic!("unexpected token {other:?}"),
    }
  }

  #[test]
  fn sql_fences_allow_backticks_inside_content() {
    let tokens = lex_ok("body = sql`\n    select `x` from t\n    `\n");
    match &tokens[2].kind {
      TokenKind::SqlFence(value) => assert_eq!(value, "select `x` from t"),
      other => panic!("unexpected token {other:?}"),
    }
  }

  #[test]
  fn sql_fences_work_inside_inline_objects() {
    let tokens = lex_ok("with = { monthly = sql`\n      select 1\n      `\n}\n");
    assert!(tokens.iter().any(|token| matches!(
      &token.kind,
      TokenKind::SqlFence(value) if value == "select 1"
    )));
  }

  #[test]
  fn unterminated_sql_fence_is_rejected_with_position() {
    let error = lex("body = sql`\n  select 1\n", Path::new("schema.midas")).expect_err("fence");
    let message = error.to_string();
    assert!(message.contains("unterminated sql heredoc"), "{message}");
    assert!(message.contains(":1:"), "{message}");
  }

  #[test]
  fn fence_normalization_is_deterministic() {
    let raw = "body = sql`\n    select 1\n\n    select 2\n    `\n";
    let first = lex_ok(raw);
    let second = lex_ok(raw);
    assert_eq!(first, second);
  }

  #[test]
  fn unterminated_string_is_rejected() {
    let error = lex("x = \"oops", Path::new("schema.midas")).expect_err("unterminated");
    assert!(error.to_string().contains("unterminated string"), "{error}");
  }

  #[test]
  fn invalid_escape_is_rejected_with_position() {
    let error = lex("x = \"a\\q\"", Path::new("schema.midas")).expect_err("escape");
    let message = error.to_string();
    assert!(message.contains("invalid escape"), "{message}");
    assert!(message.contains(":1:"), "{message}");
  }

  #[test]
  fn unterminated_block_comment_is_rejected() {
    let error = lex("/* nope", Path::new("schema.midas")).expect_err("comment");
    assert!(
      error.to_string().contains("unterminated block comment"),
      "{error}"
    );
  }
}
