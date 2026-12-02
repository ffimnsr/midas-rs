# Schema DSL & IR Stability Policy

This document defines which schema-layer surfaces are stable and how they may
change. It is the contract behind `version = 1` in `schema.toml`.

## Surfaces

| Surface | Status | Promise |
| --- | --- | --- |
| `schema.toml` v1 syntax | Stable | Existing keys keep their meaning. New fields are optional. |
| `schema.midas` v1 syntax | Stable | Optional front-end; lowers to the same AST and IR as TOML. |
| TOML/MIDAS parity | Stable | Fixture pairs produce identical IR and byte-identical SQL. |
| Canonical TOML output | Stable | Deterministic, idempotent, LF, exactly one trailing newline. |
| JSON Schema (`schemas/schema.schema.json`) | Stable | Carries `$id` and `x-midas-dsl-version`. |
| `schema validate --json` shape | Stable | `valid`, `warnings`, `objects`, or `valid` + `error`. |
| Migration file format | Stable | `-- !UP` / `-- !DOWN`, versioned filenames. |
| `seed.toml` v1 syntax | Stable | Existing keys keep their meaning; unknown fields are hard errors. |
| Seed JSON summary shape | Stable | Snapshot-tested `command`, `seed`, `reference_time`, `dry_run`, `reset`, `rows`, `tables`, `skipped`, `warnings`, optional `sql`. |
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
- Adding an alternate spelling is allowed when it lowers to an existing AST node
  and produces the same IR. The canonical formatter may normalize the spelling.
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

TOML canonical formatting handles structure only. `schema format` rejects TOML
files containing comments instead of silently dropping them. `schema validate`
still accepts TOML comments because the parser ignores them.

`schema.midas` preserves `//` and `/* ... */` comments through formatting. The
writer rejects comments inside inline values rather than moving them silently.

Converting `.midas` to TOML drops comments; conversion is promised to be
lossless at the IR level only.

## schema.midas front-end

`schema.midas` is optional. TOML remains canonical and no project is forced to
migrate. The v1 syntax contract is [`docs/schema-midas.md`](schema-midas.md).

Enforced by the `midas-parity` CI job:

- every TOML/MIDAS fixture pair resolves to the same IR,
- both formats emit byte-identical `schema sql` output,
- validation diagnostics are equivalent,
- formatting and conversion round-trips are idempotent,
- a kitchen-sink fixture exercises every AST field,
- `fuzz_midas_parser` runs for 30 seconds.

A feature that exists in the TOML AST but has no `schema.midas` spelling fails
the kitchen-sink conversion gate, not just a documentation warning.

## Seed file contract

`seed.toml` carries its own `version = 1` and follows the same additive rule:

- Adding an optional field or provider is allowed. Provider names are part of
  the v1 catalogue in [`docs/seeding.md`](seeding.md); unknown names are hard
  errors.
- Removing or renaming a provider, changing its output domain, changing the
  default master seed or reference time, or changing SQL emission semantics
  requires a `version = 2` decision.
- Unknown fields, duplicate tables, and unknown generators fail with file, line,
  column, and key. Typos never pass silently.
- The generator is owned by Midas; adding `rand`, `faker`, or `fake` is not part
  of the v1 contract.
- Determinism is a compatibility guarantee: the same seed, config, metadata,
  and starting data produce byte-identical rows and SQL across releases within
  `version = 1`.

## `.midas` heredocs and CTE sugar

Phase 11 adds two authoring surfaces without changing the IR:

- `sql` heredocs are an alternate spelling of an existing string value. The
  TOML spelling stays `"""..."""` verbatim; existing strings are never
  re-normalized. Dedent, CRLF folding, and trailing-whitespace trimming apply
  only inside the new fence spelling.
- `with` and `recursive` on views are additive optional fields under the v1
  rule. They compose into `definition` at resolve time; emitter, diff, state,
  and introspection are unchanged. The TOML canonical writer may expand them
  into the composed definition.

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
