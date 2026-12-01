//! Value, body, and argument parsing for `schema.midas`.

use std::collections::BTreeSet;
use std::path::Path;

use super::{
  Arg,
  Field,
  Parser,
  Value,
};
use crate::schema::midas::diag::error;
use crate::schema::midas::lexer::{
  Token,
  TokenKind,
};
use crate::Result;

impl Parser<'_> {
  pub(super) fn parse_args(&mut self) -> Result<Vec<Arg>> {
    self.enter_inline();
    let open = self.advance();
    self.enter(open.span)?;
    let mut args = Vec::new();
    let mut named = BTreeSet::new();
    if matches!(self.current().kind, TokenKind::RParen) {
      reject_comments(
        self.path,
        self.current(),
        "comments are not supported inside attribute arguments",
      )?;
      self.advance();
      self.leave();
      self.leave_inline();
      return Ok(args);
    }
    loop {
      let token = self.current();
      reject_comments(
        self.path,
        token,
        "comments are not supported inside attribute arguments",
      )?;
      let (name, name_span) = if matches!(token.kind, TokenKind::Ident(_)) && self.peek_colon() {
        let name_token = self.advance();
        let name = match name_token.kind {
          TokenKind::Ident(value) => value,
          _ => {
            return Err(error(
              self.path,
              name_token.span,
              &name_token.describe(),
              "expected an argument name",
            ));
          },
        };
        self.advance();
        (Some(name), name_token.span)
      } else {
        (None, token.span)
      };
      let value = self.parse_value()?;
      if let Some(name) = &name {
        if !named.insert(name.clone()) {
          return Err(error(self.path, name_span, name, "duplicate named argument"));
        }
      }
      args.push(Arg {
        name,
        value,
        span: name_span,
      });
      let delimiter = self.current();
      reject_comments(
        self.path,
        delimiter,
        "comments are not supported inside attribute arguments",
      )?;
      match delimiter.kind.clone() {
        TokenKind::Comma => {
          self.advance();
        },
        TokenKind::RParen => {
          self.advance();
          break;
        },
        _ => {
          let current = self.current();
          return Err(error(
            self.path,
            current.span,
            &current.describe(),
            "expected `,` or `)` in attribute arguments",
          ));
        },
      }
    }
    self.leave();
    self.leave_inline();
    Ok(args)
  }

  pub(super) fn peek_colon(&self) -> bool {
    matches!(
      self.tokens.get(self.pos + 1).map(|token| &token.kind),
      Some(TokenKind::Colon)
    )
  }

  pub(super) fn parse_value(&mut self) -> Result<Value> {
    let token = self.current();
    reject_comments(
      self.path,
      token,
      "comments are not supported inside inline values",
    )?;
    match &token.kind {
      TokenKind::Str(value) | TokenKind::RawStr(value) => {
        let value = value.clone();
        self.advance();
        Ok(Value::Str(value))
      },
      TokenKind::Int(value) => {
        let value = *value;
        self.advance();
        Ok(Value::Int(value))
      },
      TokenKind::Float(value) => {
        let value = *value;
        self.advance();
        Ok(Value::Float(value))
      },
      TokenKind::Ident(name) if name == "true" || name == "false" => {
        let value = name == "true";
        self.advance();
        Ok(Value::Bool(value))
      },
      TokenKind::Ident(name) if name == "expr" && self.peek_lparen() => {
        let span = token.span;
        self.enter_inline();
        self.advance();
        let open = self.advance();
        reject_comments(
          self.path,
          &open,
          "comments are not supported inside inline values",
        )?;
        self.enter(span)?;
        let value_token = self.current();
        reject_comments(
          self.path,
          value_token,
          "comments are not supported inside inline values",
        )?;
        let value = match value_token.kind.clone() {
          TokenKind::Str(text) | TokenKind::RawStr(text) => {
            self.advance();
            text
          },
          _ => {
            let current = self.current();
            let message = format!("expected a string literal, found {}", current.describe());
            return Err(error(self.path, current.span, &current.describe(), message));
          },
        };
        let close = self.current();
        reject_comments(
          self.path,
          close,
          "comments are not supported inside inline values",
        )?;
        if !matches!(close.kind, TokenKind::RParen) {
          return Err(error(
            self.path,
            close.span,
            &close.describe(),
            "expected `)` to close `expr(...)`",
          ));
        }
        self.advance();
        self.leave();
        self.leave_inline();
        Ok(Value::Expr(value))
      },
      TokenKind::Ident(name) if self.peek_lparen() => {
        // Bare zero-argument calls such as `now()` are expression sugar. Calls
        // with arguments must use `expr("...")` so the SQL stays explicit.
        let name = name.clone();
        let span = token.span;
        self.enter_inline();
        self.advance();
        let open = self.advance();
        reject_comments(
          self.path,
          &open,
          "comments are not supported inside inline values",
        )?;
        self.enter(span)?;
        let close = self.current();
        reject_comments(
          self.path,
          close,
          "comments are not supported inside inline values",
        )?;
        if !matches!(close.kind, TokenKind::RParen) {
          return Err(error(
            self.path,
            close.span,
            &close.describe(),
            "function-call values must have no arguments; use `expr(\"...\")` for expressions with arguments",
          ));
        }
        self.advance();
        self.leave();
        self.leave_inline();
        Ok(Value::Expr(format!("{name}()")))
      },
      TokenKind::Ident(value) => {
        let value = value.clone();
        self.advance();
        Ok(Value::Str(value))
      },
      TokenKind::LBracket => self.parse_array(),
      TokenKind::LBrace => self.parse_object(),
      _ => Err(error(
        self.path,
        token.span,
        &token.describe(),
        "expected a value",
      )),
    }
  }

  pub(super) fn peek_lparen(&self) -> bool {
    matches!(
      self.tokens.get(self.pos + 1).map(|token| &token.kind),
      Some(TokenKind::LParen)
    )
  }

  pub(super) fn parse_array(&mut self) -> Result<Value> {
    self.enter_inline();
    let open = self.advance();
    self.enter(open.span)?;
    let mut values = Vec::new();
    if matches!(self.current().kind, TokenKind::RBracket) {
      reject_comments(
        self.path,
        self.current(),
        "comments are not supported inside inline values",
      )?;
      self.advance();
      self.leave();
      self.leave_inline();
      return Ok(Value::Array(values));
    }
    loop {
      values.push(self.parse_value()?);
      let delimiter = self.current();
      reject_comments(
        self.path,
        delimiter,
        "comments are not supported inside inline values",
      )?;
      match delimiter.kind.clone() {
        TokenKind::Comma => {
          self.advance();
          if matches!(self.current().kind, TokenKind::RBracket) {
            reject_comments(
              self.path,
              self.current(),
              "comments are not supported inside inline values",
            )?;
            self.advance();
            break;
          }
        },
        TokenKind::RBracket => {
          self.advance();
          break;
        },
        _ => {
          let current = self.current();
          return Err(error(
            self.path,
            current.span,
            &current.describe(),
            "expected `,` or `]` in array",
          ));
        },
      }
    }
    self.leave();
    self.leave_inline();
    Ok(Value::Array(values))
  }

  pub(super) fn parse_object(&mut self) -> Result<Value> {
    self.enter_inline();
    let open = self.advance();
    self.enter(open.span)?;
    let mut entries = Vec::new();
    let mut seen = BTreeSet::new();
    if matches!(self.current().kind, TokenKind::RBrace) {
      reject_comments(
        self.path,
        self.current(),
        "comments are not supported inside inline values",
      )?;
      self.advance();
      self.leave();
      self.leave_inline();
      return Ok(Value::Object(entries));
    }
    loop {
      reject_comments(
        self.path,
        self.current(),
        "comments are not supported inside inline values",
      )?;
      let key_token = self.advance();
      let key = match key_token.kind {
        TokenKind::Ident(value) | TokenKind::Str(value) => value,
        _ => {
          return Err(error(
            self.path,
            key_token.span,
            &key_token.describe(),
            "expected an object key",
          ));
        },
      };
      if !seen.insert(key.clone()) {
        return Err(error(self.path, key_token.span, &key, "duplicate object key"));
      }
      let equals = self.current();
      reject_comments(
        self.path,
        equals,
        "comments are not supported inside inline values",
      )?;
      if !matches!(equals.kind, TokenKind::Equals) {
        return Err(error(
          self.path,
          equals.span,
          &equals.describe(),
          "expected `=` after an object key",
        ));
      }
      self.advance();
      let value = self.parse_value()?;
      entries.push((key, key_token.span, value));
      let delimiter = self.current();
      reject_comments(
        self.path,
        delimiter,
        "comments are not supported inside inline values",
      )?;
      match delimiter.kind.clone() {
        TokenKind::Comma => {
          self.advance();
          if matches!(self.current().kind, TokenKind::RBrace) {
            reject_comments(
              self.path,
              self.current(),
              "comments are not supported inside inline values",
            )?;
            self.advance();
            break;
          }
        },
        TokenKind::RBrace => {
          self.advance();
          break;
        },
        _ => {
          let current = self.current();
          return Err(error(
            self.path,
            current.span,
            &current.describe(),
            "expected `,` or `}` in object",
          ));
        },
      }
    }
    self.leave();
    self.leave_inline();
    Ok(Value::Object(entries))
  }

  pub(super) fn parse_body(&mut self, path: &str) -> Result<Vec<Field>> {
    let open_span = self.current().span;
    if !matches!(self.current().kind, TokenKind::LBrace) {
      let open = self.current();
      return Err(error(
        self.path,
        open.span,
        &open.describe(),
        "expected `{` to open a block",
      ));
    }
    self.advance();
    self.enter(open_span)?;
    let mut fields = Vec::new();
    let mut seen = BTreeSet::new();
    loop {
      let token = self.current();
      match &token.kind {
        TokenKind::RBrace => {
          self.advance();
          break;
        },
        TokenKind::Eof => {
          return Err(error(
            self.path,
            token.span,
            &token.describe(),
            "unterminated block",
          ));
        },
        TokenKind::Ident(_) | TokenKind::Str(_) => {
          let key_token = self.advance();
          let key = match key_token.kind {
            TokenKind::Ident(value) | TokenKind::Str(value) => value,
            _ => {
              return Err(error(
                self.path,
                key_token.span,
                &key_token.describe(),
                "expected a field name",
              ));
            },
          };
          if !seen.insert(key.clone()) {
            return Err(error(self.path, key_token.span, &key, "duplicate field"));
          }
          let equals = self.current();
          if !matches!(equals.kind, TokenKind::Equals) {
            return Err(error(
              self.path,
              equals.span,
              &equals.describe(),
              "expected `=` after a field name",
            ));
          }
          self.advance();
          let value = self.parse_value()?;
          let field_path = format!("{path}/field/{key}");
          self.flush(&field_path);
          fields.push(Field {
            name: key,
            name_span: key_token.span,
            value,
          });
          if matches!(self.current().kind, TokenKind::Comma) {
            self.advance();
          }
        },
        _ => {
          return Err(error(
            self.path,
            token.span,
            &token.describe(),
            "expected a field assignment",
          ));
        },
      }
    }
    self.leave();
    Ok(fields)
  }

  pub(super) fn expect_block_name(&mut self) -> Result<String> {
    let token = self.advance();
    match token.kind {
      TokenKind::Ident(value) | TokenKind::Str(value) | TokenKind::RawStr(value) => Ok(value),
      _ => Err(error(
        self.path,
        token.span,
        &token.describe(),
        "expected a block name",
      )),
    }
  }
}

fn reject_comments(path: &Path, token: &Token, message: &str) -> Result<()> {
  if let Some(comment) = token.leading.first() {
    return Err(error(path, comment.span, &comment.text, message));
  }
  Ok(())
}
