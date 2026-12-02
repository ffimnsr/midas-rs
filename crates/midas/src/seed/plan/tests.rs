//! Planner tests.

use indexmap::IndexMap;

use super::*;
use crate::seed::config::SeedFile;
use crate::seed::schema::{
  SeedColumn,
  SeedForeignKey,
  SeedTable,
  SeedTableName,
  SeedType,
  SeedUnique,
};

fn settings() -> SeedSettings {
  SeedSettings::default()
}

fn file(raw: &str) -> SeedFile {
  SeedFile::parse_str(raw, std::path::Path::new("seed.toml"), &settings()).expect("seed file")
}

fn table(name: &str) -> SeedTable {
  SeedTable::new(SeedTableName::new(Some("public".to_string()), name))
}

fn int_column(name: &str) -> SeedColumn {
  SeedColumn::required(name, SeedType::Int)
}

fn text_column(name: &str) -> SeedColumn {
  SeedColumn::required(name, SeedType::Text { max_len: None })
}

fn orgs_users_schema() -> SeedSchema {
  let mut schema = SeedSchema::default();

  let mut orgs = table("orgs");
  orgs.columns.insert(
    "id".to_string(),
    SeedColumn {
      identity: true,
      ..int_column("id")
    },
  );
  orgs.columns.insert("name".to_string(), text_column("name"));
  orgs.primary_key.push("id".to_string());

  let mut users = table("users");
  users.columns.insert("id".to_string(), int_column("id"));
  users.columns.insert("org_id".to_string(), int_column("org_id"));
  users.columns.insert("email".to_string(), text_column("email"));
  users.primary_key.push("id".to_string());
  users.foreign_keys.push(SeedForeignKey {
    name: "users_org_id_fkey".to_string(),
    columns: vec!["org_id".to_string()],
    target: orgs.name.clone(),
    target_columns: vec!["id".to_string()],
    on_delete: None,
  });

  schema.insert(orgs);
  schema.insert(users);
  schema
}

fn plan_for(schema: &SeedSchema, seed: &SeedFile, settings: &SeedSettings, reset: bool) -> SeedPlan {
  let managed = vec!["public".to_string()];
  let input = PlanInput {
    schema,
    file: seed,
    settings,
    managed_schemas: &managed,
    default_schema: Some("public"),
    table_filters: &[],
    rows_override: None,
    reset,
    skip_existing: false,
  };
  let selected = select(&input).expect("selected");
  let existing = Existing::default();
  build(&input, &selected, &existing).expect("plan")
}

fn plan_error(schema: &SeedSchema, seed: &SeedFile, settings: &SeedSettings) -> String {
  let managed = vec!["public".to_string()];
  let input = PlanInput {
    schema,
    file: seed,
    settings,
    managed_schemas: &managed,
    default_schema: Some("public"),
    table_filters: &[],
    rows_override: None,
    reset: false,
    skip_existing: false,
  };
  let selected = select(&input).expect("selected");
  let existing = Existing::default();
  match build(&input, &selected, &existing) {
    Ok(_) => panic!("expected planning failure"),
    Err(error) => error.to_string(),
  }
}

#[test]
fn parents_are_planned_before_children_and_keys_materialize() {
  let schema = orgs_users_schema();
  let seed = file(
    r#"
version = 1
[[seed]]
table = "public.orgs"
count = 2
[[seed]]
table = "public.users"
count = 3
"#,
  );
  let plan = plan_for(&schema, &seed, &settings(), false);
  let names: Vec<String> = plan.tables.iter().map(|table| table.name.qualified()).collect();
  assert_eq!(names, vec!["public.orgs", "public.users"]);

  let orgs = &plan.tables[0];
  assert_eq!(orgs.rows.len(), 2);
  assert_eq!(orgs.identity_columns, vec!["id".to_string()]);
  let org_ids: Vec<&SeedValue> = orgs
    .rows
    .iter()
    .map(|row| row.values.get("id").expect("id"))
    .collect();
  assert_eq!(org_ids, vec![&SeedValue::Int(1), &SeedValue::Int(2)]);

  let users = &plan.tables[1];
  assert_eq!(users.rows.len(), 3);
  for row in &users.rows {
    let SeedValue::Int(org_id) = row.values.get("org_id").expect("org_id") else {
      panic!("expected int");
    };
    assert!((1..=2).contains(org_id));
    assert!(row.values.contains_key("email"));
  }
  assert_eq!(plan.total_rows, 5);
}

#[test]
fn deterministic_inputs_produce_identical_plans() {
  let schema = orgs_users_schema();
  let seed = file(
    r#"
version = 1
[[seed]]
table = "public.orgs"
count = 4
[[seed]]
table = "public.users"
count = 10
"#,
  );
  let first = plan_for(&schema, &seed, &settings(), false);
  let second = plan_for(&schema, &seed, &settings(), false);
  assert_eq!(first, second);
}

#[test]
fn non_null_cycles_fail_with_guidance() {
  let mut schema = SeedSchema::default();
  let mut a = table("a");
  a.columns.insert("id".to_string(), int_column("id"));
  a.columns.insert("b_id".to_string(), int_column("b_id"));
  a.primary_key.push("id".to_string());
  let mut b = table("b");
  b.columns.insert("id".to_string(), int_column("id"));
  b.columns.insert("a_id".to_string(), int_column("a_id"));
  b.primary_key.push("id".to_string());
  a.foreign_keys.push(SeedForeignKey {
    name: "a_b_fkey".to_string(),
    columns: vec!["b_id".to_string()],
    target: b.name.clone(),
    target_columns: vec!["id".to_string()],
    on_delete: None,
  });
  b.foreign_keys.push(SeedForeignKey {
    name: "b_a_fkey".to_string(),
    columns: vec!["a_id".to_string()],
    target: a.name.clone(),
    target_columns: vec!["id".to_string()],
    on_delete: None,
  });
  schema.insert(a);
  schema.insert(b);

  let seed = file(
    r#"
version = 1
[[seed]]
table = "public.a"
count = 2
[[seed]]
table = "public.b"
count = 2
"#,
  );
  let message = plan_error(&schema, &seed, &settings());
  assert!(message.contains("foreign-key cycle"), "{message}");
  assert!(message.contains("nullable"), "{message}");
}

#[test]
fn nullable_cycles_are_broken_with_null() {
  let mut schema = SeedSchema::default();
  let mut a = table("a");
  a.columns.insert("id".to_string(), int_column("id"));
  a.columns.insert(
    "b_id".to_string(),
    SeedColumn {
      nullable: true,
      ..int_column("b_id")
    },
  );
  a.primary_key.push("id".to_string());
  let mut b = table("b");
  b.columns.insert("id".to_string(), int_column("id"));
  b.columns.insert("a_id".to_string(), int_column("a_id"));
  b.primary_key.push("id".to_string());
  a.foreign_keys.push(SeedForeignKey {
    name: "a_b_fkey".to_string(),
    columns: vec!["b_id".to_string()],
    target: b.name.clone(),
    target_columns: vec!["id".to_string()],
    on_delete: None,
  });
  b.foreign_keys.push(SeedForeignKey {
    name: "b_a_fkey".to_string(),
    columns: vec!["a_id".to_string()],
    target: a.name.clone(),
    target_columns: vec!["id".to_string()],
    on_delete: None,
  });
  schema.insert(a);
  schema.insert(b);

  let seed = file(
    r#"
version = 1
[[seed]]
table = "public.a"
count = 2
[[seed]]
table = "public.b"
count = 2
"#,
  );
  let settings = SeedSettings {
    null_probability_bp: 0,
    ..SeedSettings::default()
  };
  let plan = plan_for(&schema, &seed, &settings, false);
  let a = plan
    .tables
    .iter()
    .find(|table| table.name.name == "a")
    .expect("a");
  assert!(a
    .rows
    .iter()
    .all(|row| row.values.get("b_id") == Some(&SeedValue::Null)));
}

#[test]
fn explicit_rows_require_required_columns() {
  let schema = orgs_users_schema();
  let seed = file(
    r#"
version = 1
[[seed]]
table = "public.users"
rows = [{ id = 1, email = "a@example.com" }]
"#,
  );
  let message = plan_error(&schema, &seed, &settings());
  assert!(message.contains("omits required column `org_id`"), "{message}");
}

#[test]
fn explicit_rows_reject_duplicate_keys_and_unknown_columns() {
  let schema = orgs_users_schema();
  let seed = file(
    r#"
version = 1
[[seed]]
table = "public.orgs"
rows = [
  { id = 1, name = "Acme" },
  { id = 1, name = "Other" },
]
"#,
  );
  let message = plan_error(&schema, &seed, &settings());
  assert!(message.contains("violates uniqueness"), "{message}");

  let seed = file(
    r#"
version = 1
[[seed]]
table = "public.orgs"
rows = [{ id = 1, name = "Acme", extra = true }]
"#,
  );
  let plan = plan_for(&schema, &seed, &settings(), false);
  assert_eq!(plan.tables[0].mode, RowMode::Rows);
  assert_eq!(plan.tables[0].rows.len(), 1);
  assert!(!plan.tables[0].rows[0].values.contains_key("extra"));
}

#[test]
fn row_limits_are_enforced() {
  let schema = orgs_users_schema();
  let seed = file(
    r#"
version = 1
[[seed]]
table = "public.orgs"
count = 5
"#,
  );
  let settings = SeedSettings {
    max_rows_per_table: 2,
    ..SeedSettings::default()
  };
  let message = plan_error(&schema, &seed, &settings);
  assert!(message.contains("above the 2 row limit"), "{message}");
}

#[test]
fn filters_must_match_entries() {
  let schema = orgs_users_schema();
  let seed = file(
    r#"
version = 1
[[seed]]
table = "public.orgs"
count = 1
[[seed]]
table = "public.users"
count = 1
"#,
  );
  let managed = vec!["public".to_string()];
  let filters = vec!["missing".to_string()];
  let settings = settings();
  let input = PlanInput {
    schema: &schema,
    file: &seed,
    settings: &settings,
    managed_schemas: &managed,
    default_schema: Some("public"),
    table_filters: &filters,
    rows_override: None,
    reset: false,
    skip_existing: false,
  };
  let error = match select(&input) {
    Ok(_) => panic!("expected failure"),
    Err(error) => error.to_string(),
  };
  assert!(error.contains("unknown table"), "{error}");
}

#[test]
fn nullable_self_references_use_earlier_rows() {
  let mut schema = SeedSchema::default();
  let mut nodes = table("nodes");
  nodes.columns.insert(
    "id".to_string(),
    SeedColumn {
      identity: true,
      ..int_column("id")
    },
  );
  nodes.columns.insert(
    "parent_id".to_string(),
    SeedColumn {
      nullable: true,
      ..int_column("parent_id")
    },
  );
  nodes.primary_key.push("id".to_string());
  nodes.foreign_keys.push(SeedForeignKey {
    name: "nodes_parent_id_fkey".to_string(),
    columns: vec!["parent_id".to_string()],
    target: nodes.name.clone(),
    target_columns: vec!["id".to_string()],
    on_delete: None,
  });
  schema.insert(nodes);

  let seed = file(
    r#"
version = 1
[[seed]]
table = "public.nodes"
count = 2
"#,
  );
  let settings = SeedSettings {
    null_probability_bp: 0,
    ..SeedSettings::default()
  };
  let plan = plan_for(&schema, &seed, &settings, false);
  let nodes = &plan.tables[0];
  assert_eq!(nodes.rows[0].values.get("parent_id"), Some(&SeedValue::Null));
  assert_eq!(
    nodes.rows[1].values.get("parent_id"),
    Some(&SeedValue::Int(1)),
    "later rows must reference earlier generated rows"
  );
}

#[test]
fn composite_foreign_keys_pick_parent_tuples() {
  let mut schema = SeedSchema::default();
  let mut parents = table("parents");
  parents.columns.insert("a".to_string(), int_column("a"));
  parents.columns.insert("b".to_string(), int_column("b"));
  parents.primary_key.extend(["a".to_string(), "b".to_string()]);

  let mut children = table("children");
  children.columns.insert("id".to_string(), int_column("id"));
  children.columns.insert("pa".to_string(), int_column("pa"));
  children.columns.insert("pb".to_string(), int_column("pb"));
  children.primary_key.push("id".to_string());
  children.foreign_keys.push(SeedForeignKey {
    name: "children_parent_fkey".to_string(),
    columns: vec!["pa".to_string(), "pb".to_string()],
    target: parents.name.clone(),
    target_columns: vec!["a".to_string(), "b".to_string()],
    on_delete: None,
  });
  schema.insert(parents);
  schema.insert(children);

  let seed = file(
    r#"
version = 1
[[seed]]
table = "public.parents"
count = 2
[[seed]]
table = "public.children"
count = 3
"#,
  );
  let plan = plan_for(&schema, &seed, &settings(), false);
  let parents = plan
    .tables
    .iter()
    .find(|table| table.name.name == "parents")
    .expect("parents");
  let tuples: Vec<(SeedValue, SeedValue)> = parents
    .rows
    .iter()
    .map(|row| {
      (
        row.values.get("a").expect("a").clone(),
        row.values.get("b").expect("b").clone(),
      )
    })
    .collect();
  let children = plan
    .tables
    .iter()
    .find(|table| table.name.name == "children")
    .expect("children");
  for row in &children.rows {
    let tuple = (
      row.values.get("pa").expect("pa").clone(),
      row.values.get("pb").expect("pb").clone(),
    );
    assert!(tuples.contains(&tuple), "child tuple {tuple:?} must exist");
  }
}

#[test]
fn reset_order_is_reverse_and_blocked_by_unselected_children() {
  let schema = orgs_users_schema();
  let seed = file(
    r#"
version = 1
[[seed]]
table = "public.orgs"
count = 1
[[seed]]
table = "public.users"
count = 1
"#,
  );
  let plan = plan_for(&schema, &seed, &settings(), true);
  let reset: Vec<String> = plan.reset.iter().map(SeedTableName::qualified).collect();
  assert_eq!(reset, vec!["public.users", "public.orgs"]);

  let mut schema = schema;
  let mut audit = table("audit");
  audit.columns.insert("id".to_string(), int_column("id"));
  audit.columns.insert("user_id".to_string(), int_column("user_id"));
  audit.foreign_keys.push(SeedForeignKey {
    name: "audit_user_id_fkey".to_string(),
    columns: vec!["user_id".to_string()],
    target: SeedTableName::new(Some("public".to_string()), "users"),
    target_columns: vec!["id".to_string()],
    on_delete: None,
  });
  schema.insert(audit);

  let seed = file(
    r#"
version = 1
[[seed]]
table = "public.users"
count = 1
"#,
  );
  let message = plan_error_reset(&schema, &seed, &settings());
  assert!(message.contains("unselected table `public.audit`"), "{message}");
}

fn plan_error_reset(schema: &SeedSchema, seed: &SeedFile, settings: &SeedSettings) -> String {
  let managed = vec!["public".to_string()];
  let input = PlanInput {
    schema,
    file: seed,
    settings,
    managed_schemas: &managed,
    default_schema: Some("public"),
    table_filters: &[],
    rows_override: None,
    reset: true,
    skip_existing: false,
  };
  let selected = select(&input).expect("selected");
  let existing = Existing::default();
  match build(&input, &selected, &existing) {
    Ok(_) => panic!("expected planning failure"),
    Err(error) => error.to_string(),
  }
}

#[test]
fn unsupported_required_columns_fail_with_context() {
  let mut schema = SeedSchema::default();
  let mut events = table("events");
  events.columns.insert(
    "id".to_string(),
    SeedColumn::required(
      "id",
      SeedType::Unsupported {
        name: "tsvector".to_string(),
      },
    ),
  );
  schema.insert(events);

  let seed = file(
    r#"
version = 1
[[seed]]
table = "public.events"
count = 1
"#,
  );
  let message = plan_error(&schema, &seed, &settings());
  assert!(message.contains("public.events"), "{message}");
  assert!(message.contains("tsvector"), "{message}");
}

#[test]
fn unique_text_columns_are_repaired_on_collision() {
  let mut schema = SeedSchema::default();
  let mut orgs = table("orgs");
  orgs.columns.insert("id".to_string(), int_column("id"));
  orgs.columns.insert(
    "code".to_string(),
    SeedColumn::required("code", SeedType::Text { max_len: Some(8) }),
  );
  orgs.primary_key.push("id".to_string());
  orgs.uniques.push(SeedUnique {
    name: "orgs_code_key".to_string(),
    columns: vec!["code".to_string()],
    nulls_not_distinct: false,
  });
  schema.insert(orgs);

  // A constant generator forces collisions; the planner must repair them.
  let seed = file(
    r#"
version = 1
[[seed]]
table = "public.orgs"
count = 4
faker = { code = { constant = "same" } }
"#,
  );
  let plan = plan_for(&schema, &seed, &settings(), false);
  let codes: Vec<String> = plan.tables[0]
    .rows
    .iter()
    .filter_map(|row| row.values.get("code"))
    .filter_map(|value| value.as_str().map(ToString::to_string))
    .collect();
  let unique: std::collections::BTreeSet<_> = codes.iter().collect();
  assert_eq!(codes.len(), 4);
  assert_eq!(unique.len(), 4);
  assert!(codes.iter().all(|code| code.len() <= 8));
}

#[test]
fn missing_parent_rows_fail_before_execution() {
  let schema = orgs_users_schema();
  let seed = file(
    r#"
version = 1
[[seed]]
table = "public.users"
count = 2
"#,
  );
  let message = plan_error(&schema, &seed, &settings());
  assert!(message.contains("needs rows in `public.orgs`"), "{message}");
  assert!(message.contains("seed the parent table first"), "{message}");
}

#[test]
fn skip_existing_yields_a_skipped_plan() {
  let schema = orgs_users_schema();
  let seed = file(
    r#"
version = 1
[[seed]]
table = "public.orgs"
count = 2
"#,
  );
  let managed = vec!["public".to_string()];
  let settings = settings();
  let mut existing = Existing::default();
  existing.counts.insert("public.orgs".to_string(), 3);
  let input = PlanInput {
    schema: &schema,
    file: &seed,
    settings: &settings,
    managed_schemas: &managed,
    default_schema: Some("public"),
    table_filters: &[],
    rows_override: None,
    reset: false,
    skip_existing: true,
  };
  let selected = select(&input).expect("selected");
  let plan = build(&input, &selected, &existing).expect("plan");
  assert!(plan.tables.is_empty());
  assert_eq!(
    plan
      .skipped
      .iter()
      .map(SeedTableName::qualified)
      .collect::<Vec<_>>(),
    vec!["public.orgs"]
  );
}

#[test]
fn empty_managed_schemas_are_rejected() {
  let schema = orgs_users_schema();
  let seed = file(
    r#"
version = 1
[[seed]]
table = "public.orgs"
count = 1
"#,
  );
  let managed: Vec<String> = Vec::new();
  let settings = settings();
  let input = PlanInput {
    schema: &schema,
    file: &seed,
    settings: &settings,
    managed_schemas: &managed,
    default_schema: Some("public"),
    table_filters: &[],
    rows_override: None,
    reset: false,
    skip_existing: false,
  };
  let error = match select(&input) {
    Ok(_) => panic!("expected failure"),
    Err(error) => error.to_string(),
  };
  assert!(error.contains("no managed schemas configured"), "{error}");
}

#[allow(dead_code)]
fn empty_row() -> IndexMap<String, toml::Value> {
  IndexMap::new()
}
