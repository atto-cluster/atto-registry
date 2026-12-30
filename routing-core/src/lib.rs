#![no_std]
#![forbid(unsafe_code)]
//! Canonical digest projection only. Never use a shard as actor identity.
pub const fn shard_count_valid(count: i64) -> bool {
    count >= 1 && count <= i32::MAX as i64
}

pub fn shard_index_fold_word_v1(r: i64, word: i64, count: i64) -> i64 {
    if !shard_count_valid(count) || r < 0 || r >= count || !(0..=u32::MAX as i64).contains(&word) {
        return -1;
    }
    // The validated concatenation is below 2^63.
    ((r << 32) | word) % count
}

pub fn shard_index_v1(count: i64, digest: &[u8;32]) -> i64 {
    if !shard_count_valid(count) { return -1; }
    digest.chunks_exact(4).fold(0, |r,b| {
        let word = u32::from_be_bytes([b[0],b[1],b[2],b[3]]);
        shard_index_fold_word_v1(r,word.into(),count)
    })
}

pub const fn shard_placement_accepts(owner_epoch: i64, table_epoch: i64) -> bool {
    owner_epoch >= 1 && owner_epoch == table_epoch
}
