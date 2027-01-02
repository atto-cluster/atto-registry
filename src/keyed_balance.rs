//! Key-granular balancing across equal-capacity Raft groups. The caller
//! supplies a complete trusted load snapshot in one monotonic time domain.
//! A proposal confers no authority. Revalidate at committed freeze.
use crate::{balance::Error, keyed::ActorId};
use std::collections::BTreeSet;

#[derive(Clone,Copy)]
pub struct Load<'a> {
    pub actor: ActorId<'a>,
    pub group: u8,
    pub generation: u64,
    pub weight: u64,
    pub movable_after: u64,
}

#[derive(Clone,Copy)]
pub struct Move<'a> {
    pub source: Load<'a>,
    pub target: u8,
    pub before: u128,
    pub after: u128,
}

/// Pick one strict decrease of the maximum group weight. Break ties by
/// canonical actor bytes and then group ID, independent of input order.
pub fn plan<'a>(groups:u8, samples:&[Load<'a>], captured:u64, now:u64,
                max_age:u64, min_gain:u64, in_flight:bool) -> Result<Option<Move<'a>>,Error> {
    if !(2..=32).contains(&groups) || samples.len() > 4096 { return Err(Error::InvalidSnapshot); }
    if !matches!(now.checked_sub(captured),Some(age) if age<=max_age) { return Err(Error::Expired); }
    let mut total = vec![0u128;groups as usize];
    let mut ids=BTreeSet::new();
    for item in samples {
        if item.group>=groups || item.generation==0 || !ids.insert(item.actor) {
            return Err(Error::InvalidSnapshot);
        }
        total[item.group as usize] += u128::from(item.weight);
    }
    if in_flight { return Ok(None); }
    let before = *total.iter().max().unwrap();
    let mut best:Option<Move> = None;
    for &s in samples {
        if total[s.group as usize]!=before || s.generation==u64::MAX ||
            s.movable_after>captured || s.weight==0 { continue; }
        let weight = u128::from(s.weight);
        for target in 0..groups {
            if target==s.group { continue; }
            let after = total.iter().enumerate().map(|(i,&n)| {
                if i==s.group as usize { n-weight }
                else if i==target as usize { n+weight } else { n }
            }).max().unwrap();
            if after>=before || before-after < u128::from(min_gain) { continue; }
            if best.is_none_or(|b| (after,s.actor,target)<(b.after,b.source.actor,b.target)) {
                best=Some(Move{source:s,target,before,after});
            }
        }
    }
    Ok(best)
}

#[test]
fn placement_optimum_and_ties_match_independent_three_group_enumeration() {
    let keys = [b'a',b'b',b'c',b'd'].map(|tag| {
        let mut b=b"OAID\x01\0\x01t\0\x01n\0\x01f\x01\0\x01a".to_vec();
        *b.last_mut().unwrap()=tag;
        b
    });
    let scope=crate::keyed::Scope{tenant:"t",namespace:"n",actor_type:"f"};
    let mut samples:[Load;4]=std::array::from_fn(|i| Load{
        actor:ActorId::parse(&keys[i],scope).unwrap(),group:0,generation:1,weight:0,movable_after:0});
    let peak=|items:&[Load]| (0..3).map(|g| items.iter().filter(|s|s.group==g)
        .map(|s|s.weight as u128).sum::<u128>()).max().unwrap();
    for mut state in 0..12usize.pow(4) {
        for s in &mut samples {
            s.group=(state%3) as u8;
            s.weight=((state/3)%4) as u64;
            state/=12;
        }
        let initial=peak(&samples);
        let mut expected=None;
        for i in 0..4 {
            for target in 0..3 {
                let mut copy=samples;
                copy[i].group=target;
                let after=peak(&copy);
                if after<initial {
                    let option=(after,copy[i].actor.canonical(),target);
                    expected=Some(expected.map_or(option,|old| std::cmp::min(old,option)));
                }
            }
        }
        for _ in 0..2 {
            let got=plan(3,&samples,5,6,1,1,false).unwrap()
                .map(|m|(m.after,m.source.actor.canonical(),m.target));
            assert_eq!(got,expected);
            samples.reverse();
        }
    }
    for s in &mut samples { s.group=0; s.weight=u64::MAX; }
    assert!(plan(3,&samples,5,5,0,1,true).unwrap().is_none());
    assert!(plan(3,&samples,5,4,1,0,false).is_err());
    assert!(plan(3,&samples,5,7,1,0,false).is_err());
    assert!(plan(3,&[samples[0];2],1,1,0,0,false).is_err());
    assert_eq!(plan(3,&samples,5,5,0,1,false).unwrap().unwrap().after,3*u128::from(u64::MAX));
    for s in &mut samples { s.movable_after=6; }
    assert!(plan(3,&samples,5,5,0,1,false).unwrap().is_none());
    println!("placement optimum verified on 20736 snapshots in both input orders");
}
