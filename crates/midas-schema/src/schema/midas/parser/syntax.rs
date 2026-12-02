//! Block body and block-name parsing for `schema.midas`.

use std::collections::BTreeSet;

use super::{
  Field,
  Parser,
};
use crate::schema::midas::diag::error;
use crate::schema::midas::lexer::TokenKind;
use crate::Result;

impl Parser<'_> {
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
