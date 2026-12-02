# DSL schemas

Published artifacts for the Midas TOML schema DSL.

| File | Purpose |
| --- | --- |
| `schema.schema.json` | JSON Schema for editor completion and `taplo` validation of `schema.toml` files. |
| `todo-app.toml` | Example schema used by `contrib/todo-app`. |
| `todo-app.midas` | `schema.midas` mirror of `todo-app.toml`. |
| `full.midas` | `schema.midas` mirror of the v1 full fixture. |
| `views.toml` | View examples: CTE sugar, multi-line definitions, routine bodies, raw blocks. |
| `views.midas` | `schema.midas` mirror using `sql` heredocs and the `with` spelling. |

## Regenerate

```sh
midas schema json-schema --output schemas/schema.schema.json
cp contrib/todo-app/schema.toml schemas/todo-app.toml
midas schema convert contrib/todo-app/schema.toml --to midas --output contrib/todo-app/schema.midas
cp contrib/todo-app/schema.midas schemas/todo-app.midas
midas schema convert crates/midas-schema/tests/fixtures/parity/v1/full.toml \
  --to midas --output schemas/full.midas
midas schema convert crates/midas-schema/tests/fixtures/parity/v1/views.toml \
  --to midas --output schemas/views.midas
```

## Editor setup

With `taplo`, map the schema to project schema files:

```toml
# .taplo.toml
[[rule]]
include = ["**/schema.toml", "schemas/*.toml"]

[rule.schema]
path = "schemas/schema.schema.json"
```

The DSL is Postgres-only. SQLite demos use normal SQL migrations.

The `version = 1` compatibility contract is documented in
[`docs/stability.md`](../docs/stability.md). The optional `schema.midas` syntax is
documented in [`docs/schema-midas.md`](../docs/schema-midas.md). Both formats resolve
to the same IR and emit byte-identical SQL for the published examples.
