//! Shared statement emitters.

use crate::schema::diff::Phase;
use crate::schema::ir;
use crate::schema::types::{
  PgType,
  TypeBase,
};

use super::super::postgres::{
  create_from_empty,
  options_sql,
  push,
  q_ident,
  q_literal,
  quote_object,
};

pub(super) fn emit_create(out: &mut String, apply: impl FnOnce(&mut ir::Schema)) {
  let mut schema = ir::Schema::default();
  schema.project.create_default_schema = false;
  apply(&mut schema);
  let sql = create_from_empty(&schema);
  if !sql.is_empty() {
    out.push_str(&sql);
  }
}

pub(super) fn emit_comment(out: &mut String, kind: &str, target: &str, comment: Option<&str>) {
  match comment {
    Some(comment) => push(
      out,
      &format!("comment on {kind} {target} is {};", q_literal(comment)),
    ),
    None => push(out, &format!("comment on {kind} {target} is null;")),
  }
}

pub(super) fn drop_type(out: &mut String, name: &ir::QualifiedName) {
  push(out, &format!("drop type if exists {};", name.to_sql()));
}

pub(super) fn emit_alter_column(
  out: &mut String,
  table: &ir::QualifiedName,
  before: &ir::Column,
  after: &ir::Column,
  using: Option<&crate::schema::expr::SqlExpr>,
) {
  let table_sql = table.to_sql();
  let column = q_ident(&after.name);
  if before.ty != after.ty {
    let mut statement = format!(
      "alter table {table_sql} alter column {column} type {}",
      after.ty.to_sql()
    );
    if let Some(using) = using {
      statement.push_str(&format!(" using {}", using.as_str()));
    } else if is_narrowing(&before.ty, &after.ty) {
      push(
        out,
        &format!(
          "do $$ begin raise exception 'midas: refusing narrowing type change for {}.{} without using'; end $$;",
          table.display_name(),
          after.name
        ),
      );
      return;
    }
    statement.push(';');
    push(out, &statement);
  }
  if before.nullable != after.nullable {
    let action = if after.nullable {
      "drop not null"
    } else {
      "set not null"
    };
    push(
      out,
      &format!("alter table {table_sql} alter column {column} {action};"),
    );
  }
  if before.default != after.default {
    let statement = match &after.default {
      Some(default) => format!(
        "alter table {table_sql} alter column {column} set default {};",
        default.to_sql()
      ),
      None => format!("alter table {table_sql} alter column {column} drop default;"),
    };
    push(out, &statement);
  }
  if before.identity != after.identity {
    if before.identity.is_some() {
      push(
        out,
        &format!("alter table {table_sql} alter column {column} drop identity if exists;"),
      );
    }
    if let Some(identity) = &after.identity {
      let mut statement = format!(
        "alter table {table_sql} alter column {column} add generated {} as identity",
        if identity.always { "always" } else { "by default" }
      );
      let mut parts = Vec::new();
      if let Some(start) = identity.start {
        parts.push(format!("start with {start}"));
      }
      if let Some(increment) = identity.increment {
        parts.push(format!("increment by {increment}"));
      }
      if let Some(cache) = identity.cache {
        parts.push(format!("cache {cache}"));
      }
      if identity.cycle {
        parts.push("cycle".to_string());
      }
      if !parts.is_empty() {
        statement.push_str(&format!(" ({})", parts.join(" ")));
      }
      statement.push(';');
      push(out, &statement);
    }
  }
  if before.generated != after.generated {
    if let Some(generated) = &after.generated {
      push(
        out,
        &format!(
          "alter table {table_sql} alter column {column} set expression as ({}) {};",
          generated.expr.as_str(),
          if generated.stored { "stored" } else { "virtual" }
        ),
      );
    } else {
      push(
        out,
        &format!("alter table {table_sql} alter column {column} drop expression if exists;"),
      );
    }
  }
  if before.compression != after.compression {
    if let Some(compression) = &after.compression {
      push(
        out,
        &format!("alter table {table_sql} alter column {column} set compression {compression};"),
      );
    }
  }
  if before.storage != after.storage {
    if let Some(storage) = &after.storage {
      push(
        out,
        &format!("alter table {table_sql} alter column {column} set storage {storage};"),
      );
    }
  }
  if before.comment != after.comment {
    emit_comment(
      out,
      "column",
      &format!("{table_sql}.{column}"),
      after.comment.as_deref(),
    );
  }
}

pub(super) fn emit_alter_table(out: &mut String, before: &ir::Table, after: &ir::Table) {
  let table = after.name.to_sql();
  if before.unlogged != after.unlogged {
    push(
      out,
      &format!(
        "alter table {table} set {};",
        if after.unlogged { "unlogged" } else { "logged" }
      ),
    );
  }
  if before.row_level_security != after.row_level_security {
    push(
      out,
      &format!(
        "alter table {table} {} row level security;",
        if after.row_level_security {
          "enable"
        } else {
          "disable"
        }
      ),
    );
  }
  if before.force_row_level_security != after.force_row_level_security {
    push(
      out,
      &format!(
        "alter table {table} {} row level security;",
        if after.force_row_level_security {
          "force"
        } else {
          "no force"
        }
      ),
    );
  }
  if before.replica_identity != after.replica_identity {
    if let Some(identity) = &after.replica_identity {
      push(out, &format!("alter table {table} replica identity {identity};"));
    }
  }
  if before.tablespace != after.tablespace {
    if let Some(tablespace) = &after.tablespace {
      push(
        out,
        &format!("alter table {table} set tablespace {};", q_ident(tablespace)),
      );
    }
  }
  if before.access_method != after.access_method {
    if let Some(method) = &after.access_method {
      push(out, &format!("alter table {table} set access method {method};"));
    }
  }
  if before.options != after.options {
    push(
      out,
      &format!("alter table {table} set ({});", options_sql(&after.options)),
    );
  }
  for inherited in &after.inherits {
    if !before.inherits.contains(inherited) {
      push(
        out,
        &format!("alter table {table} inherit {};", inherited.to_sql()),
      );
    }
  }
  for inherited in &before.inherits {
    if !after.inherits.contains(inherited) {
      push(
        out,
        &format!("alter table {table} no inherit {};", inherited.to_sql()),
      );
    }
  }
  if before.comment != after.comment {
    emit_comment(out, "table", &table, after.comment.as_deref());
  }
}

pub(super) fn emit_alter_domain(out: &mut String, before: &ir::DomainType, after: &ir::DomainType) {
  if before.ty != after.ty {
    push(
      out,
      &format!(
        "-- midas: domain {} base type change requires manual migration",
        after.name
      ),
    );
  }
  if before.default != after.default {
    let statement = match &after.default {
      Some(default) => format!(
        "alter domain {} set default {};",
        after.name.to_sql(),
        default.to_sql()
      ),
      None => format!("alter domain {} drop default;", after.name.to_sql()),
    };
    push(out, &statement);
  }
  if before.not_null != after.not_null {
    push(
      out,
      &format!(
        "alter domain {} {} not null;",
        after.name.to_sql(),
        if after.not_null { "set" } else { "drop" }
      ),
    );
  }
  let before_names = before
    .constraints
    .iter()
    .filter_map(|constraint| constraint.name.clone())
    .collect::<std::collections::BTreeSet<_>>();
  let after_names = after
    .constraints
    .iter()
    .filter_map(|constraint| constraint.name.clone())
    .collect::<std::collections::BTreeSet<_>>();
  for constraint in &after.constraints {
    let name = constraint.name.clone().unwrap_or_default();
    if !before_names.contains(&name) {
      push(
        out,
        &format!(
          "alter domain {} add constraint {} check ({});",
          after.name.to_sql(),
          q_ident(&name),
          constraint.expr.as_str()
        ),
      );
    }
  }
  for constraint in &before.constraints {
    let name = constraint.name.clone().unwrap_or_default();
    if !after_names.contains(&name) {
      push(
        out,
        &format!(
          "alter domain {} drop constraint {};",
          after.name.to_sql(),
          q_ident(&name)
        ),
      );
    }
  }
  if before.comment != after.comment {
    emit_comment(out, "domain", &after.name.to_sql(), after.comment.as_deref());
  }
}

pub(super) fn emit_alter_composite(out: &mut String, before: &ir::CompositeType, after: &ir::CompositeType) {
  let type_name = after.name.to_sql();
  let before_fields = before
    .fields
    .iter()
    .map(|field| (field.name.clone(), field))
    .collect::<std::collections::BTreeMap<_, _>>();
  let after_fields = after
    .fields
    .iter()
    .map(|field| (field.name.clone(), field))
    .collect::<std::collections::BTreeMap<_, _>>();
  for (name, field) in &after_fields {
    match before_fields.get(name) {
      None => push(
        out,
        &format!(
          "alter type {type_name} add attribute {} {};",
          q_ident(name),
          field.ty.to_sql()
        ),
      ),
      Some(existing) if *existing != *field => push(
        out,
        &format!(
          "alter type {type_name} alter attribute {} type {};",
          q_ident(name),
          field.ty.to_sql()
        ),
      ),
      Some(_) => {},
    }
  }
  for name in before_fields.keys() {
    if !after_fields.contains_key(name) {
      push(
        out,
        &format!("alter type {type_name} drop attribute {};", q_ident(name)),
      );
    }
  }
  if before.comment != after.comment {
    emit_comment(out, "type", &type_name, after.comment.as_deref());
  }
}

pub(super) fn emit_alter_sequence(out: &mut String, before: &ir::Sequence, after: &ir::Sequence) {
  let name = after.name.to_sql();
  if before.increment != after.increment {
    if let Some(increment) = after.increment {
      push(out, &format!("alter sequence {name} increment by {increment};"));
    }
  }
  if before.min_value != after.min_value {
    match after.min_value {
      Some(value) => push(out, &format!("alter sequence {name} minvalue {value};")),
      None => push(out, &format!("alter sequence {name} no minvalue;")),
    }
  }
  if before.max_value != after.max_value {
    match after.max_value {
      Some(value) => push(out, &format!("alter sequence {name} maxvalue {value};")),
      None => push(out, &format!("alter sequence {name} no maxvalue;")),
    }
  }
  if before.start != after.start {
    if let Some(start) = after.start {
      push(out, &format!("alter sequence {name} start with {start};"));
    }
  }
  if before.cache != after.cache {
    if let Some(cache) = after.cache {
      push(out, &format!("alter sequence {name} cache {cache};"));
    }
  }
  if before.cycle != after.cycle {
    push(
      out,
      &format!(
        "alter sequence {name} {};",
        if after.cycle { "cycle" } else { "no cycle" }
      ),
    );
  }
  if before.owned_by != after.owned_by {
    match &after.owned_by {
      Some(owned) => push(
        out,
        &format!(
          "alter sequence {name} owned by {}.{};",
          owned.table.to_sql(),
          q_ident(&owned.column)
        ),
      ),
      None => push(out, &format!("alter sequence {name} owned by none;")),
    }
  }
  if before.comment != after.comment {
    emit_comment(out, "sequence", &name, after.comment.as_deref());
  }
}

pub(super) fn replace_view(out: &mut String, before: &ir::View, after: &ir::View) {
  if after.materialized {
    push(
      out,
      &format!("drop materialized view if exists {};", after.name.to_sql()),
    );
    emit_create(out, |schema| {
      schema.views.insert(after.name.clone(), after.clone());
    });
    return;
  }
  let mut statement = format!(
    "create or replace view {} as {}",
    after.name.to_sql(),
    after.definition.as_str()
  );
  if let Some(option) = &after.check_option {
    if option != "none" {
      statement.push_str(&format!(" with {option} check option"));
    }
  }
  statement.push(';');
  push(out, &statement);
  let _ = before;
}

pub(super) fn drop_routine(out: &mut String, kind: &str, key: &ir::FunctionKey) {
  push(
    out,
    &format!(
      "drop {kind} if exists {}({});",
      key.name.to_sql(),
      key
        .arg_types
        .iter()
        .map(PgType::to_sql)
        .collect::<Vec<_>>()
        .join(", ")
    ),
  );
}

pub(super) fn drop_trigger(out: &mut String, item: &ir::Trigger) {
  push(
    out,
    &format!(
      "drop trigger if exists {} on {};",
      q_ident(&item.name.name),
      item.table.to_sql()
    ),
  );
}

pub(super) fn emit_alter_policy(out: &mut String, item: &ir::Policy) {
  let mut statement = format!(
    "alter policy {} on {}",
    q_ident(&item.name.name),
    item.table.to_sql()
  );
  if let Some(using) = &item.using {
    statement.push_str(&format!(" using ({})", using.as_str()));
  }
  if let Some(with_check) = &item.with_check {
    statement.push_str(&format!(" with check ({})", with_check.as_str()));
  }
  statement.push(';');
  push(out, &statement);
}

pub(super) fn emit_alter_role(out: &mut String, item: &ir::Role) {
  let mut flags = Vec::new();
  flags.push(if item.login { "login" } else { "nologin" }.to_string());
  flags.push(if item.inherit { "inherit" } else { "noinherit" }.to_string());
  flags.push(
    if item.superuser {
      "superuser"
    } else {
      "nosuperuser"
    }
    .to_string(),
  );
  flags.push(if item.createdb { "createdb" } else { "nocreatedb" }.to_string());
  flags.push(
    if item.createrole {
      "createrole"
    } else {
      "nocreaterole"
    }
    .to_string(),
  );
  flags.push(
    if item.replication {
      "replication"
    } else {
      "noreplication"
    }
    .to_string(),
  );
  if let Some(limit) = item.connection_limit {
    flags.push(format!("connection limit {limit}"));
  }
  push(
    out,
    &format!("alter role {} {};", q_ident(&item.name), flags.join(" ")),
  );
  for parent in &item.member_of {
    push(
      out,
      &format!("grant {} to {};", q_ident(parent), q_ident(&item.name)),
    );
  }
  if let Some(comment) = &item.comment {
    emit_comment(out, "role", &q_ident(&item.name), Some(comment));
  }
}

pub(super) fn emit_revoke(out: &mut String, grant: &ir::Grant) {
  let mut statement = format!(
    "revoke {} on {} from {};",
    grant.privileges.join(", "),
    quote_object(&grant.on),
    grant
      .to
      .iter()
      .map(|role| q_ident(role))
      .collect::<Vec<_>>()
      .join(", ")
  );
  if !grant.columns.is_empty() {
    statement = format!(
      "revoke {} ({}) on {} from {};",
      grant.privileges.join(", "),
      grant
        .columns
        .iter()
        .map(|column| q_ident(column))
        .collect::<Vec<_>>()
        .join(", "),
      quote_object(&grant.on),
      grant
        .to
        .iter()
        .map(|role| q_ident(role))
        .collect::<Vec<_>>()
        .join(", ")
    );
  }
  push(out, &statement);
}

pub(super) fn emit_drop_default_privilege(out: &mut String, privilege: &ir::DefaultPrivilege) {
  push(
    out,
    &format!(
      "alter default privileges in schema {} revoke {} on {} from {};",
      q_ident(&privilege.in_schema),
      privilege.privileges.join(", "),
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

pub(super) fn emit_alter_publication(out: &mut String, item: &ir::Publication) {
  let name = q_ident(&item.name);
  if item.all_tables {
    push(out, &format!("alter publication {name} add all tables;"));
  }
  for table in &item.tables {
    push(
      out,
      &format!("alter publication {name} add table {};", table.to_sql()),
    );
  }
  if !item.publish.is_empty() {
    push(
      out,
      &format!(
        "alter publication {name} set (publish = {});",
        q_literal(&item.publish.join(", "))
      ),
    );
  }
}

pub(super) fn emit_alter_subscription(out: &mut String, item: &ir::Subscription) {
  let name = q_ident(&item.name);
  for publication in &item.publications {
    push(
      out,
      &format!(
        "alter subscription {name} add publication {};",
        q_ident(publication)
      ),
    );
  }
  push(
    out,
    &format!(
      "alter subscription {name} {};",
      if item.enabled { "enable" } else { "disable" }
    ),
  );
}

pub(super) fn emit_raw_remove(out: &mut String, raw: &ir::Raw) {
  match &raw.down {
    Some(down) => push(out, down.as_str()),
    None => push(out, &format!("-- midas: raw block `{}` has no DOWN", raw.name)),
  }
}

pub(super) fn partition_name(table: &ir::Table, partition: &str) -> String {
  match &table.name.schema {
    Some(schema) => format!("{}.{}", q_ident(schema), q_ident(partition)),
    None => q_ident(partition),
  }
}

pub(super) fn is_narrowing(before: &PgType, after: &PgType) -> bool {
  match (&before.base, &after.base) {
    (TypeBase::Builtin(before), TypeBase::Builtin(after)) => numeric_rank(before) > numeric_rank(after),
    _ => before.array != after.array,
  }
}

pub(super) fn numeric_rank(ty: &crate::schema::types::BuiltinType) -> u8 {
  use crate::schema::types::BuiltinType;
  match ty {
    BuiltinType::SmallInt => 1,
    BuiltinType::Integer => 2,
    BuiltinType::BigInt => 3,
    BuiltinType::Numeric { precision, .. } => precision.map_or(4, |precision| precision as u8),
    BuiltinType::Varchar(size) => size.map_or(u8::MAX, |size| size as u8),
    BuiltinType::Text => u8::MAX,
    _ => 0,
  }
}

impl Phase {
  /// Human-readable phase name.
  pub fn as_str(self) -> &'static str {
    match self {
      Phase::Schemas => "schemas",
      Phase::Extensions => "extensions",
      Phase::Types => "types",
      Phase::Sequences => "sequences",
      Phase::Drops => "drops",
      Phase::Tables => "tables",
      Phase::Columns => "columns",
      Phase::Constraints => "constraints",
      Phase::ForeignKeys => "foreign_keys",
      Phase::Indexes => "indexes",
      Phase::Views => "views",
      Phase::Functions => "functions",
      Phase::Triggers => "triggers",
      Phase::Policies => "policies",
      Phase::Grants => "grants",
      Phase::Raw => "raw",
    }
  }
}
