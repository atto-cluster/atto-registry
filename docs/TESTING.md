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

## Atto fixture — `atto/registry.atto`

The same rules expressed in Atto. Marked NOT_EXECUTED: the Atto backend
for this repo is not yet verified, so the fixture is a written contract,
not a passing test, until a backend runs it. Outcomes will be recorded
here with the exact revision.

## Qualification areas

Derived from the README mission: service registration, versioned records
and lookup semantics. Covered today by the version and tombstone cases;
watch/notify semantics on top of the registry are tracked as an issue.