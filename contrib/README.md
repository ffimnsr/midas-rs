# Contrib

Starter projects that show how to use Midas from a real application.

| Demo | What it shows |
| --- | --- |
| [`todo-app`](todo-app) | TOML schema DSL, generated `-- !UP` / `-- !DOWN` migrations, the embedded `midas::migrate!` runner, generated SQLx models, and offline `.sqlx` metadata. |

Each demo is a standalone Cargo project (excluded from the workspace) that
depends on the local `midas` crate by path, so it builds exactly like a
downstream application.
