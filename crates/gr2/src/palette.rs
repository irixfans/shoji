//! Colour table writes for the 8-bit window: the text page's entries, 4096 + n, through the XMAP5 broadcast port.
use crate::bringup::{ADDRHI, ADDRLO, CLUT, XMAP_STATUS};
use crate::Window;
use cmd_core::{Stall, Timeout, Wait};
use mmio::Io;

/// The page the boot mode word reads; the text port and this module write 4096 + n (the page choice per window is open, GR2-5).
pub const PAGE: u16 = 4096;
/// Entries a page holds.
pub const ENTRIES: usize = 256;
/// The status poll's bound, the kernel's own: 10,000 reads 1 us apart.
const WAIT: Wait = Wait { polls: 10_000, stall_us: 1 };

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Error {
    /// `first` plus the entries runs past the page.
    Range,
    /// The chip never reported room for a burst.
    Timeout,
}

impl From<Timeout> for Error {
    fn from(_: Timeout) -> Self {
        Error::Timeout
    }
}

/// Writes `rgb` from entry `first` of the page.
pub fn load<B: Io + Stall>(win: &Window, b: &mut B, first: usize, rgb: impl ExactSizeIterator<Item = [u8; 3]>) -> Result<(), Error> {
    if first + rgb.len() > ENTRIES {
        return Err(Error::Range);
    }
    load_at(win, b, PAGE + first as u16, rgb)
}

/// Writes `rgb` from colour-table index `index`. The address pair is set once and the pointer advances after each
/// entry's third byte. Status bit 1 (room for a burst) is waited for before each run of 256 entries, as the kernel's
/// colour table clear does.
pub fn load_at<B: Io + Stall>(win: &Window, b: &mut B, index: u16, rgb: impl ExactSizeIterator<Item = [u8; 3]>) -> Result<(), Error> {
    for (i, c) in rgb.enumerate() {
        if i % ENTRIES == 0 {
            WAIT.run(b, |b| (win.port_rd(b, XMAP_STATUS) & 2 != 0).then_some(()))?;
            let at = index + i as u16;
            win.port_wr(b, ADDRHI, (at >> 8 & 0x1f) as u8);
            win.port_wr(b, ADDRLO, at as u8);
        }
        c.iter().for_each(|&v| win.port_wr(b, CLUT, v));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Lane;
    use std::vec::Vec;

    const WIN: Window = Window { base: 0, lane: Lane::Through };

    struct Rig {
        room: bool,
        ev: Vec<(bool, u64, u64)>,
    }

    impl Io for Rig {
        fn io_read(&mut self, pa: u64, _: u8) -> u64 {
            self.ev.push((false, pa, 0));
            if self.room {
                0x0200_0000
            } else {
                0
            }
        }
        fn io_write(&mut self, pa: u64, _: u8, v: u64) {
            self.ev.push((true, pa, v >> 24));
        }
        fn sync(&mut self) {}
    }

    impl Stall for Rig {
        fn stall_us(&mut self, _: u32) {}
    }

    #[test]
    fn a_load_waits_for_room_sets_the_page_address_once_then_streams_rgb() {
        let mut r = Rig { room: true, ev: Vec::new() };
        load(&WIN, &mut r, 3, [[1, 2, 3], [4, 5, 6]].into_iter()).unwrap();
        assert_eq!(r.ev, [(false, 0x6c11c, 0), (true, 0x6c1b4, 0x10), (true, 0x6c1b0, 3), (true, 0x6c1a8, 1), (true, 0x6c1a8, 2), (true, 0x6c1a8, 3), (true, 0x6c1a8, 4), (true, 0x6c1a8, 5), (true, 0x6c1a8, 6)]);
    }

    #[test]
    fn a_full_page_is_one_wait_and_768_bytes() {
        let mut r = Rig { room: true, ev: Vec::new() };
        load(&WIN, &mut r, 0, (0..256).map(|i| [i as u8, 0, 0])).unwrap();
        assert_eq!(r.ev.iter().filter(|e| !e.0).count(), 1);
        assert_eq!(r.ev.iter().filter(|e| e.1 == 0x6c1a8).count(), 768);
    }

    #[test]
    fn a_range_past_the_page_or_a_chip_with_no_room_stores_nothing() {
        let mut r = Rig { room: true, ev: Vec::new() };
        assert_eq!(load(&WIN, &mut r, 255, [[0; 3]; 2].into_iter()), Err(Error::Range));
        assert!(r.ev.is_empty());
        let mut full = Rig { room: false, ev: Vec::new() };
        assert_eq!(load(&WIN, &mut full, 0, [[0; 3]].into_iter()), Err(Error::Timeout));
        assert!(full.ev.iter().all(|e| !e.0));
        // an empty load is a no-op that does not even read
        assert_eq!(load(&WIN, &mut r, 0, [[0u8; 3]; 0].into_iter()), Ok(()));
        assert!(r.ev.is_empty());
    }
}
