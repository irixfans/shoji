//! The user's VC1 timing file (`60hz.u` or `72hz.u`, 2176 bytes) read into the four SRAM blocks and the clock
//! bytes the start sends. The layout is the gr2 repository's `devices/vc1-express` page; the file is checked
//! against what that page records for the two files the kernel also builds in, and no timing bytes live here.
use crate::bringup::Vc1Load;

pub const FILE_BYTES: usize = 2176;
/// Where each block's byte count sits in the file and the SRAM address it loads to.
const BLOCKS: [(usize, u16); 4] = [(0x000, 0x0000), (0x3bc, 0x0800), (0x424, 0x0400), (0x7e0, 0x0900)];
const SELECTOR: usize = 0x848;
const CLOCK17: usize = 0x84c;
const GEOMETRY: usize = 0x860;
const FORMAT: usize = 0x874;
const CLOCK7: usize = 0x878;

/// The 60 Hz and 72 Hz sets of 1280 by 1024, the two the kernel builds in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Rate {
    Hz60,
    Hz72,
}

/// The seven clock bytes of revision 4 and up for each rate (devices/clock).
pub const CLOCK7_60: [u8; 7] = [0x00, 0x10, 0x00, 0x15, 0x18, 0x01, 0x0f];
pub const CLOCK7_72: [u8; 7] = [0x00, 0x00, 0x00, 0x04, 0x05, 0x04, 0x06];

impl Rate {
    /// The set the kernel loads for a monitor code: 1 and 9 the 72 Hz set, 6 and 14 none, the rest the 60 Hz set.
    pub const fn for_monitor(code: u8) -> Option<Rate> {
        match code & 7 {
            6 => None,
            1 => Some(Rate::Hz72),
            _ => Some(Rate::Hz60),
        }
    }

    pub const fn clock7(self) -> [u8; 7] {
        match self {
            Rate::Hz60 => CLOCK7_60,
            Rate::Hz72 => CLOCK7_72,
        }
    }

    /// The set's cursor adjustments, as its file records them.
    pub const fn cursor_adjust(self) -> crate::cursor::Adjust {
        let (x, y) = self.expect().2;
        crate::cursor::Adjust { x: x as i32, y: y as i32 }
    }

    /// Byte counts of the four blocks, the clock selector, the cursor adjustments and the format id.
    const fn expect(self) -> ([u32; 4], u32, (u32, u32), u32) {
        match self {
            Rate::Hz60 => ([474, 50, 436, 50], 1, (250, 35), 1),
            Rate::Hz72 => ([400, 56, 384, 56], 2, (240, 34), 23),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Error {
    /// Not 2176 bytes.
    Size { got: usize },
    /// A block's byte count is not the one the page records for this rate.
    Block { index: usize, count: u32 },
    /// A header word (selector, geometry, format) differs from the page's value for this rate.
    Header { at: usize, found: u32 },
    /// The seven clock bytes (or the 17 below revision 4) differ from the page's.
    Clock,
}

#[derive(Clone, Copy, Debug)]
pub struct Timing<'a> {
    data: &'a [u8],
    pub rate: Rate,
}

fn be32(d: &[u8], at: usize) -> u32 {
    u32::from_be_bytes([d[at], d[at + 1], d[at + 2], d[at + 3]])
}

impl<'a> Timing<'a> {
    pub fn parse(data: &'a [u8], rate: Rate) -> Result<Self, Error> {
        if data.len() != FILE_BYTES {
            return Err(Error::Size { got: data.len() });
        }
        let (counts, selector, (cx, cy), format) = rate.expect();
        for (i, &(at, _)) in BLOCKS.iter().enumerate() {
            let n = be32(data, at);
            if n != counts[i] {
                return Err(Error::Block { index: i, count: n });
            }
        }
        // width, height, interlaced flag, cursor x and y adjustments
        let header = [(SELECTOR, selector), (GEOMETRY, 1280), (GEOMETRY + 4, 1024), (GEOMETRY + 8, 0), (GEOMETRY + 12, cx), (GEOMETRY + 16, cy), (FORMAT, format)];
        for (at, want) in header {
            if be32(data, at) != want {
                return Err(Error::Header { at, found: be32(data, at) });
            }
        }
        if data[CLOCK7..CLOCK7 + 7] != rate.clock7() || data[CLOCK17..CLOCK17 + 17] != crate::bringup::CLOCK_BELOW_4 {
            return Err(Error::Clock);
        }
        Ok(Timing { data, rate })
    }

    /// The four SRAM blocks: line list, frame table, cursor line list, cursor frame table.
    pub fn loads(&self) -> [Vc1Load<'a>; 4] {
        BLOCKS.map(|(at, addr)| Vc1Load { addr, data: &self.data[at + 4..at + 4 + be32(self.data, at) as usize] })
    }

    pub fn clock7(&self) -> [u8; 7] {
        self.rate.clock7()
    }
}

#[cfg(test)]
pub(crate) mod fixture {
    use super::*;
    use std::vec::Vec;

    /// A synthetic file with the page's layout and header values for `rate`; block bytes are a counter.
    pub fn build(rate: Rate) -> Vec<u8> {
        let (counts, selector, (cx, cy), format) = rate.expect();
        let mut v = std::vec![0u8; FILE_BYTES];
        for (i, &(at, _)) in BLOCKS.iter().enumerate() {
            v[at..at + 4].copy_from_slice(&counts[i].to_be_bytes());
            for k in 0..counts[i] as usize {
                v[at + 4 + k] = (k + i) as u8;
            }
        }
        let put = |v: &mut Vec<u8>, at: usize, w: u32| v[at..at + 4].copy_from_slice(&w.to_be_bytes());
        put(&mut v, SELECTOR, selector);
        v[CLOCK17..CLOCK17 + 17].copy_from_slice(&crate::bringup::CLOCK_BELOW_4);
        for (k, w) in [1280, 1024, 0, cx, cy].into_iter().enumerate() {
            put(&mut v, GEOMETRY + 4 * k, w);
        }
        put(&mut v, FORMAT, format);
        v[CLOCK7..CLOCK7 + 7].copy_from_slice(&rate.clock7());
        v
    }
}

#[cfg(test)]
mod tests {
    use super::fixture::build;
    use super::*;

    #[test]
    fn the_monitor_code_picks_the_rate_the_kernel_loads() {
        let got: std::vec::Vec<Option<Rate>> = [0, 1, 2, 6, 7, 9, 14, 15].into_iter().map(Rate::for_monitor).collect();
        use Rate::*;
        assert_eq!(got, [Some(Hz60), Some(Hz72), Some(Hz60), None, Some(Hz60), Some(Hz72), None, Some(Hz60)]);
    }

    #[test]
    fn a_file_of_the_pages_layout_splits_into_the_four_blocks_at_their_addresses() {
        for (rate, sizes) in [(Rate::Hz60, [474, 50, 436, 50]), (Rate::Hz72, [400, 56, 384, 56])] {
            let f = build(rate);
            let t = Timing::parse(&f, rate).unwrap();
            let l = t.loads();
            assert_eq!(l.map(|b| b.addr), [0x0000, 0x0800, 0x0400, 0x0900]);
            assert_eq!(l.map(|b| b.data.len()), sizes);
            // the first block starts 4 bytes into the file, after its count
            assert_eq!(l[0].data[..3], [0, 1, 2]);
            assert_eq!(l[1].data[0], 1);
            assert_eq!(t.clock7(), rate.clock7());
        }
    }

    #[test]
    fn a_wrong_size_rate_count_header_or_clock_is_refused() {
        let f = build(Rate::Hz60);
        assert_eq!(Timing::parse(&f[..2000], Rate::Hz60).err(), Some(Error::Size { got: 2000 }));
        // the 60 Hz file offered as the 72 Hz set: its first block count differs
        assert_eq!(Timing::parse(&f, Rate::Hz72).err(), Some(Error::Block { index: 0, count: 474 }));
        let mut g = f.clone();
        g[GEOMETRY + 7] = 0xff;
        assert_eq!(Timing::parse(&g, Rate::Hz60).err(), Some(Error::Header { at: GEOMETRY + 4, found: 0x4ff }));
        let mut c = f.clone();
        c[CLOCK7 + 3] ^= 1;
        assert_eq!(Timing::parse(&c, Rate::Hz60).err(), Some(Error::Clock));
        let mut n = f.clone();
        n[0x3bc..0x3c0].copy_from_slice(&200u32.to_be_bytes());
        assert_eq!(Timing::parse(&n, Rate::Hz60).err(), Some(Error::Block { index: 1, count: 200 }));
    }
}
