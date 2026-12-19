//! The computation each processor runs: a linear congruential chain, summed. Its result depends only on the block count, so a
//! processor that computes it wrongly, or a thread that moved, shows as a different sum when it is run again elsewhere.

/// Steps in one block; the clock is read between blocks.
pub const BLOCK: u32 = 100_000;

/// One block from state `x` and running `sum`.
pub fn block(mut x: u32, mut sum: u32) -> (u32, u32) {
    for _ in 0..BLOCK {
        x = x.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        sum = sum.wrapping_add(x);
    }
    (x, sum)
}

/// The sum after `blocks` blocks from the start state.
pub fn run(blocks: u32) -> u32 {
    let (mut x, mut sum) = (1, 0);
    for _ in 0..blocks {
        (x, sum) = block(x, sum);
    }
    sum
}

/// 100 ns units, as `NtQuerySystemTime` counts.
pub const MS: i64 = 10_000;

/// Whether the processor's user time covers at least half of the window the pinned thread ran in. The thread runs at the highest
/// priority in its class and nothing else is pinned, so a processor that takes its clock interrupts charges it nearly all of it;
/// one whose tick never arrives charges none.
pub fn share_ok(user: i64, span: i64) -> bool {
    span > 0 && user.saturating_mul(2) >= span
}

/// Whether the disk's interrupts reached processor 1: every one of the `wanted` single-sector reads, made on a thread pinned
/// there, ends in one, so its interrupt count must pass processor 0's (which has only its clock) by at least half the reads.
pub fn device_ok(done: u32, wanted: u32, irq: [u32; 2]) -> bool {
    wanted > 0 && done == wanted && i64::from(irq[1]) - i64::from(irq[0]) >= i64::from(wanted / 2)
}
