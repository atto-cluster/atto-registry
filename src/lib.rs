//! Replica of externally committed ownership. No local elections.
use std::collections::BTreeMap;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Route {
    pub node: u64,
    pub incarnation: u64,
    pub epoch: u64,
    pub until: u64,
}

#[derive(Default)]
pub struct Registry {
    entries: BTreeMap<u64, (u64, Option<Route>)>,
    clock: u64,
}
impl Registry {
    fn apply(&mut self, actor: u64, epoch: u64, route: Option<Route>) -> bool {
        if actor == 0 || epoch == 0 || self.entries.get(&actor).is_some_and(|e| e.0 >= epoch) {
            return false;
        }
        self.entries.insert(actor, (epoch, route));
        true
    }
    pub fn grant(&mut self, actor: u64, route: Route) -> bool {
        route.node != 0 && route.incarnation != 0 && self.apply(actor, route.epoch, Some(route))
    }
    /// Revocation consumes a fresh epoch in the committed log.
    pub fn revoke(&mut self, actor: u64, epoch: u64) -> bool {
        self.apply(actor, epoch, None)
    }
    pub fn resolve(&mut self, actor: u64, now: u64) -> Option<Route> {
        self.clock = self.clock.max(now);
        self.entries.get(&actor)?.1.filter(|r| self.clock < r.until)
    }
    pub fn accepts(&mut self, actor: u64, node: u64, incarnation: u64, epoch: u64, now: u64) -> bool {
        self.resolve(actor, now).is_some_and(|r| (r.node,r.incarnation,r.epoch) == (node,incarnation,epoch))
    }
    /// The committed epoch for an actor, or `None` when the actor has never
    /// appeared in the committed log. Revocations consume epochs, so this
    /// value also advances on revoke and never regresses.
    /// Added by cluster/impl-v1 so callers can observe fencing state without
    /// replaying the log; `tests/model.rs` tracks it via a shadow model.
    pub fn epoch_of(&self, actor: u64) -> Option<u64> {
        self.entries.get(&actor).map(|e| e.0)
    }
}

#[test]
fn migration_expiry_and_replay() {
    let mut r = Registry::default();
    let old = Route { node: 1, incarnation: 2, epoch: 3, until: 10 };
    assert!(r.grant(5, old));
    assert!(!r.grant(5, Route { node: 2, ..old }));
    assert!(r.grant(5, Route { node: 2, epoch: 4, ..old }));
    assert!(!r.accepts(5,1,2,3,8));
    assert!(r.accepts(5,2,2,4,9));
    assert_eq!(r.resolve(5,10), None);
    assert_eq!(r.resolve(5,8), None);
    assert!(r.revoke(5,5));
    assert!(!r.grant(5,Route { epoch: 4, until: 20, ..old }));
    assert_eq!(r.resolve(5,11), None);
}

pub mod term_owner;

pub mod layout;

pub mod migration;

pub mod balance;

/// Portable keyed actor projection, separate from numeric demo layout.
pub use atto_routing_core as shard_route;

pub mod library;

/// Hosted canonical actor identity and immutable placement views.
pub mod keyed;

pub mod keyed_balance;
