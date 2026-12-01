//! Postgres catalog introspection into the schema IR.

use std::collections::{
  BTreeMap,
  BTreeSet,
};

use postgres::Client;

use crate::schema::ir;
use crate::schema::ir::QualifiedName;
use crate::schema::types::PgType;
use crate::Result;

/// Introspection scope and filters.
#[derive(Debug, Clone, Default)]
pub struct Options {
  /// Schemas to inspect. Empty means `public`.
  pub schemas: Vec<String>,
  /// Shell-style patterns excluded from the result.
  pub ignore: Vec<String>,
  /// Emit unsupported event triggers as raw blocks.
  pub include_raw: bool,
}

/// Introspection output with non-fatal warnings.
#[derive(Debug, Clone)]
pub struct Output {
  /// Resolved IR.
  pub schema: ir::Schema,
  /// Unsupported objects and other non-fatal findings.
  pub warnings: Vec<String>,
}

/// Introspect a Postgres database.
pub fn introspect(client: &mut Client, options: &Options) -> Result<Output> {
  let schemas = if options.schemas.is_empty() {
    vec!["public".to_string()]
  } else {
    options.schemas.clone()
  };
  let mut warnings = Vec::new();
  let mut schema = ir::Schema {
    project: ir::Project {
      dialect: "postgres".to_string(),
      default_schema: schemas[0].clone(),
      create_default_schema: false,
    },
    ..ir::Schema::default()
  };

  load_schemas(client, &schemas, &mut schema)?;
  load_extensions(client, &schemas, &mut schema)?;
  load_enums(client, &schemas, &mut schema)?;
  load_domains(client, &schemas, &mut schema)?;
  load_composites(client, &schemas, &mut schema)?;
  load_ranges(client, &schemas, &mut schema)?;
  load_collations(client, &schemas, &mut schema)?;
  load_sequences(client, &schemas, &mut schema)?;
  load_tables(client, &schemas, &mut schema, &mut warnings)?;
  load_views(client, &schemas, &mut schema)?;
  load_functions(client, &schemas, &mut schema, &mut warnings)?;
  load_triggers(client, &schemas, &mut schema)?;
  load_policies(client, &schemas, &mut schema)?;
  load_roles(client, &mut schema)?;
  load_grants(client, &schemas, &mut schema)?;
  load_publications(client, &mut schema)?;
  load_statistics(client, &schemas, &mut schema)?;
  load_unsupported(client, &schemas, options.include_raw, &mut schema, &mut warnings)?;

  filter_ignored(&mut schema, &options.ignore);
  Ok(Output { schema, warnings })
}

fn load_schemas(client: &mut Client, schemas: &[String], out: &mut ir::Schema) -> Result<()> {
  for row in client.query(
    "select nspname, obj_description(oid, 'pg_namespace') \
     from pg_namespace where nspname = any($1) order by nspname",
    &[&schemas],
  )? {
    let name: String = row.get(0);
    out.schemas.insert(
      name.clone(),
      ir::SchemaDef {
        name,
        authorization: None,
        comment: row.get(1),
      },
    );
  }
  Ok(())
}

fn load_extensions(client: &mut Client, _schemas: &[String], out: &mut ir::Schema) -> Result<()> {
  for row in client.query(
    "select e.extname, n.nspname, e.extversion, obj_description(e.oid, 'pg_extension') \
     from pg_extension e join pg_namespace n on n.oid = e.extnamespace \
     where e.extname <> 'plpgsql' order by e.extname",
    &[],
  )? {
    let name: String = row.get(0);
    out.extensions.insert(
      name.clone(),
      ir::Extension {
        name,
        schema: Some(row.get(1)),
        version: Some(row.get(2)),
        comment: row.get(3),
      },
    );
  }
  Ok(())
}

fn load_enums(client: &mut Client, schemas: &[String], out: &mut ir::Schema) -> Result<()> {
  let rows = client.query(
    "select n.nspname, t.typname, e.enumlabel, obj_description(t.oid, 'pg_type') \
     from pg_type t join pg_namespace n on n.oid = t.typnamespace \
     join pg_enum e on e.enumtypid = t.oid \
     where t.typtype = 'e' and n.nspname = any($1) \
       and not exists (select 1 from pg_depend d where d.classid = 'pg_type'::regclass and d.objid = t.oid and d.deptype = 'e') \
     order by n.nspname, t.typname, e.enumsortorder",
    &[&schemas],
  )?;
  for row in rows {
    let schema: String = row.get(0);
    let name: String = row.get(1);
    let value: String = row.get(2);
    let key = QualifiedName::new(Some(schema), name);
    out
      .enums
      .entry(key.clone())
      .or_insert_with(|| ir::EnumType {
        name: key,
        values: Vec::new(),
        on_remove_value: None,
        comment: row.get(3),
      })
      .values
      .push(value);
  }
  Ok(())
}

fn load_domains(client: &mut Client, schemas: &[String], out: &mut ir::Schema) -> Result<()> {
  for row in client.query(
    "select n.nspname, t.typname, format_type(t.typbasetype, t.typtypmod), t.typnotnull, \
       t.typdefault, c.collname, cn.nspname, obj_description(t.oid, 'pg_type'), t.oid \
     from pg_type t join pg_namespace n on n.oid = t.typnamespace \
     left join pg_collation c on c.oid = t.typcollation \
     left join pg_namespace cn on cn.oid = c.collnamespace \
     where t.typtype = 'd' and n.nspname = any($1) \
       and not exists (select 1 from pg_depend d where d.classid = 'pg_type'::regclass and d.objid = t.oid and d.deptype = 'e') \
       order by n.nspname, t.typname",
    &[&schemas],
  )? {
    let schema: String = row.get(0);
    let name: String = row.get(1);
    let oid: postgres::types::Oid = row.get(8);
    let mut constraints = Vec::new();
    for constraint in client.query(
      "select conname, pg_get_constraintdef(oid) from pg_constraint where contypid = $1 order by conname",
      &[&oid],
    )? {
      constraints.push(ir::DomainConstraint {
        name: Some(constraint.get(0)),
        expr: crate::schema::expr::SqlExpr::new(strip_check(
          &constraint.get::<_, String>(1),
        ))?,
      });
    }
    let qualified = QualifiedName::new(Some(schema), name);
    out.domains.insert(
      qualified.clone(),
      ir::DomainType {
        name: qualified,
        ty: PgType::parse(&row.get::<_, String>(2))?,
        not_null: row.get(3),
        default: row.get::<_, Option<String>>(4).and_then(parse_default),
        collation: collation(row.get(5), row.get(6)),
        constraints,
        comment: row.get(7),
      },
    );
  }
  Ok(())
}

fn load_composites(client: &mut Client, schemas: &[String], out: &mut ir::Schema) -> Result<()> {
  for row in client.query(
    "select n.nspname, t.typname, t.typrelid, obj_description(t.oid, 'pg_type') \
     from pg_type t join pg_namespace n on n.oid = t.typnamespace \
     join pg_class c on c.oid = t.typrelid \
     where t.typtype = 'c' and c.relkind = 'c' and n.nspname = any($1) \
       and not exists (select 1 from pg_depend d where d.classid = 'pg_type'::regclass and d.objid = t.oid and d.deptype = 'e') \
     order by n.nspname, t.typname",
    &[&schemas],
  )? {
    let schema: String = row.get(0);
    let name: String = row.get(1);
    let relid: postgres::types::Oid = row.get(2);
    let mut fields = Vec::new();
    for field in client.query(
      "select a.attname, format_type(a.atttypid, a.atttypmod), c.collname, cn.nspname, \
         col_description(a.attrelid, a.attnum) \
       from pg_attribute a left join pg_collation c on c.oid = a.attcollation \
       left join pg_namespace cn on cn.oid = c.collnamespace \
       where a.attrelid = $1 and a.attnum > 0 and not a.attisdropped order by a.attnum",
      &[&relid],
    )? {
      fields.push(ir::CompositeField {
        name: field.get(0),
        ty: PgType::parse(&field.get::<_, String>(1))?,
        collation: collation(field.get(2), field.get(3)),
        comment: field.get(4),
      });
    }
    let qualified = QualifiedName::new(Some(schema), name);
    out.composites.insert(
      qualified.clone(),
      ir::CompositeType {
        name: qualified,
        fields,
        comment: row.get(3),
      },
    );
  }
  Ok(())
}

fn load_ranges(client: &mut Client, schemas: &[String], out: &mut ir::Schema) -> Result<()> {
  for row in client.query(
    "select n.nspname, t.typname, format_type(r.rngsubtype, null), oc.opcname, \
       c.collname, cn.nspname, obj_description(t.oid, 'pg_type'), mt.typname, mn.nspname \
     from pg_range r join pg_type t on t.oid = r.rngtypid \
     join pg_namespace n on n.oid = t.typnamespace \
     join pg_opclass oc on oc.oid = r.rngsubopc \
     left join pg_collation c on c.oid = r.rngcollation \
     left join pg_namespace cn on cn.oid = c.collnamespace \
     left join pg_type mt on mt.oid = r.rngmultitypid \
     left join pg_namespace mn on mn.oid = mt.typnamespace \
     where n.nspname = any($1) \
       and not exists (select 1 from pg_depend d where d.classid = 'pg_type'::regclass and d.objid = t.oid and d.deptype = 'e') \
       order by n.nspname, t.typname",
    &[&schemas],
  )? {
    let qualified = QualifiedName::new(row.get(0), row.get::<_, String>(1));
    out.ranges.insert(
      qualified.clone(),
      ir::RangeType {
        name: qualified,
        subtype: PgType::parse(&row.get::<_, String>(2))?,
        subtype_opclass: row.get(3),
        collation: collation(row.get(4), row.get(5)),
        canonical: None,
        subtype_diff: None,
        multirange_type_name: row
          .get::<_, Option<String>>(7)
          .map(|name| QualifiedName::new(row.get(8), name)),
        comment: row.get(6),
      },
    );
  }
  Ok(())
}

fn load_collations(client: &mut Client, schemas: &[String], out: &mut ir::Schema) -> Result<()> {
  for row in client.query(
    "select n.nspname, c.collname, coalesce(c.colliculocale, c.collcollate), c.collprovider, \
       c.collisdeterministic, obj_description(c.oid, 'pg_collation') \
     from pg_collation c join pg_namespace n on n.oid = c.collnamespace \
     where n.nspname = any($1) \
       and not exists (select 1 from pg_depend d where d.classid = 'pg_collation'::regclass and d.objid = c.oid and d.deptype = 'e') \
       order by n.nspname, c.collname",
    &[&schemas],
  )? {
    let qualified = QualifiedName::new(row.get(0), row.get::<_, String>(1));
    out.collations.insert(
      qualified.clone(),
      ir::Collation {
        name: qualified,
        locale: row.get(2),
        provider: Some(provider(row.get(3))),
        deterministic: row.get(4),
        comment: row.get(5),
      },
    );
  }
  Ok(())
}

fn load_sequences(client: &mut Client, schemas: &[String], out: &mut ir::Schema) -> Result<()> {
  for row in client.query(
    "select n.nspname, c.relname, s.seqstart, s.seqincrement, s.seqmin, s.seqmax, \
       s.seqcache, s.seqcycle, tn.nspname, tc.relname, a.attname, \
       obj_description(c.oid, 'pg_class') \
     from pg_class c join pg_namespace n on n.oid = c.relnamespace \
     join pg_sequence s on s.seqrelid = c.oid \
     left join pg_depend d on d.objid = c.oid and d.deptype = 'a' \
     left join pg_class tc on tc.oid = d.refobjid \
     left join pg_namespace tn on tn.oid = tc.relnamespace \
     left join pg_attribute a on a.attrelid = d.refobjid and a.attnum = d.refobjsubid \
     where c.relkind = 'S' and n.nspname = any($1) \
       and not exists (select 1 from pg_depend d where d.classid = 'pg_class'::regclass and d.objid = c.oid and d.deptype = 'e') \
       and not exists (select 1 from pg_depend d where d.objid = c.oid and d.deptype = 'i') \
       order by n.nspname, c.relname",
    &[&schemas],
  )? {
    let qualified = QualifiedName::new(row.get(0), row.get::<_, String>(1));
    let owned_by = row
      .get::<_, Option<String>>(9)
      .map(|table| ir::QualifiedColumn {
        table: QualifiedName::new(row.get(8), table),
        column: row.get::<_, Option<String>>(10).unwrap_or_default(),
      });
    out.sequences.insert(
      qualified.clone(),
      ir::Sequence {
        name: qualified,
        start: row.get(2),
        increment: row.get(3),
        min_value: row.get(4),
        max_value: row.get(5),
        cache: row.get(6),
        cycle: row.get(7),
        owned_by,
        comment: row.get(11),
      },
    );
  }
  Ok(())
}

fn load_tables(
  client: &mut Client,
  schemas: &[String],
  out: &mut ir::Schema,
  warnings: &mut Vec<String>,
) -> Result<()> {
  let tables = client.query(
    "select n.nspname, c.relname, c.relkind, c.relpersistence, c.reloptions, \
       c.relrowsecurity, c.relforcerowsecurity, c.relreplident, am.amname, ts.spcname, \
       obj_description(c.oid, 'pg_class'), c.oid, pt.partstrat, pt.partattrs \
     from pg_class c join pg_namespace n on n.oid = c.relnamespace \
     left join pg_am am on am.oid = c.relam \
     left join pg_tablespace ts on ts.oid = c.reltablespace \
     left join pg_partitioned_table pt on pt.partrelid = c.oid \
     where c.relkind in ('r', 'p') and n.nspname = any($1) \
       and not exists (select 1 from pg_depend d where d.classid = 'pg_class'::regclass and d.objid = c.oid and d.deptype = 'e') \
       order by n.nspname, c.relname",
    &[&schemas],
  )?;
  for row in tables {
    let schema: String = row.get(0);
    let name: String = row.get(1);
    let relid: postgres::types::Oid = row.get(11);
    let qualified = QualifiedName::new(Some(schema), name);
    let mut table = ir::Table {
      name: qualified.clone(),
      comment: row.get(10),
      primary_key: None,
      unlogged: row.get::<_, i8>(3) == b'u' as i8,
      row_level_security: row.get(5),
      force_row_level_security: row.get(6),
      replica_identity: Some(replica_identity(row.get(7))),
      tablespace: row.get(9),
      access_method: row.get(8),
      options: parse_options(row.get(4)),
      inherits: inherited_tables(client, relid)?,
      columns: Default::default(),
      constraints: Vec::new(),
      indexes: Vec::new(),
      partition_by: partition_by(client, relid, row.get(12), row.get(13))?,
      partitions: Vec::new(),
      was: None,
    };
    load_columns(client, relid, &mut table)?;
    load_constraints(client, relid, &mut table)?;
    load_indexes(client, relid, &qualified, &mut table)?;
    load_partitions(client, relid, &mut table)?;
    if table.partition_by.is_none() && !table.partitions.is_empty() {
      warnings.push(format!("table `{qualified}` has partitions without strategy"));
    }
    out.tables.insert(qualified, table);
  }
  Ok(())
}

fn load_columns(client: &mut Client, relid: postgres::types::Oid, table: &mut ir::Table) -> Result<()> {
  for row in client.query(
    "select a.attname, format_type(a.atttypid, a.atttypmod), a.attnotnull, \
       pg_get_expr(d.adbin, d.adrelid), a.attidentity, a.attgenerated, \
       c.collname, cn.nspname, a.attcompression, a.attstorage, \
       col_description(a.attrelid, a.attnum) \
     from pg_attribute a left join pg_attrdef d on d.adrelid = a.attrelid and d.adnum = a.attnum \
     left join pg_collation c on c.oid = a.attcollation \
     left join pg_namespace cn on cn.oid = c.collnamespace \
     where a.attrelid = $1 and a.attnum > 0 and not a.attisdropped order by a.attnum",
    &[&relid],
  )? {
    let name: String = row.get(0);
    let identity: i8 = row.get(4);
    let generated: i8 = row.get(5);
    let default: Option<String> = row.get(3);
    let (default, generated) = if generated == b's' as i8 {
      (
        None,
        Some(ir::Generated {
          expr: crate::schema::expr::SqlExpr::new(default.unwrap_or_default())?,
          stored: true,
        }),
      )
    } else {
      (default.and_then(parse_default), None)
    };
    table.columns.insert(
      name.clone(),
      ir::Column {
        name,
        ty: PgType::parse(&row.get::<_, String>(1))?,
        nullable: !row.get::<_, bool>(2),
        default,
        identity: (identity != 0).then_some(ir::Identity {
          always: identity == b'a' as i8,
          start: None,
          increment: None,
          min_value: None,
          max_value: None,
          cache: None,
          cycle: false,
        }),
        generated,
        using: None,
        collation: collation(row.get(6), row.get(7)),
        compression: compression(row.get(8)),
        storage: storage(row.get(9)),
        comment: row.get(10),
        was: None,
      },
    );
  }
  Ok(())
}

fn load_constraints(client: &mut Client, relid: postgres::types::Oid, table: &mut ir::Table) -> Result<()> {
  let column_names = table.columns.keys().cloned().collect::<Vec<_>>();
  for row in client.query(
    "select con.conname, con.contype, con.conkey, con.confkey, fn.nspname, fc.relname, \
       con.confupdtype, con.confdeltype, con.confmatchtype, con.condeferrable, \
       con.condeferred, con.convalidated, pg_get_constraintdef(con.oid), con.confrelid \
     from pg_constraint con left join pg_class fc on fc.oid = con.confrelid \
     left join pg_namespace fn on fn.oid = fc.relnamespace \
     where con.conrelid = $1 order by con.conname",
    &[&relid],
  )? {
    let name: String = row.get(0);
    let kind: i8 = row.get(1);
    let key: Vec<i16> = row.get(2);
    let columns = key
      .iter()
      .filter_map(|index| {
        usize::try_from(*index)
          .ok()
          .and_then(|index| column_names.get(index - 1))
          .cloned()
      })
      .collect::<Vec<_>>();
    let definition: String = row.get(12);
    let constraint = match kind {
      x if x == b'p' as i8 => {
        table.primary_key = Some(columns);
        continue;
      },
      x if x == b'u' as i8 => ir::Constraint {
        name,
        kind: ir::ConstraintType::Unique,
        columns,
        references: None,
        on_delete: None,
        on_update: None,
        match_type: None,
        deferrable: row.get(9),
        initially_deferred: row.get(10),
        not_valid: !row.get::<_, bool>(11),
        expr: None,
        nulls_not_distinct: false,
        no_inherit: false,
        method: None,
        elements: Vec::new(),
        where_clause: None,
      },
      x if x == b'c' as i8 => ir::Constraint {
        name,
        kind: ir::ConstraintType::Check,
        columns,
        references: None,
        on_delete: None,
        on_update: None,
        match_type: None,
        deferrable: row.get(9),
        initially_deferred: row.get(10),
        not_valid: !row.get::<_, bool>(11),
        expr: Some(crate::schema::expr::SqlExpr::new(strip_check(&definition))?),
        nulls_not_distinct: false,
        no_inherit: false,
        method: None,
        elements: Vec::new(),
        where_clause: None,
      },
      x if x == b'f' as i8 => {
        let target_columns: Vec<i16> = row.get(3);
        let target = QualifiedName::new(row.get(4), row.get::<_, String>(5));
        let target_columns = target_column_names(client, target_columns, row.get(13))?;
        ir::Constraint {
          name,
          kind: ir::ConstraintType::ForeignKey,
          columns,
          references: Some(ir::ForeignKey {
            table: target,
            columns: target_columns,
          }),
          on_delete: fk_action(row.get(7)),
          on_update: fk_action(row.get(6)),
          match_type: fk_match(row.get(8)),
          deferrable: row.get(9),
          initially_deferred: row.get(10),
          not_valid: !row.get::<_, bool>(11),
          expr: None,
          nulls_not_distinct: false,
          no_inherit: false,
          method: None,
          elements: Vec::new(),
          where_clause: None,
        }
      },
      x if x == b'x' as i8 => ir::Constraint {
        name,
        kind: ir::ConstraintType::Exclude,
        columns,
        references: None,
        on_delete: None,
        on_update: None,
        match_type: None,
        deferrable: row.get(9),
        initially_deferred: row.get(10),
        not_valid: !row.get::<_, bool>(11),
        expr: None,
        nulls_not_distinct: false,
        no_inherit: false,
        method: Some(exclusion_method(&definition)),
        elements: Vec::new(),
        where_clause: None,
      },
      _ => continue,
    };
    table.constraints.push(constraint);
  }
  Ok(())
}

fn load_indexes(
  client: &mut Client,
  relid: postgres::types::Oid,
  table_name: &QualifiedName,
  table: &mut ir::Table,
) -> Result<()> {
  let column_names = table.columns.keys().cloned().collect::<Vec<_>>();
  for row in client.query(
    "select ic.relname, i.indisunique, am.amname, i.indkey, i.indnkeyatts, \
       pg_get_expr(i.indexprs, i.indrelid), pg_get_expr(i.indpred, i.indrelid), \
       ts.spcname, i.indoption, i.indnatts, \
       (select array_agg(case when oc.opcdefault then null else oc.opcname end order by ord) \
        from unnest(i.indclass) with ordinality as u(ocoid, ord) join pg_opclass oc on oc.oid = u.ocoid), \
       ic.reloptions \
     from pg_index i join pg_class ic on ic.oid = i.indexrelid \
     join pg_am am on am.oid = ic.relam \
     left join pg_tablespace ts on ts.oid = ic.reltablespace \
     where i.indrelid = $1 \
       and not exists (select 1 from pg_constraint con where con.conindid = i.indexrelid and con.contype in ('p', 'u', 'x')) \
       order by ic.relname",
    &[&relid],
  )? {
    let name: String = row.get(0);
    let unique: bool = row.get(1);
    let method: String = row.get(2);
    let key: Vec<i16> = row.get(3);
    let key_count: i16 = row.get(4);
    let expression: Option<String> = row.get(5);
    let predicate: Option<String> = row.get(6);
    let mut elements = Vec::new();
    if let Some(expression) = expression {
      for expr in split_expressions(&expression) {
        elements.push(ir::IndexElement {
          column: None,
          expr: Some(crate::schema::expr::SqlExpr::new(expr)?),
          order: None,
          nulls: None,
          opclass: None,
          collation: None,
        });
      }
    }
    let options: Vec<i16> = row.get(8);
    let total_count: i16 = row.get(9);
    let opclasses: Vec<Option<String>> = row.get(10);
    for (position, index) in key
      .iter()
      .take(usize::try_from(key_count).unwrap_or(0))
      .enumerate()
    {
      if *index == 0 {
        continue;
      }
      if let Some(column) = usize::try_from(*index)
        .ok()
        .and_then(|index| column_names.get(index - 1))
      {
        let option = options.get(position).copied().unwrap_or(0);
        elements.push(ir::IndexElement {
          column: Some(column.clone()),
          expr: None,
          order: (option & 1 != 0).then(|| "desc".to_string()),
          nulls: if option & 2 != 0 {
            Some("first".to_string())
          } else {
            Some("last".to_string())
          },
          opclass: opclasses.get(position).cloned().flatten(),
          collation: None,
        });
      }
    }
    let include = key
      .iter()
      .skip(usize::try_from(key_count).unwrap_or(0))
      .take(
        usize::try_from(total_count.saturating_sub(key_count)).unwrap_or(0),
      )
      .filter_map(|index| {
        usize::try_from(*index)
          .ok()
          .and_then(|index| column_names.get(index - 1))
          .cloned()
      })
      .collect::<Vec<_>>();
    if elements.is_empty() {
      continue;
    }
    table.indexes.push(ir::Index {
      name: QualifiedName::new(table_name.schema.clone(), name),
      table: table_name.clone(),
      method: Some(method),
      unique,
      columns: elements,
      include,
      where_clause: predicate
        .map(crate::schema::expr::SqlExpr::new)
        .transpose()?,
      with: parse_options(row.get(11)),
      tablespace: row.get(7),
      concurrent: false,
      nulls_not_distinct: false,
    });
  }
  Ok(())
}

fn load_partitions(client: &mut Client, relid: postgres::types::Oid, table: &mut ir::Table) -> Result<()> {
  for row in client.query(
    "select c.relname, pg_get_expr(c.relpartbound, c.oid) \
     from pg_inherits i join pg_class c on c.oid = i.inhrelid where i.inhparent = $1 order by c.relname",
    &[&relid],
  )? {
    table.partitions.push(ir::Partition {
      name: row.get(0),
      bound: parse_partition_bound(&row.get::<_, String>(1)),
    });
  }
  Ok(())
}

fn load_views(client: &mut Client, schemas: &[String], out: &mut ir::Schema) -> Result<()> {
  for row in client.query(
    "select n.nspname, c.relname, c.relkind, pg_get_viewdef(c.oid, true), c.reloptions, \
       obj_description(c.oid, 'pg_class') \
     from pg_class c join pg_namespace n on n.oid = c.relnamespace \
     where c.relkind in ('v', 'm') and n.nspname = any($1) \
       and not exists (select 1 from pg_depend d where d.classid = 'pg_class'::regclass and d.objid = c.oid and d.deptype = 'e') \
       order by n.nspname, c.relname",
    &[&schemas],
  )? {
    let schema: String = row.get(0);
    let name: String = row.get(1);
    let materialized = row.get::<_, i8>(2) == b'm' as i8;
    let qualified = QualifiedName::new(Some(schema), name);
    out.views.insert(
      qualified.clone(),
      ir::View {
        name: qualified,
        materialized,
        definition: crate::schema::expr::SqlExpr::statement(row.get::<_, String>(3)),
        with_data: true,
        options: parse_options(row.get(4)),
        check_option: None,
        indexes: Vec::new(),
        comment: row.get(5),
      },
    );
  }
  Ok(())
}

fn load_functions(
  client: &mut Client,
  schemas: &[String],
  out: &mut ir::Schema,
  warnings: &mut Vec<String>,
) -> Result<()> {
  for row in client.query(
    "select n.nspname, p.proname, p.prokind, \
       (select array_agg(format_type(t, null) order by ord) \
        from unnest(p.proargtypes) with ordinality as u(t, ord)), \
       format_type(p.prorettype, null), l.lanname, p.prosrc, p.provolatile, p.prosecdef, \
       p.proisstrict, p.proleakproof, p.proparallel, p.procost::float8, p.prorows::float8, p.proconfig, \
       obj_description(p.oid, 'pg_proc') \
     from pg_proc p join pg_namespace n on n.oid = p.pronamespace \
     join pg_language l on l.oid = p.prolang \
     where n.nspname = any($1) \
       and not exists (select 1 from pg_depend d where d.classid = 'pg_proc'::regclass and d.objid = p.oid and d.deptype = 'e') \
       order by n.nspname, p.proname, p.oid",
    &[&schemas],
  )? {
    let schema: String = row.get(0);
    let name: String = row.get(1);
    let kind: i8 = row.get(2);
    let args = row
      .get::<_, Option<Vec<String>>>(3)
      .unwrap_or_default()
      .into_iter()
      .map(|arg| {
        Ok(ir::FunctionArg {
          name: None,
          ty: PgType::parse(&arg)?,
          default: None,
          mode: None,
        })
      })
      .collect::<Result<Vec<_>>>()?;
    let display_name = format!("{schema}.{name}");
    let key = ir::FunctionKey {
      name: QualifiedName::new(Some(schema), name),
      arg_types: args.iter().map(|arg| arg.ty.clone()).collect(),
    };
    let returns = row.get::<_, Option<String>>(4);
    let volatility = match row.get::<_, i8>(7) {
      x if x == b'i' as i8 => Some("immutable".to_string()),
      x if x == b's' as i8 => Some("stable".to_string()),
      _ => Some("volatile".to_string()),
    };
    let security = Some(if row.get::<_, bool>(8) {
      "definer".to_string()
    } else {
      "invoker".to_string()
    });
    let parallel = Some(
      match row.get::<_, i8>(11) {
        x if x == b's' as i8 => "safe",
        x if x == b'r' as i8 => "restricted",
        _ => "unsafe",
      }
      .to_string(),
    );
    let set = row.get::<_, Option<Vec<String>>>(14).unwrap_or_default();
    let comment = row.get(15);
    if kind == b'p' as i8 {
      out.procedures.insert(
        key.clone(),
        ir::Procedure {
          key,
          args,
          language: row.get(5),
          body: crate::schema::expr::SqlExpr::statement(row.get::<_, String>(6)),
          security,
          strict: row.get(9),
          leakproof: row.get(10),
          parallel,
          cost: Some(row.get(12)),
          set,
          comment,
        },
      );
    } else if kind == b'f' as i8 {
      out.functions.insert(
        key.clone(),
        ir::Function {
          key,
          args,
          returns: returns.map(|ty| PgType::parse(&ty)).transpose()?,
          language: row.get(5),
          body: crate::schema::expr::SqlExpr::statement(row.get::<_, String>(6)),
          volatility,
          security,
          strict: row.get(9),
          leakproof: row.get(10),
          parallel,
          cost: Some(row.get(12)),
          rows: Some(row.get(13)),
          set,
          comment,
        },
      );
    } else {
      warnings.push(format!("unsupported pg_proc kind for `{display_name}`"));
    }
  }
  Ok(())
}

fn load_triggers(client: &mut Client, schemas: &[String], out: &mut ir::Schema) -> Result<()> {
  for row in client.query(
    "select n.nspname, t.tgname, tc.relname, t.tgtype, fn.nspname, p.proname, \
       pg_get_expr(t.tgqual, t.tgrelid), t.tgoldtable, t.tgnewtable, \
       obj_description(t.oid, 'pg_trigger'), \
       encode(t.tgargs, 'escape') \
     from pg_trigger t join pg_class tc on tc.oid = t.tgrelid \
     join pg_namespace n on n.oid = tc.relnamespace \
     join pg_proc p on p.oid = t.tgfoid join pg_namespace fn on fn.oid = p.pronamespace \
     where not t.tgisinternal and n.nspname = any($1) order by n.nspname, t.tgname",
    &[&schemas],
  )? {
    let schema: String = row.get(0);
    let name: String = row.get(1);
    let table: String = row.get(2);
    let kind: i16 = row.get(3);
    let mut events = Vec::new();
    if kind & 4 != 0 {
      events.push("insert".to_string());
    }
    if kind & 8 != 0 {
      events.push("delete".to_string());
    }
    if kind & 16 != 0 {
      events.push("update".to_string());
    }
    if kind & 32 != 0 {
      events.push("truncate".to_string());
    }
    let timing = if kind & 64 != 0 {
      "instead of"
    } else if kind & 2 != 0 {
      "before"
    } else {
      "after"
    };
    let qualified = QualifiedName::new(Some(schema.clone()), name);
    out.triggers.insert(
      qualified.clone(),
      ir::Trigger {
        name: qualified,
        table: QualifiedName::new(Some(schema), table),
        timing: timing.to_string(),
        events,
        for_each: if kind & 1 != 0 { "row" } else { "statement" }.to_string(),
        when_clause: row
          .get::<_, Option<String>>(6)
          .map(crate::schema::expr::SqlExpr::new)
          .transpose()?,
        execute: ir::TriggerExecute {
          function: QualifiedName::new(row.get(4), row.get::<_, String>(5)),
          args: row
            .get::<_, Option<String>>(10)
            .unwrap_or_default()
            .split("\\000")
            .map(str::trim)
            .filter(|arg| !arg.is_empty())
            .map(ToString::to_string)
            .collect(),
        },
        referencing: {
          let old_table: Option<String> = row.get(7);
          let new_table: Option<String> = row.get(8);
          (old_table.is_some() || new_table.is_some())
            .then_some(ir::TriggerReferencing { old_table, new_table })
        },
        constraint: None,
        comment: row.get(9),
      },
    );
  }
  Ok(())
}

fn load_policies(client: &mut Client, schemas: &[String], out: &mut ir::Schema) -> Result<()> {
  for row in client.query(
    "select n.nspname, p.polname, tc.relname, p.polcmd, p.polpermissive, \
       pg_get_expr(p.polqual, p.polrelid), pg_get_expr(p.polwithcheck, p.polrelid), \
       (select array_agg(coalesce(r.rolname, 'public') order by coalesce(r.rolname, 'public')) \
        from unnest(p.polroles) pid left join pg_roles r on r.oid = pid), \
       obj_description(p.oid, 'pg_policy') \
     from pg_policy p join pg_class tc on tc.oid = p.polrelid \
     join pg_namespace n on n.oid = tc.relnamespace \
     where n.nspname = any($1) order by n.nspname, p.polname",
    &[&schemas],
  )? {
    let schema: String = row.get(0);
    let name: String = row.get(1);
    let table: String = row.get(2);
    let qualified = QualifiedName::new(Some(schema.clone()), name);
    out.policies.insert(
      qualified.clone(),
      ir::Policy {
        name: qualified,
        table: QualifiedName::new(Some(schema), table),
        command: policy_command(row.get(3)),
        permissive: row.get(4),
        roles: row.get::<_, Option<Vec<String>>>(7).unwrap_or_default(),
        using: row
          .get::<_, Option<String>>(5)
          .map(crate::schema::expr::SqlExpr::new)
          .transpose()?,
        with_check: row
          .get::<_, Option<String>>(6)
          .map(crate::schema::expr::SqlExpr::new)
          .transpose()?,
        comment: row.get(8),
      },
    );
  }
  Ok(())
}

fn load_roles(client: &mut Client, out: &mut ir::Schema) -> Result<()> {
  for row in client.query(
    "select r.rolname, r.rolcanlogin, r.rolinherit, r.rolsuper, r.rolcreatedb, \
       r.rolcreaterole, r.rolreplication, r.rolconnlimit, obj_description(r.oid, 'pg_authid'), \
       (select array_agg(p.rolname order by p.rolname) from pg_auth_members m \
        join pg_roles p on p.oid = m.roleid where m.member = r.oid) \
     from pg_roles r where r.rolname not like 'pg\\_%' and r.rolname <> 'postgres' order by r.rolname",
    &[],
  )? {
    let name: String = row.get(0);
    out.roles.insert(
      name.clone(),
      ir::Role {
        name,
        login: row.get(1),
        inherit: row.get(2),
        superuser: row.get(3),
        createdb: row.get(4),
        createrole: row.get(5),
        replication: row.get(6),
        connection_limit: (row.get::<_, i32>(7) >= 0).then_some(row.get(7)),
        password: None,
        member_of: row.get::<_, Option<Vec<String>>>(9).unwrap_or_default(),
        comment: row.get(8),
      },
    );
  }
  Ok(())
}

fn load_grants(client: &mut Client, schemas: &[String], out: &mut ir::Schema) -> Result<()> {
  let rows = client.query(
    "select table_schema, table_name, grantee, privilege_type \
     from information_schema.role_table_grants \
     where table_schema = any($1) and grantee not in ('PUBLIC', 'postgres') \
     order by table_schema, table_name, grantee, privilege_type",
    &[&schemas],
  )?;
  let mut grouped: BTreeMap<(String, String, String), Vec<String>> = BTreeMap::new();
  for row in rows {
    let key = (row.get(0), row.get(1), row.get(2));
    grouped.entry(key).or_default().push(row.get(3));
  }
  for ((schema, table, grantee), privileges) in grouped {
    out.grants.push(ir::Grant {
      on: format!("table {schema}.{table}"),
      to: vec![grantee],
      privileges,
      columns: Vec::new(),
    });
  }

  let mut schema_grants: BTreeMap<String, Vec<String>> = BTreeMap::new();
  for row in client.query(
    "select n.nspname, r.rolname from pg_namespace n cross join pg_roles r \
     where n.nspname = any($1) and r.rolname not like 'pg\\_%' \
       and r.rolname <> 'postgres' and r.rolname <> current_user \
       and has_schema_privilege(r.oid, n.oid, 'USAGE') \
     order by n.nspname, r.rolname",
    &[&schemas],
  )? {
    schema_grants.entry(row.get(0)).or_default().push(row.get(1));
  }
  for (schema, mut roles) in schema_grants {
    roles.sort();
    out.grants.push(ir::Grant {
      on: format!("schema {schema}"),
      to: roles,
      privileges: vec!["USAGE".to_string()],
      columns: Vec::new(),
    });
  }

  for row in client.query(
    "select n.nspname, d.defaclobjtype, d.defaclacl::text \
     from pg_default_acl d join pg_namespace n on n.oid = d.defaclnamespace \
     where n.nspname = any($1) order by n.nspname, d.defaclobjtype",
    &[&schemas],
  )? {
    let schema: String = row.get(0);
    let object_type: i8 = row.get(1);
    let acl: String = row.get(2);
    for entry in acl.trim_matches(|c| c == '{' || c == '}').split(',') {
      let Some((grantee, rest)) = entry.split_once('=') else {
        continue;
      };
      if grantee.is_empty() || grantee == "postgres" {
        continue;
      }
      let privileges = rest
        .split('/')
        .next()
        .unwrap_or_default()
        .chars()
        .filter_map(default_privilege_name)
        .collect::<Vec<_>>();
      if privileges.is_empty() {
        continue;
      }
      out.default_privileges.push(ir::DefaultPrivilege {
        in_schema: schema.clone(),
        on_type: default_acl_type(object_type).to_string(),
        to: vec![grantee.to_string()],
        privileges,
      });
    }
  }
  Ok(())
}

fn default_acl_type(code: i8) -> &'static str {
  match code {
    x if x == b'S' as i8 => "sequences",
    x if x == b'f' as i8 => "functions",
    x if x == b'T' as i8 => "types",
    x if x == b'n' as i8 => "schemas",
    _ => "tables",
  }
}

fn default_privilege_name(code: char) -> Option<String> {
  Some(
    match code {
      'r' => "SELECT",
      'w' => "UPDATE",
      'a' => "INSERT",
      'd' => "DELETE",
      'D' => "TRUNCATE",
      'x' => "REFERENCES",
      't' => "TRIGGER",
      'U' => "USAGE",
      'X' => "EXECUTE",
      'C' => "CREATE",
      _ => return None,
    }
    .to_string(),
  )
}

fn load_publications(client: &mut Client, out: &mut ir::Schema) -> Result<()> {
  for row in client.query(
    "select pubname, puballtables, pubinsert, pubupdate, pubdelete, pubtruncate, pubviaroot \
     from pg_publication order by pubname",
    &[],
  )? {
    let name: String = row.get(0);
    let publish = [
      (row.get::<_, bool>(2), "insert"),
      (row.get::<_, bool>(3), "update"),
      (row.get::<_, bool>(4), "delete"),
      (row.get::<_, bool>(5), "truncate"),
    ]
    .into_iter()
    .filter_map(|(enabled, operation)| enabled.then_some(operation.to_string()))
    .collect();
    out.publications.insert(
      name.clone(),
      ir::Publication {
        name,
        all_tables: row.get(1),
        tables: Vec::new(),
        publish,
        publish_via_partition_root: row.get(6),
      },
    );
  }
  for row in client.query(
    "select p.pubname, n.nspname, c.relname from pg_publication_rel pr \
     join pg_publication p on p.oid = pr.prpubid \
     join pg_class c on c.oid = pr.prrelid \
     join pg_namespace n on n.oid = c.relnamespace order by p.pubname, n.nspname, c.relname",
    &[],
  )? {
    let name: String = row.get(0);
    if let Some(publication) = out.publications.get_mut(&name) {
      publication
        .tables
        .push(QualifiedName::new(row.get(1), row.get::<_, String>(2)));
    }
  }
  Ok(())
}

fn load_statistics(client: &mut Client, schemas: &[String], out: &mut ir::Schema) -> Result<()> {
  for row in client.query(
    "select n.nspname, s.stxname, tn.nspname, tc.relname, s.stxkind, \
       (select array_agg(a.attname order by array_position(s.stxkeys, a.attnum)) \
        from pg_attribute a where a.attrelid = s.stxrelid and a.attnum = any(s.stxkeys)), \
       obj_description(s.oid, 'pg_statistic_ext') \
     from pg_statistic_ext s join pg_namespace n on n.oid = s.stxnamespace \
     join pg_class tc on tc.oid = s.stxrelid join pg_namespace tn on tn.oid = tc.relnamespace \
     where n.nspname = any($1) order by n.nspname, s.stxname",
    &[&schemas],
  )? {
    let schema: String = row.get(0);
    let name: String = row.get(1);
    let kinds = row
      .get::<_, Vec<i8>>(4)
      .into_iter()
      .map(|kind| {
        match kind {
          x if x == b'd' as i8 => "ndistinct",
          x if x == b'f' as i8 => "dependencies",
          x if x == b'm' as i8 => "mcv",
          _ => "expressions",
        }
        .to_string()
      })
      .collect();
    let qualified = QualifiedName::new(Some(schema), name);
    out.statistics.insert(
      qualified.clone(),
      ir::Statistics {
        name: qualified,
        table: QualifiedName::new(row.get(2), row.get::<_, String>(3)),
        kinds,
        columns: row.get::<_, Option<Vec<String>>>(5).unwrap_or_default(),
        comment: row.get(6),
      },
    );
  }
  Ok(())
}

fn load_unsupported(
  client: &mut Client,
  schemas: &[String],
  include_raw: bool,
  out: &mut ir::Schema,
  warnings: &mut Vec<String>,
) -> Result<()> {
  let event_triggers: i64 = client
    .query_one("select count(*) from pg_event_trigger", &[])?
    .get(0);
  if event_triggers > 0 {
    warnings.push(format!(
      "{event_triggers} event trigger(s) are not represented in the schema DSL"
    ));
  }
  if include_raw {
    for row in client.query(
      "select e.evtname, e.evtevent, n.nspname, p.proname \
       from pg_event_trigger e join pg_proc p on p.oid = e.evtfoid \
       join pg_namespace n on n.oid = p.pronamespace \
       order by e.evtname",
      &[],
    )? {
      let name: String = row.get(0);
      let event: String = row.get(1);
      let function: String = row.get(2);
      let function_name: String = row.get(3);
      out.raw.push(ir::Raw {
        name: name.clone(),
        dialects: vec!["postgres".to_string()],
        transaction: true,
        order: Some(1000),
        up: crate::schema::expr::SqlExpr::statement(format!(
          "create event trigger {name} on {event} execute procedure {function}.{function_name}();"
        )),
        down: Some(crate::schema::expr::SqlExpr::statement(format!(
          "drop event trigger if exists {name};"
        ))),
      });
    }
  }
  let foreign_tables: i64 = client
    .query_one(
      "select count(*) from pg_class c join pg_namespace n on n.oid = c.relnamespace \
       where c.relkind = 'f' and n.nspname = any($1)",
      &[&schemas],
    )?
    .get(0);
  if foreign_tables > 0 {
    warnings.push(format!(
      "{foreign_tables} foreign table(s) are not represented in the schema DSL"
    ));
  }
  Ok(())
}

fn filter_ignored(schema: &mut ir::Schema, patterns: &[String]) {
  if patterns.is_empty() {
    return;
  }
  let matches = |name: &QualifiedName| {
    patterns
      .iter()
      .any(|pattern| glob_match(pattern, &name.display_name()) || glob_match(pattern, &name.name))
  };
  schema.tables.retain(|name, _| !matches(name));
  schema.views.retain(|name, _| !matches(name));
  schema.enums.retain(|name, _| !matches(name));
  schema.domains.retain(|name, _| !matches(name));
  schema.composites.retain(|name, _| !matches(name));
  schema.ranges.retain(|name, _| !matches(name));
  schema.collations.retain(|name, _| !matches(name));
  schema.sequences.retain(|name, _| !matches(name));
  schema.triggers.retain(|name, _| !matches(name));
  schema.policies.retain(|name, _| !matches(name));
  schema.statistics.retain(|name, _| !matches(name));
}

fn glob_match(pattern: &str, value: &str) -> bool {
  let pattern = pattern.as_bytes();
  let value = value.as_bytes();
  let mut previous = vec![false; value.len() + 1];
  previous[0] = true;
  for byte in pattern {
    let mut current = vec![false; value.len() + 1];
    match byte {
      b'*' => {
        current[0] = previous[0];
        for index in 1..=value.len() {
          current[index] = previous[index] || current[index - 1];
        }
      },
      b'?' => {
        current[1..=value.len()].copy_from_slice(&previous[..value.len()]);
      },
      _ => {
        for index in 1..=value.len() {
          current[index] = previous[index - 1] && value[index - 1] == *byte;
        }
      },
    }
    previous = current;
  }
  previous[value.len()]
}

fn collation(name: Option<String>, schema: Option<String>) -> Option<QualifiedName> {
  let name = name?;
  let schema = schema?;
  if name == "default" && schema == "pg_catalog" {
    return None;
  }
  Some(QualifiedName::new(Some(schema), name))
}

fn inherited_tables(client: &mut Client, relid: postgres::types::Oid) -> Result<Vec<QualifiedName>> {
  let mut parents = Vec::new();
  for row in client.query(
    "select n.nspname, c.relname from pg_inherits i join pg_class c on c.oid = i.inhparent \
     join pg_namespace n on n.oid = c.relnamespace where i.inhrelid = $1 order by n.nspname, c.relname",
    &[&relid],
  )? {
    parents.push(QualifiedName::new(row.get(0), row.get::<_, String>(1)));
  }
  Ok(parents)
}

fn partition_by(
  client: &mut Client,
  relid: postgres::types::Oid,
  strategy: Option<i8>,
  attrs: Option<Vec<i16>>,
) -> Result<Option<ir::PartitionBy>> {
  let Some(strategy) = strategy else {
    return Ok(None);
  };
  let attrs = attrs.unwrap_or_default();
  let columns = client
    .query(
      "select a.attname from pg_attribute a where a.attrelid = $1 and a.attnum = any($2) \
       order by array_position($2, a.attnum)",
      &[&relid, &attrs],
    )?
    .into_iter()
    .map(|row| row.get(0))
    .collect();
  Ok(Some(ir::PartitionBy {
    strategy: match strategy {
      x if x == b'l' as i8 => "list",
      x if x == b'h' as i8 => "hash",
      _ => "range",
    }
    .to_string(),
    columns,
  }))
}

fn target_column_names(
  client: &mut Client,
  keys: Vec<i16>,
  table: postgres::types::Oid,
) -> Result<Vec<String>> {
  let mut names = Vec::new();
  for key in keys {
    let row = client.query_one(
      "select attname from pg_attribute where attrelid = $1 and attnum = $2",
      &[&table, &key],
    )?;
    names.push(row.get(0));
  }
  Ok(names)
}

fn parse_options(raw: Option<Vec<String>>) -> BTreeMap<String, ir::Scalar> {
  raw
    .unwrap_or_default()
    .into_iter()
    .filter_map(|option| {
      let (key, value) = option.split_once('=')?;
      let value = if value == "true" {
        ir::Scalar::Bool(true)
      } else if value == "false" {
        ir::Scalar::Bool(false)
      } else if let Ok(value) = value.parse::<i64>() {
        ir::Scalar::Integer(value)
      } else {
        ir::Scalar::String(value.trim_matches('"').to_string())
      };
      Some((key.to_string(), value))
    })
    .collect()
}

fn parse_default(raw: String) -> Option<ir::DefaultValue> {
  let raw = raw.trim().to_string();
  if raw.is_empty() {
    return None;
  }
  if raw == "true" {
    return Some(ir::DefaultValue::Bool(true));
  }
  if raw == "false" {
    return Some(ir::DefaultValue::Bool(false));
  }
  if let Ok(value) = raw.parse::<i64>() {
    return Some(ir::DefaultValue::Integer(value));
  }
  if let Ok(value) = raw.parse::<f64>() {
    return Some(ir::DefaultValue::Float(value));
  }
  if raw.starts_with('\'') && raw.ends_with('\'') && raw.len() >= 2 {
    return Some(ir::DefaultValue::String(raw[1..raw.len() - 1].replace("''", "'")));
  }
  Some(ir::DefaultValue::Expr(crate::schema::expr::SqlExpr::statement(
    raw,
  )))
}

fn strip_check(definition: &str) -> String {
  let definition = definition.trim();
  if let Some(rest) = definition.strip_prefix("CHECK ") {
    return rest
      .trim()
      .trim_start_matches('(')
      .trim_end_matches(')')
      .to_string();
  }
  definition.to_string()
}

fn fk_action(code: i8) -> Option<String> {
  match code {
    x if x == b'c' as i8 => Some("cascade".to_string()),
    x if x == b'n' as i8 => Some("set null".to_string()),
    x if x == b'd' as i8 => Some("set default".to_string()),
    x if x == b'r' as i8 => Some("restrict".to_string()),
    _ => None,
  }
}

fn fk_match(code: i8) -> Option<String> {
  match code {
    x if x == b'f' as i8 => Some("full".to_string()),
    x if x == b'p' as i8 => Some("partial".to_string()),
    _ => None,
  }
}

fn replica_identity(code: i8) -> String {
  match code {
    x if x == b'n' as i8 => "nothing",
    x if x == b'f' as i8 => "full",
    x if x == b'i' as i8 => "index",
    _ => "default",
  }
  .to_string()
}

fn policy_command(code: i8) -> String {
  match code {
    x if x == b'r' as i8 => "select",
    x if x == b'a' as i8 => "insert",
    x if x == b'w' as i8 => "update",
    x if x == b'd' as i8 => "delete",
    _ => "all",
  }
  .to_string()
}

fn provider(code: i8) -> String {
  match code {
    x if x == b'i' as i8 => "icu",
    x if x == b'd' as i8 => "default",
    _ => "libc",
  }
  .to_string()
}

fn compression(code: i8) -> Option<String> {
  match code {
    x if x == b'p' as i8 => Some("pglz".to_string()),
    x if x == b'l' as i8 => Some("lz4".to_string()),
    _ => None,
  }
}

fn storage(code: i8) -> Option<String> {
  match code {
    x if x == b'p' as i8 => Some("plain".to_string()),
    x if x == b'e' as i8 => Some("external".to_string()),
    x if x == b'x' as i8 => Some("extended".to_string()),
    x if x == b'm' as i8 => Some("main".to_string()),
    _ => None,
  }
}

fn exclusion_method(definition: &str) -> String {
  definition
    .split_whitespace()
    .find(|token| matches!(*token, "gist" | "spgist" | "btree" | "hash"))
    .unwrap_or("gist")
    .to_string()
}

fn split_expressions(raw: &str) -> Vec<String> {
  let mut expressions = Vec::new();
  let mut depth = 0;
  let mut current = String::new();
  for character in raw.chars() {
    match character {
      '(' => {
        depth += 1;
        current.push(character);
      },
      ')' => {
        depth -= 1;
        current.push(character);
      },
      ',' if depth == 0 => {
        expressions.push(current.trim().to_string());
        current.clear();
      },
      _ => current.push(character),
    }
  }
  if !current.trim().is_empty() {
    expressions.push(current.trim().to_string());
  }
  expressions
}

fn parse_partition_bound(raw: &str) -> ir::PartitionBound {
  let mut bound = ir::PartitionBound {
    from: None,
    to: None,
    min: false,
    max: false,
    default: raw.contains("DEFAULT"),
    values: Vec::new(),
    modulus: None,
    remainder: None,
  };
  if raw.contains("FOR VALUES FROM") {
    let parts = raw.split("TO").collect::<Vec<_>>();
    if let Some(from) = parts.first() {
      bound.from = extract_bound(from);
    }
    if let Some(to) = parts.get(1) {
      bound.to = extract_bound(to);
    }
  } else if raw.contains("FOR VALUES IN") {
    if let Some(values) = raw.split('(').nth(1) {
      bound.values = values
        .trim_end_matches(')')
        .split(',')
        .map(|value| ir::Scalar::String(value.trim().trim_matches('\'').to_string()))
        .collect();
    }
  } else if raw.contains("MODULUS") {
    let numbers = raw
      .split(|character: char| !character.is_ascii_digit())
      .filter(|value| !value.is_empty())
      .filter_map(|value| value.parse::<i64>().ok())
      .collect::<Vec<_>>();
    bound.modulus = numbers.first().copied();
    bound.remainder = numbers.get(1).copied();
  }
  bound
}

fn extract_bound(raw: &str) -> Option<ir::Scalar> {
  let raw = raw.trim();
  if raw.contains("MINVALUE") {
    return Some(ir::Scalar::String("minvalue".to_string()));
  }
  if raw.contains("MAXVALUE") {
    return Some(ir::Scalar::String("maxvalue".to_string()));
  }
  let start = raw.find('\'')?;
  let end = raw[start + 1..].find('\'')? + start + 1;
  Some(ir::Scalar::String(raw[start + 1..end].to_string()))
}

#[allow(dead_code)]
fn _set(values: &[String]) -> BTreeSet<String> {
  values.iter().cloned().collect()
}

#[cfg(test)]
pub(crate) fn glob_match_for_tests(pattern: &str, value: &str) -> bool {
  glob_match(pattern, value)
}
