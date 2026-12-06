//! The words of the commands a push and a fill send, token word first. Counts are payload words after the token, from
//! the design's section 6.1 table because kona-defs has none for host tokens; grades are that table's.
use kona_defs::token as t;

pub const LOADGC: u32 = t::WINDOW_SYSTEM_GRAPHICS_CONTEXT_LOAD;
pub const LOADPOS: u32 = t::WINDOW_SYSTEM_DRAWABLE_ORIGIN_SIZE_LOAD;
pub const LOADCLIP: u32 = t::WINDOW_SYSTEM_CLIP_LOAD;
pub const BOX: u32 = t::FILL_BOXES;
pub const PIX_SETUP: u32 = t::WINDOW_SYSTEM_PIXEL_PATH_SET_UP;
pub const PIX_WRITE: u32 = t::WINDOW_SYSTEM_PIXEL_WRITE;
pub const PIX_FINISH: u32 = t::WINDOW_SYSTEM_PIXEL_PATH_FINISH;
pub const RECT: u32 = t::FILL_RECTANGLES;
pub const DISPMODE: u32 = t::SET_PER_DISPLAY_ID_MODE_BYTE;

/// Payload counts, observed (kona `command-cut-short.md` section 4, design 6.1).
pub const LOADGC_WORDS: usize = 13;
pub const LOADPOS_WORDS: usize = 4;
/// The rectangle count, then one rectangle.
pub const LOADCLIP_WORDS: usize = 5;
pub const BOX_WORDS: usize = 2;
pub const RECT_WORDS: usize = 2;
/// A drawable word (zero: none), the display ID, then the mode byte.
pub const DISPMODE_WORDS: usize = 3;
pub const PIX_SETUP_WORDS: usize = 7;
/// The destination x and y; the pixels follow.
pub const PIX_WRITE_HEAD_WORDS: usize = 2;
pub const PIX_FINISH_WORDS: usize = 1;

/// The hardware pixel mode the pipe was set up in, which fixes the 13 graphics-context words and the push's set-up words.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    /// 24-plane RGBA12: a 32-bit mirror pixel, red in bits 23:16.
    Rgb24,
    /// 8-plane colour index.
    Index8,
}

/// Replicates an 8-bit component into 12 bits (observed, kona `x-state-words.md`).
const fn rep(c: u32) -> u32 {
    (c << 4) | (c >> 4)
}

impl Mode {
    /// Mirror bytes per pixel, which is also what the set-up's source code says.
    pub const fn bytes_per_pixel(self) -> u32 {
        match self {
            Mode::Rgb24 => 4,
            Mode::Index8 => 1,
        }
    }

    /// The colour as the two words of a graphics context; the constant `0x1ffe` is alpha, inferred.
    pub const fn colour(self, pixel: u32) -> [u32; 2] {
        match self {
            Mode::Rgb24 => {
                let (r, g, b) = (rep((pixel >> 16) & 0xff), rep((pixel >> 8) & 0xff), rep(pixel & 0xff));
                [(r << 8) | ((g >> 5) & 0x7f), (b << 14) | ((g & 0x1f) << 27) | 0x1ffe]
            }
            Mode::Index8 => [(pixel & 0xff) << 12, 0x1ffe],
        }
    }

    /// Plane write masks, all planes writable (observed).
    const fn masks(self) -> [u32; 2] {
        match self {
            Mode::Rgb24 => [0xff_ffff, 0xff_ffff],
            Mode::Index8 => [0xf0_0fff, 0],
        }
    }

    /// Words 6 to 12 of the graphics context for the mode, copy raster op (observed, design 6.1).
    const fn template(self) -> [u32; 7] {
        match self {
            Mode::Rgb24 => [0x2804, 0x6_0001, 1, 6, 8, 0, 0],
            Mode::Index8 => [0x180c, 0x4_0001, 1, 6, 5, 1, 1],
        }
    }

    /// Set-up words 0 to 3 of an image write: kind, source code, destination code, shift (observed).
    const fn setup(self) -> [u32; 4] {
        match self {
            Mode::Rgb24 => [0, 2, 2, 8],
            Mode::Index8 => [0, 0, 1, 8],
        }
    }
}

/// `X_LOADGC`. `fg` is the solid colour; `None` is an image write's zero colours. The background is pixel 0 either way.
pub fn loadgc(mode: Mode, fg: Option<u32>) -> [u32; 1 + LOADGC_WORDS] {
    let (f, b) = match fg {
        Some(p) => (mode.colour(p), mode.colour(0)),
        None => ([0; 2], [0; 2]),
    };
    let (m, tpl) = (mode.masks(), mode.template());
    [LOADGC, f[0], f[1], b[0], b[1], m[0], m[1], tpl[0], tpl[1], tpl[2], tpl[3], tpl[4], tpl[5], tpl[6]]
}

/// `X_PIX_SETUP` for an image write of `w` by `h` at bit offset 0.
pub fn pix_setup(mode: Mode, w: u32, h: u32) -> [u32; 1 + PIX_SETUP_WORDS] {
    let s = mode.setup();
    [PIX_SETUP, s[0], s[1], s[2], s[3], w, h, 0]
}

/// `X_LOADPOS`: the drawable's origin and size; the whole screen (observed, kona `display-id-painting.md`).
pub fn loadpos(w: u32, h: u32) -> [u32; 1 + LOADPOS_WORDS] {
    [LOADPOS, 0, 0, w, h]
}

/// `X_LOADCLIP` with one rectangle; the full-screen form is `1, 0, 0, w, h`, so the high edges are exclusive (observed for
/// that form only, K15).
pub fn loadclip(l: i32, t: i32, r: i32, b: i32) -> [u32; 1 + LOADCLIP_WORDS] {
    [LOADCLIP, 1, l as u32, t as u32, r as u32, b as u32]
}

/// A corner as the halfword pair a box word holds, x high (inferred from the module's two halfword stores).
const fn corner(x: i32, y: i32) -> u32 {
    ((x as u32) << 16) | (y as u32 & 0xffff)
}

/// `X_BOX` for the pixels `l..r` by `t..b`: the high corner goes as it is, outside the box (kona `box-edge-rule.md`). No y
/// offset: the module's is the stereo eye offset, zero in mono (inferred).
pub fn fill_box(l: i32, t: i32, r: i32, b: i32) -> [u32; 1 + BOX_WORDS] {
    [BOX, corner(l, t), corner(r, b)]
}

/// `X_RECT` for the pixels `x..x + w` by `y..y + h`: origin as signed halfwords, extent as unsigned ones, which saturate at
/// a halfword, with no flag for the high edge (software expectation, kona `box-edge-rule.md`).
pub fn fill_rect(x: i32, y: i32, w: u32, h: u32) -> [u32; 1 + RECT_WORDS] {
    [RECT, corner(x, y), (w.min(0xffff) << 16) | h.min(0xffff)]
}

/// The two header words of `X_PIX_WRITE`, with the token: the destination x and y (inferred, K15).
pub fn pix_write_head(x: i32, y: i32) -> [u32; 1 + PIX_WRITE_HEAD_WORDS] {
    [PIX_WRITE, x as u32, y as u32]
}

pub const fn pix_finish() -> [u32; 1 + PIX_FINISH_WORDS] {
    [PIX_FINISH, 0]
}

/// Pixel words an image write of `w` by `h` carries at `bytes` per pixel and bit offset 0: rows padded to whole words,
/// the last row not (observed, kona `command-cut-short.md` section 1).
pub const fn pixel_words(bytes: u32, w: u32, h: u32) -> u32 {
    if h == 0 {
        return 0;
    }
    let row = bytes * w;
    let padded = (row + 3) & !3;
    (h * padded - (padded - row) + 3) >> 2
}

/// The display ID our pixels carry: the write masks cover the colour planes only, so the ID planes keep their power-up value,
/// taken as 0 (inferred: IRIX paints each window's ID, kona `display-id-painting.md`, and the power-up ID is not graded).
pub const PIXEL_DISPLAY_ID: u32 = 0;

/// The mode byte of a main-plane direct-colour window: bit 4 direct colour, bit 2 clear because it is set only for RGB below
/// 24 bits (kona `command-table.md` section 7.4, `desktop-startup-packets.md`). What the frame manager does with it is unknown.
pub const MODE_DIRECT_COLOUR: u32 = 0x10;

/// `DISPMODE`: the mode byte of display ID `id`. The X server loads all 96 IDs itself, ID 0 as colour index (kona
/// `desktop-startup-packets.md`, step 7); no power-up value is graded.
pub fn dispmode(id: u32, mode: u32) -> [u32; 1 + DISPMODE_WORDS] {
    [DISPMODE, 0, id, mode]
}

/// `X_LOADGC` that paints main-plane display ID `id` (0 to 62) as IRIX does: only the ID planes writable (mask `0xfc`), the ID in
/// the second foreground and mask words (layout B, every board set but Reality's), words 6 to 12 fixed (kona `display-id-painting.md`).
pub const fn paint_gc(id: u32) -> [u32; 1 + LOADGC_WORDS] {
    debug_assert!(id <= 62);
    let (v, m) = ((id << 2) & 0xfc, 0xfcu32);
    let fg_l = ((v & 0xf) << 9) | ((v & 0xfff0) << 10);
    let wmask1 = ((m >> 12) & 0xf) | ((m & 0xfff) << 12);
    [LOADGC, 0, fg_l, 0, 0, 0, wmask1, 0x8, 0x1, 0x0, 0x6, 0x0, 0x1, 0x1]
}
