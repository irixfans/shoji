extern crate std;
use std::collections::HashMap;
use std::vec;
use std::vec::Vec;

use crate::backend::Backend;
use crate::cmap;
use crate::newport::*;
use crate::newport_cfg::{self, DisplayConfig};
use crate::rex3::{self, dcb, reg, Rex3, Timeout, GO};
use crate::vc2;
use crate::xmap9;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Op {
    R32(u32),
    W32(u32, u32),
}

/// REX3 with just enough behind its display bus for the tests: the VC2's
/// registers, the colour map and the XMAP9 mode table, decoded from the
/// DCBMODE word in force when DCBDATA0 is written.
struct Fake {
    ops: Vec<Op>,
    dcbmode: u32,
    vc2: [u16; 32],
    vc2_index: u8,
    cmap: HashMap<u16, [u8; 3]>,
    cmap_addr: u16,
    xmap_modes: HashMap<u32, u32>,
    xmap_writes: Vec<(u32, u32)>,
    /// FIFO-available answers still to give before the XMAP9 reports a free slot.
    fifo_busy_reads: u32,
    busy: bool,
}

impl Fake {
    fn new() -> Self {
        Fake {
            ops: Vec::new(),
            dcbmode: 0xf << 7,
            vc2: [0; 32],
            vc2_index: 0,
            cmap: HashMap::new(),
            cmap_addr: 0,
            xmap_modes: HashMap::new(),
            xmap_writes: Vec::new(),
            fifo_busy_reads: 0,
            busy: false,
        }
    }

    fn slave(&self) -> u32 {
        self.dcbmode >> 7 & 0xf
    }
    fn crs(&self) -> u32 {
        self.dcbmode >> 4 & 7
    }

    fn dcb_data(&mut self, v: u32) {
        let (slave, crs, width) = (self.slave(), self.crs(), self.dcbmode & 3);
        match (slave, crs, width) {
            (dcb::VC2, 0, dcb::W3) => {
                self.vc2_index = (v >> 24) as u8;
                self.vc2[self.vc2_index as usize] = (v >> 8) as u16;
            }
            (dcb::VC2, 0, dcb::W1) => self.vc2_index = (v >> 24) as u8,
            (dcb::CMAP_ALL, 0, dcb::W2) => {
                assert!(self.dcbmode & dcb::SWAP_ENDIAN != 0 && self.dcbmode & dcb::CRS_INC != 0);
                // SWAP_ENDIAN reverses the pair on the wire: low byte to CRS 0, high byte to CRS 1
                self.cmap_addr = u16::from_le_bytes([(v >> 16) as u8, (v >> 24) as u8]);
            }
            (dcb::CMAP_ALL, 2, dcb::W3) => {
                self.cmap.insert(self.cmap_addr, [(v >> 24) as u8, (v >> 16) as u8, (v >> 8) as u8]);
                self.cmap_addr += 1;
            }
            (dcb::XMAP_ALL, xmap9::crs::MODE_TABLE, dcb::W4) => {
                self.xmap_modes.insert(v >> 24, v & 0xff_ffff);
                self.xmap_writes.push((v >> 24, v & 0xff_ffff));
            }
            (dcb::XMAP_ALL, crs, dcb::W1) => self.xmap_writes.push((0x100 | crs, v >> 24)),
            other => panic!("unexpected DCB write {other:?} {v:#x}"),
        }
    }

    fn dcb_read(&mut self) -> u32 {
        let (slave, crs, width) = (self.slave(), self.crs(), self.dcbmode & 3);
        match (slave, crs, width) {
            (dcb::VC2, 1, dcb::W2) => {
                // a 16-bit read comes back in both halves
                let v = self.vc2[self.vc2_index as usize] as u32;
                v << 16 | v
            }
            (dcb::XMAP0 | dcb::XMAP1, xmap9::crs::FIFO_AVAIL, dcb::W1) => {
                if self.fifo_busy_reads > 0 {
                    self.fifo_busy_reads -= 1;
                    0
                } else {
                    2 << 24
                }
            }
            other => panic!("unexpected DCB read {other:?}"),
        }
    }
}

impl Backend for Fake {
    fn read8(&mut self, off: u32) -> u8 {
        panic!("byte read {off:#x}");
    }
    fn write8(&mut self, off: u32, _: u8) {
        panic!("byte write {off:#x}");
    }
    fn read32(&mut self, off: u32) -> u32 {
        self.ops.push(Op::R32(off));
        match off {
            reg::USER_STATUS => {
                if self.busy {
                    1 << 3
                } else {
                    0
                }
            }
            reg::DCBDATA0 => self.dcb_read(),
            _ => panic!("read {off:#x}"),
        }
    }
    fn write32(&mut self, off: u32, v: u32) {
        assert_eq!(off % 4, 0);
        self.ops.push(Op::W32(off, v));
        match off {
            reg::DCBMODE => self.dcbmode = v,
            reg::DCBDATA0 => self.dcb_data(v),
            _ => {}
        }
    }
    fn sync(&mut self) {}
    fn stall_us(&mut self, _: u32) {}
}

fn writes(ops: &[Op]) -> Vec<(u32, u32)> {
    ops.iter().filter_map(|o| if let Op::W32(a, v) = *o { Some((a, v)) } else { None }).collect()
}

fn pos(w: &[(u32, u32)], want: (u32, u32)) -> usize {
    w.iter().position(|&x| x == want).unwrap_or_else(|| panic!("no write {want:x?}"))
}

#[test]
fn mode_set_enables_video_then_loads_every_mode_entry() {
    let mut n = Newport::new(Fake::new());
    // a firmware state with the hardware cursor on and the interlace bit set
    n.rex.b.vc2[vc2::ireg::CONTROL as usize] = vc2::ctrl::CURSOR_ENABLE | 0x40;
    n.set_mode().unwrap();
    let f = &n.rex.b;
    assert_eq!(f.vc2[vc2::ireg::CONTROL as usize], 0x40 | 0x02 | 0x04 | 0x08 | 0x10);
    assert_eq!(f.xmap_modes.len(), 32);
    assert!(f.xmap_modes.values().all(|&m| m == 0x404));
    // cursor colour-map base, then entries 0..31 in order, then the mode index
    let mut want: Vec<(u32, u32)> = vec![(0x103, 0)];
    want.extend((0..32).map(|e| (e, 0x404)));
    want.push((0x107, 0));
    assert_eq!(f.xmap_writes, want);

    let w = writes(&f.ops);
    // the control register is written before the XMAP9 and the REX3 state follows
    let ctrl = w.iter().position(|&(a, v)| a == reg::DCBDATA0 && v >> 24 == 0x10).unwrap();
    assert!(ctrl < pos(&w, (reg::DCBMODE, dcb::mode(dcb::XMAP_ALL, 5, dcb::cycles(12, 12, 0)))));
    for (r, v) in [(reg::CLIPMODE, 0x1e00), (reg::XYWIN, 0x1000_1000), (reg::TOPSCAN, 0x3ff), (reg::WRMASK, !0), (reg::DRAWMODE1, 0x3000_7109)] {
        assert!(w.contains(&(r, v)), "{r:#x} = {v:#x}");
    }
    assert!(pos(&w, (reg::DCBMODE, dcb::mode(dcb::XMAP_ALL, 5, dcb::cycles(12, 12, 0)))) < pos(&w, (reg::XYWIN, 0x1000_1000)));
}

#[test]
fn mode_set_waits_for_a_free_xmap_fifo_slot() {
    let mut n = Newport::new(Fake::new());
    n.rex.b.fifo_busy_reads = 5;
    n.set_mode().unwrap();
    assert_eq!(n.rex.b.xmap_modes.len(), 32);
    let mut n = Newport::new(Fake::new());
    n.rex.b.fifo_busy_reads = u32::MAX;
    assert_eq!(n.set_mode(), Err(Timeout));
}

#[test]
fn mode_set_gives_up_on_a_busy_engine() {
    let mut n = Newport::new(Fake::new());
    n.rex.b.busy = true;
    assert_eq!(n.set_mode(), Err(Timeout));
    assert!(n.rex.b.xmap_modes.is_empty());
}

#[test]
fn palette_entry_is_an_address_write_then_one_rgb_write() {
    let mut r = Rex3::new(Fake::new());
    cmap::set_entry(&mut r, 0x123, [1, 2, 3]).unwrap();
    let w = writes(&r.b.ops);
    let proto = dcb::cycles(1, 1, 4);
    assert_eq!(
        w,
        vec![
            (reg::DCBMODE, dcb::mode(dcb::CMAP_ALL, 0, proto | dcb::SWAP_ENDIAN | dcb::CRS_INC | dcb::W2)),
            (reg::DCBDATA0, 0x0123_0000),
            (reg::DCBMODE, dcb::mode(dcb::CMAP_ALL, 2, proto | dcb::W3)),
            (reg::DCBDATA0, 0x0102_0300),
        ]
    );
    assert_eq!(r.b.cmap[&0x123], [1, 2, 3]);
}

#[test]
fn palette_load_covers_a_range_and_the_console_palette_restores_16() {
    let mut n = Newport::new(Fake::new());
    let ramp: Vec<[u8; 3]> = (0..=255).map(|i| [i, 255 - i, i / 2]).collect();
    n.load_palette(0, ramp).unwrap();
    assert_eq!(n.rex.b.cmap.len(), 256);
    assert_eq!(n.rex.b.cmap[&200], [200, 55, 100]);
    n.restore_console_palette().unwrap();
    assert_eq!(n.rex.b.cmap[&15], [0xff, 0xff, 0xff]);
    assert_eq!(n.rex.b.cmap[&1], [0xaa, 0, 0]);
    assert_eq!(n.rex.b.cmap[&16], [16, 239, 8]);
}

#[test]
fn vc2_registers_move_as_index_then_value() {
    let mut r = Rex3::new(Fake::new());
    vc2::write_ireg(&mut r, 0x10, 0xabcd);
    assert_eq!(r.b.vc2[0x10], 0xabcd);
    assert_eq!(vc2::read_ireg(&mut r, 0x10), 0xabcd);
}

fn geometry() -> Geometry {
    Geometry { width: 8, height: 64 }
}

/// A shadow of distinct bytes and a copy that matches it.
fn buffers(geo: Geometry) -> (Vec<u32>, Vec<u32>) {
    let bytes: Vec<u8> = (0..geo.bytes()).map(|i| (i * 7 + 1) as u8).collect();
    let words: Vec<u32> = bytes.chunks(4).map(|c| u32::from_le_bytes(c.try_into().unwrap())).collect();
    (words.clone(), words)
}

fn pixels(ops: &[Op]) -> Vec<u32> {
    writes(ops).into_iter().filter(|&(a, _)| a == reg::HOSTRW0 | GO).map(|(_, v)| v).collect()
}

#[test]
fn band_push_sends_each_pixel_in_the_top_byte_of_a_word_in_memory_order() {
    let geo = geometry();
    let (shadow, mut copy) = buffers(geo);
    copy.iter_mut().for_each(|w| *w = 0);
    let mut r = Rex3::new(Fake::new());
    unsafe { push_band(&mut r, geo, shadow.as_ptr(), copy.as_mut_ptr(), 2).unwrap() };

    let w = writes(&r.b.ops);
    // 16 rows of 8 pixels; the band is rows 32..48
    let first = 32 * 8;
    let want: Vec<u32> = (first..first + 16 * 8).map(|i| (((i * 7 + 1) as u8) as u32) << 24).collect();
    assert_eq!(pixels(&r.b.ops), want);
    // the setup is block draw with host colour, the band's corners, then the pixels
    let setup = &w[..w.len() - want.len()];
    assert_eq!(
        setup,
        &[
            (reg::DRAWMODE1, 0x3000_7109),
            (reg::DRAWMODE0, 0x46),
            (reg::XYSTARTI, 32),
            (reg::XYENDI, 7 << 16 | 47),
            (reg::SETUP, 0),
        ]
    );
    // only that band reached the copy
    let band_words = geo.band_words();
    assert_eq!(&copy[2 * band_words..3 * band_words], &shadow[2 * band_words..3 * band_words]);
    assert!(copy[..2 * band_words].iter().all(|&w| w == 0));
}

#[test]
fn the_display_path_makes_only_aligned_word_accesses() {
    // Backend has no doubleword access; the fake also refuses byte accesses.
    let geo = geometry();
    let (shadow, mut copy) = buffers(geo);
    copy.iter_mut().for_each(|w| *w = 0);
    let mut n = Newport::new(Fake::new());
    n.set_mode().unwrap();
    n.restore_console_palette().unwrap();
    let mut rf = Refresher::new(geo);
    rf.invalidate();
    unsafe { rf.run(&mut n.rex, shadow.as_ptr(), copy.as_mut_ptr(), 4, 4).unwrap() };
    assert!(n.rex.b.ops.iter().all(|o| matches!(o, Op::R32(a) | Op::W32(a, _) if a % 4 == 0)));
}

fn pushed_bands(ops: &[Op]) -> Vec<u32> {
    writes(ops).into_iter().filter(|&(a, _)| a == reg::XYSTARTI).map(|(_, y)| y / BAND_ROWS).collect()
}

#[test]
fn only_changed_bands_are_pushed() {
    let geo = geometry();
    let (mut shadow, mut copy) = buffers(geo);
    let mut rf = Refresher::new(geo);
    let mut r = Rex3::new(Fake::new());
    let p = unsafe { rf.run(&mut r, shadow.as_ptr(), copy.as_mut_ptr(), 4, 4).unwrap() };
    assert_eq!(p, Pass { scanned: 4, pushed: 0 });
    assert!(r.b.ops.is_empty(), "a clean screen costs no register access");

    // one pixel in band 1 and one in band 3
    shadow[geo.band_words() + 3] ^= 0x100;
    shadow[3 * geo.band_words()] ^= 1;
    let p = unsafe { rf.run(&mut r, shadow.as_ptr(), copy.as_mut_ptr(), 4, 4).unwrap() };
    assert_eq!(p, Pass { scanned: 4, pushed: 2 });
    assert_eq!(pushed_bands(&r.b.ops), vec![1, 3]);
    assert_eq!(shadow, copy);

    r.b.ops.clear();
    unsafe { rf.run(&mut r, shadow.as_ptr(), copy.as_mut_ptr(), 4, 4).unwrap() };
    assert!(r.b.ops.is_empty());
}

#[test]
fn a_change_in_the_last_pixel_of_a_band_is_seen() {
    let geo = geometry();
    let (mut shadow, mut copy) = buffers(geo);
    let last = 2 * geo.band_words() - 1;
    shadow[last] ^= 0x8000_0000;
    let mut r = Rex3::new(Fake::new());
    let mut rf = Refresher::new(geo);
    unsafe { rf.run(&mut r, shadow.as_ptr(), copy.as_mut_ptr(), 4, 4).unwrap() };
    assert_eq!(pushed_bands(&r.b.ops), vec![1]);
}

#[test]
fn passes_are_bounded_and_resume_where_they_stopped() {
    let geo = geometry();
    let (mut shadow, mut copy) = buffers(geo);
    for b in 0..4 {
        shadow[b * geo.band_words()] ^= 1;
    }
    let mut r = Rex3::new(Fake::new());
    let mut rf = Refresher::new(geo);
    // scan two bands, push at most one
    let p = unsafe { rf.run(&mut r, shadow.as_ptr(), copy.as_mut_ptr(), 2, 1).unwrap() };
    assert_eq!(p, Pass { scanned: 1, pushed: 1 });
    assert_eq!(pushed_bands(&r.b.ops), vec![0]);
    // the next pass starts at band 1 and does not rescan band 0
    let p = unsafe { rf.run(&mut r, shadow.as_ptr(), copy.as_mut_ptr(), 2, 1).unwrap() };
    assert_eq!(p, Pass { scanned: 1, pushed: 1 });
    for _ in 0..2 {
        unsafe { rf.run(&mut r, shadow.as_ptr(), copy.as_mut_ptr(), 2, 1).unwrap() };
    }
    assert_eq!(pushed_bands(&r.b.ops), vec![0, 1, 2, 3]);
    assert_eq!(shadow, copy);
}

#[test]
fn the_scan_cursor_wraps_around_the_screen() {
    let geo = geometry();
    let (mut shadow, mut copy) = buffers(geo);
    let mut r = Rex3::new(Fake::new());
    let mut rf = Refresher::new(geo);
    for _ in 0..3 {
        unsafe { rf.run(&mut r, shadow.as_ptr(), copy.as_mut_ptr(), 3, 1).unwrap() };
    }
    // 9 bands scanned from 0: the cursor is on band 1 and sees a change there
    shadow[geo.band_words()] ^= 1;
    unsafe { rf.run(&mut r, shadow.as_ptr(), copy.as_mut_ptr(), 1, 1).unwrap() };
    assert_eq!(pushed_bands(&r.b.ops), vec![1]);
}

#[test]
fn invalidate_repushes_everything_even_when_nothing_changed() {
    let geo = geometry();
    let (shadow, mut copy) = buffers(geo);
    let mut r = Rex3::new(Fake::new());
    let mut rf = Refresher::new(geo);
    rf.invalidate();
    let p = unsafe { rf.run(&mut r, shadow.as_ptr(), copy.as_mut_ptr(), 4, 4).unwrap() };
    assert_eq!(p, Pass { scanned: 4, pushed: 4 });
    assert_eq!(pushed_bands(&r.b.ops), vec![0, 1, 2, 3]);
}

#[test]
fn a_busy_engine_leaves_the_band_for_the_next_pass() {
    let geo = geometry();
    let (mut shadow, mut copy) = buffers(geo);
    shadow[0] ^= 1;
    let mut r = Rex3::new(Fake::new());
    let mut rf = Refresher::new(geo);
    r.b.busy = true;
    assert_eq!(unsafe { rf.run(&mut r, shadow.as_ptr(), copy.as_mut_ptr(), 4, 4) }, Err(Timeout));
    r.b.busy = false;
    r.b.ops.clear();
    unsafe { rf.run(&mut r, shadow.as_ptr(), copy.as_mut_ptr(), 4, 4).unwrap() };
    assert_eq!(pushed_bands(&r.b.ops), vec![0]);
}

#[test]
fn the_indy_screen_is_64_bands_of_16_lines() {
    assert!(Geometry::INDY.valid());
    assert_eq!(Geometry::INDY.bands(), 64);
    assert_eq!(Geometry::INDY.bytes(), 1280 * 1024);
    assert!(!Geometry { width: 1282, height: 1024 }.valid());
    assert!(!Geometry { width: 1280, height: 1088 }.valid());
}

fn block(words: &[u32]) -> Vec<u8> {
    words.iter().flat_map(|w| w.to_le_bytes()).collect()
}

/// A full resource descriptor: interface type, bus number, list header, then
/// the descriptors given as (type, extra data).
fn full(descs: &[(u8, Vec<u8>)]) -> Vec<u8> {
    let mut v = block(&[0, 0]); // interface type, bus number
    v.extend([1u8, 0, 1, 0]); // version, revision
    v.extend(block(&[descs.len() as u32]));
    for (t, data) in descs {
        let mut d = vec![*t, 0, 0, 0];
        d.extend(block(&[data.len() as u32, 0, 0]));
        v.extend(d);
        v.extend(data);
    }
    v
}

const DISPLAY: [u32; 9] = [1, 0x1f0f_0000, 1280, 1024, 8, 8, 0x404, 0x0100_0000, 0x0014_0000];

#[test]
fn display_config_is_read_from_the_device_specific_block() {
    let cfg = full(&[(3, vec![0; 0]), (5, block(&DISPLAY))]);
    assert_eq!(
        newport_cfg::parse(&cfg),
        Some(DisplayConfig {
            rex3_base: 0x1f0f_0000,
            width: 1280,
            height: 1024,
            bits_per_pixel: 8,
            bitplanes: 8,
            xmap_mode: 0x404,
            shadow_base: 0x0100_0000,
            shadow_size: 0x14_0000,
        })
    );
}

#[test]
fn display_config_rejects_other_versions_and_short_data() {
    let mut other = DISPLAY;
    other[0] = 2;
    assert_eq!(newport_cfg::parse(&full(&[(5, block(&other))])), None);
    assert_eq!(newport_cfg::parse(&full(&[(5, block(&DISPLAY[..8]))])), None);
    assert_eq!(newport_cfg::parse(&full(&[])), None);
    assert_eq!(newport_cfg::parse(&[0u8; 4]), None);
    // a descriptor that claims more data than there is
    let mut cut = full(&[(5, block(&DISPLAY))]);
    cut.truncate(cut.len() - 4);
    assert_eq!(newport_cfg::parse(&cut), None);
}

#[test]
fn the_bare_list_the_loader_holds_parses_like_the_full_descriptor() {
    let cfg = full(&[(5, block(&DISPLAY))]);
    assert_eq!(newport_cfg::parse_list(&cfg[newport_cfg::FULL_PREFIX..]), newport_cfg::parse(&cfg));
    assert!(newport_cfg::parse_list(&cfg[newport_cfg::FULL_PREFIX..]).is_some());
}

#[test]
fn the_hal_window_reaches_rex3_by_physical_address() {
    let mut w = rex3::Window(crate::rec::Recorder::new());
    w.write32(reg::XYSTARTI, 7);
    assert_eq!(w.0.writes32(), [(rex3::INDY_BASE + reg::XYSTARTI, 7)]);
}
