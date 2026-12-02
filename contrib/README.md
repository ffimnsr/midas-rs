# Contrib

Starter projects that show how to use Midas from a real application.

| Demo | What it shows |
| --- | --- |
| [`todo-app`](todo-app) | Postgres: TOML schema DSL, generated `-- !UP` / `-- !DOWN` migrations, the embedded `midas::migrate!` runner, generated SQLx models, and offline `.sqlx` metadata. Includes `schema.midas` as an optional mirror. |
| [`todo-app-midas`](todo-app-midas) | Postgres: `schema.midas` as the sole schema source selected by `midas.toml`, with generated migrations, embedded runner, generated SQLx models, and offline metadata. |
| [`todo-app-sqlite`](todo-app-sqlite) | SQLite: hand-written SQL migrations applied by the embedded Midas runner, then queried with SQLx. The DSL and codegen are Postgres-only. |

Each demo is a standalone Cargo project (excluded from the workspace) that
depends on the local `midas` crate by path, so it builds exactly like a
downstream application.
