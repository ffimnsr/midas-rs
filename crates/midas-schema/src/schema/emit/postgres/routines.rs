//! View, function, trigger, and policy emitters.

use super::tables::emit_index;
use super::{
  comment,
  dollar_quote,
  options_sql,
  push,
  q_ident,
  q_literal,
};
use crate::schema::ir;
use crate::schema::types::PgType;

pub(super) fn emit_views(out: &mut String, schema: &ir::Schema) {
  for view in schema.views.values() {
    let mut text = String::from("create ");
    if view.materialized {
      text.push_str("materialized ");
    }
    text.push_str(&format!("view {}", view.name.to_sql()));
    if !view.options.is_empty() {
      text.push_str(&format!(" with ({})", options_sql(&view.options)));
    }
    text.push_str(&format!(" as {}", view.definition.0));
    if !view.materialized {
      if let Some(check_option) = &view.check_option {
        if check_option != "none" {
          text.push_str(&format!(" with {check_option} check option"));
        }
      }
    }
    if view.materialized {
      text.push_str(if view.with_data {
        " with data"
      } else {
        " with no data"
      });
    }
    text.push(';');
    push(out, &text);
    for index in &view.indexes {
      emit_index(out, index);
    }
    comment(
      out,
      if view.materialized {
        "materialized view"
      } else {
        "view"
      },
      &view.name.to_sql(),
      view.comment.as_deref(),
    );
  }
}

pub(super) fn emit_functions(out: &mut String, schema: &ir::Schema) {
  for function in schema.functions.values() {
    let mut text = format!(
      "create or replace function {}({}) returns {} language {}",
      function.key.name.to_sql(),
      function
        .args
        .iter()
        .map(argument_sql)
        .collect::<Vec<_>>()
        .join(", "),
      function
        .returns
        .as_ref()
        .map(PgType::to_sql)
        .unwrap_or_else(|| "void".to_string()),
      function.language
    );
    if let Some(volatility) = &function.volatility {
      text.push(' ');
      text.push_str(volatility);
    }
    if function.strict {
      text.push_str(" strict");
    }
    if function.leakproof {
      text.push_str(" leakproof");
    }
    if let Some(security) = &function.security {
      text.push_str(&format!(" security {security}"));
    }
    if let Some(parallel) = &function.parallel {
      text.push_str(&format!(" parallel {parallel}"));
    }
    if let Some(cost) = function.cost {
      text.push_str(&format!(" cost {cost}"));
    }
    if let Some(rows) = function.rows {
      text.push_str(&format!(" rows {rows}"));
    }
    for setting in &function.set {
      text.push_str(&format!(" set {setting}"));
    }
    text.push_str(" as ");
    text.push_str(&dollar_quote(&function.body.0));
    text.push(';');
    push(out, &text);
    comment(
      out,
      "function",
      &function.key.to_string(),
      function.comment.as_deref(),
    );
  }
}

pub(super) fn emit_procedures(out: &mut String, schema: &ir::Schema) {
  for procedure in schema.procedures.values() {
    let mut text = format!(
      "create or replace procedure {}({}) language {}",
      procedure.key.name.to_sql(),
      procedure
        .args
        .iter()
        .map(argument_sql)
        .collect::<Vec<_>>()
        .join(", "),
      procedure.language
    );
    if procedure.strict {
      text.push_str(" strict");
    }
    if procedure.leakproof {
      text.push_str(" leakproof");
    }
    if let Some(security) = &procedure.security {
      text.push_str(&format!(" security {security}"));
    }
    if let Some(parallel) = &procedure.parallel {
      text.push_str(&format!(" parallel {parallel}"));
    }
    if let Some(cost) = procedure.cost {
      text.push_str(&format!(" cost {cost}"));
    }
    for setting in &procedure.set {
      text.push_str(&format!(" set {setting}"));
    }
    text.push_str(" as ");
    text.push_str(&dollar_quote(&procedure.body.0));
    text.push(';');
    push(out, &text);
    comment(
      out,
      "procedure",
      &procedure.key.to_string(),
      procedure.comment.as_deref(),
    );
  }
}

fn argument_sql(argument: &ir::FunctionArg) -> String {
  let mut text = String::new();
  if let Some(mode) = &argument.mode {
    text.push_str(mode);
    text.push(' ');
  }
  if let Some(name) = &argument.name {
    text.push_str(&q_ident(name));
    text.push(' ');
  }
  text.push_str(&argument.ty.to_sql());
  if let Some(default) = &argument.default {
    text.push_str(&format!(" default {}", default.to_sql()));
  }
  text
}

pub(super) fn emit_triggers(out: &mut String, schema: &ir::Schema) {
  for trigger in schema.triggers.values() {
    let mut text = String::from("create ");
    if trigger.constraint.is_some() {
      text.push_str("constraint ");
    }
    text.push_str(&format!(
      "trigger {} {} {} on {}",
      q_ident(&trigger.name.name),
      trigger.timing,
      trigger.events.join(" or "),
      trigger.table.to_sql()
    ));
    if let Some(constraint) = &trigger.constraint {
      if constraint.deferrable {
        text.push_str(" deferrable");
      }
      if constraint.initially_deferred {
        text.push_str(" initially deferred");
      }
    }
    if let Some(referencing) = &trigger.referencing {
      if let Some(old) = &referencing.old_table {
        text.push_str(&format!(" referencing old table as {}", q_ident(old)));
      }
      if let Some(new) = &referencing.new_table {
        text.push_str(&format!(" new table as {}", q_ident(new)));
      }
    }
    text.push_str(&format!(" for each {}", trigger.for_each));
    if let Some(when) = &trigger.when_clause {
      text.push_str(&format!(" when ({})", when.0));
    }
    text.push_str(&format!(
      " execute function {}({})",
      trigger.execute.function.to_sql(),
      trigger
        .execute
        .args
        .iter()
        .map(|arg| q_literal(arg))
        .collect::<Vec<_>>()
        .join(", ")
    ));
    text.push(';');
    push(out, &text);
    comment(
      out,
      "trigger",
      &format!("{} on {}", q_ident(&trigger.name.name), trigger.table.to_sql()),
      trigger.comment.as_deref(),
    );
  }
}

pub(super) fn emit_policies(out: &mut String, schema: &ir::Schema) {
  for policy in schema.policies.values() {
    let mut text = format!(
      "create policy {} on {} as {} for {}",
      q_ident(&policy.name.name),
      policy.table.to_sql(),
      if policy.permissive {
        "permissive"
      } else {
        "restrictive"
      },
      policy.command
    );
    text.push_str(&format!(
      " to {}",
      policy
        .roles
        .iter()
        .map(|role| q_ident(role))
        .collect::<Vec<_>>()
        .join(", ")
    ));
    if let Some(using) = &policy.using {
      text.push_str(&format!(" using ({})", using.0));
    }
    if let Some(with_check) = &policy.with_check {
      text.push_str(&format!(" with check ({})", with_check.0));
    }
    text.push(';');
    push(out, &text);
    comment(
      out,
      "policy",
      &format!("{} on {}", q_ident(&policy.name.name), policy.table.to_sql()),
      policy.comment.as_deref(),
    );
  }
}
