//! Table, constraint, index, and partition emitters.

use super::{
  comment,
  options_sql,
  push,
  q_ident,
};
use crate::schema::{
  ir,
  naming,
};

pub(super) fn emit_tables(out: &mut String, schema: &ir::Schema) {
  for table in schema.tables.values() {
    let mut statement = String::new();
    statement.push_str("create ");
    if table.unlogged {
      statement.push_str("unlogged ");
    }
    statement.push_str(&format!("table {} (", table.name.to_sql()));

    let mut elements = Vec::new();
    for column in table.columns.values() {
      elements.push(column_sql(column));
    }
    if let Some(primary_key) = &table.primary_key {
      elements.push(format!(
        "constraint {} primary key ({})",
        q_ident(&naming::primary_key(&table.name.name)),
        primary_key
          .iter()
          .map(|column| q_ident(column))
          .collect::<Vec<_>>()
          .join(", ")
      ));
    }
    for constraint in &table.constraints {
      elements.push(constraint_sql(constraint));
    }
    statement.push_str("\n  ");
    statement.push_str(&elements.join(",\n  "));
    statement.push_str("\n)");

    if !table.inherits.is_empty() {
      statement.push_str(&format!(
        " inherits ({})",
        table
          .inherits
          .iter()
          .map(|name| name.to_sql())
          .collect::<Vec<_>>()
          .join(", ")
      ));
    }
    if let Some(partition_by) = &table.partition_by {
      statement.push_str(&format!(
        " partition by {} ({})",
        partition_by.strategy,
        partition_by
          .columns
          .iter()
          .map(|column| q_ident(column))
          .collect::<Vec<_>>()
          .join(", ")
      ));
    }
    if let Some(access_method) = &table.access_method {
      statement.push_str(&format!(" using {access_method}"));
    }
    if !table.options.is_empty() {
      statement.push_str(&format!(" with ({})", options_sql(&table.options)));
    }
    if let Some(tablespace) = &table.tablespace {
      statement.push_str(&format!(" tablespace {}", q_ident(tablespace)));
    }
    statement.push(';');
    push(out, &statement);

    for column in table.columns.values() {
      comment(
        out,
        "column",
        &format!("{}.{}", table.name.to_sql(), q_ident(&column.name)),
        column.comment.as_deref(),
      );
    }
    comment(out, "table", &table.name.to_sql(), table.comment.as_deref());

    if table.row_level_security {
      push(
        out,
        &format!("alter table {} enable row level security;", table.name.to_sql()),
      );
    }
    if table.force_row_level_security {
      push(
        out,
        &format!("alter table {} force row level security;", table.name.to_sql()),
      );
    }
    if let Some(identity) = &table.replica_identity {
      push(
        out,
        &format!("alter table {} replica identity {identity};", table.name.to_sql()),
      );
    }

    for index in &table.indexes {
      emit_index(out, index);
    }
    for partition in &table.partitions {
      emit_partition(out, table, partition);
    }
  }
}

pub(crate) fn column_sql(column: &ir::Column) -> String {
  let mut text = format!("{} {}", q_ident(&column.name), column.ty.to_sql());
  if let Some(collation) = &column.collation {
    text.push_str(&format!(" collate {}", collation.to_sql()));
  }
  if let Some(compression) = &column.compression {
    text.push_str(&format!(" compression {compression}"));
  }
  if let Some(storage) = &column.storage {
    text.push_str(&format!(" storage {storage}"));
  }
  if let Some(generated) = &column.generated {
    text.push_str(&format!(
      " generated always as ({}) {}",
      generated.expr.0,
      if generated.stored { "stored" } else { "virtual" }
    ));
  }
  if let Some(identity) = &column.identity {
    text.push_str(&format!(
      " generated {} as identity",
      if identity.always { "always" } else { "by default" }
    ));
    let mut parts = Vec::new();
    if let Some(start) = identity.start {
      parts.push(format!("start with {start}"));
    }
    if let Some(increment) = identity.increment {
      parts.push(format!("increment by {increment}"));
    }
    if let Some(min) = identity.min_value {
      parts.push(format!("minvalue {min}"));
    }
    if let Some(max) = identity.max_value {
      parts.push(format!("maxvalue {max}"));
    }
    if let Some(cache) = identity.cache {
      parts.push(format!("cache {cache}"));
    }
    if identity.cycle {
      parts.push("cycle".to_string());
    }
    if !parts.is_empty() {
      text.push_str(&format!(" ({})", parts.join(" ")));
    }
  }
  if !column.nullable {
    text.push_str(" not null");
  }
  if let Some(default) = &column.default {
    text.push_str(&format!(" default {}", default.to_sql()));
  }
  text
}

pub(crate) fn constraint_sql(constraint: &ir::Constraint) -> String {
  let mut text = format!("constraint {} ", q_ident(&constraint.name));
  match constraint.kind {
    ir::ConstraintType::PrimaryKey => {
      text.push_str(&format!(
        "primary key ({})",
        constraint
          .columns
          .iter()
          .map(|column| q_ident(column))
          .collect::<Vec<_>>()
          .join(", ")
      ));
    },
    ir::ConstraintType::Unique => {
      if constraint.nulls_not_distinct {
        text.push_str("unique nulls not distinct (");
      } else {
        text.push_str("unique (");
      }
      text.push_str(
        &constraint
          .columns
          .iter()
          .map(|column| q_ident(column))
          .collect::<Vec<_>>()
          .join(", "),
      );
      text.push(')');
    },
    ir::ConstraintType::Check => {
      text.push_str(&format!(
        "check ({})",
        constraint.expr.as_ref().map(|expr| expr.0.as_str()).unwrap_or("")
      ));
      if constraint.no_inherit {
        text.push_str(" no inherit");
      }
    },
    ir::ConstraintType::ForeignKey => {
      if let Some(reference) = &constraint.references {
        text.push_str(&format!(
          "foreign key ({}) references {} ({})",
          constraint
            .columns
            .iter()
            .map(|column| q_ident(column))
            .collect::<Vec<_>>()
            .join(", "),
          reference.table.to_sql(),
          reference
            .columns
            .iter()
            .map(|column| q_ident(column))
            .collect::<Vec<_>>()
            .join(", ")
        ));
        if let Some(match_type) = &constraint.match_type {
          text.push_str(&format!(" match {match_type}"));
        }
        if let Some(on_delete) = &constraint.on_delete {
          text.push_str(&format!(" on delete {on_delete}"));
        }
        if let Some(on_update) = &constraint.on_update {
          text.push_str(&format!(" on update {on_update}"));
        }
      }
    },
    ir::ConstraintType::Exclude => {
      text.push_str("exclude ");
      if let Some(method) = &constraint.method {
        text.push_str(&format!("using {method} "));
      }
      text.push('(');
      text.push_str(
        &constraint
          .elements
          .iter()
          .map(|element| {
            let mut text = element
              .column
              .as_deref()
              .map(q_ident)
              .or_else(|| element.expr.as_ref().map(|expr| format!("({})", expr.0)))
              .unwrap_or_default();
            if let Some(opclass) = &element.opclass {
              text.push_str(&format!(" {opclass}"));
            }
            text.push_str(&format!(" with {}", element.operator));
            text
          })
          .collect::<Vec<_>>()
          .join(", "),
      );
      text.push(')');
      if let Some(predicate) = &constraint.where_clause {
        text.push_str(&format!(" where ({})", predicate.0));
      }
    },
  }
  if constraint.deferrable {
    text.push_str(" deferrable");
  }
  if constraint.initially_deferred {
    text.push_str(" initially deferred");
  }
  if constraint.not_valid {
    text.push_str(" not valid");
  }
  text
}

pub(crate) fn emit_index(out: &mut String, index: &ir::Index) {
  let mut text = String::from("create ");
  if index.unique {
    text.push_str("unique ");
  }
  text.push_str("index ");
  if index.concurrent {
    text.push_str("concurrently ");
  }
  text.push_str(&format!(
    "{} on {}",
    q_ident(&index.name.name),
    index.table.to_sql()
  ));
  if let Some(method) = &index.method {
    text.push_str(&format!(" using {method}"));
  }
  text.push_str(&format!(
    " ({})",
    index
      .columns
      .iter()
      .map(index_element_sql)
      .collect::<Vec<_>>()
      .join(", ")
  ));
  if !index.include.is_empty() {
    text.push_str(&format!(
      " include ({})",
      index
        .include
        .iter()
        .map(|column| q_ident(column))
        .collect::<Vec<_>>()
        .join(", ")
    ));
  }
  if index.nulls_not_distinct {
    text.push_str(" nulls not distinct");
  }
  if !index.with.is_empty() {
    text.push_str(&format!(" with ({})", options_sql(&index.with)));
  }
  if let Some(tablespace) = &index.tablespace {
    text.push_str(&format!(" tablespace {}", q_ident(tablespace)));
  }
  if let Some(predicate) = &index.where_clause {
    text.push_str(&format!(" where ({})", predicate.0));
  }
  text.push(';');
  push(out, &text);
}

fn index_element_sql(element: &ir::IndexElement) -> String {
  let mut text = element
    .column
    .as_deref()
    .map(q_ident)
    .or_else(|| element.expr.as_ref().map(|expr| format!("({})", expr.0)))
    .unwrap_or_default();
  if let Some(collation) = &element.collation {
    text.push_str(&format!(" collate {}", collation.to_sql()));
  }
  if let Some(opclass) = &element.opclass {
    text.push_str(&format!(" {opclass}"));
  }
  if let Some(order) = &element.order {
    text.push_str(&format!(" {order}"));
  }
  if let Some(nulls) = &element.nulls {
    text.push_str(&format!(" nulls {nulls}"));
  }
  text
}

pub(crate) fn emit_partition(out: &mut String, table: &ir::Table, partition: &ir::Partition) {
  let name = match &table.name.schema {
    Some(schema) => format!("{}.{}", q_ident(schema), q_ident(&partition.name)),
    None => q_ident(&partition.name),
  };
  let bound = partition_bound_sql(table, partition);
  push(
    out,
    &format!(
      "create table {name} partition of {} {bound};",
      table.name.to_sql()
    ),
  );
}

pub(super) fn partition_bound_sql(table: &ir::Table, partition: &ir::Partition) -> String {
  if partition.bound.default {
    return "default".to_string();
  }
  match table
    .partition_by
    .as_ref()
    .map(|partition| partition.strategy.as_str())
    .unwrap_or("range")
  {
    "list" => format!(
      "for values in ({})",
      partition
        .bound
        .values
        .iter()
        .map(|value| value.to_sql())
        .collect::<Vec<_>>()
        .join(", ")
    ),
    "hash" => format!(
      "for values with (modulus {}, remainder {})",
      partition.bound.modulus.unwrap_or(1),
      partition.bound.remainder.unwrap_or(0)
    ),
    _ => {
      let from = if partition.bound.min {
        "minvalue".to_string()
      } else {
        partition
          .bound
          .from
          .as_ref()
          .map(|value| value.to_sql())
          .unwrap_or_else(|| "minvalue".to_string())
      };
      let to = if partition.bound.max {
        "maxvalue".to_string()
      } else {
        partition
          .bound
          .to
          .as_ref()
          .map(|value| value.to_sql())
          .unwrap_or_else(|| "maxvalue".to_string())
      };
      format!("for values from ({from}) to ({to})")
    },
  }
}
