//! Ownership applied in committed log order. Logical time is the election term.
//! An election alone never grants ownership. External effects still need the
//! same fencing tuple checked atomically by their destination.
use crate::{Registry, Route};

pub struct TermOwner {
    actor: u64,
    current: Option<Route>,
    registry: Registry,
}

impl TermOwner {
    pub fn new(actor: u64) -> Self {
        Self { actor, current: None, registry: Registry::default() }
    }

    /// Only for a committed assignment or validated recovery image.
    pub fn install(&mut self, node: u64, term: u64) -> bool {
        let Some(until) = term.checked_add(1) else { return false };
        let route = Route { node, incarnation: node, epoch: term, until };
        if !self.registry.grant(self.actor, route) {
            return false;
        }
        self.current = Some(route);
        true
    }

    pub fn assignment(&self) -> Option<(u64, u64)> {
        self.current.map(|r| (r.node, r.epoch))
    }

    /// Pure historical check for committed commands, independent of the
    /// process's current election clock. Never use it to authorize live work.
    pub fn matches_committed(&self, node: u64, term: u64) -> bool {
        self.assignment() == Some((node, term))
    }

    pub fn permits(&mut self, leader: bool, node: u64, term: u64) -> bool {
        let route = self.registry.resolve(self.actor, term);
        leader && route.is_some_and(|r| (r.node, r.epoch) == (node, term))
    }
}

#[test]
fn assignments_survive_replay_but_never_authorize_another_term() {
    for old in 1..=5 {
        for new in 1..=5 {
            let mut owner = TermOwner::new(3);
            assert!(!owner.permits(true, old, 4));
            assert!(owner.install(old, 4));
            assert!(owner.permits(true, old, 4));
            assert!(!owner.permits(false, old, 4));
            assert!(!owner.permits(true, new, 5));
            assert!(!owner.permits(true, old, 4));
            assert!(owner.matches_committed(old, 4));
            assert!(!owner.install(new, 4));
            assert!(owner.install(new, 5));
            assert!(!owner.install(old, 4));
            assert!(!owner.install(old, u64::MAX));
            let (node, epoch) = owner.assignment().unwrap();
            let mut recovered = TermOwner::new(3);
            assert!(recovered.install(node, epoch));
            for id in 1..=5 {
                assert!(!recovered.permits(true, id, 4));
                assert_eq!(recovered.permits(true, id, 5), id == new);
                assert!(!recovered.matches_committed(id, 4));
            }
        }
    }
}
