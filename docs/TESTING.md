# Testing

This repo is qualified by a Rust contract model plus an Atto fixture, per
the mandatory language policy in README.md: Rust and Atto are the only
implementation and testing languages, negative cases are required, skipped
cases never count as passing, and runs record exact revisions and outcomes.

## How to run

```bash
cargo test --all-targets
```

The CI contract workflow (`.github/workflows/contract.yml`) runs the same
command on every push and pull request.

## Rust contract model — `tests/model.rs`

A std-only model of the registry contract: versioned records, stale-write
rejection, exact lookup and tombstoned deregistration. Each rule carries
a positive and a negative case:

- `registrations_carry_a_version` — versions, not arrival order, decide.
- `stale_writes_are_rejected` — an older version loses.
- `lookups_are_exact` — one record or absence, never a near match.
- `deregistration_tombstones` — absence stays detectable.

Seeded tests use a deterministic LCG so a failure is replayable from the
same seed.

## Atto fixture — `atto/registry.atto` (executed)

The same rules expressed in Atto. `atto/run.atto` drives every contract
function in the fixture — one positive and one negative case per function —
each scoring a bit (1, 2, 4, … 128); the exported `main` returns the sum of
passing-case bits. `tests/atto.rs` compiles the fixture with the Atto
compiler (`atto-compiler-browser`, dev-dependency pinned to
`atto-lang/atto-source.rs` rev `a034f20bbf1821848e59a424dc2b8dbd0a371860`)
via `compile_with_imports` rooted at `atto/`, instantiates the result in
Wasmtime 29, and asserts the score.

Outcome: **passed** — score 255 (all 8 cases: 1+2+4+8+16+32+64+128), on
branch `cluster/fixture-exec`. Skipped cases never count as passing; this
run executes every case.

## Qualification areas

Derived from the README mission: service registration, versioned records
and lookup semantics. Covered today by the version and tombstone cases;
watch/notify semantics on top of the registry are tracked as an issue.