# ISSUES

> Implementation backlog for [docs/roadmap.md](docs/roadmap.md) and
> [docs/dsl.md](docs/dsl.md).
>
> This file contains only automated, testable implementation work. Manual tasks
> (publishing releases, writing prose docs, manual reviews) are intentionally
> excluded. Non-actionable context is written as plain bullets, not checkboxes.

## How to use this file

- **Phase 0 is the only shared prerequisite.** Freeze its interfaces before starting
  other phases.
- After Phase 0, **Phase 1 and Phase 3 can run in parallel**.
- Phase 2 unlocks after Phase 1. Phase 4 unlocks after Phase 3. Phase 5 unlocks
  after Phase 3 and Phase 4. Phase 6 unlocks after Phase 3. Phase 7 can start after
  Phase 0 and grow as features land.
- Phase 8 runs after Phases 3, 4, 5, and 6 have landed. It freezes the DSL v1 and
  IR serialization contracts; do not start it while schema semantics are still
  moving.
- Phase 9 is implemented and gated by the `midas-parity` CI job. TOML remains
  the canonical authoring format.
- Each phase lists a **write scope**. Do not edit files outside it without
  coordinating with the owner of the other phase.
- Every checked item must land with a test: unit, integration, snapshot, compile
  fixture, or CI matrix entry.
- Run `cargo test --quiet` before marking an item done, per repository rules.
- Acceptance criteria are plain bullets, not checkboxes. They gate the phase.
- Recommended decisions are already made. Do not reopen them in implementation PRs.

## Locked decisions

These are settled. Implement them as written.

- Schema authoring format: TOML.
- Schema runtime: synchronous library; no async query API.
- Migration checksum: SHA-384 over canonicalized UP/DOWN SQL.
- Metadata shape: SQLx-compatible columns.
- SQLx target: 0.9.x, file/metadata interop only; no SQLx production dependency.
- Workspace: `midas` library, `midas-cli` binaries, `midas-macros` proc macros.
- Database scope: Postgres and Postgres-wire compatible servers (CockroachDB and
  managed Postgres), plus SQLite. MySQL and MariaDB are out of scope.
- MSRV: 1.99.
- TLS: disabled by default; `native-tls` is the default backend when enabled;
  `tls-rustls` and `openssl-vendored` are optional.
- Previous schema state: `.midas/state.json`.
- Canonical migration markers: `-- !UP` and `-- !DOWN`.
- Canonical metadata tables: Postgres `midas.__schema_migrations`, SQLite
  `__schema_migrations`; SQLx adoption uses `_sqlx_migrations`.
- Diff source: previous schema state for offline diff; shadow DB replay for drift.
- Rename detection: explicit `was` / `previous_name` only.
- Unsupported Postgres features: `[[raw]]` only.

## Phase map

```text
Phase 0  Foundation & Shared Interfaces
   ├── Phase 1  Migration Engine
   │      └── Phase 2  SQLx Interop
   ├── Phase 3  Schema DSL Core
   │      ├── Phase 4  Diff Engine
   │      │      └── Phase 5  Introspection & Shadow DB
   │      └── Phase 6  Codegen & Offline Metadata
   ├── Phase 7  Hardening, CI & Release Automation
   └── Phase 8  Schema DSL & IR Stability (after Phases 3–6)
          └── Phase 9  schema.midas Front-End (proposed, after Phase 8)
```

| Phase | Name | Depends on | Primary write scope |
| --- | --- | --- | --- |
| 0 | Foundation & Shared Interfaces | none | workspace, `crates/midas/src/{lib,error,config}.rs`, `crates/midas/src/sequel/mod.rs`, `crates/midas-cli/src/commands/mod.rs` |
| 1 | Migration Engine | 0 | `crates/midas/src/{lookup,commander,migration}`, `crates/midas/src/sequel/*`, `crates/midas-cli/src/commands/{migrate,db_lifecycle}.rs` |
| 2 | SQLx Interop | 1 | `crates/midas/src/sqlx/*`, `crates/midas-cli/src/commands/sqlx.rs`, conformance fixture |
| 3 | Schema DSL Core | 0 | `crates/midas/src/schema/{ast,ir,types,expr,parse,validate,naming,emit/postgres}`, `crates/midas-cli/src/commands/schema.rs` |
| 4 | Diff Engine | 3 | `crates/midas/src/schema/{diff,plan,emit/alter}`, `crates/midas-cli/src/commands/migrate_dev.rs` |
| 5 | Introspection & Shadow DB | 3, 4 | `crates/midas/src/schema/introspect/*`, `crates/midas-cli/src/commands/db_schema.rs` |
| 6 | Codegen & Offline Metadata | 3 | `crates/midas/src/codegen/*`, `crates/midas/src/sqlx/offline.rs`, `crates/midas-cli/src/commands/generate.rs` |
| 7 | Hardening, CI & Release Automation | 0 | `.github/workflows/*`, `ci/*`, `deny.toml`, integration tests, container/deb smoke tests |
| 8 | Schema DSL & IR Stability | 3, 4, 5, 6 | `crates/midas-schema/src/schema/{ast,ir,state,format,mod}.rs`, `crates/midas-cli/src/commands/schema.rs`, `docs/*`, `schemas/*`, compatibility fixtures, CI |
| 9 | schema.midas Front-End | 3, 8 | `crates/midas-schema/src/schema/midas/*`, schema selection in `crates/midas/src/config.rs` and `crates/midas-cli/src/commands/*`, `docs/schema-midas.md`, parity fixtures, CI |

---

# Phase 0 — Foundation & Shared Interfaces

## Goals and overview

Create a workspace, freeze public error/config/driver interfaces, introduce driver
feature flags, remove dead or panic-prone code paths, and establish the test harness
that every later phase uses. This phase is deliberately small and must land first.

Roadmap reference: WS1, M0; audit sections 9.4 and 9.8.

## Rules

- Use Rust edition 2021 and set workspace MSRV to `1.99`.
- Use `thiserror` for public errors. `anyhow` is allowed only in binaries and tests.
- Use `sha2` for SHA-384 migration checksums.
- Use `crc` for the SQLx-compatible advisory-lock key.
- Use `toml` 0.8 for the schema DSL.
- Use `snapbox` / `trycmd` for snapshots, `assert_cmd` / `assert_fs` for CLI tests,
  `testcontainers` for Postgres integration tests, and temp files for SQLite.
- TLS is disabled by default. When TLS is enabled, `native-tls` is the default
  backend; `rustls` is available only behind the non-default `tls-rustls` feature.
  Keep `openssl-vendored` as a non-default feature for static builds.
- Workspace crates: `midas` (library), `midas-cli` (binaries), `midas-macros`
  (proc macros).
- Rename library imports from `midas_core` to `midas`.
- Keep canonical migration format: one `.sql` file with `-- !UP` and `-- !DOWN`.
- Do not add an async runtime to production dependencies.
- Do not expose `anyhow` types in `midas` public APIs.
- Do not use `unwrap()`, `expect()`, or `panic!()` in non-test code.
- Every CLI command module must be registered through `crates/midas-cli/src/commands/mod.rs`
  so phases can own disjoint files.
- Every new public item requires a test.

## Work items

### 0.1 Convert to a Cargo workspace

- [x] Create root `Cargo.toml` with `[workspace]`, `[workspace.package]`, and
      `[workspace.dependencies]`.
  - [x] Set `members = ["crates/midas", "crates/midas-cli", "crates/midas-macros"]`.
  - [x] Set `edition = "2021"` and `rust-version = "1.99"`.
  - [x] Move shared dependency versions into `[workspace.dependencies]`.
- [x] Create `crates/midas/` and move:
  - [x] `src/lib.rs` -> `crates/midas/src/lib.rs`
  - [x] `src/commander.rs` -> `crates/midas/src/commander.rs`
  - [x] `src/lookup.rs` -> `crates/midas/src/lookup.rs`
  - [x] `src/sequel/` -> `crates/midas/src/sequel/`
- [x] Create `crates/midas-cli/` and move:
  - [x] `src/midas/bin/main.rs` -> `crates/midas-cli/src/bin/midas.rs`
  - [x] `src/midas/bin/migrate_main.rs` -> `crates/midas-cli/src/bin/cargo-migrate.rs`
  - [x] `src/midas/bin/cli.rs` -> `crates/midas-cli/src/cli.rs`
- [x] Create `crates/midas-macros/` with `proc-macro = true`.
  - [x] Add `src/lib.rs` exporting a placeholder `migrate!` macro that expands to
        an empty `Vec<midas::migration::Migration>`.
- [x] Update all `use midas_core::` imports to `use midas::`.
- [x] Update `Cargo.toml` binary paths and `default-run`.
- [x] Update `Containerfile`, `Containerfile.distroless`, `install.sh`, `tasks.yaml`,
      and `.github/workflows/ci.yaml` paths.
- [x] Add `crates/midas-cli/src/commands/mod.rs` with submodules:
      `migrate`, `migrate_dev`, `schema`, `db_lifecycle`, `db_schema`, `generate`,
      `sqlx`.
  - [x] Add empty command enums/functions for each so later phases edit only their
        own file.
  - [x] Compose `db_lifecycle` and `db_schema` under the top-level `db` subcommand.
- [x] Add a CI check `cargo check --workspace --all-targets --all-features`.
- [x] Add a CI check `cargo metadata --no-deps` and assert the three package names.

### 0.2 Typed error contract

- [x] Add `crates/midas/src/error.rs`.
  - [x] Define `pub enum Error` with variants:
        `Config`, `Io`, `Database`, `Migration`, `Checksum`, `Lock`, `Schema`,
        `Drift`, `Codegen`, `Unsupported`.
  - [x] Add `pub type Result<T> = core::result::Result<T, Error>`.
  - [x] Derive `thiserror::Error` and implement `source()` for wrapped errors.
  - [x] Add `impl From<std::io::Error> for Error`.
  - [x] Add `impl From<toml::de::Error> for Error`.
  - [x] Add `impl From<postgres::Error>` and `From<rusqlite::Error>` behind the
        corresponding feature flags.
- [x] Add user-facing variants:
  - [x] `MigrationNotFound { version: i64 }`
  - [x] `ChecksumMismatch { version: i64, expected: String, actual: String }`
  - [x] `DirtyMigration { version: i64 }`
  - [x] `LockTimeout { backend: &'static str }`
  - [x] `UnsupportedFeature { dialect: &'static str, feature: &'static str }`
- [x] Replace `anyhow::Result` in `crates/midas/src/**` with `midas::Result`.
  - [x] Keep `anyhow` in `crates/midas-cli/src/**` and tests only.
  - [x] Add `anyhow::Context` at the CLI boundary.
- [x] Add unit tests asserting `Display` output and `source()` for each variant.
- [x] Add a CI grep check that `crates/midas/src` does not contain `anyhow::Result`.

### 0.3 Config contract

- [x] Add `crates/midas/src/config.rs`.
  - [x] Define `pub struct Config` with:
        `database_url`, `migrations_dir`, `metadata_schema: Option<String>`,
        `metadata_table`, `shadow_database_url`, `lock_timeout`,
        `statement_timeout`, `transaction: TransactionMode`,
        `tls: TlsMode`, `application_name`, `search_path`.
  - [x] Define `pub enum TransactionMode { PerMigration, None }`.
  - [x] Define `pub enum TlsMode { Disable, Prefer, Require }`.
  - [x] Implement `Config::from_env()` with precedence:
        CLI flags > environment > `midas.toml` > defaults.
  - [x] Implement `Config::from_file(path: &Path)` using `serde` and
        `#[serde(deny_unknown_fields)]`.
  - [x] Implement `Config::redacted_database_url()`.
  - [x] Implement `Config::validate()` for required fields and URL schemes.
- [x] Add `midas.toml` serde structs:
  - [x] `[project] dialect`, `default_schema`, `schema`, `schema_dir`.
  - [x] `[database] url_env`, `metadata_schema`, `metadata_table`, `shadow_url_env`.
  - [x] `[migrations] dir`, `lock_timeout_ms`, `statement_timeout_ms`, `transaction`.
  - [x] `[managed] schemas`, `ignore_objects`.
- [x] Add tests:
  - [x] Precedence test using injected env maps, not process-global env mutation.
  - [x] Unknown field rejection test with exact line number.
  - [x] Password redaction test for `postgres://user:secret@host/db`.
  - [x] Invalid scheme rejection test.

### 0.4 Driver feature flags

- [x] Add to `crates/midas/Cargo.toml`:
  - [x] `default = ["postgres", "sqlite"]`
  - [x] `postgres = ["dep:postgres"]`
  - [x] `sqlite = ["dep:rusqlite"]`
  - [x] `macros = ["dep:midas-macros"]`
  - [x] `tls-native-tls = ["dep:postgres-native-tls", "dep:native-tls"]`
  - [x] `tls-rustls = ["dep:postgres-rustls"]`
  - [x] `openssl-vendored = ["tls-native-tls", "native-tls/vendored"]`
- [x] Add optional TLS dependencies:
  - [x] `postgres-native-tls = { version = "0.5.3", optional = true }`.
  - [x] `native-tls = { version = "0.2", optional = true }`.
  - [x] `postgres-rustls = { version = "0.1.4", optional = true }`.
- [x] Make `openssl` and `rand` optional or remove them.
- [x] Add a test that `tls-rustls` is not enabled by default.
- [x] Add CI matrix entries:
  - [x] `--no-default-features`
  - [x] `--no-default-features --features postgres`
  - [x] `--no-default-features --features sqlite`
  - [x] `--all-features`
- [x] Add a compile-fail or `cfg` test that a driver module is absent when its
      feature is off.
- [x] Add `required-features` to binaries so `midas` builds with the expected set.
- [x] Remove the MySQL driver, feature, dependency, and tests; `mysql://` URLs now
      fail with `Error::Config`.
- [x] Add regression tests that the `mysql` feature, dependency, and module stay
      absent.
- [x] Accept `cockroach://` and `cockroachdb://` URL aliases, normalize them to
      the Postgres wire scheme, and reject MySQL/MariaDB URLs.
- [x] Add `sequel::DatabaseEngine` as the single source of truth for URL-scheme to
      engine resolution; configuration, driver selection, the CLI, and the runner
      now share it.

### 0.5 Split driver traits

- [x] Add `crates/midas/src/sequel/executor.rs`.
  - [x] Define `pub trait Executor` with `execute`, `execute_batch`,
        `begin`, `commit`, `rollback`.
- [x] Add `crates/midas/src/sequel/store.rs`.
  - [x] Define `pub trait MigrationStore` with `ensure_table`, `list_applied`,
        `get_last`, `insert`, `delete`, `mark_failed`, `repair_checksum`.
  - [x] Define `pub trait Locker` with `lock`, `unlock`, `lock_timeout`.
- [x] Add `crates/midas/src/sequel/introspect.rs`.
  - [x] Define `pub trait Introspector` with `introspect_schema`, `list_schemas`.
- [x] Add `crates/midas/src/sequel/dialect.rs`.
  - [x] Define `pub trait Dialect` with `quote_ident`, `quote_literal`,
        `emit_literal`, `supports(feature)`.
- [x] Add `crates/midas/src/sequel/admin.rs`.
  - [x] Define `pub trait DatabaseAdmin` with `create_database`, `drop_database`,
        `database_exists`, `force_drop_database`.
- [x] Remove the old `Driver` trait and update all call sites.
- [x] Add `crates/midas/src/sequel/memory.rs` with `MemoryStore` and `MemoryExecutor`
      for unit tests.
- [x] Add a unit test that `Migrator` applies a migration against `MemoryStore`.
- [x] Add object-safety compile tests for all traits.

### 0.6 Remove dead or unsafe CLI behavior

- [x] Remove `ensure_migration_state_dir_exists` and `.migrations-state` creation.
  - [x] Update `init` and CLI tests.
  - [x] Fix `.gitignore` entry from `.migration-state` to `.migrations-state` or
        remove it entirely.
- [x] Remove `MIGRATIONS_SKIP_LAST` branches from `down` and `revert`.
- [x] Remove `rand` usage and the artificial `thread::sleep` calls in
      `up`, `upto`, `down`, `revert`.
- [x] Remove `faker` and `update` subcommands from `build_cli`.
- [x] Remove `seed` from `build_cli` until a later phase implements it.
- [x] Remove the implicit `file://./data.db3` default. Return
      `Error::Config` when no database URL is provided for commands that need one.
- [x] Change `init` to:
  - [x] Create `migrations/`.
  - [x] Write `midas.toml` and `schema.toml` only if absent.
  - [x] Never overwrite existing files.
  - [x] Never create a SQLite database.
- [x] Add CLI tests:
  - [x] `init` in an empty temp dir creates only `midas.toml`, `schema.toml`,
        `migrations/`.
  - [x] Second `init` fails without `--force` and leaves files unchanged.
  - [x] `status` without a database URL exits non-zero with a config error.
- [x] Add a `--no-color` flag and honor `NO_COLOR`.

### 0.7 Dependency and maintenance cleanup

- [x] Replace `dotenv` with `dotenvy`.
- [x] Upgrade `tracing-subscriber` from `0.2` to `0.3`.
- [x] Replace direct `log` macro usage with `tracing` macros.
- [x] Add `cargo-deny` configuration at `deny.toml`.
  - [x] Allow MIT, Apache-2.0, BSD-3-Clause, ISC, Unicode-3.0.
  - [x] Deny unknown licenses and wildcard versions.
- [x] Add CI jobs:
  - [x] `cargo deny check licenses bans sources`.
  - [x] `cargo audit` with a pinned `cargo-audit` version.
- [x] Remove `rand` from dependencies if no other use remains.
- [x] Add a dependency inventory test that fails if `openssl` is a default feature.
- [x] Verify `mk_ext_prettytable` and `mk_ext_serde_yaml` still build; if they fail,
      replace `mk_ext_prettytable` with `prettytable-rs` and remove
      `mk_ext_serde_yaml` (YAML is not used in the plan).

### 0.8 Test harness

- [x] Add `crates/midas/tests/common/mod.rs`.
  - [x] `pub fn unique_name(prefix: &str) -> String` using pid + atomic counter.
  - [x] `pub struct TempDir` wrapper that removes itself.
  - [x] `pub fn run_sqlite() -> TempDb`.
  - [x] `pub fn run_postgres() -> TempDb` behind the `postgres` feature.
  - [x] `TempDb` RAII guard drops the database on `Drop`.
- [x] Add `crates/midas-cli/tests/common/mod.rs`.
  - [x] `run_midas(args, cwd) -> assert_cmd::assert::Assert`.
  - [x] `write_migration(dir, name, up, down)`.
- [x] Add a smoke test that starts Postgres with `testcontainers`, creates a
      database, and drops it.
- [x] Add `cargo test --quiet` to the phase checklist.

## Acceptance criteria

- AC-0.1 `cargo test --workspace --all-features --quiet` passes.
- AC-0.2 `cargo check` passes for `--no-default-features` and each driver feature alone.
- AC-0.3 `cargo clippy --workspace --all-targets --all-features -- -D warnings` passes.
- AC-0.4 `crates/midas/src` contains no `anyhow::Result` and no non-test `unwrap()`,
      `expect()`, or `panic!()`.
- AC-0.5 `init` creates only `midas.toml`, `schema.toml`, and `migrations/`, and a
      second run fails without `--force`.
- AC-0.6 CI runs MSRV 1.99, the feature matrix, `cargo deny`, and `cargo audit`.
- AC-0.7 The Postgres and SQLite test harness starts and cleans up in CI.
- AC-0.8 No default feature enables `openssl-vendored` or `rand`.

---

# Phase 1 — Migration Engine

## Goals and overview

Make the migration runner a strict superset of SQLx's migration runner: exact SQL
preservation, SHA-384 checksums, SQLx-compatible metadata, advisory locking,
transactional DDL, dirty recovery, reversible/one-way files, and embedded migrations.
Phase 2 builds on the metadata and file formats defined here.

Roadmap reference: WS2, M1; audit sections 9.1–9.3 and 9.5.

## Rules

- Preserve raw UP/DOWN SQL exactly as written. Normalize only for checksum
  computation, never for execution.
- Checksums are SHA-384, matching SQLx.
- Metadata columns mirror SQLx: `version`, `description`, `installed_on`, `success`,
  `checksum`, `execution_time`.
- `execution_time` is stored in nanoseconds, matching SQLx.
- Locking is enabled by default. `--no-lock` is required for CockroachDB.
- Each migration and its metadata insert run in one transaction where the dialect
  supports transactional DDL.
- Honor `-- no-transaction` at the top of a migration file.
- A failed migration must leave a dirty row (`success = false`) and refuse to rerun
  until `resolve`.
- Do not split SQL manually. Use driver-native batch execution.
- Never discard blank lines, CRLF information inside string literals, or trailing
  content.
- All migration commands support `--dry-run`; `--dry-run` must not execute SQL.
- Define and test exit codes: `0` success, `1` user/config error, `2` database error,
      `3` dirty state, `4` drift.

## Work items

### 1.1 Raw migration model

- [x] Add `crates/midas/src/migration/mod.rs` and `migration/file.rs`.
- [x] Define `pub struct Migration`:
  - [x] `version: i64`
  - [x] `description: String`
  - [x] `up: String`
  - [x] `down: Option<String>`
  - [x] `no_tx: bool`
  - [x] `checksum_up: [u8; 48]`
  - [x] `checksum_down: Option<[u8; 48]>`
  - [x] `source_path: PathBuf`
  - [x] `format: MigrationFormat`
- [x] Define `pub enum MigrationFormat { Midas, SqlxUpDown, SqlxOneWay }`.
- [x] Add `migration::parse_bytes(path, bytes) -> Result<Migration>`.
  - [x] Strip a UTF-8 BOM if present.
  - [x] Decode UTF-8; return `Error::Migration` with path and byte offset on failure.
  - [x] Split on exact lines `-- !UP` and `-- !DOWN`.
  - [x] Preserve every line, including blank lines and trailing newline.
  - [x] Allow a missing `-- !DOWN` section and set `down = None`.
  - [x] Detect `-- no-transaction` at the beginning of the file or immediately after
        the UP marker.
  - [x] Normalize `\r\n` and `\r` to `\n` for checksum input only.
  - [x] Compute SHA-384 over the normalized UP and DOWN strings.
- [x] Add unit tests with inline fixtures:
  - [x] Blank line between two statements is preserved in `up`.
  - [x] Dollar-quoted function body is byte-identical in `up`.
  - [x] CRLF input yields the same checksum as LF input.
  - [x] UTF-8 BOM input yields the same checksum as no-BOM input.
  - [x] Missing DOWN yields `down = None` and does not error.
  - [x] `-- no-transaction` sets `no_tx = true`.
  - [x] Invalid UTF-8 returns a path-bearing error.

### 1.2 Filename parsing and creation

- [x] Replace the regex in `lookup.rs` with a parser for:
  - [x] `<version>_<description>.sql`
  - [x] `<version>_<description>.up.sql`
  - [x] `<version>_<description>.down.sql`
- [x] Parse `version` as `i64`; reject zero and negative values.
- [x] Parse `description` from the filename; permit `[A-Za-z0-9._-]+`.
- [x] Add table-driven tests:
  - [x] `1_init.sql` -> version 1.
  - [x] `20240101000000_init.sql` -> version `20240101000000`.
  - [x] `1_add-users.sql` -> description `add-users`.
  - [x] `1_add.users.sql` -> description `add.users`.
  - [x] `0_init.sql` -> error.
  - [x] `-1_init.sql` -> error.
  - [x] `schema.sql` -> error.
  - [x] Duplicate version across files -> error.
- [x] Update `create_migration_file`:
  - [x] Trim and lowercase the slug.
  - [x] Replace whitespace with `_`.
  - [x] Reject path separators, `..`, and characters outside `[a-z0-9._-]`.
  - [x] Generate a millisecond timestamp version; if it collides, increment until
        unused.
  - [x] Default format: one `.sql` file with `-- !UP` and `-- !DOWN`.
  - [x] `--reversible` creates `.up.sql` and `.down.sql`.
- [x] Add tests:
  - [x] `create "Add users table"` creates `*_add_users_table.sql`.
  - [x] `create "../../etc/passwd"` exits non-zero and writes nothing.
  - [x] Two `create` calls in the same millisecond produce distinct versions.
- [x] Add `.gitattributes` at repository root:
  - [x] `*.sql text eol=lf`
- [x] Add a checksum test that reads a CRLF fixture and asserts it equals the LF
      checksum.

### 1.3 Metadata v2

- [x] Add `crates/midas/src/migration/record.rs`.
  - [x] Define `pub struct MigrationRecord` with the six SQLx columns plus
        `down_checksum: Option<[u8; 48]>`.
- [x] Add exact DDL per dialect:
  - [x] Postgres:
        `version BIGINT PRIMARY KEY`,
        `description TEXT NOT NULL`,
        `installed_on TIMESTAMPTZ NOT NULL DEFAULT now()`,
        `success BOOLEAN NOT NULL`,
        `checksum BYTEA NOT NULL`,
        `execution_time BIGINT NOT NULL`,
        `down_checksum BYTEA`.
  - [x] SQLite:
        `version INTEGER PRIMARY KEY`,
        `description TEXT NOT NULL`,
        `installed_on TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ','now'))`,
        `success INTEGER NOT NULL`,
        `checksum BLOB NOT NULL`,
        `execution_time INTEGER NOT NULL`,
        `down_checksum BLOB`.
- [x] Implement automatic upgrade from the current one-column tables:
  - [x] Detect existing columns with `information_schema.columns` on Postgres
        and `PRAGMA table_info` on SQLite.
  - [x] Add missing columns with `ALTER TABLE`.
  - [x] Backfill `description = ''`, `success = TRUE`,
        `checksum = <48 zero bytes>`, `execution_time = -1`.
  - [x] Use dialect-correct zero literals: Postgres `decode(repeat('00', 48), 'hex')`,
        SQLite `zeroblob(48)`.
  - [x] Preserve all existing `migration`/`version` values.
  - [x] Treat an all-zero checksum as a legacy/unverified row and skip checksum
        comparison until `migrate repair` populates it.
- [x] Add `Config.metadata_schema` and `Config.metadata_table` support.
  - [x] Postgres default: schema `midas`, table `__schema_migrations`.
  - [x] SQLite default: no schema, table `__schema_migrations`.
  - [x] Test adopting `_sqlx_migrations` by setting both fields.
- [x] Add integration tests:
  - [x] Fresh database creates the v2 table.
  - [x] v1 table with two rows upgrades in place and preserves both rows.
  - [x] Custom metadata table name is used.

### 1.4 Advisory locking

- [x] Add `crates/midas/src/migration/lock.rs`.
  - [x] Define `pub struct LockGuard<'a>` that unlocks on `Drop`.
- [x] Postgres:
  - [x] Compute the key as
        `crc32(current_database) as i64 * 0x3d32ad9e`, matching SQLx.
  - [x] Execute `SELECT pg_advisory_lock($1)`.
  - [x] Execute `SELECT pg_advisory_unlock($1)` on drop.
  - [x] Add a unit test with a known database name and expected key.
- [x] CockroachDB: report `Feature::AdvisoryLocks = false` (already done in Phase 0)
      and require `--no-lock`.
- [x] SQLite:
  - [x] Acquire `BEGIN IMMEDIATE` for the migration transaction.
  - [x] For `-- no-transaction`, use a short `BEGIN IMMEDIATE` only for the metadata
        update and document that DDL still commits immediately in SQLite.
- [x] Add `--no-lock` and `Config.lock_timeout`.
- [x] Add tests:
  - [x] Two concurrent `run` processes apply each migration exactly once.
  - [x] A second process times out when the first holds the lock.
  - [x] `LockGuard` releases the lock when dropped after a panic (catch with
        `std::panic::catch_unwind` in the test).
  - [x] `--no-lock` skips locking and still applies migrations.

### 1.5 Transactions, dirty state, and recovery

- [x] Implement `MigrationStore::apply`:
  - [x] Begin a transaction.
  - [x] Execute the UP script with `Executor::execute_batch`.
  - [x] Insert the metadata row with `success = true` in the same transaction.
  - [x] Commit.
- [x] Implement `-- no-transaction`:
  - [x] Execute the script outside a transaction.
  - [x] Insert the metadata row with `success = true` after success.
  - [x] On failure, insert or update `success = false`.
- [x] Implement `dirty_version()`:
  - [x] Return the lowest `version` where `success = false`.
  - [x] Refuse to run any migration while dirty.
- [x] Implement `migrate resolve`:
  - [x] `--applied` marks the dirty version as `success = true`.
  - [x] `--rolled-back` deletes the dirty row.
- [x] Implement `migrate repair`:
  - [x] Recompute `checksum` and `description` for applied versions.
- [x] Add integration tests:
  - [x] A failing Postgres migration rolls back DDL and leaves a dirty row.
  - [x] A failing SQLite migration rolls back DDL and leaves a dirty row.
  - [x] `resolve --applied` allows the next migration to run.
  - [x] `resolve --rolled-back` allows the same migration to rerun.
  - [x] `repair` updates a changed checksum.

### 1.6 Runner commands

- [x] Add `crates/midas-cli/src/commands/migrate.rs` with subcommands:
  - [x] `run` (alias `up`), with `--target <version>`, `--dry-run`, `--json`.
  - [x] `info` (alias `status`), with `--json`.
  - [x] `add` (alias `create`), with `--reversible`.
  - [x] `revert --to <version>`.
  - [x] `baseline --to <version>`.
  - [x] `repair`.
  - [x] `resolve --applied|--rolled-back`.
  - [x] `reset`.
  - [x] `down` (all) with `--force`.
  - [x] `redo`.
- [x] Implement exit code mapping in the CLI.
- [x] Add `--json` output schema:
  - [x] `{ "version": 1, "applied": [...], "pending": [...], "dirty": null }`.
  - [x] Add a snapshot test for the JSON shape.
- [x] Add tests:
  - [x] `run --target 2` applies only versions 1 and 2.
  - [x] `revert --to 1` reverts versions above 1 in reverse order.
  - [x] `baseline --to 5` marks 1..5 applied without executing SQL.
  - [x] `reset` drops the metadata table and replays all migrations.
  - [x] `--dry-run` prints SQL and leaves the database unchanged.
  - [x] `info --json` matches the snapshot.

### 1.7 Embedded migrations

- [x] Implement `midas-macros::migrate!`.
  - [x] Expand to `midas::Migrator::with_migrations(vec![...])`.
  - [x] Use `include_str!` with absolute paths for every file in the directory.
  - [x] Preserve file order by version.
  - [x] Fail compilation on malformed filenames.
- [x] Add a `build.rs` helper or documented `cargo:rerun-if-changed=migrations`
      snippet in the test fixture.
- [x] Add a fixture crate `crates/midas/tests/fixtures/embedded/`:
  - [x] `Cargo.toml` depending on `midas` with `features = ["macros", "sqlite"]`.
  - [x] `migrations/1_init.sql`.
  - [x] `src/main.rs` running the embedded migrator against `sqlite::memory:`.
- [x] Add a CI test that runs the fixture.

### 1.8 Multi-statement execution

- [x] Add `Executor::execute_batch`.
- [x] SQLite:
  - [x] Replace `Connection::execute` with `Connection::execute_batch`.
  - [x] Add a test with three statements in one migration.
- [x] Postgres:
  - [x] Keep `simple_query` for multi-statement scripts.
  - [x] Add a test with three statements.
- [x] Add a test with a dollar-quoted function body containing semicolons on Postgres.

### 1.9 Database lifecycle fixes

- [x] Postgres `drop_database`:
  - [x] Connect to `postgres` (or `template1` when dropping `postgres`).
  - [x] Execute `DROP DATABASE IF EXISTS`.
  - [x] Add `force_drop_database` that terminates active backends.
- [x] SQLite `drop_database`:
  - [x] Delete the file and recreate an empty connection.
- [x] Add `DatabaseAdmin` tests for create/drop/exists on both dialects.
- [x] Add `crates/midas-cli/src/commands/db_lifecycle.rs` with `db create` and
      `db drop` using `DatabaseAdmin`.
- [x] Implement `db create --from-migrations <dir>`:
  - [x] Create the database if absent.
  - [x] Apply all migrations from the directory.
- [x] Add tests for `db create --from-migrations` on Postgres and SQLite.

## Acceptance criteria

- AC-1.1 SHA-384 checksum fixtures match SQLx for the same SQL bytes.
- AC-1.2 Blank lines, dollar-quoted bodies, and trailing newlines survive parsing
      byte-for-byte in `up`/`down`.
- AC-1.3 The filename table tests pass, including SQLx-style versions and reversible
      suffixes.
- AC-1.4 Metadata v2 upgrade preserves all applied versions and adds the new columns.
- AC-1.5 Two concurrent `run` processes apply each migration exactly once.
- AC-1.6 A failed migration leaves a dirty row; `resolve --applied` and
      `resolve --rolled-back` both recover correctly.
- AC-1.7 Multi-statement migrations pass on Postgres and SQLite.
- AC-1.8 `--dry-run` executes no SQL (assert database state unchanged).
- AC-1.9 The embedded `migrate!` fixture compiles and applies migrations.
- AC-1.10 No artificial sleeps remain; no implicit SQLite database URL remains.
- AC-1.11 Legacy rows with all-zero checksums are skipped during validation and
      `migrate repair` populates their real checksums.

---

# Phase 2 — SQLx Interop

## Goals and overview

Make Midas adoptable by SQLx users without changing queries. This phase consumes
Phase 1's migration model and metadata. It is file- and metadata-based; no SQLx
production dependency is added.

Roadmap reference: WS4, M2; audit section 9.7.

## Rules

- Target SQLx `0.9.x` and pin the version in conformance fixtures.
- Do not add SQLx to `midas` production dependencies.
- Export must be byte-compatible: `<version>_<description>.up.sql` and `.down.sql`,
  `-- no-transaction` first, SHA-384 checksums.
- Import must not rewrite SQL content; only split or wrap it into Midas format.
- Adoption must never re-run migrations already recorded in `_sqlx_migrations`.
- `cargo sqlx prepare` tests run in CI with a real database.
- `sqlx.toml` is read when present; unsupported fields are ignored with a warning.

## Work items

### 2.1 Migration import/export

- [x] Add `crates/midas/src/sqlx/mod.rs`, `import.rs`, `export.rs`.
- [x] Implement `export_sqlx(migrations, out_dir)`:
  - [x] Write `<version>_<description>.up.sql` for every migration.
  - [x] Write `<version>_<description>.down.sql` when `down` exists.
  - [x] Preserve the exact `up`/`down` strings.
  - [x] Prepend `-- no-transaction\n` when `no_tx` is true.
  - [x] Reject descriptions that cannot be represented in a filename.
- [x] Implement `import_sqlx(dir) -> Vec<Migration>`:
  - [x] Parse `<version>_<description>.sql` as one-way.
  - [x] Parse `<version>_<description>.up.sql` and `.down.sql` as reversible.
  - [x] Detect `-- no-transaction`.
  - [x] Compute SHA-384 over imported SQL.
- [x] Add round-trip tests:
  - [x] Export then import yields identical `up`, `down`, `no_tx`, and checksums.
  - [x] Define round-trip equality on exported SQLx files, where `no_tx` is always
        the first line; do not compare against the original Midas marker placement.
  - [x] Export a reversible migration and assert both files exist.
  - [x] Import a one-way migration and assert `down = None`.
- [x] Add a CI step that installs `sqlx-cli` and runs:
  - [x] `sqlx migrate info --source <exported-dir>`
  - [x] `sqlx migrate run --source <exported-dir>`

### 2.2 Adopt `_sqlx_migrations`

- [x] Implement `midas migrate baseline --from sqlx`:
  - [x] Read `_sqlx_migrations` (`version`, `description`, `success`, `checksum`).
  - [x] Match versions to local migration files.
  - [x] Insert matching rows into the configured Midas metadata table.
  - [x] Fail if a local file is missing for an applied version.
- [x] Implement `midas migrate adopt --table _sqlx_migrations`:
  - [x] Set `metadata_schema = None` and `metadata_table = "_sqlx_migrations"`.
  - [x] Verify the table has SQLx's columns.
  - [x] Do not alter the SQLx-managed table. Detect whether `down_checksum` exists.
  - [x] If `down_checksum` is absent, skip DOWN checksum storage and validate DOWN
        from the migration file on revert.
  - [x] Refuse to adopt if `success = false` rows exist.
- [x] Implement `sqlx.toml` reading using SQLx's kebab-case keys:
  - [x] Read `[migrate] table-name`, `create-schemas`, `migrations-dir`,
        `ignored-chars`, and `unrecognized-sql-files`.
  - [x] Read `[migrate.defaults] migration-type` and `migration-versioning` for
        import/add defaults.
  - [x] Add tests with a fixture `sqlx.toml`.
- [x] Add integration tests:
  - [x] A database with SQLx-applied migrations is baselined without re-running SQL.
  - [x] A dirty `_sqlx_migrations` row causes adoption to fail with a clear error.
  - [x] A custom table name from `sqlx.toml` is honored.

### 2.3 Schema-only database for `cargo sqlx prepare`

- [x] Use Phase 1's `midas db create --from-migrations <dir>` in the SQLx prepare
      workflow:
  - [x] Create the database if absent.
  - [x] Apply all migrations in the directory.
  - [x] Do not create SQLx metadata; Midas metadata is allowed.
- [x] Defer `db create --from-schema` to Phase 5, because it needs the DSL.
- [x] Add a test that `db create --from-migrations` followed by
      `cargo sqlx prepare` works without a DSL file.
- [x] Add a CI fixture `crates/midas/tests/fixtures/sqlx-prepare/`:
  - [x] `Cargo.toml` with `sqlx 0.9` features `runtime-tokio`, `postgres`,
        `macros`, `migrate`.
  - [x] `src/main.rs` with `sqlx::query!` and `query_as!` calls.
  - [x] `.env` with `DATABASE_URL`.
- [x] Add CI steps:
  - [x] `midas db create --from-migrations <dir>`.
  - [x] `cargo sqlx prepare --check --workspace`.
  - [x] `SQLX_OFFLINE=true cargo check`.
- [x] Add tests for `--workspace`, `--all-targets --all-features`, and queries inside
      `#[cfg(test)]`.

### 2.4 Conformance and compatibility

- [x] Add a `sqlx-conformance` CI job with a Postgres service.
- [x] Verify `execution_time` is stored in nanoseconds.
- [x] Verify `success = false` is treated as dirty.
- [x] Verify `ignore_missing` behavior when a local migration is removed.
- [x] Verify `--no-lock` behavior against CockroachDB-like settings.
- [x] Verify `create-schemas` places the metadata table in the requested schema.
- [x] Add a `midas doctor --sqlx` check that detects `_sqlx_migrations` and prints
      the recommended next command.

## Acceptance criteria

- AC-2.1 `midas migrate export --format sqlx` output passes `sqlx migrate info` and
      `sqlx migrate run`.
- AC-2.2 Import then export is byte-identical for UP/DOWN content and checksums.
- AC-2.3 Baseline from `_sqlx_migrations` never re-runs applied SQL.
- AC-2.4 `midas migrate adopt --table _sqlx_migrations` works with SQLx 0.9.
- AC-2.5 `cargo sqlx prepare --check` passes against a database created with
      `midas db create --from-migrations`.
- AC-2.6 `SQLX_OFFLINE=true cargo check` passes in the fixture crate.
- AC-2.7 `sqlx.toml` `table-name`, `create-schemas`, `ignored-chars`, and
      `migrations-dir` are honored.
- AC-2.8 CI runs the conformance job against Postgres.
- AC-2.9 Adoption does not alter `_sqlx_migrations`; a missing `down_checksum`
      degrades gracefully and DOWN is validated from the file on revert.

---

# Phase 3 — Schema DSL Core

## Goals and overview

Implement the TOML schema language from `docs/dsl.md`: AST, IR, type parser,
validation, deterministic naming, multi-file merge, and a Postgres create-from-empty
emitter. This phase produces SQL and diagnostics but does not diff yet.

Roadmap reference: WS3, M3; audit section 9.6.

## Rules

- TOML is the only authoring format. Do not add Lua, Starlark, YAML, or JSON.
- Unknown fields are errors via `#[serde(deny_unknown_fields)]`.
- Always double-quote identifiers in emitted SQL.
- Expressions are trusted developer input; reject semicolons outside function bodies
  and `[[raw]]` blocks.
- The IR is dialect-neutral and fully resolved; no `toml::Value` leaks into it.
- Object order is preserved where semantically meaningful: columns, enum values,
  index columns, partitions.
- The emitter is deterministic: identical input produces identical bytes.
- Unsupported Postgres features belong in `[[raw]]`, not in ad-hoc fields.

## Work items

### 3.1 AST and parser

- [x] Add `crates/midas/src/schema/ast.rs`.
  - [x] Define serde structs for top-level `version`, `project`, `schema`,
        `extension`, `enum`, `domain`, `composite`, `range`, `collation`,
        `sequence`, `table`, `view`, `function`, `procedure`, `trigger`,
        `policy`, `role`, `grant`, `default_privilege`, `publication`,
        `statistics`, `raw`, `ignore`.
  - [x] Add `#[serde(deny_unknown_fields)]` to every struct.
  - [x] Represent shorthand fields with untagged enums:
        `bool | Table`, `String | Table`, `String | Vec<String>`.
- [x] Add `crates/midas/src/schema/parse.rs`.
  - [x] `parse_file(path) -> Result<ast::File>`.
  - [x] `parse_dir(path) -> Result<ast::File>` merging `*.toml` in filename order.
  - [x] Reject duplicate object names and duplicate top-level keys.
  - [x] Report semantic errors with file path and TOML span.
- [x] Add parser tests:
  - [x] Full `docs/dsl.md` example parses.
  - [x] Unknown field error includes the field name and line.
  - [x] Duplicate table error includes both files.
  - [x] Directory merge preserves column order.

### 3.2 IR and type parser

- [x] Add `crates/midas/src/schema/ir.rs`.
  - [x] Define resolved types: `Schema`, `Table`, `Column`, `Constraint`, `Index`,
        `Enum`, `Domain`, `Composite`, `Range`, `Sequence`, `View`, `Function`,
        `Trigger`, `Policy`, `Role`, `Grant`, `Raw`.
  - [x] Use `IndexMap` for ordered collections.
  - [x] Define `QualifiedName { schema: Option<String>, name: String }`.
- [x] Add `crates/midas/src/schema/types.rs`.
  - [x] Parse the type grammar from `docs/dsl.md`.
  - [x] Normalize aliases (`int` -> `integer`, `bool` -> `boolean`,
        `timestamptz` -> `timestamp with time zone`).
  - [x] Preserve precision and scale.
  - [x] Support arrays and schema-qualified custom types.
  - [x] Add table-driven tests for every built-in type and common aliases.
- [x] Add `crates/midas/src/schema/expr.rs`.
  - [x] Wrap SQL expressions in `SqlExpr(String)`.
  - [x] Reject semicolons except when `allow_statement = true`.
  - [x] Add tests for rejecting `drop table x;` in `default`.
- [x] Add `crates/midas/src/schema/validate.rs`.
  - [x] Check duplicate names, FK targets, PK/unique existence, type references,
        index columns, enum values, partition bounds, identifier length.
  - [x] Add tests for each validation rule.
- [x] Add `crates/midas/src/schema/naming.rs`.
  - [x] Implement deterministic names for PK, unique, FK, check, index, sequence.
  - [x] Implement 63-byte truncation with an 8-character hash suffix.
  - [x] Add snapshot tests for long names and collisions.

### 3.3 Postgres emitter

- [x] Add `crates/midas/src/schema/emit/mod.rs` and `emit/postgres.rs`.
  - [x] Emit `create schema`, `create extension`, `create type ... as enum`,
        domains, composites, ranges, collations.
  - [x] Emit `create table` with columns, nullability, defaults, identity,
        generated columns, collation, storage, compression.
  - [x] Emit PK, unique, check, FK, exclusion constraints.
  - [x] Emit indexes with method, expressions, opclass, order, nulls, include,
        where, with, tablespace, concurrent.
  - [x] Emit comments.
  - [x] Emit `[[raw]]` blocks in `order` order.
- [x] Add snapshot tests:
  - [x] Table with identity, default, check, unique, FK.
  - [x] Partial expression GIN index.
  - [x] Enum + composite type + domain.
  - [x] Partitioned table with range/list/hash partitions.
- [x] Add a test that emitting the same IR twice produces identical bytes.

### 3.4 CLI commands

- [x] Add `crates/midas-cli/src/commands/schema.rs`.
  - [x] `schema validate <path>` with `--json`.
  - [x] `schema sql <path>` with `--output <file>` and `--dialect postgres`.
  - [x] `schema format <path>` writes canonical TOML to stdout or `--check` mode.
- [x] Add CLI tests:
  - [x] `schema validate` succeeds on the full example.
  - [x] `schema validate --json` emits a stable diagnostic shape.
  - [x] `schema sql` output matches the snapshot.
  - [x] `schema format --check` fails on non-canonical input.

### 3.5 JSON Schema and versioning

- [x] Add `schemars` to generate `schema.schema.json` from the AST.
  - [x] Add `schema json-schema` command.
  - [x] Add a test that validates the full example and all fixtures against it.
- [x] Enforce `version = 1`:
  - [x] Reject missing `version`.
  - [x] Reject unsupported versions with `Error::Unsupported`.
  - [x] Add tests for both.

### 3.6 Canonical formatter

- [x] Implement a canonical AST writer:
  - [x] Stable key order per object kind.
  - [x] Stable array order.
  - [x] Two-space indentation.
  - [x] Trailing newline.
- [x] Add idempotence tests:
  - [x] `format(format(x)) == format(x)`.
  - [x] Parsing formatted output yields the same IR.

## Acceptance criteria

- AC-3.1 The full example in `docs/dsl.md` parses, validates, and emits SQL.
- AC-3.2 All snapshot tests for the Postgres emitter pass.
- AC-3.3 Malformed TOML and semantic errors include file path and line number.
- AC-3.4 Multi-file schema directories merge deterministically and reject duplicates.
- AC-3.5 `schema.schema.json` validates every fixture.
- AC-3.6 `schema format` is idempotent.
- AC-3.7 `schema validate --json` has a stable, snapshot-tested shape.
- AC-3.8 `schema sql` is byte-identical across repeated runs.

---

# Phase 4 — Diff Engine

## Goals and overview

Compute deterministic changes between two schema IRs and emit reversible `-- !UP` /
`-- !DOWN` migrations. This phase is offline: it diffs a previous schema snapshot
against the desired schema and does not require a live database.

Roadmap reference: WS3, M4; audit section 9.6.

## Rules

- Diff is desired-state vs previous-state, not live-database vs desired-state.
- A previous state is stored as `.midas/state.json` after each successful
  `migrate dev`.
- Explicit renames use `was` / `previous_name`; never infer renames heuristically.
- Unmanaged objects are never dropped.
- Destructive changes require `--accept-data-loss`.
- Plan order is fixed: schemas, extensions, types, sequences, tables, columns,
  constraints, indexes, views, functions, triggers, policies, grants, raw.
- Down migrations are the reverse of up changes, in reverse order.
- Do not emit `CASCADE` by default.
- Emit `USING` for type changes only when the DSL provides `using`; otherwise
  refuse the change.
- Enum value removal and other irreversible changes are marked irreversible and
  require `--accept-data-loss`.

## Work items

### 4.1 Change model and plan

- [x] Add `crates/midas/src/schema/diff.rs`.
  - [x] Define `pub enum Change` with create/drop/alter variants for every IR object.
  - [x] Add `phase: Phase`, `destructive: bool`, `irreversible: bool`,
        `lossy_down: bool`.
  - [x] Define `pub struct Plan { changes: Vec<Change> }`.
- [x] Add `crates/midas/src/schema/plan.rs`.
  - [x] Stable sort by phase and then by qualified name.
  - [x] Topologically order FK creation after tables and FK drops before tables.
  - [x] Add tests for ordering with cyclic FKs.
- [x] Add `Plan::summary() -> PlanSummary` for JSON output.
- [x] Add a test that `diff(schema, schema)` returns an empty plan.

### 4.2 Object diffing

- [x] Implement diffs for:
  - [x] Schemas, extensions, enums, domains, composites, ranges, collations.
  - [x] Sequences, tables, columns, PKs, unique/check/FK/exclusion constraints.
  - [x] Indexes, views, materialized views, functions, procedures, triggers,
        policies, roles, grants, default privileges, publications, statistics.
  - [x] Raw blocks (append/remove by name).
- [x] Implement rename detection:
  - [x] Table/column `was` fields.
  - [x] Refuse renames that conflict with an existing object.
- [x] Implement type-change diffs:
  - [x] `alter column ... type ... using ...` when `using` is provided.
  - [x] Refuse narrowing changes without `using`.
- [x] Implement enum changes:
  - [x] Add values with `alter type ... add value`.
  - [x] Mark removal as irreversible.
- [x] Add unit tests for each change kind and rename case.

### 4.3 SQL emission

- [x] Add `crates/midas/src/schema/emit/alter.rs`.
  - [x] Emit UP and DOWN for every change kind.
  - [x] Group `ALTER TABLE` statements per table.
  - [x] Use `if not exists` / `if exists` where Postgres supports it.
  - [x] Emit `NOT VALID` and separate `VALIDATE CONSTRAINT` when requested.
  - [x] Emit `CREATE INDEX CONCURRENTLY` and mark the migration
        `-- no-transaction`.
- [x] Add snapshot tests:
  - [x] Add/drop column.
  - [x] Add/drop table.
  - [x] Add/drop index.
  - [x] Add/drop FK, unique, check.
  - [x] Type change with `using`.
  - [x] Rename table and column.
  - [x] Enum add value and removal refusal.
- [x] Add an apply test on SQLite/Postgres:
  - [x] Apply UP then DOWN returns to the original schema.

### 4.4 State snapshots

- [x] Add `crates/midas/src/schema/state.rs`.
  - [x] Serialize/deserialize the IR to `.midas/state.json`.
  - [x] Include a `schema_hash` field.
  - [x] Refuse to diff if the snapshot is corrupt.
- [x] Add tests:
  - [x] Round-trip IR through JSON yields an empty diff.
  - [x] Corrupt state returns `Error::Schema`.

### 4.5 CLI commands

- [x] Add `crates/midas-cli/src/commands/migrate_dev.rs`.
  - [x] `migrate dev --name <name> --create-only`.
  - [x] `migrate diff --from <toml|state.json> --to <toml|state.json> --script`.
  - [x] `--accept-data-loss`, `--dry-run`, `--json`.
- [x] Implement `migrate dev`:
  - [x] Load `.midas/state.json` (empty schema if absent).
  - [x] Load and validate `schema.toml`.
  - [x] Diff.
  - [x] Refuse destructive changes without `--accept-data-loss`.
  - [x] Write a timestamped migration with `-- !UP` / `-- !DOWN`.
  - [x] Update `.midas/state.json`.
  - [x] Apply the migration unless `--create-only`.
- [x] Add CLI tests:
  - [x] First `migrate dev` creates a create-from-empty migration.
  - [x] Second `migrate dev` with no changes writes no file.
  - [x] Destructive change without the flag exits non-zero.
  - [x] `migrate diff --script` prints UP/DOWN to stdout.
  - [x] `--dry-run` writes no files and executes no SQL.

## Acceptance criteria

- AC-4.1 `diff(schema, schema)` is empty.
- AC-4.2 Add/drop table, column, constraint, and index snapshots match.
- AC-4.3 Rename via `was` emits `ALTER ... RENAME`, not drop/create.
- AC-4.4 Destructive changes fail without `--accept-data-loss`.
- AC-4.5 Applying UP then DOWN on SQLite and Postgres returns to the original schema.
- AC-4.6 `migrate dev --create-only` writes a valid `-- !UP` / `-- !DOWN` file.
- AC-4.7 Plan ordering is stable and handles cyclic foreign keys.
- AC-4.8 `.midas/state.json` round-trips and corrupt state is rejected.

---

# Phase 5 — Introspection & Shadow DB

## Goals and overview

Read an existing Postgres database into the schema IR, emit TOML with `db pull`, and
add shadow-database replay and drift detection to `migrate dev`. This phase turns the
schema layer into an adoption tool.

Roadmap reference: WS3, M5; audit section 9.6.

## Rules

- Introspect only schemas listed in `[managed].schemas`.
- Ignore `pg_catalog`, `information_schema`, `pg_toast`, `pg_temp_*`, and `midas`.
- Ignore extension-owned objects by default (`pg_depend.deptype = 'e'`), but include
  the extension itself.
- Use `pg_get_expr`, `pg_get_constraintdef`, `pg_get_indexdef`,
  `pg_get_viewdef`, `pg_get_functiondef`, and `pg_get_triggerdef` for canonical
  definitions.
- Expression normalization is conservative; report drift rather than silently
  accepting differences.
- `db pull` never overwrites an existing file without `--force`.
- Unsupported objects produce warnings and are not silently dropped.
- Shadow databases use unique names containing pid and an atomic counter.

## Work items

### 5.1 Postgres introspection queries

- [x] Add `crates/midas/src/schema/introspect/mod.rs` and `postgres.rs`.
- [x] Implement queries for:
  - [x] Schemas, extensions, collations.
  - [x] Enums, domains, composites, ranges.
  - [x] Tables, columns, identity, generated columns, collation, storage.
  - [x] PK, unique, check, FK, exclusion constraints.
  - [x] Indexes (method, expressions, opclass, order, nulls, include, where, with).
  - [x] Sequences and ownership.
  - [x] Views, materialized views, options.
  - [x] Functions, procedures, arguments, volatility, security, cost, rows, set.
  - [x] Triggers, including constraint triggers and transition tables.
  - [x] Policies and RLS flags.
  - [x] Roles, membership, grants, default privileges.
  - [x] Partitions and inheritance.
  - [x] Publications and extended statistics.
  - [x] Comments.
- [x] Add a test fixture database created by `docs/dsl.md`'s full example.
- [x] Add unit tests that each catalog query returns the expected IR nodes.

### 5.2 IR mapping and filtering

- [x] Map catalog rows to the IR.
- [x] Filter system schemas and extension-owned objects.
- [x] Apply `[[ignore]]` patterns.
- [x] Report unsupported objects as warnings with schema/name/type.
- [x] Add tests:
  - [x] Extension-owned tables are excluded.
  - [x] Ignored objects are excluded.
  - [x] Unsupported event triggers are reported.

### 5.3 `db pull`

- [x] Add `crates/midas-cli/src/commands/db_schema.rs`.
  - [x] `db pull --schema <name> --output <path> --force --include-raw`.
  - [x] `db push --accept-data-loss --force`.
  - [x] `db create --from-schema` (DSL-aware; extends Phase 1's lifecycle command).
  - [x] `db drop --force` (owned by Phase 1's lifecycle command).
- [x] Implement `db pull`:
  - [x] Introspect.
  - [x] Convert IR to `schema.toml` using the canonical formatter.
  - [x] Print a unified diff when the output file exists.
  - [x] Write only with `--force`.
- [x] Add a test that `db create --from-schema` followed by
      `cargo sqlx prepare --check` passes for a DSL-backed project.
- [x] Add CLI tests:
  - [x] `db pull` on the fixture writes a parseable TOML file.
  - [x] Second `db pull` without `--force` exits non-zero and leaves the file
        unchanged.
  - [x] `db pull --include-raw` emits unsupported event triggers as `[[raw]]`.

### 5.4 Shadow DB and drift

- [x] Add `crates/midas/src/schema/shadow.rs`.
  - [x] `ShadowDb::create(config) -> ShadowDb`.
  - [x] Replay all migrations from the migrations directory.
  - [x] Introspect the shadow database.
  - [x] Drop the shadow database on `Drop`.
- [x] Extend `migrate dev`:
  - [x] Create a shadow database.
  - [x] Replay migrations.
  - [x] Introspect the shadow schema.
  - [x] Compare with `.midas/state.json`; fail on drift unless `--force`.
  - [x] Diff desired vs shadow IR.
  - [x] Generate the migration.
  - [x] Apply to the development database unless `--create-only`.
- [x] Add integration tests:
  - [x] Drift detection catches an out-of-band column.
  - [x] `--force` bypasses drift.
  - [x] Shadow database is dropped after success and after failure.
  - [x] Two concurrent `migrate dev` runs use unique shadow names.

### 5.5 Round-trip proof

- [x] Add a test that:
  - [x] Creates a database from `schema.toml`.
  - [x] Runs `db pull`.
  - [x] Diffs the pulled schema against the original.
  - [x] Asserts an empty plan.
- [x] Add the same test for the full `docs/dsl.md` example.
- [x] Add a test that re-running `db pull` produces byte-identical TOML.

## Acceptance criteria

- AC-5.1 `db pull` on the fixture produces TOML that parses and validates.
- AC-5.2 DSL -> SQL -> apply -> introspect -> diff is empty.
- AC-5.3 Extension-owned objects are excluded by default.
- AC-5.4 Unsupported objects are reported and optionally emitted as `[[raw]]`.
- AC-5.5 Drift detection fails `migrate dev` without `--force`.
- AC-5.6 Shadow databases are always dropped, including on panic.
- AC-5.7 Two concurrent `migrate dev` runs do not collide.
- AC-5.8 Re-running `db pull` produces byte-identical output.

---

# Phase 6 — Codegen & Offline Metadata

## Goals and overview

Generate Rust types and SQLx derives from the schema IR, and provide an offline
metadata path so SQLx users can build without a live database. This phase depends on
Phase 3's IR only.

Roadmap reference: WS5, M6; audit section 9.7.

## Rules

- Generate code from the IR, never from a live database.
- Generated code must compile against SQLx 0.9.
- Nullable columns map to `Option<T>`.
- Arrays map to `Vec<T>`.
- Postgres enums map to Rust enums with `#[derive(sqlx::Type)]` and
  `#[sqlx(type_name = "...")]`.
- Domains map to newtypes with `#[sqlx(transparent)]`.
- Composite types are not supported by SQLx; skip them and emit a warning.
- Use `#[sqlx(rename = "...")]` when the Rust field name differs from the column.
- `.sqlx` metadata must match `cargo sqlx prepare` for the same queries and schema.
- Pin SQLx in conformance fixtures and test the exact version.

## Work items

### 6.1 Type mapping

- [x] Add `crates/midas/src/codegen/types.rs`.
  - [x] Map Postgres types to Rust:
        `bigint` -> `i64`, `integer` -> `i32`, `smallint` -> `i16`,
        `boolean` -> `bool`, `text`/`varchar` -> `String`, `bytea` -> `Vec<u8>`,
        `uuid` -> `uuid::Uuid`, `json`/`jsonb` -> `serde_json::Value`,
        `numeric` -> `rust_decimal::Decimal`, `timestamp*` -> `chrono::DateTime`,
        `date` -> `chrono::NaiveDate`, `time` -> `chrono::NaiveTime`.
  - [x] Map arrays to `Vec<T>`.
  - [x] Map nullable to `Option<T>`.
  - [x] Map enums and domains.
  - [x] Add table-driven tests for every mapping.
- [x] Add feature flags `codegen-uuid`, `codegen-chrono`, `codegen-json`,
      `codegen-decimal` for optional type dependencies.
- [x] Add a test that generated type aliases match the expected Rust types.

### 6.2 Rust emitter

- [x] Add `crates/midas/src/codegen/rust.rs`.
  - [x] Emit one struct per table with `#[derive(Debug, Clone, sqlx::FromRow)]`.
  - [x] Emit enums with `#[derive(sqlx::Type)]`.
  - [x] Emit newtypes with `#[sqlx(transparent)]`.
  - [x] Emit `#[sqlx(rename)]` and `#[sqlx(default)]` where needed.
  - [x] Emit `#[allow(dead_code)]` for unused fields.
  - [x] Format output with `prettyplease`.
- [x] Add `crates/midas-cli/src/commands/generate.rs`.
  - [x] `generate --sqlx --out <dir>`.
  - [x] `--dry-run` prints files to stdout.
- [x] Add a compile fixture crate:
  - [x] Depends on `sqlx` 0.9 with `postgres`, `runtime-tokio`, `macros`.
  - [x] Includes generated code.
  - [x] Runs `cargo check`.
- [x] Add tests:
  - [x] Generated structs compile.
  - [x] Deserializing rows from SQLite/Postgres works for nullable, array, enum,
        JSON, and UUID columns.

### 6.3 Offline metadata

- [x] Add `crates/midas/src/sqlx/offline.rs`.
  - [x] Scan Rust source with `syn` for `sqlx::query!`, `query_as!`,
        `query_scalar!`, and `query_unchecked!`.
  - [x] Extract the SQL string literal and bind parameters.
  - [x] Parse SQL with `sqlparser` and resolve tables/columns against the IR.
  - [x] Compute SQLx's query hash and write `.sqlx/query-<hash>.json`.
  - [x] Handle workspaces, feature flags, and queries inside tests.
- [x] Add `midas prepare` and `midas prepare --check`.
- [x] Add a conformance test:
  - [x] Run `cargo sqlx prepare` and `midas prepare` on the same fixture.
  - [x] Assert the `.sqlx` JSON files are semantically equal.
- [x] Add tests:
  - [x] `prepare --check` fails when a query changes.
  - [x] `prepare --check` passes when metadata is current.
  - [x] Unknown column produces a compile-time-style error with file/line.

### 6.4 Schema-only DB fallback

- [x] Keep the Phase 2 `db create --from-migrations` path as the default offline
      method.
- [x] Add a test that documents `cargo sqlx prepare` works against the Phase 2
      provisioned database.
- [x] Add a test that `midas prepare` produces the same result as
      `cargo sqlx prepare` for the fixture.

## Acceptance criteria

- AC-6.1 Generated code compiles against SQLx 0.9.
- AC-6.2 Nullable, array, enum, JSON, UUID, and numeric mappings are correct.
- AC-6.3 `FromRow` decoding works against SQLite and Postgres fixtures.
- AC-6.4 `.sqlx` metadata is semantically equal to `cargo sqlx prepare` output.
- AC-6.5 `midas prepare --check` detects stale metadata.
- AC-6.6 Composite types are skipped with a warning, not emitted as invalid code.
- AC-6.7 `--dry-run` prints all generated files and writes nothing.

---

# Phase 7 — Hardening, CI & Release Automation

## Goals and overview

Continuously add automated safety nets: database integration tests, concurrency
tests, fuzzing, feature/MSRV matrices, SQLx conformance, license/security checks,
cross-platform line-ending tests, and container/deb smoke tests. This phase can start
after Phase 0 and should grow with each feature.

Roadmap reference: WS6, M7; audit section 9.8.

## Rules

- CI must provision Postgres services or use Testcontainers, plus temp files for
  SQLite.
- Use unique database names containing pid and an atomic counter.
- Use `cargo test --quiet` in CI to keep logs focused.
- No fixed sleeps. Use bounded wait helpers with explicit assertions.
- Every spawned task in tests must be joined or cancelled.
- Feature matrix must cover `--no-default-features`, each driver, and
  `--all-features`.
- SQLx conformance runs on stable Rust because SQLx 0.9 may require a newer toolchain
  than Midas's MSRV.
- No release publishing or manual review tasks in this file.

## Work items

### 7.1 CI matrix and MSRV

- [x] Add an MSRV job using Rust `1.99`.
  - [x] Run `cargo check --workspace --all-features`.
  - [x] Run `cargo test --workspace --all-features --quiet`.
- [x] Add a feature matrix job:
  - [x] `--no-default-features`
  - [x] `--features postgres`
  - [x] `--features sqlite`
  - [x] `--features tls-native-tls`
  - [x] `--features tls-rustls`
  - [x] `--all-features`
- [x] Add a cross-build job for musl, aarch64, macOS, and Windows.
  - [x] Verify `openssl-vendored` builds for musl.
  - [x] Verify `tls-rustls` builds without a C toolchain.
- [x] Add `cargo fmt --all --check` and
      `cargo clippy --workspace --all-targets --all-features -- -D warnings`.

### 7.2 Database integration tests

- [x] Add Postgres service or Testcontainers job:
  - [x] Run migration apply/revert/resolve tests.
  - [x] Run metadata upgrade tests.
  - [x] Run shadow DB/drift tests.
  - [x] Run introspection round-trip tests.
- [x] Add SQLite job:
  - [x] Run apply/revert/checksum tests.
  - [x] Run multi-statement tests.
- [x] Add a test that checks every dialect reports unsupported DSL features with
      `Error::Unsupported`.

### 7.3 Concurrency and failure tests

- [x] Add a concurrency test that spawns two processes running `migrate run`.
  - [x] Assert each migration row appears once.
  - [x] Assert one process reports lock timeout when configured.
- [x] Add a failure test that kills the process during a migration.
  - [x] Assert the dirty row exists.
  - [x] Assert `resolve` works.
- [x] Add a test that a panic inside a migration releases the advisory lock.

### 7.4 Fuzzing and property tests

- [x] Add `cargo-fuzz` targets:
  - [x] `fuzz_migration_parser`
  - [x] `fuzz_dsl_parser`
  - [x] `fuzz_type_parser`
- [x] Add property tests:
  - [x] `format(parse(format(x))) == format(x)`.
  - [x] `diff(schema, schema).is_empty()`.
  - [x] `apply(up); apply(down)` returns to the original state for SQLite.
- [x] Add a CI smoke job that runs each fuzz target for 30 seconds.

### 7.5 Security and dependency checks

- [x] Add `cargo-deny` job.
  - [x] License allowlist.
  - [x] Banned crates (`openssl` in default features, `dotenv`).
  - [x] Unknown source denial.
- [x] Add `cargo-audit` job.
- [x] Add tests:
  - [x] `create` rejects path traversal.
  - [x] Error messages redact database passwords.
  - [x] `Config::redacted_database_url` redacts passwords in logs.
  - [x] A migration containing `;` in a scalar expression is rejected by the DSL
        validator.
  - [x] `[[raw]]` blocks are the only place multi-statement expressions are allowed.
- [x] Add a test that `grant all on schema midas to public` is not present in the
      generated metadata schema SQL.

### 7.6 Platform and packaging smoke tests

- [x] Add a Windows line-ending test:
  - [x] Check out a CRLF migration fixture.
  - [x] Assert the checksum equals the LF checksum.
- [x] Add a Docker smoke test:
  - [x] Build the container.
  - [x] Run `midas --version`.
  - [x] Run `midas status` against SQLite.
- [x] Add a distroless smoke test with SQLite.
- [x] Add a `.deb` package smoke test:
  - [x] Install in a container.
  - [x] Run `midas --version`.
- [x] Add an `install.sh` smoke test in a container.

## Acceptance criteria

- AC-7.1 CI passes on Linux, macOS, and Windows.
- AC-7.2 The MSRV 1.99 job passes.

- AC-7.3 The feature matrix passes for every listed combination.
- AC-7.4 Postgres and SQLite integration suites pass.
- AC-7.5 Concurrency tests prove migrations apply exactly once.
- AC-7.6 Fuzz targets run without crashes for 30 seconds each.
- AC-7.7 `cargo deny` and `cargo audit` pass.
- AC-7.8 Windows CRLF checksums match LF checksums.
- AC-7.9 Container, distroless, `.deb`, and `install.sh` smoke tests pass.
- AC-7.10 No secret appears in logs or error messages in the redaction tests.

---

# Phase 8 — Schema DSL & IR Stability

## Goals and overview

Turn the implicit DSL and IR behavior into explicit, tested contracts. Today the
TOML DSL enforces `version = 1`, the formatter and JSON Schema exist, and
`.midas/state.json` serializes the IR. What is missing is a written compatibility
policy, a state-format version, a frozen fixture set, and a clear boundary around
the public IR types.

IR stability in this phase means a **versioned serialized format with deterministic
round-trip behavior**. It does not promise a stable Rust API for
`midas_schema::schema::ir`; that module remains internal until after 1.0.

Contract by surface:

| Surface | Target |
| --- | --- |
| `schema.toml` v1 | Stable authoring contract. |
| Canonical TOML output | Stable, idempotent, LF, platform-independent. |
| `schemas/schema.schema.json` | Stable editor contract with `$id` and DSL version marker. |
| `.midas/state.json` | Versioned internal format with an upgrade path. |
| Serialized IR | Stable for a given `state_version`. |
| `midas_schema::schema::ir` Rust types | Internal; no public API guarantee. |
| `schema validate --json` | Stable diagnostic shape. |

Roadmap reference: `docs/roadmap.md` section 9.6. This phase closes the open
"DSL versioning and backward-compatibility policy" item.

## Rules

- `version = 1` is a compatibility boundary. Within v1, changes must be additive
  and optional: new fields use serde defaults; existing fields keep their meaning.
- A breaking syntax or semantic change requires `version = 2` with a documented
  upgrade path. Never silently change v1 meaning.
- The DSL `version` and the state `state_version` are independent. Do not overload
  one for the other.
- IR stability covers serialized shape and round-trip behavior, not Rust API shape.
- The canonical formatter must not silently discard comments. Either preserve them
  or fail with an actionable diagnostic before losing them.
- Canonical TOML and JSON Schema are contracts. Any change updates the committed
  artifacts, fixtures, and snapshots in the same change.
- Keep TOML as the only authoring format. Do not add YAML, JSON, Lua, Starlark, or
  runtime-computed schemas while stabilizing v1.
- Compatibility claims require a fixture or CI gate. Prose alone is not proof.

## Work items

### 8.1 Compatibility policy and documentation

- [x] Add `docs/stability.md` defining the contract for every schema-layer surface.
  - [x] Table of stable versus internal surfaces, including CLI JSON output and
        migration file format.
  - [x] Additive-change rule for v1: optional fields only, unknown fields remain
        errors, existing semantics do not move.
  - [x] `version = 2` trigger list and the required upgrade-guide structure.
  - [x] Deprecation policy for fields and CLI behavior, including the minimum
        warning window before removal.
  - [x] State format upgrade path: read old versions, reject newer versions, never
        silently rewrite an unsupported snapshot.
  - [x] Explicit statement that `midas_schema::schema::ir` is not a public API.
- [x] Update `docs/dsl.md` status from proposal to implemented, state the v1
      contract, and link the stability policy.
- [x] Update `docs/roadmap.md` section 9.6 to reference this phase and tick the
      versioning/policy items when complete.
- [x] Link the policy from `README.md` and `schemas/README.md`.

### 8.2 DSL v1 golden fixtures

- [x] Add `crates/midas-schema/tests/fixtures/dsl/v1/` with fixtures covering every
      top-level object kind and common shorthand forms.
- [x] Add a compatibility suite that loads each fixture and asserts:
  - [x] parse and validate succeed;
  - [x] `format(parse(x)) == format(x)` and a second format is byte-identical;
  - [x] `parse(format(x))` resolves to the same IR as `parse(x)`;
  - [x] `schema sql` emitted twice is byte-identical;
  - [x] JSON Schema validation succeeds.
- [x] Add negative compatibility tests:
  - [x] missing `version` is rejected;
  - [x] `version = 2` returns `Error::Unsupported`;
  - [x] unknown fields still fail with the field name and line;
  - [x] missing optional fields receive documented defaults.
- [x] Add a multi-file fixture proving deterministic merge order and duplicate
      rejection across files.
- [x] Add a fixture with comments proving the formatter comment policy.

### 8.3 State format version

- [x] Add `state_version: u32` and a `STATE_FORMAT_VERSION` constant to
      `crates/midas-schema/src/schema/state.rs`.
- [x] Serialize `state_version` in `.midas/state.json` without changing
      `schema_hash` semantics.
- [x] Treat a missing `state_version` as `1` so pre-stability snapshots still load.
- [x] Reject `state_version` newer than the binary supports with
      `Error::Unsupported` and an actionable message.
- [x] Keep corrupt JSON and hash mismatch checks fail-closed.
- [x] Add tests for:
  - [x] current-version round-trip;
  - [x] missing `state_version` legacy load;
  - [x] unsupported newer version rejection;
  - [x] hash mismatch rejection;
  - [x] state round-trip produces an empty diff.
- [x] Add a checked-in v1 state fixture and update `contrib/todo-app/.midas/state.json`
      to the versioned shape.
- [x] Document the state format and upgrade procedure in `docs/stability.md`.

### 8.4 IR boundary and serialized shape

- [x] Mark every exported IR struct and enum `#[non_exhaustive]` and add module
      documentation that the Rust API is internal.
- [x] Route CLI state needs through `schema` helpers instead of constructing IR
      structs directly, so `#[non_exhaustive]` is honest.
- [x] Add a test proving serialized IR round-trips and produces an empty diff.
- [x] Add a test proving serialized IR field order and map order are deterministic.
- [x] Add a test that an unknown IR field or missing required IR field fails with a
      schema error, not a panic or silent default.
- [x] If public IR remains reachable, add a `cargo semver-checks` gate; otherwise
      document that the IR is excluded from the semver surface.

### 8.5 Formatter and JSON Schema freeze

- [x] Decide and implement the formatter comment policy: preserve comments in the
      canonical writer, or reject formatting when comments would be dropped.
      Silent loss is not acceptable.
- [x] Freeze canonical key order per object kind and snapshot every fixture.
- [x] Freeze array order rules: preserve declaration order for columns, enum
      values, index columns, and partitions; sort only where the DSL defines a
      canonical set.
- [x] Assert LF line endings, two-space indentation, and exactly one trailing
      newline for every fixture.
- [x] Add `$id` and an `x-midas-dsl-version: 1` marker to the generated JSON Schema.
- [x] Add a deterministic-generation test: `schema json-schema` twice is
      byte-identical and matches `schemas/schema.schema.json`.
- [x] Validate every v1 fixture, `schemas/todo-app.toml`, and the demo schema
      against `schemas/schema.schema.json`.
- [x] Add `schema format --check` coverage for every fixture and published schema.

### 8.6 CI compatibility gate

- [x] Add a `schema-compat` CI job that runs the v1 fixture suite, state version
      tests, formatter snapshots, and JSON Schema validation.
- [x] Add a CI step that regenerates `schemas/schema.schema.json` and fails on drift.
- [x] Add a CI step that runs `midas schema validate --json` against every v1
      fixture and compares the JSON shape snapshot.
- [x] Add a CI step that runs `midas schema format --check` against every fixture
      and published schema.
- [x] Keep the gate in the default CI path so DSL changes cannot merge without it.

## Acceptance criteria

- AC-8.1 Every v1 DSL fixture parses, validates, formats idempotently, and emits
  byte-identical SQL across repeated runs.
- AC-8.2 `version = 2` is rejected with `Error::Unsupported`; missing `version` and
  unknown fields remain hard errors.
- AC-8.3 `.midas/state.json` carries `state_version`; legacy snapshots without it
  load as version 1; newer versions are rejected without rewriting the file.
- AC-8.4 Serialized IR round-trips deterministically and produces an empty diff;
  the Rust IR surface is documented as internal and protected with
  `#[non_exhaustive]`.
- AC-8.5 The formatter never loses comments silently and every v1 fixture has a
  stable canonical snapshot.
- AC-8.6 `schemas/schema.schema.json` carries `$id` and a DSL version marker,
  validates every v1 fixture, and is generated deterministically.
- AC-8.7 `docs/stability.md`, `docs/dsl.md`, `docs/roadmap.md`, `README.md`, and
  `schemas/README.md` describe the same stable/internal boundary.
- AC-8.8 The `schema-compat` CI job fails when fixtures, state format, formatter
  output, or published JSON Schema drift.

---

# Phase 9 — schema.midas Front-End

> Status: implemented. TOML remains canonical; `schema.midas` is an optional
> front-end gated by the parity suite.

## Goals and overview

Add an optional Prisma-like authoring file, `schema.midas`, that compiles into the
existing `ast::File` and IR. Parsing, validation, diffing, SQL emission, state,
codegen, and offline metadata must remain unchanged. There must never be a
second semantic model.

TOML remains the canonical format. `schema.midas` is an alternate front-end for
teams that prefer relation-style syntax. A project uses one authoring file, not
both.

Illustrative syntax, not a frozen grammar:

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
  closed
}

model User {
  id        BigInt   @id @identity
  publicId  String   @unique @type("varchar(90)") @map("public_id")
  email     String
  createdAt DateTime @default(now()) @map("created_at")
  orgId     BigInt   @references(Org.id, onDelete: cascade)

  @@schema("app")
  @@index([email], name: "users_email_idx")
  @@check("char_length(public_id) >= 3", name: "users_public_id_length")
}
```

Roadmap reference: `docs/roadmap.md` milestones (record an M8 front-end entry
when this phase starts); depends on the Phase 8 v1 contract.

## Rules

- TOML is canonical. `schema.midas` is optional and must lower to the same
  `ast::File` and IR. No feature may exist only in `.midas`.
- No implicit relations. `@references` is explicit; do not invent relation
  fields, pluralization, or magic column names.
- No runtime, macros, conditionals, imports, or computation. The syntax is static
  and declarative.
- SQL expressions remain strings with the same semicolon rules as TOML.
- One authoring source per project. `schema.midas` is never auto-mixed with
  `schema.toml` or directory mode.
- File name is `schema.midas`, not `.midas`, to avoid colliding with
  `.midas/state.json`.
- `.midas` directory mode is out of scope for the first release; one file only.
- Diagnostics use byte, line, and column spans. Errors name the file and show the
  offending token.
- The formatter preserves comments. Silent comment loss is not acceptable.
- Every parity claim requires a fixture pair or CI gate.

## Work items

### 9.1 Syntax contract and documentation

- [x] Add `docs/schema-midas.md` with the complete grammar and examples.
  - [x] Require a `version 1` directive at the top.
  - [x] Define `project`, `schema`, `extension`, `enum`, `model`, and the
        advanced blocks needed for full DSL parity.
  - [x] Define primitive types and aliases (`String`, `Int`, `BigInt`,
        `Boolean`, `DateTime`, `Decimal`, `Json`, `Uuid`, `Bytes`) and the
        exact `@type("...")` escape hatch.
  - [x] Define `?` nullability, `[]` arrays, and default literals.
  - [x] Define field attributes: `@id`, `@identity` (with `always`, `start`,
        `increment`, `min`, `max`, `cache`, `cycle` settings), `@unique` (with
        `nullsNotDistinct`, `notValid`), `@index` (with `method`, `include`,
        `where`, `with`, `tablespace`, `concurrent`, `order`, `nulls`, `opclass`,
        `collation`), `@default`, `@map`, `@type`, `@references` (with
        `onDelete`, `onUpdate`, `match`, `deferrable`, `initiallyDeferred`,
        `notValid`), `@check`, `@comment`, `@collation`, `@compression`,
        `@storage`, `@generated`, `@using`, `@was`.
  - [x] Define model attributes: `@@schema`, `@@map`, `@@primaryKey`, `@@index`,
        `@@unique` (with `nullsNotDistinct`, `notValid`, `noInherit`), `@@check`
        (with `notValid`, `noInherit`), `@@exclude` (elements with
        column/expression, operator, opclass, and `where`), `@@foreignKey` for
        composite keys (columns, `onDelete`, `onUpdate`, `match`, `deferrable`,
        `initiallyDeferred`, `notValid`), `@@partitionBy` plus a `@@partition`
        sub-block for bounds (`from`, `to`, `min`, `max`, `default`, `values`,
        `modulus`, `remainder`), `@@inherits`, `@@rowLevelSecurity`,
        `@@forceRowLevelSecurity`, `@@unlogged`, `@@replicaIdentity`,
        `@@tablespace`, `@@accessMethod`, `@@options`, `@@comment`, `@@was`.
  - [x] Define advanced blocks for views, domains, composites, ranges,
        collations, sequences, functions, procedures, triggers, policies, roles,
        grants, default privileges, publications, subscriptions, statistics,
        raw, and ignore.
  - [x] Enumerate every field of `ast::Table`, `ast::Column`, `ast::Constraint`,
        `ast::Index`, and `ast::Partition` in the grammar; a field without a
        `.midas` spelling is a parity failure, not a documentation note.
  - [x] Define `//` and `/* ... */` comments and string/SQL escaping.
  - [x] Document that TOML remains canonical and conversion is lossless at the IR
        level.
- [x] Add `.midas` examples to `schemas/` mirroring `schemas/todo-app.toml`
      and the v1 full fixture, and list them in `schemas/README.md`.

### 9.2 Lexer, CST, and parser

- [x] Add `crates/midas-schema/src/schema/midas/{lexer,cst,parser,lower,diag}.rs`.
- [x] Keep a lossless CST with tokens, comments, and spans; do not discard
      comments at parse time.
- [x] Implement recursive-descent parsing with precise file/line/column errors.
- [x] Reject duplicate fields, duplicate blocks, unknown attributes, and
      unterminated strings.
- [x] Enforce resource bounds: maximum file size, token count, and nesting depth.
- [x] Add unit tests for every grammar production and malformed input.
- [x] Add a fuzz target for the lexer and parser.

### 9.3 Lowering to AST and IR

- [x] Lower the CST directly to `ast::File`; never construct a second semantic
      tree or drive `ir` directly.
- [x] Resolve model/column names, `@@schema`, `@@map`, `@map`, and qualified
      references deterministically.
- [x] Map Prisma-like primitive names to canonical IR types and preserve arrays,
      precision, and nullability.
- [x] Reuse the existing `resolve` and `validate` stages for all semantic rules.
- [x] Add tests proving every `.midas` fixture produces the same IR as its TOML
      sibling.
- [x] Add tests for duplicate names, unknown targets, invalid attributes, and
      missing `version 1`.

### 9.4 Configuration and CLI selection

- [x] Implement the existing `[project].schema` setting; it is currently parsed
      but unused.
- [x] Select the parser from the selected file extension: `.toml` or `.midas`.
- [x] Apply precedence: `--schema` flag > `[project].schema` >
      `[project].schema_dir` > `schema.toml`. The `midas.toml` `[project]`
      block is the selection authority; the schema file's own `[project]`
      block only carries dialect and default-schema metadata.
- [x] If both default files exist and no source is selected, fail with an
      actionable error instead of guessing.
- [x] Make `schema validate`, `schema sql`, `schema format`, `generate`,
      `prepare`, `migrate dev`, `migrate diff`, `db push`, `db diff`, and
      `db create --from-schema` accept `.midas`.
- [x] Keep `schema json-schema` TOML-only; add a separate grammar reference for
      `.midas` if needed.
- [x] Keep `db pull` output as TOML-only in this phase; `--format midas` is a
      follow-up after the parity gate ships.
- [x] Add CLI tests for source selection, conflicting files, and every affected
      command.

### 9.5 Formatter and converter

- [x] Add a canonical `.midas` formatter with stable block/attribute order,
      two-space indentation, LF, and one trailing newline.
- [x] Preserve `//` and `/* ... */` comments through formatting.
- [x] Add `schema format --check` support for `.midas`.
- [x] Add `midas schema convert --from <toml|midas> --to <toml|midas>` for
      migration and parity proof.
- [x] Split `schema/write.rs` (currently at the 1,000-LOC limit) before any
      change `schema convert` needs in the TOML formatter.
- [x] Add tests for formatter idempotence, comment preservation, and conversion
      round-trip.

### 9.6 Parity fixtures and CI gate

- [x] Add `crates/midas-schema/tests/fixtures/parity/v1/` with TOML/MIDAS pairs
      covering every top-level object kind.
- [x] Add a kitchen-sink TOML fixture that exercises every field of every AST
      object kind; `schema convert` must lower it to `.midas`, and the lowered
      file must produce the same IR.
- [x] Assert for each pair:
  - [x] `ir(toml) == ir(midas)`;
  - [x] `create_sql(toml) == create_sql(midas)`;
  - [x] validation diagnostics are equivalent;
  - [x] formatting is idempotent;
  - [x] converting TOML -> MIDAS -> TOML produces the same IR.
- [x] Add a CI `midas-parity` job running the parity suite and both formatters.
- [x] Add a test that a feature present in TOML but missing in MIDAS fails the
      kitchen-sink conversion, not just a documentation warning.
- [x] Add a `fuzz_midas_parser` target to `fuzz/fuzz_targets/`, regenerate
      `fuzz/Cargo.lock`, and run it for 30 seconds in the existing `fuzz-smoke`
      CI job.

### 9.7 Rollout and stability

- [x] Update `docs/stability.md` with the `.midas` v1 syntax contract and the
      parity rule.
- [x] Record the front-end milestone in `docs/roadmap.md` so the phase map and
      milestones agree.
- [x] Add `schema.midas` examples to `contrib/` only after the parity gate passes.
- [x] Keep migration file format, state snapshots, and metadata unchanged.
- [x] Keep `schema.toml` as the default in existing projects; no forced migration.
- [x] Document that both syntaxes produce byte-identical SQL and the same state.

## Acceptance criteria

- AC-9.1 The full v1 fixture pair produces identical IR and byte-identical
  `schema sql` output.
- AC-9.2 Every top-level DSL object kind has a working `schema.midas` form with
  TOML/MIDAS parity tests.
- AC-9.3 Parser diagnostics include file, line, column, and offending token.
- AC-9.4 `.midas` formatting is idempotent, LF-only, and preserves comments.
- AC-9.5 A project cannot accidentally mix TOML and MIDAS sources; conflicting
  default files fail with an actionable error.
- AC-9.6 `schema validate`, `schema sql`, `schema format`, `generate`, `prepare`,
  `migrate dev`, `migrate diff`, `db push`, `db diff`, and
  `db create --from-schema` select the correct parser from the source path.
- AC-9.7 `schema convert` round-trips TOML -> MIDAS -> TOML with an empty diff.
- AC-9.8 The parity CI gate and fuzz target pass, and `docs/stability.md`
  documents the optional-front-end boundary.
- AC-9.9 The kitchen-sink fixture proves every AST field has a `.midas`
  spelling.
- AC-9.10 Parser resource bounds (file size, token count, nesting depth) are
  enforced and tested.

# Phase 10 — Seeding, Faker & Developer Setup

> Status: proposed; not started. Depends on the Phase 3 IR, Phase 5
> introspection, the Phase 8 stability contract, and Phase 9 source selection.
> The removed `faker`/`seed` stubs are not restored; this phase defines their
> replacement.

## Goals and overview

Add deterministic, schema-aware seed data and a one-command development
bootstrap. `midas setup` creates the configured database, applies migrations or
schema DDL, and seeds it. `midas faker` generates and applies seed data against
an existing database. Both consume `seed.toml`.

The generator is owned by Midas. Do not add the `faker` or `fake` crate. Use a
small deterministic PRNG, built-in data sets, and explicit provider specs so the
same project and seed produce the same rows on every machine. Postgres and
SQLite are fully supported and integration-tested. CockroachDB is best-effort
through the Postgres path with `--no-lock`; it has no dedicated Phase 10
integration service. MySQL remains out of scope.

`init` remains configuration scaffolding only. `setup` never creates or rewrites
`midas.toml`, `schema.toml`, `schema.midas`, or `migrations/`.

## Rules

- Seeds are data, not schema. `seed.toml` contains no DDL, expressions, or
  runtime code.
- `seed.toml` requires `version = 1` and `#[serde(deny_unknown_fields)]` on every
  struct. Unknown fields, duplicate tables, and unknown generators are hard
  errors with file, line, and column.
- Each `[[seed]]` entry has exactly one of `rows` or `count`. A table may appear
  only once in a file.
- Determinism is mandatory: the same seed, schema metadata, config, and starting
  database contents produce byte-identical rows and SQL. Never read the wall
  clock during generation. Never depend on hash-map iteration order. Derive
  per-table and per-column RNG streams from the master seed plus stable names.
- `now`, `past_datetime`, and `future_datetime` use a deterministic reference
  time from config, not the wall clock. Order existing-row samples by key and
  bound the sample size.
- Metadata comes from the schema IR or live introspection. Never hardcode table,
  column, key, or relationship knowledge.
- Generated columns are always omitted. Identity columns are omitted unless
  listed explicitly in `faker`. Database-default columns are omitted unless
  listed explicitly in `faker` or `fill_defaults = true` is set.
- Generated foreign-key values come only from rows generated in the same plan
  or rows that already exist in the target table. Never invent parent rows
  implicitly. Explicit `rows` may supply any value and the database validates
  it.
- When a seeded table is an FK target, its referenced PK/unique columns must be
  materialized before dependents. Override identity/default generated keys with
  explicit generated values (Postgres `OVERRIDING SYSTEM VALUE`); never rely on
  unknown database-generated IDs.
- After explicit identity/serial keys are inserted, synchronize the owning
  sequence to the largest inserted key so later application inserts cannot
  collide with seeded rows.
- A nullable foreign key may be NULL. A non-null foreign key with no seeded or
  existing target is an actionable error naming the table and constraint.
- Cycles are supported only when a nullable foreign key can break the cycle.
  Otherwise the plan fails with guidance to provide explicit `rows` or make a
  cycle foreign key nullable. Phase 10 does not defer constraints.
- Unique and primary-key constraints must be satisfied by the planner, not left
  to chance. Finite generators that run out of values must fail, not loop.
- CHECK constraints and domain constraints are not parsed by the seed engine.
  The database remains the final validator. Explicit `rows`, `faker` overrides,
  and generator parameters are the escape hatch; failures must name the table,
  constraint, batch, and row index.
- Seed only tables in `[managed].schemas`. Exclude system, metadata, and
  extension-owned tables. Empty `[managed].schemas` is an error with guidance.
  A table filter that names an unknown or unmanaged table is an error.
- Identifiers and literals go through the active `Dialect`. Escape all explicit
  seed values. Never interpolate values into SQL by hand.
- Diagnostics and summaries never print row values, only table, column,
  constraint, batch, and row indexes.
- Execution is transactional where the engine permits it. `--dry-run` creates no
  database, writes no file or state, and executes no data-modifying SQL;
  read-only introspection is allowed.
- Reset is destructive. It always requires `--reset --yes`, and it never uses
  `TRUNCATE` or `CASCADE` invisibly.
- `setup` and `faker` are development tools. They refuse production-looking
  environments unless `--allow-production` is passed.
- Bound generation: per-table row limit, total row limit, and a retry limit for
  uniqueness. Large runs require an explicit override.
- Keep every module below 1,000 LOC. Split generator providers, planners, and
  emitters before growing one file past the threshold.

## Command semantics

`midas faker`:

1. Resolve the database URL and seed file.
2. Build `SeedSchema` from live introspection of the target database.
3. Load, validate, and plan every selected seed entry.
4. Emit SQL, or execute reset plus batched inserts in a transaction.
5. Print a human or JSON summary including the resolved master seed.

Default mode appends. `--reset` requires `--yes` and clears only selected
managed tables. Unknown tables, unmanaged tables, and unresolvable non-null FKs
fail before any write.

`midas setup`:

1. Refuse production-looking environments unless `--allow-production` is set.
2. Create the configured database when absent, reusing `db create` behavior.
3. Apply the selected source. In `auto`, migrations win when both exist;
   explicit `migrations` ignores the schema source, and `schema` uses
   `db push` semantics and refuses destructive changes unless explicitly
   accepted.
4. After a successful Postgres setup apply, when the selected mode uses the
   schema source and state refresh is enabled, write `.midas/state.json` from
   the live schema so the next `migrate dev` diffs from the applied database
   instead of regenerating create-from-empty.
5. Resolve seed metadata from the updated database or the selected schema.
6. Skip seeding when a selected table already has rows unless `--reset` is set.
7. Print the created/applied/seeded/skipped summary.

`--dry-run` prints the actions and SQL without creating a database, writing
rows, or writing state. `--no-seed` stops after the schema phase.

## Concrete contract

- File and names:
  - Seed file: `seed.toml`, TOML only, `version = 1`, maximum size 1 MiB. Paths
    resolve against the current working directory, matching `migrations.dir`.
  - Config location: `[seed]` in `midas.toml`.
  - Table spelling: `schema.table`; unqualified names resolve against
    `[project].default_schema` (Postgres) or `main` (SQLite), and error when
    no default schema is configured.
  - Column and table keys in `seed.toml` are physical database names, not
    generated Rust names.
- Defaults:
  - master seed: `1`.
  - reference time: `2025-01-01T00:00:00Z`.
  - nullable generated-column NULL probability: `0.1`.
  - generated rows per table: `10_000`.
  - total generated rows: `100_000`.
  - insert batch size: `500`.
  - uniqueness retry budget: `100`.
  - existing-key sample bound: `100_000` rows ordered by key. Exceeding the bound
    is an error recommending `--reset`; it never silently skips collision
    checks.
- Provider contract:
  - `safe_email` uses the reserved `example.com` domain.
  - `uuid_v4` is generated from the seeded PRNG.
  - `uuid_v7` uses reference time plus a seeded millisecond offset.
  - `now` returns the configured reference time, never the wall clock.
  - Provider wordlists are English-only in v1; locale support is out of scope.
  - Arrays generate one to three elements unless configured otherwise.
  - Text defaults to 8-24 characters; bytea defaults to 16 bytes.
  - `int` defaults to 0..=1_000_000; `float` defaults to 0.0..=1_000.0.
  - `date`, `time`, and `timestamp` default to the reference time minus up to
    365 days.
  - `json` generates `{"id": <int>, "name": <word>, "active": <bool>}` with
    values from the column RNG stream.
- Explicit row encoding:
  - TOML strings for text, UUID, enum, inet/cidr/macaddr, XML, bit strings, and
    decimal.
  - RFC 3339 strings for date, time, and timestamp columns.
  - Hex strings for bytea columns.
  - Inline tables and arrays for JSON/JSONB columns.
  - TOML arrays for array columns.
  - TOML has no null: omitting a nullable column with no default inserts NULL;
    omitting a defaulted column uses the database default; omitting a non-null
    column without a default is an error.
  - Composite, range, `tsvector`, `tsquery`, `interval`, and unknown custom
    columns are unsupported in v1 and fail with an actionable type error.
- `fill_defaults = true` applies only to database-default columns that have no
  `faker` entry. Identity and generated columns remain omitted unless named
  explicitly in `faker`. `nulls` applies only to generated rows; explicit rows
  control nulls by omitting columns.
- Metadata resolution: `faker` is live-database only and always introspects
  the target. `setup` uses live introspection after applying; when
  `--dry-run` runs against an absent database it uses the resolved schema
  source and requires a self-contained plan.
- `setup --from auto` selects migrations when
  `migration::discover(config.migrations_dir)` returns at least one file,
  otherwise the resolved schema source, otherwise fails with guidance.
- `setup --dry-run` never creates a database. When the database is absent it
  requires a schema source and a self-contained seed plan (every non-null FK
  target is also seeded or nullable). Without a schema source it prints the
  create/migration actions and warns that seed SQL cannot be resolved offline.
- Reset SQL uses ordered `DELETE` statements in reverse FK order, not `TRUNCATE`.
  Postgres then restarts owned sequences using `pg_get_serial_sequence`; SQLite
  deletes matching `sqlite_sequence` rows. A selected table referenced by an
  unselected table is a preflight error listing the blocker.
- CockroachDB uses the Postgres path and is best-effort in v1.
  `GENERATED ALWAYS` identity override uses `OVERRIDING SYSTEM VALUE`; if the
  server rejects it, the planner reports a capability error instead of
  emitting invalid SQL. CockroachDB has no session advisory locks, so seeding
  it requires the existing `--no-lock` flag and errors otherwise. Document
  that no dedicated CockroachDB integration runs in this phase.
- Production guard: refuse when `MIDAS_ENV` or `APP_ENV` is case-insensitively
  `production`, `prod`, or `staging` unless `--allow-production` is passed.
  `--dry-run` is exempt. The guard is environment-based and cannot detect an
  unlabeled production database; document that limitation.
- JSON summary shape (snapshot-tested):
  `{command, seed, reference_time, dry_run, reset, rows, tables, skipped,
  warnings}`. `reset` and `skipped` are arrays of qualified table names; `rows`
  is the total inserted rows; each `tables` entry is
  `{table, mode, rows}` with `mode` either `rows` or `generated`. When
  `dry_run` is true, add a `sql` string containing the exact emitted SQL.
- Missing seed file: `faker` fails; `setup` warns and skips seeding.

## Work items

### 10.0 Shared foundations

- [ ] Add `serde_json` and `hex` from the existing workspace dependencies to
      `crates/midas`; add no `rand`, `faker`, or `fake` dependency.
- [ ] Add `pub mod seed;` to `crates/midas/src/lib.rs` and keep each seed module
      below 1,000 LOC.
- [ ] Add an `Error::Seed(String)` variant for seed parsing, planning, and
      execution failures. Map database driver failures through the existing
      `Error::Database` variant.
- [ ] Add a `SeedReader` capability trait in
      `crates/midas/src/seed/reader.rs` with `count_rows`, `select_keys`, and
      `select_unique_values` operations. Implement it for Postgres, SQLite, and
      `MemoryBackend`.
- [ ] Add an object-safe `SeedBackend: Backend + SeedReader` trait and a
      `seed::connect(config) -> Result<Box<dyn SeedBackend>>` factory that
      mirrors `sequel::connect` engine dispatch. Do not change the existing
      `Backend` trait, `sequel::connect`, or migration code. A no-driver build
      returns `Error::UnsupportedFeature`.
- [ ] Add unit tests for the reader contract, including key ordering, limits,
      quoted identifiers, and empty tables.

### 10.1 Seed file contract and diagnostics

Target grammar:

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
faker = {
  public_id = "uuid_v7",
  name = "company",
  email = "safe_email",
  created_at = { past_datetime = { days = 365 } },
}

[[seed]]
table = "public.users"
count = 100
fill_defaults = true
nulls = { bio = 0.25 }
faker = {
  email = "safe_email",
  name = "name",
  status = { enum = ["active", "invited"] },
  age = { int = { min = 18, max = 90 } },
  org_id = { references = "public.orgs.id" },
}
```

- [ ] Add `crates/midas/src/seed/config.rs`.
  - [ ] Define the `seed.toml` AST: `version`, `seed` entries, `rows`, `count`,
        `faker`, `fill_defaults`, and per-column `nulls`.
  - [ ] Parse generator specs from a string shorthand or a single-key inline
        table. Reject empty, multi-key, and unknown specs. Add `null`, `skip`,
        and `sequence` providers for forced NULL, database-default omission,
        and deterministic integer sequences.
  - [ ] Validate `version = 1`, one of `rows`/`count`, non-zero counts, duplicate
        table entries, duplicate row keys, unknown column names, explicit values
        on generated/unsupported columns, and row/column limits.
  - [ ] Report errors with file path, line, column, and the offending key.
  - [ ] Add `docs/seeding.md` documenting the grammar, provider catalogue,
        precedence, nullability, keys, relationships, determinism, reset
        semantics, defaults, JSON summary shape, and the live-only `faker`
        metadata rule.
- [ ] Add tests for every parse and validation error, including unknown fields,
      unknown generators, duplicate tables, both `rows` and `count`, and version
      mismatch.

### 10.2 Metadata model and adapters

- [ ] Add `crates/midas/src/seed/schema.rs`.
  - [ ] Define a dialect-neutral `SeedSchema`, `SeedTable`, `SeedColumn`,
        `SeedType`, `SeedUnique`, and `SeedForeignKey`.
  - [ ] Include table schema, physical name, column order, nullability, defaults,
        identity, generated flags, primary keys, unique constraints/groups, and
        foreign keys.
- [ ] Add `crates/midas-schema/src/seed.rs` converting the schema IR to
      `SeedSchema`.
  - [ ] Map built-in types, arrays, enums, and domains. Mark composite, range,
        `tsvector`, `tsquery`, `interval`, and unknown custom types as
        unsupported.
  - [ ] Preserve numeric precision/scale, varchar/char lengths, timezone flags,
        and the array marker. The IR models arrays as a single array flag, so v1
        generates one-dimensional arrays only.
  - [ ] Map PKs, unique constraints, unique indexes, and FK target columns.
        FK target columns must be a PK or unique group. Treat partial unique
        indexes as globally unique during generation; the database remains the
        final validator for explicit rows.
  - [ ] Reject seeding unsupported column types with an actionable error that
        names the table, column, and type.
  - [ ] Report unique expression indexes as warnings; they cannot be planned by
        column value and are left to database validation.
  - [ ] Exclude views, partitions (seed the parent only), system schemas, the
        migration metadata table, and extension-owned objects.
- [ ] Add a SQLite metadata adapter under `#[cfg(feature = "sqlite")]`.
  - [ ] Use `sqlite_master`, `pragma table_xinfo`, `pragma foreign_key_list`,
        `pragma index_list`, and `pragma index_info`.
  - [ ] Detect `INTEGER PRIMARY KEY`/`AUTOINCREMENT` and generated columns.
  - [ ] Map SQLite affinity to `SeedType`.
- [ ] Add tests for every mapped type, enum, domain, array, FK, composite key,
      self-reference, identity, generated column, default, and every unsupported
      type marker.

### 10.3 Deterministic generator engine

- [ ] Add `crates/midas/src/seed/rng.rs` with a small owned PRNG and stable
      hash-based stream derivation. Use FNV-1a for stable name hashing,
      SplitMix64 to derive per-table/per-column streams, and xoshiro256** for
      values. Do not add `rand` or `faker` solely for generation.
- [ ] Add `crates/midas/src/seed/value.rs` with typed generated values:
      null, bool, integer, float/decimal, text, bytes, json, timestamp/date/time,
      uuid, and array.
- [ ] Add a small RFC 3339 subset parser and formatter in
      `crates/midas/src/seed/time.rs`; support UTC `Z` timestamps with optional
      fractional seconds. Do not add `chrono` or `time`.
- [ ] Add `crates/midas/src/seed/generator/mod.rs` and
      `crates/midas/src/seed/generator/builtin.rs`.
  - [ ] Implement providers for at least: `uuid_v4`, `uuid_v7`, `sequence`,
        `first_name`, `last_name`, `name`, `username`, `email`, `safe_email`,
        `phone`, `company`, `job_title`, `country`, `country_code`, `city`,
        `address`, `postal_code`, `latitude`, `longitude`, `word`, `words`,
        `sentence`, `paragraph`, `slug`, `url`, `domain`, `ipv4`, `ipv6`,
        `macaddr`, `now`, `past_datetime`, `future_datetime`, `date`, `time`,
        `timestamp`, `bool`, `int`, `float`, `decimal`, `bytes`, `json`, `bit`,
        `enum`, `one_of`, `constant`, `null`, and `skip`.
  - [ ] Support structured specs: `{ int = { min, max } }`,
        `{ decimal = { precision, scale, min, max } }`,
        `{ sequence = { start, step } }`, `{ enum = [...] }`,
        `{ one_of = [...] }`, `{ constant = value }`, and
        `{ past_datetime = { days = N } }`.
  - [ ] Support nested array specs and element generators for array columns.
  - [ ] Reject a `references` spec that does not match an actual FK target in
        `SeedSchema`; no invented relations.
  - [ ] Add type/name heuristics as a fallback: FK columns reference parents,
        `*_id` integers, email/name/phone/address/slug/url/country columns use
        matching providers, timestamps use past datetimes, money/amount uses
        decimals, booleans use bool, JSON uses objects, bytea uses bytes.
  - [ ] Add a deterministic UUID implementation derived from the RNG, not from
        OS entropy or the `uuid` crate. `uuid_v7` uses the reference time plus a
        seeded millisecond offset, not the wall clock.
  - [ ] Make `now` return the deterministic reference time. `past_datetime` and
        `future_datetime` offset from it.
  - [ ] Implement nullability with a configurable null probability and per-column
        override. Never emit NULL for a non-null column.
- [ ] Add a uniqueness layer: provider capability, retry budget, sequence/suffix
      strategies, and hard errors when the domain is exhausted. Text suffixes
      use `-{n}`; numeric values use the next free integer. Text and varchar
      providers respect the column length; suffixing errors when there is no
      room left.
- [ ] Add table-driven tests for every provider, every structured spec, nulls,
      arrays, UUIDs, timestamps, and uniqueness.
- [ ] Add determinism tests: same seed and inputs match exactly; different seeds
      differ; column iteration order does not affect output.

### 10.4 Seed planner

- [ ] Add `crates/midas/src/seed/plan.rs`.
  - [ ] Validate config tables and columns against `SeedSchema`.
  - [ ] Apply `--table` filters and enforce known/managed tables. Unqualified
        filters resolve against the default schema or `main`.
  - [ ] Order tables topologically by FK dependencies, breaking ties by
        qualified table name; break a cycle through the lexicographically first
        nullable FK, otherwise report the cycle.
  - [ ] Plan explicit `rows` and generated `count` rows in one deterministic
        table order. `--rows N` overrides `count` for generated entries only and
        errors when no generated entry is selected.
  - [ ] Resolve generated FK values from generated parent rows first, then
        existing target rows in key order, then NULL when allowed. Bound the
        existing-row sample. Explicit row FK values are emitted as supplied.
  - [ ] Materialize referenced parent keys explicitly when the parent is seeded,
        including identity/default-generated PK or unique columns. Record the
        chosen key tuple for every generated parent row.
  - [ ] When appending, load existing PK/unique values for selected tables and
        avoid collisions. Check explicit rows against each other and existing
        values before execution; finite generators that exhaust the remaining
        domain fail before execution.
  - [ ] Handle composite foreign keys, nullable keys, and multiple FKs to the
        same target. A nullable self-reference seeds the first row with NULL and
        later rows from earlier rows; a non-null self-reference requires an
        explicit root row or fails.
  - [ ] Omit generated columns always; omit identity and defaulted columns
        unless explicitly requested; generate every required non-default column.
  - [ ] Plan PK and unique values before insertion; handle `nulls not distinct`.
  - [ ] Enforce per-table and total row limits before generation begins.
  - [ ] For reset, preflight FK blockers: a selected table referenced by an
        unselected table fails with the referencing table and constraint named.
        Selected FK cycles fail unless every cycle FK uses `on delete set null`;
        report the cycle instead of emitting doomed deletes or relying on
        cascade side effects.
- [ ] Add tests for FK order, cycles, self-references, composite keys, missing
      parents, nullable parents, unique groups, filtered tables, and limits.

### 10.5 SQL emission and execution

- [ ] Add `crates/midas/src/seed/emit.rs`.
  - [ ] Emit batched multi-row `insert` statements with type-correct literals
        for Postgres/Cockroach and SQLite.
  - [ ] Emit `OVERRIDING SYSTEM VALUE` for explicit Postgres identity keys and
        the equivalent explicit-key form for SQLite.
  - [ ] Render typed literals unambiguously: UUID as `'...'::uuid`, JSON/JSONB
        as `'...'::json`/`'...'::jsonb`, arrays as `ARRAY[...]::<type>[]`, bytea
        as `decode('<hex>', 'hex')`, XML as `'...'::xml`, timestamps as
        `'...'::timestamptz`, dates as `'...'::date`, times as `'...'::time`,
        network types as
        `'...'::inet`/`'...'::cidr`/`'...'::macaddr`, bit strings as
        `'...'::bit(n)`, money as `'...'::money`, and decimal as
        `'...'::numeric(p,s)` when precision is known. SQLite uses plain literals, `X'<hex>'` blobs, and `0`/`1`
        booleans.
  - [ ] Quote identifiers and escape explicit values through `Dialect`.
  - [ ] Emit reset SQL as ordered `DELETE` statements in reverse FK order.
        Restart Postgres owned sequences through `pg_get_serial_sequence`; reset
        SQLite `sqlite_sequence` rows. Never emit `TRUNCATE` or `CASCADE`.
  - [ ] After explicit identity/serial inserts, set Postgres sequences with
        `setval` to the largest inserted key and update SQLite `sqlite_sequence`
        to the same maximum.
  - [ ] Emit plain inserts; conflicts surface as errors with table, batch, and
        row index context.
- [ ] Add `crates/midas/src/seed/run.rs`.
  - [ ] Acquire the existing backend advisory lock before reset or insert and
        release it on success, failure, or panic; honor the global `--no-lock`.
  - [ ] Execute reset, inserts, and commit/rollback with bounded batches inside
        one transaction per run.
  - [ ] Reuse `Executor`, `Dialect`, and `SeedReader` through `SeedBackend`; do
        not duplicate driver SQL.
  - [ ] Produce a JSON summary: seed, tables, rows, skipped, reset, warnings.
  - [ ] Ensure `--dry-run` returns SQL and summary without touching the DB.
- [ ] Add snapshot tests for Postgres and SQLite output.
- [ ] Add injection tests for quotes, semicolons, comments, Unicode, and control
      characters in explicit rows.
- [ ] Add a rollback test proving a failed batch leaves no partial seed rows.

### 10.6 CLI commands and configuration

- [ ] Add `crates/midas-cli/src/commands/faker.rs`.
  - [ ] Register `faker` with visible alias `seed`.
  - [ ] Support `--seed-file`, repeatable `--table`, `--rows`, `--seed`,
        `--reset`, `--dry-run`, `--json`, `--yes`, and `--allow-production`.
  - [ ] Default `--seed-file` to `[seed].file` or `seed.toml`.
  - [ ] Default to append mode. Reset requires `--reset --yes`.
  - [ ] Print the resolved master seed so runs can be reproduced. On `--json`
        failure, print `{"error":"<message>"}` before exiting non-zero.
- [ ] Add `crates/midas-cli/src/commands/setup.rs`.
  - [ ] Support `--schema`, `--seed-file`, `--from auto|migrations|schema`,
        `--no-seed`, `--state <path>`, `--no-state`, `--reset`, `--seed`,
        `--dry-run`, `--json`, `--yes`, `--accept-data-loss`, and
        `--allow-production`. Default `--from` to `auto`; reject
        `--state` combined with `--no-state` and reject `--state` with
        `--from migrations`. On `--json` failure, print
        `{"error":"<message>"}` before exiting non-zero.
  - [ ] Create the database when absent by extracting the existing `db create`
        helper into shared command code; do not shell out to `midas db create`.
        `--dry-run` reports the create action without connecting to an admin
        server or creating anything.
  - [ ] For `--from schema` and `--from auto` with migrations present, load and
        validate the resolved schema source when state refresh is enabled.
        Explicit `--from migrations` ignores the schema source and skips state
        refresh.
  - [ ] Apply migrations through the existing `Migrator` in-process. When no
        migrations exist and `--from auto` is selected, apply the schema DSL
        through the existing `db push` planning code in-process
        (create-from-empty when the database is new). When both exist,
        migrations win. Schema-source setup is Postgres-only; SQLite requires
        migrations and returns a clear unsupported-feature error otherwise.
  - [ ] Seed by default when a seed file exists. `--no-seed` skips. A missing
        seed file is a warning, not an error. `setup` skips the entire seed plan
        when any configured table already has rows unless `--reset` is passed.
  - [ ] After a successful Postgres setup apply, refresh `.midas/state.json`
        (or `--state`) from live introspection when the selected mode uses the
        schema source and state refresh is enabled. Never write state after a
        failed apply.
  - [ ] Refuse production-like `MIDAS_ENV`/`APP_ENV` unless
        `--allow-production` is passed. Reset always requires `--yes`.
- [ ] Add `SeedConfig` to `crates/midas/src/config.rs` and a `[seed]` table to
      `MidasConfig`: `file`, `seed`, `reference_time`, `null_probability`,
      `max_rows_per_table`, `max_total_rows`, and `batch_size`. All fields are
      optional with the defaults above; existing projects keep working and seeds
      never run implicitly. Validate `null_probability` as `0.0..=1.0`, limits as
      non-zero, and `reference_time` as the supported RFC 3339 subset. Store the
      probability internally as `u32` basis points so `Config` remains `Eq`.
- [ ] Register both commands in `commands/mod.rs` and the CLI help snapshot.
- [ ] Add `crates/midas/src/config.rs` tests for `[seed]` defaults, validation,
      precedence, and unknown-field rejection.
- [ ] Add `crates/midas-cli/tests/phase10.rs` covering help registration,
      missing database URL, missing seed file, invalid table filter, `--rows`
      without generated entries, production guard, dry-run, reset safety, and
      JSON summary shape.

### 10.7 Postgres and SQLite integration

- [ ] Add `crates/midas/tests/phase10_seed.rs` with pure unit and SQLite tests.
- [ ] Add SQLite integration tests using a temp database:
  - [ ] Apply migrations, generate seed data, and verify counts and FK links.
  - [ ] Run `setup` twice and prove no duplicate rows.
  - [ ] Run `setup --reset` and prove rows are replaced.
  - [ ] Cover nullable, array-like JSON, integer, real, blob, and timestamp
        columns.
- [ ] Add `crates/midas-schema/tests/fixtures/seed/v1/phase10.toml` with
      supported parent/child types, enums, domains, arrays, JSONB, UUID,
      numeric, and timestamptz columns.
- [ ] Add Postgres integration tests in the same file, gated by
      `MIDAS_TEST_POSTGRES_URL` and CI service or Testcontainers:
  - [ ] Create from the Phase 10 seed fixture, seed parent/child tables, and
        verify FK and unique constraints.
  - [ ] Prove the full DSL fixture's composite/range columns produce actionable
        unsupported-type errors.
  - [ ] Cover enums, domains, arrays, JSONB, UUID, numeric, timestamptz, and
        nullable FKs.
  - [ ] Run the same plan twice with the same seed and compare emitted SQL.
  - [ ] Verify a failing seed transaction leaves no rows behind.
- [ ] Add a test that a cycle without a nullable break fails with the involved
      tables and constraints in the error.
- [ ] Add a test that an unresolvable non-null FK fails before any insert is
      executed.

### 10.8 Documentation, examples, and CI

- [ ] Update `README.md` and `docs/README.md` command lists and remove the stale
      `setup`/`faker` roadmap checkbox.
- [ ] Replace the `docs/dsl.md` seeds proposal with a link to `docs/seeding.md`.
- [ ] Add the Phase 10 milestone to `docs/roadmap.md`.
- [ ] Add `seed.toml` examples to `contrib/todo-app` and
      `contrib/todo-app-sqlite`, including a `setup` walkthrough.
- [ ] Document that seed data is fake, non-production data, that deterministic
      seeds are reproducible but not secret, and that real credentials must
      never be committed in `seed.toml`.
- [ ] Update `docs/stability.md` with the `seed.toml` v1 surface and additive
      rules.
- [ ] Add `faker` and `fake` entries to the existing `[bans] deny` list in
      `deny.toml`; no documented exception is planned.
- [ ] Extend the existing `sqlite-integration` CI job with
      `--test phase10_seed`, and extend `postgres-integration` with the ignored
      Postgres Phase 10 tests. Do not add a duplicate database service.

## Acceptance criteria

- AC-10.1 `seed.toml` version 1 parses with strict unknown-field errors and
  diagnostics include file, line, column, and offending key.
- AC-10.2 The same seed, schema, config, and starting data produce byte-identical
  generated SQL across runs; a different seed changes values.
- AC-10.3 Every supported built-in type, enum, domain, array, and nullability
  mapping is covered by table-driven tests.
- AC-10.4 Generated columns are never inserted; identity and defaulted columns
  are omitted by default and can be explicitly overridden.
- AC-10.5 Foreign-key order, composite keys, self-references, nullable parents,
  and cycles produce correct rows or actionable errors before execution.
- AC-10.6 PK and unique constraints are satisfied or the run fails with a
  bounded, actionable uniqueness error.
- AC-10.7 `faker` supports filters, row overrides, reset, dry-run, JSON output,
  and the `seed` alias, and never writes during `--dry-run`.
- AC-10.8 `setup` creates the database when absent, applies the selected
  migration/schema source, seeds when configured, refreshes state when the
  selected mode uses the schema source, and is idempotent by default.
- AC-10.9 `setup --reset` clears selected managed tables in reverse FK order and
  reseeds without `CASCADE` by default, and explicit identity inserts leave
  owning sequences past the largest seeded key.
- AC-10.10 Postgres and SQLite integration suites prove counts, FK integrity,
  unique constraints, determinism, and rollback.
- AC-10.11 JSON summaries have a snapshot-tested shape and include the master
  seed, tables, rows, resets, and skipped tables.
- AC-10.12 Production-looking environments and unconfirmed destructive resets
  are refused by default.
- AC-10.13 Composite, range, `tsvector`, `tsquery`, `interval`, and unknown
  custom columns fail with actionable table/column/type errors.
- AC-10.14 README, docs, contrib examples, roadmap, stability policy, and CI
  gates are updated and green.

# Phase 11 — SQL Heredocs, CTE Sugar & Body Authoring

> Status: proposed; not started. Depends on the Phase 8 v1 stability contract
> and the Phase 9 `schema.midas` parser, formatter, converter, and parity gate.
> Pure authoring sugar: no IR, emitter, diff, state, or introspection change is
> allowed.

## Goals and overview

Improve how SQL bodies are authored in the DSL: view definitions, function and
procedure bodies, CTEs, checks, and raw blocks. Today they are strings with no
dedent, no editor highlighting, and CTEs have no first-class spelling. This
phase adds a fenced `sql` heredoc to `schema.midas`, a `with` CTE sugar for
views in both formats, and an optional `schema lint` that cross-checks body
SQL against the IR.

Midas still emits bodies without parsing internal SQL. The improvement is
authoring ergonomics and determinism, not a second semantic model. All sugar
lowers to existing AST values before the IR is built.

Roadmap reference: record an M9 authoring entry in `docs/roadmap.md` when this
phase starts; operates under the Phase 8 v1 additive rule.

## Rules

- The IR is unchanged. Heredocs lower to plain strings; `with` composes into
  the view definition at `resolve` time. Emitter, diff, `.midas/state.json`,
  and introspection code paths stay untouched.
- TOML remains canonical. The fence is a `.midas` spelling of an existing
  feature (a string value); the TOML spelling stays `'''...'''` verbatim.
- No feature exists only in `.midas`: the `with` sugar ships in both formats.
- Existing string values are never re-normalized. Emitted SQL bytes for existing
  schemas must not change; dedent applies only inside the new fence spelling.
- Fence normalization is deterministic: CRLF folds to LF, the closing fence
  column drives dedent bounded by the minimum content indentation, edge blank
  lines are dropped, interior blank lines are kept, per-line trailing
  whitespace is trimmed, and the value carries no trailing newline.
- Semicolon rules are unchanged and positional: scalar slots (`definition`, CTE
  entries, checks, defaults) reject `;`; `body`, procedures, and `[[raw]]`
  allow it.
- The formatter emits a heredoc if and only if the value contains a newline.
- Fence content counts toward the existing file-size and token-count bounds.
- CTE names must be unquoted-safe identifiers; a CTE named `recursive` is
  rejected because Postgres would consume it as the `WITH RECURSIVE` keyword.
- `schema lint` reports warnings only. It never fails a build on unknown
  references; Postgres remains the final judge of body SQL.

## Work items

### 11.0 Precondition splits

- [ ] Split `crates/midas-schema/src/schema/midas/format.rs` (994 LOC) before
      adding heredoc printing; extract value printing into a new module and
      keep both files under the 1,000-LOC threshold.
- [ ] Extract value parsing from
      `crates/midas-schema/src/schema/midas/parser/mod.rs` (880 LOC) into a
      `parser/values.rs` module before adding fence branches.
- [ ] Rerun the existing formatter, parser, and converter suites after both
      splits; no output bytes may change.

### 11.1 `sql` heredoc lexer

- [ ] Add a fence token to `crates/midas-schema/src/schema/midas/lexer.rs`:
      `sql` immediately followed by a backtick opens a fence; the fence closes
      at the first line whose trimmed content is exactly one backtick.
- [ ] Implement normalization exactly as the rules define it, in one function
      with its own unit tests.
- [ ] Reject unterminated fences with file, line, and column of the opening
      backtick.
- [ ] Count fence content bytes toward the existing resource bounds.
- [ ] Add lexer unit tests: unterminated fence, blank edge lines, CRLF input,
      backtick inside a content line, a fence nested in an inline map, and
      byte-identical values across repeated runs.

### 11.2 Heredoc in parser, formatter, and converter

- [ ] Accept the fence token in every value position that currently accepts a
      string: generic block values, `with` entries, checks, defaults, raw
      blocks, and model attributes.
- [ ] Teach the `.midas` formatter to print heredocs for values containing a
      newline, re-indenting content deterministically to the value position.
- [ ] Extend `schema format --check` and the converter: TOML-to-MIDAS emits
      heredocs for multi-line values; MIDAS-to-TOML emits verbatim literal
      strings.
- [ ] Add tests: format idempotence with fences, `--check` failure on
      non-canonical fences, and converter round-trips in both directions with
      an empty IR diff.

### 11.3 CTE sugar for views

- [ ] Add optional `with` (ordered map) and `recursive` (boolean) fields to the
      view AST node in `crates/midas-schema/src/schema/ast/routines.rs`, with
      serde defaults; cover plain and materialized views.
- [ ] Add the TOML spelling (`with = { monthly = "select ..." }`) and the
      `.midas` spelling (`with = { monthly = sql`...` }`) through the existing
      lower path.
- [ ] Compose at `resolve`: prefix the definition with
      `with [recursive] name as (body), ...` in insertion order, then build the
      same IR view node as today.
- [ ] Validate in `crates/midas-schema/src/schema/validate.rs`: duplicate CTE
      names rejected; `;` rejected inside CTE bodies; a definition that already
      starts with `with` plus a non-empty map is an error; `recursive = true`
      with an empty map is an error; CTE names must match
      `[a-zA-Z_][a-zA-Z0-9_]*` and must not be `recursive`.
- [ ] Regenerate `schema.schema.json`; the new properties are optional and
      additive under the v1 rule.
- [ ] Add tests for every validation rule, composition order, and
      materialized views.

### 11.4 Parity, determinism, and fuzz

- [ ] Add a parity fixture pair with a heredoc body and a CTE view;
      `ir(toml) == ir(midas)` and `create_sql(toml) == create_sql(midas)`.
- [ ] Extend the kitchen-sink fixture: every string-bearing field gets a
      heredoc case; conversion must lower and re-lower with an unchanged IR.
- [ ] Add a determinism test: parsing and emitting the same fixture twice
      produces byte-identical SQL.
- [ ] Add a semicolon matrix test: fences in scalar slots reject `;` with a
      span; fences in `body` and `[[raw]]` accept it.
- [ ] Extend `fuzz_midas_parser` corpora with fence inputs and rerun the
      30-second smoke job.
- [ ] Add examples: a CTE view to the `schemas/` fixtures listed in
      `schemas/README.md` and a heredoc body to the `.midas` fixture pair.

### 11.5 Optional `schema lint`

- [ ] Reuse the existing `sqlparser` dependency in `crates/midas-schema` (used
      by `offline/` today); no new dependency and no new feature flag.
- [ ] Add `schema lint <path>`: parse view definitions and CTE bodies with
      `sqlparser`, resolve table references against the IR, and print warnings
      with file, line, and column for unknown tables and columns.
- [ ] Warnings never change the exit status of schema validation; `schema
      lint` exits non-zero only when the schema itself fails to load.
- [ ] Add tests: unknown table warns, known table is silent, malformed body
      SQL warns with a parse note, and `--json` emits a stable warning shape.

### 11.6 Documentation, stability, and CI

- [ ] Extend `docs/schema-midas.md` with the fence grammar, the normalization
      spec, and the `with`/`recursive` spelling.
- [ ] Extend `docs/dsl.md` with the view `with` and `recursive` TOML fields.
- [ ] Update `docs/stability.md`: fences are an alternate spelling and `with`
      is an additive optional field under the v1 rule.
- [ ] Record the authoring milestone in `docs/roadmap.md` next to M8.
- [ ] Extend the parity CI job to run the new fixtures and both formatters.

## Acceptance criteria

- AC-11.1 A heredoc value lowers to the same IR as its string sibling and emits
  byte-identical SQL.
- AC-11.2 Fence normalization is deterministic and idempotent; repeated runs
  produce identical values and SQL bytes.
- AC-11.3 Existing string syntax emits unchanged bytes; no legacy schema's SQL
  output changes.
- AC-11.4 Semicolon rules are unchanged and positional, with spans in errors.
- AC-11.5 `with` sugar ships in TOML and `.midas`, composes deterministically
  at resolve, and leaves the IR, diff, state, and `db pull` unchanged.
- AC-11.6 `with` validation rejects duplicate names, semicolons, conflicting
  definitions, and the `recursive` CTE name with actionable errors.
- AC-11.7 Formatting is idempotent with fences and `schema convert` round-trips
  TOML -> MIDAS -> TOML with an empty IR diff.
- AC-11.8 The kitchen-sink fixture proves every string-bearing field has a
  heredoc spelling.
- AC-11.9 Fuzz corpora include fences and the smoke job stays green.
- AC-11.10 `schema lint` reports unknown references as warnings with file,
  line, and column, and never fails a valid schema.
- AC-11.11 Docs, stability policy, roadmap, parity CI, and `schema.schema.json`
  are updated and green.
