//! Canonical `schema.midas` writer and formatter.
//!
//! Formatting parses to the AST, keeps the comment table, and re-emits the file
//! in canonical order with two-space indentation and a single trailing newline.

use std::path::Path;

use serde_json::Value as Json;

use super::model;
use super::parser::{
  parse_str,
  Comments,
};
use crate::schema::ast;
use crate::schema::format::FIELD_ORDER;
use crate::Result;

/// Parse and format a `schema.midas` source string.
pub fn format_str(raw: &str, path: &Path) -> Result<String> {
  let parsed = parse_str(raw, path)?;
  Ok(write_ast(&parsed.ast, &parsed.comments))
}

/// Write a canonical `schema.midas` file from an AST and comment table.
pub fn write_ast(ast: &ast::File, comments: &Comments) -> String {
  let mut comments = comments.clone();
  let mut out = Out::default();

  emit_before(&mut out, &mut comments, "version", 0);
  out.line(0, "version 1", trailing(&mut comments, "version"));

  let has_project = comments.project_present || ast.project != ast::Project::default();
  if has_project {
    out.blank();
    emit_generic(
      &mut out,
      &mut comments,
      "project",
      0,
      None,
      serde_json::to_value(&ast.project).unwrap_or(Json::Null),
    );
  }

  emit_group(&mut out, &mut comments, "schema", &ast.schema, |item| {
    serde_json::to_value(item).unwrap_or(Json::Null)
  });
  emit_group(&mut out, &mut comments, "extension", &ast.extension, |item| {
    serde_json::to_value(item).unwrap_or(Json::Null)
  });
  emit_enum_group(&mut out, &mut comments, &ast.enums);
  emit_model_group(&mut out, &mut comments, &ast.table);
  emit_group(&mut out, &mut comments, "domain", &ast.domain, |item| {
    serde_json::to_value(item).unwrap_or(Json::Null)
  });
  emit_group(&mut out, &mut comments, "composite", &ast.composite, |item| {
    serde_json::to_value(item).unwrap_or(Json::Null)
  });
  emit_group(&mut out, &mut comments, "range", &ast.range, |item| {
    serde_json::to_value(item).unwrap_or(Json::Null)
  });
  emit_group(&mut out, &mut comments, "collation", &ast.collation, |item| {
    serde_json::to_value(item).unwrap_or(Json::Null)
  });
  emit_group(&mut out, &mut comments, "sequence", &ast.sequence, |item| {
    serde_json::to_value(item).unwrap_or(Json::Null)
  });
  emit_group(&mut out, &mut comments, "view", &ast.view, |item| {
    serde_json::to_value(item).unwrap_or(Json::Null)
  });
  emit_group(&mut out, &mut comments, "function", &ast.function, |item| {
    serde_json::to_value(item).unwrap_or(Json::Null)
  });
  emit_group(&mut out, &mut comments, "procedure", &ast.procedure, |item| {
    serde_json::to_value(item).unwrap_or(Json::Null)
  });
  emit_group(&mut out, &mut comments, "trigger", &ast.trigger, |item| {
    serde_json::to_value(item).unwrap_or(Json::Null)
  });
  emit_group(&mut out, &mut comments, "policy", &ast.policy, |item| {
    serde_json::to_value(item).unwrap_or(Json::Null)
  });
  emit_group(&mut out, &mut comments, "role", &ast.role, |item| {
    serde_json::to_value(item).unwrap_or(Json::Null)
  });
  emit_group(&mut out, &mut comments, "grant", &ast.grant, |item| {
    serde_json::to_value(item).unwrap_or(Json::Null)
  });
  emit_group(
    &mut out,
    &mut comments,
    "default_privilege",
    &ast.default_privilege,
    |item| serde_json::to_value(item).unwrap_or(Json::Null),
  );
  emit_group(&mut out, &mut comments, "publication", &ast.publication, |item| {
    serde_json::to_value(item).unwrap_or(Json::Null)
  });
  emit_group(
    &mut out,
    &mut comments,
    "subscription",
    &ast.subscription,
    |item| serde_json::to_value(item).unwrap_or(Json::Null),
  );
  emit_group(&mut out, &mut comments, "statistics", &ast.statistics, |item| {
    serde_json::to_value(item).unwrap_or(Json::Null)
  });
  emit_group(&mut out, &mut comments, "raw", &ast.raw, |item| {
    serde_json::to_value(item).unwrap_or(Json::Null)
  });
  emit_group(&mut out, &mut comments, "ignore", &ast.ignore, |item| {
    serde_json::to_value(item).unwrap_or(Json::Null)
  });

  for text in comments.drain_leftover() {
    for line in text.lines() {
      out.line(0, line.trim_end(), None);
    }
  }
  out.finish()
}

fn emit_group<T>(
  out: &mut Out,
  comments: &mut Comments,
  kind: &str,
  items: &[T],
  to_json: impl Fn(&T) -> Json,
) {
  for (index, item) in items.iter().enumerate() {
    out.blank();
    let value = to_json(item);
    let name = value.get("name").and_then(Json::as_str).map(str::to_string);
    emit_generic(out, comments, kind, index, name.as_deref(), value);
  }
}

fn emit_enum_group(out: &mut Out, comments: &mut Comments, enums: &[ast::EnumDef]) {
  for (index, item) in enums.iter().enumerate() {
    out.blank();
    let path = format!("top/enum/{index}");
    emit_before(out, comments, &path, 0);
    out.line(0, &format!("enum {} {{", name(&item.name)), None);
    let mut attr_index = 0usize;
    if let Some(schema) = &item.schema {
      emit_before(out, comments, &format!("{path}/attr/{attr_index}"), 2);
      out.line(2, &format!("@@schema({})", render_string(schema)), None);
      attr_index += 1;
    }
    if let Some(value) = &item.on_remove_value {
      emit_before(out, comments, &format!("{path}/attr/{attr_index}"), 2);
      out.line(2, &format!("@@onRemoveValue({})", render_string(value)), None);
      attr_index += 1;
    }
    if let Some(comment) = &item.comment {
      emit_before(out, comments, &format!("{path}/attr/{attr_index}"), 2);
      out.line(2, &format!("@@comment({})", render_string(comment)), None);
    }
    for (value_index, value) in item.values.iter().enumerate() {
      let value_path = format!("{path}/value/{value_index}");
      emit_before(out, comments, &value_path, 2);
      out.line(2, &name(value), trailing(comments, &value_path));
    }
    out.line(0, "}", trailing(comments, &path));
  }
}

fn emit_model_group(out: &mut Out, comments: &mut Comments, tables: &[ast::Table]) {
  for (index, table) in tables.iter().enumerate() {
    out.blank();
    let path = format!("top/model/{index}");
    emit_before(out, comments, &path, 0);
    out.line(0, &format!("model {} {{", name(&table.name)), None);
    for column in &table.column {
      let field_path = format!("{path}/field/{}", column.name);
      emit_before(out, comments, &field_path, 2);
      out.line(2, &model_line(column), trailing(comments, &field_path));
    }
    let attrs = model_attrs(table);
    if !attrs.is_empty() {
      if !table.column.is_empty() {
        out.blank();
      }
      for (attr_index, attr) in attrs.iter().enumerate() {
        let attr_path = format!("{path}/attr/{attr_index}");
        emit_before(out, comments, &attr_path, 2);
        out.line(2, attr, trailing(comments, &attr_path));
      }
    }
    out.line(0, "}", trailing(comments, &path));
  }
}

fn model_line(column: &ast::Column) -> String {
  let (ty, override_type) = type_expr(column);
  let nullable = if column.nullable == Some(false) { "" } else { "?" };
  let mut attrs = column_attrs(column);
  if let Some(raw) = override_type {
    attrs.insert(0, format!("@type({})", render_string(&raw)));
  }
  let mut line = format!("{} {ty}{nullable}", name(&column.name));
  for attr in attrs {
    line.push(' ');
    line.push_str(&attr);
  }
  line
}

fn type_expr(column: &ast::Column) -> (String, Option<String>) {
  let mut base = column.ty.as_str();
  let mut arrays = 0usize;
  while let Some(stripped) = base.strip_suffix("[]") {
    base = stripped;
    arrays += 1;
  }
  match model::primitive_name(base) {
    Some(primitive) => {
      let mut expr = primitive.to_string();
      for _ in 0..arrays {
        expr.push_str("[]");
      }
      (expr, None)
    },
    None => ("String".to_string(), Some(column.ty.clone())),
  }
}

fn column_attrs(column: &ast::Column) -> Vec<String> {
  let mut attrs = Vec::new();
  match column.primary_key {
    Some(true) => attrs.push("@id".to_string()),
    Some(false) => attrs.push("@id(false)".to_string()),
    None => {},
  }
  match &column.identity {
    Some(ast::BoolOrIdentity::Bool(true)) => attrs.push("@identity".to_string()),
    Some(ast::BoolOrIdentity::Bool(false)) => attrs.push("@identity(false)".to_string()),
    Some(ast::BoolOrIdentity::Table(identity)) => {
      let mut args = Vec::new();
      if let Some(value) = identity.always {
        args.push(format!("always: {value}"));
      }
      if let Some(value) = identity.start {
        args.push(format!("start: {value}"));
      }
      if let Some(value) = identity.increment {
        args.push(format!("increment: {value}"));
      }
      if let Some(value) = identity.min_value {
        args.push(format!("min: {value}"));
      }
      if let Some(value) = identity.max_value {
        args.push(format!("max: {value}"));
      }
      if let Some(value) = identity.cache {
        args.push(format!("cache: {value}"));
      }
      if let Some(value) = identity.cycle {
        args.push(format!("cycle: {value}"));
      }
      attrs.push(format!("@identity({})", args.join(", ")));
    },
    None => {},
  }
  match &column.unique {
    Some(ast::BoolOrUnique::Bool(true)) => attrs.push("@unique".to_string()),
    Some(ast::BoolOrUnique::Bool(false)) => attrs.push("@unique(false)".to_string()),
    Some(ast::BoolOrUnique::Table(unique)) => {
      let mut args = Vec::new();
      if let Some(value) = &unique.name {
        args.push(format!("name: {}", render_string(value)));
      }
      if let Some(value) = unique.nulls_not_distinct {
        args.push(format!("nullsNotDistinct: {value}"));
      }
      attrs.push(format!("@unique({})", args.join(", ")));
    },
    None => {},
  }
  match &column.index {
    Some(ast::BoolOrIndex::Bool(true)) => attrs.push("@index".to_string()),
    Some(ast::BoolOrIndex::Bool(false)) => attrs.push("@index(false)".to_string()),
    Some(ast::BoolOrIndex::Table(index)) => {
      let mut args = Vec::new();
      if let Some(value) = &index.name {
        args.push(format!("name: {}", render_string(value)));
      }
      if let Some(value) = index.unique {
        args.push(format!("unique: {value}"));
      }
      if let Some(value) = &index.method {
        args.push(format!("method: {}", render_string(value)));
      }
      if let Some(include) = &index.include {
        args.push(format!("include: {}", render_string_array(include)));
      }
      if let Some(value) = &index.where_clause {
        args.push(format!("where: {}", render_string(value)));
      }
      attrs.push(format!("@index({})", args.join(", ")));
    },
    None => {},
  }
  match &column.references {
    Some(ast::StringOrReference::String(value)) => {
      attrs.push(format!("@references({})", render_string(value)));
    },
    Some(ast::StringOrReference::Table(reference)) => {
      let mut args = Vec::new();
      if let Some(value) = &reference.schema {
        args.push(format!("schema: {}", render_string(value)));
      }
      args.push(format!("table: {}", render_string(&reference.table)));
      if !reference.columns.is_empty() {
        args.push(format!("columns: {}", render_string_array(&reference.columns)));
      }
      if let Some(value) = &reference.column {
        args.push(format!("column: {}", render_string(value)));
      }
      if let Some(value) = &reference.on_delete {
        args.push(format!("onDelete: {}", render_string(value)));
      }
      if let Some(value) = &reference.on_update {
        args.push(format!("onUpdate: {}", render_string(value)));
      }
      if let Some(value) = &reference.match_type {
        args.push(format!("match: {}", render_string(value)));
      }
      attrs.push(format!("@references({})", args.join(", ")));
    },
    None => {},
  }
  match &column.check {
    Some(ast::CheckShorthand::String(value)) => {
      attrs.push(format!("@check({})", render_string(value)));
    },
    Some(ast::CheckShorthand::List(values)) => {
      attrs.push(format!("@check({})", render_string_array(values)));
    },
    Some(ast::CheckShorthand::Table(check)) => {
      let mut args = Vec::new();
      if let Some(value) = &check.name {
        args.push(format!("name: {}", render_string(value)));
      }
      args.push(format!("expr: {}", render_string(&check.expr)));
      if let Some(value) = check.no_inherit {
        args.push(format!("noInherit: {value}"));
      }
      if let Some(value) = check.not_valid {
        args.push(format!("notValid: {value}"));
      }
      attrs.push(format!("@check({})", args.join(", ")));
    },
    None => {},
  }
  if let Some(value) = &column.default {
    attrs.push(format!("@default({})", render_default(value)));
  }
  if let Some(value) = &column.collation {
    attrs.push(format!("@collation({})", render_string(value)));
  }
  if let Some(value) = &column.compression {
    attrs.push(format!("@compression({})", render_string(value)));
  }
  if let Some(value) = &column.storage {
    attrs.push(format!("@storage({})", render_string(value)));
  }
  if let Some(generated) = &column.generated {
    match generated.stored {
      Some(stored) => attrs.push(format!(
        "@generated(expr: {}, stored: {stored})",
        render_string(&generated.expr)
      )),
      None => attrs.push(format!("@generated({})", render_string(&generated.expr))),
    }
  }
  if let Some(value) = &column.using {
    attrs.push(format!("@using({})", render_string(value)));
  }
  if let Some(value) = &column.comment {
    attrs.push(format!("@comment({})", render_string(value)));
  }
  if let Some(value) = &column.was {
    attrs.push(format!("@was({})", render_string(value)));
  }
  attrs
}

fn render_default(value: &ast::DefaultValue) -> String {
  match value {
    ast::DefaultValue::Bool(value) => value.to_string(),
    ast::DefaultValue::Integer(value) => value.to_string(),
    ast::DefaultValue::Float(value) => value.to_string(),
    ast::DefaultValue::String(value) => render_string(value),
    ast::DefaultValue::Array(values) => {
      let items = values.iter().map(render_default).collect::<Vec<_>>();
      format!("[{}]", items.join(", "))
    },
    ast::DefaultValue::Expr(expr) => render_expr(&expr.expr),
  }
}

/// Render an expression as bare zero-argument call sugar when possible.
/// `expr()` itself is excluded because that spelling is the string-form marker.
fn render_expr(expr: &str) -> String {
  match zero_arg_function(expr) {
    Some(name) => format!("{name}()"),
    None => format!("expr({})", render_string(expr)),
  }
}

fn zero_arg_function(expr: &str) -> Option<&str> {
  let name = expr.strip_suffix("()")?;
  // These spellings take the boolean/string-marker branches before the call
  // branch in the parser, so emitting them as sugar would not round-trip.
  if matches!(name, "expr" | "true" | "false") {
    return None;
  }
  let mut chars = name.chars();
  let first = chars.next()?;
  if !(first.is_ascii_alphabetic() || first == '_') {
    return None;
  }
  if !chars.all(|ch| ch.is_ascii_alphanumeric() || ch == '_') {
    return None;
  }
  Some(name)
}

fn model_attrs(table: &ast::Table) -> Vec<String> {
  let mut attrs = Vec::new();
  if let Some(schema) = &table.schema {
    attrs.push(format!("@@schema({})", render_string(schema)));
  }
  if let Some(comment) = &table.comment {
    attrs.push(format!("@@comment({})", render_string(comment)));
  }
  if let Some(columns) = &table.primary_key {
    attrs.push(format!("@@primaryKey({})", render_string_array(columns)));
  }
  if let Some(partition) = &table.partition_by {
    attrs.push(format!(
      "@@partitionBy({}, {})",
      render_string(&partition.strategy),
      render_string_array(&partition.columns)
    ));
  }
  for partition in &table.partition {
    attrs.push(partition_line(partition));
  }
  for constraint in &table.constraint {
    attrs.push(constraint_line(constraint));
  }
  for index in &table.index {
    attrs.push(index_line(index));
  }
  if !table.inherits.is_empty() {
    attrs.push(format!("@@inherits({})", render_string_array(&table.inherits)));
  }
  if let Some(value) = table.row_level_security {
    attrs.push(format!("@@rowLevelSecurity({value})"));
  }
  if let Some(value) = table.force_row_level_security {
    attrs.push(format!("@@forceRowLevelSecurity({value})"));
  }
  if let Some(value) = table.unlogged {
    attrs.push(format!("@@unlogged({value})"));
  }
  if let Some(value) = &table.replica_identity {
    attrs.push(format!("@@replicaIdentity({})", render_string(value)));
  }
  if let Some(value) = &table.tablespace {
    attrs.push(format!("@@tablespace({})", render_string(value)));
  }
  if let Some(value) = &table.access_method {
    attrs.push(format!("@@accessMethod({})", render_string(value)));
  }
  if !table.options.is_empty() {
    attrs.push(format!("@@options({})", render_scalar_map(&table.options)));
  }
  if let Some(value) = &table.was {
    attrs.push(format!("@@was({})", render_string(value)));
  }
  attrs
}

fn partition_line(partition: &ast::Partition) -> String {
  let mut args = vec![render_string(&partition.name)];
  let bound = &partition.bound;
  if let Some(value) = &bound.from {
    args.push(format!("from: {}", render_scalar(value)));
  }
  if let Some(value) = &bound.to {
    args.push(format!("to: {}", render_scalar(value)));
  }
  if let Some(value) = bound.min {
    args.push(format!("min: {value}"));
  }
  if let Some(value) = bound.max {
    args.push(format!("max: {value}"));
  }
  if let Some(value) = bound.default {
    args.push(format!("default: {value}"));
  }
  if !bound.values.is_empty() {
    let values = bound.values.iter().map(render_scalar).collect::<Vec<_>>();
    args.push(format!("values: [{}]", values.join(", ")));
  }
  if let Some(value) = bound.modulus {
    args.push(format!("modulus: {value}"));
  }
  if let Some(value) = bound.remainder {
    args.push(format!("remainder: {value}"));
  }
  format!("@@partition({})", args.join(", "))
}

fn constraint_line(constraint: &ast::Constraint) -> String {
  match constraint.kind {
    ast::ConstraintType::PrimaryKey => {
      let mut args = vec![render_string_array(&constraint.columns)];
      if let Some(name) = &constraint.name {
        args.push(format!("name: {}", render_string(name)));
      }
      format!("@@primaryKey({})", args.join(", "))
    },
    ast::ConstraintType::Unique => {
      let mut args = vec![render_string_array(&constraint.columns)];
      push_named(&mut args, "name", constraint.name.as_deref(), render_string);
      push_bool(&mut args, "nullsNotDistinct", constraint.nulls_not_distinct);
      push_bool(&mut args, "notValid", constraint.not_valid);
      push_bool(&mut args, "noInherit", constraint.no_inherit);
      format!("@@unique({})", args.join(", "))
    },
    ast::ConstraintType::Check => {
      let mut args = vec![render_string(constraint.expr.as_deref().unwrap_or_default())];
      push_named(&mut args, "name", constraint.name.as_deref(), render_string);
      push_bool(&mut args, "notValid", constraint.not_valid);
      push_bool(&mut args, "noInherit", constraint.no_inherit);
      format!("@@check({})", args.join(", "))
    },
    ast::ConstraintType::ForeignKey => {
      let mut args = vec![render_string_array(&constraint.columns)];
      let reference = constraint.references.as_ref();
      let table = reference
        .map(|reference| reference.table.as_str())
        .unwrap_or_default();
      let mut target = reference
        .map(|reference| reference.columns.clone())
        .unwrap_or_default();
      if target.is_empty() {
        if let Some(column) = reference.and_then(|reference| reference.column.clone()) {
          target.push(column);
        }
      }
      args.push(format!("table: {}", render_string(table)));
      if !target.is_empty() {
        args.push(format!("targetColumns: {}", render_string_array(&target)));
      }
      if let Some(schema) = reference.and_then(|reference| reference.schema.as_deref()) {
        args.push(format!("schema: {}", render_string(schema)));
      }
      push_named(&mut args, "name", constraint.name.as_deref(), render_string);
      let on_delete = constraint
        .on_delete
        .as_deref()
        .or_else(|| reference.and_then(|reference| reference.on_delete.as_deref()));
      push_named(&mut args, "onDelete", on_delete, render_string);
      let on_update = constraint
        .on_update
        .as_deref()
        .or_else(|| reference.and_then(|reference| reference.on_update.as_deref()));
      push_named(&mut args, "onUpdate", on_update, render_string);
      let match_type = constraint
        .match_type
        .as_deref()
        .or_else(|| reference.and_then(|reference| reference.match_type.as_deref()));
      push_named(&mut args, "match", match_type, render_string);
      push_bool(&mut args, "deferrable", constraint.deferrable);
      push_bool(&mut args, "initiallyDeferred", constraint.initially_deferred);
      push_bool(&mut args, "notValid", constraint.not_valid);
      format!("@@foreignKey({})", args.join(", "))
    },
    ast::ConstraintType::Exclude => {
      let elements = constraint
        .elements
        .iter()
        .map(|element| {
          let mut fields = Vec::new();
          if let Some(column) = &element.column {
            fields.push(format!("column = {}", render_string(column)));
          }
          if let Some(expr) = &element.expr {
            fields.push(format!("expr = {}", render_string(expr)));
          }
          fields.push(format!("operator = {}", render_string(&element.operator)));
          if let Some(opclass) = &element.opclass {
            fields.push(format!("opclass = {}", render_string(opclass)));
          }
          format!("{{ {} }}", fields.join(", "))
        })
        .collect::<Vec<_>>();
      let mut args = vec![format!("[{}]", elements.join(", "))];
      push_named(&mut args, "method", constraint.method.as_deref(), render_string);
      push_named(
        &mut args,
        "where",
        constraint.where_clause.as_deref(),
        render_string,
      );
      push_named(&mut args, "name", constraint.name.as_deref(), render_string);
      push_bool(&mut args, "deferrable", constraint.deferrable);
      push_bool(&mut args, "initiallyDeferred", constraint.initially_deferred);
      push_bool(&mut args, "notValid", constraint.not_valid);
      format!("@@exclude({})", args.join(", "))
    },
  }
}

fn index_line(index: &ast::Index) -> String {
  let elements = index
    .columns
    .iter()
    .map(|column| match column {
      ast::IndexColumn::String(value) => render_string(value),
      ast::IndexColumn::Table(spec) => {
        let mut fields = Vec::new();
        if let Some(column) = &spec.column {
          fields.push(format!("column = {}", render_string(column)));
        }
        if let Some(expr) = &spec.expr {
          fields.push(format!("expr = {}", render_string(expr)));
        }
        if let Some(order) = &spec.order {
          fields.push(format!("order = {}", render_string(order)));
        }
        if let Some(nulls) = &spec.nulls {
          fields.push(format!("nulls = {}", render_string(nulls)));
        }
        if let Some(opclass) = &spec.opclass {
          fields.push(format!("opclass = {}", render_string(opclass)));
        }
        if let Some(collation) = &spec.collation {
          fields.push(format!("collation = {}", render_string(collation)));
        }
        format!("{{ {} }}", fields.join(", "))
      },
    })
    .collect::<Vec<_>>();
  let mut args = vec![format!("[{}]", elements.join(", "))];
  push_named(&mut args, "name", index.name.as_deref(), render_string);
  push_named(&mut args, "method", index.method.as_deref(), render_string);
  push_bool(&mut args, "unique", index.unique);
  if !index.include.is_empty() {
    args.push(format!("include: {}", render_string_array(&index.include)));
  }
  push_named(&mut args, "where", index.where_clause.as_deref(), render_string);
  if !index.with.is_empty() {
    args.push(format!("with: {}", render_scalar_map(&index.with)));
  }
  push_named(
    &mut args,
    "tablespace",
    index.tablespace.as_deref(),
    render_string,
  );
  push_bool(&mut args, "concurrent", index.concurrent);
  push_bool(&mut args, "nullsNotDistinct", index.nulls_not_distinct);
  format!("@@index({})", args.join(", "))
}

fn push_named(args: &mut Vec<String>, name: &str, value: Option<&str>, render: impl Fn(&str) -> String) {
  if let Some(value) = value {
    args.push(format!("{name}: {}", render(value)));
  }
}

fn push_bool(args: &mut Vec<String>, name: &str, value: Option<bool>) {
  if let Some(value) = value {
    args.push(format!("{name}: {value}"));
  }
}

fn render_scalar_map(map: &std::collections::BTreeMap<String, ast::Scalar>) -> String {
  let entries = map
    .iter()
    .map(|(key, value)| format!("{} = {}", object_key(key), render_scalar(value)))
    .collect::<Vec<_>>();
  format!("{{ {} }}", entries.join(", "))
}

fn render_scalar(value: &ast::Scalar) -> String {
  match value {
    ast::Scalar::Bool(value) => value.to_string(),
    ast::Scalar::Integer(value) => value.to_string(),
    ast::Scalar::Float(value) => value.to_string(),
    ast::Scalar::String(value) => render_string(value),
  }
}

fn emit_generic(
  out: &mut Out,
  comments: &mut Comments,
  kind: &str,
  index: usize,
  header_name: Option<&str>,
  value: Json,
) {
  let path = format!("top/{kind}/{index}");
  emit_before(out, comments, &path, 0);
  let mut fields = match value {
    Json::Object(map) => map,
    _ => serde_json::Map::new(),
  };
  if header_name.is_some() {
    fields.remove("name");
  }
  let entries = ordered_fields(fields);
  let label = header_name.map(name);
  match (label, entries.is_empty()) {
    (Some(label), true) => {
      out.line(0, &format!("{kind} {label}"), trailing(comments, &path));
    },
    (Some(label), false) => {
      out.line(0, &format!("{kind} {label} {{"), None);
      emit_fields(out, comments, &path, &entries);
      out.line(0, "}", trailing(comments, &path));
    },
    (None, true) => {
      out.line(0, &format!("{kind} {{"), None);
      out.line(0, "}", trailing(comments, &path));
    },
    (None, false) => {
      out.line(0, &format!("{kind} {{"), None);
      emit_fields(out, comments, &path, &entries);
      out.line(0, "}", trailing(comments, &path));
    },
  }
}

fn ordered_fields(map: serde_json::Map<String, Json>) -> Vec<(String, Json)> {
  let mut entries = map
    .into_iter()
    .filter(|(key, value)| emit_field(key, value))
    .collect::<Vec<_>>();
  entries.sort_by_key(|(key, _)| {
    let rank = FIELD_ORDER
      .iter()
      .position(|candidate| candidate == key)
      .unwrap_or(FIELD_ORDER.len());
    (rank, key.clone())
  });
  entries
}

fn emit_field(key: &str, value: &Json) -> bool {
  match value {
    Json::Null => false,
    Json::Array(values) => !values.is_empty(),
    Json::Object(map) => !map.is_empty(),
    Json::Bool(false) if key == "create_default_schema" => false,
    _ => true,
  }
}

fn emit_fields(out: &mut Out, comments: &mut Comments, path: &str, entries: &[(String, Json)]) {
  for (key, value) in entries {
    let field_path = format!("{path}/field/{key}");
    emit_before(out, comments, &field_path, 2);
    let rendered = render_value(value, 1);
    let mut lines = rendered.lines().peekable();
    let mut trailing_text = trailing(comments, &field_path);
    let first = lines.next().unwrap_or_default();
    let first_trailing = if lines.peek().is_none() {
      trailing_text.take()
    } else {
      None
    };
    out.line(2, &format!("{} = {first}", object_key(key)), first_trailing);
    while let Some(line) = lines.next() {
      let trailing_text = if lines.peek().is_none() {
        trailing_text.take()
      } else {
        None
      };
      out.line(0, line, trailing_text);
    }
  }
}

fn emit_before(out: &mut Out, comments: &mut Comments, path: &str, indent: usize) {
  for text in comments.take_before(path) {
    for line in text.lines() {
      out.line(indent, line.trim_end(), None);
    }
  }
}

fn trailing(comments: &mut Comments, path: &str) -> Option<String> {
  let items = comments.take_trailing(path);
  if items.is_empty() {
    None
  } else {
    Some(items.join(" "))
  }
}

fn render_value(value: &Json, indent: usize) -> String {
  match value {
    Json::Null => "null".to_string(),
    Json::Bool(value) => value.to_string(),
    Json::Number(value) => value.to_string(),
    Json::String(value) => render_string(value),
    Json::Array(values) => {
      if values.is_empty() {
        return "[]".to_string();
      }
      if values.iter().all(simple) {
        let items = values
          .iter()
          .map(|value| render_value(value, indent + 1))
          .collect::<Vec<_>>();
        return format!("[{}]", items.join(", "));
      }
      let pad = " ".repeat((indent + 1) * 2);
      let close = " ".repeat(indent * 2);
      let items = values
        .iter()
        .map(|value| format!("{pad}{}", render_value(value, indent + 1)))
        .collect::<Vec<_>>();
      format!("[\n{},\n{close}]", items.join(",\n"))
    },
    Json::Object(map) => {
      if map.is_empty() {
        return "{}".to_string();
      }
      if map.len() == 1 {
        if let Some(Json::String(expr)) = map.get("expr") {
          return render_expr(expr);
        }
      }
      let entries = ordered_fields(map.clone());
      if entries.iter().all(|(_, value)| simple(value)) {
        let items = entries
          .iter()
          .map(|(key, value)| format!("{} = {}", object_key(key), render_value(value, indent + 1)))
          .collect::<Vec<_>>();
        return format!("{{ {} }}", items.join(", "));
      }
      let pad = " ".repeat((indent + 1) * 2);
      let close = " ".repeat(indent * 2);
      let items = entries
        .iter()
        .map(|(key, value)| format!("{pad}{} = {}", object_key(key), render_value(value, indent + 1)))
        .collect::<Vec<_>>();
      format!("{{\n{},\n{close}}}", items.join(",\n"))
    },
  }
}

fn simple(value: &Json) -> bool {
  match value {
    Json::Null | Json::Bool(_) | Json::Number(_) => true,
    Json::String(value) => !value.contains('\n'),
    _ => false,
  }
}

fn render_string(value: &str) -> String {
  if value.contains('\n') && !value.contains("\"\"\"") {
    return format!("\"\"\"{value}\"\"\"");
  }
  let mut out = String::with_capacity(value.len() + 2);
  out.push('"');
  for ch in value.chars() {
    match ch {
      '\\' => out.push_str("\\\\"),
      '"' => out.push_str("\\\""),
      '\n' => out.push_str("\\n"),
      '\r' => out.push_str("\\r"),
      '\t' => out.push_str("\\t"),
      '\0' => out.push_str("\\0"),
      other => out.push(other),
    }
  }
  out.push('"');
  out
}

fn render_string_array(values: &[String]) -> String {
  let items = values
    .iter()
    .map(|value| render_string(value))
    .collect::<Vec<_>>();
  format!("[{}]", items.join(", "))
}

fn name(value: &str) -> String {
  if is_ident(value) {
    value.to_string()
  } else {
    render_string(value)
  }
}

fn object_key(value: &str) -> String {
  name(value)
}

fn is_ident(value: &str) -> bool {
  let mut chars = value.chars();
  match chars.next() {
    Some(first) if first.is_ascii_alphabetic() || first == '_' => {},
    _ => return false,
  }
  chars.all(|ch| ch.is_ascii_alphanumeric() || ch == '_')
}

#[derive(Default)]
struct Out {
  lines: Vec<String>,
}

impl Out {
  fn line(&mut self, indent: usize, text: &str, trailing: Option<String>) {
    let mut line = " ".repeat(indent);
    line.push_str(text);
    if let Some(trailing) = trailing {
      line.push(' ');
      line.push_str(&trailing);
    }
    self.lines.push(line);
  }

  fn blank(&mut self) {
    if self.lines.last().is_some_and(|line| !line.is_empty()) {
      self.lines.push(String::new());
    }
  }

  fn finish(mut self) -> String {
    while self.lines.last().is_some_and(|line| line.is_empty()) {
      self.lines.pop();
    }
    let mut text = self.lines.join("\n");
    text.push('\n');
    text
  }
}

#[cfg(test)]
mod tests {
  use std::path::Path;

  use super::*;

  #[test]
  fn formatting_is_idempotent_and_preserves_comments() {
    let raw = "\
version 1
// project note
project {
  dialect = \"postgres\"
}

// user entity
model User {
  // primary key
  id BigInt @id @identity // trailing
  email String? @unique
}
";
    let first = format_str(raw, Path::new("schema.midas")).expect("format");
    let second = format_str(&first, Path::new("schema.midas")).expect("format again");
    assert_eq!(first, second);
    assert!(first.contains("// project note"), "{first}");
    assert!(first.contains("// user entity"), "{first}");
    assert!(first.contains("// primary key"), "{first}");
    assert!(first.contains("// trailing"), "{first}");
    assert!(first.ends_with('\n'));
    assert!(!first.contains('\r'));
  }

  #[test]
  fn unknown_fields_report_positions() {
    let raw = "version 1\n\ndomain email {\n  type = \"text\"\n  bogus = true\n}\n";
    let error = format_str(raw, Path::new("schema.midas")).expect_err("unknown field");
    let message = error.to_string();
    assert!(message.contains("bogus"), "{message}");
    assert!(message.contains("schema.midas:5:"), "{message}");
  }
}
