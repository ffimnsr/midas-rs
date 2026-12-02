//! Conservative SQL linting for view definitions.
//!
//! Midas emits view bodies without parsing internal SQL. `schema lint` is an
//! optional read-only check that parses definitions with `sqlparser` and warns
//! about unknown relations and columns. Warnings never fail schema validation;
//! Postgres remains the final judge.

use std::collections::{
  BTreeMap,
  BTreeSet,
};
use std::path::Path;

use serde::Serialize;
use sqlparser::ast::{
  Expr,
  Query,
  Select,
  SelectItem,
  SetExpr,
  Statement,
  TableFactor,
};
use sqlparser::dialect::PostgreSqlDialect;
use sqlparser::parser::Parser;

use crate::schema::ir;
use crate::Result;

/// One lint finding tied to the schema source.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Warning {
  /// Schema file path.
  pub file: String,
  /// One-based line of the containing view.
  pub line: usize,
  /// One-based column of the containing view.
  pub column: usize,
  /// Human-readable finding.
  pub message: String,
}

/// Lint a schema file.
pub fn lint_path(path: &Path) -> Result<Vec<Warning>> {
  let raw = std::fs::read_to_string(path)?;
  lint_source(&raw, path)
}

/// Lint schema source text.
pub fn lint_source(raw: &str, path: &Path) -> Result<Vec<Warning>> {
  let ast = if path.extension().and_then(|extension| extension.to_str()) == Some("midas") {
    crate::schema::midas::parse_str(raw, path)?.ast
  } else {
    crate::schema::parse::parse_str(raw, path)?
  };
  let schema = crate::schema::resolve::resolve(ast)?;
  Ok(lint_schema(&schema, raw, path))
}

/// Lint a resolved schema against its original source text.
pub fn lint_schema(schema: &ir::Schema, raw: &str, path: &Path) -> Vec<Warning> {
  let file = path.to_string_lossy().to_string();
  let mut warnings = Vec::new();
  for view in schema.views.values() {
    let (line, column) = locate_object(raw, &view.name.name, &view.name.display_name());
    let mut checker = Checker::new(schema);
    checker.check_view(view, &mut warnings, &file, line, column);
  }
  warnings
}

struct Checker<'a> {
  schema: &'a ir::Schema,
  default_schema: &'a str,
}

impl<'a> Checker<'a> {
  fn new(schema: &'a ir::Schema) -> Self {
    Self {
      schema,
      default_schema: &schema.project.default_schema,
    }
  }

  fn check_view(
    &mut self,
    view: &ir::View,
    warnings: &mut Vec<Warning>,
    file: &str,
    line: usize,
    column: usize,
  ) {
    let statements = match Parser::parse_sql(&PostgreSqlDialect {}, view.definition.as_str()) {
      Ok(statements) => statements,
      Err(error) => {
        warnings.push(Warning {
          file: file.to_string(),
          line,
          column,
          message: format!(
            "view `{}` definition could not be parsed: {error}",
            view.name.display_name()
          ),
        });
        return;
      },
    };

    for statement in &statements {
      let Statement::Query(query) = statement else {
        continue;
      };
      let mut context = QueryContext::default();
      self.collect_query(query, &mut context, &BTreeSet::new());
      self.report(&context, view, warnings, file, line, column);
    }
  }

  fn collect_query(&self, query: &Query, context: &mut QueryContext, outer_ctes: &BTreeSet<String>) {
    let mut ctes = outer_ctes.clone();
    if let Some(with) = &query.with {
      for cte in &with.cte_tables {
        ctes.insert(cte.alias.name.value.clone());
      }
      for cte in &with.cte_tables {
        self.collect_query(&cte.query, context, &ctes);
      }
    }
    match query.body.as_ref() {
      SetExpr::Select(select) => self.collect_select(select, context, &ctes),
      SetExpr::Query(query) => self.collect_query(query, context, &ctes),
      SetExpr::SetOperation { left, right, .. } => {
        self.collect_set_expr(left, context, &ctes);
        self.collect_set_expr(right, context, &ctes);
      },
      _ => {},
    }
  }

  fn collect_set_expr(&self, expr: &SetExpr, context: &mut QueryContext, ctes: &BTreeSet<String>) {
    match expr {
      SetExpr::Select(select) => self.collect_select(select, context, ctes),
      SetExpr::Query(query) => self.collect_query(query, context, ctes),
      SetExpr::SetOperation { left, right, .. } => {
        self.collect_set_expr(left, context, ctes);
        self.collect_set_expr(right, context, ctes);
      },
      _ => {},
    }
  }

  fn collect_select(&self, select: &Select, context: &mut QueryContext, ctes: &BTreeSet<String>) {
    context.ctes.extend(ctes.iter().cloned());
    for table in &select.from {
      self.collect_factor(&table.relation, context, ctes);
      for join in &table.joins {
        self.collect_factor(&join.relation, context, ctes);
      }
    }
    for item in &select.projection {
      let expr = match item {
        SelectItem::UnnamedExpr(expr) => expr,
        SelectItem::ExprWithAlias { expr, .. } => expr,
        _ => continue,
      };
      self.collect_columns(expr, context, ctes);
    }
    if let Some(selection) = &select.selection {
      self.collect_columns(selection, context, ctes);
    }
  }

  fn collect_factor(&self, factor: &TableFactor, context: &mut QueryContext, ctes: &BTreeSet<String>) {
    let TableFactor::Table { name, alias, .. } = factor else {
      if let TableFactor::Derived { subquery, .. } = factor {
        self.collect_query(subquery, context, ctes);
      }
      return;
    };
    let parts = name
      .0
      .iter()
      .filter_map(|part| match part {
        sqlparser::ast::ObjectNamePart::Identifier(ident) => Some(ident.value.clone()),
        _ => None,
      })
      .collect::<Vec<_>>();
    if parts.len() == 1 && ctes.contains(&parts[0]) {
      return;
    }
    let Some(display) = self.relation(&parts) else {
      context.unknown_tables.push(parts.join("."));
      return;
    };
    context.relations.push(display.clone());
    if let Some(alias) = alias {
      context.aliases.insert(alias.name.value.clone(), display.clone());
    }
    if let Some(bare) = parts.last() {
      context.aliases.entry(bare.clone()).or_insert(display);
    }
  }

  fn relation(&self, parts: &[String]) -> Option<String> {
    let qualified = match parts {
      [table] => ir::QualifiedName::new(Some(self.default_schema.to_string()), table.clone()),
      [schema, table] => ir::QualifiedName::new(Some(schema.clone()), table.clone()),
      _ => return None,
    };
    if let Some(table) = self.schema.tables.get(&qualified) {
      return Some(table.name.display_name());
    }
    if let Some(table) = self
      .schema
      .tables
      .get(&ir::QualifiedName::new(None, &qualified.name))
    {
      return Some(table.name.display_name());
    }
    if self.schema.views.contains_key(&qualified) {
      return Some(qualified.display_name());
    }
    if self
      .schema
      .views
      .contains_key(&ir::QualifiedName::new(None, &qualified.name))
    {
      return Some(qualified.display_name());
    }
    None
  }

  fn collect_columns(&self, expr: &Expr, context: &mut QueryContext, ctes: &BTreeSet<String>) {
    match expr {
      Expr::Identifier(ident) => {
        if ctes.is_empty() && !context.relations.is_empty() {
          context.unqualified.push(ident.value.clone());
        }
      },
      Expr::CompoundIdentifier(parts) if parts.len() >= 2 => {
        context
          .qualified
          .push((parts[0].value.clone(), parts[1].value.clone()));
      },
      Expr::BinaryOp { left, right, .. } => {
        self.collect_columns(left, context, ctes);
        self.collect_columns(right, context, ctes);
      },
      Expr::UnaryOp { expr, .. } => self.collect_columns(expr, context, ctes),
      Expr::Nested(expr) => self.collect_columns(expr, context, ctes),
      Expr::Cast { expr, .. } => self.collect_columns(expr, context, ctes),
      Expr::Case {
        operand,
        conditions,
        else_result,
        ..
      } => {
        if let Some(operand) = operand {
          self.collect_columns(operand, context, ctes);
        }
        for condition in conditions {
          self.collect_columns(&condition.condition, context, ctes);
          self.collect_columns(&condition.result, context, ctes);
        }
        if let Some(result) = else_result {
          self.collect_columns(result, context, ctes);
        }
      },
      Expr::Function(function) => {
        if let sqlparser::ast::FunctionArguments::List(arguments) = &function.args {
          for argument in &arguments.args {
            if let sqlparser::ast::FunctionArg::Unnamed(sqlparser::ast::FunctionArgExpr::Expr(expr)) =
              argument
            {
              self.collect_columns(expr, context, ctes);
            }
          }
        }
      },
      _ => {},
    }
  }

  fn report(
    &self,
    context: &QueryContext,
    view: &ir::View,
    warnings: &mut Vec<Warning>,
    file: &str,
    line: usize,
    column: usize,
  ) {
    let name = view.name.display_name();
    for table in &context.unknown_tables {
      warnings.push(Warning {
        file: file.to_string(),
        line,
        column,
        message: format!("view `{name}` references unknown table `{table}`"),
      });
    }
    for (qualifier, column_name) in &context.qualified {
      let Some(display) = context.aliases.get(qualifier) else {
        continue;
      };
      let Some(table) = self
        .schema
        .tables
        .values()
        .find(|table| table.name.display_name() == *display)
      else {
        continue;
      };
      if !table.columns.contains_key(column_name) {
        warnings.push(Warning {
          file: file.to_string(),
          line,
          column,
          message: format!("view `{name}` references unknown column `{column_name}` on `{display}`"),
        });
      }
    }
    if !context.unknown_tables.is_empty() || !context.unqualified.is_empty() {
      return;
    }
    let tables: Vec<&ir::Table> = context
      .relations
      .iter()
      .filter_map(|display| {
        self
          .schema
          .tables
          .values()
          .find(|table| table.name.display_name() == *display)
      })
      .collect();
    if tables.is_empty() {
      return;
    }
    for column_name in &context.unqualified {
      if !tables.iter().any(|table| table.columns.contains_key(column_name)) {
        warnings.push(Warning {
          file: file.to_string(),
          line,
          column,
          message: format!("view `{name}` references unknown column `{column_name}`"),
        });
      }
    }
  }
}

#[derive(Debug, Default)]
struct QueryContext {
  relations: Vec<String>,
  aliases: BTreeMap<String, String>,
  ctes: BTreeSet<String>,
  unknown_tables: Vec<String>,
  qualified: Vec<(String, String)>,
  unqualified: Vec<String>,
}

fn locate_object(raw: &str, bare: &str, display: &str) -> (usize, usize) {
  let needles = [
    format!("name = \"{display}\""),
    format!("name = \"{bare}\""),
    format!("view {bare}"),
    format!("view {display}"),
  ];
  for (index, line) in raw.lines().enumerate() {
    for needle in &needles {
      if let Some(position) = line.find(needle) {
        return (index + 1, position + 1);
      }
    }
  }
  (1, 1)
}

#[cfg(test)]
mod tests {
  use std::path::Path;

  use super::*;

  fn lint(raw: &str) -> Vec<Warning> {
    lint_source(raw, Path::new("schema.toml")).expect("lint")
  }

  #[test]
  fn known_tables_and_columns_are_silent() {
    let warnings = lint(
      r#"
version = 1
[[table]]
name = "public.users"
[[table.column]]
name = "id"
type = "bigint"
[[table.column]]
name = "email"
type = "text"
[[view]]
name = "public.user_emails"
definition = "select users.email from public.users"
"#,
    );
    assert!(warnings.is_empty(), "{warnings:?}");
  }

  #[test]
  fn unknown_tables_warn_with_a_location() {
    let warnings = lint(
      r#"
version = 1
[[view]]
name = "public.broken"
definition = "select * from public.missing"
"#,
    );
    assert_eq!(warnings.len(), 1, "{warnings:?}");
    assert_eq!(warnings[0].line, 4);
    assert!(warnings[0].message.contains("unknown table `public.missing`"));
    assert_eq!(warnings[0].file, "schema.toml");
  }

  #[test]
  fn unknown_columns_warn() {
    let warnings = lint(
      r#"
version = 1
[[table]]
name = "public.users"
[[table.column]]
name = "id"
type = "bigint"
[[view]]
name = "public.broken"
definition = "select users.nope from public.users"
"#,
    );
    assert_eq!(warnings.len(), 1, "{warnings:?}");
    assert!(warnings[0].message.contains("unknown column `nope`"));
  }

  #[test]
  fn malformed_sql_warns_instead_of_failing() {
    let warnings = lint(
      r#"
version = 1
[[view]]
name = "public.broken"
definition = "select * from ("
"#,
    );
    assert_eq!(warnings.len(), 1, "{warnings:?}");
    assert!(warnings[0].message.contains("could not be parsed"));
  }

  #[test]
  fn cte_names_are_not_reported_as_unknown_tables() {
    let warnings = lint(
      r#"
version = 1
[[view]]
name = "public.rollup"
with = { monthly = "select 1 as m" }
definition = "select m from monthly"
"#,
    );
    assert!(warnings.is_empty(), "{warnings:?}");
  }

  #[test]
  fn warnings_serialize_stably() {
    let warning = Warning {
      file: "schema.toml".to_string(),
      line: 3,
      column: 8,
      message: "view `v` references unknown table `x`".to_string(),
    };
    let json = serde_json::to_string(&warning).expect("json");
    assert_eq!(
      json,
      r#"{"file":"schema.toml","line":3,"column":8,"message":"view `v` references unknown table `x`"}"#
    );
  }
}
