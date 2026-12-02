//! Lower the TOML AST into the resolved IR.

mod helpers;
mod table;

use indexmap::IndexMap;

use super::expr::SqlExpr;
use super::types::PgType;
use super::{
  ast,
  ir,
};
use crate::{
  Error,
  Result,
};

use helpers::{
  lower_default,
  lower_function,
  lower_procedure,
  lower_scalar_map,
  lower_secret,
};
use table::{
  lower_index,
  lower_table,
};

pub fn resolve(file: ast::File) -> Result<ir::Schema> {
  let default_schema = file
    .project
    .default_schema
    .clone()
    .unwrap_or_else(|| "public".to_string());
  let project = ir::Project {
    dialect: file.project.dialect.clone(),
    default_schema: default_schema.clone(),
    create_default_schema: file.project.create_default_schema,
  };

  let mut schema = ir::Schema {
    version: file.version,
    project,
    ..ir::Schema::default()
  };

  for item in file.schema {
    let key = item.name.clone();
    insert_unique(
      &mut schema.schemas,
      key,
      ir::SchemaDef {
        name: item.name,
        authorization: item.authorization,
        comment: item.comment,
      },
      "schema",
    )?;
  }

  for item in file.extension {
    let key = item.name.clone();
    insert_unique(
      &mut schema.extensions,
      key,
      ir::Extension {
        name: item.name,
        schema: item.schema,
        version: item.version,
        comment: item.comment,
      },
      "extension",
    )?;
  }

  for item in file.enums {
    let name = resolve_name(&default_schema, item.schema, &item.name);
    insert_unique(
      &mut schema.enums,
      name.clone(),
      ir::EnumType {
        name,
        values: item.values,
        on_remove_value: item.on_remove_value,
        comment: item.comment,
      },
      "enum",
    )?;
  }

  for item in file.domain {
    let name = resolve_name(&default_schema, item.schema, &item.name);
    let constraints = item
      .constraint
      .into_iter()
      .map(|constraint| {
        Ok(ir::DomainConstraint {
          name: constraint.name,
          expr: SqlExpr::new(constraint.expr)?,
        })
      })
      .collect::<Result<Vec<_>>>()?;
    insert_unique(
      &mut schema.domains,
      name.clone(),
      ir::DomainType {
        name,
        ty: PgType::parse(&item.ty)?,
        not_null: item.not_null.unwrap_or(false),
        default: item.default.map(lower_default).transpose()?,
        collation: item
          .collation
          .as_deref()
          .map(|name| resolve_name(&default_schema, None, name)),
        constraints,
        comment: item.comment,
      },
      "domain",
    )?;
  }

  for item in file.composite {
    let name = resolve_name(&default_schema, item.schema, &item.name);
    let fields = item
      .field
      .into_iter()
      .map(|field| {
        Ok(ir::CompositeField {
          name: field.name,
          ty: PgType::parse(&field.ty)?,
          collation: field
            .collation
            .as_deref()
            .map(|name| resolve_name(&default_schema, None, name)),
          comment: field.comment,
        })
      })
      .collect::<Result<Vec<_>>>()?;
    insert_unique(
      &mut schema.composites,
      name.clone(),
      ir::CompositeType {
        name,
        fields,
        comment: item.comment,
      },
      "composite",
    )?;
  }

  for item in file.range {
    let name = resolve_name(&default_schema, item.schema, &item.name);
    insert_unique(
      &mut schema.ranges,
      name.clone(),
      ir::RangeType {
        name,
        subtype: PgType::parse(&item.subtype)?,
        subtype_opclass: item.subtype_opclass,
        collation: item
          .collation
          .as_deref()
          .map(|name| resolve_name(&default_schema, None, name)),
        canonical: item
          .canonical
          .as_deref()
          .map(|name| resolve_name(&default_schema, None, name)),
        subtype_diff: item
          .subtype_diff
          .as_deref()
          .map(|name| resolve_name(&default_schema, None, name)),
        multirange_type_name: item
          .multirange_type_name
          .as_deref()
          .map(|name| resolve_name(&default_schema, None, name)),
        comment: item.comment,
      },
      "range",
    )?;
  }

  for item in file.collation {
    let name = resolve_name(&default_schema, item.schema, &item.name);
    insert_unique(
      &mut schema.collations,
      name.clone(),
      ir::Collation {
        name,
        locale: item.locale,
        provider: item.provider,
        deterministic: item.deterministic.unwrap_or(true),
        comment: item.comment,
      },
      "collation",
    )?;
  }

  for item in file.sequence {
    let name = resolve_name(&default_schema, item.schema, &item.name);
    insert_unique(
      &mut schema.sequences,
      name.clone(),
      ir::Sequence {
        name,
        start: item.start,
        increment: item.increment,
        min_value: item.min_value,
        max_value: item.max_value,
        cache: item.cache,
        cycle: item.cycle.unwrap_or(false),
        owned_by: item.owned_by.map(|owned| ir::QualifiedColumn {
          table: resolve_name(&default_schema, owned.schema, &owned.table),
          column: owned.column,
        }),
        comment: item.comment,
      },
      "sequence",
    )?;
  }

  for item in file.table {
    let name = resolve_name(&default_schema, item.schema.clone(), &item.name);
    let table = lower_table(&default_schema, name.clone(), item)?;
    insert_unique(&mut schema.tables, name, table, "table")?;
  }

  for item in file.view {
    let name = resolve_name(&default_schema, item.schema.clone(), &item.name);
    let definition = compose_view_definition(&item)?;
    let mut indexes = Vec::new();
    for index in item.index {
      indexes.push(lower_index(&default_schema, &name, index)?);
    }
    insert_unique(
      &mut schema.views,
      name.clone(),
      ir::View {
        name,
        materialized: item.materialized.unwrap_or(false),
        definition: SqlExpr::new(definition)?,
        with_data: item.with_data.unwrap_or(true),
        options: lower_scalar_map(item.options),
        check_option: item.check_option,
        indexes,
        comment: item.comment,
      },
      "view",
    )?;
  }

  for item in file.function {
    let (function, key) = lower_function(&default_schema, item)?;
    insert_unique(&mut schema.functions, key, function, "function")?;
  }

  for item in file.procedure {
    let (procedure, key) = lower_procedure(&default_schema, item)?;
    insert_unique(&mut schema.procedures, key, procedure, "procedure")?;
  }

  for item in file.trigger {
    let name = resolve_name(&default_schema, item.schema.clone(), &item.name);
    insert_unique(
      &mut schema.triggers,
      name.clone(),
      ir::Trigger {
        name,
        table: resolve_name(&default_schema, item.schema.clone(), &item.table),
        timing: item.timing.to_ascii_lowercase(),
        events: item
          .events
          .into_iter()
          .map(|event| event.to_ascii_lowercase())
          .collect(),
        for_each: item
          .for_each
          .unwrap_or_else(|| "row".to_string())
          .to_ascii_lowercase(),
        when_clause: item.when_clause.map(SqlExpr::new).transpose()?,
        execute: ir::TriggerExecute {
          function: resolve_search_path_name(&item.execute.function),
          args: item.execute.args,
        },
        referencing: item.referencing.map(|referencing| ir::TriggerReferencing {
          old_table: referencing.old_table,
          new_table: referencing.new_table,
        }),
        constraint: item.constraint.map(|constraint| ir::TriggerConstraint {
          deferrable: constraint.deferrable.unwrap_or(false),
          initially_deferred: constraint.initially_deferred.unwrap_or(false),
        }),
        comment: item.comment,
      },
      "trigger",
    )?;
  }

  for item in file.policy {
    let name = resolve_name(&default_schema, item.schema.clone(), &item.name);
    insert_unique(
      &mut schema.policies,
      name.clone(),
      ir::Policy {
        name,
        table: resolve_name(&default_schema, item.schema.clone(), &item.table),
        command: item
          .command
          .unwrap_or_else(|| "all".to_string())
          .to_ascii_lowercase(),
        permissive: item.permissive.unwrap_or(true),
        roles: item.roles,
        using: item.using.map(SqlExpr::new).transpose()?,
        with_check: item.with_check.map(SqlExpr::new).transpose()?,
        comment: item.comment,
      },
      "policy",
    )?;
  }

  for item in file.role {
    insert_unique(
      &mut schema.roles,
      item.name.clone(),
      ir::Role {
        name: item.name,
        login: item.login.unwrap_or(false),
        inherit: item.inherit.unwrap_or(true),
        superuser: item.superuser.unwrap_or(false),
        createdb: item.createdb.unwrap_or(false),
        createrole: item.createrole.unwrap_or(false),
        replication: item.replication.unwrap_or(false),
        connection_limit: item.connection_limit,
        password: item.password.map(lower_secret),
        member_of: item.member_of,
        comment: item.comment,
      },
      "role",
    )?;
  }

  for item in file.grant {
    schema.grants.push(ir::Grant {
      on: item.on,
      to: item.to,
      privileges: item.privileges,
      columns: item.columns,
    });
  }

  for item in file.default_privilege {
    schema.default_privileges.push(ir::DefaultPrivilege {
      in_schema: item.in_schema,
      on_type: item.on_type,
      to: item.to,
      privileges: item.privileges,
    });
  }

  for item in file.publication {
    insert_unique(
      &mut schema.publications,
      item.name.clone(),
      ir::Publication {
        name: item.name,
        all_tables: item.all_tables.unwrap_or(false),
        tables: item
          .tables
          .iter()
          .map(|name| resolve_name(&default_schema, None, name))
          .collect(),
        publish: item.publish,
        publish_via_partition_root: item.publish_via_partition_root.unwrap_or(false),
      },
      "publication",
    )?;
  }

  for item in file.subscription {
    insert_unique(
      &mut schema.subscriptions,
      item.name.clone(),
      ir::Subscription {
        name: item.name,
        connection: lower_secret(item.connection),
        publications: item.publications,
        enabled: item.enabled.unwrap_or(true),
      },
      "subscription",
    )?;
  }

  for item in file.statistics {
    let name = resolve_name(&default_schema, item.schema.clone(), &item.name);
    insert_unique(
      &mut schema.statistics,
      name.clone(),
      ir::Statistics {
        name,
        table: resolve_name(&default_schema, item.schema.clone(), &item.table),
        kinds: item.kinds,
        columns: item.columns,
        comment: item.comment,
      },
      "statistics",
    )?;
  }

  for item in file.raw {
    schema.raw.push(ir::Raw {
      name: item.name,
      dialects: item.dialects,
      transaction: item.transaction.unwrap_or(true),
      order: item.order,
      up: SqlExpr::statement(item.up),
      down: item.down.map(SqlExpr::statement),
    });
  }

  for item in file.ignore {
    schema.ignores.push(ir::Ignore {
      object: item.object,
      schema: item.schema,
      name: item.name,
      reason: item.reason,
    });
  }

  resolve_foreign_key_columns(&mut schema)?;
  Ok(schema)
}

pub(super) fn resolve_name(default_schema: &str, schema: Option<String>, name: &str) -> ir::QualifiedName {
  if let Ok(parsed) = ir::QualifiedName::parse(name) {
    if parsed.schema.is_some() {
      return parsed;
    }
  }
  if let Some(schema) = schema.filter(|schema| !schema.trim().is_empty()) {
    return ir::QualifiedName::new(Some(schema), name);
  }
  if default_schema.is_empty() {
    ir::QualifiedName::new(None, name)
  } else {
    ir::QualifiedName::new(Some(default_schema.to_string()), name)
  }
}

pub(super) fn resolve_search_path_name(name: &str) -> ir::QualifiedName {
  ir::QualifiedName::parse(name).unwrap_or_else(|_| ir::QualifiedName::new(None, name))
}

pub(super) fn resolve_in_schema(schema: Option<String>, name: &str) -> ir::QualifiedName {
  if let Ok(parsed) = ir::QualifiedName::parse(name) {
    if parsed.schema.is_some() {
      return parsed;
    }
  }
  ir::QualifiedName::new(schema, name)
}

fn insert_unique<K, V>(map: &mut IndexMap<K, V>, key: K, value: V, kind: &str) -> Result<()>
where
  K: Clone + std::fmt::Display + std::hash::Hash + Eq,
{
  if map.insert(key.clone(), value).is_some() {
    return Err(Error::Schema(format!("duplicate {kind} `{key}`")));
  }
  Ok(())
}

fn resolve_foreign_key_columns(schema: &mut ir::Schema) -> Result<()> {
  let primary_keys = schema
    .tables
    .iter()
    .map(|(name, table)| (name.clone(), table.primary_key.clone()))
    .collect::<IndexMap<_, _>>();

  for table in schema.tables.values_mut() {
    for constraint in &mut table.constraints {
      let Some(reference) = &mut constraint.references else {
        continue;
      };
      if reference.columns.is_empty() {
        if let Some(Some(columns)) = primary_keys.get(&reference.table) {
          reference.columns = columns.clone();
        }
      }
    }
  }
  Ok(())
}

/// Compose a view's optional CTE sugar into its definition.
///
/// The IR keeps a single definition string, so introspection, diffing, state,
/// and the Postgres emitter never see a second representation.
fn compose_view_definition(item: &ast::View) -> crate::Result<String> {
  let with = item.with.as_ref().filter(|with| !with.is_empty());
  let recursive = item.recursive.unwrap_or(false);
  let Some(with) = with else {
    if recursive {
      return Err(crate::Error::Schema(format!(
        "view `{}` sets `recursive` without a non-empty `with` clause",
        item.name
      )));
    }
    return Ok(item.definition.clone());
  };

  let definition = item.definition.trim();
  if definition.is_empty() {
    return Err(crate::Error::Schema(format!(
      "view `{}` has a `with` clause but no definition",
      item.name
    )));
  }
  if starts_with_with_keyword(definition) {
    return Err(crate::Error::Schema(format!(
      "view `{}` defines both a `with` map and a definition that already starts with `with`",
      item.name
    )));
  }

  let mut parts = Vec::with_capacity(with.len());
  for (name, body) in with {
    if !is_cte_name(name) {
      return Err(crate::Error::Schema(format!(
        "view `{}` CTE name `{name}` must match [A-Za-z_][A-Za-z0-9_]*",
        item.name
      )));
    }
    if name.eq_ignore_ascii_case("recursive") {
      return Err(crate::Error::Schema(format!(
        "view `{}` cannot name a CTE `recursive`; Postgres consumes it as the WITH RECURSIVE keyword",
        item.name
      )));
    }
    let body = SqlExpr::new(body.clone())
      .map_err(|error| crate::Error::Schema(format!("view `{}` CTE `{name}`: {error}", item.name)))?;
    parts.push(format!("{name} as ({})", body.as_str()));
  }

  let mut clause = String::from("with");
  if recursive {
    clause.push_str(" recursive");
  }
  clause.push(' ');
  clause.push_str(&parts.join(", "));
  Ok(format!("{clause} {definition}"))
}

fn starts_with_with_keyword(definition: &str) -> bool {
  let lower = definition.to_ascii_lowercase();
  let Some(rest) = lower.strip_prefix("with") else {
    return false;
  };
  rest.is_empty()
    || rest.starts_with(' ')
    || rest.starts_with('\n')
    || rest.starts_with('\t')
    || rest.starts_with('(')
}

fn is_cte_name(name: &str) -> bool {
  let mut chars = name.chars();
  match chars.next() {
    Some(first) if first.is_ascii_alphabetic() || first == '_' => {},
    _ => return false,
  }
  chars.all(|ch| ch.is_ascii_alphanumeric() || ch == '_')
}

#[cfg(test)]
mod tests;
