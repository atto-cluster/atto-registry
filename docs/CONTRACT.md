# Registry contract

`src/lib.rs` is the implementation this repo's tests qualify. It models the
design constraints in README.md: a replica of externally committed ownership
with incarnation+epoch fencing, no local elections. The model is std-only; no
dependencies.

## What the component guarantees

- **Externally committed ownership.** A grant only takes effect when its epoch
  is strictly newer than the actor's last committed epoch. The registry never
  elects; it replays what the commit log decided.
- **Monotonic fencing epochs.** Per actor, epochs never regress: grants and
  revocations at an equal or older epoch are both refused. Revocation
  deliberately consumes a fresh epoch so a revoked actor cannot silently come
  back at the old fencing level.
- **Exact acceptance.** `accepts` succeeds only when the resolved route's
  `(node, incarnation, epoch)` triple matches exactly — a stale incarnation or
  a fenced epoch both fail even when the node matches.
- **Clock-observed expiry.** `resolve` treats a route as absent once `now >=
  until`; expiry is a view, not a deletion — the committed epoch survives and
  a newer-epoch re-grant still succeeds.
- **Zero sentinels.** Actor 0, epoch 0, node 0 and incarnation 0 are never
  committed; they are rejected rather than stored.

## Normative rules

- `grant(actor, route)` commits iff `route.node != 0`, `route.incarnation !=
  0` and `route.epoch` exceeds the actor's committed epoch.
- `revoke(actor, epoch)` commits iff `epoch` exceeds the actor's committed
  epoch; it stores no route.
- `resolve(actor, now)` returns the live route iff one is committed and `now <
  until`; otherwise `None`. Resolve never mutates fencing state.
- `accepts(...)` is `resolve` plus exact triple equality.

## Impl-v1 addition

`epoch_of(actor)` exposes the committed fencing epoch (`None` for actors never
committed, including the actor-0 sentinel). `tests/model.rs` tracks the same
value through a shadow model because it was previously private; the accessor
exists so callers can observe fencing state without replaying the log. The
model file is not modified.

## Invariants and failure modes

- A committed epoch per actor never decreases across any sequence of
  grants/revocations.
- An expired route is invisible to `resolve`/`accepts` but its epoch still
  fences later writes.
- Failure modes are `false`/`None`, not panics: every refusal is an ordinary
  outcome the caller handles.

## Test layers

- `tests/model.rs` — the normative rules above under exhaustive finite-domain
  replay (grant/revoke/resolve/accepts sequences) against a shadow model,
  plus directed negative cases. This file is the contract; it is not modified.
- `tests/impl.rs` — impl-v1 checks under the public API: `epoch_of()`
  verified against an independently tracked committed-epoch mirror over 40
  seeded runs of 50 operations each, plus directed accessor and expiry cases.
  Seeded tests use a deterministic LCG so failures replay from the seed.
- `atto/registry.atto` — the same rules expressed in Atto. Marked
  NOT_EXECUTED until a verified Atto backend exists; skipped cases never
  count as passing.
- `docs/TESTING.md` — how to run each layer and what it qualifies.

Run everything with `cargo test --all-targets`; the contract CI workflow
runs the same command.