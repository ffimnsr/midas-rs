# Schema DSL & IR Stability Policy

This document defines which schema-layer surfaces are stable and how they may
change. It is the contract behind `version = 1` in `schema.toml`.

## Surfaces

| Surface | Status | Promise |
| --- | --- | --- |
| `schema.toml` v1 syntax | Stable | Existing keys keep their meaning. New fields are optional. |
| Canonical TOML output | Stable | Deterministic, idempotent, LF, exactly one trailing newline. |
| JSON Schema (`schemas/schema.schema.json`) | Stable | Carries `$id` and `x-midas-dsl-version`. |
| `schema validate --json` shape | Stable | `valid`, `warnings`, `objects`, or `valid` + `error`. |
| Migration file format | Stable | `-- !UP` / `-- !DOWN`, versioned filenames. |
| `.midas/state.json` | Versioned internal | Readable by the same or newer binary within `state_version`. |
| Serialized IR for a `state_version` | Stable | Round-trips deterministically and diffs empty against itself. |
| `midas_schema::schema::ir` Rust types | Internal | No semver or API guarantee until after 1.0. |
| `midas_schema::schema::ast` Rust types | Internal | No semver or API guarantee until after 1.0. |
| Human-readable CLI output | Unstable | Shape may improve between releases. |

IR stability means the serialized shape. Rust callers must not depend on IR
structs, enum variants, field order, or constructibility. The IR types are
`#[non_exhaustive]` to make that boundary explicit. `cargo semver-checks` is not
run against `midas_schema::schema::ir`: the module is excluded from the crate's
compatibility surface by policy.

## v1 additive rule

Inside `version = 1`:

- Adding an optional field is allowed. It must have a serde default and must not
  change the meaning of existing schemas.
- Removing, renaming, or retyping a field is not allowed.
- Changing a default value, validation rule, canonical key order, or emitted SQL
  meaning requires a `version = 2` decision.
- Unknown fields remain hard errors. Typos must not silently pass.
- Existing syntax must keep parsing and resolving to the same IR.

## `version = 2`

Bump the DSL version when any of these happen:

- a required field is added;
- a field is removed or renamed;
- a field changes type or meaning;
- a default changes in a way that alters existing schemas;
- canonical formatter output changes incompatibly;
- emitted DDL semantics change for existing v1 input.

An upgrade guide must include:

1. Summary of the break.
2. Old and new syntax examples.
3. Before/after canonical formatting.
4. `midas migrate dev` impact and any destructive-change flags.
5. State handling: whether `.midas/state.json` converts, and how to roll back.
6. Tests or fixtures proving the old file fails with an actionable message.

`version = 2` files must fail on older binaries with `Error::Unsupported`, not
parse partially.

## Deprecation policy

- Deprecate before removing. Emit a warning from `schema validate` and
  `schema format` for at least one minor release.
- Never remove a v1 field in a patch release.
- Removal requires a DSL version bump and an upgrade guide.
- CLI flags follow the same rule: warn for one minor release before removal.

## State format

`.midas/state.json` carries a `state_version` independent of the DSL `version`.

- Missing `state_version` means `1` for snapshots written before this policy.
- The current binary reads `state_version = 1`.
- A newer `state_version` is rejected with `Error::Unsupported`.
- An unsupported snapshot is never rewritten or partially upgraded.
- A corrupt snapshot or hash mismatch fails closed with `Error::Schema`.
- `schema_hash` covers only the serialized schema, not `state_version`.
- Future versions add an explicit converter and keep old readers rejecting newer
  data rather than guessing.
- Snapshots written before expression defaults became distinguishable stored them
  as plain strings. They still load as version 1, but expression defaults cannot
  be recovered from those snapshots; regenerate state when that matters.

## Comments and formatting

The canonical formatter currently handles structure only. `schema format`
rejects files containing comments instead of silently dropping them. `schema
validate` still accepts comments because the parser ignores them.

If comment preservation is added later, it becomes part of the canonical output
contract and requires fixtures and snapshots.

## IR serialization

- The serialized IR is versioned by `state_version`.
- Expression defaults serialize as `{ "expr": "..." }` so they cannot be confused
  with string literals.
- Unknown IR fields and missing required fields fail deserialization.
- Serialization is deterministic: unchanged input produces identical bytes.
- IR types are `#[non_exhaustive]` and documented as internal.

## JSON Schema

`schemas/schema.schema.json` is generated from the AST and committed.

- `$id`: `https://github.com/ffimnsr/midas-rs/schemas/schema.schema.json`
- `x-midas-dsl-version`: `1`
- Generation is deterministic; CI fails when the committed file drifts.
- Every v1 fixture and published schema must validate against it.
