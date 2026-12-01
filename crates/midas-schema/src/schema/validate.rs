//! Semantic validation for the schema IR.

use std::collections::{
  BTreeSet,
  HashSet,
};

use super::ir;
use super::types::{
  PgType,
  TypeBase,
};
use crate::{
  Error,
  Result,
};

/// Validation output.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Diagnostics {
  /// Non-fatal findings.
  pub warnings: Vec<String>,
}

/// Validate a resolved schema.
pub fn validate(schema: &ir::Schema) -> Result<Diagnostics> {
  let mut diagnostics = Diagnostics::default();
  if schema.project.dialect != "postgres" {
    return Err(Error::Unsupported(format!(
      "schema dialect `{}`; only postgres is supported",
      schema.project.dialect
    )));
  }

  if !schema.project.create_default_schema
    && schema.project.default_schema != "public"
    && !schema.schemas.contains_key(&schema.project.default_schema)
  {
    diagnostics.warnings.push(format!(
      "default schema `{}` is not declared and will not be created",
      schema.project.default_schema
    ));
  }

  check_identifier(&schema.project.default_schema, &mut diagnostics);
  for name in schema.schemas.keys() {
    check_identifier(name, &mut diagnostics);
  }
  for name in schema.enums.keys() {
    check_qualified(name, &mut diagnostics);
  }
  for name in schema.domains.keys() {
    check_qualified(name, &mut diagnostics);
  }
  for name in schema.composites.keys() {
    check_qualified(name, &mut diagnostics);
  }
  for name in schema.ranges.keys() {
    check_qualified(name, &mut diagnostics);
  }
  for name in schema.collations.keys() {
    check_qualified(name, &mut diagnostics);
  }
  for name in schema.sequences.keys() {
    check_qualified(name, &mut diagnostics);
  }
  for name in schema.tables.keys() {
    check_qualified(name, &mut diagnostics);
  }
  for name in schema.views.keys() {
    check_qualified(name, &mut diagnostics);
  }
  for name in schema.functions.keys() {
    check_qualified(&name.name, &mut diagnostics);
  }
  for name in schema.procedures.keys() {
    check_qualified(&name.name, &mut diagnostics);
  }
  for name in schema.triggers.keys() {
    check_qualified(name, &mut diagnostics);
  }
  for name in schema.policies.keys() {
    check_qualified(name, &mut diagnostics);
  }
  for name in schema.statistics.keys() {
    check_qualified(name, &mut diagnostics);
  }

  for enumeration in schema.enums.values() {
    if enumeration.values.is_empty() {
      return Err(Error::Schema(format!(
        "enum `{}` has no values",
        enumeration.name
      )));
    }
    let mut seen = HashSet::new();
    for value in &enumeration.values {
      if value.is_empty() {
        return Err(Error::Schema(format!(
          "enum `{}` contains an empty value",
          enumeration.name
        )));
      }
      if !seen.insert(value) {
        return Err(Error::Schema(format!(
          "enum `{}` contains duplicate value `{value}`",
          enumeration.name
        )));
      }
    }
  }

  for table in schema.tables.values() {
    validate_table(schema, table, &mut diagnostics)?;
  }
  for view in schema.views.values() {
    if view.definition.as_str().trim().is_empty() {
      return Err(Error::Schema(format!(
        "view `{}` has an empty definition",
        view.name
      )));
    }
    for index in &view.indexes {
      validate_index(schema, index, None, &mut diagnostics)?;
    }
  }
  for domain in schema.domains.values() {
    check_type(schema, &domain.ty, &domain.name.to_string(), &mut diagnostics);
  }
  for composite in schema.composites.values() {
    for field in &composite.fields {
      check_type(schema, &field.ty, &composite.name.to_string(), &mut diagnostics);
    }
  }
  for range in schema.ranges.values() {
    check_type(schema, &range.subtype, &range.name.to_string(), &mut diagnostics);
  }
  for function in schema.functions.values() {
    for arg in &function.args {
      check_type(schema, &arg.ty, &function.key.to_string(), &mut diagnostics);
    }
    if let Some(returns) = &function.returns {
      check_type(schema, returns, &function.key.to_string(), &mut diagnostics);
    }
  }
  for procedure in schema.procedures.values() {
    for arg in &procedure.args {
      check_type(schema, &arg.ty, &procedure.key.to_string(), &mut diagnostics);
    }
  }
  for sequence in schema.sequences.values() {
    if let Some(owned) = &sequence.owned_by {
      let Some(table) = schema.tables.get(&owned.table) else {
        return Err(Error::Schema(format!(
          "sequence `{}` is owned by missing table `{}`",
          sequence.name, owned.table
        )));
      };
      if !table.columns.contains_key(&owned.column) {
        return Err(Error::Schema(format!(
          "sequence `{}` is owned by missing column `{}.{}`",
          sequence.name, owned.table, owned.column
        )));
      }
    }
  }
  for trigger in schema.triggers.values() {
    if !schema.tables.contains_key(&trigger.table) {
      return Err(Error::Schema(format!(
        "trigger `{}` targets missing table `{}`",
        trigger.name, trigger.table
      )));
    }
    if !matches!(trigger.timing.as_str(), "before" | "after" | "instead of") {
      return Err(Error::Schema(format!(
        "trigger `{}` has invalid timing `{}`",
        trigger.name, trigger.timing
      )));
    }
    if trigger.events.is_empty() {
      return Err(Error::Schema(format!("trigger `{}` has no events", trigger.name)));
    }
    for event in &trigger.events {
      if !matches!(event.as_str(), "insert" | "update" | "delete" | "truncate") {
        return Err(Error::Schema(format!(
          "trigger `{}` has invalid event `{event}`",
          trigger.name
        )));
      }
    }
    if !matches!(trigger.for_each.as_str(), "row" | "statement") {
      return Err(Error::Schema(format!(
        "trigger `{}` has invalid level `{}`",
        trigger.name, trigger.for_each
      )));
    }
  }
  for policy in schema.policies.values() {
    if !schema.tables.contains_key(&policy.table) {
      return Err(Error::Schema(format!(
        "policy `{}` targets missing table `{}`",
        policy.name, policy.table
      )));
    }
    if !matches!(
      policy.command.as_str(),
      "all" | "select" | "insert" | "update" | "delete"
    ) {
      return Err(Error::Schema(format!(
        "policy `{}` has invalid command `{}`",
        policy.name, policy.command
      )));
    }
    if policy.roles.is_empty() {
      return Err(Error::Schema(format!("policy `{}` has no roles", policy.name)));
    }
  }
  for grant in &schema.grants {
    validate_grant(grant)?;
  }
  for privilege in &schema.default_privileges {
    validate_default_privilege(privilege)?;
  }
  for raw in &schema.raw {
    check_dollar_quotes(&raw.up.0, &raw.name)?;
    if let Some(down) = &raw.down {
      check_dollar_quotes(&down.0, &raw.name)?;
    }
  }

  Ok(diagnostics)
}

fn validate_table(schema: &ir::Schema, table: &ir::Table, diagnostics: &mut Diagnostics) -> Result<()> {
  for column in table.columns.values() {
    check_identifier(&column.name, diagnostics);
    check_type(
      schema,
      &column.ty,
      &format!("{}.{}", table.name, column.name),
      diagnostics,
    );
    if column.identity.is_some() && column.generated.is_some() {
      return Err(Error::Schema(format!(
        "column `{}.{}` cannot be both identity and generated",
        table.name, column.name
      )));
    }
    if column.generated.is_some() && column.default.is_some() {
      return Err(Error::Schema(format!(
        "generated column `{}.{}` cannot also have a default",
        table.name, column.name
      )));
    }
  }

  if let Some(primary_key) = &table.primary_key {
    if primary_key.is_empty() {
      return Err(Error::Schema(format!(
        "table `{}` has an empty primary key",
        table.name
      )));
    }
    for column in primary_key {
      if !table.columns.contains_key(column) {
        return Err(Error::Schema(format!(
          "table `{}` primary key references missing column `{column}`",
          table.name
        )));
      }
    }
  }

  for constraint in &table.constraints {
    check_identifier(&constraint.name, diagnostics);
    for column in &constraint.columns {
      if !table.columns.contains_key(column) {
        return Err(Error::Schema(format!(
          "constraint `{}` on table `{}` references missing column `{column}`",
          constraint.name, table.name
        )));
      }
    }
    match constraint.kind {
      ir::ConstraintType::Check => {
        if constraint.expr.is_none() {
          return Err(Error::Schema(format!(
            "check constraint `{}` has no expression",
            constraint.name
          )));
        }
      },
      ir::ConstraintType::ForeignKey => {
        let reference = constraint
          .references
          .as_ref()
          .ok_or_else(|| Error::Schema(format!("foreign key `{}` has no target", constraint.name)))?;
        validate_foreign_key(schema, table, constraint, reference)?;
      },
      ir::ConstraintType::Exclude => {
        if constraint.elements.is_empty() {
          return Err(Error::Schema(format!(
            "exclusion constraint `{}` has no elements",
            constraint.name
          )));
        }
        for element in &constraint.elements {
          if element.column.is_some() == element.expr.is_some() {
            return Err(Error::Schema(format!(
              "exclusion element in `{}` must set exactly one of column or expr",
              constraint.name
            )));
          }
          if let Some(column) = &element.column {
            if !table.columns.contains_key(column) {
              return Err(Error::Schema(format!(
                "exclusion constraint `{}` references missing column `{column}`",
                constraint.name
              )));
            }
          }
        }
      },
      ir::ConstraintType::PrimaryKey | ir::ConstraintType::Unique => {
        if constraint.columns.is_empty() {
          return Err(Error::Schema(format!(
            "constraint `{}` has no columns",
            constraint.name
          )));
        }
      },
    }
  }

  for index in &table.indexes {
    validate_index(schema, index, Some(table), diagnostics)?;
  }
  validate_partitions(table)?;
  Ok(())
}

fn validate_foreign_key(
  schema: &ir::Schema,
  table: &ir::Table,
  constraint: &ir::Constraint,
  reference: &ir::ForeignKey,
) -> Result<()> {
  let target = schema.tables.get(&reference.table).ok_or_else(|| {
    Error::Schema(format!(
      "foreign key `{}` on `{}` references missing table `{}`",
      constraint.name, table.name, reference.table
    ))
  })?;
  if reference.columns.is_empty() {
    return Err(Error::Schema(format!(
      "foreign key `{}` on `{}` has no target columns",
      constraint.name, table.name
    )));
  }
  if reference.columns.len() != constraint.columns.len() {
    return Err(Error::Schema(format!(
      "foreign key `{}` on `{}` has different source and target column counts",
      constraint.name, table.name
    )));
  }

  let mut source_types = Vec::new();
  for column in &constraint.columns {
    let source = table.columns.get(column).ok_or_else(|| {
      Error::Schema(format!(
        "foreign key `{}` references missing column `{column}`",
        constraint.name
      ))
    })?;
    source_types.push(source.ty.clone());
  }
  let mut target_types = Vec::new();
  for column in &reference.columns {
    let target_column = target.columns.get(column).ok_or_else(|| {
      Error::Schema(format!(
        "foreign key `{}` references missing target column `{}.{}`",
        constraint.name, reference.table, column
      ))
    })?;
    target_types.push(target_column.ty.clone());
  }
  if source_types != target_types {
    return Err(Error::Schema(format!(
      "foreign key `{}` on `{}` has incompatible column types",
      constraint.name, table.name
    )));
  }

  let unique = target
    .primary_key
    .as_ref()
    .is_some_and(|columns| columns == &reference.columns)
    || target.constraints.iter().any(|candidate| {
      matches!(
        candidate.kind,
        ir::ConstraintType::PrimaryKey | ir::ConstraintType::Unique
      ) && candidate.columns == reference.columns
    });
  if !unique {
    return Err(Error::Schema(format!(
      "foreign key `{}` target `{}` does not have a primary or unique key on {:?}",
      constraint.name, reference.table, reference.columns
    )));
  }
  Ok(())
}

fn validate_index(
  schema: &ir::Schema,
  index: &ir::Index,
  table: Option<&ir::Table>,
  diagnostics: &mut Diagnostics,
) -> Result<()> {
  check_qualified(&index.name, diagnostics);
  if index.columns.is_empty() {
    return Err(Error::Schema(format!("index `{}` has no columns", index.name)));
  }
  for element in &index.columns {
    if element.column.is_some() == element.expr.is_some() {
      return Err(Error::Schema(format!(
        "index `{}` element must set exactly one of column or expr",
        index.name
      )));
    }
    if let Some(column) = &element.column {
      let exists = table.is_some_and(|table| table.columns.contains_key(column))
        || schema
          .views
          .get(&index.table)
          .is_some_and(|view| view.materialized);
      if !exists {
        diagnostics.warnings.push(format!(
          "index `{}` references column `{column}` that is not declared on `{}`",
          index.name, index.table
        ));
      }
    }
  }
  if let Some(table) = table {
    for include in &index.include {
      if !table.columns.contains_key(include) {
        diagnostics.warnings.push(format!(
          "index `{}` includes undeclared column `{include}`",
          index.name
        ));
      }
    }
  }
  Ok(())
}

fn validate_partitions(table: &ir::Table) -> Result<()> {
  let Some(strategy) = &table.partition_by else {
    if !table.partitions.is_empty() {
      return Err(Error::Schema(format!(
        "table `{}` declares partitions without `partition_by`",
        table.name
      )));
    }
    return Ok(());
  };

  if !matches!(strategy.strategy.as_str(), "range" | "list" | "hash") {
    return Err(Error::Schema(format!(
      "table `{}` has invalid partition strategy `{}`",
      table.name, strategy.strategy
    )));
  }
  for column in &strategy.columns {
    if !table.columns.contains_key(column) {
      return Err(Error::Schema(format!(
        "table `{}` partitions by missing column `{column}`",
        table.name
      )));
    }
  }

  let mut default_count = 0;
  let mut ranges = Vec::new();
  for partition in &table.partitions {
    match strategy.strategy.as_str() {
      "range" => {
        if partition.bound.default {
          default_count += 1;
          continue;
        }
        let from = partition.bound.from.as_ref();
        let to = partition.bound.to.as_ref();
        let min = partition.bound.min;
        let max = partition.bound.max;
        if min && (from.is_some() || to.is_some() || max) {
          return Err(Error::Schema(format!(
            "partition `{}` mixes MINVALUE with explicit bounds",
            partition.name
          )));
        }
        if max && to.is_some() {
          return Err(Error::Schema(format!(
            "partition `{}` mixes MAXVALUE with an end bound",
            partition.name
          )));
        }
        if from.is_none() && !min {
          return Err(Error::Schema(format!(
            "range partition `{}` has no start bound",
            partition.name
          )));
        }
        if to.is_none() && !max {
          return Err(Error::Schema(format!(
            "range partition `{}` has no end bound",
            partition.name
          )));
        }
        ranges.push((partition.name.clone(), from, to));
      },
      "list" => {
        if partition.bound.values.is_empty() && !partition.bound.default {
          return Err(Error::Schema(format!(
            "list partition `{}` has no values",
            partition.name
          )));
        }
        if partition.bound.default {
          default_count += 1;
        }
      },
      "hash" => {
        if partition.bound.default {
          return Err(Error::Schema(format!(
            "hash partition `{}` cannot be default",
            partition.name
          )));
        }
        let modulus = partition
          .bound
          .modulus
          .ok_or_else(|| Error::Schema(format!("hash partition `{}` has no modulus", partition.name)))?;
        let remainder = partition
          .bound
          .remainder
          .ok_or_else(|| Error::Schema(format!("hash partition `{}` has no remainder", partition.name)))?;
        if modulus <= 0 || remainder < 0 || remainder >= modulus {
          return Err(Error::Schema(format!(
            "hash partition `{}` has invalid modulus/remainder",
            partition.name
          )));
        }
      },
      _ => unreachable!(),
    }
  }
  if default_count > 1 {
    return Err(Error::Schema(format!(
      "table `{}` has more than one default partition",
      table.name
    )));
  }

  for (index, (name, from, to)) in ranges.iter().enumerate() {
    for (other_name, other_from, other_to) in ranges.iter().skip(index + 1) {
      let Some(from) = from else { continue };
      let Some(to) = to else { continue };
      let Some(other_from) = other_from else { continue };
      let Some(other_to) = other_to else { continue };
      let starts_before_end = scalar_lt(from, other_to);
      let other_starts_before_end = scalar_lt(other_from, to);
      if starts_before_end && other_starts_before_end {
        return Err(Error::Schema(format!(
          "range partitions `{name}` and `{other_name}` overlap"
        )));
      }
    }
  }
  Ok(())
}

fn scalar_lt(left: &ir::Scalar, right: &ir::Scalar) -> bool {
  left
    .to_sql()
    .trim_matches('\'')
    .cmp(right.to_sql().trim_matches('\''))
    .is_lt()
}

fn validate_grant(grant: &ir::Grant) -> Result<()> {
  if grant.to.is_empty() {
    return Err(Error::Schema("grant has no grantees".to_string()));
  }
  if grant.privileges.is_empty() {
    return Err(Error::Schema("grant has no privileges".to_string()));
  }
  let object = grant.on.split_whitespace().next().unwrap_or("");
  let allowed = allowed_privileges(object);
  for privilege in &grant.privileges {
    let privilege = privilege.to_ascii_lowercase();
    if privilege == "all" || privilege == "all privileges" {
      continue;
    }
    if !allowed.contains(privilege.as_str()) {
      return Err(Error::Schema(format!(
        "privilege `{privilege}` is not valid for `{}`",
        grant.on
      )));
    }
  }
  Ok(())
}

fn allowed_privileges(object: &str) -> BTreeSet<&'static str> {
  match object {
    "database" => ["connect", "create", "temporary", "temp", "all"]
      .into_iter()
      .collect(),
    "schema" => ["usage", "create", "all"].into_iter().collect(),
    "table" | "all" => [
      "select",
      "insert",
      "update",
      "delete",
      "truncate",
      "references",
      "trigger",
    ]
    .into_iter()
    .collect(),
    "sequence" => ["usage", "select", "update"].into_iter().collect(),
    "function" | "procedure" | "routine" => ["execute"].into_iter().collect(),
    "type" | "domain" => ["usage"].into_iter().collect(),
    _ => [
      "select", "insert", "update", "delete", "usage", "execute", "create", "connect",
    ]
    .into_iter()
    .collect(),
  }
}

fn validate_default_privilege(privilege: &ir::DefaultPrivilege) -> Result<()> {
  if privilege.to.is_empty() {
    return Err(Error::Schema("default privilege has no grantees".to_string()));
  }
  if privilege.privileges.is_empty() {
    return Err(Error::Schema("default privilege has no privileges".to_string()));
  }
  if !matches!(
    privilege.on_type.as_str(),
    "tables" | "sequences" | "functions" | "types" | "schemas"
  ) {
    return Err(Error::Schema(format!(
      "default privilege has invalid object type `{}`",
      privilege.on_type
    )));
  }
  Ok(())
}

fn check_type(schema: &ir::Schema, ty: &PgType, context: &str, diagnostics: &mut Diagnostics) {
  let TypeBase::Custom(name) = &ty.base else {
    return;
  };
  // Unqualified custom types resolve against the project default schema; the
  // resolver stores every type definition under its qualified name.
  let qualified = name
    .schema
    .is_none()
    .then(|| ir::QualifiedName::new(Some(schema.project.default_schema.clone()), &name.name));
  let defined = schema.enums.contains_key(name)
    || schema.domains.contains_key(name)
    || schema.composites.contains_key(name)
    || schema.ranges.contains_key(name)
    || qualified.as_ref().is_some_and(|qualified| {
      schema.enums.contains_key(qualified)
        || schema.domains.contains_key(qualified)
        || schema.composites.contains_key(qualified)
        || schema.ranges.contains_key(qualified)
    });
  if !defined {
    diagnostics
      .warnings
      .push(format!("type `{context}` uses external or unknown type `{name}`"));
  }
}

fn check_qualified(name: &ir::QualifiedName, diagnostics: &mut Diagnostics) {
  if let Some(schema) = &name.schema {
    check_identifier(schema, diagnostics);
  }
  check_identifier(&name.name, diagnostics);
}

fn check_identifier(name: &str, diagnostics: &mut Diagnostics) {
  if name.is_empty() {
    diagnostics
      .warnings
      .push("empty identifier will be rejected by Postgres".to_string());
  }
  if name.len() > 63 {
    diagnostics
      .warnings
      .push(format!("identifier `{name}` is longer than 63 bytes"));
  }
  if name.contains(';') || name.contains('\n') || name.contains('\r') {
    diagnostics.warnings.push(format!(
      "identifier `{name}` contains a control or statement separator"
    ));
  }
}

fn check_dollar_quotes(sql: &str, name: &str) -> Result<()> {
  let mut tags = Vec::new();
  let bytes = sql.as_bytes();
  let mut index = 0;
  while index < bytes.len() {
    if bytes[index] != b'$' {
      index += 1;
      continue;
    }
    let start = index;
    index += 1;
    while index < bytes.len() && (bytes[index].is_ascii_alphanumeric() || bytes[index] == b'_') {
      index += 1;
    }
    if index < bytes.len() && bytes[index] == b'$' {
      let tag = &sql[start..=index];
      index += 1;
      if let Some(position) = tags.iter().position(|existing| *existing == tag) {
        tags.remove(position);
      } else {
        tags.push(tag);
      }
    }
  }
  if tags.is_empty() {
    Ok(())
  } else {
    Err(Error::Schema(format!(
      "raw block `{name}` has unbalanced dollar quotes"
    )))
  }
}

#[cfg(test)]
mod tests;
