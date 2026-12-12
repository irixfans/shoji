//! The Express hardware cursor: VC1's 32 by 32 glyph in two bit planes at SRAM 0xa00, switched on by `sysctl` bit 5 and
//! coloured by colour-table entries 0x1c01 to 0x1c03. The register and colour-index facts are established (kernel and X
//! server); the plane order and the y rule are inferred (gr2 repository, devices/vc1-express, "Cursor").
use crate::palette;
use crate::Window;
use gdi_core::{Point, Pointer};
use gr2_defs::vc1_express as vc1;
use cmd_core::Stall;
use mmio::Io;

/// 128 half-words: plane A (colour 0x1c01), then plane B (0x1c02), each a row's high half-word first.
pub const GLYPH_WORDS: usize = 128;
const SRAM_GLYPH: u16 = 0xa00;
/// First of the three colour-table entries the X server writes the cursor colours to.
pub const CLUT_BASE: u16 = 0x1c01;
const REG_FRAME_TABLE: u16 = 0x00;
const REG_GLYPH: u16 = 0x20;
const REG_X: u16 = 0x22;
const REG_Y: u16 = 0x24;
const REG_MODE: u16 = 0x26;
/// Cursor logic (bit 4) and cursor display (bit 5); the PROM ends with both set.
const SYSCTL_LOGIC: u8 = 0x10;
const SYSCTL_DISPLAY: u8 = 0x20;
/// Below this x the glyph needs the timing file's x adjustment and the standard frame table.
const X_THRESHOLD: i32 = 32;
pub const FRAME_STANDARD: u16 = 0x800;
pub const FRAME_CURSOR: u16 = 0x900;

/// The timing file's cursor adjustments: the origin of VC1's timing coordinates against the first visible pixel.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Adjust {
    pub x: i32,
    pub y: i32,
}

/// The picture the pointer moves over: its lines, and whether it is the flat panel the I2C probe finds (monitor code 0x82).
/// The pointer's y counts lines of a 1024-line space from the top; a short CRT picture is the bottom `height` of them and a
/// panel the top 768 (gr2 `devices/vc1-express`, "What the clamped y term is for"; inferred).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Picture {
    pub height: u16,
    pub panel: bool,
}

impl Picture {
    /// The picture's own line for a pointer at `y`, which is what the kernel adds to the timing adjustment: `max(0, y + height -
    /// 1024)`, or `max(0, y)` for the panel. It replaces `y`, it is not added to it (the 1024-line screen would double).
    pub const fn line(self, y: i32) -> i32 {
        let line = if self.panel { y } else { y + self.height as i32 - 1024 };
        if line < 0 {
            0
        } else {
            line
        }
    }
}

/// Where the glyph goes: the two position registers and the frame table that goes with them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Place {
    pub x: u16,
    pub y: u16,
    pub frame: u16,
}

/// The two planes for `p`, black as plane A and white as plane B; None for a pointer over 32 by 32 or one that inverts
/// the screen, which the cursor cannot do.
pub fn glyph_words(p: &Pointer) -> Option<[u16; GLYPH_WORDS]> {
    if p.w == 0 || p.w > 32 || p.h > 32 {
        return None;
    }
    let live = !0u32 << (32 - p.w);
    let mut g = [0u16; GLYPH_WORDS];
    for r in 0..p.h as usize {
        let (and, xor) = (p.and[r], p.xor[r]);
        if and & xor & live != 0 {
            return None;
        }
        for (plane, bits) in [!and & !xor & live, !and & xor & live].into_iter().enumerate() {
            g[plane * 64 + 2 * r] = (bits >> 16) as u16;
            g[plane * 64 + 2 * r + 1] = bits as u16;
        }
    }
    Some(g)
}

/// The registers for the pointer at `at` with hot spot `hot`: x is the pointer less the hot spot, plus the timing adjustment
/// only under the threshold where the standard frame table is used; y is the picture's line for the pointer ([`Picture::line`])
/// less the hot spot, plus the timing adjustment, as the kernel's `Gr2PositionCursor` writes it. None where a register would
/// be negative.
pub fn place(at: Point, hot: Point, adj: Adjust, pic: Picture) -> Option<Place> {
    let x = at.x - hot.x;
    let (x, frame) = if x < X_THRESHOLD { (x + adj.x, FRAME_STANDARD) } else { (x, FRAME_CURSOR) };
    let y = pic.line(at.y) - hot.y + adj.y;
    Some(Place { x: u16::try_from(x).ok()?, y: u16::try_from(y).ok()?, frame })
}

fn reg<B: Io>(win: &Window, b: &mut B, r: u16, v: u16) {
    win.port_wr(b, vc1::addrhi::OFFSET, (r >> 8) as u8);
    win.port_wr(b, vc1::addrlo::OFFSET, r as u8);
    win.port16_wr(b, vc1::command::OFFSET, v);
}

/// Loads the glyph, points the cursor at it and sets the three colours: black, white and a third (unused) black.
pub fn load<B: Io + Stall>(win: &Window, b: &mut B, glyph: &[u16; GLYPH_WORDS]) -> Result<(), palette::Error> {
    win.port_wr(b, vc1::addrhi::OFFSET, (SRAM_GLYPH >> 8) as u8);
    win.port_wr(b, vc1::addrlo::OFFSET, SRAM_GLYPH as u8);
    glyph.iter().for_each(|&h| win.port16_wr(b, vc1::sram::OFFSET, h));
    reg(win, b, REG_MODE, 0);
    reg(win, b, REG_GLYPH, SRAM_GLYPH);
    palette::load_at(win, b, CLUT_BASE, [[0u8; 3], [255; 3], [0; 3]].into_iter())
}

/// Writes the position, and the frame table first when it changes. The retrace handler defers a table switch on a wide
/// screen to vertical blanking; there is no retrace hook here, so the switch is written at once.
pub fn position<B: Io>(win: &Window, b: &mut B, p: Place, frame_now: u16) {
    if p.frame != frame_now {
        reg(win, b, REG_FRAME_TABLE, p.frame);
    }
    reg(win, b, REG_X, p.x);
    reg(win, b, REG_Y, p.y);
}

/// Switches the cursor on (logic and display bits) or off (display bit only), keeping the other `sysctl` bits.
pub fn show<B: Io>(win: &Window, b: &mut B, on: bool) {
    let v = win.port_rd(b, vc1::sysctl::OFFSET);
    let v = if on { v | SYSCTL_LOGIC | SYSCTL_DISPLAY } else { v & !SYSCTL_DISPLAY };
    win.port_wr(b, vc1::sysctl::OFFSET, v);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Lane;
    use std::vec::Vec;

    const WIN: Window = Window { base: 0, lane: Lane::Through };
    const ADJ: Adjust = Adjust { x: 250, y: 35 };
    const FULL: Picture = Picture { height: 1024, panel: false };

    /// Logs stores as (offset, value) with a port's byte or half-word taken from its lane; the status read has room
    /// and `sysctl` reads back what was last written.
    struct Rig {
        ev: Vec<(u64, u32)>,
        sysctl: u8,
    }

    impl Io for Rig {
        fn io_read(&mut self, pa: u64, _: u8) -> u64 {
            match pa {
                0x6c11c => 0x0200_0000,
                0x6c058 => (self.sysctl as u64) << 24,
                _ => 0,
            }
        }
        fn io_write(&mut self, pa: u64, _: u8, v: u64) {
            let v = if pa == vc1::command::OFFSET || pa == vc1::sram::OFFSET { v >> 16 } else { v >> 24 };
            if pa == vc1::sysctl::OFFSET {
                self.sysctl = v as u8;
            }
            self.ev.push((pa, v as u32));
        }
        fn sync(&mut self) {}
    }

    impl Stall for Rig {
        fn stall_us(&mut self, _: u32) {}
    }

    fn rig() -> Rig {
        Rig { ev: Vec::new(), sysctl: 0x0c }
    }

    fn arrow() -> Pointer {
        let mut p = Pointer { w: 3, h: 2, and: [!0; 32], xor: [0; 32] };
        p.and[0] = 0x3fff_ffff;
        p.xor[0] = 0x4000_0000;
        p
    }

    fn pt(x: i32, y: i32) -> Point {
        Point { x, y }
    }

    /// Stores of one register: its address pair then the half-word.
    fn reg_write(r: u16, v: u16) -> [(u64, u32); 3] {
        [(vc1::addrhi::OFFSET, (r >> 8) as u32), (vc1::addrlo::OFFSET, r as u32 & 0xff), (vc1::command::OFFSET, v as u32)]
    }

    #[test]
    fn black_is_plane_a_white_plane_b_and_a_row_is_its_high_half_word_first() {
        let g = glyph_words(&arrow()).unwrap();
        assert_eq!((g[0], g[1]), (0x8000, 0));
        assert_eq!((g[64], g[65]), (0x4000, 0));
        assert_eq!(g.iter().filter(|&&h| h != 0).count(), 2);
    }

    #[test]
    fn a_pointer_that_inverts_the_screen_or_is_too_big_has_no_glyph() {
        let mut inv = arrow();
        inv.and[1] = 0x8000_0000;
        inv.xor[1] = 0x8000_0000;
        assert_eq!(glyph_words(&inv), None);
        let wide = Pointer { w: 33, h: 1, and: [!0; 32], xor: [0; 32] };
        assert_eq!(glyph_words(&wide), None);
        assert_eq!(glyph_words(&Pointer { w: 0, h: 1, and: [!0; 32], xor: [0; 32] }), None);
    }

    #[test]
    fn under_the_x_threshold_the_standard_table_and_the_x_adjustment_apply() {
        let p = place(pt(40, 100), pt(10, 4), ADJ, FULL).unwrap();
        assert_eq!(p, Place { x: 30 + 250, y: 96 + 35, frame: FRAME_STANDARD });
        // at the threshold the cursor frame table is used and no x adjustment
        let p = place(pt(42, 100), pt(10, 4), ADJ, FULL).unwrap();
        assert_eq!(p, Place { x: 32, y: 96 + 35, frame: FRAME_CURSOR });
    }

    #[test]
    fn a_1024_line_picture_follows_the_pointer_line_for_line_and_a_pointer_above_it_is_clamped() {
        assert_eq!((FULL.line(0), FULL.line(500), FULL.line(1023)), (0, 500, 1023));
        assert_eq!(FULL.line(-7), 0);
        let p = place(pt(100, 500), pt(0, 4), ADJ, FULL).unwrap();
        assert_eq!(p.y, 500 - 4 + 35, "the pointer's y once, not twice");
    }

    #[test]
    fn a_short_crt_picture_is_the_bottom_lines_so_the_pointer_is_taken_relative_to_where_it_starts() {
        let crt = Picture { height: 768, panel: false };
        // the picture starts at pointer line 1024 - 768 = 256; above it the register stays at the first line
        assert_eq!((crt.line(0), crt.line(255), crt.line(256), crt.line(300), crt.line(1023)), (0, 0, 0, 44, 767));
        assert_eq!(place(pt(100, 300), pt(0, 4), ADJ, crt).unwrap().y, 44 - 4 + 35);
        assert_eq!(place(pt(100, 10), pt(0, 0), ADJ, crt).unwrap().y, 35);
    }

    #[test]
    fn the_flat_panel_is_the_top_lines_and_needs_no_correction() {
        let panel = Picture { height: 768, panel: true };
        assert_eq!((panel.line(-3), panel.line(0), panel.line(100), panel.line(767)), (0, 0, 100, 767));
        assert_eq!(place(pt(100, 100), pt(0, 4), ADJ, panel).unwrap().y, 100 - 4 + 35);
    }

    #[test]
    fn a_position_that_would_be_negative_is_none() {
        assert_eq!(place(pt(0, 0), pt(300, 0), ADJ, FULL), None);
        assert_eq!(place(pt(5, 0), pt(0, 100), ADJ, FULL), None);
        assert!(place(pt(0, 0), pt(250, 35), ADJ, FULL).is_some());
    }

    #[test]
    fn a_load_writes_the_glyph_at_0xa00_then_the_mode_the_pointer_and_the_three_colours() {
        let mut r = rig();
        let g = glyph_words(&arrow()).unwrap();
        load(&WIN, &mut r, &g).unwrap();
        assert_eq!(r.ev[..2], [(vc1::addrhi::OFFSET, 0x0a), (vc1::addrlo::OFFSET, 0)]);
        let sram: Vec<u32> = r.ev.iter().filter(|e| e.0 == vc1::sram::OFFSET).map(|e| e.1).collect();
        assert_eq!(sram.len(), 128);
        assert_eq!((sram[0], sram[64]), (0x8000, 0x4000));
        let tail: Vec<_> = r.ev[2 + 128..].to_vec();
        let mut want = Vec::new();
        want.extend(reg_write(0x26, 0));
        want.extend(reg_write(0x20, 0xa00));
        assert_eq!(tail[..6], want[..]);
        // the colour table: index 0x1c01, then black, white, black
        assert!(tail[6..].contains(&(crate::bringup::ADDRHI, 0x1c)));
        assert!(tail[6..].contains(&(crate::bringup::ADDRLO, 0x01)));
        let rgb: Vec<u32> = tail[6..].iter().filter(|e| e.0 == crate::bringup::CLUT).map(|e| e.1).collect();
        assert_eq!(rgb, [0, 0, 0, 255, 255, 255, 0, 0, 0]);
    }

    #[test]
    fn a_position_writes_x_then_y_and_the_frame_table_only_when_it_changes() {
        let mut r = rig();
        position(&WIN, &mut r, Place { x: 300, y: 70, frame: FRAME_CURSOR }, FRAME_CURSOR);
        let mut want = Vec::new();
        want.extend(reg_write(0x22, 300));
        want.extend(reg_write(0x24, 70));
        assert_eq!(r.ev, want);
        let mut r = rig();
        position(&WIN, &mut r, Place { x: 280, y: 70, frame: FRAME_STANDARD }, FRAME_CURSOR);
        let mut want = Vec::new();
        want.extend(reg_write(0, 0x800));
        want.extend(reg_write(0x22, 280));
        want.extend(reg_write(0x24, 70));
        assert_eq!(r.ev, want);
    }

    #[test]
    fn showing_sets_both_cursor_bits_and_hiding_clears_only_display() {
        let mut r = rig();
        show(&WIN, &mut r, true);
        assert_eq!(r.sysctl, 0x3c);
        show(&WIN, &mut r, false);
        assert_eq!(r.sysctl, 0x1c);
    }
}
