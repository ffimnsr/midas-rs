//! Lowering helpers shared by the `schema.midas` parser.
//!
//! Generic blocks are lowered through `serde_json` so every field of the AST is
//! supported without a second semantic model. Error spans are recovered from the
//! offending field name when serde reports an unknown field.

use std::collections::{
  BTreeMap,
  BTreeSet,
};
use std::path::Path;

use serde::de::DeserializeOwned;

use super::diag::{
  error,
  Span,
};
use super::parser::{
  Arg,
  Attr,
  Field,
  Value,
};
use crate::schema::ast;
use crate::{
  Error,
  Result,
};

/// Lower a generic block into an AST object.
pub(super) fn generic<T>(
  path: &Path,
  span: Span,
  kind: &str,
  name: Option<String>,
  fields: Vec<Field>,
) -> Result<T>
where
  T: DeserializeOwned,
{
  let mut map = serde_json::Map::new();
  let mut name_span = None;
  if let Some(name) = name {
    for field in &fields {
      if field.name == "name" {
        return Err(error(
          path,
          field.name_span,
          "name",
          "block name conflicts with a `name` field",
        ));
      }
    }
    map.insert("name".to_string(), serde_json::Value::String(name));
    name_span = Some(span);
  }
  for field in &fields {
    map.insert(field.name.clone(), value_to_json(&field.value));
  }
  serde_json::from_value::<T>(serde_json::Value::Object(map))
    .map_err(|problem| map_serde_error(path, span, kind, &fields, name_span, problem))
}

fn map_serde_error(
  path: &Path,
  span: Span,
  kind: &str,
  fields: &[Field],
  name_span: Option<Span>,
  problem: serde_json::Error,
) -> Error {
  let message = problem.to_string();
  if let Some(field) = unknown_field_name(&message) {
    if let Some(found) = fields.iter().find(|candidate| candidate.name == field) {
      return error(
        path,
        found.name_span,
        &field,
        format!("invalid {kind} block: {message}"),
      );
    }
  }
  if message.contains("missing field") {
    if let Some(field) = quoted_field(&message) {
      if field == "name" {
        if let Some(span) = name_span {
          return error(path, span, &field, format!("invalid {kind} block: {message}"));
        }
      }
    }
  }
  error(
    path,
    fields.first().map(|field| field.name_span).unwrap_or(span),
    kind,
    format!("invalid {kind} block: {message}"),
  )
}

fn unknown_field_name(message: &str) -> Option<String> {
  let marker = "unknown field `";
  let start = message.find(marker)? + marker.len();
  let rest = &message[start..];
  let end = rest.find('`')?;
  Some(rest[..end].to_string())
}

fn quoted_field(message: &str) -> Option<String> {
  let marker = "missing field `";
  let start = message.find(marker)? + marker.len();
  let rest = &message[start..];
  let end = rest.find('`')?;
  Some(rest[..end].to_string())
}

/// Convert a parser value into JSON for serde-based lowering.
pub(super) fn value_to_json(value: &Value) -> serde_json::Value {
  match value {
    Value::Str(value) => serde_json::Value::String(value.clone()),
    Value::Int(value) => serde_json::Value::from(*value),
    Value::Float(value) => serde_json::Value::from(*value),
    Value::Bool(value) => serde_json::Value::from(*value),
    Value::Array(values) => serde_json::Value::Array(values.iter().map(value_to_json).collect()),
    Value::Object(entries) => {
      let mut map = serde_json::Map::new();
      for (key, _, value) in entries {
        map.insert(key.clone(), value_to_json(value));
      }
      serde_json::Value::Object(map)
    },
    Value::Expr(expr) => {
      let mut map = serde_json::Map::new();
      map.insert("expr".to_string(), serde_json::Value::String(expr.clone()));
      serde_json::Value::Object(map)
    },
  }
}

/// Cursor over attribute arguments with duplicate and leftover detection.
pub(super) struct Args<'a> {
  path: &'a Path,
  attr: &'a Attr,
  used: BTreeSet<String>,
}

impl<'a> Args<'a> {
  /// Wrap an attribute.
  pub fn new(path: &'a Path, attr: &'a Attr) -> Self {
    Self {
      path,
      attr,
      used: BTreeSet::new(),
    }
  }

  /// Positional arguments in order.
  fn positional(&self) -> Vec<&Arg> {
    self.attr.args.iter().filter(|arg| arg.name.is_none()).collect()
  }

  /// Number of positional arguments.
  pub fn positional_count(&self) -> usize {
    self.positional().len()
  }

  /// Take the positional argument at `index`.
  pub fn at(&self, index: usize) -> Option<(&Value, Span)> {
    self.positional().get(index).map(|arg| (&arg.value, arg.span))
  }

  /// Take the first positional argument.
  pub fn first(&self) -> Option<(&Value, Span)> {
    self.at(0)
  }

  /// Take a named argument and mark it used.
  pub fn named(&mut self, name: &str) -> Option<(Value, Span)> {
    let found = self
      .attr
      .args
      .iter()
      .find(|arg| arg.name.as_deref() == Some(name))
      .map(|arg| (arg.value.clone(), arg.span));
    if found.is_some() {
      self.used.insert(name.to_string());
    }
    found
  }

  /// Reject named arguments that were never consumed.
  pub fn finish(&self) -> Result<()> {
    for arg in &self.attr.args {
      if let Some(name) = &arg.name {
        if !self.used.contains(name) {
          return Err(error(
            self.path,
            arg.span,
            name,
            format!(
              "unknown argument `{name}` for `{}{}`",
              if self.attr.double { "@@" } else { "@" },
              self.attr.name
            ),
          ));
        }
      }
    }
    Ok(())
  }

  /// Attribute source span.
  pub fn span(&self) -> Span {
    self.attr.span
  }
}

/// Extract a string from a value.
pub(super) fn as_string(value: &Value, path: &Path, span: Span, what: &str) -> Result<String> {
  match value {
    Value::Str(value) => Ok(value.clone()),
    other => Err(error(
      path,
      span,
      other.type_name(),
      format!("expected a string for {what}"),
    )),
  }
}

/// Extract a boolean from a value.
pub(super) fn as_bool(value: &Value, path: &Path, span: Span, what: &str) -> Result<bool> {
  match value {
    Value::Bool(value) => Ok(*value),
    other => Err(error(
      path,
      span,
      other.type_name(),
      format!("expected a boolean for {what}"),
    )),
  }
}

/// Extract an integer from a value.
pub(super) fn as_i64(value: &Value, path: &Path, span: Span, what: &str) -> Result<i64> {
  match value {
    Value::Int(value) => Ok(*value),
    other => Err(error(
      path,
      span,
      other.type_name(),
      format!("expected an integer for {what}"),
    )),
  }
}

/// Extract an array of strings.
pub(super) fn as_strings(value: &Value, path: &Path, span: Span, what: &str) -> Result<Vec<String>> {
  match value {
    Value::Array(values) => values
      .iter()
      .map(|value| as_string(value, path, span, what))
      .collect(),
    other => Err(error(
      path,
      span,
      other.type_name(),
      format!("expected an array of strings for {what}"),
    )),
  }
}

/// Extract a scalar used in option maps and partition bounds.
pub(super) fn as_scalar(value: &Value, path: &Path, span: Span, what: &str) -> Result<ast::Scalar> {
  match value {
    Value::Str(value) => Ok(ast::Scalar::String(value.clone())),
    Value::Int(value) => Ok(ast::Scalar::Integer(*value)),
    Value::Float(value) => Ok(ast::Scalar::Float(*value)),
    Value::Bool(value) => Ok(ast::Scalar::Bool(*value)),
    other => Err(error(
      path,
      span,
      other.type_name(),
      format!("expected a scalar for {what}"),
    )),
  }
}

/// Extract an object of scalars.
pub(super) fn as_scalar_map(
  value: &Value,
  path: &Path,
  span: Span,
  what: &str,
) -> Result<BTreeMap<String, ast::Scalar>> {
  match value {
    Value::Object(entries) => {
      let mut map = BTreeMap::new();
      for (key, entry_span, value) in entries {
        map.insert(key.clone(), as_scalar(value, path, *entry_span, what)?);
      }
      Ok(map)
    },
    other => Err(error(
      path,
      span,
      other.type_name(),
      format!("expected an object for {what}"),
    )),
  }
}

/// Extract a single positional string argument.
pub(super) fn single_string(attr: &Attr, path: &Path) -> Result<String> {
  let args = Args::new(path, attr);
  if args.positional_count() != 1 {
    return Err(error(
      path,
      attr.span,
      &format!("@@{}", attr.name),
      format!("`@@{}` takes exactly one string argument", attr.name),
    ));
  }
  let (value, span) = args.first().ok_or_else(|| {
    error(
      path,
      attr.span,
      &attr.name,
      format!("`@@{}` requires an argument", attr.name),
    )
  })?;
  let value = as_string(value, path, span, &attr.name)?;
  args.finish()?;
  Ok(value)
}

/// Extract a boolean that defaults to `true` when no argument is present.
pub(super) fn bool_or_default(attr: &Attr, path: &Path, what: &str) -> Result<bool> {
  let args = Args::new(path, attr);
  if args.positional_count() == 0 {
    args.finish()?;
    return Ok(true);
  }
  if args.positional_count() != 1 {
    return Err(error(
      path,
      attr.span,
      &format!("@{}", attr.name),
      format!("`@{}` takes at most one boolean argument", attr.name),
    ));
  }
  let (value, span) = args.first().ok_or_else(|| {
    error(
      path,
      attr.span,
      &attr.name,
      format!("`@{}` requires an argument", attr.name),
    )
  })?;
  let value = as_bool(value, path, span, what)?;
  args.finish()?;
  Ok(value)
}

/// Extract a single required string argument from a named or positional slot.
pub(super) fn required_string(
  args: &mut Args<'_>,
  named: &str,
  position: Option<usize>,
  path: &Path,
  what: &str,
) -> Result<String> {
  if let Some((value, span)) = args.named(named) {
    return as_string(&value, path, span, what);
  }
  if let Some(index) = position {
    if let Some((value, span)) = args.at(index) {
      return as_string(value, path, span, what);
    }
  }
  Err(error(
    path,
    args.span(),
    named,
    format!("missing required `{named}` for {what}"),
  ))
}
