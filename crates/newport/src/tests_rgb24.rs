//! The mode set in 24-bit RGB against a REX3 with the display chips behind it modelled just far enough.
use std::collections::HashMap;
use std::vec::Vec;

use mmio::Block;

use crate::rex3::{dcb, reg, Lanes};
use crate::{xmap9, Depth, Newport, SetModeError};

struct Fake {
    lanes: Lanes,
    mode: u32,
    vc2: [u16; 32],
    vc2_index: u8,
    cmap: HashMap<u16, [u8; 3]>,
    cmap_addr: u16,
    xmap_modes: Vec<(u32, u32)>,
    crs3: u8,
    cmap_rev: u8,
    xmap_cfg: u8,
    stores: Vec<(u32, u32)>,
}

impl Fake {
    fn board(cmap_rev: u8, xmap_cfg: u8) -> Self {
        Fake {
            lanes: Lanes::Fixed,
            mode: 0,
            vc2: [0; 32],
            vc2_index: 0,
            cmap: HashMap::new(),
            cmap_addr: 0,
            xmap_modes: Vec::new(),
            crs3: 0xe7,
            cmap_rev,
            xmap_cfg,
            stores: Vec::new(),
        }
    }
    fn xl24() -> Self {
        Fake::board(0x32, 0x01)
    }
}

impl Block for Fake {
    fn read8(&mut self, off: u32) -> u8 {
        panic!("byte read {off:#x}");
    }
    fn write8(&mut self, off: u32, _: u8) {
        panic!("byte write {off:#x}");
    }
    fn read32(&mut self, off: u32) -> u32 {
        match off {
            reg::USER_STATUS => 0,
            reg::DCBDATA0 => {
                let (slave, crs, width) = (self.mode >> 7 & 0xf, self.mode >> 4 & 7, self.mode & 3);
                let word = match (slave, crs, width) {
                    (dcb::XMAP0, 3, dcb::W1) => (self.crs3 as u32) << 24,
                    (dcb::XMAP0, 0, dcb::W1) => (self.xmap_cfg as u32) << 24,
                    (dcb::CMAP0, 6, dcb::W1) => (self.cmap_rev as u32) << 24,
                    (dcb::XMAP0 | dcb::XMAP1, xmap9::crs::FIFO_AVAIL, dcb::W1) => 2 << 24,
                    (dcb::VC2, 1, dcb::W2) => {
                        let v = self.vc2[self.vc2_index as usize] as u32;
                        v << 16 | v
                    }
                    other => panic!("read {other:?}"),
                };
                self.lanes.word(word)
            }
            _ => panic!("read {off:#x}"),
        }
    }
    fn write32(&mut self, off: u32, v: u32) {
        self.stores.push((off, v));
        match off {
            reg::DCBMODE => self.mode = v,
            reg::DCBDATA0 => {
                let (slave, crs, width) = (self.mode >> 7 & 0xf, self.mode >> 4 & 7, self.mode & 3);
                let v = self.lanes.unword(v);
                match (slave, crs, width) {
                    (dcb::XMAP0, 3, dcb::W1) => self.crs3 = (v >> 24) as u8,
                    (dcb::VC2, 0, dcb::W3) => {
                        self.vc2_index = (v >> 24) as u8;
                        self.vc2[self.vc2_index as usize] = (v >> 8) as u16;
                    }
                    (dcb::VC2, 0, dcb::W1) => self.vc2_index = (v >> 24) as u8,
                    (dcb::CMAP_ALL, 0, dcb::W2) => self.cmap_addr = u16::from_le_bytes([(v >> 16) as u8, (v >> 24) as u8]),
                    (dcb::CMAP_ALL, 2, dcb::W3) => {
                        self.cmap.insert(self.cmap_addr, [(v >> 24) as u8, (v >> 16) as u8, (v >> 8) as u8]);
                        self.cmap_addr += 1;
                    }
                    (dcb::XMAP_ALL, xmap9::crs::MODE_TABLE, dcb::W4) => self.xmap_modes.push((v >> 24, v & 0xff_ffff)),
                    (dcb::XMAP_ALL, _, dcb::W1) => {}
                    other => panic!("write {other:?} {v:#x}"),
                }
            }
            _ => {}
        }
    }
    fn sync(&mut self) {}
    fn stall_us(&mut self, _: u32) {}
}

fn last(f: &Fake, r: u32) -> Option<u32> {
    f.stores.iter().rev().find(|s| s.0 == r).map(|s| s.1)
}

#[test]
fn rgb24_sets_every_mode_entry_loads_the_identity_ramp_and_the_host_pixel_state() {
    for lanes in [Lanes::Fixed, Lanes::Numeric] {
        let mut n = Newport::new(Fake { lanes, ..Fake::xl24() });
        n.set_mode_depth(Depth::Rgb24).unwrap();
        assert_eq!(n.depth, Depth::Rgb24);
        let f = &n.rex.b;
        assert_eq!(f.xmap_modes, (0..32).map(|e| (e, 0xf04)).collect::<Vec<_>>());
        for i in 0..=255u8 {
            assert_eq!(f.cmap[&(0x1f00 + i as u16)], [i; 3]);
        }
        assert_eq!(last(f, reg::WRMASK), Some(0xff_ffff));
        assert_eq!(last(f, reg::DRAWMODE1), Some(0x3000_f319));
        assert_eq!(f.crs3, 0);
    }
}

#[test]
fn rgb24_loads_its_ramp_before_the_first_mode_entry_goes_live() {
    let mut n = Newport::new(Fake::xl24());
    n.set_mode_depth(Depth::Rgb24).unwrap();
    // the ramp's last entry is a colour-map data word; the first mode entry is an XMAP mode-table write
    let f = &n.rex.b;
    let ramp_end = f.stores.iter().rposition(|&(a, v)| a == reg::DCBMODE && v >> 7 & 0xf == dcb::CMAP_ALL).unwrap();
    let first_mode = f.stores.iter().position(|&(a, v)| a == reg::DCBMODE && v >> 7 & 0xf == dcb::XMAP_ALL && v >> 4 & 7 == 5).unwrap();
    assert!(ramp_end < first_mode);
}

#[test]
fn rgb24_is_refused_before_anything_is_written_unless_the_board_has_24_planes() {
    // an 8-plane colour map, a board revision with no depth bit, and a firmware that configured an 8-bit system
    for (cmap_rev, xmap_cfg) in [(0xb2, 0x05), (0x92, 0x01), (0x32, 0x05), (0xb2, 0x01)] {
        let mut n = Newport::new(Fake::board(cmap_rev, xmap_cfg));
        assert_eq!(n.set_mode_depth(Depth::Rgb24), Err(SetModeError::NoRgb24), "{cmap_rev:#x} {xmap_cfg:#x}");
        let f = &n.rex.b;
        assert!(f.xmap_modes.is_empty() && f.cmap.is_empty() && f.vc2.iter().all(|&v| v == 0));
        assert_eq!(n.depth, Depth::Ci8);
        assert!(f.stores.iter().all(|s| s.0 != reg::DRAWMODE1 && s.0 != reg::WRMASK));
    }
}

#[test]
fn the_8_bit_mode_set_does_not_read_the_board_registers() {
    // a Fake that panics on a colour map revision read would not get this far otherwise
    let mut n = Newport::new(Fake::board(0xb2, 0x05));
    n.set_mode().unwrap();
    assert_eq!(n.rex.b.xmap_modes.len(), 32);
    assert!(n.rex.b.xmap_modes.iter().all(|m| m.1 == 0x404));
}

#[test]
fn detect_finds_the_lanes_and_the_board() {
    let mut n = Newport::new(Fake { lanes: Lanes::Numeric, ..Fake::xl24() });
    let b = n.detect().unwrap();
    assert!(b.xl24());
    assert_eq!(n.rex.lanes, Lanes::Numeric);
}

#[test]
fn the_console_gets_colour_index_entries_and_its_palette_back_after_24_bit() {
    let mut n = Newport::new(Fake::xl24());
    n.set_mode_depth(Depth::Rgb24).unwrap();
    n.rex.b.xmap_modes.clear();
    n.restore_console().unwrap();
    assert_eq!(n.depth, Depth::Ci8);
    assert_eq!(n.rex.b.xmap_modes, (0..32).map(|e| (e, 0x404)).collect::<Vec<_>>());
    assert_eq!(n.rex.b.cmap[&15], [0xff; 3]);
    // already in colour index: only the palette is written
    n.rex.b.xmap_modes.clear();
    n.restore_console().unwrap();
    assert!(n.rex.b.xmap_modes.is_empty());
}
