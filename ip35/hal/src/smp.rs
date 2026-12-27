//! Which restart block `HalStartNextProcessor` takes: the first parked, unstarted one, waiting a bounded
//! time for a fitted processor that is still coming up.
use crate::irq::MAX_CPUS;

/// ProcessorReady and ProcessorStart in a restart block's BootStatus.
pub const READY: u32 = 0x40;
pub const START: u32 = 0x100;

/// Polls, a millisecond apart, before a fitted processor that never parks is given up on. A parked
/// processor needs a few instructions once the stage's blocks exist; this is for a loaded host.
pub const POLLS: u32 = 10_000;

/// The KSEG0 form of a KSEG1 address, for memory more than one processor reaches: below 128 KiB KSEG1 is slice-flipped.
pub fn cached(block: u32) -> u32 {
    block & !(1 << 29)
}

#[derive(Debug, PartialEq, Eq)]
pub enum Next {
    Start(usize),
    Wait,
    Done,
}

/// `status` is each block's BootStatus in chain order (block 0 is the boot processor's); the stage chains one
/// block per fitted processor, so a block that is not parked yet is a processor still coming up.
pub fn next(status: &[u32]) -> Next {
    if let Some(i) = status.iter().position(|&s| s & READY != 0 && s & START == 0) {
        return Next::Start(i);
    }
    if status.iter().skip(1).any(|&s| s & START == 0) {
        Next::Wait
    } else {
        Next::Done
    }
}

/// The block to start, or None when every fitted processor is started or one has not parked in `POLLS`.
/// `read` returns the blocks' statuses and how many there are; `pause` waits a millisecond.
pub fn take(mut read: impl FnMut() -> ([u32; MAX_CPUS], usize), mut pause: impl FnMut()) -> Option<usize> {
    for _ in 0..=POLLS {
        let (status, n) = read();
        match next(&status[..n]) {
            Next::Start(i) => return Some(i),
            Next::Done => return None,
            Next::Wait => pause(),
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    const BOOT: u32 = 0x3;

    /// Where a processor in `slice` lands: its KSEG1 has bits 16:15 flipped below 128 KiB, KSEG0 does not.
    fn physical(va: u32, slice: u32) -> u32 {
        let flip = if (0xa000_0000..0xa002_0000).contains(&va) { slice << 15 } else { 0 };
        (va & 0x1fff_ffff) ^ flip
    }

    #[test]
    fn slice_b_reaches_the_restart_block_and_environment_page_slice_a_wrote() {
        for kseg1 in [0xa000_2040, 0xa000_3000] {
            assert_ne!(physical(kseg1, 1), physical(kseg1, 0));
            assert_eq!(physical(cached(kseg1), 1), physical(kseg1, 0));
        }
        assert_eq!(cached(0x8008_2040), 0x8008_2040);
    }

    #[test]
    fn the_first_parked_unstarted_block_is_taken() {
        assert_eq!(next(&[BOOT, READY]), Next::Start(1));
        assert_eq!(next(&[BOOT, READY | START, READY, READY]), Next::Start(2));
    }

    #[test]
    fn every_fitted_processor_started_is_done() {
        assert_eq!(next(&[BOOT, READY | START]), Next::Done);
        assert_eq!(next(&[BOOT]), Next::Done);
    }

    #[test]
    fn a_fitted_processor_that_has_not_parked_yet_is_waited_for() {
        assert_eq!(next(&[BOOT, 0]), Next::Wait);
        assert_eq!(next(&[BOOT, READY | START, 0, 0]), Next::Wait);
    }

    fn blocks(parked_after: Option<u32>, pauses: &core::cell::Cell<u32>) -> ([u32; MAX_CPUS], usize) {
        let ready = parked_after.is_some_and(|n| pauses.get() >= n);
        ([BOOT, if ready { READY } else { 0 }, 0, 0], 2)
    }

    #[test]
    fn a_processor_that_parks_during_the_wait_is_started() {
        let pauses = core::cell::Cell::new(0);
        let got = take(|| blocks(Some(3), &pauses), || pauses.set(pauses.get() + 1));
        assert_eq!((got, pauses.get()), (Some(1), 3));
    }

    #[test]
    fn a_processor_that_never_parks_ends_the_wait_after_the_limit() {
        let pauses = core::cell::Cell::new(0);
        assert_eq!(take(|| blocks(None, &pauses), || pauses.set(pauses.get() + 1)), None);
        assert_eq!(pauses.get(), POLLS + 1);
    }

    #[test]
    fn nothing_is_waited_for_once_every_processor_started() {
        let pauses = core::cell::Cell::new(0);
        assert_eq!(take(|| ([BOOT, 0, 0, 0], 1), || pauses.set(1)), None);
        assert_eq!(pauses.get(), 0);
    }
}
