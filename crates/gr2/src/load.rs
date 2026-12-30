//! The HQ2 and GE7 microcode loaders, in the order and with the read-back the shipped loaders use.
use crate::image::{Image, Kind};
use crate::token::RECTCOPY_SLOT;
use crate::Window;
use gr2_defs::{ge7, hq2};
use mmio::Io;

/// Read-back masks of the two GE7 columns that keep fewer bits.
const MASK_D3: u32 = 0x7f;
const MASK_LOAD: u32 = 0x03df_ffff;
const STORE_WORDS: u32 = 0x1_0000;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Error {
    /// The image is not of the loader's kind.
    WrongKind,
    /// A word read back different; the offset is from the window base.
    ReadBack { off: u64 },
}

/// The five GE7 columns in the order a record's words are stored, the load word last, with their masks;
/// the file holds the words in the opposite order (offset 4 is the load word).
const GE7_COLUMNS: [(u64, u32); 5] = [
    (ge7::ucode_d0::OFFSET, u32::MAX),
    (ge7::ucode_d1::OFFSET, u32::MAX),
    (ge7::ucode_d2::OFFSET, u32::MAX),
    (ge7::ucode_d3::OFFSET, MASK_D3),
    (hq2::ge7_load_ucode::OFFSET, MASK_LOAD),
];

fn check<B: Io>(win: &Window, b: &mut B, off: u64, want: u32, mask: u32) -> Result<(), Error> {
    if win.rd(b, off) & mask != want & mask {
        return Err(Error::ReadBack { off });
    }
    Ok(())
}

const COPY_UCODE: u64 = hq2::ucode_store::OFFSET + 4 * RECTCOPY_SLOT as u64;

/// Whether the loaded HQ2 image has the copy routine.
pub fn has_copy<B: Io>(win: &Window, b: &mut B) -> bool {
    win.rd(b, COPY_UCODE) != 0
}

/// The sixteen jump-table words, then each record's word at `+0x60000 + 4 * address`, each read back whole.
pub fn load_hq2<B: Io>(win: &Window, b: &mut B, img: &Image<'_>) -> Result<(), Error> {
    if img.kind != Kind::Hq2 {
        return Err(Error::WrongKind);
    }
    for i in 0..16u64 {
        let off = hq2::attr_jump::OFFSET + 4 * i;
        win.wr(b, off, img.const_word(i as usize));
        check(win, b, off, img.const_word(i as usize), u32::MAX)?;
    }
    for r in img.records() {
        let off = hq2::ucode_store::OFFSET + 4 * r.addr as u64;
        win.wr(b, off, r.words[0]);
        check(win, b, off, r.words[0], u32::MAX)?;
    }
    // an earlier image's copy routine would answer [`has_copy`] for this one
    if !img.has_copy() {
        win.wr(b, COPY_UCODE, 0);
        check(win, b, COPY_UCODE, 0, u32::MAX)?;
    }
    Ok(())
}

/// 512 constants words to shared RAM and read back, the microstore cleared, every record stored, then a
/// second walk comparing all five columns under their masks.
pub fn load_ge7<B: Io>(win: &Window, b: &mut B, img: &Image<'_>) -> Result<(), Error> {
    if img.kind != Kind::Ge7 {
        return Err(Error::WrongKind);
    }
    for i in 0..512u64 {
        win.wr(b, ge7::shared_ram::OFFSET + 4 * i, img.const_word(i as usize));
    }
    for i in 0..512u64 {
        check(win, b, ge7::shared_ram::OFFSET + 4 * i, img.const_word(i as usize), u32::MAX)?;
    }
    for a in 0..STORE_WORDS {
        win.wr(b, hq2::gepc::OFFSET, a);
        for (off, _) in GE7_COLUMNS {
            win.wr(b, off, 0);
        }
    }
    for r in img.records() {
        win.wr(b, hq2::gepc::OFFSET, r.addr as u32);
        for (k, (off, _)) in GE7_COLUMNS.iter().enumerate() {
            win.wr(b, *off, r.words[4 - k]);
        }
    }
    for r in img.records() {
        win.wr(b, hq2::gepc::OFFSET, r.addr as u32);
        for (k, (off, mask)) in GE7_COLUMNS.iter().enumerate() {
            check(win, b, *off, r.words[4 - k], *mask)?;
        }
    }
    Ok(())
}

#[cfg(test)]
pub(crate) mod rig {
    use super::*;
    use std::collections::BTreeMap;

    /// The GE7 microstore as the loaders see it: columns indexed by the address last stored to `gepc`,
    /// read back under the real masks. Everything else is a plain register file.
    #[derive(Default)]
    pub struct Board {
        pub regs: BTreeMap<u64, u32>,
        cols: BTreeMap<(u32, u64), u32>,
        gepc: u32,
    }

    impl Board {
        pub fn store(&mut self, pa: u64, v: u32) {
            if pa == hq2::gepc::OFFSET {
                self.gepc = v;
            }
            match GE7_COLUMNS.iter().find(|c| c.0 == pa) {
                Some(_) => {
                    self.cols.insert((self.gepc, pa), v);
                }
                None => {
                    self.regs.insert(pa, v);
                }
            }
        }

        pub fn load(&self, pa: u64) -> u32 {
            match GE7_COLUMNS.iter().find(|c| c.0 == pa) {
                Some(&(_, mask)) => self.cols.get(&(self.gepc, pa)).copied().unwrap_or(0) & mask,
                None => self.regs.get(&pa).copied().unwrap_or(0),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::rig::Board;
    use super::*;
    use crate::image::fixture::*;
    use crate::Lane;
    use std::vec::Vec;

    const WIN: Window = Window { base: 0, lane: Lane::Through };
    const COPY_WORD: u64 = 0x60000 + 4 * 409;

    #[derive(Default)]
    struct Rig {
        b: Board,
        log: Vec<(bool, u64, u32)>,
    }

    impl Io for Rig {
        fn io_read(&mut self, pa: u64, _: u8) -> u64 {
            self.log.push((false, pa, 0));
            self.b.load(pa) as u64
        }
        fn io_write(&mut self, pa: u64, _: u8, v: u64) {
            self.log.push((true, pa, v as u32));
            self.b.store(pa, v as u32);
        }
        fn sync(&mut self) {}
    }

    /// The PROM's own console may have run first: its copy routine's word must not survive the kernel pair's load.
    #[test]
    fn a_load_without_the_copy_slot_clears_it() {
        let raw = build(Kind::Hq2, &hq2_recs());
        let mut r = Rig::default();
        r.b.store(COPY_WORD, 0x6275);
        load_hq2(&WIN, &mut r, &Image::parse(Kind::Hq2, &raw).unwrap()).unwrap();
        assert!(!has_copy(&WIN, &mut r));
        let raw = build(Kind::Hq2, &[(409, [0x6275, 0, 0, 0, 0])]);
        load_hq2(&WIN, &mut r, &Image::parse(Kind::Hq2, &raw).unwrap()).unwrap();
        assert!(has_copy(&WIN, &mut r));
    }

    #[test]
    fn hq2_loads_the_table_then_each_record_and_reads_each_word_back() {
        let raw = build(Kind::Hq2, &hq2_recs());
        let img = Image::parse(Kind::Hq2, &raw).unwrap();
        let mut r = Rig::default();
        load_hq2(&WIN, &mut r, &img).unwrap();
        let mut want = Vec::new();
        for i in 0..16u64 {
            want.push((true, 0x6a000 + 4 * i, 0x1000_0000 + i as u32));
            want.push((false, 0x6a000 + 4 * i, 0));
        }
        for (a, w) in hq2_recs() {
            want.push((true, 0x60000 + 4 * a as u64, w[0]));
            want.push((false, 0x60000 + 4 * a as u64, 0));
        }
        want.extend([(true, COPY_WORD, 0), (false, COPY_WORD, 0)]);
        assert_eq!(r.log, want);
    }

    #[test]
    fn ge7_stores_columns_in_order_and_verifies_under_the_masks() {
        let raw = build(Kind::Ge7, &ge7_recs());
        let img = Image::parse(Kind::Ge7, &raw).unwrap();
        let mut r = Rig::default();
        load_ge7(&WIN, &mut r, &img).unwrap();
        let log = &r.log;
        let (consts, rest) = log.split_at(1024);
        assert_eq!((consts[0], consts[1], consts[512]), ((true, 0, 0x1000_0000), (true, 4, 0x1000_0001), (false, 0, 0)));
        // clear: 65,536 addresses, each a gepc store and five zero stores
        let (clear, rest) = rest.split_at(65_536 * 6);
        assert_eq!(&clear[..6], [(true, 0x6a070, 0), (true, 0x683e0, 0), (true, 0x683e4, 0), (true, 0x683e8, 0), (true, 0x683ec, 0), (true, 0x6a064, 0)]);
        assert_eq!(clear[6 * 0xffff].2, 0xffff);
        // records: the file's last word goes to 0x683e0, its first to 0x6a064
        assert_eq!(&rest[..12], [(true, 0x6a070, 0), (true, 0x683e0, 5), (true, 0x683e4, 4), (true, 0x683e8, 3), (true, 0x683ec, 2), (true, 0x6a064, 1), (true, 0x6a070, 0x102), (true, 0x683e0, 0x03df_ffff), (true, 0x683e4, 0x7f), (true, 0x683e8, 0xdead_beef), (true, 0x683ec, 0x1020_3040), (true, 0x6a064, 0x0a0b_0c0d)]);
        // verify walk: address, then five reads
        assert_eq!(rest[12], (true, 0x6a070, 0));
        assert_eq!(rest[13..18].iter().map(|e| (e.0, e.1)).collect::<Vec<_>>(), [(false, 0x683e0), (false, 0x683e4), (false, 0x683e8), (false, 0x683ec), (false, 0x6a064)]);
        assert_eq!(rest.len(), 24);
    }

    #[test]
    fn a_read_back_that_differs_fails_the_load() {
        let raw = build(Kind::Hq2, &hq2_recs());
        let img = Image::parse(Kind::Hq2, &raw).unwrap();
        struct Flaky(Board);
        impl Io for Flaky {
            fn io_read(&mut self, pa: u64, _: u8) -> u64 {
                (self.0.load(pa) & 0xffff) as u64
            }
            fn io_write(&mut self, pa: u64, _: u8, v: u64) {
                self.0.store(pa, v as u32);
            }
            fn sync(&mut self) {}
        }
        assert_eq!(load_hq2(&WIN, &mut Flaky(Board::default()), &img), Err(Error::ReadBack { off: 0x6a000 + 0 }));
        let ge = build(Kind::Ge7, &ge7_recs());
        let gi = Image::parse(Kind::Ge7, &ge).unwrap();
        assert_eq!(load_hq2(&WIN, &mut Rig::default(), &gi), Err(Error::WrongKind));
        assert_eq!(load_ge7(&WIN, &mut Rig::default(), &img), Err(Error::WrongKind));
    }
}
