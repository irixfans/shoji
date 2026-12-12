//! The full microcode's start, after the HQ2 and GE7 images are loaded: the stores the IP22 kernel's `Gr2Start` makes, the wait for
//! the microcode to finish, the RE3 revision it reports and the state word that says the full microcode runs (gr2 `ip22-startup.md`,
//! "The `INIT` class"). The text start in [`crate::bringup`] is the console microcode's.
use crate::Window;
use cmd_core::{Stall, Wait};
use gr2_defs::{ge7, hq2};
use mmio::Io;

/// The class word goes to the command data port, with no token before it (established).
const CLASS_PORT: u64 = 0x4_077c;
/// Shared RAM word 0x1ffe0: its low byte is the RE3 revision once the full microcode runs (established).
const RE3_REVISION: u64 = 0x1_ffe0;
/// The state word's value once the full microcode runs; the console microcode leaves 1.
pub const STATE_FULL: u32 = 2;
/// Status bit 1 is finish flag 2, which the microcode sets when it is done with a start (the kernel writes the flag 0 first and
/// polls it, established). How long the kernel waits is not known: this bound is ours.
const FIN2_DONE: u32 = 1 << 1;
const POLLS: u32 = 10_000;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Error {
    /// Finish flag 2 stayed clear: the microcode did not report that it started.
    NotFinished,
}

/// Starts the full microcode of a board whose INIT class is `class` ([`crate::probe::init_class`]) and returns the RE3 revision
/// byte. `win` is the window with the lane rule the probe found.
pub fn full_start<B: Io + Stall>(win: &Window, b: &mut B, class: u32) -> Result<u8, Error> {
    win.wr(b, hq2::gepc::OFFSET, 0);
    win.wr(b, hq2::unstall::OFFSET, 0);
    win.wr(b, hq2::fin2::OFFSET, 0);
    win.wr(b, CLASS_PORT, class);
    Wait { polls: POLLS, stall_us: 1 }
        .run(b, |b| (win.rd(b, hq2::status::OFFSET) & FIN2_DONE != 0).then_some(()))
        .map_err(|_| Error::NotFinished)?;
    let revision = win.rd(b, RE3_REVISION) as u8;
    win.wr(b, ge7::ucode_ready::OFFSET, STATE_FULL);
    Ok(revision)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Lane;
    use std::vec::Vec;

    const WIN: Window = Window { base: 0, lane: Lane::Through };

    /// A board whose status shows finish flag 2 after `done_after` reads, and whose shared word 0x1ffe0 holds `rev`.
    struct Rig {
        writes: Vec<(u64, u32)>,
        status_reads: u32,
        done_after: u32,
        rev: u32,
    }

    impl Io for Rig {
        fn io_read(&mut self, pa: u64, _: u8) -> u64 {
            match pa {
                p if p == hq2::status::OFFSET => {
                    self.status_reads += 1;
                    if self.status_reads > self.done_after { FIN2_DONE as u64 } else { 0 }
                }
                RE3_REVISION => self.rev as u64,
                _ => 0,
            }
        }
        fn io_write(&mut self, pa: u64, _: u8, v: u64) {
            self.writes.push((pa, v as u32));
        }
        fn sync(&mut self) {}
    }

    impl Stall for Rig {
        fn stall_us(&mut self, _: u32) {}
    }

    #[test]
    fn the_start_zeroes_three_registers_then_sends_the_class_and_marks_the_full_microcode() {
        let mut r = Rig { writes: Vec::new(), status_reads: 0, done_after: 3, rev: 0x1234_5602 };
        assert_eq!(full_start(&WIN, &mut r, 2), Ok(0x02));
        assert_eq!(
            r.writes,
            [(hq2::gepc::OFFSET, 0), (hq2::unstall::OFFSET, 0), (hq2::fin2::OFFSET, 0), (CLASS_PORT, 2), (ge7::ucode_ready::OFFSET, STATE_FULL)]
        );
        assert_eq!(r.status_reads, 4);
    }

    #[test]
    fn a_board_that_never_finishes_is_an_error_and_is_not_marked_running() {
        let mut r = Rig { writes: Vec::new(), status_reads: 0, done_after: u32::MAX, rev: 0 };
        assert_eq!(full_start(&WIN, &mut r, 1), Err(Error::NotFinished));
        assert!(!r.writes.iter().any(|w| w.0 == ge7::ucode_ready::OFFSET));
    }
}
