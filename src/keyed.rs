//! Hosted OAID v1 routing. Scope comes from authenticated host registrations.
//! A hint cannot authorize an operation or select a physical incarnation.
use crate::shard_route::{shard_index_v1, shard_placement_accepts};
use sha2::{Digest, Sha256};
use unicode_normalization::is_nfc;

#[derive(Clone, Copy)]
pub struct Scope<'a> {
    pub tenant: &'a str,
    pub namespace: &'a str,
    pub actor_type: &'a str,
}

/// Equality and map ordering always compare the full canonical bytes.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ActorId<'a>(&'a [u8]);

fn take<'a>(rest: &mut &'a [u8], n: usize) -> Option<&'a [u8]> {
    let (v, tail) = rest.split_at_checked(n)?;
    *rest = tail;
    Some(v)
}

fn string<'a>(rest: &mut &'a [u8], limit: usize) -> Option<&'a str> {
    let len = u16::from_be_bytes(take(rest, 2)?.try_into().ok()?) as usize;
    if !(1..=limit).contains(&len) { return None; }
    let s = std::str::from_utf8(take(rest, len)?).ok()?;
    (s.bytes().all(|b| !b.is_ascii_control()) && is_nfc(s)).then_some(s)
}

fn atom(rest: &mut &[u8]) -> Option<()> {
    match take(rest, 1)?[0] {
        1 => { string(rest, 256)?; }
        2 => { take(rest, 16)?; }
        3 | 4 => { take(rest, 8)?; }
        _ => return None,
    }
    Some(())
}

impl<'a> ActorId<'a> {
    /// Validate the complete encoding and match all registered names before lookup.
    pub fn parse(bytes: &'a [u8], scope: Scope<'_>) -> Option<Self> {
        if bytes.len() > 1024 { return None; }
        let mut rest = bytes.strip_prefix(b"OAID\x01")?;
        for expected in [scope.tenant, scope.namespace, scope.actor_type] {
            if string(&mut rest, 128)? != expected { return None; }
        }
        if rest.first() == Some(&5) {
            let count = take(&mut rest, 2)?[1];
            if !(2..=8).contains(&count) { return None; }
            for _ in 0..count { atom(&mut rest)?; }
        } else {
            atom(&mut rest)?;
        }
        rest.is_empty().then_some(Self(bytes))
    }

    pub fn canonical(self) -> &'a [u8] { self.0 }

    pub fn digest(self) -> [u8;32] {
        Sha256::new().chain_update(b"ORESLANG_ACTOR_ID_V1\0")
            .chain_update(self.0).finalize().into()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Placement {
    pub group: u16,
    pub epoch: i64,
}

#[derive(Clone, Copy)]
pub struct Hint<'a> {
    pub actor: ActorId<'a>,
    pub version: u64,
    pub shard: usize,
    pub placement: Placement,
}

/// Borrow the complete caller-supplied, committed shard map. Group membership
/// changes never enter the digest projection. Resharding requires a new version.
pub struct Table<'a> {
    version: u64,
    rows: &'a [Placement],
}

impl<'a> Table<'a> {
    pub fn new(version: u64, groups: u16, rows: &'a [Placement]) -> Option<Self> {
        if version == 0 || rows.is_empty() || rows.len() > i32::MAX as usize ||
            rows.iter().any(|p| p.group >= groups || p.epoch <= 0) {
            return None;
        }
        Some(Self { version, rows })
    }

    pub fn locate<'id>(&self, actor: ActorId<'id>) -> Hint<'id> {
        let shard = shard_index_v1(self.rows.len() as i64, &actor.digest()) as usize;
        Hint { actor, version: self.version, shard, placement: self.rows[shard] }
    }

    /// Cache check only. The sink must still fence generation and owner at commit.
    pub fn current(&self, actor: ActorId<'_>, hint: &Hint<'_>) -> bool {
        if hint.actor != actor || hint.version != self.version { return false; }
        let fresh = self.locate(actor);
        hint.shard == fresh.shard && hint.placement.group == fresh.placement.group &&
            shard_placement_accepts(hint.placement.epoch, fresh.placement.epoch)
    }
}
