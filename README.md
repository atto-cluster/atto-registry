# atto-registry

**Status: proposed architecture, not verified implementation.**

## Mission and scope

Resolve logical services, actors, groups and capabilities independently of physical endpoints. Cache routes with node incarnation and ownership epoch; integrate Theatre activation and Ensemble routing. Test migration, stale routes and authorization.

## Mandatory implementation and testing language policy

**Only Rust and Atto (AttoLang) are approved for implementation or testing.** This applies to production code, prototypes, executable fixtures, test harnesses, integration tests, fuzzers, simulations, benchmarks and executable verification tooling. No other programming language is approved for these purposes. Documentation, declarative configuration and non-executable data are not programming-language exceptions. External technology references do not authorize other implementation or testing languages.

## Integration architecture

Part of [Atto Cluster](https://github.com/atto-cluster/atto-cluster). Reuse Proxy actors, Theatre, Ensemble and Director rather than creating parallel actor systems. Support brokerless, brokered and hybrid communication with a common typed wire protocol. Authenticate peers, authorize actor operations separately, bound resource consumption and preserve isolated actor memory independence. Atto Mini must not require cluster dependencies.

## Roadmap

1. Define versioned contracts and failure semantics.
2. Implement a minimal Rust or Atto reference component.
3. Integrate real multi-process and mixed-backend conformance tests in approved languages.
4. Qualify recovery, compatibility and performance.

## Verification

Record exact revisions, topology, test commands and outcomes. Include negative cases, deterministic replay where applicable and explicit unsupported cases. Skipped cases never count as passing. Build instructions will follow verified implementation.

## Related components

- [atto-cluster](https://github.com/atto-cluster/atto-cluster)
- [atto-wire](https://github.com/atto-cluster/atto-wire)
- [atto-transport](https://github.com/atto-cluster/atto-transport)
- [atto-discovery](https://github.com/atto-cluster/atto-discovery)
- [atto-consensus](https://github.com/atto-cluster/atto-consensus)
- [atto-broker](https://github.com/atto-cluster/atto-broker)
- [atto-messaging](https://github.com/atto-cluster/atto-messaging)
- [atto-gossip](https://github.com/atto-cluster/atto-gossip)
- [atto-streams](https://github.com/atto-cluster/atto-streams)
- [atto-replication](https://github.com/atto-cluster/atto-replication)

## Mandatory deployment portability: OCI optional

Atto Cluster must operate both with and without OCI containers. Native host processes on bare metal or virtual machines are a first-class deployment mode; OCI images and container runtimes are optional packaging and isolation integrations, not prerequisites. Kubernetes, Docker and containerd must not be required for cluster formation, Proxy messaging, discovery, consensus, storage or supervision. Use the same versioned protocols and logical identities in native, containerized and mixed clusters. Advertised endpoints, credentials, persistent state and resource limits must be explicit rather than inferred from container metadata. Native deployments must provide equivalent required security controls or fail closed when unavailable; container isolation alone is not sufficient. Qualification must include native-only, OCI-only and mixed-mode multi-process deployments, restart/rejoin and persistent-state recovery. Implementation and executable tests must use only Rust or Atto. These are mandatory design and acceptance requirements, not claims of existing support.

### Portable projection and hosted preflight

Use shard_route::shard_index_v1 for an already canonicalized 32-byte actor
digest. Invalid counts return -1. Never use a shard as an identity or a lease.
The no_std routing-core crate has no allocator or runtime dependencies.
Numeric demo IDs retain their original durable Layout mapping.

The hosted library::Profile checks canonical paths and transitive requirements
against the pinned inventory. Supply allocator capability only when a provider
is bound. Hosted stdio requires separate approval. This metadata check cannot
verify an arbitrary guest binary or replace compiler import and link checks.

Shared inputs are from atto-common-source 62e56dff9f4d93e5fc30b145763f19939f8624b7
(stdlib/core/shard_route.atto and contracts/library-layers-v1.json) and
atto-platform-conformance f8501202bcfceed94b35e0586b3ebc69dd5bc239
(contracts/atto-theatre-shard-index-v1-goldens.json). The tests compile the
shared Atto unit to Wasm, require zero host imports and check all 156 projections.
No native freestanding link or all-backend certification is implied.

### Hosted identity and multi-group routing

`keyed::ActorId::parse` requires an authenticated host-selected tenant,
registered namespace and actor type. It checks canonical OAID v1 bytes before
hashing. Keep these full bytes for lookup, equality and durable deduplication.
`keyed::Table` borrows a complete trusted placement map. The map length fixes
the shard count for that version. A location hint is advisory. A physical
receiver still needs to verify authorization and the current owner and
activation generation in the transaction that commits an effect.

The hosted path uses Unicode NFC validation and SHA-256. The allocation-free
routing-core crate is unchanged. Numeric demo IDs keep their existing layout.
The independent OAID vectors in tests/oaid-v1.json come from
atto-lang/atto-platform-conformance blob 5cfb77976bcd53f4bb14193c85db1a4d21052151,
as referenced by the shared shard goldens. Run `cargo test --test keyed`.

### Layer and capability admission

The hosted preflight now pins the 186-unit structural inventory and
`src/library-layers.mjs` policy from atto-common-source
`358fe4fd5771687cf6f0c8964a071518f3c2c153`. The earlier revision above remains the
portable shard fixture reference. Core can use only core. Alloc can also
use alloc. Std and actor each build on core and alloc and can use their
own layer. Neither may import the other. Actor-free profiles never load
the actor layer.

`Profile::admit` supplies only the configured allocator and stdio flags.
Use `admit_with` to grant the exact additional adapters declared by the
unit graph. A grant cannot override a layer boundary. The inventory is a
candidate manifest. It gives no guest execution or freestanding certification.
