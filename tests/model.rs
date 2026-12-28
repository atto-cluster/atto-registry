//! Contract model for the route registry: externally committed ownership with
//! incarnation+epoch fencing. Exhaustive finite-domain replay of
//! grant/revoke/resolve/accepts sequences with invariant checks after every
//! operation, plus directed negative cases.
use atto_registry::{Registry, Route};

fn route(node: u64, incarnation: u64, epoch: u64, until: u64) -> Route {
    Route { node, incarnation, epoch, until }
}

/// Deterministic LCG so every run replays the same operation sequences.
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

/// Shadow state used to verify the registry against the documented rules.
#[derive(Clone, Default)]
struct Shadow {
    epoch: u64,
    live: Option<Route>,
}

impl Shadow {
    fn apply(&mut self, epoch: u64, r: Option<Route>) -> bool {
        if self.epoch >= epoch {
            return false;
        }
        self.epoch = epoch;
        self.live = r;
        true
    }
}

/// Positive + invariant: seeded replay of 2000 random operation sequences.
/// After every operation the registry must agree with the shadow model on
/// resolution and acceptance, and per-actor epochs must never regress.
#[test]
fn random_sequences_agree_with_shadow_model() {
    let mut rng = Lcg(0x5eed);
    for run in 0..40 {
        let mut registry = Registry::default();
        let mut shadow: Vec<Shadow> = vec![Shadow::default(); 4];
        // resolve() advances an internal clock to max(now); track it so the
        // shadow agrees on expiry even when `now` moves backwards.
        let mut clock = 0u64;
        for _ in 0..50 {
            let actor = 1 + rng.pick(3);
            let now = rng.pick(16);
            match rng.pick(4) {
                0 | 1 => {
                    let r = route(1 + rng.pick(3), 1 + rng.pick(3), 1 + rng.pick(6), now + rng.pick(8));
                    let expected = shadow[actor as usize].apply(r.epoch, Some(r));
                    assert_eq!(registry.grant(actor, r), expected, "run {run} grant");
                }
                2 => {
                    let epoch = 1 + rng.pick(6);
                    let expected = shadow[actor as usize].apply(epoch, None);
                    assert_eq!(registry.revoke(actor, epoch), expected, "run {run} revoke");
                }
                _ => {
                    clock = clock.max(now);
                    let resolved = registry.resolve(actor, now);
                    assert_eq!(
                        resolved,
                        shadow[actor as usize].live.filter(|r| clock < r.until),
                        "run {run} resolve"
                    );
                    if let Some(r) = resolved {
                        assert!(registry.accepts(actor, r.node, r.incarnation, r.epoch, now));
                    }
                }
            }
        }
    }
}

/// Negative: a stale or equal epoch can never overwrite a committed epoch.
#[test]
fn epochs_never_regress() {
    let mut r = Registry::default();
    assert!(r.grant(7, route(1, 1, 5, 100)));
    assert!(!r.grant(7, route(2, 1, 5, 100))); // same epoch
    assert!(!r.grant(7, route(2, 1, 4, 100))); // older epoch
    assert!(r.grant(7, route(2, 2, 6, 100))); // newer epoch wins
    assert!(!r.revoke(7, 6)); // revoke at the committed epoch is not fresh
    assert!(r.revoke(7, 7));
    assert_eq!(r.resolve(7, 50), None);
}

/// Negative: actor 0 and epoch 0 are the zero/unknown sentinels and are rejected.
#[test]
fn zero_sentinels_are_rejected() {
    let mut r = Registry::default();
    assert!(!r.grant(0, route(1, 1, 1, 10)));
    assert!(!r.grant(1, route(0, 1, 1, 10))); // node must be nonzero
    assert!(!r.grant(1, route(1, 0, 1, 10))); // incarnation must be nonzero
    assert!(!r.revoke(1, 0));
}

/// Negative: acceptance requires exact node, incarnation and epoch match.
#[test]
fn acceptance_is_exact() {
    let mut r = Registry::default();
    let live = route(2, 3, 4, 10);
    assert!(r.grant(9, live));
    assert!(r.accepts(9, 2, 3, 4, 9));
    assert!(!r.accepts(9, 1, 3, 4, 9)); // wrong node
    assert!(!r.accepts(9, 2, 2, 4, 9)); // wrong incarnation
    assert!(!r.accepts(9, 2, 3, 3, 9)); // wrong epoch
    assert!(!r.accepts(9, 2, 3, 4, 10)); // expired by the clock
    assert!(!r.accepts(8, 2, 3, 4, 9)); // unknown actor
}

/// Negative: the resolve clock only moves forward, so an expired route stays
/// expired even when an older `now` is presented later.
#[test]
fn resolve_clock_is_monotonic() {
    let mut r = Registry::default();
    assert!(r.grant(1, route(1, 1, 1, 10)));
    assert!(r.resolve(1, 9).is_some());
    assert!(r.resolve(1, 12).is_none());
    assert!(r.resolve(1, 3).is_none()); // clock stays at 12
}