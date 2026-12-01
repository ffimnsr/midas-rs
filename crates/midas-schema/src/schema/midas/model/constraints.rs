//! Constraint, index, and partition attribute lowering.

use std::collections::BTreeMap;
use std::path::Path;

use super::{
  empty_constraint,
  missing_argument,
  take_named_bool,
  take_named_i64,
  take_named_string,
  take_string_array,
};
use crate::schema::ast;
use crate::schema::midas::diag::{
  error,
  Span,
};
use crate::schema::midas::lower::{
  as_scalar,
  as_scalar_map,
  as_string,
  required_string,
  Args,
};
use crate::schema::midas::parser::{
  Attr,
  Value,
};
use crate::Result;

pub(super) fn lower_index(path: &Path, attr: &Attr) -> Result<ast::Index> {
  let mut args = Args::new(path, attr);
  let columns = args
    .first()
    .ok_or_else(|| missing_argument(path, attr.span, "@@index", "columns"))?;
  if args.positional_count() != 1 {
    return Err(error(
      path,
      attr.span,
      "@@index",
      "`@@index` takes a single positional column array",
    ));
  }
  let columns = lower_index_columns(path, columns.0, columns.1)?;
  let method = take_named_string(&mut args, "method", path, "@@index")?;
  let unique = take_named_bool(&mut args, "unique", path, "@@index")?;
  let include = take_string_array(&mut args, "include", None, path, "@@index")?.unwrap_or_default();
  let where_clause = take_named_string(&mut args, "where", path, "@@index")?;
  let with = match args.named("with") {
    Some((value, span)) => as_scalar_map(&value, path, span, "@@index")?,
    None => BTreeMap::new(),
  };
  let tablespace = take_named_string(&mut args, "tablespace", path, "@@index")?;
  let concurrent = take_named_bool(&mut args, "concurrent", path, "@@index")?;
  let nulls_not_distinct = take_named_bool(&mut args, "nullsNotDistinct", path, "@@index")?;
  let name = take_named_string(&mut args, "name", path, "@@index")?;
  args.finish()?;
  Ok(ast::Index {
    name,
    method,
    unique,
    columns,
    include,
    where_clause,
    with,
    tablespace,
    concurrent,
    nulls_not_distinct,
  })
}

pub(super) fn lower_index_columns(path: &Path, value: &Value, span: Span) -> Result<Vec<ast::IndexColumn>> {
  let Value::Array(values) = value else {
    return Err(error(
      path,
      span,
      value.type_name(),
      "expected an array of index elements",
    ));
  };
  values
    .iter()
    .map(|value| match value {
      Value::Str(name) => Ok(ast::IndexColumn::String(name.clone())),
      Value::Object(entries) => {
        let mut spec = ast::IndexColumnSpec {
          column: None,
          expr: None,
          order: None,
          nulls: None,
          opclass: None,
          collation: None,
        };
        for (key, key_span, value) in entries {
          let text = as_string(value, path, *key_span, "index element")?;
          match key.as_str() {
            "column" => spec.column = Some(text),
            "expr" => spec.expr = Some(text),
            "order" => spec.order = Some(text),
            "nulls" => spec.nulls = Some(text),
            "opclass" => spec.opclass = Some(text),
            "collation" => spec.collation = Some(text),
            other => {
              return Err(error(
                path,
                *key_span,
                other,
                format!("unknown index element key `{other}`"),
              ));
            },
          }
        }
        Ok(ast::IndexColumn::Table(spec))
      },
      other => Err(error(
        path,
        span,
        other.type_name(),
        "index elements must be strings or objects",
      )),
    })
    .collect()
}

pub(super) fn lower_unique(path: &Path, attr: &Attr) -> Result<ast::Constraint> {
  let mut args = Args::new(path, attr);
  let columns = take_string_array(&mut args, "columns", Some(0), path, "@@unique")?
    .ok_or_else(|| missing_argument(path, attr.span, "@@unique", "columns"))?;
  let name = take_named_string(&mut args, "name", path, "@@unique")?;
  let nulls_not_distinct = take_named_bool(&mut args, "nullsNotDistinct", path, "@@unique")?;
  let not_valid = take_named_bool(&mut args, "notValid", path, "@@unique")?;
  let no_inherit = take_named_bool(&mut args, "noInherit", path, "@@unique")?;
  args.finish()?;
  let mut constraint = empty_constraint(ast::ConstraintType::Unique);
  constraint.columns = columns;
  constraint.name = name;
  constraint.nulls_not_distinct = nulls_not_distinct;
  constraint.not_valid = not_valid;
  constraint.no_inherit = no_inherit;
  Ok(constraint)
}

pub(super) fn lower_check(path: &Path, attr: &Attr) -> Result<ast::Constraint> {
  let mut args = Args::new(path, attr);
  let expr = required_string(&mut args, "expr", Some(0), path, "@@check")?;
  let name = take_named_string(&mut args, "name", path, "@@check")?;
  let not_valid = take_named_bool(&mut args, "notValid", path, "@@check")?;
  let no_inherit = take_named_bool(&mut args, "noInherit", path, "@@check")?;
  args.finish()?;
  let mut constraint = empty_constraint(ast::ConstraintType::Check);
  constraint.expr = Some(expr);
  constraint.name = name;
  constraint.not_valid = not_valid;
  constraint.no_inherit = no_inherit;
  Ok(constraint)
}

pub(super) fn lower_foreign_key(path: &Path, attr: &Attr) -> Result<ast::Constraint> {
  let mut args = Args::new(path, attr);
  let columns = take_string_array(&mut args, "columns", Some(0), path, "@@foreignKey")?
    .ok_or_else(|| missing_argument(path, attr.span, "@@foreignKey", "columns"))?;
  let table = required_string(&mut args, "table", Some(1), path, "@@foreignKey")?;
  let target_columns = take_string_array(&mut args, "targetColumns", None, path, "@@foreignKey")?;
  let schema = take_named_string(&mut args, "schema", path, "@@foreignKey")?;
  let name = take_named_string(&mut args, "name", path, "@@foreignKey")?;
  let on_delete = take_named_string(&mut args, "onDelete", path, "@@foreignKey")?;
  let on_update = take_named_string(&mut args, "onUpdate", path, "@@foreignKey")?;
  let match_type = take_named_string(&mut args, "match", path, "@@foreignKey")?;
  let deferrable = take_named_bool(&mut args, "deferrable", path, "@@foreignKey")?;
  let initially_deferred = take_named_bool(&mut args, "initiallyDeferred", path, "@@foreignKey")?;
  let not_valid = take_named_bool(&mut args, "notValid", path, "@@foreignKey")?;
  args.finish()?;
  let mut constraint = empty_constraint(ast::ConstraintType::ForeignKey);
  constraint.columns = columns;
  constraint.references = Some(ast::Reference {
    schema,
    table,
    columns: target_columns.unwrap_or_default(),
    column: None,
    on_delete: on_delete.clone(),
    on_update: on_update.clone(),
    match_type: match_type.clone(),
  });
  constraint.name = name;
  constraint.on_delete = on_delete;
  constraint.on_update = on_update;
  constraint.match_type = match_type;
  constraint.deferrable = deferrable;
  constraint.initially_deferred = initially_deferred;
  constraint.not_valid = not_valid;
  Ok(constraint)
}

pub(super) fn lower_exclude(path: &Path, attr: &Attr) -> Result<ast::Constraint> {
  let mut args = Args::new(path, attr);
  let (elements, span) = args
    .first()
    .ok_or_else(|| missing_argument(path, attr.span, "@@exclude", "elements"))?;
  if args.positional_count() != 1 {
    return Err(error(
      path,
      attr.span,
      "@@exclude",
      "`@@exclude` takes a single positional element array",
    ));
  }
  let elements = lower_exclude_elements(path, elements, span)?;
  let method = take_named_string(&mut args, "method", path, "@@exclude")?;
  let where_clause = take_named_string(&mut args, "where", path, "@@exclude")?;
  let name = take_named_string(&mut args, "name", path, "@@exclude")?;
  let deferrable = take_named_bool(&mut args, "deferrable", path, "@@exclude")?;
  let initially_deferred = take_named_bool(&mut args, "initiallyDeferred", path, "@@exclude")?;
  let not_valid = take_named_bool(&mut args, "notValid", path, "@@exclude")?;
  args.finish()?;
  let mut constraint = empty_constraint(ast::ConstraintType::Exclude);
  constraint.elements = elements;
  constraint.method = method;
  constraint.where_clause = where_clause;
  constraint.name = name;
  constraint.deferrable = deferrable;
  constraint.initially_deferred = initially_deferred;
  constraint.not_valid = not_valid;
  Ok(constraint)
}

pub(super) fn lower_exclude_elements(
  path: &Path,
  value: &Value,
  span: Span,
) -> Result<Vec<ast::ExcludeElement>> {
  let Value::Array(values) = value else {
    return Err(error(
      path,
      span,
      value.type_name(),
      "expected an array of exclusion elements",
    ));
  };
  let mut elements = Vec::new();
  for value in values {
    let Value::Object(entries) = value else {
      return Err(error(
        path,
        span,
        value.type_name(),
        "exclusion elements must be objects",
      ));
    };
    let mut element = ast::ExcludeElement {
      column: None,
      expr: None,
      operator: String::new(),
      opclass: None,
    };
    for (key, key_span, value) in entries {
      match key.as_str() {
        "operator" => element.operator = as_string(value, path, *key_span, "operator")?,
        "column" => element.column = Some(as_string(value, path, *key_span, "column")?),
        "expr" => element.expr = Some(as_string(value, path, *key_span, "expr")?),
        "opclass" => element.opclass = Some(as_string(value, path, *key_span, "opclass")?),
        other => {
          return Err(error(
            path,
            *key_span,
            other,
            format!("unknown exclusion element key `{other}`"),
          ));
        },
      }
    }
    if element.operator.is_empty() {
      return Err(error(
        path,
        span,
        "operator",
        "exclusion elements require an `operator`",
      ));
    }
    elements.push(element);
  }
  Ok(elements)
}

pub(super) fn lower_partition(path: &Path, attr: &Attr) -> Result<ast::Partition> {
  let mut args = Args::new(path, attr);
  let name = required_string(&mut args, "name", Some(0), path, "@@partition")?;
  let from = match args.named("from") {
    Some((value, span)) => Some(as_scalar(&value, path, span, "@@partition")?),
    None => None,
  };
  let to = match args.named("to") {
    Some((value, span)) => Some(as_scalar(&value, path, span, "@@partition")?),
    None => None,
  };
  let min = take_named_bool(&mut args, "min", path, "@@partition")?;
  let max = take_named_bool(&mut args, "max", path, "@@partition")?;
  let default = take_named_bool(&mut args, "default", path, "@@partition")?;
  let values = match args.named("values") {
    Some((value, span)) => {
      let Value::Array(values) = value else {
        return Err(error(
          path,
          span,
          value.type_name(),
          "expected an array of partition values",
        ));
      };
      let mut scalars = Vec::new();
      for value in &values {
        scalars.push(as_scalar(value, path, span, "@@partition")?);
      }
      scalars
    },
    None => Vec::new(),
  };
  let modulus = take_named_i64(&mut args, "modulus", path, "@@partition")?;
  let remainder = take_named_i64(&mut args, "remainder", path, "@@partition")?;
  args.finish()?;
  Ok(ast::Partition {
    name,
    bound: ast::PartitionBound {
      from,
      to,
      min,
      max,
      default,
      values,
      modulus,
      remainder,
    },
  })
}

pub(super) fn lower_scalar_map(path: &Path, attr: &Attr) -> Result<BTreeMap<String, ast::Scalar>> {
  let args = Args::new(path, attr);
  if let Some((value, span)) = args.first() {
    let map = as_scalar_map(value, path, span, &format!("@@{}", attr.name))?;
    args.finish()?;
    return Ok(map);
  }
  let mut map = BTreeMap::new();
  for arg in &attr.args {
    let Some(name) = &arg.name else {
      return Err(error(
        path,
        arg.span,
        &format!("@@{}", attr.name),
        "expected an object or named scalar arguments",
      ));
    };
    map.insert(
      name.clone(),
      as_scalar(&arg.value, path, arg.span, &format!("@@{}", attr.name))?,
    );
  }
  Ok(map)
}
