//! Value, body, and argument parsing for `schema.midas`.

use std::collections::BTreeSet;

use super::{
  Arg,
  Field,
  Parser,
  Value,
};
use crate::schema::midas::diag::error;
use crate::schema::midas::lexer::TokenKind;
use crate::Result;

impl Parser<'_> {
  pub(super) fn parse_args(&mut self) -> Result<Vec<Arg>> {
    let open = self.advance();
    self.enter(open.span)?;
    let mut args = Vec::new();
    let mut named = BTreeSet::new();
    if matches!(self.current().kind, TokenKind::RParen) {
      self.advance();
      self.leave();
      return Ok(args);
    }
    loop {
      let token = self.current();
      if !token.leading.is_empty() {
        return Err(error(
          self.path,
          token.leading[0].span,
          &token.leading[0].text,
          "comments are not supported inside attribute arguments",
        ));
      }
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
      match self.current().kind {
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
    if !token.leading.is_empty() {
      return Err(error(
        self.path,
        token.leading[0].span,
        &token.leading[0].text,
        "comments are not supported inside inline values",
      ));
    }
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
        self.advance();
        let open = self.advance();
        self.enter(span)?;
        let value = match self.current().kind.clone() {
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
        let _ = open;
        Ok(Value::Expr(value))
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
    let open = self.advance();
    self.enter(open.span)?;
    let mut values = Vec::new();
    if matches!(self.current().kind, TokenKind::RBracket) {
      self.advance();
      self.leave();
      return Ok(Value::Array(values));
    }
    loop {
      values.push(self.parse_value()?);
      match self.current().kind {
        TokenKind::Comma => {
          self.advance();
          if matches!(self.current().kind, TokenKind::RBracket) {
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
    Ok(Value::Array(values))
  }

  pub(super) fn parse_object(&mut self) -> Result<Value> {
    let open = self.advance();
    self.enter(open.span)?;
    let mut entries = Vec::new();
    let mut seen = BTreeSet::new();
    if matches!(self.current().kind, TokenKind::RBrace) {
      self.advance();
      self.leave();
      return Ok(Value::Object(entries));
    }
    loop {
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
      match self.current().kind {
        TokenKind::Comma => {
          self.advance();
          if matches!(self.current().kind, TokenKind::RBrace) {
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
