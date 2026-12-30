//! Deterministic advice for two equal-capacity groups. One weight unit must
//! mean the same work on both sides. The caller supplies a complete snapshot
//! of loaded buckets and rechecks the source fence during committed freeze.
use crate::{layout::Layout, migration::Fence};
use std::collections::BTreeSet;

#[derive(Clone, Copy, Debug)]
pub struct Sample {
    pub source: Fence,
    pub weight: u64,
    pub movable_after: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Proposal {
    pub source: Fence,
    pub target: u16,
    pub peak_before: u128,
    pub peak_after: u128,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Error { InvalidSnapshot, Expired }

/// Return the largest reduction in peak load, then the lowest bucket ID.
/// Time values must share one monotonic domain. No proposal grants ownership.
pub fn plan(samples: &[Sample], captured: u64, now: u64, max_age: u64,
            min_gain: u64, in_flight: bool) -> Result<Option<Proposal>, Error> {
    if !matches!(now.checked_sub(captured), Some(age) if age <= max_age) {
        return Err(Error::Expired);
    }
    let mut seen = BTreeSet::new();
    let mut total = [0u128; 2];
    for s in samples {
        let f = s.source;
        if f.group > 1 || f.generation == 0 || f.bucket >= Layout::DEFAULT_BUCKETS ||
            !seen.insert(f.bucket) { return Err(Error::InvalidSnapshot); }
        total[f.group as usize] += u128::from(s.weight);
    }
    if in_flight { return Ok(None); }
    let hot = usize::from(total[1] > total[0]);
    let peak = total[hot];
    Ok(samples.iter().filter_map(|s| {
        let f = s.source;
        if f.group as usize != hot || f.generation == u64::MAX ||
            s.movable_after > captured { return None; }
        let weight = u128::from(s.weight);
        let after = (peak-weight).max(total[hot^1]+weight);
        if after >= peak || peak-after < u128::from(min_gain) { return None; }
        Some(Proposal { source: f, target: f.group ^ 1, peak_before: peak, peak_after: after })
    }).min_by_key(|p| (p.peak_after, p.source.bucket)))
}

#[test]
fn rebalance_exhaust_small_weights_and_permutations() {
    for bits in 0u16..4096 {
        let mut samples: [Sample; 4] = std::array::from_fn(|i| Sample {
            source: Fence { bucket: i as u16, group: (i%2) as u16, generation: 1 },
            weight: ((bits >> (3*i)) & 7) as u64, movable_after: 0,
        });
        let peak = |a: &[Sample]| (0..2).map(|g| a.iter().filter(|s| s.source.group == g)
            .map(|s| u128::from(s.weight)).sum::<u128>()).max().unwrap();
        let before = peak(&samples);
        let best = (0..4).filter_map(|i| {
            let mut trial = samples;
            trial[i].source.group ^= 1;
            let after = peak(&trial);
            (after < before).then_some((after, i as u16))
        }).min();
        let choice = plan(&samples,5,6,1,0,false).unwrap();
        assert_eq!(choice.map(|p| (p.peak_after,p.source.bucket)), best);
        samples.reverse();
        assert_eq!(plan(&samples,5,6,1,0,false).unwrap(), choice);
    }
}

#[test]
fn rebalance_honors_freshness_cooldown_and_limits() {
    let mut s = Sample { source: Fence { bucket: 0, group: 0, generation: 1 },
        weight: u64::MAX, movable_after: 0 };
    let t = Sample { source: Fence {bucket: 2, ..s.source}, ..s };
    assert_eq!(plan(&[s,s],1,1,1,1,false), Err(Error::InvalidSnapshot));
    assert_eq!(plan(&[s,t],1,3,1,1,false), Err(Error::Expired));
    assert_eq!(plan(&[s,t],3,2,1,1,false), Err(Error::Expired));
    assert_eq!(plan(&[s,t],1,1,1,1,true), Ok(None));
    assert_eq!(plan(&[s,t],1,1,1,1,false).unwrap().unwrap().peak_after, u64::MAX as u128);
    s.movable_after = 2;
    let mut u = t;
    u.source.generation = u64::MAX;
    assert_eq!(plan(&[s,u],1,2,1,1,false), Ok(None));
    s.weight = 2;
    assert_eq!(plan(&[s,u],2,2,1,3,false), Ok(None));
}
