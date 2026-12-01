//! DOWN direction emission.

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
  emit_create,
  emit_drop_default_privilege,
  emit_revoke,
  partition_name,
  replace_view,
};
use super::up::emit_up;

pub(super) fn emit_down(out: &mut String, change: &Change) {
  match change {
    Change::CreateSchema(item) => {
      push(out, &format!("drop schema if exists {};", q_ident(&item.name)));
    },
    Change::DropSchema(item) => emit_create(out, |schema| {
      schema.schemas.insert(item.name.clone(), item.clone());
    }),
    Change::AlterSchema(_, before) => emit_up(out, &Change::AlterSchema(before.clone(), before.clone())),
    Change::CreateExtension(item) => push(out, &format!("drop extension if exists {};", q_ident(&item.name))),
    Change::DropExtension(item) => emit_create(out, |schema| {
      schema.extensions.insert(item.name.clone(), item.clone());
    }),
    Change::AlterExtension(_, before) => {
      emit_up(out, &Change::AlterExtension(before.clone(), before.clone()))
    },
    Change::CreateEnum(item) => drop_type(out, &item.name),
    Change::DropEnum(item) => emit_create(out, |schema| {
      schema.enums.insert(item.name.clone(), item.clone());
    }),
    Change::AlterEnum(_, before) => emit_up(out, &Change::AlterEnum(before.clone(), before.clone())),
    Change::AddEnumValue { value, .. } => push(
      out,
      &format!("-- midas: cannot remove enum value {} in DOWN", q_literal(value)),
    ),
    Change::RecreateEnum(after, before) => {
      drop_type(out, &after.name);
      emit_create(out, |schema| {
        schema.enums.insert(before.name.clone(), before.clone());
      });
    },
    Change::CreateDomain(item) => drop_type(out, &item.name),
    Change::DropDomain(item) => emit_create(out, |schema| {
      schema.domains.insert(item.name.clone(), item.clone());
    }),
    Change::AlterDomain(after, before) => emit_alter_domain(out, after, before),
    Change::CreateComposite(item) => drop_type(out, &item.name),
    Change::DropComposite(item) => emit_create(out, |schema| {
      schema.composites.insert(item.name.clone(), item.clone());
    }),
    Change::AlterComposite(after, before) => emit_alter_composite(out, after, before),
    Change::CreateRange(item) => drop_type(out, &item.name),
    Change::DropRange(item) => emit_create(out, |schema| {
      schema.ranges.insert(item.name.clone(), item.clone());
    }),
    Change::AlterRange(after, before) => {
      drop_type(out, &after.name);
      emit_create(out, |schema| {
        schema.ranges.insert(before.name.clone(), before.clone());
      });
    },
    Change::CreateCollation(item) => push(out, &format!("drop collation if exists {};", item.name.to_sql())),
    Change::DropCollation(item) => emit_create(out, |schema| {
      schema.collations.insert(item.name.clone(), item.clone());
    }),
    Change::AlterCollation(after, before) => {
      push(out, &format!("drop collation if exists {};", after.name.to_sql()));
      emit_create(out, |schema| {
        schema.collations.insert(before.name.clone(), before.clone());
      });
    },
    Change::CreateSequence(item) => push(out, &format!("drop sequence if exists {};", item.name.to_sql())),
    Change::DropSequence(item) => emit_create(out, |schema| {
      schema.sequences.insert(item.name.clone(), item.clone());
    }),
    Change::AlterSequence(after, before) => emit_alter_sequence(out, after, before),
    Change::CreateTable(item) => push(out, &format!("drop table if exists {};", item.name.to_sql())),
    Change::DropTable(item) => emit_create(out, |schema| {
      schema.tables.insert(item.name.clone(), item.clone());
    }),
    Change::RenameTable { table, from } => push(
      out,
      &format!(
        "alter table {} rename to {};",
        table.name.to_sql(),
        q_ident(&from.name)
      ),
    ),
    Change::AlterTable(after, before) => emit_alter_table(out, after, before),
    Change::AddColumn(table, column) => push(
      out,
      &format!(
        "alter table {} drop column {};",
        table.to_sql(),
        q_ident(&column.name)
      ),
    ),
    Change::DropColumn(table, column) => push(
      out,
      &format!(
        "alter table {} add column {};",
        table.to_sql(),
        column_sql(column)
      ),
    ),
    Change::RenameColumn { table, from, column } => push(
      out,
      &format!(
        "alter table {} rename column {} to {};",
        table.to_sql(),
        q_ident(&column.name),
        q_ident(from)
      ),
    ),
    Change::AlterColumn(table, before, after) => {
      emit_alter_column(out, table, after, before, before.using.as_ref())
    },
    Change::SetPrimaryKey(table, before, _) => match before {
      Some(columns) => push(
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
      None => push(
        out,
        &format!(
          "alter table {} drop constraint {};",
          table.to_sql(),
          q_ident(&naming::primary_key(&table.name))
        ),
      ),
    },
    Change::DropPrimaryKey(table, columns) => push(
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
    Change::AddConstraint(table, constraint) => push(
      out,
      &format!(
        "alter table {} drop constraint {};",
        table.to_sql(),
        q_ident(&constraint.name)
      ),
    ),
    Change::DropConstraint(table, constraint) => push(
      out,
      &format!(
        "alter table {} add {};",
        table.to_sql(),
        constraint_sql(constraint)
      ),
    ),
    Change::CreateIndex(index) => push(out, &format!("drop index if exists {};", index.name.to_sql())),
    Change::DropIndex(index) => {
      let mut statement = String::new();
      emit_index(&mut statement, index);
      out.push_str(&statement);
    },
    Change::CreatePartition(table, partition) => push(
      out,
      &format!("drop table if exists {};", partition_name(table, &partition.name)),
    ),
    Change::DropPartition(table, partition) => {
      let mut statement = String::new();
      emit_partition(&mut statement, table, partition);
      out.push_str(&statement);
    },
    Change::CreateView(item) => push(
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
    Change::DropView(item) => emit_create(out, |schema| {
      schema.views.insert(item.name.clone(), item.clone());
    }),
    Change::ReplaceView(before, after) => replace_view(out, after, before),
    Change::CreateFunction(item) => drop_routine(out, "function", &item.key),
    Change::DropFunction(item) => emit_create(out, |schema| {
      schema.functions.insert(item.key.clone(), item.clone());
    }),
    Change::ReplaceFunction(_after, before) => emit_create(out, |schema| {
      schema.functions.insert(before.key.clone(), before.clone());
    }),
    Change::CreateProcedure(item) => drop_routine(out, "procedure", &item.key),
    Change::DropProcedure(item) => emit_create(out, |schema| {
      schema.procedures.insert(item.key.clone(), item.clone());
    }),
    Change::ReplaceProcedure(_after, before) => emit_create(out, |schema| {
      schema.procedures.insert(before.key.clone(), before.clone());
    }),
    Change::CreateTrigger(item) => drop_trigger(out, item),
    Change::DropTrigger(item) => emit_create(out, |schema| {
      schema.triggers.insert(item.name.clone(), item.clone());
    }),
    Change::AlterTrigger(after, before) => {
      drop_trigger(out, after);
      emit_create(out, |schema| {
        schema.triggers.insert(before.name.clone(), before.clone());
      });
    },
    Change::CreatePolicy(item) => push(
      out,
      &format!(
        "drop policy if exists {} on {};",
        q_ident(&item.name.name),
        item.table.to_sql()
      ),
    ),
    Change::DropPolicy(item) => emit_create(out, |schema| {
      schema.policies.insert(item.name.clone(), item.clone());
    }),
    Change::AlterPolicy(_after, before) => emit_alter_policy(out, before),
    Change::CreateRole(item) => push(out, &format!("drop role if exists {};", q_ident(&item.name))),
    Change::DropRole(item) => emit_create(out, |schema| {
      schema.roles.insert(item.name.clone(), item.clone());
    }),
    Change::AlterRole(_after, before) => emit_alter_role(out, before),
    Change::Grant(grant) => emit_revoke(out, grant),
    Change::Revoke(grant) => emit_create(out, |schema| {
      schema.grants.push(grant.clone());
    }),
    Change::CreateDefaultPrivilege(privilege) => emit_drop_default_privilege(out, privilege),
    Change::DropDefaultPrivilege(privilege) => emit_create(out, |schema| {
      schema.default_privileges.push(privilege.clone());
    }),
    Change::CreatePublication(item) => push(
      out,
      &format!("drop publication if exists {};", q_ident(&item.name)),
    ),
    Change::DropPublication(item) => emit_create(out, |schema| {
      schema.publications.insert(item.name.clone(), item.clone());
    }),
    Change::AlterPublication(_after, before) => emit_alter_publication(out, before),
    Change::CreateSubscription(item) => push(
      out,
      &format!("drop subscription if exists {};", q_ident(&item.name)),
    ),
    Change::DropSubscription(item) => emit_create(out, |schema| {
      schema.subscriptions.insert(item.name.clone(), item.clone());
    }),
    Change::AlterSubscription(_after, before) => emit_alter_subscription(out, before),
    Change::CreateStatistics(item) => {
      push(out, &format!("drop statistics if exists {};", item.name.to_sql()))
    },
    Change::DropStatistics(item) => emit_create(out, |schema| {
      schema.statistics.insert(item.name.clone(), item.clone());
    }),
    Change::AlterStatistics(after, before) => {
      push(
        out,
        &format!("drop statistics if exists {};", after.name.to_sql()),
      );
      emit_create(out, |schema| {
        schema.statistics.insert(before.name.clone(), before.clone());
      });
    },
    Change::RawAppend(raw) => match &raw.down {
      Some(down) => push(out, down.as_str()),
      None => push(out, &format!("-- midas: raw block `{}` has no DOWN", raw.name)),
    },
    Change::RawRemove(raw) => push(out, raw.up.as_str()),
  }
}
