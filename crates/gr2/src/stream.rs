//! The recorded-store stream of the `TOKENS` escape (graphics-gr2 design 8.3): a header word (bits 14:0 the word offset in
//! the FIFO window, 20:15 the operand count, 31:21 the kind) then the operands, all stored to that one address.
use gr2_defs::hq2::fifo_window;

/// The only kind built: no recorder sends finish-flag records yet.
const STORE_RUN: u32 = 0;

/// Slots with a first-level word in the 6.5 `hq2.bin`, one bit each (gr2 `4ce69fd`, `platforms/express/hq2-slot-table.md`).
const SLOTS: [u32; 16] = [
    0xffffe77f, 0x7ffdffff, 0x7fdffffe, 0xffffff74, 0xffffffff, 0xffefffff, 0x0ffffeff, 0x7ffffe7c,
    0xfff86ff6, 0xffffffff, 0xff7fdfff, 0xffffff3f, 0x01f6f3ff, 0x03ffdff0, 0xbfff0f3f, 0x000100ff,
];

/// The next record's address, operands and what follows it; None for a record the board must not see.
pub fn split(words: &[u32]) -> Option<(u64, &[u32], &[u32])> {
    let (&head, rest) = words.split_first()?;
    let (word, n, kind) = (head & 0x7fff, (head >> 15 & 0x3f) as usize, head >> 21);
    let addr = fifo_window::OFFSET + 4 * word as u64;
    let slot = (word & 0x1ff) as usize;
    // vertex slot 99 has no first-level word; these are the GL core's six forms of it (gr2 `pipeline.md`)
    let vertex = matches!(addr, 0x4_298c | 0x4_498c | 0x4_698c | 0x5_298c | 0x5_498c | 0x5_698c);
    if kind != STORE_RUN || n == 0 || n > rest.len() || (SLOTS[slot >> 5] >> (slot & 31) & 1 == 0 && !vertex) {
        return None;
    }
    let (operands, rest) = rest.split_at(n);
    Some((addr, operands, rest))
}

/// Whether every record of the stream is good.
pub fn valid(mut words: &[u32]) -> bool {
    while !words.is_empty() {
        let Some((_, _, rest)) = split(words) else { return false };
        words = rest;
    }
    true
}
