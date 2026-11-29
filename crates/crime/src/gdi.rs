//! The O2's CRM head of a display driver DLL: GDI's cached mirror of the screen, drawn onto GBE's tiles by CRIME's rendering
//! engine (solid fills and screen copies as the crime repository's `devices/re/de-2d-drawing.md` sequences give them) and by
//! the CPU storing straight into the tiles (the push). Registers are `crime_defs::re`'s, generated from the crime repository;
//! the byte order of every access is the rule the miniport read from the CRIME ID.
pub use gdi_core::IOCTL_SAY;
use gdi_core::{Chip, Mirror, Point, Rect};
use mmio::Io;

use crate::rule::Rule;
use crime_defs::re;
use gbe::mode::{Depth, Mode, TILE_BYTES};

/// The rendering engine's register window on the internal bus: the tile table, the draw state and the status word are offsets from it.
pub const RE_BASE: u64 = 0x1500_0000;
/// The window's length the miniport maps.
pub const RE_WINDOW: u32 = 0x5000;
/// The miniport's private request for the display driver, answered with a [`RegsReply`].
pub const IOCTL_REGS: u32 = 0x0023_2000;
/// Writes a byte range of the mirror back from the CPU's cache: two words in, the offset and the length.
pub const IOCTL_FLUSH: u32 = 0x0023_2008;

/// What `IOCTL_REGS` returns: the engine window and the tile pool as kernel addresses, the mode (an index of
/// `gbe::mode::mode`), the byte-order rule (1 for pass-through, 0 for reversed) and the mirror's memory: a cached kernel
/// address and the physical address of the same contiguous bytes.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct RegsReply {
    pub engine: u32,
    pub tiles: u32,
    pub mode: u32,
    pub rule: u32,
    pub mirror: u32,
    pub mirror_phys: u32,
}

impl RegsReply {
    pub fn rule(&self) -> Rule {
        if self.rule == 1 {
            Rule::PassThrough
        } else {
            Rule::Reversed
        }
    }
}

/// The tile pool as the CPU reaches it, uncached: stores of 1, 2, 4 or 8 bytes at a byte offset, the integer little-endian.
pub trait TileMem {
    fn store(&mut self, off: usize, bytes: usize, v: u64);
    /// Writes bytes `off..off + len` of the mirror back from the CPU's cache, so the engine reads what GDI drew.
    fn writeback(&mut self, _off: usize, _len: usize) {}
}

/// What the head does itself. With none of it, every call is written from the mirror, which is correct and slow.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Accel {
    pub fill: bool,
    pub copy: bool,
    /// Pushes by a transfer from the mirror, where the depth and the byte-order rule allow it.
    pub push: bool,
}

impl Accel {
    pub const NONE: Accel = Accel { fill: false, copy: false, push: false };
    pub const ALL: Accel = Accel { fill: true, copy: true, push: true };
}

/// `DrawMode` words shipped software writes: colour mask, logic operation and the four byte-mask bits, plus the transfer
/// bit for a copy (crime `de-2d-drawing.md`, "Rules that apply to every sequence").
const DRAW_FILL: u32 = 0x2f8;
const DRAW_COPY: u32 = DRAW_FILL | 1 << 21;
/// Rectangle, edge order left to right and top to bottom.
const RECT: u32 = re::PRIM_RECT;
const GO: u32 = 1 << re::START_ALIAS_BIT;
/// The last bus reads of an engine that does not go idle are given up on.
const IDLE_READS: u32 = 1_000_000;

/// `BufMode` for tiles A at each depth: the pixel type the engine writes (8-bit colour index, 16-bit RGBA as NetBSD's `0x124`, 32-bit RGBA).
const fn buf_mode(d: Depth) -> u32 {
    use re::bufmode::*;
    match d {
        Depth::Bits8 => buf_depth::BITS8 << buf_depth::SHIFT | pix_type::CI << pix_type::SHIFT | pix_depth::BITS8 << pix_depth::SHIFT,
        Depth::Bits16 => buf_depth::BITS16 << buf_depth::SHIFT | pix_type::RGBA << pix_type::SHIFT | pix_depth::BITS16 << pix_depth::SHIFT,
        Depth::Bits32 => buf_depth::BITS32 << buf_depth::SHIFT | pix_type::RGBA << pix_type::SHIFT | pix_depth::BITS32 << pix_depth::SHIFT,
    }
}

/// The mirror in contiguous memory the engine can read: where the CPU reaches it and where the engine does.
#[derive(Clone, Copy)]
pub struct MirrorMem {
    pub va: *mut u8,
    pub phys: u32,
}

pub struct Gdi<I: Io, M: TileMem> {
    io: I,
    mem: M,
    rule: Rule,
    mode: Mode,
    accel: Accel,
    mirror: Option<MirrorMem>,
    draw: u32,
    /// Engine commands issued since the engine was last seen idle.
    busy: bool,
    /// The engine's source is the mirror's linear window and its step words are the push's, not the copy's.
    src_linear: bool,
    writes: u32,
    reads: u32,
}

impl<I: Io, M: TileMem> Gdi<I, M> {
    /// `io` reaches the engine window at [`RE_BASE`], `mem` the tile pool the engine's table and GBE's list name, `mode` is
    /// the one set. Loads the draw state the fill and copy sequences assume.
    pub fn new(io: I, mem: M, rule: Rule, mode: Mode, accel: Accel) -> Self {
        let mut g = Gdi { io, mem, rule, mode, accel, mirror: None, draw: 0, busy: false, src_linear: false, writes: 0, reads: 0 };
        g.init();
        g
    }

    /// Gives the head the mirror's memory, which it asked for through `mirror_bits`. Pushes then go by a transfer from it.
    pub fn with_mirror(mut self, m: MirrorMem) -> Self {
        self.mirror = Some(m);
        self
    }

    /// Whether a push can be a transfer from the mirror: 8 and 32-bit pixels are the mirror's bytes in the order the engine
    /// reads a linear buffer's, only when CRIME leaves a doubleword's bytes where the CPU stored them (inferred, crime
    /// `de-2d-drawing.md`); a 16-bit pixel would need a halfword swap the engine cannot do.
    fn engine_push(&self) -> bool {
        self.accel.push && self.mirror.is_some() && self.rule == Rule::Reversed && self.mode.depth != Depth::Bits16
    }

    pub fn rule(&self) -> Rule {
        self.rule
    }

    fn w32(&mut self, off: u64, v: u32) {
        self.rule.write32(&mut self.io, RE_BASE + off, v);
        self.writes += 1;
    }

    fn w64(&mut self, off: u64, v: u64) {
        self.rule.write64(&mut self.io, RE_BASE + off, v);
        self.writes += 1;
    }

    fn r32(&mut self, off: u64) -> u32 {
        self.reads += 1;
        self.rule.read32(&mut self.io, RE_BASE + off)
    }

    fn init(&mut self) {
        let buf = buf_mode(self.mode.depth);
        self.w32(re::clipmode::OFFSET, 0);
        self.w32(re::winoffset_src::OFFSET, 0);
        self.w32(re::winoffset_dst::OFFSET, 0);
        self.w32(re::bufmode_src::OFFSET, buf);
        self.w32(re::bufmode_dst::OFFSET, buf);
        self.w32(re::logicop::OFFSET, 3);
        self.w32(re::colormask::OFFSET, 0xffff_ffff);
        // a copy steps one pixel along and down the source (a frame-buffer source counts in pixels)
        self.w64(re::xfer_src_xstep::OFFSET, 1 << 32 | 1);
        self.set_draw(DRAW_FILL);
    }

    fn set_draw(&mut self, mode: u32) {
        if self.draw != mode {
            self.draw = mode;
            self.w32(re::drawmode::OFFSET, mode);
        }
    }

    /// The pixel value the engine writes for the colour GDI hands over, which is a mirror pixel as a little-endian word.
    fn colour(&self, c: u32) -> u32 {
        match self.mode.depth {
            Depth::Bits8 => (c & 0xff) * 0x0101_0101,
            Depth::Bits16 => (c & 0xffff) * 0x0001_0001,
            // the mirror's bytes are red, green, blue, unused; the engine's RGBA word has red on top
            Depth::Bits32 => c.swap_bytes(),
        }
    }

    /// Waits for the engine to drain what it was given: the CPU stores that follow must not be overwritten by a draw
    /// still queued. Idle is status bit 28 with an empty interface buffer (crime `interface-buffer.md`).
    fn wait_idle(&mut self) {
        if !self.busy {
            return;
        }
        let idle = 1 << re::status::idle::SHIFT;
        let level = re::status::level::MASK << re::status::level::SHIFT;
        for _ in 0..IDLE_READS {
            let s = self.r32(re::status::OFFSET);
            if s & idle != 0 && s & level == 0 {
                break;
            }
        }
        self.busy = false;
    }

    fn commit(&mut self) {
        self.busy = true;
    }

    /// Stores `src`, the mirror's bytes of one row segment, at byte offset `off` of the pool: in doublewords where the
    /// destination allows and in the narrowest stores at the edges, each in the rule's lanes.
    fn store_run(&mut self, mut off: usize, src: &[u8]) {
        let swap16 = self.mode.depth == Depth::Bits16;
        let mut i = 0;
        while i < src.len() {
            let left = src.len() - i;
            let n = [8usize, 4, 2, 1].into_iter().find(|&n| off % n == 0 && left >= n).unwrap_or(1);
            let mut b = [0u8; 8];
            b[..n].copy_from_slice(&src[i..i + n]);
            if swap16 {
                // a 16-bit pixel is a little-endian word in the mirror and a big-endian one on the display
                for h in b[..n].chunks_exact_mut(2) {
                    h.swap(0, 1);
                }
            }
            let (at, v) = self.rule.ram_store(off, &b[..n]);
            self.mem.store(at, n, v);
            self.writes += 1;
            off += n;
            i += n;
        }
    }
}

/// A linear translation table maps 32 pages of 4 KiB: the window a transfer's source address is an offset into.
const WINDOW: usize = 0x20000;
const PAGE: usize = 0x1000;
const ENGINE_PUSH_MIN: u64 = 512;
/// A linear table entry: the page frame number and the valid bit.
const LIN_VALID: u32 = 1 << 31;

impl<I: Io, M: TileMem> Gdi<I, M> {
    /// Loads linear table A with `pages` pages from the mirror page `first`, two to a doubleword, the even page on top.
    fn load_linear(&mut self, phys: u32, first: usize, pages: usize) {
        for k in 0..pages.div_ceil(2) {
            let entry = |i: usize| if i < pages { LIN_VALID | (phys >> 12) + (first + i) as u32 } else { 0 };
            let v = (entry(2 * k) as u64) << 32 | entry(2 * k + 1) as u64;
            self.w64(re::tlb_lin_a::OFFSET + 8 * k as u64, v);
        }
    }

    /// Writes `r` of the mirror to the tiles with the engine's pixel transfer from host memory, in chunks of whole rows that
    /// fit one window (crime `de-2d-drawing.md`, "Pushing host pixels to the screen", form 1).
    fn push_engine(&mut self, m: &Mirror, r: Rect) {
        let mm = self.mirror.expect("engine_push checked");
        let bpp = self.mode.depth.bytes() as usize;
        let (pitch, row) = (m.stride() as usize, (r.right - r.left) as usize * bpp);
        self.set_draw(DRAW_COPY);
        if !self.src_linear {
            self.w32(re::bufmode_src::OFFSET, buf_mode(self.mode.depth) | re::bufmode::buf_type::LIN_A << re::bufmode::buf_type::SHIFT);
            self.src_linear = true;
        }
        // the source steps: a pixel along a row, and from a row's last pixel to the next row's first
        self.w64(re::xfer_src_xstep::OFFSET, (bpp as u64) << 32 | ((pitch - row + bpp) & (WINDOW - 1)) as u64);
        self.w32(re::primitive::OFFSET, RECT);
        let mut y = r.top;
        while y < r.bottom {
            let at = y as usize * pitch + r.left as usize * bpp;
            let (first, skew) = (at / PAGE, at % PAGE);
            let rows = ((WINDOW - skew - row) / pitch + 1).min((r.bottom - y) as usize);
            let span = skew + (rows - 1) * pitch + row;
            self.mem.writeback(at, span - skew);
            self.load_linear(mm.phys, first, span.div_ceil(PAGE));
            self.w64(re::vertex_x::OFFSET, vertices(r.left, y, r.right - 1, y + rows as i32 - 1));
            self.w32(re::xfer_src_addr::OFFSET | GO as u64, skew as u32);
            y += rows as i32;
        }
        // the mirror is GDI's again when this returns, so the engine must be done reading it
        self.commit();
        self.wait_idle();
    }

    /// Puts the source back to the tiles and the steps to a copy's after a push changed them.
    fn tile_source(&mut self) {
        if self.src_linear {
            self.src_linear = false;
            self.w32(re::bufmode_src::OFFSET, buf_mode(self.mode.depth));
            self.w64(re::xfer_src_xstep::OFFSET, 1 << 32 | 1);
        }
    }
}

impl<I: Io, M: TileMem> Chip for Gdi<I, M> {
    fn mirror_bits(&mut self, width: u32, _height: u32, bytes_per_pixel: u32) -> Option<(*mut u8, usize)> {
        let m = self.mirror.filter(|_| self.engine_push())?;
        Some((m.va, (width * bytes_per_pixel) as usize))
    }

    fn push(&mut self, m: &Mirror, r: Rect) {
        // below this a transfer's table and set-up stores cost more than storing the pixels
        if self.engine_push() && r.area() * self.mode.depth.bytes() as u64 >= ENGINE_PUSH_MIN {
            return self.push_engine(m, r);
        }
        self.wait_idle();
        let per_row = self.mode.pixels_per_tile_row() as i32;
        for y in r.top..r.bottom {
            let mut x = r.left;
            while x < r.right {
                let end = r.right.min(x - x % per_row + per_row);
                let (tile, at) = self.mode.locate(x as u32, y as u32);
                self.store_run(tile as usize * TILE_BYTES as usize + at as usize, m.row(y, x, end));
                x = end;
            }
        }
    }

    fn merge_rows(&self) -> bool {
        self.engine_push()
    }

    fn fill(&mut self, r: Rect, color: u32) -> bool {
        if !self.accel.fill {
            return false;
        }
        self.set_draw(DRAW_FILL);
        let c = self.colour(color);
        self.w32(re::fg_color::OFFSET, c);
        self.w32(re::primitive::OFFSET, RECT);
        self.w64(re::vertex_x::OFFSET | GO as u64, vertices(r.left, r.top, r.right - 1, r.bottom - 1));
        self.commit();
        true
    }

    fn copy(&mut self, src: Point, dst: Rect) -> bool {
        if !self.accel.copy {
            return false;
        }
        self.tile_source();
        self.set_draw(DRAW_COPY);
        self.w32(re::primitive::OFFSET, RECT);
        self.w64(re::vertex_x::OFFSET, vertices(dst.left, dst.top, dst.right - 1, dst.bottom - 1));
        // the source pixel under the first vertex commits the transfer
        self.w32(re::xfer_src_addr::OFFSET | GO as u64, (src.x as u32) << 16 | src.y as u32 & 0xffff);
        self.commit();
        true
    }

    fn bus(&self) -> (u32, u32) {
        (self.writes, self.reads)
    }

    fn bus_reset(&mut self) {
        self.writes = 0;
        self.reads = 0;
    }
}

/// Loads the engine's frame-buffer tile table A for `mode`: a grid of 16 entries a tile row, four to a doubleword with the
/// first in bits 63:48, each entry the valid bit and the tile's physical address >> 16.
pub fn load_tile_table<I: Io>(io: &mut I, rule: Rule, mode: &Mode, tile_phys: impl Fn(u32) -> u32) {
    let across = mode.tiles_across();
    for ty in 0..mode.tile_rows() {
        for g in 0..4 {
            let entry = |tx: u32| if tx < across { re::tlbtile::valid::set(0, 1) | tile_phys(ty * across + tx) >> re::TLB_TILE_SHIFT } else { 0 };
            let v = (0..4).fold(0u64, |v, k| v << 16 | entry(4 * g + k) as u64);
            rule.write64(io, RE_BASE + re::tlb_fb_a::OFFSET + 8 * (4 * ty + g) as u64, v);
        }
    }
}

/// An X-mode vertex pair: each vertex is column in 31:16 and row in 15:0, the first in the upper word.
fn vertices(x0: i32, y0: i32, x1: i32, y1: i32) -> u64 {
    let v = |x: i32, y: i32| (x as u32) << 16 | y as u32 & 0xffff;
    (v(x0, y0) as u64) << 32 | v(x1, y1) as u64
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::vec;
    use std::vec::Vec;

    /// An engine window that records the register stores in the order the chip saw them, as (offset, width, value) with the rule undone.
    struct Fake {
        rule: Rule,
        log: Vec<(u64, u8, u64)>,
        status: u32,
    }

    impl Io for Fake {
        fn io_read(&mut self, _pa: u64, bytes: u8) -> u64 {
            assert_eq!(bytes, 4);
            match self.rule {
                Rule::Reversed => self.status.swap_bytes() as u64,
                Rule::PassThrough => self.status as u64,
            }
        }
        fn io_write(&mut self, pa: u64, bytes: u8, v: u64) {
            let (off, v) = match (self.rule, bytes) {
                (Rule::Reversed, 4) => (pa - RE_BASE, (v as u32).swap_bytes() as u64),
                (Rule::PassThrough, 4) => ((pa - RE_BASE) ^ 4, v),
                (Rule::Reversed, 8) => (pa - RE_BASE, v.swap_bytes()),
                (Rule::PassThrough, 8) => (pa - RE_BASE, v),
                _ => panic!("width {bytes}"),
            };
            self.log.push((off, bytes, v));
        }
        fn sync(&mut self) {}
    }

    struct Pool(Vec<u8>, Vec<(usize, usize)>);

    impl TileMem for Pool {
        fn store(&mut self, off: usize, bytes: usize, v: u64) {
            self.0[off..off + bytes].copy_from_slice(&v.to_le_bytes()[..bytes]);
        }
        fn writeback(&mut self, off: usize, len: usize) {
            self.1.push((off, len));
        }
    }

    fn head(rule: Rule, mode: usize, accel: Accel) -> Gdi<Fake, Pool> {
        let m = gbe::mode::mode(mode);
        let pool = Pool(vec![0; m.tile_count() as usize * TILE_BYTES as usize], Vec::new());
        Gdi::new(Fake { rule, log: Vec::new(), status: 1 << 28 }, pool, rule, m, accel)
    }

    fn written(g: &Gdi<Fake, Pool>, off: u64) -> Vec<u64> {
        g.io.log.iter().filter(|w| w.0 & !(GO as u64) == off).map(|w| w.2).collect()
    }

    #[test]
    fn the_tile_table_is_a_grid_of_sixteen_entries_a_row_four_to_a_doubleword() {
        let m = gbe::mode::mode(2 * 3 + 2);
        let mut f = Fake { rule: Rule::PassThrough, log: Vec::new(), status: 0 };
        load_tile_table(&mut f, Rule::PassThrough, &m, |t| 0x0200_0000 + t * 0x10000);
        // 1024x768 at 32 bits: 8 tiles across and 6 rows; the first doubleword holds tiles 0 to 3, the third none
        assert_eq!(f.log.len(), 6 * 4);
        assert_eq!(f.log[0], (re::tlb_fb_a::OFFSET, 8, 0x8200_8201_8202_8203));
        assert_eq!(f.log[2].2, 0);
        assert_eq!(f.log[4], (re::tlb_fb_a::OFFSET + 8 * 4, 8, 0x8208_8209_820a_820b));
    }

    #[test]
    fn a_fill_is_a_colour_a_primitive_and_a_committed_vertex_pair_whatever_its_size() {
        for rule in [Rule::Reversed, Rule::PassThrough] {
            let mut g = head(rule, 2 * 3 + 2, Accel::ALL);
            g.bus_reset();
            g.io.log.clear();
            assert!(g.fill(Rect::new(100, 200, 164, 264), 0x00cc_8844));
            assert_eq!(g.bus().0, 3);
            // the pair is committed through the start alias at the first vertex's address
            let go = g.io.log.last().unwrap();
            assert_eq!((go.0, go.1, go.2), (re::vertex_x::OFFSET | GO as u64, 8, 100 << 48 | 200 << 32 | 163 << 16 | 263));
            assert_eq!(written(&g, re::fg_color::OFFSET), [0x4488_cc00]);
            assert_eq!(written(&g, re::primitive::OFFSET), [re::PRIM_RECT as u64]);
        }
    }

    #[test]
    fn the_colour_is_replicated_across_the_word_at_the_narrow_depths() {
        let mut g = head(Rule::Reversed, 0, Accel::ALL);
        g.fill(Rect::new(0, 0, 4, 4), 0x1234_5a);
        assert_eq!(written(&g, re::fg_color::OFFSET), [0x5a5a_5a5a]);
        let mut g = head(Rule::Reversed, 1, Accel::ALL);
        g.fill(Rect::new(0, 0, 4, 4), 0x7fff);
        assert_eq!(written(&g, re::fg_color::OFFSET), [0x7fff_7fff]);
    }

    #[test]
    fn a_copy_names_the_source_pixel_under_the_first_vertex_and_changes_the_draw_mode_once() {
        let mut g = head(Rule::PassThrough, 0, Accel::ALL);
        g.io.log.clear();
        assert!(g.copy(Point { x: 300, y: 400 }, Rect::new(10, 20, 74, 84)));
        assert!(g.copy(Point { x: 5, y: 6 }, Rect::new(100, 100, 164, 164)));
        assert_eq!(written(&g, re::drawmode::OFFSET), [DRAW_COPY as u64]);
        assert_eq!(written(&g, re::xfer_src_addr::OFFSET), [300 << 16 | 400, 5 << 16 | 6]);
        assert_eq!(written(&g, re::vertex_x::OFFSET)[0], 10 << 48 | 20 << 32 | 73 << 16 | 83);
    }

    #[test]
    fn with_no_acceleration_the_engine_is_never_asked_to_draw() {
        let mut g = head(Rule::Reversed, 0, Accel::NONE);
        g.io.log.clear();
        assert!(!g.fill(Rect::new(0, 0, 8, 8), 1));
        assert!(!g.copy(Point { x: 0, y: 0 }, Rect::new(16, 0, 24, 8)));
        assert!(g.io.log.is_empty());
    }

    /// What the display reads at byte `off` of the pool for a tile pool stored under `rule`.
    fn display(rule: Rule, pool: &[u8]) -> Vec<u8> {
        match rule {
            Rule::Reversed => pool.to_vec(),
            Rule::PassThrough => pool.chunks(8).flat_map(|d| d.iter().rev().copied()).collect(),
        }
    }

    #[test]
    fn a_push_lays_the_mirror_down_row_by_row_in_the_displays_byte_order_at_each_depth() {
        for rule in [Rule::Reversed, Rule::PassThrough] {
            for (mode, bpp) in [(2 * 3, 1usize), (2 * 3 + 1, 2), (2 * 3 + 2, 4)] {
                let mut g = head(rule, mode, Accel::NONE);
                let (w, h) = (1024usize, 768usize);
                let mirror: Vec<u8> = (0..w * h * bpp).map(|i| (i * 7 + i / 256) as u8).collect();
                let m = unsafe { Mirror::new(mirror.as_ptr(), (w * bpp) as isize, w as i32, h as i32, bpp as u32) };
                // starts and ends off every alignment, and crosses a tile column and a tile row
                g.push(&m, Rect::new(125, 126, 389, 131));
                let shown = display(rule, &g.mem.0);
                for y in 126..131usize {
                    for x in 125..389usize {
                        let (tile, at) = g.mode.locate(x as u32, y as u32);
                        let off = tile as usize * TILE_BYTES as usize + at as usize;
                        let mut want = mirror[(y * w + x) * bpp..(y * w + x + 1) * bpp].to_vec();
                        if bpp == 2 {
                            want.reverse();
                        }
                        assert_eq!(&shown[off..off + bpp], &want[..], "{rule:?} {bpp} bytes at {x},{y}");
                    }
                }
            }
        }
    }

    #[test]
    fn a_push_waits_for_the_engine_only_when_it_has_work_and_stores_dwords_where_it_can() {
        let mut g = head(Rule::Reversed, 2 * 3, Accel::ALL);
        g.fill(Rect::new(0, 0, 8, 8), 1);
        g.bus_reset();
        let pix = vec![9u8; 1024 * 768];
        let m = unsafe { Mirror::new(pix.as_ptr(), 1024, 1024, 768, 1) };
        g.push(&m, Rect::new(0, 0, 64, 1));
        // one status read (idle), then eight doublewords
        assert_eq!(g.bus(), (8, 1));
        g.bus_reset();
        g.push(&m, Rect::new(0, 1, 64, 2));
        assert_eq!(g.bus(), (8, 0));
    }

    fn engine_head(rule: Rule, mode: usize) -> Gdi<Fake, Pool> {
        head(rule, mode, Accel::ALL).with_mirror(MirrorMem { va: core::ptr::null_mut(), phys: 0x0100_0000 })
    }

    #[test]
    fn a_push_by_the_engine_loads_the_linear_window_and_transfers_whole_rows_from_it() {
        let mut g = engine_head(Rule::Reversed, 2 * 3 + 2);
        let (w, h, bpp) = (1024usize, 768usize, 4usize);
        let pix = vec![0u8; w * h * bpp];
        let m = unsafe { Mirror::new(pix.as_ptr(), (w * bpp) as isize, w as i32, h as i32, bpp as u32) };
        g.io.log.clear();
        g.bus_reset();
        // 100 pixels from (10, 3): the first byte is 3 * 4096 + 40 into the mirror, in its fourth page
        g.push(&m, Rect::new(10, 3, 110, 5));
        assert_eq!(g.mem.1, [(3 * 4096 + 40, 4096 + 400)]);
        assert_eq!(written(&g, re::bufmode_src::OFFSET), [(buf_mode(Depth::Bits32) | 4 << 10) as u64]);
        // the span is 40 + 4096 + 400 bytes, which touches two pages, frames 0x1003 and 0x1004 with the valid bit
        assert_eq!(written(&g, re::tlb_lin_a::OFFSET), [(0x8000_1003u64 << 32) | 0x8000_1004]);
        assert_eq!(written(&g, re::xfer_src_xstep::OFFSET), [4 << 32 | (4096 - 400 + 4)]);
        assert_eq!(written(&g, re::vertex_x::OFFSET), [10 << 48 | 3 << 32 | 109 << 16 | 4]);
        assert_eq!(written(&g, re::xfer_src_addr::OFFSET), [40]);
    }

    #[test]
    fn a_push_by_the_engine_takes_few_stores_and_waits_for_the_engine_to_finish() {
        let mut g = engine_head(Rule::Reversed, 2 * 3 + 2);
        let (w, h, bpp) = (1024usize, 768usize, 4usize);
        let pix = vec![0u8; w * h * bpp];
        let m = unsafe { Mirror::new(pix.as_ptr(), (w * bpp) as isize, w as i32, h as i32, bpp as u32) };
        g.bus_reset();
        g.push(&m, Rect::new(0, 0, 1024, 768));
        // 768 rows of 4096 bytes in windows of 32 rows: 24 chunks of a table, a vertex pair and a commit
        let (stores, reads) = g.bus();
        assert!(stores < 24 * 20 + 10, "{stores} stores");
        assert_eq!(g.mem.1.len(), 24);
        assert_eq!(reads, 1);
    }

    #[test]
    fn a_push_falls_back_to_cpu_stores_at_16_bits_and_under_the_pass_through_rule_and_a_copy_restores_the_tile_source() {
        for (rule, mode) in [(Rule::Reversed, 2 * 3 + 1), (Rule::PassThrough, 2 * 3 + 2)] {
            let mut g = engine_head(rule, mode);
            let bpp = g.mode.depth.bytes() as usize;
            let pix = vec![0u8; 1024 * 768 * bpp];
            let m = unsafe { Mirror::new(pix.as_ptr(), (1024 * bpp) as isize, 1024, 768, bpp as u32) };
            g.io.log.clear();
            g.push(&m, Rect::new(0, 0, 64, 4));
            assert!(g.mem.1.is_empty() && written(&g, re::tlb_lin_a::OFFSET).is_empty());
        }
        let mut g = engine_head(Rule::Reversed, 2 * 3);
        let pix = vec![0u8; 1024 * 768];
        let m = unsafe { Mirror::new(pix.as_ptr(), 1024, 1024, 768, 1) };
        g.push(&m, Rect::new(0, 0, 64, 16));
        g.io.log.clear();
        assert!(g.copy(Point { x: 0, y: 0 }, Rect::new(100, 100, 164, 164)));
        assert_eq!(written(&g, re::bufmode_src::OFFSET), [buf_mode(Depth::Bits8) as u64]);
        assert_eq!(written(&g, re::xfer_src_xstep::OFFSET), [1 << 32 | 1]);
    }

    /// The OpenGL span stream on this head: `glstream::run` through a platform whose chip is [`Gdi`], with one ordered
    /// timeline for register stores, status reads, tile stores and mirror write-backs.
    mod stream {
        use super::*;
        use core::cell::RefCell;
        use gdi_core::glesc::{cube_lut, wire, Format};
        use gdi_core::glstream::{run, Target};
        use gdi_core::Platform;
        use std::format;
        use std::rc::Rc;

        #[derive(Debug, Clone, PartialEq)]
        enum Ev {
            Reg(u64, u64),
            Status,
            Store,
            Writeback(usize, usize),
        }
        type Log = Rc<RefCell<Vec<Ev>>>;

        struct Bus(Rule, Log);

        impl Io for Bus {
            fn io_read(&mut self, _pa: u64, bytes: u8) -> u64 {
                assert_eq!(bytes, 4);
                self.1.borrow_mut().push(Ev::Status);
                let idle = 1u32 << 28;
                match self.0 {
                    Rule::Reversed => idle.swap_bytes() as u64,
                    Rule::PassThrough => idle as u64,
                }
            }
            fn io_write(&mut self, pa: u64, bytes: u8, v: u64) {
                let (off, v) = match (self.0, bytes) {
                    (Rule::Reversed, 4) => (pa - RE_BASE, (v as u32).swap_bytes() as u64),
                    (Rule::PassThrough, 4) => ((pa - RE_BASE) ^ 4, v),
                    (Rule::Reversed, 8) => (pa - RE_BASE, v.swap_bytes()),
                    (Rule::PassThrough, 8) => (pa - RE_BASE, v),
                    _ => panic!("width {bytes}"),
                };
                self.1.borrow_mut().push(Ev::Reg(off, v));
            }
            fn sync(&mut self) {}
        }

        struct Ram(Vec<u8>, Log);

        impl TileMem for Ram {
            fn store(&mut self, off: usize, bytes: usize, v: u64) {
                self.0[off..off + bytes].copy_from_slice(&v.to_le_bytes()[..bytes]);
                self.1.borrow_mut().push(Ev::Store);
            }
            fn writeback(&mut self, off: usize, len: usize) {
                self.1.borrow_mut().push(Ev::Writeback(off, len));
            }
        }

        const W: usize = 1024;
        const H: usize = 768;
        const WIN: Rect = Rect { left: 0, top: 0, right: W as i32, bottom: H as i32 };

        struct Rig {
            plat: Platform<Gdi<Bus, Ram>>,
            log: Log,
            pix: Vec<u8>,
            bpp: usize,
        }

        /// A 1024 by 768 screen at `bits` per pixel with every acceleration on, the mirror in the chip's own memory.
        fn rig(rule: Rule, bits: usize) -> Rig {
            let (mode, bpp) = match bits {
                8 => (2 * 3, 1),
                16 => (2 * 3 + 1, 2),
                _ => (2 * 3 + 2, 4),
            };
            let m = gbe::mode::mode(mode);
            let log = Log::default();
            let pool = Ram(vec![0; m.tile_count() as usize * TILE_BYTES as usize], log.clone());
            let mut pix = vec![0u8; W * H * bpp];
            let mem = MirrorMem { va: pix.as_mut_ptr(), phys: 0x0100_0000 };
            let g = Gdi::new(Bus(rule, log.clone()), pool, rule, m, Accel::ALL).with_mirror(mem);
            let mirror = unsafe { Mirror::new(pix.as_ptr(), (W * bpp) as isize, W as i32, H as i32, bpp as u32) };
            log.borrow_mut().clear();
            Rig { plat: Platform::new(g, mirror), log, pix, bpp }
        }

        impl Rig {
            fn stream(&mut self, win: Rect, bits: usize, ops: &[u32]) -> Result<u32, gdi_core::glstream::Bad> {
                let mut pal = [[0u8; 3]; 256];
                pal[9] = [255, 0, 0];
                pal[200] = [0, 0, 255];
                let lut = cube_lut(&pal);
                let fmt = match bits {
                    8 => Format::Palette(&pal),
                    16 => Format::Masks { r: 0x7c00, g: 0x03e0, b: 0x1f, bytes: 2 },
                    _ => Format::Masks { r: 0xff, g: 0xff00, b: 0xff0000, bytes: 4 },
                };
                let bytes: Vec<u8> = ops.iter().flat_map(|w| w.to_le_bytes()).collect();
                run(&mut self.plat, win, &Target { fmt: &fmt, lut: (bits == 8).then_some(&lut) }, &bytes)
            }

            fn mirror_px(&self, x: usize, y: usize) -> &[u8] {
                &self.pix[(y * W + x) * self.bpp..][..self.bpp]
            }

            fn events(&self) -> Vec<Ev> {
                self.log.borrow().clone()
            }

            /// What the display reads at (x, y) of the tile pool.
            fn shown(&self, rule: Rule, x: usize, y: usize) -> Vec<u8> {
                let (tile, at) = self.plat.chip.mode.locate(x as u32, y as u32);
                let off = tile as usize * TILE_BYTES as usize + at as usize;
                display(rule, &self.plat.chip.mem.0)[off..off + self.bpp].to_vec()
            }
        }

        fn regs(ev: &[Ev], off: u64) -> Vec<u64> {
            ev.iter().filter_map(|e| if let Ev::Reg(o, v) = e { (*o & !(GO as u64) == off).then_some(*v) } else { None }).collect()
        }

        fn go(off: u64) -> u64 {
            off | GO as u64
        }

        fn at(ev: &[Ev], f: impl Fn(&Ev) -> bool) -> usize {
            ev.iter().position(f).expect("event missing")
        }

        /// Pixel `i` of a test run: the surface word, and the bytes the mirror must hold for it.
        fn pixel(bits: usize, i: usize) -> (u32, Vec<u8>) {
            let (r, g, b) = ((i * 3) as u8, (i * 5) as u8, (i * 7) as u8);
            let rgba = 0xff00_0000 | (b as u32) << 16 | (g as u32) << 8 | r as u32;
            match bits {
                // the palette holds a red and a blue; the cube maps them to entries 9 and 200
                8 if i % 2 == 0 => (0xff00_00ff, vec![9]),
                8 => (0xffff_0000, vec![200]),
                16 => (rgba, (((r >> 3) as u16) << 10 | ((g >> 3) as u16) << 5 | (b >> 3) as u16).to_le_bytes().to_vec()),
                _ => (rgba, vec![r, g, b, 0]),
            }
        }

        fn run_op(x: usize, y: usize, bits: usize, n: usize) -> Vec<u32> {
            let mut w = vec![wire::SPAN_RUN | (n as u32) << 8, x as u32 | (y as u32) << 16];
            w.extend((0..n).map(|i| pixel(bits, i).0));
            w
        }

        /// A 30 by 8 fill at (10, 20) of a window at (100, 50) draws once, with the engine's colour word, and the mirror
        /// holds the pixel `mirror` everywhere in it and nowhere else.
        fn fill_case(bits: usize, rule: Rule, rgba: u32, mirror: &[u8], word: u32) {
            let ctx = format!("{bits} bits, {rule:?}");
            let mut r = rig(rule, bits);
            let win = Rect::new(100, 50, 200, 150);
            assert_eq!(r.stream(win, bits, &[wire::SPAN_FILL, 10 | 20 << 16, 30 | 8 << 16, rgba]), Ok(1), "{ctx}");
            let ev = r.events();
            assert_eq!(regs(&ev, re::fg_color::OFFSET), [word as u64], "{ctx}");
            assert_eq!(regs(&ev, re::vertex_x::OFFSET), [110 << 48 | 70 << 32 | 139 << 16 | 77], "{ctx}");
            assert_eq!(ev.last(), Some(&Ev::Reg(go(re::vertex_x::OFFSET), 110 << 48 | 70 << 32 | 139 << 16 | 77)), "{ctx}: the pair commits last");
            assert!(ev.iter().all(|e| matches!(e, Ev::Reg(..))), "{ctx}: no tile store, write-back or wait");
            assert_eq!((r.plat.stats.hw_fills, r.plat.stats.pushes), (1, 0), "{ctx}");
            for y in 68..80 {
                for x in 108..142 {
                    let inside = (110..140).contains(&x) && (70..78).contains(&y);
                    let want = if inside { mirror.to_vec() } else { vec![0; mirror.len()] };
                    assert_eq!(r.mirror_px(x, y), &want[..], "{ctx} at {x},{y}");
                }
            }
            // the engine writes the word's pixel big-endian; a one-pixel run stores the same pixel by the CPU: both must show alike
            let lane: Vec<u8> = match bits {
                8 => vec![word as u8],
                16 => ((word >> 16) as u16).to_be_bytes().to_vec(),
                _ => word.to_be_bytes().to_vec(),
            };
            let mut p = rig(rule, bits);
            assert_eq!(p.stream(win, bits, &[wire::SPAN_RUN | 1 << 8, 10 | 20 << 16, rgba]), Ok(1), "{ctx}");
            assert_eq!(p.shown(rule, 110, 70), lane, "{ctx}: fill word and pushed pixel show alike");
        }

        #[test]
        fn a_span_fill_at_8_bits_gives_the_engine_the_palette_index_in_every_byte() {
            for rule in [Rule::Reversed, Rule::PassThrough] {
                fill_case(8, rule, 0xff00_00ff, &[9], 0x0909_0909);
                fill_case(8, rule, 0xffff_0000, &[200], 0xc8c8_c8c8);
            }
        }

        #[test]
        fn a_span_fill_at_16_bits_gives_the_engine_the_555_pixel_in_both_halves() {
            for rule in [Rule::Reversed, Rule::PassThrough] {
                // red 0x10, green 0x20, blue 0x30: 2 << 10 | 4 << 5 | 6, held little-endian in the mirror
                fill_case(16, rule, 0xff30_2010, &[0x86, 0x08], 0x0886_0886);
            }
        }

        #[test]
        fn a_span_fill_at_32_bits_gives_the_engine_red_on_top_and_leaves_the_fourth_byte_clear() {
            for rule in [Rule::Reversed, Rule::PassThrough] {
                fill_case(32, rule, 0xff30_2010, &[0x10, 0x20, 0x30, 0], 0x1020_3000);
            }
        }

        /// A run of `n` pixels at (10, 3) that the engine takes: the mirror is written back, then named by the transfer,
        /// whose commit is the last store before the wait for the engine.
        fn engine_run_case(bits: usize, n: usize) {
            let mut r = rig(Rule::Reversed, bits);
            assert_eq!(r.stream(WIN, bits, &run_op(10, 3, bits, n)), Ok(1), "{bits} bits");
            for i in 0..n {
                assert_eq!(r.mirror_px(10 + i, 3), &pixel(bits, i).1[..], "{bits} bits, pixel {i}");
            }
            let ev = r.events();
            let (first, bytes) = ((3 * W + 10) * r.bpp, n * r.bpp);
            let skew = (first % PAGE) as u64;
            let wb = at(&ev, |e| *e == Ev::Writeback(first, bytes));
            let table = at(&ev, |e| matches!(e, Ev::Reg(o, _) if *o == re::tlb_lin_a::OFFSET));
            let commit = at(&ev, |e| *e == Ev::Reg(go(re::xfer_src_addr::OFFSET), skew));
            let wait = at(&ev, |e| *e == Ev::Status);
            assert!(wb < table && table < commit && commit < wait, "{bits} bits: write-back, table, commit, wait: {ev:?}");
            assert!(!ev.contains(&Ev::Store), "{bits} bits: no tile store");
            assert_eq!(regs(&ev, re::vertex_x::OFFSET), [10 << 48 | 3 << 32 | ((10 + n - 1) as u64) << 16 | 3], "{bits} bits");
            assert_eq!((r.plat.stats.pushes, r.plat.stats.pushed_pixels), (1, n as u64), "{bits} bits");
        }

        #[test]
        fn a_long_span_run_at_8_bits_is_a_transfer_from_the_mirror_after_its_write_back() {
            engine_run_case(8, 600);
        }

        #[test]
        fn a_long_span_run_at_32_bits_is_a_transfer_from_the_mirror_after_its_write_back() {
            engine_run_case(32, 200);
        }

        /// A run of `n` pixels at (10, 3) the CPU stores: the display reads the mirror's pixels in its own byte order.
        fn stored_run_case(rule: Rule, bits: usize, n: usize) {
            let ctx = format!("{bits} bits, {rule:?}, {n} pixels");
            let mut r = rig(rule, bits);
            assert_eq!(r.stream(WIN, bits, &run_op(10, 3, bits, n)), Ok(1), "{ctx}");
            let ev = r.events();
            assert!(ev.contains(&Ev::Store), "{ctx}");
            assert!(ev.iter().all(|e| *e == Ev::Store), "{ctx}: neither a write-back, a transfer nor a wait: {ev:?}");
            for i in 0..n {
                let mut want = pixel(bits, i).1;
                if bits == 16 {
                    want.reverse();
                }
                assert_eq!(r.shown(rule, 10 + i, 3), want, "{ctx}, pixel {i}");
            }
        }

        #[test]
        fn a_short_span_run_is_stored_by_the_cpu_at_8_16_and_32_bits() {
            // 8 pixels of 8 bits and 100 of 32 are under the 512 bytes a transfer's set-up needs
            for rule in [Rule::Reversed, Rule::PassThrough] {
                stored_run_case(rule, 8, 40);
                stored_run_case(rule, 16, 100);
                stored_run_case(rule, 32, 100);
            }
        }

        #[test]
        fn a_long_span_run_is_stored_by_the_cpu_at_16_bits_and_under_the_pass_through_rule() {
            stored_run_case(Rule::Reversed, 16, 300);
            stored_run_case(Rule::PassThrough, 8, 600);
            stored_run_case(Rule::PassThrough, 32, 200);
        }

        /// (transfers committed, register stores, status reads) so far.
        fn cost(r: &Rig) -> (usize, u32, u32) {
            let commits = r.events().iter().filter(|e| matches!(e, Ev::Reg(o, _) if *o == go(re::xfer_src_addr::OFFSET))).count();
            let (w, rd) = r.plat.chip.bus();
            (commits, w, rd)
        }

        /// What a stream of `rows` rows of `n` pixels at (20, 100) cost when each row was its own push, and what it costs now.
        fn rows_cost(bits: usize, rows: usize, n: usize) -> ((usize, u32, u32), (usize, u32, u32)) {
            let mut one = rig(Rule::Reversed, bits);
            one.plat.chip.bus_reset();
            for y in 100..100 + rows {
                let p = &mut one.plat;
                p.chip.push(&p.mirror, Rect::new(20, y as i32, (20 + n) as i32, y as i32 + 1));
            }
            let mut all = rig(Rule::Reversed, bits);
            all.plat.chip.bus_reset();
            let ops: Vec<u32> = (100..100 + rows).flat_map(|y| run_op(20, y, bits, n)).collect();
            assert_eq!(all.stream(WIN, bits, &ops), Ok(rows as u32));
            (cost(&one), cost(&all))
        }

        #[test]
        fn rows_of_one_extent_at_32_bits_cost_one_transfer_instead_of_one_each() {
            // each row is 512 bytes, the least the engine takes; 32 rows of 4096 bytes fill one window of the mirror
            let (each, merged) = rows_cost(32, 32, 128);
            assert_eq!((each, merged), ((32, 162, 32), (1, 22, 1)));
        }

        #[test]
        fn rows_of_one_extent_at_8_bits_cost_one_transfer_instead_of_one_each() {
            let (each, merged) = rows_cost(8, 32, 512);
            assert_eq!((each, merged), ((32, 162, 32), (1, 10, 1)));
        }

        #[test]
        fn short_rows_under_the_engines_minimum_go_by_the_engine_together() {
            // 16 rows of 64 bytes are 128 doubleword stores by the CPU; together they are 1024 bytes
            let (each, merged) = rows_cost(32, 16, 16);
            assert_eq!((each, merged), ((0, 128, 0), (1, 14, 1)));
        }
    }
}
