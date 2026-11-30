//! Role, grant, publication, and statistics emitters.

use super::{
  comment,
  push,
  q_ident,
  q_literal,
  quote_object,
};
use crate::schema::ir;

pub(super) fn emit_roles(out: &mut String, schema: &ir::Schema) {
  for role in schema.roles.values() {
    let mut text = format!(
      "create role {} {} {} {} {} {} {}",
      q_ident(&role.name),
      if role.login { "login" } else { "nologin" },
      if role.inherit { "inherit" } else { "noinherit" },
      if role.superuser {
        "superuser"
      } else {
        "nosuperuser"
      },
      if role.createdb { "createdb" } else { "nocreatedb" },
      if role.createrole {
        "createrole"
      } else {
        "nocreaterole"
      },
      if role.replication {
        "replication"
      } else {
        "noreplication"
      }
    );
    if let Some(limit) = role.connection_limit {
      text.push_str(&format!(" connection limit {limit}"));
    }
    if let Some(ir::Secret::Value(password)) = &role.password {
      text.push_str(&format!(" password {}", q_literal(password)));
    }
    if !role.member_of.is_empty() {
      text.push_str(&format!(
        " in role {}",
        role
          .member_of
          .iter()
          .map(|role| q_ident(role))
          .collect::<Vec<_>>()
          .join(", ")
      ));
    }
    text.push(';');
    push(out, &text);
    if let Some(ir::Secret::Env(env)) = &role.password {
      push(
        out,
        &format!(
          "-- role {} password must be supplied from environment variable {}",
          role.name, env.env
        ),
      );
    }
    comment(out, "role", &q_ident(&role.name), role.comment.as_deref());
  }
}

pub(super) fn emit_grants(out: &mut String, schema: &ir::Schema) {
  for grant in &schema.grants {
    let privileges = grant
      .privileges
      .iter()
      .map(|privilege| privilege.to_ascii_uppercase())
      .collect::<Vec<_>>()
      .join(", ");
    let columns = if grant.columns.is_empty() {
      String::new()
    } else {
      format!(
        " ({})",
        grant
          .columns
          .iter()
          .map(|column| q_ident(column))
          .collect::<Vec<_>>()
          .join(", ")
      )
    };
    push(
      out,
      &format!(
        "grant {privileges}{columns} on {} to {};",
        quote_object(&grant.on),
        grant
          .to
          .iter()
          .map(|role| q_ident(role))
          .collect::<Vec<_>>()
          .join(", ")
      ),
    );
  }
}

pub(super) fn emit_default_privileges(out: &mut String, schema: &ir::Schema) {
  for privilege in &schema.default_privileges {
    push(
      out,
      &format!(
        "alter default privileges in schema {} grant {} on {} to {};",
        q_ident(&privilege.in_schema),
        privilege
          .privileges
          .iter()
          .map(|privilege| privilege.to_ascii_uppercase())
          .collect::<Vec<_>>()
          .join(", "),
        privilege.on_type,
        privilege
          .to
          .iter()
          .map(|role| q_ident(role))
          .collect::<Vec<_>>()
          .join(", ")
      ),
    );
  }
}

pub(super) fn emit_publications(out: &mut String, schema: &ir::Schema) {
  for publication in schema.publications.values() {
    let mut text = format!("create publication {}", q_ident(&publication.name));
    if publication.all_tables {
      text.push_str(" for all tables");
    } else if !publication.tables.is_empty() {
      text.push_str(&format!(
        " for table {}",
        publication
          .tables
          .iter()
          .map(|table| table.to_sql())
          .collect::<Vec<_>>()
          .join(", ")
      ));
    }
    let mut options = Vec::new();
    if !publication.publish.is_empty() {
      options.push(format!(
        "publish = {}",
        q_literal(&publication.publish.join(", "))
      ));
    }
    if publication.publish_via_partition_root {
      options.push("publish_via_partition_root = true".to_string());
    }
    if !options.is_empty() {
      text.push_str(&format!(" with ({})", options.join(", ")));
    }
    text.push(';');
    push(out, &text);
  }
}

pub(super) fn emit_statistics(out: &mut String, schema: &ir::Schema) {
  for statistics in schema.statistics.values() {
    let mut text = format!("create statistics {} ", statistics.name.to_sql());
    if !statistics.kinds.is_empty() {
      text.push_str(&format!("({}) ", statistics.kinds.join(", ")));
    }
    text.push_str(&format!(
      "on {} from {};",
      statistics
        .columns
        .iter()
        .map(|column| q_ident(column))
        .collect::<Vec<_>>()
        .join(", "),
      statistics.table.to_sql()
    ));
    push(out, &text);
    comment(
      out,
      "statistics",
      &statistics.name.to_sql(),
      statistics.comment.as_deref(),
    );
  }
}

pub(super) fn emit_subscriptions(out: &mut String, schema: &ir::Schema) {
  for subscription in schema.subscriptions.values() {
    let connection = match &subscription.connection {
      ir::Secret::Value(value) => q_literal(value),
      ir::Secret::Env(env) => {
        push(
          out,
          &format!(
            "-- subscription {} connection must be supplied from environment variable {}",
            subscription.name, env.env
          ),
        );
        continue;
      },
    };
    let mut text = format!(
      "create subscription {} connection {connection} publication {}",
      q_ident(&subscription.name),
      subscription
        .publications
        .iter()
        .map(|publication| q_ident(publication))
        .collect::<Vec<_>>()
        .join(", ")
    );
    if !subscription.enabled {
      text.push_str(" with (enabled = false)");
    }
    text.push(';');
    push(out, &text);
  }
}
