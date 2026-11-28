//! GBE mode set without the firmware's: the timing of the formats the crime repository's `devices/gbe/gbe.md` gives
//! (the video format files' numbers and PLL scalars, established), the tile geometry and window type of each depth, and
//! the register order of the PROM's bring-up (`ntarc`'s `gbe.rs`) with the pixel clock stopped first, because the
//! firmware's mode is running. Registers are `crime_defs::gbe`'s, generated from the crime repository.
use crime_defs::gbe as r;

/// GBE's 32-bit registers by offset. The caller applies the byte-order rule of CRIME's bus.
pub trait Regs {
    fn wr(&mut self, off: u32, v: u32);
    fn rd(&mut self, off: u32) -> u32;
    fn stall_us(&mut self, us: u32);
}

/// One video format: active size, the three horizontal and vertical porches (pixels, lines) and the pixel-clock PLL
/// scalars M, N, P (output 20 MHz x M / (N x 2^P)).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Format {
    pub width: u32,
    pub height: u32,
    pub h_back: u32,
    pub h_sync: u32,
    pub h_front: u32,
    pub v_back: u32,
    pub v_sync: u32,
    pub v_front: u32,
    pub pll: (u32, u32, u32),
}

/// 60 Hz formats of the 6.5.30 format files: 640x480_60, 800x600_60, 1024x768_60 and 1280x1024_60.
pub const FORMATS: [Format; 4] = [
    Format { width: 640, height: 480, h_back: 48, h_sync: 96, h_front: 16, v_back: 33, v_sync: 2, v_front: 10, pll: (5, 1, 2) },
    Format { width: 800, height: 600, h_back: 88, h_sync: 128, h_front: 40, v_back: 23, v_sync: 4, v_front: 1, pll: (8, 1, 2) },
    Format { width: 1024, height: 768, h_back: 160, h_sync: 136, h_front: 24, v_back: 29, v_sync: 6, v_front: 3, pll: (13, 2, 1) },
    Format { width: 1280, height: 1024, h_back: 250, h_sync: 120, h_front: 30, v_back: 35, v_sync: 3, v_front: 3, pll: (16, 3, 0) },
];

impl Format {
    pub const fn htotal(&self) -> u32 {
        self.width + self.h_front + self.h_sync + self.h_back
    }
    pub const fn vtotal(&self) -> u32 {
        self.height + self.v_front + self.v_sync + self.v_back
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Depth {
    Bits8,
    Bits16,
    Bits32,
}

pub const DEPTHS: [Depth; 3] = [Depth::Bits8, Depth::Bits16, Depth::Bits32];

impl Depth {
    pub const fn bits(self) -> u32 {
        match self {
            Depth::Bits8 => 8,
            Depth::Bits16 => 16,
            Depth::Bits32 => 32,
        }
    }
    pub const fn bytes(self) -> u32 {
        self.bits() / 8
    }
    /// The window-ID value every window entry gets: both buffers, and the window type (I8, ARGB5, RGB8), no colour map
    /// group and no gamma (established, crime `gbe.md` "Window ID type and colour-map codes").
    pub const fn window_id(self) -> u32 {
        match self {
            Depth::Bits8 => 0x03,
            Depth::Bits16 => 0x13,
            Depth::Bits32 => 0x17,
        }
    }
    /// The depth field of `FRM_SIZE_TILE`.
    const fn size_code(self) -> u32 {
        match self {
            Depth::Bits8 => 0,
            Depth::Bits16 => 1,
            Depth::Bits32 => 2,
        }
    }
}

/// A frame buffer a mode scans out: a format at a depth.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Mode {
    pub format: Format,
    pub depth: Depth,
}

/// Every offered mode, formats in order and the three depths within each.
pub const MODE_COUNT: usize = FORMATS.len() * DEPTHS.len();

pub const fn mode(i: usize) -> Mode {
    Mode { format: FORMATS[i / 3], depth: DEPTHS[i % 3] }
}

/// The PROM's own mode, which the HAL's text uses: 1024x768 at 8 bits.
pub const BOOT_MODE: usize = 2 * 3;

/// A tile is 128 rows of 512 bytes.
pub const TILE_ROWS: u32 = 128;
pub const TILE_ROW_BYTES: u32 = 512;
pub const TILE_BYTES: u32 = TILE_ROWS * TILE_ROW_BYTES;

impl Mode {
    pub const fn pixels_per_tile_row(&self) -> u32 {
        TILE_ROW_BYTES / self.depth.bytes()
    }
    pub const fn tiles_across(&self) -> u32 {
        self.format.width.div_ceil(self.pixels_per_tile_row())
    }
    pub const fn tile_rows(&self) -> u32 {
        self.format.height.div_ceil(TILE_ROWS)
    }
    pub const fn tile_count(&self) -> u32 {
        self.tiles_across() * self.tile_rows()
    }
    /// Index in raster order of the tile holding pixel (`x`, `y`) and the byte offset of the pixel inside it.
    pub const fn locate(&self, x: u32, y: u32) -> (u32, u32) {
        let ppt = self.pixels_per_tile_row();
        let tile = (y / TILE_ROWS) * self.tiles_across() + x / ppt;
        (tile, (y % TILE_ROWS) * TILE_ROW_BYTES + (x % ppt) * self.depth.bytes())
    }
    /// `FRM_SIZE_TILE`: whole tiles across in bits 12:5, the rest of the row in 32-byte units in bits 4:0, the depth code in 14:13.
    pub const fn size_tile(&self) -> u32 {
        let ppt = self.pixels_per_tile_row();
        let (whole, rest) = (self.format.width / ppt, self.format.width % ppt);
        self.depth.size_code() << 13 | whole << 5 | rest * self.depth.bytes() / 32
    }
}

const fn pair(hi: i32, lo: i32) -> u32 {
    (hi as u32 & 0xfff) << 12 | (lo as u32 & 0xfff)
}

const CTRL_RESET: u32 = 0x020a_a000;
const CTRL_RUNNING: u32 = 0x300a_a000;
/// The pixel clock runs when this bit of `DOTCLOCK` is set; the kernel waits 11 ms for the PLL after setting it.
const DOTCLOCK_RUN: u32 = 1 << 20;
const DOTCLOCK_SETTLE_US: u32 = 11_000;
const WAIT_READS: u32 = 1_000_000;
const PARKED: u32 = 0xff_ffff;

/// The timing registers as the PROM computes them from a format (`timing_registers`, `start_positions`).
struct Regs6 {
    vsync: u32,
    hsync: u32,
    vblank: u32,
    hblank: u32,
    hcmap: u32,
    vcmap: u32,
    did: u32,
    crs: u32,
    vc: u32,
}

fn timing(f: &Format) -> Regs6 {
    let (htotal, hb0, hb1) = (f.htotal() as i32, f.width as i32, f.htotal() as i32);
    let (hs0, hs1) = ((f.width + f.h_front) as i32, (f.width + f.h_front + f.h_sync) as i32);
    let (vb0, vb1) = (f.height as i32, f.vtotal() as i32);
    let (vs0, vs1) = ((f.height + f.v_front) as i32, (f.height + f.v_front + f.v_sync) as i32);
    let hblank_start = (hb0 + htotal - 5) % htotal;
    let v = vb0 - vb1 - 1;
    let v = (if v < 1 { v } else { -v } as u32 & 0xfff) << 12;
    let a = if hb1 < 0x14 { htotal + hb1 } else { hb1 };
    let did = v | (a - 0x14) as u32;
    let v2 = v | ((a - 0x14) as u32 & 0xff_f000);
    let b = if hb1 < 0x36 { htotal + hb1 } else { hb1 };
    let crs = (v2 | (b - 0x36) as u32).wrapping_add(0x1000);
    let vc = v2 | ((b - 0x36) as u32 & 0xff_f000) | (hb1 - 4) as u32;
    Regs6 {
        vsync: pair(vs0, vs1),
        hsync: pair(hs0, hs1),
        vblank: pair(vb0, vb1),
        hblank: pair(hblank_start, hb1 - 3),
        hcmap: pair(hb0, hb1),
        vcmap: pair(vb0, vb1),
        did,
        crs,
        vc,
    }
}

/// Sets the mode: timing, pixel clock, the frame buffer's size and depth, the tile list at physical address `list_phys`
/// (16-bit big-endian tile numbers in raster order, 32-byte aligned) and the window types, in the PROM's order. The clock
/// stops first and the pixel enables are parked while the timing registers change. A `GBE` the firmware left running
/// keeps its gamma map and colour map.
pub fn program<G: Regs>(g: &mut G, m: &Mode, list_phys: u32) {
    let f = &m.format;
    let t = timing(f);
    let off = |o: u64| o as u32;
    g.wr(off(r::dotclock::OFFSET), 0);
    g.wr(off(r::vt_hpixen::OFFSET), PARKED);
    g.wr(off(r::vt_vpixen::OFFSET), PARKED);
    g.wr(off(r::vt_xymax::OFFSET), 0);
    g.wr(off(r::vt_vsync::OFFSET), t.vsync);
    g.wr(off(r::vt_hsync::OFFSET), t.hsync);
    g.wr(off(r::vt_vblank::OFFSET), t.vblank);
    g.wr(off(r::vt_hblank::OFFSET), t.hblank);
    g.wr(off(r::vt_hcmap::OFFSET), t.hcmap);
    g.wr(off(r::vt_vcmap::OFFSET), t.vcmap);
    // no flat panel: the PROM's stale constants for that case
    g.wr(off(r::fp_de::OFFSET), 2 << 12 | 6);
    g.wr(off(r::fp_hdrv::OFFSET), 0);
    g.wr(off(r::fp_vdrv::OFFSET), 3 | 0x1000);
    g.wr(off(r::did_start_xy::OFFSET), t.did);
    g.wr(off(r::crs_start_xy::OFFSET), t.crs);
    g.wr(off(r::vc_start_xy::OFFSET), t.vc);
    g.wr(off(r::frm_size_tile::OFFSET), m.size_tile());
    g.wr(off(r::frm_size_pixel::OFFSET), f.height << 16);
    let (pm, pn, pp) = f.pll;
    g.wr(off(r::dotclock::OFFSET), ((pn - 1) & 0x3f) << 8 | (pp & 3) << 14 | (pm - 1) & 0xff | DOTCLOCK_RUN);
    g.stall_us(DOTCLOCK_SETTLE_US);
    g.wr(off(r::vt_xymax::OFFSET), pair(f.vtotal() as i32, f.htotal() as i32));
    // pulse the frame and overlay FIFO resets
    g.wr(off(r::frm_size_tile::OFFSET), m.size_tile() | 0x8000);
    g.wr(off(r::frm_size_tile::OFFSET), m.size_tile());
    g.wr(off(r::ovr_width_tile::OFFSET), 0x2000);
    g.wr(off(r::ovr_width_tile::OFFSET), 0);
    for i in 0..r::wid::COUNT {
        g.wr(off(r::wid::OFFSET) + 4 * i, m.depth.window_id());
    }
    g.wr(off(r::frm_control::OFFSET), list_phys | 1);
    g.wr(off(r::did_control::OFFSET), 0);
    // the plane's live word reads 1 once the first vertical blank has copied the pointer
    for _ in 0..WAIT_READS {
        if g.rd(off(r::frm_inhwctrl::OFFSET)) & 1 != 0 {
            break;
        }
    }
    // wait for the counter to sit in the first half of a blank, then set the pixel windows
    let half = |end: i32, start: i32| {
        let d = end - start;
        (if d < 0 { d + 1 } else { d }) >> 1
    };
    let (hb0, hb1, vb0, vb1) = (f.width as i32, f.htotal() as i32, f.height as i32, f.vtotal() as i32);
    let (h_end, v_end) = (half(hb1, hb0) + hb0, half(vb1, vb0) + vb0);
    for _ in 0..WAIT_READS {
        let xy = g.rd(off(r::vt_xy::OFFSET));
        let (x, y) = ((xy & 0xfff) as i32, ((xy & 0xff_f000) >> 12) as i32);
        if (x >= hb0 && x <= h_end) || (y >= vb0 && y <= v_end) {
            break;
        }
    }
    let mut start = hb1 - 0x13;
    if start < 0 {
        start += hb1;
    }
    g.wr(off(r::vt_hpixen::OFFSET), pair(start, (start + f.width as i32 - 2) % hb1));
    g.wr(off(r::vt_vpixen::OFFSET), pair(vb1, vb0));
    if g.rd(off(r::ctrlstat::OFFSET)) & CTRL_RESET == CTRL_RESET {
        g.wr(off(r::ctrlstat::OFFSET), CTRL_RUNNING);
    }
    // cursor colours, position, off
    g.wr(off(r::crs_cm::OFFSET), 0xffff_ff00);
    g.wr(off(r::crs_cm::OFFSET) + 4, 0xff00_0000);
    g.wr(off(r::crs_pos::OFFSET), 0);
    g.wr(off(r::crs_ctl::OFFSET), 0);
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;
    use std::vec::Vec;

    #[derive(Default)]
    struct Fake {
        regs: HashMap<u32, u32>,
        log: Vec<(u32, u32)>,
        stalls: u32,
    }

    impl Regs for Fake {
        fn wr(&mut self, off: u32, v: u32) {
            self.regs.insert(off, v);
            self.log.push((off, v));
        }
        fn rd(&mut self, off: u32) -> u32 {
            // live pointer taken, and the beam inside the first blank
            match off as u64 {
                x if x == r::frm_inhwctrl::OFFSET => 1,
                x if x == r::vt_xy::OFFSET => 1100,
                _ => 0,
            }
        }
        fn stall_us(&mut self, _: u32) {
            self.stalls += 1;
        }
    }

    fn reg(g: &Fake, o: u64) -> u32 {
        g.regs[&(o as u32)]
    }

    #[test]
    fn the_proms_mode_gets_the_proms_registers() {
        let mut g = Fake::default();
        program(&mut g, &mode(BOOT_MODE), 0x0160_0000);
        // the 1024x768 entry of the PROM's table, as devarc's gbe.rs writes it
        assert_eq!(reg(&g, r::vt_xymax::OFFSET), 806 << 12 | 1344);
        assert_eq!(reg(&g, r::vt_hsync::OFFSET), 1048 << 12 | 1184);
        assert_eq!(reg(&g, r::vt_vsync::OFFSET), 771 << 12 | 777);
        assert_eq!(reg(&g, r::vt_hblank::OFFSET), (1024 + 1344 - 5) % 1344 << 12 | 1341);
        assert_eq!(reg(&g, r::dotclock::OFFSET), 1 << 8 | 1 << 14 | 12 | 1 << 20);
        assert_eq!(reg(&g, r::frm_size_tile::OFFSET), 0x40);
        assert_eq!(reg(&g, r::frm_size_pixel::OFFSET), 768 << 16);
        assert_eq!(reg(&g, r::frm_control::OFFSET), 0x0160_0001);
        assert_eq!(reg(&g, r::wid::OFFSET + 4 * 31), 3);
        assert_eq!(g.stalls, 1);
    }

    #[test]
    fn the_clock_stops_before_the_timing_changes_and_runs_after() {
        let mut g = Fake::default();
        program(&mut g, &mode(0), 0x0160_0000);
        let first = g.log.iter().position(|w| w.0 as u64 == r::dotclock::OFFSET).unwrap();
        let sync = g.log.iter().position(|w| w.0 as u64 == r::vt_vsync::OFFSET).unwrap();
        let run = g.log.iter().rposition(|w| w.0 as u64 == r::dotclock::OFFSET).unwrap();
        assert!(first < sync && sync < run);
        assert_eq!(g.log[first].1, 0);
        assert_eq!(g.log[run].1 & DOTCLOCK_RUN, DOTCLOCK_RUN);
    }

    #[test]
    fn each_depth_has_its_tile_width_size_word_and_window_type() {
        let at = |w, h, d| Mode { format: Format { width: w, height: h, ..FORMATS[3] }, depth: d };
        // 1280 wide: 2.5 tiles of 512 pixels at 8 bits, 5 of 256 at 16, 10 of 128 at 32
        assert_eq!(at(1280, 1024, Depth::Bits8).size_tile(), 2 << 5 | 8);
        assert_eq!(at(1280, 1024, Depth::Bits8).tiles_across(), 3);
        assert_eq!(at(1280, 1024, Depth::Bits16).size_tile(), 1 << 13 | 5 << 5);
        assert_eq!(at(1280, 1024, Depth::Bits32).size_tile(), 2 << 13 | 10 << 5);
        assert_eq!(at(1280, 1024, Depth::Bits32).tile_count(), 80);
        assert_eq!([Depth::Bits8, Depth::Bits16, Depth::Bits32].map(Depth::window_id), [0x03, 0x13, 0x17]);
        // a width that leaves a part-row remainder: 640 at 32 bits is 5 tiles exactly, 800 at 32 is 6 and 32 pixels
        assert_eq!(at(800, 600, Depth::Bits32).size_tile(), 2 << 13 | 6 << 5 | 4 * 32 / 32);
    }

    #[test]
    fn a_pixel_is_found_in_its_tile_row_by_row() {
        let m = mode(2 * 3 + 2);
        assert_eq!(m.locate(0, 0), (0, 0));
        assert_eq!(m.locate(129, 130), (8 + 1, 2 * 512 + 4));
    }
}
