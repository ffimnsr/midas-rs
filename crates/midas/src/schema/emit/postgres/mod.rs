//! Postgres DDL emission for create-from-empty plans.
//!
//! Statements are grouped by object kind in submodules; helpers here keep
//! quoting and statement separation consistent across all emitters.

mod routines;
mod security;
pub(super) mod tables;
mod types;

use crate::sequel::dialect::{
  quote_ident_with,
  quote_literal_with,
};

use crate::schema::ir;

use self::routines::{
  emit_functions,
  emit_policies,
  emit_procedures,
  emit_triggers,
  emit_views,
};
use self::security::{
  emit_default_privileges,
  emit_grants,
  emit_publications,
  emit_roles,
  emit_statistics,
  emit_subscriptions,
};
use self::tables::emit_tables;

pub(super) use self::tables::{
  column_sql,
  constraint_sql,
  emit_index,
  emit_partition,
};
use self::types::{
  emit_collations,
  emit_composites,
  emit_domains,
  emit_enums,
  emit_extensions,
  emit_ranges,
  emit_schemas,
  emit_sequences,
};

pub fn create_from_empty(schema: &ir::Schema) -> String {
  let mut out = String::new();
  if schema.requires_no_transaction()
    || schema
      .tables
      .values()
      .any(|table| table.indexes.iter().any(|index| index.concurrent))
    || schema
      .views
      .values()
      .any(|view| view.indexes.iter().any(|index| index.concurrent))
  {
    out.push_str("-- midas:no-transaction\n");
  }

  emit_schemas(&mut out, schema);
  emit_roles(&mut out, schema);
  emit_extensions(&mut out, schema);
  emit_collations(&mut out, schema);
  emit_enums(&mut out, schema);
  emit_domains(&mut out, schema);
  emit_composites(&mut out, schema);
  emit_ranges(&mut out, schema);
  emit_sequences(&mut out, schema);
  emit_tables(&mut out, schema);
  emit_views(&mut out, schema);
  emit_functions(&mut out, schema);
  emit_procedures(&mut out, schema);
  emit_triggers(&mut out, schema);
  emit_policies(&mut out, schema);
  emit_grants(&mut out, schema);
  emit_default_privileges(&mut out, schema);
  emit_publications(&mut out, schema);
  emit_statistics(&mut out, schema);
  emit_subscriptions(&mut out, schema);
  emit_raw(&mut out, schema);

  out
}

fn emit_raw(out: &mut String, schema: &ir::Schema) {
  let mut blocks = schema.raw.iter().collect::<Vec<_>>();
  blocks.sort_by_key(|raw| (raw.order.unwrap_or(0), raw.name.clone()));
  for raw in blocks {
    push(out, raw.up.0.trim_end());
  }
}

pub(crate) fn options_sql(options: &std::collections::BTreeMap<String, ir::Scalar>) -> String {
  options
    .iter()
    .map(|(key, value)| format!("{} = {}", q_ident(key), value.to_sql()))
    .collect::<Vec<_>>()
    .join(", ")
}

pub(crate) fn quote_object(raw: &str) -> String {
  let parts = raw.split_whitespace().collect::<Vec<_>>();
  match parts.as_slice() {
    [kind, name] if matches!(*kind, "schema" | "database") => {
      format!("{kind} {}", q_ident(name))
    },
    [kind, name] if matches!(*kind, "table" | "sequence" | "type" | "domain") => {
      let name = ir::QualifiedName::parse(name).unwrap_or_else(|_| ir::QualifiedName::new(None, *name));
      format!("{kind} {}", name.to_sql())
    },
    ["all", "tables", "in", "schema", name] => {
      format!("all tables in schema {}", q_ident(name))
    },
    ["all", "sequences", "in", "schema", name] => {
      format!("all sequences in schema {}", q_ident(name))
    },
    [kind, signature] if matches!(*kind, "function" | "procedure" | "routine") => {
      if let Some(open) = signature.find('(') {
        let name = &signature[..open];
        let args = &signature[open..];
        let name = ir::QualifiedName::parse(name).unwrap_or_else(|_| ir::QualifiedName::new(None, name));
        format!("{kind} {}{args}", name.to_sql())
      } else {
        raw.to_string()
      }
    },
    _ => raw.to_string(),
  }
}

pub(crate) fn comment(out: &mut String, kind: &str, target: &str, comment: Option<&str>) {
  if let Some(comment) = comment {
    push(
      out,
      &format!("comment on {kind} {target} is {};", q_literal(comment)),
    );
  }
}

pub(crate) fn dollar_quote(body: &str) -> String {
  let mut tag = "$$".to_string();
  if body.contains("$$") {
    for index in 0.. {
      let candidate = format!("$midas{index}$");
      if !body.contains(&candidate) {
        tag = candidate;
        break;
      }
    }
  }
  format!("{tag}{body}{tag}")
}

pub(crate) fn push(out: &mut String, statement: &str) {
  out.push_str(statement);
  if !statement.ends_with('\n') {
    out.push('\n');
  }
  out.push('\n');
}

pub(crate) fn q_ident(ident: &str) -> String {
  quote_ident_with(ident, '"')
}

pub(crate) fn q_literal(value: &str) -> String {
  quote_literal_with(value, '\'')
}

#[cfg(test)]
mod tests;
