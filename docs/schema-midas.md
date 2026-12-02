# Midas `schema.midas` — Reference

`schema.midas` is an optional, Prisma-like front-end for the Midas schema DSL. It parses
into the same `ast::File` and resolved IR as TOML. TOML remains the canonical format;
any file can be converted between the two formats without an IR-level diff.

- Status: implemented for DSL version 1.
- Scope: Postgres schema definitions. SQLite schema emission is not supported by the
  DSL in either format.
- One authoring source per project: use either `schema.toml` or `schema.midas`, never
  both implicitly.
- Directory mode is TOML-only. `schema.midas` is a single file.

## 1. File shape

```text
version 1

project {
  dialect = "postgres"
  default_schema = "public"
}

schema app
extension pgcrypto

enum JobStatus {
  draft
  published
}

model User {
  id BigInt @id @identity
  email String @unique
}
```

Rules:

- `version 1` is required and must be the first non-comment content.
- Missing `version` and any other version are hard errors (`Error::Unsupported`).
- Unknown top-level blocks, fields, and attributes are errors with file, line, column,
  and the offending token.
- Top-level order is canonical when formatted: `project`, then `schema`, `extension`,
  `enum`, `model`, `domain`, `composite`, `range`, `collation`, `sequence`, `view`,
  `function`, `procedure`, `trigger`, `policy`, `role`, `grant`,
  `default_privilege`, `publication`, `subscription`, `statistics`, `raw`, `ignore`.

## 2. Source selection

Commands resolve the schema source with this precedence:

1. explicit `--schema <path>` (or the positional path argument),
2. `[project].schema` in `midas.toml`,
3. `[project].schema_dir` in `midas.toml`,
4. `schema.toml`, or `schema.midas` when it is the only default file present.

When both `schema.toml` and `schema.midas` exist and no source is selected, the command
fails with an actionable error instead of guessing. File extension selects the parser:
`.midas` uses this front-end; everything else is TOML. The `project` block inside
`schema.midas` mirrors the TOML AST for parity but never selects the source; selection
belongs to `midas.toml` or the command line.

`db pull` still writes TOML only. `schema json-schema` describes the TOML AST only.

## 3. Values

Generic blocks use `key = value` fields.

| Value | Examples |
| --- | --- |
| String | `"text"`, `"it's"`, `"line\nbreak"` |
| Multi-line string | `"""select 1;\nselect 2;"""` (raw, no escapes) |
| Integer | `1`, `-5` |
| Float | `1.5`, `2e9` |
| Boolean | `true`, `false` |
| Bare identifier | `draft` (same as `"draft"`) |
| Array | `["a", "b"]`, `[{ name = "x" }]` |
| Object | `{ table = "users", columns = ["id"] }` |
| Expression | `now()`, `expr("now()")`, or `{ expr = "now()" }` |

Trailing commas are allowed in arrays and objects.

`expr("...")` marks an explicit SQL expression. Strings stay literal values, matching
the TOML `default = "x"` versus `default = { expr = "now()" }` distinction.

A bare zero-argument call such as `now()` is sugar for `expr("now()")`. The callee
must be an unqualified identifier and the argument list must be empty. Calls with
arguments (even `now(1)`), qualified names, and composite expressions must use
`expr("...")`. The canonical formatter prints a zero-argument expression back as
sugar, so both layers of the value grammar agree. Input using `expr("now()")` is
valid but `schema format --check` reports it as non-canonical until it is normalized
to `now()`.

SQL expressions follow the TOML rules: no semicolons in `default`, `check`, `using`,
`when`, `with_check`, `where`, or `generated`. Function bodies and `[[raw]]` blocks may
contain semicolons.

### 3.1 SQL heredocs

Inline SQL can use a fenced heredoc anywhere a string value is accepted:

```text
view recent_events {
  definition = sql`
    select id, created_at
    from app.events
    where created_at > now() - interval '7 days'
    `
}
```

Rules:

- `sql` must be immediately followed by a backtick.
- The fence ends at the first line whose first non-whitespace character is a
  backtick. Trailing punctuation after that backtick is tokenized normally, so
  a closing fence followed by a comma inside an object works.
- Content is normalized deterministically: CRLF folds to LF, leading and
  trailing blank lines are dropped, interior blank lines are kept, the closing
  fence column (bounded by the minimum content indentation) is stripped,
  per-line trailing whitespace is trimmed, and the value has no trailing
  newline.
- The canonical formatter emits a heredoc for multi-line values that can
  round-trip (no trailing whitespace on any line, no leading/trailing blank
  line) and keeps `"""..."""` for the rest.
- Semicolon rules are unchanged and positional: scalar slots (`definition`,
  CTE bodies, checks, defaults) reject `;`; `body`, procedures, and `[[raw]]`
  allow it.

TOML has no fence spelling; it uses `"""..."""` verbatim and is never
re-normalized. Both spellings lower to the same string value and IR.

## 4. Comments

Line comments start with `//`; block comments use `/* ... */`. Comments are preserved by
`schema format`, including comments before top-level blocks, block fields, model fields,
model attributes, enum values, and trailing comments on the same line.

Comments inside inline values (arrays, objects, attribute arguments) are rejected with a
diagnostic rather than silently moved. Comments cannot be represented in TOML; converting
to TOML drops them and is documented as lossless at the IR level only.

## 5. Primitives and types

Model fields use a Prisma-like type name plus suffixes:

```text
Type[]?     array of Type, nullable
String?     nullable text
BigInt      non-null bigint
```

Known primitive names (case-insensitive):

| Midas | SQL |
| --- | --- |
| `String`, `Text` | `text` |
| `Int`, `Integer` | `integer` |
| `BigInt` | `bigint` |
| `SmallInt` | `smallint` |
| `Boolean`, `Bool` | `boolean` |
| `DateTime`, `Timestamp` | `timestamptz` |
| `Date` | `date` |
| `Time` | `time` |
| `Float`, `Double` | `double precision` |
| `Decimal`, `Numeric` | `numeric` |
| `Json` | `jsonb` |
| `Uuid` | `uuid` |
| `Bytes`, `Bytea` | `bytea` |
| `Inet`, `Cidr`, `MacAddr`, `Xml`, `Money`, `Interval` | same-named type |

Unknown identifiers are treated as custom type names verbatim, including
schema-qualified names (`app.job_status`). Use `@type("numeric(10,2)")` for SQL type
spellings that do not fit the identifier grammar.

Fields are non-null unless suffixed with `?`.

## 6. Model fields and attributes

```text
model User {
  id        BigInt   @id @identity
  publicId  String   @unique @type("varchar(90)") @map("public_id")
  orgId     BigInt   @references(Org.id, onDelete: cascade)

  @@schema("app")
  @@index([email], name: "users_email_idx")
  @@check("char_length(public_id) >= 3", name: "users_public_id_length")
}
```

Field attributes:

| Attribute | Arguments | Meaning |
| --- | --- | --- |
| `@id` | optional bool | Primary-key shorthand |
| `@identity` | optional bool or `always`, `start`, `increment`, `min`, `max`, `cache`, `cycle` | Identity column |
| `@unique` | optional bool or `name`, `nullsNotDistinct` | Unique constraint shorthand |
| `@index` | optional bool or `name`, `unique`, `method`, `include`, `where` | Index shorthand |
| `@references` | string shorthand `"table(column)"` or `schema`, `table`, `columns`, `column`, `onDelete`, `onUpdate`, `match` | Foreign key |
| `@check` | string, array of strings, or `name`, `expr`, `noInherit`, `notValid` | Check constraint |
| `@default` | value, array, zero-argument call, or `expr("...")` | Column default |
| `@map` | string | Physical column name |
| `@type` | string | Exact SQL type, overrides the primitive mapping |
| `@generated` | string or `expr`, `stored` | Generated column |
| `@using` | string | SQL expression for a type change |
| `@collation` | string | Column collation |
| `@compression` | string | `pglz`, `lz4` |
| `@storage` | string | `plain`, `external`, `extended`, `main` |
| `@comment` | string | Column comment |
| `@was` | string | Previous column name for rename detection |

Model attributes:

| Attribute | Arguments | Meaning |
| --- | --- | --- |
| `@@schema` | string | Schema |
| `@@map` | string | Physical table name |
| `@@primaryKey` | column array; optional `name` | Primary key; `name` emits a named constraint |
| `@@index` | element array; `name`, `method`, `unique`, `include`, `where`, `with`, `tablespace`, `concurrent`, `nullsNotDistinct` | Index |
| `@@unique` | column array; `name`, `nullsNotDistinct`, `notValid`, `noInherit` | Unique constraint |
| `@@check` | expression; `name`, `notValid`, `noInherit` | Check constraint |
| `@@foreignKey` | column array; `table`, `targetColumns`, `schema`, `name`, `onDelete`, `onUpdate`, `match`, `deferrable`, `initiallyDeferred`, `notValid` | Foreign key |
| `@@exclude` | element array of `{ column, expr, operator, opclass }`; `method`, `where`, `name`, `deferrable`, `initiallyDeferred`, `notValid` | Exclusion constraint |
| `@@partitionBy` | strategy, column array | `range`, `list`, or `hash` partitioning |
| `@@partition` | name; `from`, `to`, `min`, `max`, `default`, `values`, `modulus`, `remainder` | One partition bound |
| `@@inherits` | parent array | Table inheritance |
| `@@rowLevelSecurity` | optional bool | Enable RLS |
| `@@forceRowLevelSecurity` | optional bool | Force RLS |
| `@@unlogged` | optional bool | Unlogged table |
| `@@replicaIdentity` | string | `default`, `nothing`, `full`, `index` |
| `@@tablespace` | string | Tablespace |
| `@@accessMethod` | string | Table access method |
| `@@options` | object or named scalars | Storage options |
| `@@comment` | string | Table comment |
| `@@was` | string | Previous table name |

Index elements are either column names or objects:

```text
@@index([
  "tenant_id",
  { column = "created_at", order = "desc", nulls = "first" },
  { expr = "lower(email)", opclass = "text_ops" },
], name: "users_tenant_created_idx", method: "btree")
```

## 7. Enums

```text
enum JobStatus {
  @@schema("app")
  @@onRemoveValue("recreate")
  @@comment("Job lifecycle")

  draft
  published
  closed
}
```

Values are bare identifiers or quoted strings. Duplicate values are rejected. Enum
attributes support `@@schema`, `@@onRemoveValue`, and `@@comment` only.

## 8. Generic blocks

Every other top-level object uses a block whose fields match the TOML AST field names.
A block may carry a name after the keyword (`domain Email { ... }`) or provide `name`
inside the body. Fields use the value grammar from section 3.

### schema / extension

```text
schema app

extension pgcrypto {
  schema = "app"
  version = "1.3"
  comment = "Crypto helpers"
}
```

Fields: schema — `authorization`, `comment`; extension — `schema`, `version`,
`comment`.

### domain

```text
domain email {
  schema = "app"
  type = "text"
  not_null = true
  default = expr("'unset'")
  collation = "app.case_insensitive"

  constraint = [
    { name = "app_email_format", expr = "value ~ '^[^@[:space:]]+@[^@[:space:]]+$'" },
  ]
}
```

Fields: `schema`, `type`, `not_null`, `default`, `collation`, `constraint`
(`name`, `expr`), `comment`.

### composite

```text
composite salary_detail {
  schema = "app"
  field = [
    { name = "currency", type = "varchar(10)" },
    { name = "timeframe", type = "app.salary_timeframe", collation = "app.natural" },
  ]
}
```

Fields: `schema`, `field` (`name`, `type`, `collation`, `comment`), `comment`.

### range

```text
range price_range {
  schema = "app"
  subtype = "numeric"
  subtype_opclass = "numeric_ops"
  collation = "app.natural"
  canonical = "app.price_range_canonical"
  subtype_diff = "app.numeric_diff"
  multirange_type_name = "app.price_multirange"
}
```

Fields: `schema`, `subtype`, `subtype_opclass`, `collation`, `canonical`,
`subtype_diff`, `multirange_type_name`, `comment`.

### collation

```text
collation natural {
  schema = "app"
  locale = "en-US-x-icu"
  provider = "icu"
  deterministic = false
}
```

Fields: `schema`, `locale`, `provider`, `deterministic`, `comment`.

### sequence

```text
sequence invoice_seq {
  schema = "app"
  start = 1000
  increment = 1
  min = 1
  max = 9223372036854775807
  cache = 1
  cycle = false
  owned_by = { schema = "app", table = "invoices", column = "id" }
}
```

Fields: `schema`, `start`, `increment`, `min`, `max`, `cache`, `cycle`,
`owned_by` (`schema`, `table`, `column`), `comment`.

### view

```text
view user_stats {
  schema = "app"
  materialized = true
  with = {
    active_orgs = sql`
      select id from app.organizations where archived_at is null
      `
  }
  recursive = false
  definition = "select id, count(*) as orgs from active_orgs group by id"
  with_data = true
  options = { security_barrier = true }
  check_option = "cascaded"
  index = [
    { name = "user_stats_owner_idx", columns = ["owner_id"] },
  ]
}
```

Fields: `schema`, `materialized`, `definition`, `with` (ordered CTE map),
`recursive` (marks the composed `WITH` clause recursive), `with_data`,
`options`, `check_option`, `index` (same shape as table indexes), `comment`.

`with` and `recursive` exist in both formats. They compose into the view
definition at resolve time, so they are authoring sugar only: the IR, diff,
state, and introspection see a single definition string. CTE names must match
`[A-Za-z_][A-Za-z0-9_]*` and must not be `recursive`, because Postgres consumes
that word as the `WITH RECURSIVE` keyword.

### function / procedure

```text
function is_org_member {
  schema = "app"
  args = [
    { name = "org_id", type = "bigint", mode = "in", default = "seed" },
  ]
  returns = "boolean"
  language = "sql"
  body = """select exists (select 1 from app.members m where m.org_id = org_id)"""
  volatility = "stable"
  security = "definer"
  strict = true
  leakproof = false
  parallel = "safe"
  cost = 10.5
  rows = 1.0
  set = ["search_path = app, public"]
  comment = "Membership check"
}
```

Fields: `schema`, `args` (`name`, `type`, `default`, `mode`), `returns`,
`language`, `body`, `volatility`, `security`, `strict`, `leakproof`, `parallel`,
`cost`, `rows`, `set`, `comment`. Procedures support the same fields except `returns`
and `rows`.

### trigger

```text
trigger users_touch_updated_at {
  schema = "app"
  table = "users"
  timing = "before"
  events = ["update"]
  for_each = "row"
  when = "new.updated_at is null"
  execute = { function = "moddatetime", args = ["updated_at"] }
  referencing = { old_table = "old_rows", new_table = "new_rows" }
  constraint = { deferrable = true, initially_deferred = true }
  comment = "Touch the updated timestamp"
}
```

Fields: `schema`, `table`, `timing`, `events`, `for_each`, `when`, `execute`
(`function`, `args`), `referencing` (`old_table`, `new_table`), `constraint`
(`deferrable`, `initially_deferred`), `comment`.

### policy

```text
policy job_owner_can_write {
  schema = "app"
  table = "jobs"
  command = "all"
  permissive = true
  roles = ["authenticated"]
  using = "app.is_org_member(organization_id)"
  with_check = "app.is_org_member(organization_id)"
}
```

Fields: `schema`, `table`, `command`, `permissive`, `roles`, `using`,
`with_check`, `comment`.

### role

```text
role app_writer {
  login = false
  inherit = true
  superuser = false
  createdb = false
  createrole = false
  replication = false
  connection_limit = 5
  password = { env = "APP_WRITER_PASSWORD" }
  member_of = ["app_reader"]
}
```

Fields: `login`, `inherit`, `superuser`, `createdb`, `createrole`, `replication`,
`connection_limit`, `password` (string or `{ env = "..." }`), `member_of`, `comment`.

### grant / default_privilege

```text
grant {
  on = "table app.jobs"
  to = ["app_reader"]
  privileges = ["select", "update"]
  columns = ["title", "status"]
}

default_privilege {
  in_schema = "app"
  on_type = "tables"
  to = ["app_reader"]
  privileges = ["select"]
}
```

`grant` fields: `on`, `to`, `privileges`, `columns`. `default_privilege` fields:
`in_schema`, `on_type`, `to`, `privileges`. These blocks are anonymous; use the block
body only.

### publication / subscription

```text
publication app_publication {
  all_tables = false
  tables = ["app.users", "app.jobs"]
  publish = ["insert", "update", "delete"]
  publish_via_partition_root = false
}

subscription app_subscription {
  connection = { env = "REPLICA_DATABASE_URL" }
  publications = ["app_publication"]
  enabled = true
}
```

Publication fields: `all_tables`, `tables`, `publish`, `publish_via_partition_root`.
Subscription fields: `connection` (string or `{ env = "..." }`), `publications`,
`enabled`.

### statistics

```text
statistics users_dependencies {
  schema = "app"
  table = "users"
  kinds = ["dependencies", "mcv"]
  columns = ["public_id", "created_at"]
}
```

Fields: `schema`, `table`, `kinds`, `columns`, `comment`.

### raw

```text
raw pgrst_reload {
  dialects = ["postgres"]
  transaction = false
  order = 100
  up = """
  select 1;
  select 2;
  """
  down = """
  drop event trigger if exists pgrst_ddl_watch;
  """
}
```

Fields: `dialects`, `transaction`, `order`, `up`, `down`. Raw blocks are the only place
multi-statement SQL is allowed.

### ignore

```text
ignore {
  object = "table"
  schema = "app"
  name = "_legacy_*"
  reason = "owned by another tool"
}
```

Fields: `object`, `schema`, `name`, `reason`.

## 9. Formatting and conversion

- `schema format` rewrites `.midas` files canonically: two-space indentation, LF line
  endings, one trailing newline, stable block/attribute order, comments preserved.
- `schema format --check` fails when the file is not canonical.
- `schema convert --from <toml|midas> --to <toml|midas>` converts between formats.
  `--from` is inferred from the extension when omitted.
- Conversion is lossless at the IR level. Comments exist only in `.midas` and are not
  representable in TOML.
- `schema format` on TOML still rejects comments; use `.midas` when comments matter.

## 10. Diagnostics and limits

Errors use the shape:

```text
schema.midas:12:7: unknown field `bogus`; found `bogus`
```

Parser resource bounds:

- maximum source size: 4 MiB,
- maximum token count: 200,000,
- maximum nesting depth: 64.

## 11. Parity contract

The CI `midas-parity` job enforces:

- the same IR for every TOML/MIDAS fixture pair,
- byte-identical `schema sql` output,
- equivalent validation diagnostics,
- idempotent formatting and conversion round-trips,
- a kitchen-sink fixture that exercises every AST field,
- a 30-second `fuzz_midas_parser` run.

TOML stays the default in existing projects. Nothing forces a project to migrate to
`schema.midas`.
