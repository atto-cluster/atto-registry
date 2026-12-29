//! Impl-v1 checks for the public API promoted in `src/lib.rs`: the
//! `epoch_of()` accessor. `tests/model.rs` is the contract and is not
//! modified; these tests verify the accessor against an independently tracked
//! committed-epoch mirror, including under seeded operation traces.
use atto_registry::{Registry, Route};

fn route(node: u64, incarnation: u64, epoch: u64, until: u64) -> Route {
    Route { node, incarnation, epoch, until }
}

/// Deterministic LCG, same constants as `tests/model.rs`, so every run
/// replays the same operation sequences.
struct Lcg(u64);
impl Lcg {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        self.0 >> 33
    }
    fn pick(&mut self, n: u64) -> u64 {
        self.next() % n
    }
}

/// `epoch_of()` is `None` for unknown actors and for the zero sentinel; it
/// reports the committed epoch after a grant and follows revocations, which
/// consume a fresh epoch in the committed log.
#[test]
fn epoch_of_reports_committed_fencing_state() {
    let mut r = Registry::default();
    assert_eq!(r.epoch_of(1), None);
    assert_eq!(r.epoch_of(0), None); // actor 0 is never committed
    assert!(r.grant(7, route(1, 1, 5, 100)));
    assert_eq!(r.epoch_of(7), Some(5));
    // Stale and equal epochs are rejected, so the committed epoch stands.
    assert!(!r.grant(7, route(2, 1, 5, 100)));
    assert!(!r.grant(7, route(2, 1, 4, 100)));
    assert_eq!(r.epoch_of(7), Some(5));
    assert!(r.grant(7, route(2, 2, 6, 100)));
    assert_eq!(r.epoch_of(7), Some(6));
    // Revocation consumes a fresh epoch too.
    assert!(r.revoke(7, 7));
    assert_eq!(r.epoch_of(7), Some(7));
    assert!(!r.revoke(7, 7));
    assert_eq!(r.epoch_of(7), Some(7));
}

/// Seeded trace: after every operation across 40 runs of 50 operations, the
/// accessor agrees with an independently tracked committed-epoch mirror.
/// This is the accessor analogue of `tests/model.rs`'s shadow model.
#[test]
fn epoch_of_agrees_with_a_seeded_mirror() {
    let mut rng = Lcg(0x5eed);
    for run in 0..40u64 {
        let mut registry = Registry::default();
        // Mirror of the committed epoch per actor; 0 means "never committed",
        // matching `apply`'s `epoch >= 0` rejection of epoch 0.
        let mut mirror = [0u64; 4];
        for _ in 0..50 {
            let actor = 1 + rng.pick(3);
            let now = rng.pick(16);
            match rng.pick(4) {
                0 | 1 => {
                    let r = route(1 + rng.pick(3), 1 + rng.pick(3), 1 + rng.pick(6), now + rng.pick(8));
                    let expected = mirror[actor as usize] < r.epoch;
                    assert_eq!(registry.grant(actor, r), expected, "run {run} grant");
                    if expected {
                        mirror[actor as usize] = r.epoch;
                    }
                }
                2 => {
                    let epoch = 1 + rng.pick(6);
                    let expected = mirror[actor as usize] < epoch;
                    assert_eq!(registry.revoke(actor, epoch), expected, "run {run} revoke");
                    if expected {
                        mirror[actor as usize] = epoch;
                    }
                }
                _ => {
                    let _ = registry.resolve(actor, now);
                }
            }
            let expected = if mirror[actor as usize] == 0 { None } else { Some(mirror[actor as usize]) };
            assert_eq!(registry.epoch_of(actor), expected, "run {run} epoch_of");
            // Actor 0 is the zero sentinel and is never picked, so it stays
            // uncommitted for the whole run.
            assert_eq!(registry.epoch_of(0), None, "run {run} epoch_of(0)");
        }
    }
}

/// Expiry does not erase the committed epoch: a route can be expired by the
/// resolve clock while `epoch_of` still reports the fencing epoch, and a
/// re-grant at a newer epoch then succeeds.
#[test]
fn expired_routes_keep_their_committed_epoch() {
    let mut r = Registry::default();
    assert!(r.grant(2, route(1, 1, 3, 10)));
    assert_eq!(r.resolve(2, 9), Some(route(1, 1, 3, 10)));
    assert_eq!(r.resolve(2, 10), None); // expired by the clock
    assert_eq!(r.epoch_of(2), Some(3)); // fencing state is unaffected
    assert!(r.grant(2, route(2, 1, 4, 20))); // newer epoch still wins
    assert_eq!(r.epoch_of(2), Some(4));
}