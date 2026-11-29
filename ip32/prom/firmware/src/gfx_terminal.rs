//! The text terminal on the framebuffer: ANSI cursor, erase and scroll sequences into a 40-line
//! buffer, drawn through the display operations table and the toolkit. The display record is
//! shared with the toolkit (SGI's offsets); routines run over `Hw` so the host tests can replay them.

#![cfg_attr(not(target_arch = "mips"), allow(dead_code))]

use crate::rt::Global;

/// Offsets in the display record.
pub mod off {
    /// The display driver's operations table, then the device handle every operation takes first.
    pub const OPS: u32 = 0x00;
    pub const HANDLE: u32 = 0x04;
    /// The four-font table the glyph routine reads.
    pub const FONTS: u32 = 0x08;
    /// The pointer's position, buttons and callback: the toolkit's.
    pub const POINTER_X: u32 = 0x0c;
    pub const POINTER_Y: u32 = 0x10;
    pub const POINTER_BUTTONS: u32 = 0x14;
    pub const POINTER_CALLBACK: u32 = 0x18;
    /// The logo bitmap: width, height, run-length data.
    pub const LOGO_WIDTH: u32 = 0x1c;
    pub const LOGO_HEIGHT: u32 = 0x20;
    pub const LOGO_DATA: u32 = 0x24;
    pub const WIDTH: u32 = 0x28;
    pub const HEIGHT: u32 = 0x2c;
    /// Pixels per text line, the pen's distance up from the line's bottom, whether characters 1 and 6
    /// draw, and the two palette indexes text uses (background first).
    pub const LINE_HEIGHT: u32 = 0x30;
    pub const BASELINE: u32 = 0x34;
    pub const SPECIAL_GLYPHS: u32 = 0x38;
    pub const BG_COLOR: u32 = 0x3c;
    pub const FG_COLOR: u32 = 0x40;
    /// Copies of the pair that `ESC [ 0 m` restores.
    pub const FG_DEFAULT: u32 = 0x44;
    pub const BG_DEFAULT: u32 = 0x48;
    /// The page colour's red, green and blue.
    pub const PAGE_RED: u32 = 0x4c;
    pub const PAGE_GREEN: u32 = 0x50;
    pub const PAGE_BLUE: u32 = 0x54;
    /// 0 drawing as characters arrive, 1 redraw everything, 2 not yet switched on, 3 graphics.
    pub const MODE: u32 = 0x58;
    /// The escape parser: 0 text, 1 after ESC, 2 in a CSI sequence, 3 after "CSI space".
    pub const PARSE_STATE: u32 = 0x59;
    /// Window origin (left, bottom), rows and columns of the text area, the cursor's row and column.
    pub const ORIGIN_X: u32 = 0x5a;
    pub const ORIGIN_Y: u32 = 0x5c;
    pub const ROWS: u32 = 0x5e;
    pub const COLS: u32 = 0x60;
    pub const ROW: u32 = 0x62;
    pub const COL: u32 = 0x64;
    /// Five halfwords of parameters; the last doubles as the parameter count.
    pub const PARAMS: u32 = 0x66;
    pub const PARAM_COUNT: u32 = 0x6e;
    pub const FLAGS: u32 = 0x70;
    /// The attribute bits OR-ed into each cell as it is written.
    pub const ATTR: u32 = 0x72;
    /// Forty line pointers, then forty line buffers of `LINE_SIZE` bytes.
    pub const LINES: u32 = 0x74;
    pub const BUFFERS: u32 = 0x114;
    pub const LINE_SIZE: u32 = 0xa2;
    pub const LINE_COUNT: u32 = 40;
    pub const SIZE: u32 = BUFFERS + LINE_COUNT * LINE_SIZE;
}
use off::*;

/// `FLAGS` bits: the cursor is hidden, the window list was reset, a line wraps at the right edge,
/// a pending redraw (`ESC [ ? 39 h`), the tall layout.
pub const FLAG_CURSOR_HIDDEN: u16 = 0x01;
pub const FLAG_WRAP: u16 = 0x04;
pub const FLAG_REDRAW: u16 = 0x08;
pub const FLAG_TALL: u16 = 0x10;

/// `ATTR` and cell bits (a cell is the attribute halfword's high byte over the character).
const ATTR_UNDERLINE: u16 = 0x100;
const ATTR_REVERSE: u16 = 0x200;
const ATTR_OVERLINE: u16 = 0x400;
const ATTR_BOLD: u16 = 0x800;

/// The screen modes `select_mode` takes.
pub const MODE_TEXT_40: u32 = 0x4702;
pub const MODE_TEXT_20: u32 = 0x4703;
pub const MODE_TEXT_GUI: u32 = 0x4705;

/// The display operations table's slots.
pub const OP_INIT: u32 = 0;
pub const OP_COLOR: u32 = 1;
pub const OP_PALETTE: u32 = 2;
pub const OP_LINE: u32 = 3;
pub const OP_MOVE: u32 = 5;
pub const OP_COPY: u32 = 7;

use crate::gfx_terminal_regs::{FONT_TABLE, LOGO_ADDR, LOGO_H, LOGO_W};

const FONT_ENTRY_SIZE: u32 = 12;

/// Palette entries set before the page colour: index, red, green, blue.
pub const PALETTE_BASE: [(u32, u32, u32, u32); 23] = [
    (0, 0, 0, 0),
    (1, 255, 0, 0),
    (2, 0, 255, 0),
    (3, 255, 255, 0),
    (4, 0, 0, 255),
    (5, 255, 0, 255),
    (6, 0, 255, 255),
    (7, 240, 240, 240),
    (51, 85, 85, 85),
    (52, 198, 113, 113),
    (53, 113, 198, 113),
    (54, 142, 142, 56),
    (55, 113, 113, 198),
    (56, 142, 56, 142),
    (57, 56, 131, 131),
    (58, 170, 170, 170),
    (35, 42, 42, 42),
    (36, 85, 85, 85),
    (37, 128, 128, 128),
    (38, 170, 170, 170),
    (39, 213, 213, 213),
    (8, 127, 158, 191),
    (14, 64, 64, 192),
];
/// The tinted pairs set after the page colour.
pub const PALETTE_TINTS: [(u32, u32, u32, u32); 13] = [
    (20, 85, 85, 213),
    (21, 128, 128, 255),
    (22, 85, 213, 213),
    (23, 128, 255, 255),
    (24, 85, 213, 85),
    (25, 128, 255, 128),
    (26, 213, 85, 213),
    (27, 255, 128, 255),
    (28, 213, 85, 85),
    (29, 255, 128, 128),
    (30, 194, 142, 142),
    (31, 142, 99, 99),
    (32, 113, 113, 198),
];
/// The last three entries: the tagline, the logo and its shadow.
pub const PALETTE_LOGO: [(u32, u32, u32, u32); 3] = [(48, 255, 255, 0), (49, 75, 0, 131), (50, 95, 95, 146)];
/// The 160-step background ramp: first index, step count, start and increment of each channel in 16.16.
const RAMP_FIRST: u32 = 0x60;
const RAMP_STEPS: u32 = 160;
const RAMP_START: [u32; 3] = [0x5f_0000, 0x5f_0000, 0x8f_0000];
const RAMP_STEP: [u32; 3] = [0x8199, 0xb800, 0xb333];

/// The page colour when the `pagecolor` variable is not set.
const PAGE_COLOR_DEFAULT: [u32; 3] = [0x60, 0x60, 0x70];

/// External routines the terminal calls, named for what they do; each comment gives the arguments.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ext {
    /// (display) make it the toolkit's current display.
    SetDisplay,
    ResetWindows,
    RedrawWindows,
    ScreenHeight,
    ScreenWidth,
    /// (left, bottom, width, height) -> window.
    NewWindow,
    WindowAttach,
    WindowShow,
    /// (window, callback, display)
    WindowOnRedraw,
    /// (text, 3) -> width in pixels.
    TextWidth,
    /// (display, x0, y0, x1, y1): fill the gradient behind the console window.
    FillBackground,
    /// (display, code, special)
    DrawGlyph,
    DrawBanner,
    /// The pointer device's idle poll.
    PollPointer,
    /// The bell: an empty hook.
    Bell,
    /// (buffer, 1)
    Longjmp,
}

/// What the terminal needs from the machine: RAM, the display operations, the toolkit and the
/// statics. The target's implementation is `Target`; tests record the calls.
pub trait Hw {
    fn r8(&self, a: u32) -> u8;
    fn r16(&self, a: u32) -> u16;
    fn r32(&self, a: u32) -> u32;
    fn w8(&mut self, a: u32, v: u8);
    fn w16(&mut self, a: u32, v: u16);
    fn w32(&mut self, a: u32, v: u32);
    /// The display record's address.
    fn display(&self) -> u32;
    /// Whether this is the first start (stock's flag word at 0x81054260).
    fn first_start(&self) -> bool;
    /// The caption text the console window's button shows (0 for none) and the buffer the window's
    /// redraw returns to (0 for none): both set through the driver's ioctl.
    fn caption(&self) -> u32;
    fn jump_buffer(&self) -> u32;
    /// Non-zero stops `write` taking bytes (stock's word at 0x81071810, which nothing sets).
    fn writes_suppressed(&self) -> bool;
    /// The address the bitmap data at stock address `addr` has in memory.
    fn asset(&self, addr: u32) -> u32;
    /// Where the four-font table lives and the address the window redraw callback has.
    fn font_table(&self) -> u32;
    fn redraw_callback(&self) -> u32;
    /// The `pagecolor` variable as red, green, blue, or none when it is not set.
    fn page_color(&mut self) -> Option<[u32; 3]>;
    /// Call entry `slot` of the display operations table with `args` (the handle first).
    fn ops(&mut self, d: u32, slot: u32, args: &[u32]);
    fn ext(&mut self, call: Ext, args: &[u32]) -> u32;
    /// Read the operations table pointer at `d` (0 when no driver has been probed).
    fn ops_table(&self, d: u32) -> u32 {
        self.r32(d + OPS)
    }
    fn rs16(&self, a: u32) -> i32 {
        i32::from(self.r16(a) as i16)
    }
}

/// Half of `v`, rounding toward zero (stock adds one to a negative value before the shift).
fn half(v: i32) -> i32 {
    if v < 0 { (v + 1) >> 1 } else { v >> 1 }
}

fn line_slot(d: u32, row: i32) -> u32 {
    d.wrapping_add(LINES).wrapping_add((row as u32) << 2)
}

fn line_of<H: Hw>(h: &H, d: u32, row: i32) -> u32 {
    h.r32(line_slot(d, row))
}

/// The line of the cursor's row.
fn cursor_line<H: Hw>(h: &H, d: u32) -> u32 {
    line_of(h, d, h.rs16(d + ROW))
}

fn mark_dirty<H: Hw>(h: &mut H, line: u32) {
    h.w8(line + 1, 1);
}

/// 0x810301e4: text colour for a background: 0 (black) when the page colour is nearer white, else 7.
pub fn text_color(r: u32, g: u32, b: u32) -> u32 {
    crate::gfx_crm_driver::contrast_color(r, g, b)
}

/// 0x81030270: the colour map, set up through the driver, and the text colour.
pub fn init_colormap<H: Hw>(h: &mut H, d: u32) {
    let handle = h.r32(d + HANDLE);
    let set = |h: &mut H, e: (u32, u32, u32, u32)| h.ops(d, OP_PALETTE, &[handle, e.0, e.1, e.2, e.3]);
    for e in PALETTE_BASE {
        set(h, e);
    }
    let [r, g, b] = h.page_color().unwrap_or(PAGE_COLOR_DEFAULT);
    set(h, (9, r, g, b));
    set(h, (10, r, g, b));
    h.w32(d + PAGE_RED, r);
    h.w32(d + PAGE_GREEN, g);
    h.w32(d + PAGE_BLUE, b);
    for e in PALETTE_TINTS {
        set(h, e);
    }
    let mut acc = RAMP_START;
    for i in 0..RAMP_STEPS {
        set(h, (RAMP_FIRST + i, acc[0] >> 16, acc[1] >> 16, acc[2] >> 16));
        for c in 0..3 {
            acc[c] = acc[c].wrapping_add(RAMP_STEP[c]);
        }
    }
    for e in PALETTE_LOGO {
        set(h, e);
    }
    #[cfg(feature = "boot-art")]
    for (i, r, g, b) in shojiart::badge::PALETTE.into_iter().chain(crate::boot_art::mark::PALETTE) {
        set(h, (u32::from(i), u32::from(r), u32::from(g), u32::from(b)));
    }
    let color = text_color(r, g, b);
    h.w32(d + FG_COLOR, color);
    h.w32(d + FG_DEFAULT, color);
}

/// 0x81030890: place the text area in the screen, empty the lines and hand each a buffer.
pub fn init_geometry<H: Hw>(h: &mut H, d: u32) {
    let cols = h.rs16(d + COLS);
    let width = h.r32(d + WIDTH) as i32;
    let t = width.wrapping_sub(cols.wrapping_mul(9));
    h.w16(d + ATTR, 0);
    h.w8(d + MODE, 1);
    h.w16(d + ORIGIN_X, half(t.wrapping_sub(4)) as u16);
    let rows = h.rs16(d + ROWS);
    let t = (h.r32(d + HEIGHT) as i32).wrapping_sub((h.r32(d + LINE_HEIGHT) as i32).wrapping_mul(rows));
    let y = if h.r16(d + FLAGS) & FLAG_TALL == 0 {
        half(t.wrapping_sub(4))
    } else {
        half(t.wrapping_sub(66)).wrapping_add(50)
    };
    h.w16(d + ORIGIN_Y, y as u16);
    h.w16(d + ROW, 0);
    h.w16(d + COL, 0);
    h.w32(d + LOGO_WIDTH, LOGO_W);
    h.w32(d + LOGO_HEIGHT, LOGO_H);
    let logo = h.asset(LOGO_ADDR);
    h.w32(d + LOGO_DATA, logo);
    // The last line gets the first buffer, so the buffers fill the slots from the end.
    for i in 0..LINE_COUNT {
        let buffer = d + BUFFERS + i * LINE_SIZE;
        h.w8(buffer + 1, 1);
        h.w8(buffer, 0);
        h.w32(d + LINES + (LINE_COUNT - 1 - i) * 4, buffer);
    }
}

/// 0x810309a0: choose a text mode: line height, row and column counts, colours and flags, then
/// shrink the area until it fits the screen.
pub fn select_mode<H: Hw>(h: &mut H, d: u32, mode: u32) {
    let flags = h.r16(d + FLAGS) & 0xffe7;
    h.w16(d + FLAGS, flags);
    let pick = |h: &H| text_color(h.r32(d + PAGE_RED), h.r32(d + PAGE_GREEN), h.r32(d + PAGE_BLUE));
    match mode {
        MODE_TEXT_20 => {
            h.w32(d + LINE_HEIGHT, 20);
            h.w32(d + BASELINE, 6);
            h.w32(d + SPECIAL_GLYPHS, 1);
            h.w16(d + COLS, 80);
            h.w16(d + ROWS, 20);
            h.w32(d + BG_COLOR, 10);
            let c = pick(h);
            h.w32(d + FG_COLOR, c);
            let f = h.r16(d + FLAGS) | 5;
            h.w16(d + FLAGS, f);
            h.ext(Ext::ResetWindows, &[]);
        }
        MODE_TEXT_GUI => {
            select_mode(h, d, MODE_TEXT_20);
            let f = h.r16(d + FLAGS) | 7;
            h.w16(d + FLAGS, f);
        }
        _ => {
            h.w32(d + LINE_HEIGHT, 17);
            h.w32(d + BASELINE, 4);
            h.w32(d + SPECIAL_GLYPHS, 0);
            h.w32(d + BG_COLOR, 9);
            let c = pick(h);
            h.w32(d + FG_COLOR, c);
            let f = h.r16(d + FLAGS) & 0xfffa;
            h.w16(d + FLAGS, f);
            h.w16(d + COLS, 80);
            h.w16(d + ROWS, 40);
            let f = h.r16(d + FLAGS) | 4;
            h.w16(d + FLAGS, f);
            h.ext(Ext::ResetWindows, &[]);
        }
    }
    let height = (h.r32(d + HEIGHT) as i32).wrapping_sub(90);
    let line = h.r32(d + LINE_HEIGHT) as i32;
    let mut rows = h.rs16(d + ROWS);
    while !(line.wrapping_mul(rows) < height) {
        h.w16(d + ROWS, rows.wrapping_sub(4) as u16);
        rows = h.rs16(d + ROWS);
    }
    let width = (h.r32(d + WIDTH) as i32).wrapping_sub(96);
    let mut cols = h.rs16(d + COLS);
    while !(cols.wrapping_mul(9) < width) {
        h.w16(d + COLS, cols.wrapping_sub(8) as u16);
        cols = h.rs16(d + COLS);
    }
    let v = h.r32(d + FG_COLOR);
    h.w32(d + FG_DEFAULT, v);
    let v = h.r32(d + BG_COLOR);
    h.w32(d + BG_DEFAULT, v);
}

/// 0x81030b70: the console window's redraw: clear to the gradient, then leave through the saved
/// jump buffer when there is one.
pub fn window_redraw<H: Hw>(h: &mut H, d: u32) {
    h.ext(Ext::ResetWindows, &[]);
    let (w, ht) = (h.r32(d + WIDTH), h.r32(d + HEIGHT));
    h.ext(Ext::FillBackground, &[d, 0, 0, w.wrapping_sub(1), ht.wrapping_sub(1)]);
    let buffer = h.jump_buffer();
    if buffer != 0 {
        h.ext(Ext::Longjmp, &[buffer, 1]);
    }
}

/// 0x81030bd0: lay the text area out (`framed` draws the bevelled frame, otherwise the geometry is
/// set again) and, with `window`, put the caption button in a window of the toolkit.
pub fn draw_console_window<H: Hw>(h: &mut H, d: u32, window: u32, framed: u32) {
    if framed == 0 && h.r16(d + FLAGS) & 2 == 0 {
        let (w, ht) = (h.r32(d + WIDTH), h.r32(d + HEIGHT));
        h.ext(Ext::FillBackground, &[d, 0, 0, w.wrapping_sub(1), ht.wrapping_sub(1)]);
    }
    if window != 0 {
        let f = h.r16(d + FLAGS) | FLAG_TALL;
        h.w16(d + FLAGS, f);
    }
    if framed != 0 {
        let (x, y) = (h.rs16(d + ORIGIN_X), h.rs16(d + ORIGIN_Y));
        let (rows, cols) = (h.rs16(d + ROWS), h.rs16(d + COLS));
        let line = h.r32(d + LINE_HEIGHT) as i32;
        let top = y.wrapping_add(rows.wrapping_mul(line)).wrapping_add(5);
        let display = h.display();
        draw_frame(h, display, x - 2, y - 2, x.wrapping_add(cols * 9).wrapping_add(5), top);
    } else {
        init_geometry(h, d);
    }
    if window != 0 {
        let caption = h.caption();
        let mut width = (h.ext(Ext::TextWidth, &[caption, 3]) as i32).wrapping_add(20);
        if width < 75 {
            width = 75;
        }
        let (x, y) = (h.rs16(d + ORIGIN_X), h.rs16(d + ORIGIN_Y));
        let cols = h.rs16(d + COLS);
        let left = x.wrapping_add(cols * 9).wrapping_sub(width).wrapping_add(5);
        let handle = h.ext(Ext::NewWindow, &[left as u32, (y - 39) as u32, width as u32, 28]);
        let caption = h.caption();
        if caption != 0 {
            // The call takes the caption as its second argument (a1 still holds it at the call).
            h.ext(Ext::WindowAttach, &[handle, caption]);
        }
        if framed != 0 {
            h.ext(Ext::WindowShow, &[handle]);
        }
        let callback = h.redraw_callback();
        h.ext(Ext::WindowOnRedraw, &[handle, callback, d]);
    }
}

/// 0x81030d5c: the outline of the rectangle (x0, y0) to (x1, y1) in the current colour: left, top,
/// right, bottom.
pub fn outline_rect<H: Hw>(h: &mut H, d: u32, x0: i32, y0: i32, x1: i32, y1: i32) {
    let handle = h.r32(d + HANDLE);
    let line = |h: &mut H, a: i32, b: i32, c: i32, e: i32| {
        h.ops(d, OP_LINE, &[handle, a as u32, b as u32, c as u32, e as u32]);
    };
    line(h, x0, y0, x0, y1);
    line(h, x0, y0, x1, y0);
    line(h, x1, y0, x1, y1);
    line(h, x0, y1, x1, y1);
}

/// 0x81030e14: the bevelled frame round the text area: a dark border, then three bands of
/// shaded lines on each side. The frame's corners are (xl, yl) and (xr, yt).
pub fn draw_frame<H: Hw>(h: &mut H, d: u32, xl: i32, yl: i32, xr: i32, yt: i32) {
    let handle = h.r32(d + HANDLE);
    let tall = h.r16(d + FLAGS) & FLAG_TALL != 0;
    let y_low = yl - if tall { 45 } else { 13 };
    let color = |h: &mut H, c: u32| h.ops(d, OP_COLOR, &[handle, c]);
    let line = |h: &mut H, a: i32, b: i32, c: i32, e: i32| {
        h.ops(d, OP_LINE, &[handle, a as u32, b as u32, c as u32, e as u32]);
    };
    color(h, 39);
    line(h, xr + 3, yl - 3, xr + 11, yt + 3);
    line(h, xl - 11, yl - 3, xl - 3, yt + 3);
    line(h, xl - 11, yt + 3, xr + 11, yt + 11);
    line(h, xl - 11, y_low, xr + 11, yl - 3);
    let a = [38, 37, 36, 0];
    for i in 0..4 {
        color(h, a[i]);
        let k = i as i32;
        line(h, xl - 12 - k, y_low - k, xr + 12 + k, y_low - k);
    }
    for i in 0..4 {
        color(h, a[i]);
        let k = i as i32;
        line(h, xr + 12 + k, y_low - k, xr + 12 + k, yt + 12 + k);
    }
    let white = [7, 7, 7, 0];
    for i in 0..4 {
        color(h, white[i]);
        let k = i as i32;
        line(h, xl - 12 - k, yt + 12 + k, xr + 12 + k, yt + 12 + k);
    }
    for i in 0..4 {
        color(h, white[i]);
        let k = i as i32;
        line(h, xl - 12 - k, y_low - k, xl - 12 - k, yt + 12 + k);
    }
    let b = [36, 39, 7];
    for i in 0..3 {
        color(h, b[i]);
        let k = i as i32;
        line(h, xl - k, yl - k, xr + k, yl - k);
    }
    for i in 0..3 {
        color(h, b[i]);
        let k = i as i32;
        line(h, xr + k, yl - k, xr + k, yt + k);
    }
    let c = [35, 36, 37];
    for i in 0..3 {
        color(h, c[i]);
        let k = i as i32;
        line(h, xl - k, yt + k, xr + k, yt + k);
    }
    for i in 0..3 {
        color(h, c[i]);
        let k = i as i32;
        line(h, xl - k, yl - k, xl - k, yt + k);
    }
}

/// Draw one cell's character: the attribute lines the cell asks for first, then the glyph.
fn draw_cell_glyph<H: Hw>(h: &mut H, d: u32, cell_addr: u32) {
    let mut cell = h.r16(cell_addr);
    if cell & ATTR_UNDERLINE != 0 {
        h.ext(Ext::DrawGlyph, &[d, 2, 1]);
        cell = h.r16(cell_addr);
    } else if cell & ATTR_OVERLINE != 0 {
        h.ext(Ext::DrawGlyph, &[d, 2, 1]);
        h.ext(Ext::DrawGlyph, &[d, 5, 1]);
        cell = h.r16(cell_addr);
    }
    h.ext(Ext::DrawGlyph, &[d, u32::from(cell & 0xff), 0]);
}

/// 0x810312ac: draw what changed. Lines are drawn top to bottom, the cursor block over its cell and,
/// when everything was marked for redraw, the frame.
pub fn refresh<H: Hw>(h: &mut H, d: u32) {
    let handle = h.r32(d + HANDLE);
    if h.r8(d + MODE) == 3 {
        return;
    }
    let x0 = h.rs16(d + ORIGIN_X);
    let left = x0 + 2;
    let line_h = h.r32(d + LINE_HEIGHT) as i32;
    let rows = h.rs16(d + ROWS);
    let cols = h.rs16(d + COLS);
    let right = left + cols * 9 - 1;
    let mut y = h.rs16(d + ORIGIN_Y).wrapping_add(line_h.wrapping_mul(rows)).wrapping_add(2);
    let color = |h: &mut H, c: u32| h.ops(d, OP_COLOR, &[handle, c]);
    for i in 0..rows {
        let line = line_of(h, d, i);
        y = y.wrapping_sub(line_h);
        if h.r8(d + MODE) != 0 || h.r8(line + 1) != 0 {
            h.ext(Ext::PollPointer, &[]);
            let top = y.wrapping_add(line_h).wrapping_sub(1);
            let baseline = (h.r32(d + BASELINE) as i32).wrapping_add(y);
            let bg = h.r32(d + BG_COLOR);
            let fg = h.r32(d + FG_COLOR);
            color(h, bg);
            h.ops(d, OP_LINE, &[handle, left as u32, y as u32, right as u32, top as u32]);
            h.ops(d, OP_MOVE, &[handle, left as u32, baseline as u32]);
            let len = i32::from(h.r8(line));
            let mut x = left;
            for k in 0..len {
                let cell = line + 2 + 2 * k as u32;
                if h.r16(cell) & ATTR_REVERSE == 0 {
                    color(h, fg);
                } else {
                    color(h, fg);
                    h.ops(d, OP_LINE, &[handle, x as u32, y as u32, (x + 8) as u32, top as u32]);
                    color(h, bg);
                }
                draw_cell_glyph(h, d, cell);
                x += 9;
            }
        }
        mark_clean(h, line);
    }
    let flags = h.r16(d + FLAGS);
    let col = h.rs16(d + COL);
    if flags & FLAG_CURSOR_HIDDEN == 0 && (flags & FLAG_WRAP != 0 || col < cols) {
        let cx = x0 + col * 9 + 2;
        let row = h.rs16(d + ROW);
        let cy = h
            .rs16(d + ORIGIN_Y)
            .wrapping_add(line_h.wrapping_mul(rows - row - 1))
            .wrapping_add(2);
        color(h, 2);
        h.ops(d, OP_LINE, &[handle, cx as u32, cy as u32, (cx + 8) as u32, (cy + line_h - 1) as u32]);
        let line = line_of(h, d, row);
        if col < i32::from(h.r8(line)) {
            let fg = h.r32(d + FG_COLOR);
            color(h, fg);
            let baseline = (h.r32(d + BASELINE) as i32).wrapping_add(cy);
            h.ops(d, OP_MOVE, &[handle, cx as u32, baseline as u32]);
            let cell = h.r16(line + 2 + 2 * col as u32);
            h.ext(Ext::DrawGlyph, &[d, u32::from(cell & 0xff), 0]);
        }
    }
    if h.r8(d + MODE) == 1 {
        let w = cols * 9 + 4;
        let text_h = rows.wrapping_mul(line_h).wrapping_add(4);
        let (x, y) = (h.rs16(d + ORIGIN_X), h.rs16(d + ORIGIN_Y));
        draw_frame(h, d, x - 2, y - 2, x + w + 1, y + text_h + 1);
        let bg = h.r32(d + BG_COLOR);
        color(h, bg);
        let (x, y) = (h.rs16(d + ORIGIN_X), h.rs16(d + ORIGIN_Y));
        outline_rect(h, d, x - 1, y - 1, x + w, y + text_h);
        color(h, bg);
        outline_rect(h, d, x, y, x + w - 1, y + text_h - 1);
        outline_rect(h, d, x + 1, y + 1, x + w - 2, y + text_h - 2);
        if h.r16(d + FLAGS) & FLAG_TALL != 0 {
            h.ext(Ext::RedrawWindows, &[]);
        }
    }
    h.w8(d + MODE, 0);
}

fn mark_clean<H: Hw>(h: &mut H, line: u32) {
    h.w8(line + 1, 0);
}

/// 0x810317c4: open a blank line at `from` by moving lines `from..to` down one; the line that
/// falls off the end is reused, emptied.
pub fn insert_line<H: Hw>(h: &mut H, d: u32, from: i32, to: i32) {
    let saved = line_of(h, d, to);
    let mut i = to;
    while from < i {
        let moved = line_of(h, d, i - 1);
        h.w32(line_slot(d, i), moved);
        mark_dirty(h, moved);
        i -= 1;
    }
    h.w32(line_slot(d, i), saved);
    mark_dirty(h, saved);
    h.w8(saved, 0);
}

/// 0x8103188c: remove the line at `from` by moving lines `from+1..=to` up one, scrolling with the
/// driver's copy operation when it has one; the removed line is reused at `to`, emptied.
pub fn delete_line<H: Hw>(h: &mut H, d: u32, from: i32, to: i32) {
    let ops = h.ops_table(d);
    let copy = h.r32(ops + 4 * OP_COPY);
    let saved = line_of(h, d, from);
    if copy != 0 {
        let handle = h.r32(d + HANDLE);
        let line_h = h.r32(d + LINE_HEIGHT) as i32;
        let (x, y0, rows, cols) =
            (h.rs16(d + ORIGIN_X), h.rs16(d + ORIGIN_Y), h.rs16(d + ROWS), h.rs16(d + COLS));
        let top = y0.wrapping_add(line_h.wrapping_mul(rows - to - 1)).wrapping_add(2);
        let args = [
            handle,
            (x - 1) as u32,
            top as u32,
            (x - 1) as u32,
            line_h.wrapping_add(top) as u32,
            (cols * 9 + 5) as u32,
            line_h.wrapping_mul(to - from).wrapping_sub(1) as u32,
        ];
        h.ops(d, OP_COPY, &args);
        let last = line_of(h, d, to);
        mark_dirty(h, last);
    }
    let mut i = from;
    while i < to {
        let next = line_of(h, d, i + 1);
        h.w32(line_slot(d, i), next);
        if copy == 0 {
            mark_dirty(h, next);
        }
        i += 1;
    }
    h.w32(line_slot(d, i), saved);
    mark_dirty(h, saved);
    h.w8(saved, 0);
}

/// 0x81031a28: move the cursor down a line, scrolling at the bottom.
pub fn line_feed<H: Hw>(h: &mut H, d: u32) {
    let row = h.rs16(d + ROW).wrapping_add(1) as i16;
    h.w16(d + ROW, row as u16);
    let rows = h.rs16(d + ROWS);
    if i32::from(row) < rows {
        if h.r16(d + FLAGS) & FLAG_CURSOR_HIDDEN == 0 {
            let previous = line_of(h, d, i32::from(row) - 1);
            h.w8(previous + 1, 2);
        }
    } else {
        delete_line(h, d, 0, rows - 1);
        h.w16(d + ROW, (rows - 1) as u16);
    }
}

/// 0x81031ab8: put one character at the cursor: blank-fill a gap, store the cell, draw it at once
/// when nothing is waiting to be redrawn, and advance (wrapping when the flag is set).
pub fn put_char<H: Hw>(h: &mut H, d: u32, ch: u32) {
    let ch = (ch & 0xff) as u16;
    let handle = h.r32(d + HANDLE);
    let line = cursor_line(h, d);
    let len = i32::from(h.r8(line));
    let col = h.rs16(d + COL);
    if len < col {
        let mut cell = line + len as u32 * 2 + 2;
        let end = |h: &H| line.wrapping_add((h.rs16(d + COL) as u32) << 1).wrapping_add(2);
        if cell < end(h) {
            h.w16(cell, 0x20);
            loop {
                cell += 2;
                if cell < end(h) {
                    h.w16(cell, 0x20);
                } else {
                    break;
                }
            }
        }
    }
    let flags = h.r16(d + FLAGS);
    let col = h.rs16(d + COL);
    if flags & FLAG_WRAP == 0 && col >= h.rs16(d + COLS) {
        return;
    }
    let cell_addr = line.wrapping_add((col as u32) << 1).wrapping_add(2);
    let attr = h.r16(d + ATTR);
    h.w16(cell_addr, ch | attr);
    if h.r8(line + 1) == 0 && h.r8(d + MODE) == 0 {
        let x = h.rs16(d + ORIGIN_X) + col * 9 + 2;
        let line_h = h.r32(d + LINE_HEIGHT) as i32;
        let rows = h.rs16(d + ROWS);
        let row = h.rs16(d + ROW);
        let y = h.rs16(d + ORIGIN_Y).wrapping_add(line_h.wrapping_mul(rows - row - 1)).wrapping_add(2);
        let bg = h.r32(d + BG_COLOR);
        let fg = h.r32(d + FG_COLOR);
        let reverse = h.r16(cell_addr) & ATTR_REVERSE != 0;
        let (first, second) = if reverse { (fg, bg) } else { (bg, fg) };
        h.ops(d, OP_COLOR, &[handle, first]);
        h.ops(d, OP_LINE, &[handle, x as u32, y as u32, (x + 8) as u32, line_h.wrapping_add(y).wrapping_sub(1) as u32]);
        let baseline = (h.r32(d + BASELINE) as i32).wrapping_add(y);
        h.ops(d, OP_MOVE, &[handle, x as u32, baseline as u32]);
        h.ops(d, OP_COLOR, &[handle, second]);
        let col = h.rs16(d + COL);
        draw_cell_glyph(h, d, line.wrapping_add((col as u32) << 1).wrapping_add(2));
    }
    let col = h.rs16(d + COL).wrapping_add(1) as i16;
    h.w16(d + COL, col as u16);
    if i32::from(h.r8(line)) < i32::from(col) {
        h.w8(line, col as u8);
    }
    if h.r16(d + FLAGS) & FLAG_WRAP != 0 && i32::from(col) >= h.rs16(d + COLS) {
        h.w16(d + COL, 0);
        line_feed(h, d);
    }
}

/// 0x81031dfc: parameter `i` of the sequence, 0 when fewer were given.
pub fn param<H: Hw>(h: &H, d: u32, i: i32) -> i32 {
    if i <= h.rs16(d + PARAM_COUNT) {
        h.rs16(d + PARAMS + 2 * i as u32)
    } else {
        0
    }
}


/// 0x81031e28: place the cursor at the 1-based (row, column), clamped to the text area.
pub fn set_cursor<H: Hw>(h: &mut H, d: u32, row: i32, col: i32) {
    if h.r16(d + FLAGS) & FLAG_CURSOR_HIDDEN == 0 {
        let line = cursor_line(h, d);
        mark_dirty(h, line);
    }
    let rows = h.rs16(d + ROWS);
    let row = if row > 0 { row } else { 1 };
    let row = if rows < row { rows } else { row };
    let cols = h.rs16(d + COLS);
    let col = if col > 0 { col } else { 1 };
    let col = if cols < col { cols } else { col };
    h.w16(d + ROW, (row - 1) as u16);
    h.w16(d + COL, (col - 1) as u16);
}

/// A count parameter: the first parameter, or 1 when it is zero or missing.
fn count_param<H: Hw>(h: &H, d: u32) -> i32 {
    let n = param(h, d, 0);
    if n > 0 { n } else { 1 }
}

fn blank_cells<H: Hw>(h: &mut H, line: u32, count: i32) {
    for i in 0..count {
        h.w16(line + 2 * i as u32 + 2, 0x20);
    }
}

/// 0x81031ea4: run the control sequence that ends with `cmd`, then forget its parameters.
pub fn csi_command<H: Hw>(h: &mut H, d: u32, cmd: u32) {
    let cmd = (cmd & 0xff) as u8;
    match cmd {
        b' ' => {
            h.w8(d + PARSE_STATE, 3);
            return;
        }
        b'A' => {
            let n = count_param(h, d);
            let line = cursor_line(h, d);
            mark_dirty(h, line);
            let row = h.rs16(d + ROW).wrapping_sub(n) as i16;
            h.w16(d + ROW, row as u16);
            if row < 0 {
                h.w16(d + ROW, 0);
            }
        }
        b'B' => {
            let n = count_param(h, d);
            let line = cursor_line(h, d);
            mark_dirty(h, line);
            let row = h.rs16(d + ROW).wrapping_add(n) as i16;
            h.w16(d + ROW, row as u16);
            let rows = h.rs16(d + ROWS);
            if i32::from(row) >= rows {
                h.w16(d + ROW, (rows - 1) as u16);
            }
        }
        b'C' => {
            let n = count_param(h, d);
            let col = h.rs16(d + COL).wrapping_add(n) as i16;
            h.w16(d + COL, col as u16);
            let cols = h.rs16(d + COLS);
            if i32::from(col) >= cols {
                h.w16(d + COL, (cols - 1) as u16);
            }
            let line = cursor_line(h, d);
            mark_dirty(h, line);
        }
        b'D' => {
            if h.r8(d + MODE) != 3 {
                let n = count_param(h, d);
                let col = h.rs16(d + COL).wrapping_sub(n) as i16;
                h.w16(d + COL, col as u16);
                if col < 0 {
                    h.w16(d + COL, 0);
                }
                let line = cursor_line(h, d);
                mark_dirty(h, line);
            }
        }
        b'H' => {
            let (row, col) = (param(h, d, 0), param(h, d, 1));
            set_cursor(h, d, row, col);
        }
        b'J' => erase_display(h, d),
        b'K' => erase_line(h, d),
        b'L' => {
            let (row, rows) = (h.rs16(d + ROW), h.rs16(d + ROWS));
            insert_line(h, d, row, rows - 1);
        }
        b'M' => {
            let (row, rows) = (h.rs16(d + ROW), h.rs16(d + ROWS));
            delete_line(h, d, row, rows - 1);
        }
        b'h' => set_modes(h, d),
        b'l' => reset_modes(h, d),
        b'm' => set_attributes(h, d),
        _ => {}
    }
    for p in 0..5 {
        h.w16(d + PARAMS + 2 * p, 0);
    }
    h.w8(d + PARSE_STATE, 0);
}

/// `ESC [ J`: 0 clears from the cursor down, 1 from the top to the cursor, 2 everything.
fn erase_display<H: Hw>(h: &mut H, d: u32) {
    let (row, col, rows) = (h.rs16(d + ROW), h.rs16(d + COL), h.rs16(d + ROWS));
    match param(h, d, 0) {
        0 => {
            let line = cursor_line(h, d);
            h.w8(line, col as u8);
            mark_dirty(h, line);
            for i in row + 1..rows {
                let l = line_of(h, d, i);
                h.w8(l, 0);
                mark_dirty(h, l);
            }
        }
        1 => {
            let line = cursor_line(h, d);
            blank_cells(h, line, col + 1);
            mark_dirty(h, line);
            for i in 0..row {
                let l = line_of(h, d, i);
                h.w8(l, 0);
                mark_dirty(h, l);
            }
        }
        2 => {
            for i in 0..LINE_COUNT {
                h.w8(d + BUFFERS + i * LINE_SIZE, 0);
            }
            h.w16(d + COL, 0);
            h.w8(d + MODE, 1);
            h.w16(d + ROW, 0);
        }
        _ => {}
    }
}

/// `ESC [ K`: 0 clears from the cursor to the end of the line, 1 from the start to the cursor,
/// 2 the whole line.
fn erase_line<H: Hw>(h: &mut H, d: u32) {
    let mut p = param(h, d, 0);
    if p == 1 {
        let (line, col) = (cursor_line(h, d), h.rs16(d + COL));
        blank_cells(h, line, col + 1);
        mark_dirty(h, line);
        return;
    }
    if p == 2 {
        h.w16(d + COL, 0);
        p = 0;
    }
    if p == 0 {
        let (line, col) = (cursor_line(h, d), h.rs16(d + COL));
        if col < i32::from(h.r8(line)) {
            h.w8(line, col as u8);
            mark_dirty(h, line);
        }
    }
}

/// `ESC [ ... h`: set modes.
fn set_modes<H: Hw>(h: &mut H, d: u32) {
    let mut i = 0;
    while i <= h.rs16(d + PARAM_COUNT) {
        let redraw = u32::from(h.r16(d + FLAGS) & FLAG_REDRAW);
        match param(h, d, i) {
            0x19 => {
                let f = h.r16(d + FLAGS) & 0xfffe;
                h.w16(d + FLAGS, f);
            }
            0x20 => {
                select_mode(h, d, MODE_TEXT_40);
                draw_console_window(h, d, redraw, 0);
            }
            0x21 | 0x22 => {
                select_mode(h, d, MODE_TEXT_20);
                draw_console_window(h, d, redraw, 0);
            }
            0x23 => {
                select_mode(h, d, MODE_TEXT_GUI);
                draw_console_window(h, d, 0, 0);
                h.w8(d + MODE, 3);
            }
            0x25 => {
                let f = h.r16(d + FLAGS) | FLAG_WRAP;
                h.w16(d + FLAGS, f);
            }
            0x27 => {
                let f = h.r16(d + FLAGS) | FLAG_REDRAW;
                h.w16(d + FLAGS, f);
            }
            0x28 => draw_console_window(h, d, 1, 1),
            _ => {}
        }
        i += 1;
    }
}

/// `ESC [ ... l`: reset modes. Mode 37 clears every flag but the wrap bit.
fn reset_modes<H: Hw>(h: &mut H, d: u32) {
    let mut i = 0;
    while i <= h.rs16(d + PARAM_COUNT) {
        match param(h, d, i) {
            0x19 => {
                let f = h.r16(d + FLAGS) | FLAG_CURSOR_HIDDEN;
                h.w16(d + FLAGS, f);
                let line = cursor_line(h, d);
                mark_dirty(h, line);
            }
            0x25 => {
                let f = h.r16(d + FLAGS) & FLAG_WRAP;
                h.w16(d + FLAGS, f);
            }
            _ => {}
        }
        i += 1;
    }
}

/// `ESC [ ... m`: 0 resets the attributes and colours, 1 sets bold, 4 underline, 7 reverse.
fn set_attributes<H: Hw>(h: &mut H, d: u32) {
    let mut i = 0;
    while i <= h.rs16(d + PARAM_COUNT) {
        match param(h, d, i) {
            0 => {
                h.w16(d + ATTR, 0);
                let (bg, fg) = (h.r32(d + BG_COLOR), h.r32(d + FG_COLOR));
                h.w32(d + BG_DEFAULT, bg);
                h.w32(d + FG_DEFAULT, fg);
            }
            1 => {
                let a = h.r16(d + ATTR) | ATTR_BOLD;
                h.w16(d + ATTR, a);
            }
            4 => {
                let a = h.r16(d + ATTR) | ATTR_UNDERLINE;
                h.w16(d + ATTR, a);
            }
            7 => {
                let a = h.r16(d + ATTR) | ATTR_REVERSE;
                h.w16(d + ATTR, a);
            }
            _ => {}
        }
        i += 1;
    }
}

/// 0x810325f0: move up a line, scrolling down at the top (`ESC M`).
pub fn reverse_index<H: Hw>(h: &mut H, d: u32) {
    let line = cursor_line(h, d);
    mark_dirty(h, line);
    let row = h.rs16(d + ROW);
    if row <= 0 {
        let rows = h.rs16(d + ROWS);
        insert_line(h, d, 0, rows - 1);
    } else {
        h.w16(d + ROW, (row - 1) as u16);
    }
}

/// 0x81032650: the character after ESC: D moves down a line, M up; anything else is dropped.
pub fn escape_command<H: Hw>(h: &mut H, d: u32, c: u32) {
    match (c & 0xff) as u8 {
        b'D' => line_feed(h, d),
        b'M' => reverse_index(h, d),
        _ => {}
    }
    h.w8(d + PARSE_STATE, 0);
}

/// 0x810326b0: the control characters the terminal acts on: 1 and 6 draw a special glyph and set
/// or clear the overline, 7 rings the bell, 8 backspaces, 9 tabs, 10 to 12 feed a line, 13 returns.
pub fn control_char<H: Hw>(h: &mut H, d: u32, c: u32) {
    let c = c & 0xff;
    match c {
        1 => {
            if h.r32(d + SPECIAL_GLYPHS) == 0 {
                return;
            }
            put_char(h, d, c);
            let a = h.r16(d + ATTR) | ATTR_OVERLINE;
            h.w16(d + ATTR, a);
        }
        6 => {
            if h.r32(d + SPECIAL_GLYPHS) == 0 {
                return;
            }
            let a = h.r16(d + ATTR) & !ATTR_OVERLINE;
            h.w16(d + ATTR, a);
            put_char(h, d, c);
        }
        7 => {
            h.ext(Ext::Bell, &[]);
        }
        8 => {
            let col = h.rs16(d + COL);
            if col != 0 {
                h.w16(d + COL, (col - 1) as u16);
                let line = cursor_line(h, d);
                h.w8(line, (col - 1) as u8);
                mark_dirty(h, line);
            }
        }
        9 => {
            let col = h.rs16(d + COL);
            let cols = h.rs16(d + COLS);
            let col = (col - (col & 7) + 8) as i16;
            h.w16(d + COL, col as u16);
            if i32::from(col) < cols {
                let line = cursor_line(h, d);
                mark_dirty(h, line);
            } else if h.r16(d + FLAGS) & FLAG_WRAP != 0 {
                h.w16(d + COL, 0);
                line_feed(h, d);
            } else {
                h.w16(d + COL, cols as u16);
                let line = cursor_line(h, d);
                mark_dirty(h, line);
            }
        }
        10..=12 => {
            line_feed(h, d);
            h.w16(d + COL, 0);
        }
        13 => h.w16(d + COL, 0),
        _ => {}
    }
}

/// 0x81032834: fill in the four-font table the glyph routine reads and point the display at it.
pub fn init_fonts<H: Hw>(h: &mut H) {
    let d = h.display();
    let table = h.font_table();
    h.w32(d + FONTS, table);
    for (i, &(bits, index, height, descent)) in FONT_TABLE.iter().enumerate() {
        let e = table + i as u32 * FONT_ENTRY_SIZE;
        let (bits, index) = (h.asset(bits), h.asset(index));
        h.w32(e, bits);
        h.w32(e + 4, index);
        h.w16(e + 8, height);
        h.w16(e + 10, descent);
    }
}

/// 0x810328e8: bring the terminal up: the mode, the fonts, the first layout, and on the first start
/// the toolkit's display and a cleared screen.
pub fn init_terminal<H: Hw>(h: &mut H) {
    let d = h.display();
    let first = h.first_start();
    if first {
        h.ext(Ext::SetDisplay, &[d]);
        select_mode(h, d, MODE_TEXT_GUI);
    } else {
        select_mode(h, d, MODE_TEXT_40);
    }
    init_fonts(h);
    draw_console_window(h, d, 0, 0);
    if first {
        h.w8(d + MODE, 3);
        let (w, ht) = (h.r32(d + WIDTH), h.r32(d + HEIGHT));
        h.ext(Ext::FillBackground, &[d, 0, 0, w.wrapping_sub(1), ht.wrapping_sub(1)]);
    }
    refresh(h, d);
    h.w8(d + MODE, 2);
}

/// 0x810329b8: write `count` bytes at `buf` to the terminal. Returns 0 when no display driver is
/// ready, otherwise 1.
pub fn write<H: Hw>(h: &mut H, buf: u32, count: i32) -> u32 {
    let d = h.display();
    if h.ops_table(d) == 0 || h.writes_suppressed() {
        return 0;
    }
    match h.r8(d + MODE) {
        2 => {
            let handle = h.r32(d + HANDLE);
            h.ops(d, OP_INIT, &[handle, 0]);
            h.w8(d + MODE, 1);
        }
        3 if h.r8(buf) != 0x1b => {
            h.ext(Ext::ResetWindows, &[]);
            let redraw = u32::from(h.r16(d + FLAGS) & FLAG_REDRAW);
            draw_console_window(h, d, redraw, 0);
            let f = h.r16(d + FLAGS) & !FLAG_REDRAW;
            h.w16(d + FLAGS, f);
        }
        _ => {}
    }
    let mut p = buf;
    let mut left = count - 1;
    while left >= 0 {
        let b = u32::from(h.r8(p));
        p += 1;
        if b != 0 {
            match h.r8(d + PARSE_STATE) {
                0 => {
                    if (b < 0x20 || b > 0x7f) && b < 0xa0 {
                        if b == 0x1b {
                            h.w8(d + PARSE_STATE, 1);
                        } else if b == 0x9b {
                            h.w8(d + PARSE_STATE, 2);
                        } else {
                            control_char(h, d, b);
                        }
                    } else {
                        put_char(h, d, b);
                    }
                }
                1 => {
                    if b == u32::from(b'[') {
                        h.w8(d + PARSE_STATE, 2);
                    } else {
                        escape_command(h, d, b);
                    }
                }
                2 | 3 => {
                    if (u32::from(b'0')..u32::from(b':')).contains(&b) {
                        let slot = d + PARAMS + 2 * (h.rs16(d + PARAM_COUNT) as u32);
                        let v = h.rs16(slot).wrapping_mul(10).wrapping_add(b as i32 - 48);
                        h.w16(slot, v as u16);
                    } else if b == u32::from(b';') {
                        let n = h.r16(d + PARAM_COUNT).wrapping_add(1);
                        h.w16(d + PARAM_COUNT, n);
                    } else {
                        csi_command(h, d, b);
                    }
                }
                _ => {}
            }
        }
        left -= 1;
    }
    refresh(h, d);
    1
}

// ---- The target: the display record in RAM, the toolkit and the driver behind the traits.

/// The display record, which is also the terminal's whole state.
#[repr(C, align(8))]
pub struct Record([u8; SIZE as usize]);

#[unsafe(link_section = ".bss.late")]
pub static DISPLAY: Global<Record> = Global::new(Record([0; SIZE as usize]));
/// The window caption text and the redraw's jump buffer (set through the driver's ioctl), and the
/// word that stops writes.
pub static CAPTION: Global<u32> = Global::new(0);
pub static JUMP_BUFFER: Global<u32> = Global::new(0);
pub static WRITES_SUPPRESSED: Global<u32> = Global::new(0);
/// The four fonts as `Hw::font_table` hands them out: twelve words, three to a font.
static FONT_WORDS: Global<[u32; 12]> = Global::new([0; 12]);

/// The display record's address (stock's pointer at 0x8105ed00 always holds it).
pub fn display_address() -> u32 {
    DISPLAY.as_ptr() as usize as u32
}

/// 0x81032c10: set the buffer the console window's redraw leaves through (0 for none).
pub fn set_jump_buffer(buffer: u32) {
    *JUMP_BUFFER.get() = buffer;
}

/// 0x81032c1c: set the caption text of the console window's button (0 for none).
pub fn set_caption(text: u32) {
    *CAPTION.get() = text;
}

/// 0x81032c28: the private vector's entry for the display record, which the toolkit asks for.
pub extern "C" fn private_vector_8() -> u32 {
    display_address()
}

/// 0x81032c00: the number of text rows.
#[cfg(target_arch = "mips")]
pub fn text_rows() -> u32 {
    i32::from(Target.r16(display_address() + off::ROWS) as i16) as u32
}

#[cfg(target_arch = "mips")]
pub struct Target;

#[cfg(target_arch = "mips")]
extern "C" fn window_redraw_entry(_window: u32, d: u32) {
    window_redraw(&mut Target, d);
}

#[cfg(target_arch = "mips")]
impl Hw for Target {
    fn r8(&self, a: u32) -> u8 {
        unsafe { *(a as usize as *const u8) }
    }
    fn r16(&self, a: u32) -> u16 {
        crate::be::Be::be(unsafe { *(a as usize as *const u16) })
    }
    fn r32(&self, a: u32) -> u32 {
        crate::be::Be::be(unsafe { *(a as usize as *const u32) })
    }
    fn w8(&mut self, a: u32, v: u8) {
        unsafe { *(a as usize as *mut u8) = v }
    }
    fn w16(&mut self, a: u32, v: u16) {
        unsafe { *(a as usize as *mut u16) = crate::be::Be::be(v) }
    }
    fn w32(&mut self, a: u32, v: u32) {
        unsafe { *(a as usize as *mut u32) = crate::be::Be::be(v) }
    }
    fn display(&self) -> u32 {
        display_address()
    }
    fn first_start(&self) -> bool {
        *crate::start::FIRST_START.get() != 0
    }
    fn caption(&self) -> u32 {
        *CAPTION.get()
    }
    fn jump_buffer(&self) -> u32 {
        *JUMP_BUFFER.get()
    }
    fn writes_suppressed(&self) -> bool {
        *WRITES_SUPPRESSED.get() != 0
    }
    fn asset(&self, addr: u32) -> u32 {
        crate::assets::at(addr) as usize as u32
    }
    fn font_table(&self) -> u32 {
        FONT_WORDS.as_ptr() as usize as u32
    }
    fn redraw_callback(&self) -> u32 {
        window_redraw_entry as *const () as usize as u32
    }
    fn page_color(&mut self) -> Option<[u32; 3]> {
        crate::gfx_crm_driver::page_color_from_env()
    }
    fn ops(&mut self, d: u32, slot: u32, args: &[u32]) {
        let table = self.r32(d + OPS);
        let f: extern "C" fn(u32, u32, u32, u32, u32, u32, u32) =
            unsafe { core::mem::transmute(self.r32(table + 4 * slot) as usize) };
        let a = |i: usize| args.get(i).copied().unwrap_or(0);
        f(a(0), a(1), a(2), a(3), a(4), a(5), a(6));
    }
    fn ext(&mut self, call: Ext, args: &[u32]) -> u32 {
        use crate::gui_toolkit as tk;
        let a = |i: usize| args.get(i).copied().unwrap_or(0);
        match call {
            Ext::SetDisplay => tk::gui_toolkit_fn_03caa0(a(0)),
            Ext::ResetWindows => tk::gui_toolkit_fn_03cc80(),
            Ext::RedrawWindows => tk::gui_toolkit_fn_03d48c(),
            Ext::ScreenHeight => tk::gui_toolkit_fn_03d4e4(),
            Ext::ScreenWidth => tk::gui_toolkit_fn_03d4f4(),
            Ext::NewWindow => tk::gui_toolkit_fn_03d580(a(0), a(1), a(2), a(3)),
            Ext::WindowAttach => tk::gui_toolkit_fn_03d61c(a(0), a(1)),
            Ext::WindowShow => tk::gui_toolkit_fn_03d464(a(0)),
            Ext::WindowOnRedraw => tk::gui_toolkit_fn_03d78c(a(0), a(1), a(2)),
            Ext::TextWidth => tk::gui_toolkit_fn_03ef3c(a(0), a(1)),
            Ext::FillBackground => tk::gui_toolkit_fn_0461a0(a(0), a(1), a(2), a(3), a(4)),
            Ext::DrawGlyph => tk::gui_toolkit_fn_04629c(a(0), a(1), a(2)),
            Ext::DrawBanner => tk::gui_toolkit_fn_048a10(),
            Ext::PollPointer => {
                crate::gfx_console_glue::gfx_console_glue_fn_0201a4();
                0
            }
            Ext::Bell => crate::crash_hooks::crash_hook_noop(),
            Ext::Longjmp => crate::libc_setjmp::longjmp(a(0) as usize as *const u32, a(1) as i32),
        }
    }
}

#[cfg(test)]
#[path = "gfx_terminal_tests.rs"]
mod tests;
