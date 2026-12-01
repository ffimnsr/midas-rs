//! Shared lowering helpers for routines and scalar values.

use super::resolve_name;
use crate::schema::expr::SqlExpr;
use crate::schema::types::PgType;
use crate::schema::{
  ast,
  ir,
};
use crate::Result;

pub(super) fn lower_function(
  default_schema: &str,
  item: ast::Function,
) -> Result<(ir::Function, ir::FunctionKey)> {
  let args = lower_args(&item.args)?;
  let name = resolve_name(default_schema, item.schema, &item.name);
  let key = ir::FunctionKey {
    name: name.clone(),
    arg_types: args.iter().map(|arg| arg.ty.clone()).collect(),
  };
  let function = ir::Function {
    key: key.clone(),
    args,
    returns: item.returns.as_deref().map(PgType::parse).transpose()?,
    language: item.language,
    body: SqlExpr::statement(item.body),
    volatility: item.volatility,
    security: item.security,
    strict: item.strict.unwrap_or(false),
    leakproof: item.leakproof.unwrap_or(false),
    parallel: item.parallel,
    cost: item.cost,
    rows: item.rows,
    set: item.set,
    comment: item.comment,
  };
  Ok((function, key))
}

pub(super) fn lower_procedure(
  default_schema: &str,
  item: ast::Procedure,
) -> Result<(ir::Procedure, ir::FunctionKey)> {
  let args = lower_args(&item.args)?;
  let name = resolve_name(default_schema, item.schema, &item.name);
  let key = ir::FunctionKey {
    name: name.clone(),
    arg_types: args.iter().map(|arg| arg.ty.clone()).collect(),
  };
  let procedure = ir::Procedure {
    key: key.clone(),
    args,
    language: item.language,
    body: SqlExpr::statement(item.body),
    security: item.security,
    strict: item.strict.unwrap_or(false),
    leakproof: item.leakproof.unwrap_or(false),
    parallel: item.parallel,
    cost: item.cost,
    set: item.set,
    comment: item.comment,
  };
  Ok((procedure, key))
}

pub(super) fn lower_args(args: &[ast::FunctionArg]) -> Result<Vec<ir::FunctionArg>> {
  args
    .iter()
    .map(|arg| {
      Ok(ir::FunctionArg {
        name: arg.name.clone(),
        ty: PgType::parse(&arg.ty)?,
        default: arg.default.clone().map(lower_default).transpose()?,
        mode: arg.mode.clone(),
      })
    })
    .collect()
}

pub(super) fn lower_default(value: ast::DefaultValue) -> Result<ir::DefaultValue> {
  Ok(match value {
    ast::DefaultValue::Bool(value) => ir::DefaultValue::Bool(value),
    ast::DefaultValue::Integer(value) => ir::DefaultValue::Integer(value),
    ast::DefaultValue::Float(value) => ir::DefaultValue::Float(value),
    ast::DefaultValue::String(value) => ir::DefaultValue::String(value),
    ast::DefaultValue::Array(values) => ir::DefaultValue::Array(
      values
        .into_iter()
        .map(lower_default)
        .collect::<Result<Vec<_>>>()?,
    ),
    ast::DefaultValue::Expr(expr) => ir::DefaultValue::Expr(SqlExpr::new(expr.expr)?),
  })
}

pub(super) fn lower_scalar(value: ast::Scalar) -> ir::Scalar {
  match value {
    ast::Scalar::Bool(value) => ir::Scalar::Bool(value),
    ast::Scalar::Integer(value) => ir::Scalar::Integer(value),
    ast::Scalar::Float(value) => ir::Scalar::Float(value),
    ast::Scalar::String(value) => ir::Scalar::String(value),
  }
}

pub(super) fn lower_scalar_map(
  values: std::collections::BTreeMap<String, ast::Scalar>,
) -> std::collections::BTreeMap<String, ir::Scalar> {
  values
    .into_iter()
    .map(|(key, value)| (key, lower_scalar(value)))
    .collect()
}

pub(super) fn lower_secret(secret: ast::Secret) -> ir::Secret {
  match secret {
    ast::Secret::Value(value) => ir::Secret::Value(value),
    ast::Secret::Env(env) => ir::Secret::Env(ir::EnvSecret { env: env.env }),
  }
}
