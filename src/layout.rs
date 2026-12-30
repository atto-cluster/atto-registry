//! Stable routing independent of member count and election terms. The layout
//! is part of durable cluster configuration. Changing it needs data migration.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Layout {
    buckets: u16,
    groups: u16,
}

impl Layout {
    pub const DEFAULT_BUCKETS: u16 = 4096;
    pub fn new(buckets: u16, groups: u16) -> Option<Self> {
        (buckets.is_power_of_two() && groups.is_power_of_two() && groups <= buckets)
            .then_some(Self { buckets, groups })
    }

    /// V1 routing. Fold the full 64-bit identity before an odd permutation.
    /// For sequential IDs below 65536 this covers each bucket once per cycle.
    pub fn shard(self, actor: u64) -> Option<u16> {
        if actor == 0 { return None; }
        let folded = actor ^ (actor >> 32);
        let key = (folded ^ (folded >> 16)) as u16;
        Some(key.wrapping_mul(40503) & (self.buckets - 1))
    }

    pub fn group(self, actor: u64) -> Option<u16> {
        Some(self.shard(actor)? & (self.groups - 1))
    }

    pub fn paired() -> Self {
        Self { buckets: Self::DEFAULT_BUCKETS, groups: 2 }
    }
}

#[test]
fn layout_preserves_virtual_ids_and_balances_sequential_keys() {
    let paired = Layout::paired();
    assert_eq!(paired.group(0), None);
    for (n, k) in [(0, 1), (3, 1), (16, 3), (16, 32), (16, 0)] {
        assert!(Layout::new(n, k).is_none());
    }
    for k in [1, 2, 4, 8, 64, 4096] {
        let layout = Layout::new(4096, k).unwrap();
        let mut counts = vec![0; k as usize];
        for actor in 1..=4096 {
            assert_eq!(layout.shard(actor), paired.shard(actor));
            counts[layout.group(actor).unwrap() as usize] += 1;
        }
        assert!(counts.into_iter().all(|v| v == 4096 / k));
    }
    assert_eq!(paired.shard(1), Some(3639));
    assert_eq!(paired.shard(1 << 48), paired.shard(1));
    assert_eq!(paired.group(6), Some(0));
    assert_eq!(paired.group(7), Some(1));
}
