//! SQL statement resolution against the schema IR.

use serde_json::{
  json,
  Value,
};
use sqlparser::ast::{
  Expr,
  SelectItem,
  Statement,
  TableFactor,
};
use sqlparser::dialect::PostgreSqlDialect;
use sqlparser::parser::Parser;

use crate::schema::ir::{
  Column,
  QualifiedName,
  Schema,
  Table,
};
use crate::schema::types::{
  BuiltinType,
  PgType,
};
use crate::{
  Error,
  Result,
};

use super::types::type_info;
use super::{
  query_hash,
  PreparedQuery,
  QuerySite,
};

pub(super) fn describe(schema: &Schema, site: &QuerySite) -> Result<PreparedQuery> {
  let dialect = PostgreSqlDialect {};
  let statements = Parser::parse_sql(&dialect, &site.sql)
    .map_err(|error| Error::Codegen(format!("cannot parse SQL `{}`: {error}", site.sql)))?;
  let statement = statements
    .first()
    .ok_or_else(|| Error::Codegen(format!("empty SQL in `{}`", site.file.to_string_lossy())))?;

  let mut resolver = Resolver {
    schema,
    parameters: vec![Value::String("Text".to_string()); max_placeholder(&site.sql)],
  };
  let mut columns = Vec::new();
  let mut nullable = Vec::new();
  match statement {
    Statement::Query(query) => {
      resolver.describe_select(query, &mut columns, &mut nullable)?;
    },
    Statement::Insert(insert) => {
      resolver.describe_insert(insert, &mut columns, &mut nullable)?;
    },
    Statement::Update {
      table,
      assignments,
      selection,
      returning,
      ..
    } => {
      resolver.describe_update(
        table,
        assignments,
        selection.as_ref(),
        returning.as_deref().unwrap_or(&[]),
        &mut columns,
        &mut nullable,
      )?;
    },
    Statement::Delete(delete) => {
      resolver.describe_delete(delete, &mut columns, &mut nullable)?;
    },
    _ => {
      return Err(Error::Codegen(format!(
        "unsupported statement for offline metadata: `{}`",
        site.sql
      )))
    },
  }

  let parameters = json!({ "Left": resolver.parameters });
  let hash = query_hash(&site.sql);
  let data = json!({
    "db_name": "PostgreSQL",
    "query": site.sql,
    "describe": {
      "columns": columns,
      "parameters": parameters,
      "nullable": nullable,
    },
    "hash": hash,
  });
  Ok(PreparedQuery {
    source: site.file.clone(),
    line: site.line,
    sql: site.sql.clone(),
    hash,
    data,
  })
}

struct Resolver<'a> {
  schema: &'a Schema,
  parameters: Vec<Value>,
}

impl<'a> Resolver<'a> {
  fn describe_select(
    &mut self,
    query: &sqlparser::ast::Query,
    columns: &mut Vec<Value>,
    nullable: &mut Vec<Value>,
  ) -> Result<()> {
    let sqlparser::ast::SetExpr::Select(select) = query.body.as_ref() else {
      return Err(Error::Codegen(
        "only simple SELECT statements are supported".to_string(),
      ));
    };

    let table = self.single_table(&select.from);
    for join in &select.from {
      for join in &join.joins {
        self.infer_join_parameters(&join.join_operator);
      }
    }

    for (index, item) in select.projection.iter().enumerate() {
      let (name, origin, pg_type, is_nullable) = self.resolve_select_item(table, item, index)?;
      let type_info = self.type_info(pg_type.as_ref());
      columns.push(json!({
        "ordinal": index,
        "name": name,
        "type_info": type_info,
        "origin": origin,
      }));
      nullable.push(is_nullable.map_or(Value::Null, Value::Bool));
    }

    if let Some(selection) = &select.selection {
      self.infer_expression_parameters(selection, table);
    }
    Ok(())
  }

  fn describe_insert(
    &mut self,
    insert: &sqlparser::ast::Insert,
    columns: &mut Vec<Value>,
    nullable: &mut Vec<Value>,
  ) -> Result<()> {
    let Some(name) = table_object_name(&insert.table) else {
      return Err(Error::Codegen("unsupported INSERT target".to_string()));
    };
    let Some(table) = self.lookup_table_object(name) else {
      return Err(Error::Codegen("INSERT target is not in the schema".to_string()));
    };
    let column_names = insert
      .columns
      .iter()
      .map(|column| column.value.clone())
      .collect::<Vec<_>>();

    if let Some(source) = &insert.source {
      if let sqlparser::ast::SetExpr::Values(values) = source.body.as_ref() {
        if let Some(row) = values.rows.first() {
          for (index, expression) in row.iter().enumerate() {
            let column = column_names.get(index).and_then(|name| table.columns.get(name));
            if let Some(column) = column {
              self.infer_asserted(expression, &column.ty);
            }
          }
        }
      }
    }

    let returning = insert.returning.iter().flatten().collect::<Vec<_>>();
    self.describe_returning(table, &returning, columns, nullable)?;
    Ok(())
  }

  fn describe_update(
    &mut self,
    table_factor: &sqlparser::ast::TableWithJoins,
    assignments: &[sqlparser::ast::Assignment],
    selection: Option<&Expr>,
    returning: &[SelectItem],
    columns: &mut Vec<Value>,
    nullable: &mut Vec<Value>,
  ) -> Result<()> {
    let Some(table) = self.table_from_factor(&table_factor.relation) else {
      return Err(Error::Codegen("UPDATE target is not in the schema".to_string()));
    };
    for assignment in assignments {
      if let Some(column) = assignment_target(assignment).and_then(|name| table.columns.get(name)) {
        self.infer_asserted(&assignment.value, &column.ty);
      }
    }
    if let Some(selection) = selection {
      self.infer_expression_parameters(selection, Some(table));
    }
    let returning = returning.iter().collect::<Vec<_>>();
    self.describe_returning(table, &returning, columns, nullable)?;
    Ok(())
  }

  fn describe_delete(
    &mut self,
    delete: &sqlparser::ast::Delete,
    columns: &mut Vec<Value>,
    nullable: &mut Vec<Value>,
  ) -> Result<()> {
    let sqlparser::ast::FromTable::WithFromKeyword(tables) = &delete.from else {
      return Err(Error::Codegen("unsupported DELETE form".to_string()));
    };
    let Some(from) = tables.first() else {
      return Err(Error::Codegen("DELETE without table".to_string()));
    };
    let Some(table) = self.table_from_factor(&from.relation) else {
      return Err(Error::Codegen("DELETE target is not in the schema".to_string()));
    };
    if let Some(selection) = &delete.selection {
      self.infer_expression_parameters(selection, Some(table));
    }
    let returning = delete.returning.iter().flatten().collect::<Vec<_>>();
    self.describe_returning(table, &returning, columns, nullable)
  }

  fn describe_returning(
    &mut self,
    table: &Table,
    returning: &[&SelectItem],
    columns: &mut Vec<Value>,
    nullable: &mut Vec<Value>,
  ) -> Result<()> {
    for (index, item) in returning.iter().enumerate() {
      let (name, origin, pg_type, is_nullable) = self.resolve_select_item(Some(table), item, index)?;
      columns.push(json!({
        "ordinal": index,
        "name": name,
        "type_info": self.type_info(pg_type.as_ref()),
        "origin": origin,
      }));
      nullable.push(is_nullable.map_or(Value::Null, Value::Bool));
    }
    Ok(())
  }

  fn resolve_select_item(
    &mut self,
    table: Option<&Table>,
    item: &SelectItem,
    index: usize,
  ) -> Result<(String, Value, Option<PgType>, Option<bool>)> {
    let (expression, alias) = match item {
      SelectItem::UnnamedExpr(expression) => (expression, None),
      SelectItem::ExprWithAlias { expr, alias } => (expr, Some(alias.value.clone())),
      SelectItem::QualifiedWildcard(object, _) => {
        return Ok((object.to_string(), json!("Expression"), None, None))
      },
      SelectItem::Wildcard(_) => {
        return Ok(("*".to_string(), json!("Expression"), None, None));
      },
    };

    if let Some(column) = expression_column(expression) {
      if let Some(table) = table {
        match table.columns.get(&column) {
          Some(found) => {
            let name = alias.clone().unwrap_or_else(|| column.clone());
            return Ok((
              name,
              origin_for(table, &column),
              Some(found.ty.clone()),
              Some(found.nullable),
            ));
          },
          None => {
            return Err(Error::Codegen(format!(
              "unknown column `{column}` on table `{}`",
              table.name.display_name()
            )))
          },
        }
      }
      return Ok((
        alias.unwrap_or_else(|| column.clone()),
        json!("Expression"),
        None,
        None,
      ));
    }

    let name = alias.unwrap_or_else(|| expression_name(expression, index));
    Ok((
      name,
      json!("Expression"),
      expression_type(expression, table),
      None,
    ))
  }

  fn single_table<'q>(&self, from: &'q [sqlparser::ast::TableWithJoins]) -> Option<&'a Table> {
    if from.len() != 1 || !from[0].joins.is_empty() {
      return None;
    }
    self.table_from_factor(&from[0].relation)
  }

  fn table_from_factor(&self, factor: &TableFactor) -> Option<&'a Table> {
    let TableFactor::Table { name, .. } = factor else {
      return None;
    };
    self.lookup_table_object(name)
  }

  fn lookup_table_object(&self, name: &sqlparser::ast::ObjectName) -> Option<&'a Table> {
    let parts = name
      .0
      .iter()
      .filter_map(|part| match part {
        sqlparser::ast::ObjectNamePart::Identifier(ident) => Some(ident.value.clone()),
        _ => None,
      })
      .collect::<Vec<_>>();
    let (schema, table) = match parts.as_slice() {
      [table] => (None, table.clone()),
      [schema, table] => (Some(schema.clone()), table.clone()),
      _ => return None,
    };
    let qualified = QualifiedName::new(schema, table);
    self.schema.tables.get(&qualified).or_else(|| {
      self.schema.tables.get(&QualifiedName::new(
        Some(self.schema.project.default_schema.clone()),
        &qualified.name,
      ))
    })
  }

  fn infer_join_parameters(&mut self, operator: &sqlparser::ast::JoinOperator) {
    use sqlparser::ast::JoinOperator;
    let condition = match operator {
      JoinOperator::Inner(constraint)
      | JoinOperator::LeftOuter(constraint)
      | JoinOperator::RightOuter(constraint)
      | JoinOperator::FullOuter(constraint) => Some(constraint),
      JoinOperator::LeftSemi(constraint)
      | JoinOperator::RightSemi(constraint)
      | JoinOperator::LeftAnti(constraint)
      | JoinOperator::RightAnti(constraint) => Some(constraint),
      _ => None,
    };
    if let Some(sqlparser::ast::JoinConstraint::On(expression)) = condition {
      self.infer_expression_parameters(expression, None);
    }
  }

  fn infer_expression_parameters(&mut self, expression: &Expr, table: Option<&'a Table>) {
    match expression {
      Expr::BinaryOp { left, right, .. } => {
        self.infer_pair(left, right, table);
        self.infer_pair(right, left, table);
        self.infer_expression_parameters(left, table);
        self.infer_expression_parameters(right, table);
      },
      Expr::UnaryOp { expr, .. } => self.infer_expression_parameters(expr, table),
      Expr::Nested(expr) => self.infer_expression_parameters(expr, table),
      Expr::Between { expr, low, high, .. } => {
        self.infer_pair(expr, low, table);
        self.infer_pair(expr, high, table);
        self.infer_expression_parameters(expr, table);
      },
      Expr::InList { expr, list, .. } => {
        for item in list {
          self.infer_pair(expr, item, table);
        }
      },
      Expr::Cast { expr, data_type, .. } => {
        if let Some(index) = placeholder(expr).and_then(placeholder_index) {
          if let Ok(pg_type) = PgType::parse(&data_type.to_string()) {
            self.set_parameter(index, &pg_type);
          }
        }
      },
      _ => {},
    }
  }

  fn infer_pair(&mut self, column: &Expr, value: &Expr, table: Option<&'a Table>) {
    if let Some(column_name) = expression_column(column) {
      if let Some(index) = placeholder(value).and_then(placeholder_index) {
        if let Some(found) = self.find_column(table, &column_name) {
          self.set_parameter(index, &found.ty);
        }
      }
    }
  }

  fn infer_asserted(&mut self, expression: &Expr, pg_type: &PgType) {
    match expression {
      _ if placeholder(expression).is_some() => {
        if let Some(index) = placeholder(expression).and_then(placeholder_index) {
          self.set_parameter(index, pg_type);
        }
      },
      Expr::Cast { expr, data_type, .. } => {
        if let Some(index) = placeholder(expr).and_then(placeholder_index) {
          let resolved = PgType::parse(&data_type.to_string()).unwrap_or_else(|_| pg_type.clone());
          self.set_parameter(index, &resolved);
        }
      },
      _ => {},
    }
  }

  fn set_parameter(&mut self, index: usize, pg_type: &PgType) {
    if index == 0 {
      return;
    }
    if self.parameters.len() < index {
      self.parameters.resize(index, Value::String("Text".to_string()));
    }
    self.parameters[index - 1] = self.type_info(Some(pg_type));
  }

  fn find_column(&self, table: Option<&'a Table>, name: &str) -> Option<&'a Column> {
    match table {
      Some(table) => table.columns.get(name),
      None => self
        .schema
        .tables
        .values()
        .find_map(|table| table.columns.get(name)),
    }
  }

  fn type_info(&self, pg_type: Option<&PgType>) -> Value {
    let Some(pg_type) = pg_type else {
      return Value::String("Text".to_string());
    };
    type_info(self.schema, pg_type)
  }
}

fn origin_for(table: &Table, column: &str) -> Value {
  let table_name = if table
    .name
    .schema
    .as_deref()
    .is_none_or(|schema| schema == "public")
  {
    table.name.name.clone()
  } else {
    table.name.display_name()
  };
  json!({
    "Table": {
      "table": table_name,
      "name": column,
    }
  })
}

fn expression_column(expression: &Expr) -> Option<String> {
  match expression {
    Expr::Identifier(ident) => Some(ident.value.clone()),
    Expr::CompoundIdentifier(parts) => parts.last().map(|ident| ident.value.clone()),
    Expr::Nested(expression) => expression_column(expression),
    _ => None,
  }
}

fn expression_name(expression: &Expr, index: usize) -> String {
  match expression {
    Expr::Function(function) => function
      .name
      .0
      .last()
      .and_then(|part| match part {
        sqlparser::ast::ObjectNamePart::Identifier(ident) => Some(ident.value.clone()),
        _ => None,
      })
      .unwrap_or_else(|| format!("column{index}")),
    Expr::Value(_) => format!("column{index}"),
    _ => format!("column{index}"),
  }
}

fn expression_type(expression: &Expr, table: Option<&Table>) -> Option<PgType> {
  match expression {
    Expr::Function(function) => {
      let name = function
        .name
        .0
        .last()
        .and_then(|part| match part {
          sqlx_part if is_ident(sqlx_part) => Some(sqlx_part.to_string()),
          _ => None,
        })
        .unwrap_or_default()
        .to_ascii_lowercase();
      match name.as_str() {
        "count" => Some(PgType::builtin(BuiltinType::BigInt)),
        "sum" | "avg" => Some(PgType::builtin(BuiltinType::Numeric {
          precision: None,
          scale: None,
        })),
        "min" | "max" => first_function_arg(&function.args)
          .and_then(|arg| match arg {
            sqlparser::ast::FunctionArg::Unnamed(sqlparser::ast::FunctionArgExpr::Expr(expr)) => {
              expression_column(expr)
            },
            _ => None,
          })
          .and_then(|column| table.and_then(|table| table.columns.get(&column)))
          .map(|column| column.ty.clone()),
        _ => None,
      }
    },
    Expr::Cast { data_type, .. } => PgType::parse(&data_type.to_string()).ok(),
    Expr::Value(value) => match &value.value {
      sqlparser::ast::Value::Number(_, _) => Some(PgType::builtin(BuiltinType::Integer)),
      sqlparser::ast::Value::SingleQuotedString(_) => Some(PgType::builtin(BuiltinType::Text)),
      sqlparser::ast::Value::Boolean(_) => Some(PgType::builtin(BuiltinType::Boolean)),
      _ => None,
    },
    Expr::Nested(expression) => expression_type(expression, table),
    _ => None,
  }
}

fn is_ident(value: &sqlparser::ast::ObjectNamePart) -> bool {
  matches!(value, sqlparser::ast::ObjectNamePart::Identifier(_))
}

fn placeholder_index(placeholder: &str) -> Option<usize> {
  placeholder
    .strip_prefix('$')?
    .parse::<usize>()
    .ok()
    .filter(|index| *index > 0)
}

fn max_placeholder(sql: &str) -> usize {
  let bytes = sql.as_bytes();
  let mut max = 0;
  let mut index = 0;
  while index < bytes.len() {
    if bytes[index] == b'$' && index + 1 < bytes.len() && bytes[index + 1].is_ascii_digit() {
      let mut end = index + 1;
      while end < bytes.len() && bytes[end].is_ascii_digit() {
        end += 1;
      }
      if let Ok(value) = sql[index + 1..end].parse::<usize>() {
        max = max.max(value);
      }
      index = end;
    } else {
      index += 1;
    }
  }
  max
}

fn placeholder(expression: &Expr) -> Option<&str> {
  match expression {
    Expr::Value(value) => match &value.value {
      sqlparser::ast::Value::Placeholder(placeholder) => Some(placeholder),
      _ => None,
    },
    _ => None,
  }
}

fn table_object_name(table: &sqlparser::ast::TableObject) -> Option<&sqlparser::ast::ObjectName> {
  match table {
    sqlparser::ast::TableObject::TableName(name) => Some(name),
    _ => None,
  }
}

fn assignment_target(assignment: &sqlparser::ast::Assignment) -> Option<&str> {
  match &assignment.target {
    sqlparser::ast::AssignmentTarget::ColumnName(name) => name.0.last().and_then(|part| match part {
      sqlparser::ast::ObjectNamePart::Identifier(ident) => Some(ident.value.as_str()),
      _ => None,
    }),
    sqlparser::ast::AssignmentTarget::Tuple(_) => None,
  }
}

fn first_function_arg(arguments: &sqlparser::ast::FunctionArguments) -> Option<&sqlparser::ast::FunctionArg> {
  match arguments {
    sqlparser::ast::FunctionArguments::List(list) => list.args.first(),
    _ => None,
  }
}
