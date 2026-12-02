# Seeding, faker, and setup

`midas faker` (alias `midas seed`) applies deterministic development data to an
existing database. `midas setup` is the one-command bootstrap: it creates the
database when absent, applies migrations or the schema DSL, and seeds it.

Seed data is fake, non-production data. Deterministic output is reproducible,
not secret. Never put real credentials or personal data in `seed.toml`.

## Commands

```text
midas faker [--seed-file <path>] [--table <name>]... [--rows <n>] [--seed <n>]
            [--reset --yes] [--dry-run] [--json] [--allow-production]

midas setup [--schema <path>] [--seed-file <path>] [--from auto|migrations|schema]
            [--no-seed] [--state <path> | --no-state] [--reset --yes] [--seed <n>]
            [--accept-data-loss] [--dry-run] [--json] [--allow-production]
```

- `faker` builds metadata from the live target database and fails when the
  database or the seed file is missing.
- `setup --from auto` prefers migrations when `migrations/` contains at least
  one file, otherwise the resolved schema source. `--from migrations` ignores
  the schema source. `--from schema` requires Postgres.
- `setup` skips seeding when any selected table already has rows. `--reset`
  clears the selected managed tables first and requires `--yes`.
- `--dry-run` writes nothing: no database is created, no rows or state are
  written, and no data-modifying SQL runs. Read-only introspection is allowed.
- `--json` prints a stable summary. On failure it prints
  `{"error":"<message>"}` before exiting non-zero.

## Files and configuration

- Seed file: `seed.toml`, maximum 1 MiB, `version = 1`, strict unknown-field
  rejection.
- `[seed]` in `midas.toml`:

```toml
[seed]
file = "seed.toml"
seed = 1
reference_time = "2025-01-01T00:00:00Z"
null_probability = 0.1
max_rows_per_table = 10000
max_total_rows = 100000
batch_size = 500
```

Paths resolve against the current working directory, matching
`[migrations].dir`. Table names use `schema.table`; unqualified names resolve
against `[project].default_schema` (Postgres) or `main` (SQLite) and error when
no default is configured. Only tables in `[managed].schemas` are seedable, and
an empty list is an error.

## `seed.toml` grammar

Each entry sets exactly one of `rows` (explicit values) or `count` (generated
rows). A table may appear once.

```toml
version = 1

[[seed]]
table = "public.countries"
rows = [
  { id = 1, code = "US", name = "United States" },
  { id = 2, code = "GB", name = "United Kingdom" },
]

[[seed]]
table = "public.orgs"
count = 10
[seed.faker]
public_id = "uuid_v7"
name = "company"
created_at = { past_datetime = { days = 365 } }

[[seed]]
table = "public.users"
count = 100
fill_defaults = true
[seed.faker]
email = "safe_email"
age = { int = { min = 18, max = 90 } }
status = { enum = ["active", "invited"] }
org_id = { references = "public.orgs.id" }
[seed.nulls]
bio = 0.25
```

Generator specs are either a provider name or a single-key table. Empty,
multi-key, and unknown specs are rejected with file, line, column, and key.

### Explicit rows

TOML strings for text, UUID, enum, network, XML, bit, and decimal values.
RFC 3339 strings for date, time, and timestamp columns. Hex strings for bytea.
Inline tables and arrays for JSON. TOML arrays for array columns.

TOML has no null. Omitting a nullable column inserts NULL; omitting a defaulted
column uses the database default; omitting a required column is an error.

### Generated rows

- Generated columns are never inserted.
- Identity and defaulted columns are omitted unless named in `faker` (or
  `fill_defaults = true` for defaults).
- Identity keys that a child table references are materialized explicitly so
  generated foreign keys can point at them.
- Nullable columns use `null_probability` (or the per-column `nulls` override);
  non-null columns never receive NULL.
- `fill_defaults` applies only to defaulted columns without a `faker` entry.
- `nulls` applies only to generated rows.

## Providers

Built-in providers, English-only in v1:

`uuid_v4`, `uuid_v7`, `sequence`, `first_name`, `last_name`, `name`,
`username`, `email`, `safe_email`, `phone`, `company`, `job_title`, `country`,
`country_code`, `city`, `address`, `postal_code`, `latitude`, `longitude`,
`word`, `words`, `text`, `sentence`, `paragraph`, `slug`, `url`, `domain`,
`ipv4`, `ipv6`, `macaddr`, `now`, `past_datetime`, `future_datetime`, `date`,
`time`, `timestamp`, `bool`, `int`, `float`, `decimal`, `bytes`, `json`, `bit`,
`enum`, `one_of`, `constant`, `null`, `skip`, `references`, `array`.

Structured specs:

```toml
{ int = { min = 1, max = 100 } }
{ float = { min = 0.0, max = 1.0 } }
{ decimal = { precision = 10, scale = 2, min = 0, max = 1000 } }
{ sequence = { start = 1, step = 1 } }
{ words = { min = 1, max = 3 } }
{ text = { min = 8, max = 24 } }
{ past_datetime = { days = 365 } }
{ future_datetime = { days = 30 } }
{ bytes = { length = 16 } }
{ bit = { length = 8 } }
{ enum = ["a", "b"] }
{ one_of = [1, 2, 3] }
{ constant = "fixed" }
{ references = "public.orgs.id" }
{ array = { element = "uuid_v4", min = 1, max = 3 } }
```

Defaults: text 8-24 characters, bytes 16 bytes, int `0..=1_000_000`, float
`0.0..=1000.0`, dates/timestamps within 365 days of the reference time.
`safe_email` uses the reserved `example.com` domain. `now` returns the
configured reference time, never the wall clock. Provider wordlists are
English-only; locale support is out of scope.

When a column has no `faker` entry the planner infers a provider from the
column name and type: `email`, `name`, `phone`, `address`, `slug`, `url`,
`country`, `*_id` integers, `created_at`/`updated_at` timestamps, booleans,
JSON, bytea, and enum values.

## Determinism

The same master seed (default `1`), reference time (default
`2025-01-01T00:00:00Z`), schema metadata, config, and starting database contents
produce byte-identical rows and SQL. Different seeds produce different values.
Per-table and per-column streams derive from stable names, so iteration order
never affects output.

## Keys, relationships, and reset

- Generated foreign-key values come from generated parent rows or existing
  target rows only; Midas never invents parent rows.
- Tables are ordered parent-first. A foreign-key cycle is broken through the
  lexicographically first nullable foreign key; otherwise planning fails with
  the involved tables.
- A nullable foreign key may be NULL. A non-null foreign key with no seeded or
  existing target fails before any write, naming the table and constraint.
- PK and unique constraints are checked before execution. Finite generators
  that exhaust the remaining domain fail rather than loop. Text collisions use
  `-{n}` suffixes within the column length; integer collisions use the next
  free value.
- Appending loads existing key values in key order, bounded by the existing-row
  sample limit (100000). Exceeding the bound is an error recommending `--reset`.
- Reset emits ordered `DELETE` statements in reverse foreign-key order, never
  `TRUNCATE` or invisible `CASCADE`. A selected table referenced by an
  unselected table is a preflight error. Postgres then restarts owned sequences
  through `pg_get_serial_sequence`; SQLite clears `sqlite_sequence` rows.
- Explicit identity/serial inserts advance the owning sequence after seeding so
  application inserts cannot collide with seeded rows.

## Unsupported types

Composite, range, `tsvector`, `tsquery`, `interval`, and unknown custom columns
cannot be generated in v1. A required column of one of these types fails with
the table, column, and type. A nullable or defaulted column is omitted.

## JSON summary

```json
{
  "command": "faker",
  "seed": 1,
  "reference_time": "2025-01-01T00:00:00Z",
  "dry_run": false,
  "reset": ["public.users"],
  "rows": 105,
  "tables": [{ "table": "public.users", "mode": "generated", "rows": 100 }],
  "skipped": [],
  "warnings": []
}
```

`tables[].mode` is `rows` or `generated`. On a dry run the summary also carries
a `sql` field with the exact emitted SQL.

## Production guard

`faker` and `setup` refuse to run when `MIDAS_ENV` or `APP_ENV` is `production`,
`prod`, or `staging` (case-insensitive) unless `--allow-production` is passed.
`--dry-run` is exempt. The guard is environment-based and cannot detect an
unlabeled production database.

## Dialects

Postgres, CockroachDB (Postgres wire path), and SQLite are supported. MySQL is
out of scope. CockroachDB seeding uses the Postgres path with the existing
`--no-lock` flag because it has no session advisory locks; no dedicated
CockroachDB integration service runs in Phase 10.
