use atto_registry::keyed::{ActorId, Placement, Scope, Table};
use serde_json::Value;

const SCOPE: Scope = Scope { tenant: "tenant-a", namespace: "commerce", actor_type: "shopping_cart" };

fn vectors() -> Vec<(Vec<u8>,String)> {
    let root: Value = serde_json::from_str(include_str!("oaid-v1.json")).unwrap();
    root["vectors"].as_array().unwrap().iter().map(|v| {
        let hex = v["canonical_hex"].as_str().unwrap();
        let bytes = (0..hex.len()).step_by(2)
            .map(|i| u8::from_str_radix(&hex[i..i+2],16).unwrap()).collect();
        (bytes, v["sha256"].as_str().unwrap().to_owned())
    }).collect()
}

#[test]
fn canonical_identity_and_multigroup_placement() {
    let inputs = vectors();
    assert_eq!(inputs.len(),10);
    let rows: Vec<_> = (0..7).map(|i| Placement { group:i%3, epoch:5 }).collect();
    let table = Table::new(1,3,&rows).unwrap();
    let mut ids = std::collections::BTreeSet::new();
    let mut groups = std::collections::BTreeSet::new();
    for (bytes, expected) in &inputs {
        let actor = ActorId::parse(bytes,SCOPE).unwrap();
        assert_eq!(actor.canonical(),bytes);
        assert!(ids.insert(actor));
        let hash: String = actor.digest().iter().map(|b| format!("{b:02x}")).collect();
        assert_eq!(&hash,expected);
        let shard = actor.digest().into_iter().fold(0usize,|r,b| (256*r+b as usize)%7);
        let hint = table.locate(actor);
        assert_eq!(hint.shard,shard);
        assert_eq!(hint.placement,rows[shard]);
        assert!(table.current(actor,&hint));
        groups.insert(hint.placement.group);
        for n in 0..bytes.len() { assert!(ActorId::parse(&bytes[..n],SCOPE).is_none()); }
        let mut bad = bytes.clone();
        bad.push(0);
        assert!(ActorId::parse(&bad,SCOPE).is_none());
        for scope in [Scope { tenant:"tenant-b", ..SCOPE }, Scope { namespace:"other", ..SCOPE },
                      Scope { actor_type:"other", ..SCOPE }] {
            assert!(ActorId::parse(bytes,scope).is_none());
        }
    }
    assert_eq!(groups.len(),3);
    println!("10 canonical OAID identities, seven shards and three groups");
}

#[test]
fn collocated_keys_reject_cross_identity_and_stale_placement_hints() {
    let inputs = vectors();
    let ids: Vec<_> = inputs.iter().map(|x| ActorId::parse(&x.0,SCOPE).unwrap()).collect();
    for version in 1..=2 {
        for group in 0..3 {
            for epoch in 1..=3 {
                let rows = [Placement { group,epoch }];
                let table = Table::new(version,3,&rows).unwrap();
                for &id in &ids {
                    let hint = table.locate(id);
                    for &other in &ids {
                        for other_group in 0..3 {
                            for other_epoch in 1..=3 {
                                for other_version in 1..=2 {
                                    let next = [Placement { group:other_group,epoch:other_epoch }];
                                    let t = Table::new(other_version,3,&next).unwrap();
                                    assert_eq!(t.current(other,&hint), id == other && version == other_version &&
                                        epoch == other_epoch && group == other_group);
                                }
                            }
                        }
                    }
                }
            }
        }
    }
    println!("32400 identity, placement and epoch comparisons");
}

#[test]
fn reject_noncanonical_keys_and_invalid_placement() {
    let mut root = vectors().remove(0).0;
    root.truncate(40);
    for tag in [vec![1,0,0],vec![1,0,1,0x7f],vec![1,0,1,0xff],vec![1,0,1,0],
                vec![1,0,3,b'e',0xcc,0x81],vec![5,2,5,2],vec![5,1,1,0,1,65],vec![6]] {
        let mut input = root.clone();
        input.extend(tag);
        assert!(ActorId::parse(&input,SCOPE).is_none());
    }
    for n in [256u16,257] {
        let mut input = root.clone();
        input.push(1);
        input.extend(n.to_be_bytes());
        input.extend(vec![b'a';n as usize]);
        assert_eq!(ActorId::parse(&input,SCOPE).is_some(),n==256);
    }
    assert!(Table::new(1,1,&[]).is_none());
    let row = [Placement { group:2,epoch:1 }];
    assert!(Table::new(0,3,&row).is_none());
    assert!(Table::new(1,2,&row).is_none());
    assert!(Table::new(1,3,&[Placement { group:1, epoch:0 }]).is_none());
}
