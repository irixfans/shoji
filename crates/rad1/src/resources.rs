//! The two start-up checks that need no hardware: which BAR the HAL assigned, and whether the ring landed under 4 GiB.

use crate::DMA_BYTES;

/// The first memory descriptor at least `min_len` long in a `CM_RESOURCE_LIST` (five header words, then four a descriptor: type,
/// start low, start high, length), as its low start word. Start high is ignored, as the MIPS driver always has.
pub fn memory_bar(words: &[u32], min_len: u32) -> Option<u32> {
    let count = *words.get(4)? as usize;
    words.get(5..)?.chunks_exact(4).take(count).find(|d| d[0] & 0xff == 3 && d[3] >= min_len).map(|d| d[1])
}

/// The engine's ring address is 32 bits, so the whole ring must end at or below 4 GiB.
pub fn ring_fits(logical: u64) -> bool {
    logical + DMA_BYTES as u64 <= 1 << 32
}
