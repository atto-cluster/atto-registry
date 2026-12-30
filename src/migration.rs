//! Apply ordered, externally committed bucket moves for the paired layout.
//! Only a committed source barrier can authorize Freeze. Stage requires a
//! durable target install. The caller must check the fence at effect commit
//! against current authoritative state, never a stale routing cache.
use crate::layout::Layout;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Fence {
    pub bucket: u16,
    pub group: u16,
    pub generation: u64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Entry {
    Freeze { source: Fence, image: Vec<u8> },
    Stage { target: Fence, image: Vec<u8> },
    Publish(Fence),
    Abort(Fence),
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Bucket {
    source: Fence,
    frozen: Option<(Vec<u8>, bool)>,
}

impl Bucket {
    pub const LIMIT: usize = 1024 * 1024;

    pub fn new(bucket: u16) -> Option<Self> {
        (bucket < Layout::DEFAULT_BUCKETS).then_some(Self {
            source: Fence { bucket, group: bucket & 1, generation: 1 },
            frozen: None,
        })
    }

    pub fn route(&self, actor: u64) -> Option<Fence> {
        (self.frozen.is_none() && Layout::paired().shard(actor) == Some(self.source.bucket))
            .then_some(self.source)
    }

    pub fn transfer(&self) -> Option<(Fence, &[u8])> {
        let (bytes, _) = self.frozen.as_ref()?;
        Some((Fence {
            group: self.source.group ^ 1,
            generation: self.source.generation.checked_add(1)?,
            ..self.source
        }, bytes))
    }

    /// Invalid or reordered records leave the previous state intact.
    pub fn apply(&mut self, entry: &Entry) -> bool {
        match entry {
            Entry::Freeze { source, image } => {
                if self.frozen.is_some() || self.source != *source ||
                    source.generation == u64::MAX || image.is_empty() ||
                    image.len() > Self::LIMIT { return false; }
                self.frozen = Some((image.clone(), false));
            }
            Entry::Stage { target, image } => {
                if self.transfer() != Some((*target, image.as_slice())) { return false; }
                let Some((_, ready)) = &mut self.frozen else { return false };
                if *ready { return false; }
                *ready = true;
            }
            Entry::Publish(target) | Entry::Abort(target) => {
                if self.transfer().map(|t| t.0) != Some(*target) { return false; }
                if matches!(entry, Entry::Publish(_)) {
                    if !matches!(self.frozen, Some((_, true))) { return false; }
                    self.source = *target;
                } else {
                    // Consume the generation even on abort to prevent ABA.
                    self.source.generation = target.generation;
                }
                self.frozen = None;
            }
        }
        true
    }

    /// Replay from genesis. Stop at the first inconsistent committed entry.
    pub fn recover(bucket: u16, log: &[Entry]) -> Option<Self> {
        let mut state = Self::new(bucket)?;
        log.iter().all(|e| state.apply(e)).then_some(state)
    }
}

#[test]
fn shard_move_fences_replay_abort_and_corrupt_install() {
    use Entry::*;
    let id = Layout::paired().shard(8).unwrap();
    let mut b = Bucket::new(id).unwrap();
    let source = b.route(8).unwrap();
    assert_eq!(b.route(9), None);
    for image in [vec![], vec![0; Bucket::LIMIT+1]] {
        assert!(!b.apply(&Freeze { source, image }));
    }
    let freeze = Freeze { source, image: vec![3] };
    assert!(b.apply(&freeze));
    let target = b.transfer().unwrap().0;
    assert!(b.route(8).is_none());
    assert!(!b.apply(&Publish(target)));
    assert!(!b.apply(&Stage { target, image: vec![4] }));
    let ack = Stage { target, image: vec![3] };
    assert!(b.apply(&ack));
    assert!(b.apply(&Abort(target)));
    assert_ne!(b.route(8), Some(source));
    assert!(!b.apply(&freeze));
    assert!(b.apply(&Freeze { source: b.route(8).unwrap(), image: vec![3] }));
    assert!(!b.apply(&ack));
    let next = b.transfer().unwrap().0;
    assert!(b.apply(&Stage { target: next, image: vec![3] }));
    assert!(!b.apply(&Publish(target)));
    assert!(b.apply(&Publish(next)));
    assert_eq!(b.route(8), Some(next));
    assert!(Bucket::recover(id, &[freeze, Publish(target)]).is_none());
    b.source.generation = u64::MAX;
    assert!(!b.apply(&Freeze { source: b.source, image: vec![1] }));
}
