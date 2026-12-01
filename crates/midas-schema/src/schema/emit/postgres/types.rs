//! Schema, extension, and type emitters.

use super::{
  comment,
  push,
  q_ident,
  q_literal,
};
use crate::schema::ir;

pub(super) fn emit_schemas(out: &mut String, schema: &ir::Schema) {
  let mut emitted = std::collections::BTreeSet::new();
  if schema.project.create_default_schema {
    emitted.insert(schema.project.default_schema.clone());
  }
  for definition in schema.schemas.values() {
    emitted.insert(definition.name.clone());
    let mut statement = format!("create schema if not exists {}", q_ident(&definition.name));
    if let Some(authorization) = &definition.authorization {
      statement.push_str(&format!(" authorization {}", q_ident(authorization)));
    }
    statement.push(';');
    push(out, &statement);
    comment(
      out,
      "schema",
      &q_ident(&definition.name),
      definition.comment.as_deref(),
    );
  }
  for name in emitted {
    if schema.schemas.contains_key(&name) {
      continue;
    }
    push(out, &format!("create schema if not exists {};", q_ident(&name)));
  }
}

pub(super) fn emit_extensions(out: &mut String, schema: &ir::Schema) {
  for extension in schema.extensions.values() {
    let mut statement = format!("create extension if not exists {}", q_ident(&extension.name));
    if let Some(schema_name) = &extension.schema {
      statement.push_str(&format!(" with schema {}", q_ident(schema_name)));
    }
    if let Some(version) = &extension.version {
      statement.push_str(&format!(" version {}", q_literal(version)));
    }
    statement.push(';');
    push(out, &statement);
    comment(
      out,
      "extension",
      &q_ident(&extension.name),
      extension.comment.as_deref(),
    );
  }
}

pub(super) fn emit_collations(out: &mut String, schema: &ir::Schema) {
  for collation in schema.collations.values() {
    let mut statement = format!(
      "create collation {} (locale = {}",
      collation.name.to_sql(),
      q_literal(&collation.locale)
    );
    if let Some(provider) = &collation.provider {
      statement.push_str(&format!(", provider = {provider}"));
    }
    statement.push_str(&format!(", deterministic = {}", collation.deterministic));
    statement.push_str(");");
    push(out, &statement);
    comment(
      out,
      "collation",
      &collation.name.to_sql(),
      collation.comment.as_deref(),
    );
  }
}

pub(super) fn emit_enums(out: &mut String, schema: &ir::Schema) {
  for enumeration in schema.enums.values() {
    let values = enumeration
      .values
      .iter()
      .map(|value| q_literal(value))
      .collect::<Vec<_>>()
      .join(", ");
    push(
      out,
      &format!("create type {} as enum ({values});", enumeration.name.to_sql()),
    );
    comment(
      out,
      "type",
      &enumeration.name.to_sql(),
      enumeration.comment.as_deref(),
    );
  }
}

pub(super) fn emit_domains(out: &mut String, schema: &ir::Schema) {
  for domain in schema.domains.values() {
    let mut statement = format!("create domain {} as {}", domain.name.to_sql(), domain.ty.to_sql());
    if let Some(collation) = &domain.collation {
      statement.push_str(&format!(" collate {}", collation.to_sql()));
    }
    if domain.not_null {
      statement.push_str(" not null");
    }
    if let Some(default) = &domain.default {
      statement.push_str(&format!(" default {}", default.to_sql()));
    }
    for constraint in &domain.constraints {
      statement.push_str(" constraint ");
      if let Some(name) = &constraint.name {
        statement.push_str(&q_ident(name));
        statement.push(' ');
      }
      statement.push_str(&format!("check ({})", constraint.expr.0));
    }
    statement.push(';');
    push(out, &statement);
    comment(out, "domain", &domain.name.to_sql(), domain.comment.as_deref());
  }
}

pub(super) fn emit_composites(out: &mut String, schema: &ir::Schema) {
  for composite in schema.composites.values() {
    push(
      out,
      &format!(
        "create type {} as ({});",
        composite.name.to_sql(),
        composite
          .fields
          .iter()
          .map(|field| {
            let mut text = format!("{} {}", q_ident(&field.name), field.ty.to_sql());
            if let Some(collation) = &field.collation {
              text.push_str(&format!(" collate {}", collation.to_sql()));
            }
            text
          })
          .collect::<Vec<_>>()
          .join(", ")
      ),
    );
    comment(
      out,
      "type",
      &composite.name.to_sql(),
      composite.comment.as_deref(),
    );
  }
}

pub(super) fn emit_ranges(out: &mut String, schema: &ir::Schema) {
  for range in schema.ranges.values() {
    let mut parts = vec![format!("subtype = {}", range.subtype.to_sql())];
    if let Some(opclass) = &range.subtype_opclass {
      parts.push(format!("subtype_opclass = {opclass}"));
    }
    if let Some(collation) = &range.collation {
      parts.push(format!("collation = {}", collation.to_sql()));
    }
    if let Some(canonical) = &range.canonical {
      parts.push(format!("canonical = {}", canonical.to_sql()));
    }
    if let Some(diff) = &range.subtype_diff {
      parts.push(format!("subtype_diff = {}", diff.to_sql()));
    }
    if let Some(name) = &range.multirange_type_name {
      parts.push(format!("multirange_type_name = {}", name.to_sql()));
    }
    push(
      out,
      &format!(
        "create type {} as range ({});",
        range.name.to_sql(),
        parts.join(", ")
      ),
    );
    comment(out, "type", &range.name.to_sql(), range.comment.as_deref());
  }
}

pub(super) fn emit_sequences(out: &mut String, schema: &ir::Schema) {
  for sequence in schema.sequences.values() {
    let mut statement = format!("create sequence {}", sequence.name.to_sql());
    if let Some(start) = sequence.start {
      statement.push_str(&format!(" start with {start}"));
    }
    if let Some(increment) = sequence.increment {
      statement.push_str(&format!(" increment by {increment}"));
    }
    if let Some(min) = sequence.min_value {
      statement.push_str(&format!(" minvalue {min}"));
    }
    if let Some(max) = sequence.max_value {
      statement.push_str(&format!(" maxvalue {max}"));
    }
    if let Some(cache) = sequence.cache {
      statement.push_str(&format!(" cache {cache}"));
    }
    if sequence.cycle {
      statement.push_str(" cycle");
    }
    statement.push(';');
    push(out, &statement);
    if let Some(owned) = &sequence.owned_by {
      push(
        out,
        &format!(
          "alter sequence {} owned by {}.{};",
          sequence.name.to_sql(),
          owned.table.to_sql(),
          q_ident(&owned.column)
        ),
      );
    }
    comment(
      out,
      "sequence",
      &sequence.name.to_sql(),
      sequence.comment.as_deref(),
    );
  }
}
