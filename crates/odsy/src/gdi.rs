//! The VPro head of a display driver DLL. Three calls reach the board: a solid fill is a quad, a screen-to-screen copy
//! of blocks that do not overlap is the board's copy, and a push is the PIO pixel write in cells at most [`PUSH_CELL_WIDTH`]
//! pixels wide. Everything else punts, so the platform pushes the mirror's pixels. The mirror is 32-bit, red in bits 7:0,
//! which is the board's own order.
pub use gdi_core::IOCTL_SAY;

/// The miniport's private request for the board window and the byte-lane rule.
pub const IOCTL_REGS: u32 = 0x0023_2000;

/// What `IOCTL_REGS` returns: the mapped window's address and the lane rule's number (see [`lane_code`]).
#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct RegsReply {
    pub base: u32,
    pub lane: u32,
}

pub const fn lane_code(l: mmio::Lane) -> u32 {
    match l {
        mmio::Lane::Through => 0,
        mmio::Lane::Xor4 => 1,
        mmio::Lane::Reversed => 2,
    }
}

pub const fn lane_from_code(c: u32) -> Option<mmio::Lane> {
    match c {
        0 => Some(mmio::Lane::Through),
        1 => Some(mmio::Lane::Xor4),
        2 => Some(mmio::Lane::Reversed),
        _ => None,
    }
}
use gdi_core::{Chip, GlTri, Mirror, Point, Rect};
use mmio::Io;

use crate::fifo::{Fifo, Stage, BURST_WORDS};
use crate::probe::microcode_ready;
use crate::words::{pio_cell, quad_fill, rect_copy, triangle, Cell};
use crate::Window;
use cmd_core::{Accounting, Stall};

/// A push cell's width. The public driver sends cells up to 16 wide, but QEMU's model reads a 14-pixel burst as 13 (a bench
/// run drew each 14-burst short by its last pixel); 12 is one burst the public driver sends for its 12-pixel font.
pub const PUSH_CELL_WIDTH: u32 = 12;

/// Pixel bits 31:24 are zero as the public driver sends them.
const PIXEL_MASK: u32 = 0x00ff_ffff;

/// The bus with the accesses made through it counted, for the store numbers a speed claim needs.
struct Tally<'a, B> {
    bus: &'a mut B,
    writes: &'a mut u32,
    reads: &'a mut u32,
}

impl<B: Io> Io for Tally<'_, B> {
    fn io_read(&mut self, pa: u64, bytes: u8) -> u64 {
        *self.reads = self.reads.wrapping_add(1);
        self.bus.io_read(pa, bytes)
    }
    fn io_write(&mut self, pa: u64, bytes: u8, v: u64) {
        *self.writes = self.writes.wrapping_add(1);
        self.bus.io_write(pa, bytes, v)
    }
    fn sync(&mut self) {
        self.bus.sync()
    }
}

impl<B: Stall> Stall for Tally<'_, B> {
    fn stall_us(&mut self, us: u32) {
        self.bus.stall_us(us)
    }
}

pub struct Gdi<B> {
    pub bus: B,
    fifo: Fifo,
    stage: [u32; BURST_WORDS as usize],
    writes: u32,
    reads: u32,
    /// The register window, for the microcode check OpenGL asks first; without it the board draws no triangles.
    win: Option<Window>,
    tris: u32,
}

/// A colour channel 0.0 to 255.0 as the byte nearest it (NaN is 0).
fn channel(c: f32) -> u8 {
    (c + 0.5) as u8
}

impl<B: Io + Stall> Gdi<B> {
    pub fn new(bus: B, fifo: Fifo) -> Self {
        Gdi { bus, fifo, stage: [0; BURST_WORDS as usize], writes: 0, reads: 0, win: None, tris: 0 }
    }

    /// Lets the head say whether the microcode is loaded ([`Chip::gl_ready`]).
    pub fn with_window(mut self, win: Window) -> Self {
        self.win = Some(win);
        self
    }

    /// The words sent so far and the command left open, for the STOP block.
    pub fn accounting(&self) -> &Accounting {
        &self.fifo.acct
    }
}

impl<B: Io + Stall> Chip for Gdi<B> {
    fn push(&mut self, m: &Mirror, r: Rect) {
        // the only mode is 32 bits a pixel; a mirror of another depth is not ours to draw
        if r.is_empty() || m.bytes_per_pixel() != 4 {
            return;
        }
        let mut bus = Tally { bus: &mut self.bus, writes: &mut self.writes, reads: &mut self.reads };
        let mut out = Stage::new(&mut self.fifo, &mut bus, &mut self.stage);
        let mut x = r.left;
        while x < r.right {
            let w = ((r.right - x) as u32).min(PUSH_CELL_WIDTH);
            let cell = Cell { x, y: r.top, w, h: r.height() };
            pio_cell(&mut out, cell, |row, px| {
                let bytes = m.row(r.top + row as i32, x, x + w as i32);
                for (p, c) in px.iter_mut().zip(bytes.chunks_exact(4)) {
                    *p = u32::from_le_bytes([c[0], c[1], c[2], c[3]]) & PIXEL_MASK;
                }
            });
            x += w as i32;
        }
        // a dead board is the accounting's to report; the push has no error path
        let _ = out.finish();
    }

    fn fill(&mut self, r: Rect, color: u32) -> bool {
        if r.is_empty() {
            return true;
        }
        if self.fifo.acct.is_dead() {
            return false;
        }
        let mut bus = Tally { bus: &mut self.bus, writes: &mut self.writes, reads: &mut self.reads };
        let mut out = Stage::new(&mut self.fifo, &mut bus, &mut self.stage);
        quad_fill(&mut out, r.left, r.top, r.width(), r.height(), color);
        out.finish().is_ok()
    }

    fn copy(&mut self, src: Point, dst: Rect) -> bool {
        if dst.is_empty() {
            return true;
        }
        // 16-bit operand fields; an overlapping copy's result on the board is unknown, so it is pushed
        let from = dst.offset(src.x - dst.left, src.y - dst.top);
        let in_field = |v: i32| (0..=0xffff).contains(&v);
        if ![from.left, from.top, dst.left, dst.top].iter().all(|&v| in_field(v)) || from.intersect(&dst).is_some() {
            return false;
        }
        if self.fifo.acct.is_dead() {
            return false;
        }
        let mut bus = Tally { bus: &mut self.bus, writes: &mut self.writes, reads: &mut self.reads };
        let mut out = Stage::new(&mut self.fifo, &mut bus, &mut self.stage);
        rect_copy(&mut out, from.left as u32, from.top as u32, dst.width(), dst.height(), dst.left as u32, dst.top as u32);
        out.finish().is_ok()
    }

    fn gl_ready(&mut self) -> bool {
        // the engine takes triangles only on the state the console set up, so the one gate is the loaded microcode
        let Some(win) = self.win else { return false };
        !self.fifo.acct.is_dead() && microcode_ready(&mut self.bus, &win)
    }

    fn gl_triangle(&mut self, t: &GlTri) -> bool {
        // unknown: the words that allocate a depth buffer in board memory are not published (design request V9), so a depth-tested triangle is refused and the ICD sends pixels
        if t.depth || self.fifo.acct.is_dead() || !t.xyz.iter().flatten().all(|v| v.is_finite()) {
            return false;
        }
        let rgb = t.rgba.map(|c| [channel(c[0]), channel(c[1]), channel(c[2])]);
        let mut bus = Tally { bus: &mut self.bus, writes: &mut self.writes, reads: &mut self.reads };
        let mut out = Stage::new(&mut self.fifo, &mut bus, &mut self.stage);
        triangle(&mut out, t.xyz, rgb);
        let ok = out.finish().is_ok();
        self.tris += ok as u32;
        ok
    }

    fn gl_triangles(&self) -> u32 {
        self.tris
    }

    fn cut_command(&mut self) -> bool {
        // the colour word counts three operands; none follow
        self.fifo.send_cut(&mut self.bus, &[crate::words::COLOR3UB]).is_ok()
    }

    fn bus(&self) -> (u32, u32) {
        (self.writes, self.reads)
    }

    fn bus_reset(&mut self) {
        self.writes = 0;
        self.reads = 0;
    }
}
