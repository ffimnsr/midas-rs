# DSL schemas

Published artifacts for the Midas TOML schema DSL.

| File | Purpose |
| --- | --- |
| `schema.schema.json` | JSON Schema for editor completion and `taplo` validation of `schema.toml` files. |
| `todo-app.toml` | Example schema used by `contrib/todo-app`. |

## Regenerate

```sh
midas schema json-schema --output schemas/schema.schema.json
cp contrib/todo-app/schema.toml schemas/todo-app.toml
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
[`docs/stability.md`](../docs/stability.md).
