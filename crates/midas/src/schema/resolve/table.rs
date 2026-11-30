//! Lower tables, columns, constraints, and indexes.

use super::helpers::{
  lower_default,
  lower_scalar,
  lower_scalar_map,
};
use super::{
  resolve_in_schema,
  resolve_name,
};
use indexmap::IndexMap;

use crate::schema::expr::SqlExpr;
use crate::schema::types::PgType;
use crate::schema::{
  ast,
  ir,
  naming,
};
use crate::{
  Error,
  Result,
};

pub(super) fn lower_table(
  default_schema: &str,
  name: ir::QualifiedName,
  item: ast::Table,
) -> Result<ir::Table> {
  let mut primary_key = item.primary_key;
  let mut constraints = Vec::new();
  let mut indexes = Vec::new();
  let mut columns = IndexMap::new();

  for column in item.column {
    if column.primary_key.unwrap_or(false) {
      match &primary_key {
        Some(existing) if existing != &vec![column.name.clone()] => {
          return Err(Error::Schema(format!(
            "table `{name}` declares more than one primary key"
          )));
        },
        Some(_) => {},
        None => primary_key = Some(vec![column.name.clone()]),
      }
    }

    if let Some(unique) = column.unique {
      let (constraint_name, nulls_not_distinct) = match unique {
        ast::BoolOrUnique::Bool(false) => (None, false),
        ast::BoolOrUnique::Bool(true) => (
          Some(naming::unique(&name.name, std::slice::from_ref(&column.name))),
          false,
        ),
        ast::BoolOrUnique::Table(unique) => (
          Some(
            unique
              .name
              .unwrap_or_else(|| naming::unique(&name.name, std::slice::from_ref(&column.name))),
          ),
          unique.nulls_not_distinct.unwrap_or(false),
        ),
      };
      if let Some(constraint_name) = constraint_name {
        constraints.push(ir::Constraint {
          name: constraint_name,
          kind: ir::ConstraintType::Unique,
          columns: vec![column.name.clone()],
          references: None,
          on_delete: None,
          on_update: None,
          match_type: None,
          deferrable: false,
          initially_deferred: false,
          not_valid: false,
          expr: None,
          nulls_not_distinct,
          no_inherit: false,
          method: None,
          elements: Vec::new(),
          where_clause: None,
        });
      }
    }

    if let Some(index) = column.index {
      match index {
        ast::BoolOrIndex::Bool(false) => {},
        ast::BoolOrIndex::Bool(true) => indexes.push(ir::Index {
          name: resolve_in_schema(
            name.schema.clone(),
            &naming::index(&name.name, std::slice::from_ref(&column.name)),
          ),
          table: name.clone(),
          method: None,
          unique: false,
          columns: vec![ir::IndexElement {
            column: Some(column.name.clone()),
            expr: None,
            order: None,
            nulls: None,
            opclass: None,
            collation: None,
          }],
          include: Vec::new(),
          where_clause: None,
          with: Default::default(),
          tablespace: None,
          concurrent: false,
          nulls_not_distinct: false,
        }),
        ast::BoolOrIndex::Table(index) => {
          let index_name = index
            .name
            .unwrap_or_else(|| naming::index(&name.name, std::slice::from_ref(&column.name)));
          indexes.push(ir::Index {
            name: resolve_in_schema(name.schema.clone(), &index_name),
            table: name.clone(),
            method: index.method,
            unique: index.unique.unwrap_or(false),
            columns: vec![ir::IndexElement {
              column: Some(column.name.clone()),
              expr: None,
              order: None,
              nulls: None,
              opclass: None,
              collation: None,
            }],
            include: index.include.unwrap_or_default(),
            where_clause: index.where_clause.map(SqlExpr::new).transpose()?,
            with: Default::default(),
            tablespace: None,
            concurrent: false,
            nulls_not_distinct: false,
          });
        },
      }
    }

    if let Some(reference) = column.references {
      let reference = lower_reference(default_schema, reference)?;
      constraints.push(ir::Constraint {
        name: naming::foreign_key(&name.name, std::slice::from_ref(&column.name)),
        kind: ir::ConstraintType::ForeignKey,
        columns: vec![column.name.clone()],
        references: Some(reference.foreign_key),
        on_delete: reference.on_delete,
        on_update: reference.on_update,
        match_type: reference.match_type,
        deferrable: false,
        initially_deferred: false,
        not_valid: false,
        expr: None,
        nulls_not_distinct: false,
        no_inherit: false,
        method: None,
        elements: Vec::new(),
        where_clause: None,
      });
    }

    if let Some(check) = column.check {
      let checks = match check {
        ast::CheckShorthand::String(expr) => vec![(None, expr, false, false)],
        ast::CheckShorthand::List(exprs) => {
          exprs.into_iter().map(|expr| (None, expr, false, false)).collect()
        },
        ast::CheckShorthand::Table(options) => {
          vec![(
            options.name,
            options.expr,
            options.no_inherit.unwrap_or(false),
            options.not_valid.unwrap_or(false),
          )]
        },
      };
      for (check_name, expr, no_inherit, not_valid) in checks {
        constraints.push(ir::Constraint {
          name: check_name.unwrap_or_else(|| naming::check(&name.name, Some(&column.name))),
          kind: ir::ConstraintType::Check,
          columns: vec![column.name.clone()],
          references: None,
          on_delete: None,
          on_update: None,
          match_type: None,
          deferrable: false,
          initially_deferred: false,
          not_valid,
          expr: Some(SqlExpr::new(expr)?),
          nulls_not_distinct: false,
          no_inherit,
          method: None,
          elements: Vec::new(),
          where_clause: None,
        });
      }
    }

    let identity = match column.identity {
      None => None,
      Some(ast::BoolOrIdentity::Bool(false)) => None,
      Some(ast::BoolOrIdentity::Bool(true)) => Some(ir::Identity {
        always: false,
        start: None,
        increment: None,
        min_value: None,
        max_value: None,
        cache: None,
        cycle: false,
      }),
      Some(ast::BoolOrIdentity::Table(identity)) => Some(ir::Identity {
        always: identity.always.unwrap_or(false),
        start: identity.start,
        increment: identity.increment,
        min_value: identity.min_value,
        max_value: identity.max_value,
        cache: identity.cache,
        cycle: identity.cycle.unwrap_or(false),
      }),
    };

    let ir_column = ir::Column {
      name: column.name.clone(),
      ty: PgType::parse(&column.ty)?,
      nullable: column.nullable.unwrap_or(true),
      default: column.default.map(lower_default).transpose()?,
      identity,
      generated: column
        .generated
        .map(|generated| -> Result<ir::Generated> {
          Ok(ir::Generated {
            expr: SqlExpr::new(generated.expr)?,
            stored: generated.stored.unwrap_or(true),
          })
        })
        .transpose()?,
      using: column.using.map(SqlExpr::new).transpose()?,
      collation: column
        .collation
        .as_deref()
        .map(|name| resolve_name(default_schema, None, name)),
      compression: column.compression,
      storage: column.storage,
      comment: column.comment,
      was: column.was,
    };
    if columns.insert(column.name.clone(), ir_column).is_some() {
      return Err(Error::Schema(format!(
        "duplicate column `{}` in table `{name}`",
        column.name
      )));
    }
  }

  for constraint in item.constraint {
    constraints.push(lower_constraint(default_schema, &name, constraint)?);
  }
  for index in item.index {
    indexes.push(lower_index(default_schema, &name, index)?);
  }

  let mut partitions = Vec::new();
  for partition in item.partition {
    partitions.push(ir::Partition {
      name: partition.name,
      bound: ir::PartitionBound {
        from: partition.bound.from.map(lower_scalar),
        to: partition.bound.to.map(lower_scalar),
        min: partition.bound.min.unwrap_or(false),
        max: partition.bound.max.unwrap_or(false),
        default: partition.bound.default.unwrap_or(false),
        values: partition.bound.values.into_iter().map(lower_scalar).collect(),
        modulus: partition.bound.modulus,
        remainder: partition.bound.remainder,
      },
    });
  }

  Ok(ir::Table {
    name,
    comment: item.comment,
    primary_key,
    unlogged: item.unlogged.unwrap_or(false),
    row_level_security: item.row_level_security.unwrap_or(false),
    force_row_level_security: item.force_row_level_security.unwrap_or(false),
    replica_identity: item.replica_identity,
    tablespace: item.tablespace,
    access_method: item.access_method,
    options: lower_scalar_map(item.options),
    inherits: item
      .inherits
      .iter()
      .map(|name| resolve_name(default_schema, None, name))
      .collect(),
    columns,
    constraints,
    indexes,
    partition_by: item.partition_by.map(|partition| ir::PartitionBy {
      strategy: partition.strategy.to_ascii_lowercase(),
      columns: partition.columns,
    }),
    partitions,
    was: item.was,
  })
}

fn lower_constraint(
  default_schema: &str,
  table: &ir::QualifiedName,
  item: ast::Constraint,
) -> Result<ir::Constraint> {
  let kind = match item.kind {
    ast::ConstraintType::PrimaryKey => ir::ConstraintType::PrimaryKey,
    ast::ConstraintType::Unique => ir::ConstraintType::Unique,
    ast::ConstraintType::Check => ir::ConstraintType::Check,
    ast::ConstraintType::ForeignKey => ir::ConstraintType::ForeignKey,
    ast::ConstraintType::Exclude => ir::ConstraintType::Exclude,
  };
  let name = item.name.unwrap_or_else(|| match kind {
    ir::ConstraintType::PrimaryKey => naming::primary_key(&table.name),
    ir::ConstraintType::Unique => naming::unique(&table.name, &item.columns),
    ir::ConstraintType::ForeignKey => naming::foreign_key(&table.name, &item.columns),
    ir::ConstraintType::Check => naming::check(&table.name, item.columns.first().map(String::as_str)),
    ir::ConstraintType::Exclude => naming::check(&table.name, item.columns.first().map(String::as_str)),
  });

  let reference = item
    .references
    .map(|reference| lower_reference(default_schema, ast::StringOrReference::Table(reference)))
    .transpose()?;
  let elements = item
    .elements
    .into_iter()
    .map(|element| {
      Ok(ir::ExcludeElement {
        column: element.column,
        expr: element.expr.map(SqlExpr::new).transpose()?,
        operator: element.operator,
        opclass: element.opclass,
      })
    })
    .collect::<Result<Vec<_>>>()?;

  Ok(ir::Constraint {
    name,
    kind,
    columns: item.columns,
    references: reference.as_ref().map(|reference| reference.foreign_key.clone()),
    on_delete: item.on_delete.or_else(|| {
      reference
        .as_ref()
        .and_then(|reference| reference.on_delete.clone())
    }),
    on_update: item.on_update.or_else(|| {
      reference
        .as_ref()
        .and_then(|reference| reference.on_update.clone())
    }),
    match_type: item.match_type.or_else(|| {
      reference
        .as_ref()
        .and_then(|reference| reference.match_type.clone())
    }),
    deferrable: item.deferrable.unwrap_or(false),
    initially_deferred: item.initially_deferred.unwrap_or(false),
    not_valid: item.not_valid.unwrap_or(false),
    expr: item.expr.map(SqlExpr::new).transpose()?,
    nulls_not_distinct: item.nulls_not_distinct.unwrap_or(false),
    no_inherit: item.no_inherit.unwrap_or(false),
    method: item.method,
    elements,
    where_clause: item.where_clause.map(SqlExpr::new).transpose()?,
  })
}

struct LoweredReference {
  foreign_key: ir::ForeignKey,
  on_delete: Option<String>,
  on_update: Option<String>,
  match_type: Option<String>,
}

fn lower_reference(default_schema: &str, reference: ast::StringOrReference) -> Result<LoweredReference> {
  match reference {
    ast::StringOrReference::String(raw) => {
      let (table, columns) = parse_reference_string(&raw)?;
      Ok(LoweredReference {
        foreign_key: ir::ForeignKey {
          table: resolve_name(default_schema, None, &table),
          columns,
        },
        on_delete: None,
        on_update: None,
        match_type: None,
      })
    },
    ast::StringOrReference::Table(reference) => {
      let mut columns = reference.columns;
      if columns.is_empty() {
        if let Some(column) = reference.column {
          columns.push(column);
        }
      }
      Ok(LoweredReference {
        foreign_key: ir::ForeignKey {
          table: resolve_name(default_schema, reference.schema, &reference.table),
          columns,
        },
        on_delete: reference.on_delete,
        on_update: reference.on_update,
        match_type: reference.match_type,
      })
    },
  }
}

fn parse_reference_string(raw: &str) -> Result<(String, Vec<String>)> {
  let raw = raw.trim();
  let Some(open) = raw.find('(') else {
    return Ok((raw.to_string(), Vec::new()));
  };
  if !raw.ends_with(')') {
    return Err(Error::Schema(format!("invalid references shorthand `{raw}`")));
  }
  let table = raw[..open].trim().to_string();
  let columns = raw[open + 1..raw.len() - 1]
    .split(',')
    .map(|column| column.trim().to_string())
    .filter(|column| !column.is_empty())
    .collect();
  Ok((table, columns))
}

pub(super) fn lower_index(
  default_schema: &str,
  table: &ir::QualifiedName,
  item: ast::Index,
) -> Result<ir::Index> {
  let mut columns = Vec::new();
  for (position, column) in item.columns.into_iter().enumerate() {
    let element = match column {
      ast::IndexColumn::String(column) => ir::IndexElement {
        column: Some(column),
        expr: None,
        order: None,
        nulls: None,
        opclass: None,
        collation: None,
      },
      ast::IndexColumn::Table(column) => ir::IndexElement {
        column: column.column,
        expr: column.expr.map(SqlExpr::new).transpose()?,
        order: column.order,
        nulls: column.nulls,
        opclass: column.opclass,
        collation: column
          .collation
          .as_deref()
          .map(|name| resolve_name(default_schema, None, name)),
      },
    };
    if element.column.is_some() == element.expr.is_some() {
      return Err(Error::Schema(format!(
        "index on `{table}` element {position} must set exactly one of `column` or `expr`"
      )));
    }
    columns.push(element);
  }

  let name = item.name.unwrap_or_else(|| {
    let names = columns
      .iter()
      .enumerate()
      .map(|(position, element)| {
        element
          .column
          .clone()
          .unwrap_or_else(|| format!("expr{position}"))
      })
      .collect::<Vec<_>>();
    naming::index(&table.name, &names)
  });

  Ok(ir::Index {
    name: resolve_in_schema(table.schema.clone(), &name),
    table: table.clone(),
    method: item.method,
    unique: item.unique.unwrap_or(false),
    columns,
    include: item.include,
    where_clause: item.where_clause.map(SqlExpr::new).transpose()?,
    with: lower_scalar_map(item.with),
    tablespace: item.tablespace,
    concurrent: item.concurrent.unwrap_or(false),
    nulls_not_distinct: item.nulls_not_distinct.unwrap_or(false),
  })
}
