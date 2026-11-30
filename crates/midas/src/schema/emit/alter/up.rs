//! UP direction emission.

use crate::schema::diff::Change;
use crate::schema::naming;

use super::super::postgres::{
  column_sql,
  constraint_sql,
  emit_index,
  emit_partition,
  push,
  q_ident,
  q_literal,
};
use super::helpers::{
  drop_routine,
  drop_trigger,
  drop_type,
  emit_alter_column,
  emit_alter_composite,
  emit_alter_domain,
  emit_alter_policy,
  emit_alter_publication,
  emit_alter_role,
  emit_alter_sequence,
  emit_alter_subscription,
  emit_alter_table,
  emit_comment,
  emit_create,
  emit_drop_default_privilege,
  emit_raw_remove,
  emit_revoke,
  partition_name,
  replace_view,
};

pub(super) fn emit_up(out: &mut String, change: &Change) {
  match change {
    Change::CreateSchema(item) => emit_create(out, |schema| {
      schema.schemas.insert(item.name.clone(), item.clone());
    }),
    Change::DropSchema(item) => push(out, &format!("drop schema if exists {};", q_ident(&item.name))),
    Change::AlterSchema(item, _) => {
      if let Some(authorization) = &item.authorization {
        push(
          out,
          &format!(
            "alter schema {} owner to {};",
            q_ident(&item.name),
            q_ident(authorization)
          ),
        );
      }
      emit_comment(out, "schema", &q_ident(&item.name), item.comment.as_deref());
    },
    Change::CreateExtension(item) => emit_create(out, |schema| {
      schema.extensions.insert(item.name.clone(), item.clone());
    }),
    Change::DropExtension(item) => push(out, &format!("drop extension if exists {};", q_ident(&item.name))),
    Change::AlterExtension(item, _) => {
      if let Some(version) = &item.version {
        push(
          out,
          &format!(
            "alter extension {} update to {};",
            q_ident(&item.name),
            q_literal(version)
          ),
        );
      }
    },
    Change::CreateEnum(item) => emit_create(out, |schema| {
      schema.enums.insert(item.name.clone(), item.clone());
    }),
    Change::DropEnum(item) => drop_type(out, &item.name),
    Change::AlterEnum(item, _) => emit_comment(out, "type", &item.name.to_sql(), item.comment.as_deref()),
    Change::AddEnumValue {
      enumeration,
      value,
      after,
    } => {
      let mut statement = format!(
        "alter type {} add value if not exists {}",
        enumeration.name.to_sql(),
        q_literal(value)
      );
      if let Some(previous) = after.as_deref() {
        statement.push_str(&format!(" after {}", q_literal(previous)));
      }
      statement.push(';');
      push(out, &statement);
    },
    Change::RecreateEnum(_, after) => {
      drop_type(out, &after.name);
      emit_create(out, |schema| {
        schema.enums.insert(after.name.clone(), after.clone());
      });
    },
    Change::CreateDomain(item) => emit_create(out, |schema| {
      schema.domains.insert(item.name.clone(), item.clone());
    }),
    Change::DropDomain(item) => drop_type(out, &item.name),
    Change::AlterDomain(before, after) => emit_alter_domain(out, before, after),
    Change::CreateComposite(item) => emit_create(out, |schema| {
      schema.composites.insert(item.name.clone(), item.clone());
    }),
    Change::DropComposite(item) => drop_type(out, &item.name),
    Change::AlterComposite(before, after) => emit_alter_composite(out, before, after),
    Change::CreateRange(item) => emit_create(out, |schema| {
      schema.ranges.insert(item.name.clone(), item.clone());
    }),
    Change::DropRange(item) => drop_type(out, &item.name),
    Change::AlterRange(_, after) => {
      drop_type(out, &after.name);
      emit_create(out, |schema| {
        schema.ranges.insert(after.name.clone(), after.clone());
      });
    },
    Change::CreateCollation(item) => emit_create(out, |schema| {
      schema.collations.insert(item.name.clone(), item.clone());
    }),
    Change::DropCollation(item) => push(out, &format!("drop collation if exists {};", item.name.to_sql())),
    Change::AlterCollation(_, after) => {
      push(out, &format!("drop collation if exists {};", after.name.to_sql()));
      emit_create(out, |schema| {
        schema.collations.insert(after.name.clone(), after.clone());
      });
    },
    Change::CreateSequence(item) => emit_create(out, |schema| {
      schema.sequences.insert(item.name.clone(), item.clone());
    }),
    Change::DropSequence(item) => push(out, &format!("drop sequence if exists {};", item.name.to_sql())),
    Change::AlterSequence(before, after) => emit_alter_sequence(out, before, after),
    Change::CreateTable(item) => emit_create(out, |schema| {
      schema.tables.insert(item.name.clone(), item.clone());
    }),
    Change::DropTable(item) => push(out, &format!("drop table if exists {};", item.name.to_sql())),
    Change::RenameTable { table, from } => push(
      out,
      &format!(
        "alter table {} rename to {};",
        from.to_sql(),
        q_ident(&table.name.name)
      ),
    ),
    Change::AlterTable(before, after) => emit_alter_table(out, before, after),
    Change::AddColumn(table, column) => push(
      out,
      &format!(
        "alter table {} add column {};",
        table.to_sql(),
        column_sql(column)
      ),
    ),
    Change::DropColumn(table, column) => push(
      out,
      &format!(
        "alter table {} drop column {};",
        table.to_sql(),
        q_ident(&column.name)
      ),
    ),
    Change::RenameColumn { table, from, column } => push(
      out,
      &format!(
        "alter table {} rename column {} to {};",
        table.to_sql(),
        q_ident(from),
        q_ident(&column.name)
      ),
    ),
    Change::AlterColumn(table, before, after) => {
      emit_alter_column(out, table, before, after, after.using.as_ref())
    },
    Change::SetPrimaryKey(table, _, columns) => push(
      out,
      &format!(
        "alter table {} add constraint {} primary key ({});",
        table.to_sql(),
        q_ident(&naming::primary_key(&table.name)),
        columns
          .iter()
          .map(|column| q_ident(column))
          .collect::<Vec<_>>()
          .join(", ")
      ),
    ),
    Change::DropPrimaryKey(table, _) => push(
      out,
      &format!(
        "alter table {} drop constraint {};",
        table.to_sql(),
        q_ident(&naming::primary_key(&table.name))
      ),
    ),
    Change::AddConstraint(table, constraint) => push(
      out,
      &format!(
        "alter table {} add {};",
        table.to_sql(),
        constraint_sql(constraint)
      ),
    ),
    Change::DropConstraint(table, constraint) => push(
      out,
      &format!(
        "alter table {} drop constraint {};",
        table.to_sql(),
        q_ident(&constraint.name)
      ),
    ),
    Change::CreateIndex(index) => {
      let mut statement = String::new();
      emit_index(&mut statement, index);
      out.push_str(&statement);
    },
    Change::DropIndex(index) => push(out, &format!("drop index if exists {};", index.name.to_sql())),
    Change::CreatePartition(table, partition) => {
      let mut statement = String::new();
      emit_partition(&mut statement, table, partition);
      out.push_str(&statement);
    },
    Change::DropPartition(table, partition) => push(
      out,
      &format!("drop table if exists {};", partition_name(table, &partition.name)),
    ),
    Change::CreateView(item) => emit_create(out, |schema| {
      schema.views.insert(item.name.clone(), item.clone());
    }),
    Change::DropView(item) => push(
      out,
      &format!(
        "drop {} if exists {};",
        if item.materialized {
          "materialized view"
        } else {
          "view"
        },
        item.name.to_sql()
      ),
    ),
    Change::ReplaceView(before, after) => replace_view(out, before, after),
    Change::CreateFunction(item) => emit_create(out, |schema| {
      schema.functions.insert(item.key.clone(), item.clone());
    }),
    Change::DropFunction(item) => drop_routine(out, "function", &item.key),
    Change::ReplaceFunction(_, after) => emit_create(out, |schema| {
      schema.functions.insert(after.key.clone(), after.clone());
    }),
    Change::CreateProcedure(item) => emit_create(out, |schema| {
      schema.procedures.insert(item.key.clone(), item.clone());
    }),
    Change::DropProcedure(item) => drop_routine(out, "procedure", &item.key),
    Change::ReplaceProcedure(_, after) => emit_create(out, |schema| {
      schema.procedures.insert(after.key.clone(), after.clone());
    }),
    Change::CreateTrigger(item) => emit_create(out, |schema| {
      schema.triggers.insert(item.name.clone(), item.clone());
    }),
    Change::DropTrigger(item) => drop_trigger(out, item),
    Change::AlterTrigger(before, after) => {
      drop_trigger(out, before);
      emit_create(out, |schema| {
        schema.triggers.insert(after.name.clone(), after.clone());
      });
    },
    Change::CreatePolicy(item) => emit_create(out, |schema| {
      schema.policies.insert(item.name.clone(), item.clone());
    }),
    Change::DropPolicy(item) => push(
      out,
      &format!(
        "drop policy if exists {} on {};",
        q_ident(&item.name.name),
        item.table.to_sql()
      ),
    ),
    Change::AlterPolicy(_, after) => emit_alter_policy(out, after),
    Change::CreateRole(item) => emit_create(out, |schema| {
      schema.roles.insert(item.name.clone(), item.clone());
    }),
    Change::DropRole(item) => push(out, &format!("drop role if exists {};", q_ident(&item.name))),
    Change::AlterRole(_, after) => emit_alter_role(out, after),
    Change::Grant(grant) => emit_create(out, |schema| {
      schema.grants.push(grant.clone());
    }),
    Change::Revoke(grant) => emit_revoke(out, grant),
    Change::CreateDefaultPrivilege(privilege) => emit_create(out, |schema| {
      schema.default_privileges.push(privilege.clone());
    }),
    Change::DropDefaultPrivilege(privilege) => emit_drop_default_privilege(out, privilege),
    Change::CreatePublication(item) => emit_create(out, |schema| {
      schema.publications.insert(item.name.clone(), item.clone());
    }),
    Change::DropPublication(item) => push(
      out,
      &format!("drop publication if exists {};", q_ident(&item.name)),
    ),
    Change::AlterPublication(_, after) => emit_alter_publication(out, after),
    Change::CreateSubscription(item) => emit_create(out, |schema| {
      schema.subscriptions.insert(item.name.clone(), item.clone());
    }),
    Change::DropSubscription(item) => push(
      out,
      &format!("drop subscription if exists {};", q_ident(&item.name)),
    ),
    Change::AlterSubscription(_, after) => emit_alter_subscription(out, after),
    Change::CreateStatistics(item) => emit_create(out, |schema| {
      schema.statistics.insert(item.name.clone(), item.clone());
    }),
    Change::DropStatistics(item) => push(out, &format!("drop statistics if exists {};", item.name.to_sql())),
    Change::AlterStatistics(_, after) => {
      push(
        out,
        &format!("drop statistics if exists {};", after.name.to_sql()),
      );
      emit_create(out, |schema| {
        schema.statistics.insert(after.name.clone(), after.clone());
      });
    },
    Change::RawAppend(raw) => push(out, raw.up.as_str()),
    Change::RawRemove(raw) => emit_raw_remove(out, raw),
  }
}
