//! The GBE display controller bring-up and the rectangle and glyph operations the console driver
//! draws with: pick a video timing, program the controller and the frame buffer's tile tables, or
//! park the controller when the console is not the display.

#![cfg_attr(not(target_arch = "mips"), allow(dead_code))]

use crate::gbe_display_regs::*;
use crate::rt::Global;

/// One entry of SGI's table of video timings: sizes in pixels and lines, then the PLL divisors.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct VideoTiming {
    pub id: u32,
    pub flags: u32,
    pub width: u16,
    pub height: u16,
    pub refresh_mhz: u32,
    pub pixel_clock_khz: u32,
    pub htotal: i16,
    pub hblank_start: i16,
    pub hblank_end: i16,
    pub hsync_start: i16,
    pub hsync_end: i16,
    pub vtotal: i16,
    pub vblank_start: i16,
    pub vblank_end: i16,
    pub vsync_start: i16,
    pub vsync_end: i16,
    pub pll_m: i16,
    pub pll_n: i16,
    pub pll_p: i16,
    pad: u16,
}

const fn t(id: u32, flags: u32, width: u16, height: u16, refresh_mhz: u32, pixel_clock_khz: u32, f: [i16; 13]) -> VideoTiming {
    VideoTiming {
        id,
        flags,
        width,
        height,
        refresh_mhz,
        pixel_clock_khz,
        htotal: f[0],
        hblank_start: f[1],
        hblank_end: f[2],
        hsync_start: f[3],
        hsync_end: f[4],
        vtotal: f[5],
        vblank_start: f[6],
        vblank_end: f[7],
        vsync_start: f[8],
        vsync_end: f[9],
        pll_m: f[10],
        pll_n: f[11],
        pll_p: f[12],
        pad: 0,
    }
}

const NONE: [i16; 13] = [0; 13];

/// The video timings (0x810554c0, 16 entries of 0x30 bytes). Entries 0, 12 and 14 are empty.
pub static TIMINGS: [VideoTiming; 16] = [
    t(0, 0, 0, 0, 0, 0, NONE),
    t(1, 0, 640, 480, 59940, 25175, [800, 640, 800, 656, 752, 525, 480, 525, 490, 492, 5, 1, 2]),
    t(2, 0, 800, 600, 60317, 40000, [1056, 800, 1056, 840, 968, 628, 600, 628, 601, 605, 8, 1, 2]),
    t(3, 0, 800, 600, 72188, 50000, [1040, 800, 1040, 856, 976, 666, 600, 666, 637, 643, 5, 1, 1]),
    t(4, 0, 1024, 768, 60004, 63546, [1344, 1024, 1344, 1048, 1184, 806, 768, 806, 771, 777, 13, 2, 1]),
    t(5, 0, 1024, 768, 70069, 75000, [1328, 1024, 1328, 1048, 1184, 806, 768, 806, 771, 777, 15, 2, 1]),
    t(6, 0, 1024, 768, 75029, 78750, [1312, 1024, 1312, 1040, 1136, 800, 768, 800, 769, 772, 39, 5, 1]),
    t(7, 0, 1280, 1024, 48000, 85882, [1680, 1280, 1680, 1360, 1480, 1065, 1024, 1065, 1028, 1031, 30, 7, 0]),
    t(8, 0, 1280, 1024, 50000, 89544, [1680, 1280, 1680, 1360, 1480, 1065, 1024, 1065, 1027, 1030, 9, 1, 1]),
    t(9, 0, 1280, 1024, 59940, 107245, [1680, 1280, 1680, 1310, 1430, 1065, 1024, 1065, 1027, 1030, 16, 3, 0]),
    t(10, 0, 1280, 1024, 72000, 128701, [1690, 1280, 1690, 1310, 1450, 1064, 1024, 1064, 1027, 1030, 13, 2, 0]),
    t(11, 0, 1280, 1024, 75025, 135000, [1688, 1280, 1688, 1296, 1440, 1066, 1024, 1066, 1025, 1028, 27, 4, 0]),
    t(12, 0, 0, 0, 0, 0, NONE),
    t(13, 2, 1280, 492, 119880, 107072, [1680, 1280, 1680, 1310, 1430, 532, 492, 532, 495, 498, 16, 3, 0]),
    t(14, 0, 0, 0, 0, 0, NONE),
    t(15, 0, 1600, 1024, 50000, 101270, [1900, 1600, 1900, 1630, 1730, 1066, 1024, 1066, 1027, 1030, 5, 1, 0]),
];

/// Timing indexes the monitor choice lands on.
const T_1280_60: usize = 9;
const T_1024_60: usize = 4;
const T_1024_75: usize = 6;
const T_1600_50: usize = 15;
const T_800_60: usize = 2;
const T_1280_75: usize = 11;
const T_800_72: usize = 3;
const T_640_60: usize = 1;

/// The controller's register block, the rendering engine and CRIME (set by `gbe_map_registers`).
pub static RE_PTR: Global<u32> = Global::new(0);
pub static CRIME_PTR: Global<u32> = Global::new(0);
pub static GBE_PTR: Global<u32> = Global::new(0);
/// Sixteen bytes holding the text "CRM".
pub static CRM_LABEL_BUF: Global<[u8; 16]> = Global::new([0; 16]);
/// Pixels across and down of the chosen timing.
pub static WIDTH: Global<u16> = Global::new(0);
pub static HEIGHT: Global<u16> = Global::new(0);
/// The flat-panel identity code, 0 when none.
pub static PANEL_ID: Global<u8> = Global::new(0);
/// The chosen video timing.
pub static TIMING: Global<&'static VideoTiming> = Global::new(&TIMINGS[0]);
/// The monitor's EDID block (128 bytes) as read over i2c.
pub static EDID: Global<[u8; 128]> = Global::new([0; 128]);
/// Words the frame-buffer set-up leaves for the controller: frame size in tiles, in pixel rows and the two
/// frame control values.
pub static FRM_SIZE_TILE: Global<u32> = Global::new(0);
pub static FRM_SIZE_PIXEL: Global<u32> = Global::new(0);
pub static FRM_LIST_ADDR: Global<u32> = Global::new(0);
pub static FRM_CONTROL: Global<u32> = Global::new(0);
/// 1 when a flat panel was identified.
pub static PANEL_PRESENT: Global<u32> = Global::new(0);
/// The word the flat-panel start-up wait returned.
pub static PANEL_WAIT: Global<u32> = Global::new(0);
/// CRM revision, read from CTRLSTAT the first time it is asked for.
pub static CRM_REVISION: Global<u32> = Global::new(0);
/// Where the next glyph goes and the pen colour the fill routine was last given.
pub static PEN_X: Global<i32> = Global::new(0);
pub static PEN_Y: Global<i32> = Global::new(0);
pub static PEN_COLOUR: Global<u32> = Global::new(0);

// Stock's start-up routine leaves these four words of an unused stack slot where the flat-panel
// timing code reads them when no panel was found; this is what they held in every captured boot.
const STALE_PANEL_TIMING: [u32; 4] = [8, 3, 3, 0];

/// A signed word's remainder, trapping on a zero or overflowing divisor as SGI's divide does.
fn rem_trap(a: i32, b: i32) -> i32 {
    match a.checked_rem(b) {
        Some(r) => r,
        None => divide_trap(b),
    }
}

fn divide_trap(divisor: i32) -> ! {
    #[cfg(target_arch = "mips")]
    unsafe {
        if divisor == 0 {
            core::arch::asm!("break 7, 0", options(noreturn))
        } else {
            core::arch::asm!("break 6, 0", options(noreturn))
        }
    }
    #[cfg(not(target_arch = "mips"))]
    panic!("divide trap {divisor}");
}

/// The values of the vertical and horizontal timing registers for `t`, in the order the bring-up writes them:
/// VT_VSYNC, VT_HSYNC, VT_VBLANK, VT_HBLANK, VT_HCMAP, VT_VCMAP.
pub fn timing_registers(t: &VideoTiming) -> [u32; 6] {
    let pair = |hi: i16, lo: i16| ((i32::from(hi) as u32 & 0xfff) << 12) | (i32::from(lo) as u32 & 0xfff);
    let hblank_start = rem_trap(i32::from(t.hblank_start) + i32::from(t.htotal) - 5, i32::from(t.htotal));
    [
        pair(t.vsync_start, t.vsync_end),
        pair(t.hsync_start, t.hsync_end),
        pair(t.vblank_start, t.vblank_end),
        ((hblank_start as u32 & 0xfff) << 12) | (i32::from(t.hblank_end).wrapping_sub(3) as u32 & 0xfff),
        pair(t.hblank_start, t.hblank_end),
        pair(t.vblank_start, t.vblank_end),
    ]
}

/// The DOTCLOCK word for `t`: PLL divisors plus bit 20.
pub fn dotclock_word(t: &VideoTiming) -> u32 {
    ((i32::from(t.pll_n).wrapping_sub(1) as u32 & 0x3f) << 8)
        | ((i32::from(t.pll_p) as u32 & 3) << 14)
        | (i32::from(t.pll_m).wrapping_sub(1) as u32 & 0xff)
        | 0x10_0000
}

/// The three start-position words (display ID, cursor, video capture) for `t`.
pub fn start_positions(t: &VideoTiming) -> [u32; 3] {
    let v = i32::from(t.vblank_start) - i32::from(t.vblank_end) - 1;
    let v = if v < 1 { v } else { v.wrapping_neg() };
    let v = (v as u32 & 0xfff) << 12;
    let hblank_end = i32::from(t.hblank_end);
    let a = if hblank_end < 0x14 { i32::from(t.htotal) + hblank_end } else { hblank_end };
    let did = v | (a.wrapping_sub(0x14) as u32);
    let v = v | (a.wrapping_sub(0x14) as u32 & 0xff_f000);
    let b = if hblank_end < 0x36 { i32::from(t.htotal) + hblank_end } else { hblank_end };
    let crs = (v | (b.wrapping_sub(0x36) as u32)).wrapping_add(0x1000);
    let vc = v | (b.wrapping_sub(0x36) as u32 & 0xff_f000) | (hblank_end.wrapping_sub(4) as u32);
    [did, crs, vc]
}

/// How many 16-bit tile numbers go in one row of the tile list and how many rows there are.
pub fn tile_grid(width: u16, height: u16) -> (u32, u32) {
    ((u32::from(width) + 0x1ff) >> 9, (u32::from(height) + 0x7f) >> 7)
}

/// A row's tile-list entry for the frame-buffer TLB: up to four tile numbers, the first in the top
/// halfword, each with its valid bit, short rows padded with the pad tile.
pub fn tlb_row_entry(first_tile: u32, tiles: u32) -> u64 {
    let mut entry = 0u64;
    let mut shift = 48i32;
    for i in 0..tiles {
        entry |= u64::from((TILE_FIRST >> 16) + first_tile + i) << shift;
        shift -= 16;
    }
    let mut pad = 0u64;
    for _ in 0..(4 - tiles) {
        pad = (pad << 16) | u64::from(TILE_PAD_ENTRY);
    }
    // The valid bits of the tile slots (the pad entries carry their own).
    let mut valid = 0u64;
    for i in 0..tiles {
        valid |= 0x8000u64 << (48 - 16 * i);
    }
    entry | pad | valid
}

/// The frame size word in tiles: pixels left over in the last tile (in units of 32), then the
/// tile count.
pub fn frame_size_tile(width: u16, tiles_per_row: u32) -> u32 {
    let rem = (u32::from(width) & 0x1ff) >> 5;
    if rem == 0 {
        tiles_per_row << 5
    } else {
        rem | (tiles_per_row.wrapping_sub(1).wrapping_mul(0x20) & 0x1fe0)
    }
}

/// Reverse the bits of a byte.
pub fn reverse_bits(v: u32) -> u32 {
    (v & 0xff).reverse_bits() >> 24
}

/// Replicate a gamma value into three bytes of a word.
pub fn gamma_word(v: u32) -> u32 {
    (v << 24) | (v << 16) | (v << 8)
}

/// The fill value that a byte colour becomes in all four byte lanes.
pub fn splat_byte(v: u32) -> u32 {
    v | (v << 24) | (v << 16) | (v << 8)
}

#[cfg(target_arch = "mips")]
mod target {
    use super::*;
    use crate::hw::{r32, w32, w64};
    use crate::hw_primitives::{blink_error_forever_b, delay_us};

    fn gbe() -> u32 {
        *GBE_PTR.get()
    }

    fn re() -> u32 {
        *RE_PTR.get()
    }

    fn name_starts_with(name: *const u8, a: u8, b: u8) -> bool {
        !name.is_null() && {
            let c = unsafe { *name };
            c == a || c == b
        }
    }

    /// Whether the console jumper asks for the display: MACE ISA word bit 1 clear.
    pub fn console_jumper_selects_display() -> u32 {
        u32::from(r32(CONSOLE_JUMPER) & CONSOLE_JUMPER_BIT == 0)
    }

    /// Set the register-block pointers, copy the label and, if CTRLSTAT shows nothing running,
    /// write its reset value.
    pub fn gbe_map_registers() {
        *CRIME_PTR.get() = crate::regs::CRIME_BASE;
        *RE_PTR.get() = RE_BASE;
        *GBE_PTR.get() = GBE_BASE;
        crate::libc_string_mem::strncpy(CRM_LABEL_BUF.as_ptr().cast(), CRM_LABEL.as_ptr(), 16);
        if r32(GBE_BASE + GBE_CTRLSTAT) & CTRL_STATE_MASK == 0 {
            w32(GBE_BASE + GBE_CTRLSTAT, CTRL_RESET);
        }
    }

    /// The CRM's revision, from CTRLSTAT's low nibble the first time it is asked.
    pub fn crm_revision() -> u32 {
        if *CRM_REVISION.get() == 0 {
            *CRM_REVISION.get() = r32(gbe() + GBE_CTRLSTAT) & CTRL_BIT_REVISION_MASK;
            *CRM_REVISION.get()
        } else {
            *CRM_REVISION.get() & 0xff
        }
    }

    /// Choose the timing from the monitor's EDID block: established-timing bytes 0x23 and 0x24, and the
    /// rendering engine's odd/even line bit for the two 60/75 Hz pairs.
    fn timing_from_edid() {
        let (b17, b18) = {
            let edid = EDID.get();
            (edid[0x23], edid[0x24])
        };
        let odd = r32(RE_BASE + RE_IBUF_SELECT) & 1 == 1;
        let index = if b18 & 1 != 0 {
            if odd { T_1280_75 } else { T_1280_60 }
        } else if b18 & 2 != 0 {
            if odd { T_1024_75 } else { T_1024_60 }
        } else if b18 & 8 != 0 {
            T_1024_60
        } else if b18 & 0x40 != 0 || b18 & 0x80 != 0 {
            if odd { T_800_72 } else { T_800_60 }
        } else if b17 & 0x40 != 0 {
            T_800_60
        } else if b17 & 0x0c != 0 || b17 & 0x20 != 0 {
            T_640_60
        } else {
            T_1280_60
        };
        *TIMING.get() = &TIMINGS[index];
    }

    /// Read the monitor's identity and the flat-panel state and choose the timing for the display.
    pub fn select_monitor_timing() {
        let edid = EDID.as_ptr() as u32;
        crate::crime_i2c::crime_i2c_flatpanel_scan(gbe(), edid);
        if crate::crime_i2c::crime_i2c_helper_a(edid) == 0 {
            let monitor = crate::env_core::getenv(VAR_MONITOR.as_ptr());
            let index = if monitor.is_null() {
                T_1280_60
            } else if name_starts_with(monitor, b'h', b'H') {
                T_1280_60
            } else if name_starts_with(monitor, b'l', b'L') {
                T_1024_60
            } else {
                T_1280_60
            };
            *TIMING.get() = &TIMINGS[index];
        } else {
            timing_from_edid();
        }
        let panel = crate::crime_i2c::crime_i2c_fp_probe(gbe()) as u8;
        *PANEL_ID.get() = panel;
        match panel {
            PANEL_CORONA => {
                *TIMING.get() = &TIMINGS[T_1024_60];
                *PANEL_PRESENT.get() = 1;
            }
            PANEL_ICHIBAN => {
                *TIMING.get() = &TIMINGS[T_1280_60];
                *PANEL_PRESENT.get() = 1;
            }
            PANEL_7OF9 => {
                *TIMING.get() = &TIMINGS[T_1600_50];
                *PANEL_PRESENT.get() = 1;
            }
            _ => *PANEL_PRESENT.get() = 0,
        }
        *PANEL_WAIT.get() = crate::crime_i2c::crime_i2c_start_wait(gbe());
        *WIDTH.get() = TIMING.get().width;
        *HEIGHT.get() = TIMING.get().height;
    }

    /// Clear the rendering engine's frame-buffer TLBs and pipeline registers.
    pub fn reset_rendering_engine() {
        let re = re();
        w32(re + RE_IBUF_CONTROL, 0);
        delay_us(10);
        w32(re + RE_PIPE_NULL_A, 0);
        w32(re + RE_PIPE_NULL_B, 0);
        if *crate::start::FIRST_START.get() != 0 {
            let mut offset = 0;
            while offset != 0x200 {
                for word in [0x00, 0x08, 0x10, 0x18] {
                    for tlb in [RE_TLB_A, RE_TLB_B, RE_TLB_C] {
                        w64(re + tlb + offset + word, 0);
                    }
                }
                offset += 0x20;
            }
        }
        for i in 0..8 {
            w64(re + 0x2020 + i * 8, 0);
        }
    }

    /// Fill the frame buffer's tile list in RAM and in the rendering engine's TLB, then set the
    /// frame size words and the pipeline's draw mode.
    pub fn build_framebuffer_tables() {
        let (tiles_per_row, rows) = tile_grid(*WIDTH.get(), *HEIGHT.get());
        w32(gbe() + GBE_CMAP, 0);
        let rem = tiles_per_row & 3;
        let mut tile = 0u32;
        if rows != 0 {
            let mut row_base = 0u32;
            for _ in 0..rows {
                let mut slot = row_base;
                let full = tiles_per_row - rem;
                let mut done = 0;
                while done < full {
                    write_tile_list(tile, 4);
                    if *crate::start::FIRST_START.get() != 0 {
                        w64(re() + RE_TLB_A + slot * 8, tlb_row_entry(tile, 4));
                    }
                    tile += 4;
                    done += 4;
                    slot += 1;
                }
                if rem != 0 {
                    write_tile_list(tile, rem);
                    tile += rem;
                }
                if *crate::start::FIRST_START.get() != 0 {
                    w64(re() + RE_TLB_A + slot * 8, tlb_row_entry(tile - rem, rem));
                }
                row_base += RE_TLB_ROW_ENTRIES;
            }
        }
        let width = *WIDTH.get();
        let height = *HEIGHT.get();
        *FRM_SIZE_TILE.get() = frame_size_tile(width, tiles_per_row);
        *FRM_SIZE_PIXEL.get() = u32::from(height) << 16;
        *FRM_LIST_ADDR.get() = FRM_LIST;
        *FRM_CONTROL.get() = FRM_LIST_ENABLE;
        let re = re();
        w32(re + RE_FOREGROUND, 0);
        w32(re + RE_MODE, 0xf8);
        w32(re + RE_PLANE_MASK_B, RE_MASK_ALL);
        w32(re + RE_VERTEX0, 0);
        w32(re + RE_VERTEX1, ((u32::from(width).wrapping_sub(1)) << 16) | (u32::from(height).wrapping_sub(1) & 0xffff));
        w32(re + RE_PRIM_MODE, RE_PRIM_MODE_A);
        w32(re + RE_START_DRAW, 0);
        w32(re + RE_FLUSH, 0);
        if *crate::start::FIRST_START.get() != 0 {
            for i in 0..GBE_MODE_REG_COUNT {
                w32(gbe() + GBE_MODE_REGS + i * 4, 3);
            }
        }
    }

    /// Store `count` consecutive tile numbers starting at tile `first` in the RAM tile list.
    fn write_tile_list(first: u32, count: u32) {
        for i in 0..count {
            let entry = TILE_LIST_VIRT + (first + i) * 2;
            let page = (TILE_FIRST >> 16) + first + i;
            unsafe { core::ptr::write_volatile(entry as *mut u16, crate::be::Be::be(page as u16)) };
        }
    }

    /// Load the gamma ramp: an identity ramp, bit-reversed when the controller's output bits
    /// say so, except on the first two flat panels.
    pub fn load_gamma_ramp() {
        delay_us(10);
        let ctrl = r32(gbe() + GBE_CTRLSTAT);
        for i in 0..GBE_GMAP_ENTRIES {
            let mut v = i;
            let panel = *PANEL_ID.get();
            if panel != PANEL_CORONA
                && panel != PANEL_ICHIBAN
                && (ctrl & 0x1000) == 0
                && (ctrl & 0x4000) == 0
                && (ctrl & 0x1_0000) == 0
                && (ctrl & 0x4_0000) == 0
            {
                v = reverse_bits(i);
            }
            w32(gbe() + GBE_GMAP + i * 4, gamma_word(v));
        }
    }

    /// Prove the cursor glyph RAM answers: write a pattern, read it back and halt on a miss.
    pub fn no_reset_war_probe() {
        let glyph = gbe() + GBE_CRS_GLYPH;
        let saved = r32(glyph);
        w32(glyph, RESET_WAR_PATTERN);
        if r32(glyph) == RESET_WAR_PATTERN {
            w32(glyph, saved);
        } else {
            blink_error_forever_b();
        }
    }

    /// Cursor colours, the cursor glyph from the PROM's picture, then zero the rest of the glyph RAM.
    pub fn finish_bringup() {
        let g = gbe();
        w32(g + GBE_CRS_CMAP, CRS_CMAP_WORD0);
        w32(g + GBE_CRS_CMAP + 4, CRS_CMAP_WORD1);
        w32(g + GBE_CRS_POS, 0);
        for i in 0..32 {
            w32(g + GBE_CRS_GLYPH + i * 4, crate::assets::word(CURSOR_GLYPH + i * 4));
        }
        let mut offset = 0x80;
        while offset != 0x100 {
            for k in 0..4 {
                w32(g + GBE_CRS_GLYPH + offset + k * 4, 0);
            }
            offset += 0x10;
        }
        w32(g + GBE_CRS_CTL, 0);
    }

    /// Wait for the timing counter to sit in the first half of the horizontal or vertical blank.
    fn wait_in_blank(t: &VideoTiming) {
        let hs = i32::from(t.hblank_start);
        let vs = i32::from(t.vblank_start);
        let half = |end: i16, start: i32| {
            let d = i32::from(end) - start;
            (if d < 0 { d + 1 } else { d }) >> 1
        };
        let h_end = half(t.hblank_end, hs) + hs;
        let v_end = half(t.vblank_end, vs) + vs;
        loop {
            let xy = r32(gbe() + GBE_VT_XY);
            let x = (xy & 0xfff) as i32;
            if x >= hs && x <= h_end {
                return;
            }
            let y = ((xy & 0xff_f000) >> 12) as i32;
            if y >= vs && y <= v_end {
                return;
            }
        }
    }

    /// Program the timing registers, the dot clock and the frame-buffer DMA, then start the clock.
    pub fn program_timing_and_dma() {
        let g = gbe();
        let t = *TIMING.get();
        let regs = timing_registers(t);
        w32(g + GBE_DOTCLOCK, r32(g + GBE_DOTCLOCK) & 0xffff);
        w32(g + GBE_VT_XYMAX, 0);
        w32(g + GBE_VT_VSYNC, regs[0]);
        w32(g + GBE_VT_HSYNC, regs[1]);
        w32(g + GBE_VT_VBLANK, regs[2]);
        w32(g + GBE_VT_HBLANK, regs[3]);
        w32(g + GBE_VT_HCMAP, regs[4]);
        w32(g + GBE_VT_VCMAP, regs[5]);
        let panel_present = *PANEL_PRESENT.get();
        let [mut s0, mut s1, mut s2, mut s3] = STALE_PANEL_TIMING;
        if panel_present == 1 {
            (s0, s1, s2, s3) = match *PANEL_ID.get() {
                PANEL_CORONA => (0x326, 0x303, 0x300, 0x400),
                PANEL_ICHIBAN => (0x429, 0x400, 0x400, 0x500),
                PANEL_7OF9 => (s0, s1, 0x401, 0x640),
                _ => (0xfff, 0xfff, 0xfff, 0xfff),
            };
        }
        if *PANEL_WAIT.get() == 0 {
            if *PANEL_ID.get() == PANEL_7OF9 {
                w32(g + GBE_FP_HDRV, s3 & 0xfff);
                w32(g + GBE_FP_VDRV, (s2 & 0xfff) | 0x1000);
                w32(g + GBE_VT_FLAGS, r32(g + GBE_VT_FLAGS) & 0x7d);
            } else {
                w32(g + GBE_FP_DE, (s0 & 0xfff) | ((s1 & 0xfff) << 12));
                w32(g + GBE_FP_HDRV, s3 & 0xfff);
                w32(g + GBE_FP_VDRV, s2.wrapping_add(1) & 0xfff | 0x1000);
            }
        } else {
            w32(g + GBE_FP_DE, 0xff_f000);
            w32(g + GBE_FP_HDRV, ((u32::from(t.width) + 2) & 0xfff) << 12 | 2);
            w32(g + GBE_FP_VDRV, ((u32::from(t.height) + 1) & 0xfff) << 12 | 1);
        }
        let [did, crs, vc] = start_positions(t);
        w32(g + GBE_DID_START_XY, did);
        w32(g + GBE_CRS_START_XY, crs);
        w32(g + GBE_VC_START_XY, vc);
        w32(g + GBE_FRM_SIZE_TILE, *FRM_SIZE_TILE.get());
        w32(g + GBE_FRM_SIZE_PIXEL, *FRM_SIZE_PIXEL.get());
        w32(g + GBE_DOTCLOCK, dotclock_word(t));
        delay_us(11000);
        w32(g + GBE_VT_VPIX_EN, 0xff_ffff);
        w32(g + GBE_VT_HPIX_EN, 0xff_ffff);
        w32(g + GBE_VT_XYMAX, ((i32::from(t.vtotal) as u32 & 0xfff) << 12) | (i32::from(t.htotal) as u32 & 0xfff));
        w32(g + GBE_FRM_SIZE_TILE, *FRM_SIZE_TILE.get() | 0x8000);
        w32(g + GBE_FRM_SIZE_TILE, *FRM_SIZE_TILE.get());
        w32(g + GBE_OVR_WIDTH_TILE, 0x2000);
        w32(g + GBE_OVR_WIDTH_TILE, 0);
        w32(g + GBE_FRM_CONTROL, *FRM_CONTROL.get());
        w32(g + GBE_DID_CONTROL, 0);
        let mut start = i32::from(t.hblank_end) - 0x13;
        if start < 0 {
            start += i32::from(t.htotal);
        }
        let htotal = i32::from(t.htotal);
        let end = start + i32::from(t.width) - 2;
        let end = rem_trap(end, htotal);
        while r32(g + GBE_FRM_INHWCTRL) & 1 == 0 {
            delay_us(1);
        }
        wait_in_blank(t);
        w32(g + GBE_VT_HPIX_EN, ((start as u32) << 12) | end as u32);
        w32(g + GBE_VT_VPIX_EN, (i32::from(t.vblank_start) as u32 & 0xfff) | ((i32::from(t.vblank_end) as u32 & 0xfff) << 12));
        if r32(g + GBE_CTRLSTAT) & CTRL_RESET == CTRL_RESET {
            if *PANEL_PRESENT.get() != 0 {
                if *PANEL_ID.get() == PANEL_7OF9 {
                    crate::crime_i2c::crime_i2c_fn_0111c4(g);
                } else {
                    crate::crime_i2c::crime_i2c_fn_0110b8(g);
                }
            }
            w32(g + GBE_CTRLSTAT, CTRL_RUNNING);
        }
    }

    /// Stop the display DMA and pixel clock, with delays and polls for idle, and restore the control word.
    pub fn gbe_quiesce() {
        let g = gbe();
        let ctrl = r32(g + GBE_CTRLSTAT) & CTRL_STATE_MASK;
        if (ctrl == CTRL_STATE_MASK || ctrl == CTRL_STOPPED) && r32(g + GBE_VT_XY) & VT_FREEZE == 0 {
            w32(g + GBE_OVR_CONTROL, r32(g + GBE_OVR_CONTROL) & !1);
            delay_us(1000);
            w32(g + GBE_FRM_CONTROL, r32(g + GBE_FRM_CONTROL) & !1);
            delay_us(1000);
            w32(g + GBE_DID_CONTROL, r32(g + GBE_DID_CONTROL) & !DID_CONTROL_BIT16);
            delay_us(1000);
            let mut tries = 0;
            loop {
                if r32(g + GBE_FRM_INHWCTRL) & 1 == 0 {
                    delay_us(10);
                } else if r32(g + GBE_OVR_INHWCTRL) & 1 == 0 {
                    delay_us(10);
                } else {
                    if r32(g + GBE_DID_INHWCTRL) & 0x1_0000 != 0 {
                        break;
                    }
                    delay_us(10);
                }
                tries += 1;
                if tries >= 10000 {
                    break;
                }
            }
            let target = (*FRM_CONTROL.get() & !1).wrapping_add(0x20);
            w32(g + GBE_FRM_CONTROL, target);
            let mut tries = 0;
            loop {
                if r32(g + GBE_FRM_INHWCTRL) == target {
                    return;
                }
                delay_us(10);
                tries += 1;
                if tries == 20000 {
                    return;
                }
            }
        }
    }

    /// Prepare to program the controller: stop it if it is running, or freeze the timing counter.
    pub fn freeze_or_quiesce() {
        let g = gbe();
        if r32(g + GBE_VT_XY) & VT_FREEZE == 0 {
            gbe_quiesce();
        } else {
            w32(g + GBE_VT_XY, 0);
            let mut tries = 0;
            loop {
                delay_us(1);
                tries += 1;
                if r32(g + GBE_VT_XY) & VT_FREEZE != VT_FREEZE || tries == 100 {
                    break;
                }
                w32(g + GBE_VT_XY, 0);
            }
        }
    }

    /// The decision at the end of start-up: full bring-up when the console is the display (variable or jumper),
    /// otherwise park the controller.
    pub fn display_init(_reason: u32) {
        let mut display = false;
        gbe_map_registers();
        let console = crate::env_core::getenv(VAR_CONSOLE.as_ptr());
        if !console.is_null() && (name_starts_with(console, b'g', b'G') || console_jumper_selects_display() != 0) {
            display = true;
        }
        if r32(CRIME_ID_LOW) == CRIME_ID_EXPECTED {
            gbe_quiesce();
            if display {
                select_monitor_timing();
                reset_rendering_engine();
                load_gamma_ramp();
                freeze_or_quiesce();
                build_framebuffer_tables();
                program_timing_and_dma();
                finish_bringup();
            } else {
                if *PANEL_PRESENT.get() != 0 {
                    if *PANEL_ID.get() == PANEL_7OF9 {
                        crate::crime_i2c::crime_i2c_fn_011230(gbe());
                    } else {
                        crate::crime_i2c::crime_i2c_fn_01120c(gbe());
                    }
                }
                w32(gbe() + GBE_VT_XY, VT_FREEZE);
                w32(gbe() + GBE_CTRLSTAT, CTRL_RESET);
            }
            let war = crate::env_core::getenv(VAR_NO_GBE_RESET_WAR.as_ptr());
            if war.is_null() || unsafe { *war } == 0 {
                no_reset_war_probe();
            }
        }
    }

    /// The display bring-up of `display_init` for a console that is not the display, which the NT ARC layer asks for.
    #[cfg(feature = "nt-arc")]
    pub fn bring_up_display() {
        gbe_quiesce();
        select_monitor_timing();
        reset_rendering_engine();
        load_gamma_ramp();
        freeze_or_quiesce();
        build_framebuffer_tables();
        program_timing_and_dma();
        finish_bringup();
    }

    // The drawing operations the console driver calls through its table. Each takes the rendering
    // engine's base as its first argument and waits for room in the engine's queue before writing.

    /// Wait until the engine's queue has fewer than `RE_QUEUE_LIMIT` entries pending.
    fn wait_queue() {
        loop {
            let status = r32(re() + RE_STATUS);
            if (((status >> RE_STATUS_DEPTH_SHIFT) & RE_STATUS_DEPTH_MASK) as i32) < RE_QUEUE_LIMIT {
                return;
            }
        }
    }

    /// Clear the pipeline's null registers when the TLB set-up above did not run.
    fn null_pipeline_if_needed() {
        if *crate::start::FIRST_START.get() == 0 {
            w32(re() + RE_PIPE_NULL_A, 0);
            w32(re() + RE_PIPE_NULL_B, 0);
        }
    }

    fn height() -> i32 {
        i32::from(*HEIGHT.get())
    }

    /// Turn the display on (`flag` 0: panel on, cursor on, clock running) or off (non-zero).
    pub fn gbe_display_fn_039bd0(base: u32, flag: u32) {
        if base != re() {
            return;
        }
        let g = gbe();
        if flag == 0 {
            if *PANEL_PRESENT.get() != 0 {
                crate::crime_i2c::crime_i2c_fn_0110b8(g);
            }
            w32(g + GBE_CRS_CTL, 1);
            w32(g + GBE_CTRLSTAT, CTRL_RUNNING);
        } else {
            if *PANEL_PRESENT.get() != 0 {
                crate::crime_i2c::crime_i2c_fn_01120c(g);
            }
            w32(g + GBE_CRS_CTL, 0);
            w32(g + GBE_CTRLSTAT, CTRL_STOPPED);
        }
    }

    /// Set the foreground colour: the byte goes in every lane of the engine's foreground and background-fill registers.
    pub fn unlisted_code_039c88(base: u32, colour: u32) {
        *PEN_COLOUR.get() = colour;
        let v = splat_byte(colour);
        w32(base + RE_FOREGROUND, v);
        w32(base + RE_BG_FILL, v);
    }

    /// Set colour-map entry `index` to the three components, after the colour-map FIFO has drained (or filled, on
    /// the later revisions).
    pub fn gbe_display_fn_039cb4(base: u32, index: u32, r: u32, g: u32, b: u32) {
        let revision = crm_revision() as u8;
        let fifo = gbe() + GBE_CMAP_FIFO;
        if revision < 2 {
            while r32(fifo) & CMAP_FIFO_FILL_MASK != 0 {}
        } else {
            while r32(fifo) & CMAP_FIFO_FILL_MASK != CMAP_FIFO_FILL_MASK {}
        }
        if base == re() {
            w32(gbe() + GBE_CMAP + index * 4, (r << 24) | (g << 16) | (b << 8));
        }
    }

    /// Fill the rectangle from (`x0`, `y0`) to (`x1`, `y1`), rows counted from the top.
    pub fn gbe_display_fn_039d88(base: u32, x0: u32, y0: u32, x1: u32, y1: u32) {
        wait_queue();
        null_pipeline_if_needed();
        let h = height() as u32;
        let mut top = h.wrapping_sub(y0);
        let bottom = h.wrapping_sub(y1);
        if top == 1 && bottom == 1 {
            top = 0;
        }
        let mode = if (bottom as i32) < (top as i32) { RE_PRIM_MODE_C } else { RE_PRIM_MODE_A };
        w32(base + RE_MODE, 0x2f8);
        w32(base + RE_PLANE_MASK_A, 3);
        w32(base + RE_PLANE_MASK_B, RE_MASK_ALL);
        w32(base + RE_VERTEX0, (x0 << 16) | (top & 0xffff));
        w32(base + RE_VERTEX1, (x1 << 16) | (bottom & 0xffff));
        w32(base + RE_PRIM_MODE, mode);
        w32(base + RE_START_DRAW, 0);
        w32(base + RE_FLUSH, 0);
    }

    /// Draw the single pixel (`x`, `y`).
    pub fn gbe_display_fn_039e6c(base: u32, x: u32, y: u32) {
        wait_queue();
        null_pipeline_if_needed();
        w32(base + RE_MODE, 0x2f8);
        w32(base + RE_PLANE_MASK_A, 3);
        w32(base + RE_PLANE_MASK_B, RE_MASK_ALL);
        w32(base + RE_PRIM_MODE, 0);
        w32(base + RE_VERTEX0, (x << 16) | ((height() as u32).wrapping_sub(y) & 0xffff));
        w32(base + RE_START_DRAW, 0);
        w32(re() + RE_FLUSH, 0);
    }

    /// Move the pen to (`x`, `y`).
    pub fn unlisted_code_039f18(_base: u32, x: u32, y: u32) {
        *PEN_X.get() = x as i32;
        *PEN_Y.get() = y as i32;
    }

    /// The glyph descriptor the console driver hands to `gbe_display_fn_039f30`.
    #[repr(C)]
    struct Glyph {
        bits: u32,
        width: i16,
        rows: i16,
        x_offset: i16,
        y_offset: i16,
        advance_x: i16,
        advance_y: i16,
    }

    /// Draw one glyph's bitmap at the pen, one stippled row at a time, and advance the pen.
    pub fn gbe_display_fn_039f30(base: u32, glyph: u32) {
        let glyph = unsafe { &*(glyph as usize as *const Glyph) };
        let x0 = (*PEN_X.get()).wrapping_sub(i32::from(glyph.x_offset));
        let mut y = (height().wrapping_sub(*PEN_Y.get())).wrapping_add(i32::from(glyph.y_offset));
        let width = i32::from(glyph.width);
        let mut rows = i32::from(glyph.rows);
        let mut bits = glyph.bits;
        wait_queue();
        null_pipeline_if_needed();
        w32(base + RE_MODE, 0x802f8);
        w32(base + RE_PLANE_MASK_A, 3);
        w32(base + RE_PLANE_MASK_B, RE_MASK_ALL);
        w32(base + RE_PRIM_MODE, RE_PRIM_MODE_E);
        let pair = |x: i32, y: i32| ((x as u32) << 16) | y as u32;
        let half = |at: u32| u32::from(crate::be::Be::be(unsafe { core::ptr::read(at as usize as *const u16) }));
        if width < 0x11 {
            while rows > 0 {
                w32(base + RE_STIPPLE_MODE, RE_STIPPLE_ON);
                w32(base + RE_VERTEX0, pair(x0, y));
                w32(base + RE_VERTEX1, pair(x0 + width - 1, y));
                w32(base + RE_STIPPLE_PATTERN, half(bits));
                w32(base + RE_START_DRAW, 0);
                bits += 2;
                wait_queue();
                rows -= 1;
                y -= 1;
            }
        } else if width < 0x21 {
            w32(base + RE_STIPPLE_MODE, RE_STIPPLE_OFF);
            while rows > 0 {
                let word = (half(bits) << 16) | half(bits + 2);
                w32(base + RE_VERTEX0, pair(x0, y));
                w32(base + RE_VERTEX1, pair(x0 + width - 1, y));
                w32(base + RE_STIPPLE_PATTERN, word);
                w32(base + RE_START_DRAW, 0);
                bits += 4;
                wait_queue();
                rows -= 1;
                y -= 1;
            }
        } else {
            let chunks = (width + 15) >> 4;
            let last = x0 + width - 1;
            while rows > 0 {
                let mut x = x0;
                for _ in 0..chunks {
                    let pattern = half(bits);
                    bits += 2;
                    let end = if last < x + 15 { last } else { x + 15 };
                    w32(base + RE_STIPPLE_MODE, RE_STIPPLE_ON);
                    w32(base + RE_VERTEX0, pair(x, y));
                    w32(base + RE_VERTEX1, pair(end, y));
                    w32(base + RE_STIPPLE_PATTERN, pattern);
                    w32(base + RE_START_DRAW, 0);
                    wait_queue();
                    x += 16;
                }
                rows -= 1;
                y -= 1;
            }
        }
        w32(re() + RE_FLUSH, 0);
        *PEN_X.get() += i32::from(glyph.advance_x);
        *PEN_Y.get() += i32::from(glyph.advance_y);
    }

    /// Copy the rectangle of size `w` by `h` from (`sx`, `sy`) to (`dx`, `dy`), choosing the direction so
    /// that overlapping ranges are not overwritten before they are read.
    pub fn gbe_display_fn_03a258(base: u32, sx: u32, sy: u32, dx: u32, dy: u32, w: u32, h: u32) {
        let screen = u32::from(*HEIGHT.get());
        let last = screen.wrapping_sub(dy).wrapping_sub(1);
        let src_top = screen.wrapping_sub(sy).wrapping_sub(h);
        let dst_top = screen.wrapping_sub(dy).wrapping_sub(h);
        wait_queue();
        null_pipeline_if_needed();
        w32(base + RE_MODE, RE_MODE_DEFAULT);
        w32(base + RE_PLANE_MASK_B, RE_MASK_ALL);
        w32(base + RE_PLANE_MASK_A, 3);
        w32(base + RE_SRC_OFFSET, 1);
        w32(base + RE_SRC_OFFSET2, 1);
        let dir = dst_top.wrapping_sub(src_top) as i32;
        let across = dx.wrapping_sub(sx) as i32;
        let edge = dx.wrapping_add(w).wrapping_sub(1);
        // The doubleword is the first vertex in its high word and the second in its low word, with the
        // low word's sign copied into the high one.
        let store = |x: u32, y: u32, x2: u32, y2: u32| {
            let a = (x << 16) | (y & 0xffff);
            let b = (x2 << 16) | (y2 & 0xffff);
            w64(base + RE_VERTEX0, (u64::from(a) << 32) | (b as i32 as i64 as u64));
        };
        if dir < 1 {
            if across < 1 {
                w32(base + RE_PRIM_MODE, RE_PRIM_MODE_A);
                store(dx, dst_top, edge, last);
                w32(base + RE_VERTEX2_START, (sx << 16) | (src_top & 0xffff));
            } else {
                w32(base + RE_PRIM_MODE, RE_PRIM_MODE_B);
                store(edge, dst_top, dx, last);
                w32(base + RE_VERTEX2_START, (edge.wrapping_sub(across as u32) << 16) | (src_top & 0xffff));
            }
        } else if across < 1 {
            w32(base + RE_PRIM_MODE, RE_PRIM_MODE_C);
            store(dx, last, edge, dst_top);
            w32(base + RE_VERTEX2_START, (sx << 16) | (last.wrapping_sub(dir as u32) & 0xffff));
        } else {
            w32(base + RE_PRIM_MODE, RE_PRIM_MODE_D);
            store(edge, last, dx, dst_top);
            w32(base + RE_VERTEX2_START, (edge.wrapping_sub(across as u32) << 16) | (last.wrapping_sub(dir as u32) & 0xffff));
        }
        w32(base + RE_FLUSH, 0);
    }

    /// Store the screen's width and height at the two addresses given.
    pub fn unlisted_code_03a5a8(_base: u32, width_out: u32, height_out: u32) {
        w32(width_out, u32::from(*WIDTH.get()));
        w32(height_out, u32::from(*HEIGHT.get()));
    }

    /// Place the hardware cursor at (x, y); only the rendering engine's handle is accepted.
    pub fn gbe_display_cursor_position(base: u32, x: u32, y: u32) {
        if base == re() {
            w32(*GBE_PTR.get() + GBE_CURSOR_POSITION, ((y << 16) & CURSOR_Y_MASK) | (x & 0xfff));
        }
    }

    /// The last slot of the operations table does nothing and returns 0.
    pub fn gbe_display_nothing() -> u32 {
        0
    }

    // The operations table the display driver hands out (stock 0x8105f1d4), called with the C convention.
    extern "C" fn op_power(a: u32, b: u32) {
        gbe_display_fn_039bd0(a, b)
    }
    extern "C" fn op_colour(a: u32, b: u32) {
        unlisted_code_039c88(a, b)
    }
    extern "C" fn op_palette(a: u32, i: u32, r: u32, g: u32, b: u32) {
        gbe_display_fn_039cb4(a, i, r, g, b)
    }
    extern "C" fn op_fill(a: u32, x0: u32, y0: u32, x1: u32, y1: u32) {
        gbe_display_fn_039d88(a, x0, y0, x1, y1)
    }
    extern "C" fn op_pixel(a: u32, x: u32, y: u32) {
        gbe_display_fn_039e6c(a, x, y)
    }
    extern "C" fn op_pen(a: u32, x: u32, y: u32) {
        unlisted_code_039f18(a, x, y)
    }
    extern "C" fn op_glyph(a: u32, g: u32) {
        gbe_display_fn_039f30(a, g)
    }
    extern "C" fn op_copy(a: u32, sx: u32, sy: u32, dx: u32, dy: u32, w: u32, h: u32) {
        gbe_display_fn_03a258(a, sx, sy, dx, dy, w, h)
    }
    extern "C" fn op_size(a: u32, w: u32, h: u32) {
        unlisted_code_03a5a8(a, w, h)
    }
    extern "C" fn op_cursor(a: u32, x: u32, y: u32) {
        gbe_display_cursor_position(a, x, y)
    }

    struct OpsTable([*const (); 10]);
    unsafe impl Sync for OpsTable {}

    static OPS_TABLE: OpsTable = OpsTable([
        op_power as extern "C" fn(u32, u32) as *const (),
        op_colour as extern "C" fn(u32, u32) as *const (),
        op_palette as extern "C" fn(u32, u32, u32, u32, u32) as *const (),
        op_fill as extern "C" fn(u32, u32, u32, u32, u32) as *const (),
        op_pixel as extern "C" fn(u32, u32, u32) as *const (),
        op_pen as extern "C" fn(u32, u32, u32) as *const (),
        op_glyph as extern "C" fn(u32, u32) as *const (),
        op_copy as extern "C" fn(u32, u32, u32, u32, u32, u32, u32) as *const (),
        op_size as extern "C" fn(u32, u32, u32) as *const (),
        op_cursor as extern "C" fn(u32, u32, u32) as *const (),
    ]);

    /// The address of the operations table, as stock's probe stores it for the display driver.
    pub fn display_ops_table() -> u32 {
        if !crate::be::LE_MIPS {
            return OPS_TABLE.0.as_ptr() as usize as u32;
        }
        // The terminal reads the table through the bus accessors, so it must hold big-endian words.
        static OPS_BE: Global<[u32; 10]> = Global::new([0; 10]);
        for (i, f) in OPS_TABLE.0.iter().enumerate() {
            OPS_BE.get()[i] = crate::be::Be::be(*f as usize as u32);
        }
        OPS_BE.as_ptr() as usize as u32
    }
}

#[cfg(target_arch = "mips")]
pub use target::*;

#[cfg(test)]
mod tests {
    use super::*;

    // Values the stock bring-up writes for the default 1280 by 1024 timing, from its captured requests.
    #[test]
    fn registers_for_1280_by_1024() {
        let t = &TIMINGS[T_1280_60];
        assert_eq!(timing_registers(t), [0x403406, 0x51e596, 0x400429, 0x4fb68d, 0x500690, 0x400429]);
        assert_eq!(dotclock_word(t), 0x10020f);
        assert_eq!(start_positions(t), [0xfd667c, 0xfd765a, 0xfd668c]);
    }

    #[test]
    fn tile_tables_for_three_tiles_a_row() {
        assert_eq!(tile_grid(1280, 1024), (3, 8));
        assert_eq!(tlb_row_entry(0, 3), 0x80d7_80d8_80d9_80d5);
        assert_eq!(tlb_row_entry(0, 4), 0x80d7_80d8_80d9_80da);
        assert_eq!(tlb_row_entry(5, 0), 0x80d5_80d5_80d5_80d5);
        assert_eq!(frame_size_tile(1280, 3), 0x48);
        assert_eq!(frame_size_tile(1024, 2), 0x40);
    }

    #[test]
    fn colour_helpers() {
        assert_eq!(reverse_bits(0x01), 0x80);
        assert_eq!(reverse_bits(0x06), 0x60);
        assert_eq!(gamma_word(0xff), 0xffff_ff00);
        assert_eq!(splat_byte(0x12), 0x1212_1212);
    }

    #[test]
    fn the_timing_table_has_the_stock_layout() {
        assert_eq!(core::mem::size_of::<VideoTiming>(), 0x30);
        assert_eq!(core::mem::offset_of!(VideoTiming, htotal), 0x14);
        assert_eq!(core::mem::offset_of!(VideoTiming, pll_m), 0x28);
        assert_eq!(TIMINGS[13].flags, 2);
        assert_eq!(TIMINGS[15].width, 1600);
    }
}
