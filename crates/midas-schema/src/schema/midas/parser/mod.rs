//! Recursive-descent parser for `schema.midas`.
//!
//! The parser lowers directly into [`super::ast::File`]; the token stream plus
//! the comment table is the lossless representation used by the formatter.

use std::collections::{
  BTreeMap,
  BTreeSet,
};
use std::path::Path;

use super::diag::{
  check_size,
  error,
  Span,
  MAX_DEPTH,
};
use super::lexer::{
  lex,
  Token,
  TokenKind,
};
use super::lower;
use super::model::{
  self,
  ModelField,
  TypeExpr,
};
use crate::schema::ast;
use crate::Result;

mod syntax;
mod values;

const TOP_KINDS: &[&str] = &[
  "project",
  "schema",
  "extension",
  "enum",
  "model",
  "domain",
  "composite",
  "range",
  "collation",
  "sequence",
  "view",
  "function",
  "procedure",
  "trigger",
  "policy",
  "role",
  "grant",
  "default_privilege",
  "publication",
  "subscription",
  "statistics",
  "raw",
  "ignore",
];

/// One parsed attribute argument.
#[derive(Debug, Clone)]
pub struct Arg {
  /// Named argument name, `None` for positional arguments.
  pub name: Option<String>,
  /// Argument value.
  pub value: Value,
  /// Source position.
  pub span: Span,
}

/// A parsed attribute.
#[derive(Debug, Clone)]
pub struct Attr {
  /// `true` for `@@name` attributes.
  pub double: bool,
  /// Attribute name.
  pub name: String,
  /// Arguments.
  pub args: Vec<Arg>,
  /// Source position of the `@` tokens.
  pub span: Span,
}

/// A parsed value literal.
#[derive(Debug, Clone)]
pub enum Value {
  /// String literal or bare identifier shorthand.
  Str(String),
  /// Integer literal.
  Int(i64),
  /// Float literal.
  Float(f64),
  /// Boolean literal.
  Bool(bool),
  /// Array literal.
  Array(Vec<Value>),
  /// Object literal with ordered keys.
  Object(Vec<(String, Span, Value)>),
  /// `expr("...")`, lowered to an explicit SQL expression.
  Expr(String),
}

impl Value {
  pub(super) fn type_name(&self) -> &'static str {
    match self {
      Self::Str(_) | Self::Expr(_) => "string",
      Self::Int(_) => "integer",
      Self::Float(_) => "float",
      Self::Bool(_) => "boolean",
      Self::Array(_) => "array",
      Self::Object(_) => "object",
    }
  }
}

/// One `key = value` field in a generic block.
#[derive(Debug, Clone)]
pub struct Field {
  /// Field name.
  pub name: String,
  /// Name token position.
  pub name_span: Span,
  /// Field value.
  pub value: Value,
}

pub use super::cst::Comments;

/// Result of parsing a `schema.midas` source.
#[derive(Debug, Clone)]
pub struct Parsed {
  /// Parsed AST.
  pub ast: ast::File,
  /// Preserved comments.
  pub comments: Comments,
}

/// Parse a `schema.midas` source string.
pub fn parse_str(raw: &str, path: &Path) -> Result<Parsed> {
  check_size(raw, path)?;
  let tokens = lex(raw, path)?;
  Parser {
    tokens,
    pos: 0,
    path,
    comments: Comments::default(),
    pending: Vec::new(),
    item_trailing: Vec::new(),
    depth: 0,
    inline_depth: 0,
    inline_comment: None,
    counters: BTreeMap::new(),
    file: ast::File {
      version: 0,
      ..ast::File::default()
    },
  }
  .parse_file()
}

/// Parse a `schema.midas` file.
pub fn parse_file(path: &Path) -> Result<Parsed> {
  let raw = std::fs::read_to_string(path)?;
  parse_str(&raw, path)
}

struct Parser<'a> {
  tokens: Vec<Token>,
  pos: usize,
  path: &'a Path,
  comments: Comments,
  pending: Vec<String>,
  item_trailing: Vec<String>,
  depth: usize,
  inline_depth: usize,
  inline_comment: Option<(Span, String)>,
  counters: BTreeMap<String, usize>,
  file: ast::File,
}

impl Parser<'_> {
  fn parse_file(mut self) -> Result<Parsed> {
    let first = self.current();
    match &first.kind {
      TokenKind::Ident(name) if name == "version" => {
        self.advance();
      },
      _ => {
        return Err(error(
          self.path,
          first.span,
          &first.describe(),
          "schema.midas must start with `version 1`",
        ));
      },
    }
    let version_token = self.advance();
    let version = match version_token.kind {
      TokenKind::Int(value) => value,
      _ => {
        return Err(error(
          self.path,
          version_token.span,
          &version_token.describe(),
          "expected an integer after `version`",
        ));
      },
    };
    if version != 1 {
      return Err(crate::Error::Unsupported(format!(
        "schema.midas version {version} in `{}`; supported version is 1",
        self.path.to_string_lossy()
      )));
    }
    self.file.version = 1;
    self.flush("version");

    while !matches!(self.current().kind, TokenKind::Eof) {
      if let TokenKind::Ident(name) = &self.current().kind {
        if name == "version" {
          let span = self.current().span;
          return Err(error(self.path, span, "version", "duplicate `version` directive"));
        }
      }
      if let Err(err) = self.parse_top_block() {
        if let Some((span, text)) = self.inline_comment.take() {
          return Err(error(
            self.path,
            span,
            &text,
            "comments are not supported inside inline values",
          ));
        }
        return Err(err);
      }
    }

    if let Some((span, text)) = self.inline_comment.take() {
      return Err(error(
        self.path,
        span,
        &text,
        "comments are not supported inside inline values",
      ));
    }

    let leading = std::mem::take(&mut self.pending);
    for text in leading {
      self.comments.push("eof", text, false);
    }
    let trailing = std::mem::take(&mut self.item_trailing);
    for text in trailing {
      self.comments.push("eof", text, true);
    }

    Ok(Parsed {
      ast: self.file,
      comments: self.comments,
    })
  }

  fn parse_top_block(&mut self) -> Result<()> {
    let kind_token = self.advance();
    let kind = match &kind_token.kind {
      TokenKind::Ident(name) => name.clone(),
      _ => {
        return Err(error(
          self.path,
          kind_token.span,
          &kind_token.describe(),
          "expected a top-level block",
        ));
      },
    };
    if !TOP_KINDS.contains(&kind.as_str()) {
      return Err(error(
        self.path,
        kind_token.span,
        &kind,
        format!("unknown top-level block `{kind}`"),
      ));
    }
    let index = self.next_index(&kind);
    let path = format!("top/{kind}/{index}");

    match kind.as_str() {
      "project" => self.parse_project(&path)?,
      "enum" => self.parse_enum(&path)?,
      "model" => self.parse_model(&path)?,
      "schema" => {
        let (name, span, fields) = self.parse_named_body(&path)?;
        let item = lower::generic::<ast::SchemaDef>(self.path, span, "schema", name, fields)?;
        self.file.schema.push(item);
      },
      "extension" => {
        let (name, span, fields) = self.parse_named_body(&path)?;
        let item = lower::generic::<ast::Extension>(self.path, span, "extension", name, fields)?;
        self.file.extension.push(item);
      },
      "domain" => {
        let (name, span, fields) = self.parse_named_body(&path)?;
        self
          .file
          .domain
          .push(lower::generic(self.path, span, "domain", name, fields)?);
      },
      "composite" => {
        let (name, span, fields) = self.parse_named_body(&path)?;
        self
          .file
          .composite
          .push(lower::generic(self.path, span, "composite", name, fields)?);
      },
      "range" => {
        let (name, span, fields) = self.parse_named_body(&path)?;
        self
          .file
          .range
          .push(lower::generic(self.path, span, "range", name, fields)?);
      },
      "collation" => {
        let (name, span, fields) = self.parse_named_body(&path)?;
        self
          .file
          .collation
          .push(lower::generic(self.path, span, "collation", name, fields)?);
      },
      "sequence" => {
        let (name, span, fields) = self.parse_named_body(&path)?;
        self
          .file
          .sequence
          .push(lower::generic(self.path, span, "sequence", name, fields)?);
      },
      "view" => {
        let (name, span, fields) = self.parse_named_body(&path)?;
        self
          .file
          .view
          .push(lower::generic(self.path, span, "view", name, fields)?);
      },
      "function" => {
        let (name, span, fields) = self.parse_named_body(&path)?;
        self
          .file
          .function
          .push(lower::generic(self.path, span, "function", name, fields)?);
      },
      "procedure" => {
        let (name, span, fields) = self.parse_named_body(&path)?;
        self
          .file
          .procedure
          .push(lower::generic(self.path, span, "procedure", name, fields)?);
      },
      "trigger" => {
        let (name, span, fields) = self.parse_named_body(&path)?;
        self
          .file
          .trigger
          .push(lower::generic(self.path, span, "trigger", name, fields)?);
      },
      "policy" => {
        let (name, span, fields) = self.parse_named_body(&path)?;
        self
          .file
          .policy
          .push(lower::generic(self.path, span, "policy", name, fields)?);
      },
      "role" => {
        let (name, span, fields) = self.parse_named_body(&path)?;
        self
          .file
          .role
          .push(lower::generic(self.path, span, "role", name, fields)?);
      },
      "grant" => {
        let (name, span, fields) = self.parse_named_body(&path)?;
        self
          .file
          .grant
          .push(lower::generic(self.path, span, "grant", name, fields)?);
      },
      "default_privilege" => {
        let (name, span, fields) = self.parse_named_body(&path)?;
        self.file.default_privilege.push(lower::generic(
          self.path,
          span,
          "default_privilege",
          name,
          fields,
        )?);
      },
      "publication" => {
        let (name, span, fields) = self.parse_named_body(&path)?;
        self
          .file
          .publication
          .push(lower::generic(self.path, span, "publication", name, fields)?);
      },
      "subscription" => {
        let (name, span, fields) = self.parse_named_body(&path)?;
        self
          .file
          .subscription
          .push(lower::generic(self.path, span, "subscription", name, fields)?);
      },
      "statistics" => {
        let (name, span, fields) = self.parse_named_body(&path)?;
        self
          .file
          .statistics
          .push(lower::generic(self.path, span, "statistics", name, fields)?);
      },
      "raw" => {
        let (name, span, fields) = self.parse_named_body(&path)?;
        self
          .file
          .raw
          .push(lower::generic(self.path, span, "raw", name, fields)?);
      },
      "ignore" => {
        let (name, span, fields) = self.parse_named_body(&path)?;
        self
          .file
          .ignore
          .push(lower::generic(self.path, span, "ignore", name, fields)?);
      },
      other => {
        return Err(error(
          self.path,
          kind_token.span,
          other,
          "unsupported top-level block",
        ));
      },
    }

    self.flush(&path);
    Ok(())
  }

  fn next_index(&mut self, kind: &str) -> usize {
    let counter = self.counters.entry(kind.to_string()).or_insert(0);
    let index = *counter;
    *counter += 1;
    index
  }

  fn parse_project(&mut self, path: &str) -> Result<()> {
    if self.comments.project_present {
      let span = self.current().span;
      return Err(error(self.path, span, "project", "duplicate `project` block"));
    }
    self.comments.project_present = true;
    let header_span = self.current().span;
    let fields = self.parse_body(path)?;
    let project = lower::generic::<ast::Project>(self.path, header_span, "project", None, fields)?;
    self.file.project = project;
    Ok(())
  }

  fn parse_named_body(&mut self, path: &str) -> Result<(Option<String>, Span, Vec<Field>)> {
    let header_span = self.current().span;
    let name = match &self.current().kind {
      TokenKind::Ident(_) | TokenKind::Str(_) => {
        let token = self.advance();
        Some(match token.kind {
          TokenKind::Ident(value) => value,
          TokenKind::Str(value) => value,
          _ => {
            return Err(error(
              self.path,
              token.span,
              &token.describe(),
              "expected a block name",
            ));
          },
        })
      },
      _ => None,
    };
    let fields = if matches!(self.current().kind, TokenKind::LBrace) {
      self.parse_body(path)?
    } else {
      Vec::new()
    };
    Ok((name, header_span, fields))
  }

  fn parse_enum(&mut self, path: &str) -> Result<()> {
    let header_span = self.current().span;
    let name = self.expect_block_name()?;
    if !matches!(self.current().kind, TokenKind::LBrace) {
      return Err(error(
        self.path,
        self.current().span,
        &self.current().describe(),
        "enum blocks require a body",
      ));
    }
    self.advance();
    self.enter(header_span)?;
    let mut values = Vec::new();
    let mut seen = BTreeSet::new();
    let mut schema = None;
    let mut on_remove_value = None;
    let mut comment = None;
    let mut value_index = 0usize;
    let mut attr_index = 0usize;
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
            "unterminated enum block",
          ));
        },
        TokenKind::At => {
          let attr = self.parse_attr()?;
          if !attr.double {
            return Err(error(
              self.path,
              attr.span,
              &format!("@{}", attr.name),
              "enum blocks only accept `@@` attributes",
            ));
          }
          let attr_path = format!("{path}/attr/{attr_index}");
          attr_index += 1;
          match attr.name.as_str() {
            "schema" => schema = Some(model::single_string(&attr, self.path)?),
            "onRemoveValue" => on_remove_value = Some(model::single_string(&attr, self.path)?),
            "comment" => comment = Some(model::single_string(&attr, self.path)?),
            other => {
              return Err(error(
                self.path,
                attr.span,
                other,
                format!("unknown enum attribute `@@{other}`"),
              ));
            },
          }
          self.flush(&attr_path);
        },
        TokenKind::Ident(_) | TokenKind::Str(_) | TokenKind::RawStr(_) => {
          let token = self.advance();
          let value = match token.kind {
            TokenKind::Ident(value) | TokenKind::Str(value) | TokenKind::RawStr(value) => value,
            _ => {
              return Err(error(
                self.path,
                token.span,
                &token.describe(),
                "expected an enum value",
              ));
            },
          };
          if !seen.insert(value.clone()) {
            return Err(error(self.path, token.span, &value, "duplicate enum value"));
          }
          let value_path = format!("{path}/value/{value_index}");
          value_index += 1;
          self.flush(&value_path);
          values.push(value);
        },
        _ => {
          return Err(error(
            self.path,
            token.span,
            &token.describe(),
            "expected an enum value or `@@` attribute",
          ));
        },
      }
    }
    self.leave();
    self.file.enums.push(ast::EnumDef {
      schema,
      name,
      values,
      on_remove_value,
      comment,
    });
    Ok(())
  }

  fn parse_model(&mut self, path: &str) -> Result<()> {
    let header_span = self.current().span;
    let name = self.expect_block_name()?;
    if !matches!(self.current().kind, TokenKind::LBrace) {
      return Err(error(
        self.path,
        self.current().span,
        &self.current().describe(),
        "model blocks require a body",
      ));
    }
    self.advance();
    self.enter(header_span)?;
    let mut fields = Vec::new();
    let mut attrs = Vec::new();
    let mut seen = BTreeSet::new();
    let mut attr_index = 0usize;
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
            "unterminated model block",
          ));
        },
        TokenKind::At => {
          let attr = self.parse_attr()?;
          if !attr.double {
            return Err(error(
              self.path,
              attr.span,
              &format!("@{}", attr.name),
              "model-level attributes use `@@`",
            ));
          }
          let attr_path = format!("{path}/attr/{attr_index}");
          attr_index += 1;
          self.flush(&attr_path);
          attrs.push(attr);
        },
        TokenKind::Ident(_) | TokenKind::Str(_) => {
          let field = self.parse_model_field()?;
          if !seen.insert(field.name.clone()) {
            return Err(error(
              self.path,
              field.name_span,
              &field.name,
              "duplicate model field",
            ));
          }
          let field_path = format!("{path}/field/{}", field.name);
          self.flush(&field_path);
          fields.push(field);
        },
        _ => {
          return Err(error(
            self.path,
            token.span,
            &token.describe(),
            "expected a model field or `@@` attribute",
          ));
        },
      }
    }
    self.leave();
    let table = model::lower_model(self.path, name, header_span, attrs, fields)?;
    self.file.table.push(table);
    Ok(())
  }

  fn parse_model_field(&mut self) -> Result<ModelField> {
    let name_token = self.advance();
    let name = match name_token.kind {
      TokenKind::Ident(value) | TokenKind::Str(value) => value,
      _ => {
        return Err(error(
          self.path,
          name_token.span,
          &name_token.describe(),
          "expected a field name",
        ));
      },
    };
    let ty = self.parse_type_expr()?;
    let line = self.last_line();
    let mut attrs = Vec::new();
    while matches!(self.current().kind, TokenKind::At) && self.current().span.line == line {
      let attr = self.parse_attr()?;
      if attr.double {
        return Err(error(
          self.path,
          attr.span,
          &format!("@@{}", attr.name),
          "field attributes use a single `@`",
        ));
      }
      attrs.push(attr);
    }
    Ok(ModelField {
      name,
      name_span: name_token.span,
      ty,
      attrs,
    })
  }

  fn parse_type_expr(&mut self) -> Result<TypeExpr> {
    let token = self.advance();
    let mut base = match token.kind {
      TokenKind::Ident(value) => value,
      _ => {
        return Err(error(
          self.path,
          token.span,
          &token.describe(),
          "expected a field type",
        ));
      },
    };
    while matches!(self.current().kind, TokenKind::Dot) {
      self.advance();
      let segment = self.advance();
      match segment.kind {
        TokenKind::Ident(value) => {
          base.push('.');
          base.push_str(&value);
        },
        _ => {
          return Err(error(
            self.path,
            segment.span,
            &segment.describe(),
            "expected a qualified type name",
          ));
        },
      }
    }
    let mut arrays = 0usize;
    let mut optional = false;
    loop {
      match self.current().kind {
        TokenKind::LBracket => {
          let open = self.advance();
          if !matches!(self.current().kind, TokenKind::RBracket) {
            return Err(error(
              self.path,
              open.span,
              "[",
              "expected `[]` for an array type",
            ));
          }
          self.advance();
          arrays += 1;
        },
        TokenKind::Question => {
          let question = self.advance();
          if optional {
            return Err(error(
              self.path,
              question.span,
              "?",
              "duplicate nullability marker",
            ));
          }
          optional = true;
        },
        _ => break,
      }
    }
    Ok(TypeExpr {
      base,
      arrays,
      optional,
    })
  }

  fn parse_attr(&mut self) -> Result<Attr> {
    let at = self.advance();
    let double = if matches!(self.current().kind, TokenKind::At) {
      self.advance();
      true
    } else {
      false
    };
    let name_token = self.advance();
    let name = match name_token.kind {
      TokenKind::Ident(value) => value,
      _ => {
        return Err(error(
          self.path,
          name_token.span,
          &name_token.describe(),
          "expected an attribute name",
        ));
      },
    };
    let args = if matches!(self.current().kind, TokenKind::LParen) {
      self.parse_args()?
    } else {
      Vec::new()
    };
    Ok(Attr {
      double,
      name,
      args,
      span: at.span,
    })
  }

  fn enter(&mut self, span: Span) -> Result<()> {
    self.depth += 1;
    if self.depth > MAX_DEPTH {
      return Err(error(
        self.path,
        span,
        &format!("depth {}", self.depth),
        format!("nesting depth limit of {MAX_DEPTH} exceeded"),
      ));
    }
    Ok(())
  }

  fn leave(&mut self) {
    self.depth = self.depth.saturating_sub(1);
  }

  fn current(&self) -> &Token {
    &self.tokens[self.pos.min(self.tokens.len().saturating_sub(1))]
  }

  fn last_line(&self) -> usize {
    self
      .tokens
      .get(self.pos.saturating_sub(1))
      .map(|token| token.span.line)
      .unwrap_or(0)
  }

  fn advance(&mut self) -> Token {
    let token = self.tokens[self.pos.min(self.tokens.len().saturating_sub(1))].clone();
    if self.inline_depth > 0
      && !token.trailing.is_empty()
      && !(self.inline_depth == 1 && closes_inline(&token.kind))
      && self.inline_comment.is_none()
    {
      let comment = &token.trailing[0];
      self.inline_comment = Some((comment.span, comment.text.clone()));
    }
    self
      .pending
      .extend(token.leading.iter().map(|comment| comment.text.clone()));
    self
      .item_trailing
      .extend(token.trailing.iter().map(|comment| comment.text.clone()));
    self.pos += 1;
    token
  }

  fn enter_inline(&mut self) {
    self.inline_depth += 1;
  }

  fn leave_inline(&mut self) {
    self.inline_depth = self.inline_depth.saturating_sub(1);
  }

  fn flush(&mut self, path: &str) {
    for text in self.pending.drain(..) {
      self.comments.push(path, text, false);
    }
    for text in self.item_trailing.drain(..) {
      self.comments.push(path, text, true);
    }
  }
}

fn closes_inline(kind: &TokenKind) -> bool {
  matches!(kind, TokenKind::RParen | TokenKind::RBracket | TokenKind::RBrace)
}
