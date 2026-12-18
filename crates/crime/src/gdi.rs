//! The O2's CRM head of a display driver DLL: GDI's cached mirror of the screen, drawn onto GBE's tiles by CRIME's rendering
//! engine (solid fills and screen copies as the crime repository's `devices/re/de-2d-drawing.md` sequences give them) and by
//! the CPU storing straight into the tiles (the push). Registers are `crime_defs::re`'s, generated from the crime repository;
//! the byte order of every access is the rule the miniport read from the CRIME ID.
pub use gdi_core::IOCTL_SAY;
use gdi_core::{Chip, GlTexFunc, GlTexParams, GlTri, Mirror, Point, Pointer, Rect};
use mmio::Io;

use crate::rule::Rule;
use crate::blend;
use crate::tex::{self, Func, Kind, Layout, Sampling, Wrap};
use crate::tri;
use crime_defs::{mte, re};
use gbe::mode::{Depth, Mode, TILE_BYTES};

/// The rendering engine's register window on the internal bus: the tile table, the draw state and the status word are offsets from it.
pub const RE_BASE: u64 = 0x1500_0000;
/// The window's length the miniport maps.
pub const RE_WINDOW: u32 = 0x5000;
/// `Depth.func` for GL_LESS (function minus GL_NEVER, in bits 27:25) with the clear value 0xffffff in the low bits. Bits 31:28
/// and 24 are zero on purpose: IRIX leaves them from a stale stack word, so only the function and the low 24 bits are defined.
const DEPTH_LESS: u32 = 1 << 25 | tri::DEPTH_CLEAR;
/// The miniport's private request for the display driver, answered with a [`RegsReply`].
pub const IOCTL_REGS: u32 = 0x0023_2000;
/// Writes a byte range of the mirror back from the CPU's cache: two words in, the offset and the length. Not 0x232008,
/// the shared `IOCTL_STOP_BLOCK`.
pub const IOCTL_FLUSH: u32 = 0x0023_2010;
/// Loads the hardware cursor's glyph and places it: a [`PointerShape`] in.
pub const IOCTL_POINTER_SHAPE: u32 = 0x0023_2014;
/// Moves or hides the hardware cursor: a [`PointerPlace`] in.
pub const IOCTL_POINTER_PLACE: u32 = 0x0023_2018;
/// Diagnostic: runs the byte-rule probe and returns its five words (`probe`); `ESC_STATS` asks, nothing at start-up does.
pub const IOCTL_PROBE: u32 = 0x0023_200c;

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
    /// The pool tile where the depth buffer's tiles start (the grid is `tri::depth_grid`), 0 for none.
    pub depth_first: u32,
    /// The physical address of the pool's first tile (the tile `tiles` points at), which the engine's tables name.
    pub tiles_phys: u32,
    /// The pool tile where the texture tiles start, and how many there are (0 for none).
    pub tex_first: u32,
    pub tex_count: u32,
}

/// `IOCTL_POINTER_SHAPE`'s input: the glyph (`gbe::cursor::glyph`) and where it sits.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct PointerShape {
    pub place: PointerPlace,
    pub glyph: [u32; gbe::cursor::GLYPH_WORDS],
}

/// `IOCTL_POINTER_PLACE`'s input: `shown` is 1 when `pos` is a `CRS_POS` word (`gbe::cursor::position`), 0 to hide.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct PointerPlace {
    pub shown: u32,
    pub pos: u32,
}

impl PointerPlace {
    pub fn new(pos: Option<u32>) -> Self {
        PointerPlace { shown: pos.is_some() as u32, pos: pos.unwrap_or(0) }
    }
    pub fn pos(&self) -> Option<u32> {
        (self.shown == 1).then_some(self.pos)
    }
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
    /// The inverse of `store`: `bytes` bytes at byte offset `off` as a little-endian integer.
    fn load(&mut self, off: usize, bytes: usize) -> u64;
    /// Writes bytes `off..off + len` of the mirror back from the CPU's cache, so the engine reads what GDI drew.
    fn writeback(&mut self, _off: usize, _len: usize) {}
    /// Runs the miniport's byte-rule probe; a memory with no miniport behind it reads zeros.
    fn probe(&self) -> [u32; 5] {
        [0; 5]
    }
    /// Gives the display's hardware cursor `glyph` at `pos`; false where nothing behind this memory has one.
    fn pointer_shape(&mut self, _glyph: &[u32; gbe::cursor::GLYPH_WORDS], _pos: Option<u32>) -> bool {
        false
    }
    /// Moves the hardware cursor to `pos`, or hides it.
    fn pointer_place(&mut self, _pos: Option<u32>) {}
}

/// Pool tiles the miniport sets aside for textures, and the most textures a frame holds. An ICD that sends textures keeps a
/// frame to this many tiles (`gl-core`'s `ENG_TEX_TILES` is the same number).
pub const TEX_POOL_TILES: u32 = 32;
const TEX_SLOTS: usize = TEX_POOL_TILES as usize;
/// Every texture is stored as RGBA8: the ICD's texels are already expanded to four bytes, and the narrower texel kinds'
/// expansion by the engine is not known.
const TEX_KIND: Kind = Kind::Rgba8;

/// A texture the head holds this frame: its id, where its tiles start in the texture area and how it is laid out.
#[derive(Clone, Copy)]
struct TexSlot {
    id: u32,
    first: u32,
    layout: Layout,
}

/// What the head does itself. With none of it, every call is written from the mirror, which is correct and slow.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Accel {
    pub fill: bool,
    pub copy: bool,
    /// Pushes by a transfer from the mirror, where the depth and the byte-order rule allow it.
    pub push: bool,
    /// Fills and same-column copies by the memory transfer engine instead of the pixel pipeline.
    pub mte: bool,
    /// The pointer by GBE's hardware cursor.
    pub pointer: bool,
}

impl Accel {
    pub const NONE: Accel = Accel { fill: false, copy: false, push: false, mte: false, pointer: false };
    pub const ALL: Accel = Accel { fill: true, copy: true, push: true, mte: true, pointer: true };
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
    /// The transfer engine's mode as last written (the fill's depth or the copy's), and whether its byte mask and Y steps are set.
    mte_mode: Option<u32>,
    mte_set: bool,
    /// An operation went to the transfer engine since its last flush.
    mte_dirty: bool,
    /// The engine's source is the mirror's linear window and its step words are the push's, not the copy's.
    src_linear: bool,
    /// Bus stores since the last reset: engine register stores and the CPU's stores into the tiles.
    writes: u32,
    /// Engine status reads.
    reads: u32,
    /// Triangles given to the engine.
    tris: u32,
    /// Screen pixels the engine's triangles may have changed since the mirror last followed the tiles (empty for none).
    gl_drawn: Rect,
    /// The pool tile where the depth buffer's tiles start; 0 where the miniport allocated none.
    depth_first: u32,
    /// Depth.func as last stored; None until a depth-tested triangle or a clear stores it.
    depth_func: Option<u32>,
    /// Clear the depth buffer by CPU stores into its tiles, not by the engine's rectangle.
    cpu_depth_clear: bool,
    /// The screen position of the window GL ops draw in; `WinOffset` places the window-relative coordinates sent there.
    gl_origin: Point,
    /// The physical address of pool tile 0, and where the texture tiles start in the pool and how many there are.
    tiles_phys: u32,
    tex_first: u32,
    tex_count: u32,
    /// The textures this frame holds, the tiles of the texture area used so far, and the one bound (its slot and how it is sampled).
    tex: [Option<TexSlot>; TEX_SLOTS],
    tex_used: u32,
    tex_bound: Option<(usize, Sampling)>,
    /// The environment colour a BLEND bind uses, as `Texture.envColor` takes it.
    tex_env: u32,
    /// `Blend.func` for the triangles now (None: blending off), and the word last stored.
    blend: Option<u32>,
    blend_stored: Option<u32>,
    /// The display's hardware cursor holds the pointer, and the pointer's hot spot in its glyph.
    hw_pointer: bool,
    hot: Point,
}

impl<I: Io, M: TileMem> Gdi<I, M> {
    /// `io` reaches the engine window at [`RE_BASE`], `mem` the tile pool the engine's table and GBE's list name, `mode` is
    /// the one set. Loads the draw state the fill and copy sequences assume.
    pub fn new(io: I, mem: M, rule: Rule, mode: Mode, accel: Accel) -> Self {
        let mut g = Gdi { io, mem, rule, mode, accel, mirror: None, draw: 0, busy: false, mte_mode: None, mte_set: false, mte_dirty: false, src_linear: false, writes: 0, reads: 0, tris: 0, gl_drawn: Rect::default(), depth_first: 0, depth_func: None, cpu_depth_clear: false, gl_origin: Point::default(), tiles_phys: 0, tex_first: 0, tex_count: 0, tex: [None; TEX_SLOTS], tex_used: 0, tex_bound: None, tex_env: 0, blend: None, blend_stored: None, hw_pointer: false, hot: Point::default() };
        g.init();
        g
    }

    /// Gives the head the mirror's memory, which it asked for through `mirror_bits`. Pushes then go by a transfer from it.
    pub fn with_mirror(mut self, m: MirrorMem) -> Self {
        self.mirror = Some(m);
        self
    }

    /// Tells the head where the miniport put the depth buffer's tiles (`RegsReply::depth_first`), so it can clear and use them.
    pub fn with_depth(mut self, first: u32) -> Self {
        self.depth_first = first;
        self
    }

    /// Gives the head the miniport's texture area: `count` pool tiles from tile `first`, and the physical address of pool tile 0
    /// (`RegsReply::tiles_phys`), which the texture table names.
    pub fn with_textures(mut self, tiles_phys: u32, first: u32, count: u32) -> Self {
        (self.tiles_phys, self.tex_first, self.tex_count) = (tiles_phys, first, count);
        self
    }

    /// Clears the depth buffer by CPU stores into its tiles instead of the engine's rectangle (for a model that refuses the
    /// rectangle's draw state).
    pub fn with_cpu_depth_clear(mut self) -> Self {
        self.cpu_depth_clear = true;
        self
    }

    /// The byte-rule probe's readings, taken now: the CRIME ID as two words (low, high), the engine status word at +0x4000,
    /// GBE's device ID, and the verdict (0 none, 1 pass-through, 2 reversed). For the stats escape, never for drawing.
    pub fn probe(&self) -> [u32; 5] {
        self.mem.probe()
    }

    /// Stores `value` (24-bit depth, stencil 0) into every depth pixel under `r`, by CPU stores of two pixels each; an odd edge
    /// is widened to a pair, which touches the neighbour pixel's depth (nothing else draws with depth in this slice).
    pub fn depth_clear(&mut self, r: Rect, value: u32) {
        if self.depth_first == 0 {
            return;
        }
        if !self.cpu_depth_clear {
            return self.depth_clear_engine(r, value);
        }
        self.wait_idle();
        let across = tri::depth_grid(self.mode_size().0, self.mode_size().1).0 as i32;
        let pair = tri::depth_pair(self.rule, value & 0xff_ffff);
        for y in r.top.max(0)..r.bottom {
            let (mut x, end) = (r.left.max(0) & !1, (r.right + 1) & !1);
            while x < end {
                let tile = self.depth_first as usize + (y / 128 * across + x / 128) as usize;
                let off = tile * TILE_BYTES as usize + ((y % 128) * 128 + x % 128) as usize * 4;
                self.mem.store(off, 8, pair);
                self.writes += 1;
                x += 2;
            }
        }
    }

    /// The shipped driver's depth clear: a rectangle drawn with the depth function ALWAYS and the Z stepper at the clear value
    /// (`tri::clear_depth_stores`), then the draw mode and the depth function put back.
    fn depth_clear_engine(&mut self, r: Rect, value: u32) {
        self.tile_source();
        let func = self.depth_func.unwrap_or(DEPTH_LESS);
        let o = self.gl_origin;
        let (stores, n) = tri::clear_depth_stores([r.left - o.x, r.top - o.y, r.right - o.x, r.bottom - o.y], value, func, self.draw);
        self.gl_win_offset(true);
        for st in &stores[..n] {
            if st.width == 4 {
                self.w32(st.off, st.v as u32);
            } else {
                self.w64(st.off, st.v);
            }
        }
        self.gl_win_offset(false);
        self.depth_func = Some(func);
        self.commit();
    }

    fn mode_size(&self) -> (u32, u32) {
        (self.mode.format.width, self.mode.format.height)
    }

    /// Whether a push can be a transfer from the mirror: 8 and 32-bit pixels are the mirror's bytes in the order the engine
    /// reads a linear buffer's, only when CRIME leaves a doubleword's bytes where the CPU stored them (inferred, crime
    /// `de-2d-drawing.md`); a 16-bit pixel would need a halfword swap the engine cannot do. A transfer-engine push from a
    /// linear table into the tiles is unknown there: only host-to-host copies are documented, so the push stays the pixel transfer.
    fn engine_push(&self) -> bool {
        self.accel.push && self.mirror.is_some() && self.rule == Rule::Reversed && self.mode.depth != Depth::Bits16
    }

    pub fn rule(&self) -> Rule {
        self.rule
    }

    /// Triangles the engine has been given, the boot check's counter.
    pub fn triangles(&self) -> u32 {
        self.tris
    }

    /// Draws one flat or Gouraud triangle, with Z as `z` says and compared by `func` (0 NEVER to 7 ALWAYS). A triangle with no
    /// area sends nothing and succeeds; false means the engine is not asked to draw (or the mode is below 32 bits) and the
    /// caller keeps its CPU path.
    pub fn gl_triangle(&mut self, v: &[tri::Vertex; 3], shading: tri::Shading, z: tri::ZMode, func: u32) -> bool {
        self.gl_triangle_with(v, None, shading, z, func)
    }

    /// [`Gdi::gl_triangle`] with the bound texture applied, the vertices' coordinates in the order of `v`. False when no
    /// texture is bound, as well as the reasons above.
    pub fn gl_triangle_textured(&mut self, v: &[tri::Vertex; 3], st: &[tri::TexVertex; 3], shading: tri::Shading, z: tri::ZMode, func: u32) -> bool {
        let Some((_, p)) = self.tex_bound else { return false };
        let map = tri::TexMap { v: *st, repeat: [p.wrap_s == Wrap::Repeat, p.wrap_t == Wrap::Repeat] };
        self.gl_triangle_with(v, Some(&map), shading, z, func)
    }

    fn gl_triangle_with(&mut self, v: &[tri::Vertex; 3], tex: Option<&tri::TexMap>, shading: tri::Shading, z: tri::ZMode, func: u32) -> bool {
        if !self.accel.fill || self.mode.depth != Depth::Bits32 {
            return false;
        }
        let o = self.gl_origin;
        let local = v.map(|p| tri::Vertex { x: p.x - o.x as f32, y: p.y - o.y as f32, ..p });
        let s = match tex {
            Some(m) => tri::setup_textured(&local, m, shading, z),
            None => tri::setup(&local, shading, z),
        };
        let Some(s) = s else { return true };
        self.tile_source();
        if z != tri::ZMode::Off {
            let word = tri::depth_func_store(func, tri::DEPTH_CLEAR).1;
            if self.depth_func != Some(word) {
                self.w32(re::depth_func::OFFSET, word);
                self.depth_func = Some(word);
            }
        }
        if let Some(word) = self.blend {
            if self.blend_stored != Some(word) {
                self.w32(re::blend_func::OFFSET, word);
                self.blend_stored = Some(word);
            }
        }
        self.set_draw(s.draw_mode | if self.blend.is_some() { tri::DM_BLEND } else { 0 });
        self.gl_win_offset(true);
        for st in s.stores() {
            if st.width == 4 {
                self.w32(st.off, st.v as u32);
            } else {
                self.w64(st.off, st.v);
            }
        }
        self.gl_win_offset(false);
        self.commit();
        self.tris += 1;
        self.gl_drawn = self.gl_drawn.union(&self.triangle_box(v));
        true
    }

    /// The pixels a triangle can touch: its vertices' box, widened because where in a pixel the engine samples is unknown.
    fn triangle_box(&self, v: &[tri::Vertex; 3]) -> Rect {
        let (w, h) = self.mode_size();
        let edge = |f: fn(&tri::Vertex) -> f32, max: u32| {
            let c = |p: &tri::Vertex| f(p).clamp(-1.0, max as f32) as i32;
            (c(&v[0]).min(c(&v[1])).min(c(&v[2])) - 2, c(&v[0]).max(c(&v[1])).max(c(&v[2])) + 3)
        };
        let (x, y) = (edge(|p| p.x, w), edge(|p| p.y, h));
        Rect::new(x.0, y.0, x.1, y.1)
    }

    /// Copies the tiles under the engine's triangles into the mirror, so a later push of the mirror over them writes what the
    /// engine drew and GDI reads it back. The tiles hold everything GDI drew before this (the stream's pushes are done).
    fn follow_engine(&mut self) {
        let drawn = core::mem::take(&mut self.gl_drawn);
        let (w, h) = self.mode_size();
        let (Some(mm), Some(r)) = (self.mirror.filter(|_| self.engine_push()), drawn.intersect(&Rect::new(0, 0, w as i32, h as i32))) else { return };
        self.wait_idle();
        let bpp = self.mode.depth.bytes() as usize;
        let per_row = self.mode.pixels_per_tile_row() as i32;
        for y in r.top..r.bottom {
            let mut x = r.left;
            while x < r.right {
                let end = r.right.min(x - x % per_row + per_row);
                let (tile, at) = self.mode.locate(x as u32, y as u32);
                // SAFETY: the mirror is `w * h` pixels (`mirror_bits`) and the rectangle is inside the screen
                let row = unsafe { core::slice::from_raw_parts_mut(mm.va.add((y as usize * w as usize + x as usize) * bpp), (end - x) as usize * bpp) };
                self.load_run(tile as usize * TILE_BYTES as usize + at as usize, row);
                x = end;
            }
        }
    }

    /// The inverse of [`Gdi::store_run`] for the depths a GL frame is drawn at: fills `dst` from the pool at byte offset `off`.
    fn load_run(&mut self, mut off: usize, dst: &mut [u8]) {
        let mut i = 0;
        while i < dst.len() {
            let n = [8usize, 4, 2, 1].into_iter().find(|&n| off % n == 0 && dst.len() - i >= n).unwrap_or(1);
            let v = self.mem.load(self.rule.ram_load(off, n), n);
            dst[i..i + n].copy_from_slice(&self.rule.ram_bytes(v, n)[..n]);
            off += n;
            i += n;
        }
    }

    /// Whether the head has a texture area to draw textured triangles from.
    pub fn textures(&self) -> bool {
        self.accel.fill && self.mode.depth == Depth::Bits32 && self.depth_first != 0 && self.tex_count >= TEX_POOL_TILES
    }

    /// Frees every texture. The engine may still be reading the last frame's texels, so it is let go idle first.
    pub fn tex_reset(&mut self) {
        self.wait_idle();
        self.tex = [None; TEX_SLOTS];
        self.tex_used = 0;
        self.tex_bound = None;
    }

    /// Makes room for texture `id`, `w` by `h` texels, in tiles after those already given out. False when the layout has no
    /// place for the size or the area or the slots are full.
    pub fn tex_define(&mut self, id: u32, w: u32, h: u32) -> bool {
        let Some(layout) = Layout::new(TEX_KIND, w, h) else { return false };
        let slot = self.tex.iter().position(|t| t.is_none());
        let Some(slot) = slot.filter(|_| self.tex_used + layout.tiles() <= self.tex_count) else { return false };
        // a texture of the same id is replaced: the new one is the one a bind finds
        for t in self.tex.iter_mut().filter(|t| t.map_or(false, |t| t.id == id)) {
            *t = None;
        }
        self.tex[slot] = Some(TexSlot { id, first: self.tex_used, layout });
        self.tex_used += layout.tiles();
        self.tex_bound = None;
        true
    }

    fn tex_slot(&self, id: u32) -> Option<usize> {
        self.tex.iter().position(|t| t.map_or(false, |t| t.id == id))
    }

    /// Stores row `row` of texture `id`, texels with red in the low byte, in the tiles' subtiled layout: a doubleword is two
    /// texels of a row, stored so the engine finds the bytes of each big-endian word in order.
    pub fn tex_row(&mut self, id: u32, row: u32, texels: &[u32]) -> bool {
        let Some(slot) = self.tex_slot(id) else { return false };
        let t = self.tex[slot].unwrap();
        if texels.len() != t.layout.w as usize || row >= t.layout.h {
            return false;
        }
        let per = (8 / TEX_KIND.bytes()) as usize;
        for (g, group) in texels.chunks(per).enumerate() {
            let mut b = [0u8; 8];
            for (k, px) in group.iter().enumerate() {
                let w = TEX_KIND.encode(px.to_le_bytes());
                b[4 * k..4 * k + 4].copy_from_slice(&w.to_be_bytes());
            }
            let (j, off) = t.layout.locate((g * per) as u32, row);
            let at = (self.tex_first + t.first + j) as usize * TILE_BYTES as usize + off as usize;
            let (at, v) = self.rule.ram_store(at, &b);
            self.mem.store(at, 8, v);
            self.writes += 1;
        }
        true
    }

    /// Makes texture `id` the one textured triangles draw with: loads the texture table when it changed, then Texture.mode and
    /// Texture.format. False for an id the head does not hold.
    pub fn tex_bind(&mut self, id: u32, p: &GlTexParams) -> bool {
        let Some(slot) = self.tex_slot(id) else { return false };
        let t = self.tex[slot].unwrap();
        let wrap = |r| if r { Wrap::Repeat } else { Wrap::Edge };
        let func = match p.func {
            GlTexFunc::Modulate => Func::Modulate,
            GlTexFunc::Decal => Func::Decal,
            GlTexFunc::Blend => Func::Blend(self.tex_env),
            GlTexFunc::Replace => Func::Replace,
        };
        // only level 0 is held, so the minify codes are NEAREST and LINEAR
        let s = Sampling { min_filter: p.min_linear as u32, mag_linear: p.mag_linear, wrap_s: wrap(p.repeat_s), wrap_t: wrap(p.repeat_t), func };
        if self.tex_bound == Some((slot, s)) {
            return true;
        }
        if self.tex_bound.map(|b| b.0) != Some(slot) {
            let base = self.tiles_phys + (self.tex_first + t.first) * TILE_BYTES;
            let regs = tex::tlb_image(&t.layout, |j| (base + j * TILE_BYTES) >> re::TLB_TILE_SHIFT);
            tex::load_tlb(&mut self.io, self.rule, &regs);
            self.writes += tex::TLB_REGS as u32 + 1;
        }
        if let Some((off, v)) = tex::env_store(&s) {
            self.w32(off, v);
        }
        self.w32(re::tex_mode::OFFSET, tex::mode_word(&t.layout, &s));
        self.w64(re::tex_format::OFFSET, tex::format_word(&t.layout));
        self.tex_bound = Some((slot, s));
        true
    }

    fn gl_win_offset(&mut self, gl: bool) {
        let v = if gl { tri::win_offset(self.gl_origin.x, self.gl_origin.y) } else { 0 };
        self.w32(re::winoffset_src::OFFSET, v);
        self.w32(re::winoffset_dst::OFFSET, v);
    }

    fn w32(&mut self, off: u64, v: u32) {
        self.rule.write32(&mut self.io, RE_BASE + off, v);
        self.writes += 1;
    }

    fn w64(&mut self, off: u64, v: u64) {
        self.rule.write64(&mut self.io, RE_BASE + off, v);
        self.writes += 1;
    }

    /// The status word, one `lw` at its own address as shipped code reads it; the lane rule is not applied because it would
    /// move the read to +0x4004, which nothing shipped reads (crime `memory.md`).
    fn status(&mut self) -> u32 {
        self.reads += 1;
        self.rule.wire32(self.io.read32(RE_BASE + re::status::OFFSET))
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
        self.mte_flush();
        let idle = 1 << re::status::idle::SHIFT;
        let level = re::status::level::MASK << re::status::level::SHIFT;
        for _ in 0..IDLE_READS {
            let s = self.status();
            if s & idle != 0 && s & level == 0 {
                break;
            }
        }
        self.busy = false;
    }

    fn commit(&mut self) {
        self.busy = true;
    }

    /// The finish before an idle wait: a store of 0 to `MTE.flush` (crime `de-2d-drawing.md`, "Rules that apply to every
    /// sequence"). What it adds to the commit order is unknown there.
    fn mte_flush(&mut self) {
        if self.mte_dirty {
            self.mte_dirty = false;
            self.w32(mte::flush::OFFSET, 0);
        }
    }

    /// Sets the transfer engine's mode, and once its byte mask (every byte) and Y steps (down, one row), which the engine keeps.
    fn mte_mode(&mut self, mode: u32) {
        if !self.mte_set {
            self.mte_set = true;
            self.w32(mte::bytemask::OFFSET, 0xffff_ffff);
            self.w32(mte::src_ystep::OFFSET, 1);
            self.w32(mte::dst_ystep::OFFSET, 1);
        }
        if self.mte_mode != Some(mode) {
            self.mte_mode = Some(mode);
            self.w32(mte::mode::OFFSET, mode);
        }
    }

    /// Commits an operation on columns `x0..x1` and rows `y0..y1` of the destination (and the source at `src`, a copy's) through
    /// `MTE.dst1`'s start alias. Its columns are bytes whatever the pixel size, and the end is the last byte (crime `mte.md`, "Address word").
    fn mte_go(&mut self, src: Option<Point>, x0: i32, x1: i32, y0: i32, y1: i32) {
        let shift = self.mode.depth.bytes().trailing_zeros();
        let addr = |x: u32, y: i32| mte::addr::byte_col::set(mte::addr::row::set(0, y as u32), x);
        let (c0, c1) = ((x0 as u32) << shift, ((x1 as u32) << shift) - 1);
        if let Some(s) = src {
            let sc = (s.x as u32) << shift;
            self.w32(mte::src0::OFFSET, addr(sc, s.y));
            self.w32(mte::src1::OFFSET, addr(sc + (c1 - c0), s.y + y1 - 1 - y0));
        }
        self.w32(mte::dst0::OFFSET, addr(c0, y0));
        self.w32(mte::dst1::OFFSET | GO as u64, addr(c1, y1 - 1));
        self.mte_dirty = true;
        self.commit();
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
    // An engine frame needs the mirror to follow the tiles ([`Gdi::follow_engine`]), which it can only where the platform's
    // mirror is the chip's own memory.
    fn gl_ready(&mut self) -> bool {
        self.accel.fill && self.mode.depth == Depth::Bits32 && self.depth_first != 0 && self.engine_push()
    }

    fn batch(&mut self, on: bool) {
        if !on {
            self.follow_engine();
        }
    }

    fn gl_window(&mut self, origin: Point) {
        self.gl_origin = origin;
    }

    fn gl_clear_depth(&mut self, r: Rect, value: u32) {
        self.depth_clear(r, value);
    }

    fn gl_textures(&self) -> bool {
        self.textures()
    }

    fn gl_tex_reset(&mut self) {
        self.tex_reset();
    }

    fn gl_tex_define(&mut self, id: u32, w: u32, h: u32) -> bool {
        self.tex_define(id, w, h)
    }

    fn gl_tex_row(&mut self, id: u32, row: u32, texels: &[u32]) -> bool {
        self.tex_row(id, row, texels)
    }

    fn gl_tex_bind(&mut self, id: u32, p: &GlTexParams) -> bool {
        self.tex_bind(id, p)
    }

    fn gl_tex_env(&mut self, rgba: u32) -> bool {
        self.tex_env = rgba;
        true
    }

    fn gl_blend(&mut self, on: bool, src: u32, dst: u32) -> bool {
        if !on {
            self.blend = None;
            return true;
        }
        // the screen has no destination alpha, and no constant colour is given, so those factors have no word
        let word = blend::func_word(blend::gl::FUNC_ADD, src, dst, false).filter(|_| !blend::is_constant(src) && !blend::is_constant(dst));
        self.blend = word;
        word.is_some()
    }

    fn gl_triangle(&mut self, t: &GlTri) -> bool {
        let v = [0, 1, 2].map(|i| tri::Vertex { x: t.xyz[i][0], y: t.xyz[i][1], z: t.xyz[i][2], rgba: t.rgba[i] });
        // a flat triangle takes the colour of its last vertex, which is what the ICD gives all three
        let shading = if t.smooth { tri::Shading::Smooth } else { tri::Shading::Flat(t.rgba[2]) };
        let z = match (t.depth, t.depth_write) {
            (false, _) => tri::ZMode::Off,
            (true, true) => tri::ZMode::Write,
            (true, false) => tri::ZMode::ReadOnly,
        };
        match t.tex {
            Some(c) => Gdi::gl_triangle_textured(self, &v, &c.map(|[s, t, q]| tri::TexVertex { s, t, q }), shading, z, t.depth_func),
            None => Gdi::gl_triangle(self, &v, shading, z, t.depth_func),
        }
    }

    fn gl_triangles(&self) -> u32 {
        self.tris
    }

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
        let c = self.colour(color);
        if self.accel.mte {
            // a clear into tiles A at the mode's depth; the colour is replicated across the word as the pipeline's is
            self.mte_mode(mte::mode::depth::set(0, self.mode.depth.bytes() >> 1));
            self.w32(mte::fg::OFFSET, c);
            self.mte_go(None, r.left, r.right, r.top, r.bottom);
            return true;
        }
        self.set_draw(DRAW_FILL);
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
        // Only equal columns are documented for a copy between tiles of one table (NetBSD's scroll and the kernel's swap); other
        // column phases are unknown, and the platform never overlaps the rectangles.
        if self.accel.mte && src.x == dst.left {
            self.mte_mode(mte::mode::copy::set(0, 1));
            self.mte_go(Some(src), dst.left, dst.right, dst.top, dst.bottom);
            return true;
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

    fn set_pointer(&mut self, p: Option<&Pointer>, hot: Point, at: Option<Point>) -> bool {
        let glyph = p.filter(|_| self.accel.pointer).and_then(|p| gbe::cursor::glyph(&p.and, &p.xor));
        let Some(glyph) = glyph else {
            // the engine draws this pointer, so the cursor must not show the last one
            if self.hw_pointer {
                self.hw_pointer = false;
                self.mem.pointer_place(None);
            }
            return false;
        };
        self.hot = hot;
        self.hw_pointer = self.mem.pointer_shape(&glyph, self.cursor_pos(at));
        self.hw_pointer
    }

    fn move_pointer(&mut self, at: Option<Point>) {
        if self.hw_pointer {
            let pos = self.cursor_pos(at);
            self.mem.pointer_place(pos);
        }
    }

    fn bus(&self) -> (u32, u32) {
        (self.writes, self.reads)
    }

    fn bus_reset(&mut self) {
        self.writes = 0;
        self.reads = 0;
        self.tris = 0;
    }
}

impl<I: Io, M: TileMem> Gdi<I, M> {
    fn cursor_pos(&self, at: Option<Point>) -> Option<u32> {
        at.and_then(|a| gbe::cursor::position((a.x, a.y), (self.hot.x, self.hot.y)))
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

    /// The head with its fills and copies on the pixel pipeline, which the tests of that pipeline's sequences use.
    const PIPE: Accel = Accel { mte: false, ..Accel::ALL };

    #[test]
    fn no_private_request_shares_a_code_with_another_or_with_the_shared_ones() {
        let codes = [
            ("IOCTL_REGS", IOCTL_REGS),
            ("IOCTL_SAY", IOCTL_SAY),
            ("IOCTL_STOP_BLOCK", gdi_core::stopblock::IOCTL_STOP_BLOCK),
            ("IOCTL_PROBE", IOCTL_PROBE),
            ("IOCTL_FLUSH", IOCTL_FLUSH),
            ("IOCTL_POINTER_SHAPE", IOCTL_POINTER_SHAPE),
            ("IOCTL_POINTER_PLACE", IOCTL_POINTER_PLACE),
        ];
        for (i, (a, x)) in codes.iter().enumerate() {
            for (b, y) in &codes[i + 1..] {
                assert_ne!(x, y, "{a} and {b} are the same request");
            }
        }
    }

    /// An engine window that records the register stores in the order the chip saw them, as (offset, width, value) with the rule undone.
    struct Fake {
        rule: Rule,
        log: Vec<(u64, u8, u64)>,
        status: u32,
    }

    impl Io for Fake {
        fn io_read(&mut self, pa: u64, bytes: u8) -> u64 {
            assert_eq!(bytes, 4);
            assert_eq!(pa, RE_BASE + 0x4000, "the status word is read where shipped code reads it, never +0x4004");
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
        fn load(&mut self, off: usize, bytes: usize) -> u64 {
            let mut le = [0u8; 8];
            le[..bytes].copy_from_slice(&self.0[off..off + bytes]);
            u64::from_le_bytes(le)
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

    /// A tile memory that counts the probe requests it gets.
    struct Spy(core::cell::Cell<u32>);

    impl TileMem for Spy {
        fn store(&mut self, _: usize, _: usize, _: u64) {}
        fn load(&mut self, _: usize, _: usize) -> u64 {
            0
        }
        fn probe(&self) -> [u32; 5] {
            self.0.set(self.0.get() + 1);
            [1, 2, 3, 4, 5]
        }
    }

    #[test]
    fn the_byte_rule_probe_runs_when_asked_for_and_never_while_the_head_opens() {
        let rule = Rule::Reversed;
        let g = Gdi::new(Fake { rule, log: Vec::new(), status: 1 << 28 }, Spy(core::cell::Cell::new(0)), rule, gbe::mode::mode(2 * 3 + 2), Accel::ALL);
        assert_eq!(g.mem.0.get(), 0);
        assert_eq!(g.probe(), [1, 2, 3, 4, 5]);
        assert_eq!(g.mem.0.get(), 1);
    }

    /// A tile memory with a hardware cursor behind it, recording what the head asks of it.
    #[derive(Default)]
    struct Cursor {
        shapes: Vec<(u32, Option<u32>)>,
        places: Vec<Option<u32>>,
    }

    impl TileMem for Cursor {
        fn store(&mut self, _: usize, _: usize, _: u64) {}
        fn load(&mut self, _: usize, _: usize) -> u64 {
            0
        }
        fn pointer_shape(&mut self, glyph: &[u32; 64], pos: Option<u32>) -> bool {
            self.shapes.push((glyph[0], pos));
            true
        }
        fn pointer_place(&mut self, pos: Option<u32>) {
            self.places.push(pos);
        }
    }

    fn cursor_head(accel: Accel) -> Gdi<Fake, Cursor> {
        let rule = Rule::Reversed;
        Gdi::new(Fake { rule, log: Vec::new(), status: 1 << 28 }, Cursor::default(), rule, gbe::mode::mode(2 * 3 + 2), accel)
    }

    /// 3 by 2: black, white, clear on the first row.
    fn arrow() -> Pointer {
        let mut p = Pointer { w: 3, h: 2, and: [!0; 32], xor: [0; 32] };
        p.and[0] = 0x3fff_ffff;
        p.xor[0] = 0x4000_0000;
        p
    }

    #[test]
    fn a_pointer_goes_to_the_hardware_cursor_by_its_hot_spot_and_moves_there() {
        let mut g = cursor_head(Accel::ALL);
        assert!(g.set_pointer(Some(&arrow()), Point { x: 1, y: 2 }, Some(Point { x: 100, y: 50 })));
        assert_eq!(g.mem.shapes, [(0b01 << 30 | 0b10 << 28, Some(99 | 48 << 16))]);
        g.move_pointer(Some(Point { x: 110, y: 60 }));
        g.move_pointer(None);
        g.move_pointer(Some(Point { x: 0, y: 0 }));
        assert_eq!(g.mem.places, [Some(109 | 58 << 16), None, None], "a corner above the screen's origin is hidden");
    }

    #[test]
    fn an_image_the_cursor_cannot_show_is_declined_and_the_cursor_it_replaces_is_hidden() {
        let mut g = cursor_head(Accel::ALL);
        let mut inverting = arrow();
        inverting.xor[1] = 0x8000_0000;
        inverting.and[1] = 0x8000_0000;
        assert!(!g.set_pointer(Some(&inverting), Point::default(), None));
        assert!(!g.set_pointer(None, Point::default(), None));
        assert!(g.mem.places.is_empty(), "nothing was shown, so nothing to hide");
        assert!(g.set_pointer(Some(&arrow()), Point::default(), Some(Point { x: 5, y: 5 })));
        assert!(!g.set_pointer(None, Point::default(), Some(Point { x: 5, y: 5 })));
        assert_eq!(g.mem.places, [None]);
        // the engine draws the pointer now: a move must not bring the cursor back
        g.move_pointer(Some(Point { x: 6, y: 6 }));
        assert_eq!(g.mem.places, [None]);
    }

    #[test]
    fn a_head_without_the_pointer_accel_leaves_the_pointer_to_the_engine() {
        let mut g = cursor_head(Accel { pointer: false, ..Accel::ALL });
        assert!(!g.set_pointer(Some(&arrow()), Point::default(), Some(Point { x: 5, y: 5 })));
        g.move_pointer(Some(Point { x: 6, y: 6 }));
        assert!(g.mem.shapes.is_empty() && g.mem.places.is_empty());
    }

    #[test]
    fn a_memory_with_no_cursor_declines_the_pointer() {
        let mut g = head(Rule::Reversed, 2 * 3 + 2, Accel::ALL);
        assert!(!g.set_pointer(Some(&arrow()), Point::default(), Some(Point { x: 5, y: 5 })));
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
            let mut g = head(rule, 2 * 3 + 2, PIPE);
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
        let mut g = head(Rule::Reversed, 0, PIPE);
        g.fill(Rect::new(0, 0, 4, 4), 0x1234_5a);
        assert_eq!(written(&g, re::fg_color::OFFSET), [0x5a5a_5a5a]);
        let mut g = head(Rule::Reversed, 1, PIPE);
        g.fill(Rect::new(0, 0, 4, 4), 0x7fff);
        assert_eq!(written(&g, re::fg_color::OFFSET), [0x7fff_7fff]);
    }

    #[test]
    fn a_copy_names_the_source_pixel_under_the_first_vertex_and_changes_the_draw_mode_once() {
        let mut g = head(Rule::PassThrough, 0, PIPE);
        g.io.log.clear();
        assert!(g.copy(Point { x: 300, y: 400 }, Rect::new(10, 20, 74, 84)));
        assert!(g.copy(Point { x: 5, y: 6 }, Rect::new(100, 100, 164, 164)));
        assert_eq!(written(&g, re::drawmode::OFFSET), [DRAW_COPY as u64]);
        assert_eq!(written(&g, re::xfer_src_addr::OFFSET), [300 << 16 | 400, 5 << 16 | 6]);
        assert_eq!(written(&g, re::vertex_x::OFFSET)[0], 10 << 48 | 20 << 32 | 73 << 16 | 83);
    }

    /// Every store of the transfer engine's group (`+0x3000..`), the start alias folded out, as (offset, value).
    fn mte_stores(g: &Gdi<Fake, Pool>) -> Vec<(u64, u64)> {
        g.io.log.iter().filter(|w| (0x3000..0x4000).contains(&(w.0 & !(GO as u64)))).map(|w| (w.0 & !(GO as u64), w.2)).collect()
    }

    #[test]
    fn a_fill_by_the_transfer_engine_clears_whole_bytes_in_byte_columns_after_a_one_time_set_up() {
        // (mode index, depth field, bytes per pixel shift, mirror colour, the colour word the engine is given)
        for (mode, depth, shift, c, word) in [(2 * 3, 0u64, 0u32, 0x1234_5a, 0x5a5a_5a5au64), (2 * 3 + 1, 1, 1, 0x7fff, 0x7fff_7fff), (2 * 3 + 2, 2, 2, 0x00cc_8844, 0x4488_cc00)] {
            for rule in [Rule::Reversed, Rule::PassThrough] {
                let mut g = head(rule, mode, Accel::ALL);
                g.io.log.clear();
                assert!(g.fill(Rect::new(100, 200, 164, 264), c));
                let (c0, c1) = (100u64 << shift, (164u64 << shift) - 1);
                // clear (bit 11 clear) into tiles A at the depth, every byte enabled, one row a step; the colour, the start, then the end
                // through the start alias
                assert_eq!(
                    mte_stores(&g),
                    [
                        (mte::bytemask::OFFSET, 0xffff_ffff),
                        (mte::src_ystep::OFFSET, 1),
                        (mte::dst_ystep::OFFSET, 1),
                        (mte::mode::OFFSET, depth << 8),
                        (mte::fg::OFFSET, word),
                        (mte::dst0::OFFSET, c0 << 16 | 200),
                        (mte::dst1::OFFSET, c1 << 16 | 263),
                    ],
                    "{rule:?} mode {mode}"
                );
                assert_eq!(g.io.log.last().unwrap().0, mte::dst1::OFFSET | GO as u64, "the end word commits");
                assert!(g.io.log.iter().all(|w| w.0 < 0x2000 || w.0 >= 0x3000), "the pixel pipeline's primitive and vertices stay unwritten");
                // the second fill sets only what changed
                g.io.log.clear();
                assert!(g.fill(Rect::new(0, 0, 1, 1), c));
                let regs: Vec<u64> = mte_stores(&g).iter().map(|w| w.0).collect();
                assert_eq!(regs, [mte::fg::OFFSET, mte::dst0::OFFSET, mte::dst1::OFFSET]);
            }
        }
    }

    #[test]
    fn a_copy_between_equal_columns_is_a_transfer_engine_copy_from_tiles_a_to_tiles_a() {
        for rule in [Rule::Reversed, Rule::PassThrough] {
            let mut g = head(rule, 2 * 3 + 2, Accel::ALL);
            g.io.log.clear();
            // 32 pixels wide at 4 bytes: columns 80 to 207 as bytes, from row 300 down to row 20
            assert!(g.copy(Point { x: 20, y: 300 }, Rect::new(20, 20, 52, 60)));
            assert_eq!(
                mte_stores(&g),
                [
                    (mte::bytemask::OFFSET, 0xffff_ffff),
                    (mte::src_ystep::OFFSET, 1),
                    (mte::dst_ystep::OFFSET, 1),
                    (mte::mode::OFFSET, 0x800),
                    (mte::src0::OFFSET, 80 << 16 | 300),
                    (mte::src1::OFFSET, 207 << 16 | 339),
                    (mte::dst0::OFFSET, 80 << 16 | 20),
                    (mte::dst1::OFFSET, 207 << 16 | 59),
                ],
                "{rule:?}"
            );
            assert_eq!(g.io.log.last().unwrap().0, mte::dst1::OFFSET | GO as u64);
            assert!(g.io.log.iter().all(|w| w.0 < 0x2000 || w.0 >= 0x3000), "the pipeline's draw mode and source are untouched");
        }
    }

    #[test]
    fn a_copy_between_different_columns_stays_on_the_pixel_pipeline() {
        let mut g = head(Rule::Reversed, 2 * 3 + 2, Accel::ALL);
        g.io.log.clear();
        assert!(g.copy(Point { x: 21, y: 300 }, Rect::new(20, 20, 52, 60)));
        assert!(mte_stores(&g).is_empty());
        assert_eq!(written(&g, re::xfer_src_addr::OFFSET), [21 << 16 | 300]);
    }

    #[test]
    fn a_fill_and_a_copy_each_put_the_transfer_engines_mode_back_only_when_it_differs() {
        let mut g = head(Rule::Reversed, 2 * 3 + 2, Accel::ALL);
        g.fill(Rect::new(0, 0, 8, 8), 1);
        g.io.log.clear();
        g.copy(Point { x: 0, y: 64 }, Rect::new(0, 0, 8, 8));
        g.fill(Rect::new(0, 0, 8, 8), 1);
        g.copy(Point { x: 0, y: 64 }, Rect::new(0, 0, 8, 8));
        let modes: Vec<u64> = mte_stores(&g).iter().filter(|w| w.0 == mte::mode::OFFSET).map(|w| w.1).collect();
        assert_eq!(modes, [0x800, 2 << 8, 0x800]);
    }

    #[test]
    fn the_transfer_engine_is_flushed_once_before_a_wait_for_idle_and_never_when_it_has_no_work() {
        let mut g = head(Rule::Reversed, 2 * 3, Accel::ALL);
        g.fill(Rect::new(0, 0, 8, 8), 1);
        g.io.log.clear();
        g.bus_reset();
        let pix = vec![9u8; 1024 * 768];
        let m = unsafe { Mirror::new(pix.as_ptr(), 1024, 1024, 768, 1) };
        g.push(&m, Rect::new(0, 0, 64, 1));
        assert_eq!(mte_stores(&g), [(mte::flush::OFFSET, 0)]);
        assert_eq!(g.bus(), (9, 1));
        // idle again, so the next push waits for nothing and flushes nothing
        g.io.log.clear();
        g.push(&m, Rect::new(0, 1, 64, 2));
        assert!(mte_stores(&g).is_empty());
        // the pixel pipeline's work needs no flush
        let mut p = head(Rule::Reversed, 2 * 3, PIPE);
        p.fill(Rect::new(0, 0, 8, 8), 1);
        p.io.log.clear();
        p.push(&m, Rect::new(0, 0, 64, 1));
        assert!(mte_stores(&p).is_empty());
    }

    #[test]
    fn a_gl_triangle_stores_at_the_shipped_widths_after_one_draw_mode_and_depth_function_and_counts() {
        use crate::tri::{Shading, Vertex, ZMode};
        let c = [255.0, 0.0, 0.0, 255.0];
        let t = [Vertex { x: 4.0, y: 4.0, z: 0.5, rgba: c }, Vertex { x: 20.0, y: 4.0, z: 0.5, rgba: c }, Vertex { x: 4.0, y: 20.0, z: 0.5, rgba: c }];
        for rule in [Rule::Reversed, Rule::PassThrough] {
            let mut g = head(rule, 2 * 3 + 2, Accel::ALL);
            g.io.log.clear();
            assert!(g.gl_triangle(&t, Shading::Flat(c), ZMode::Write, 1));
            assert!(g.gl_triangle(&t, Shading::Flat(c), ZMode::Write, 1));
            assert_eq!(g.triangles(), 2);
            let log = core::mem::take(&mut g.io.log);
            g.bus_reset();
            assert_eq!(g.triangles(), 0, "the stats reset zeroes the triangle count with the bus counts");
            g.io.log = log;
            // the vertex pairs, Zs and the depth slopes are doublewords; everything else a word
            for w in &g.io.log {
                let wide = [0x2080, 0x2088, 0x2090, 0x21c8, 0x21d0, 0x21d8].contains(&(w.0 & !(GO as u64)));
                assert_eq!(w.1, if wide { 8 } else { 4 }, "{:x?}", w);
            }
            // DrawMode and Depth.func once for both triangles; the colour commits through its alias each time
            assert_eq!(written(&g, re::drawmode::OFFSET), [0x0040_0078 | 0x6]);
            assert_eq!(written(&g, re::depth_func::OFFSET), [0x0200_0000 | 0xff_ffff]);
            assert_eq!(g.io.log.iter().filter(|w| w.0 == re::fg_color::OFFSET | GO as u64).count(), 2);
            // the vertices carry the 4096 bias, so each draw runs under WinOffset -4096 and 2D gets zero back after it
            for off in [re::winoffset_src::OFFSET, re::winoffset_dst::OFFSET] {
                assert_eq!(written(&g, off), [0xf000_f000, 0, 0xf000_f000, 0]);
            }
            let at = |off: u64| g.io.log.iter().position(|w| w.0 & !(GO as u64) == off).unwrap();
            assert!(at(re::winoffset_dst::OFFSET) < at(re::primitive::OFFSET));
            assert_eq!(g.io.log.last().unwrap().0, re::winoffset_dst::OFFSET);
        }
        // a 16-bit mode and no acceleration are left to the CPU path
        let mut g = head(Rule::Reversed, 2 * 3 + 1, Accel::ALL);
        assert!(!g.gl_triangle(&t, Shading::Smooth, ZMode::Write, 1));
        let mut g = head(Rule::Reversed, 2 * 3 + 2, Accel::NONE);
        assert!(!g.gl_triangle(&t, Shading::Smooth, ZMode::Write, 1));
        assert_eq!(g.triangles(), 0);
    }

    fn z_tri(func: u32, write: bool) -> GlTri {
        let c = [255.0, 0.0, 0.0, 255.0];
        GlTri { xyz: [[4.0, 4.0, 0.5], [20.0, 4.0, 0.5], [4.0, 20.0, 0.5]], rgba: [c; 3], smooth: false, depth: true, depth_func: func, depth_write: write, tex: None }
    }

    #[test]
    fn each_depth_function_is_stored_once_per_change_and_the_write_mask_is_the_draw_mode() {
        let mut g = head(Rule::PassThrough, 2 * 3 + 2, Accel::ALL).with_depth(1000);
        g.io.log.clear();
        // NEVER to ALWAYS in turn, each one stored before its triangle, a repeat not stored again
        for f in 0..8 {
            assert!(Chip::gl_triangle(&mut g, &z_tri(f, true)));
        }
        assert!(Chip::gl_triangle(&mut g, &z_tri(7, true)));
        let want: Vec<u64> = (0..8).map(|f| (f << 25 | 0xff_ffff) as u64).collect();
        assert_eq!(written(&g, re::depth_func::OFFSET), want);
        // test and write, then test only, then back: DrawMode follows the mask and is stored on a change only
        g.io.log.clear();
        for write in [false, false, true] {
            assert!(Chip::gl_triangle(&mut g, &z_tri(7, write)));
        }
        assert_eq!(written(&g, re::drawmode::OFFSET), [0x0040_007c, 0x0040_007e]);
        assert!(written(&g, re::depth_func::OFFSET).is_empty(), "the function did not change");
        // a triangle with the test off stores no depth function and clears both depth bits
        g.io.log.clear();
        let mut off = z_tri(3, true);
        off.depth = false;
        assert!(Chip::gl_triangle(&mut g, &off));
        assert!(written(&g, re::depth_func::OFFSET).is_empty());
        assert_eq!(written(&g, re::drawmode::OFFSET), [0x0040_0078]);
    }

    #[test]
    fn the_engine_depth_clear_puts_back_the_function_the_last_triangle_used() {
        let mut g = head(Rule::PassThrough, 2 * 3 + 2, Accel::ALL).with_depth(1000);
        assert!(Chip::gl_triangle(&mut g, &z_tri(6, true)));
        g.io.log.clear();
        g.gl_clear_depth(Rect::new(0, 0, 64, 64), 0xff_ffff);
        // ALWAYS for the rectangle, then GEQUAL again
        assert_eq!(written(&g, re::depth_func::OFFSET), [0x0e00_0000 | 6 << 25 | 0xff_ffff, 6 << 25 | 0xff_ffff]);
        // and a triangle of the same function needs no new store
        g.io.log.clear();
        assert!(Chip::gl_triangle(&mut g, &z_tri(6, true)));
        assert!(written(&g, re::depth_func::OFFSET).is_empty());
    }

    #[test]
    fn a_sliver_among_good_triangles_is_a_success_that_sends_nothing_and_is_not_counted() {
        let c = [255.0, 0.0, 0.0, 255.0];
        let tri = |a: [f32; 2], b: [f32; 2], d: [f32; 2]| GlTri { xyz: [[a[0], a[1], 0.5], [b[0], b[1], 0.5], [d[0], d[1], 0.5]], rgba: [c; 3], smooth: false, depth: false, depth_func: 1, depth_write: true, tex: None };
        let good = tri([4.0, 4.0], [20.0, 4.0], [4.0, 20.0]);
        // 0.004 off the line, under half a 64th of a pixel
        let sliver = tri([0.0, 0.0], [100.0, 0.004], [200.0, 0.0]);
        let mut g = head(Rule::PassThrough, 2 * 3 + 2, Accel::ALL);
        assert!(Chip::gl_triangle(&mut g, &good));
        g.io.log.clear();
        assert!(Chip::gl_triangle(&mut g, &sliver), "a triangle with no pixels must not refuse the frame");
        assert!(g.io.log.is_empty());
        assert!(Chip::gl_triangle(&mut g, &good));
        assert_eq!(g.triangles(), 2);
    }

    #[test]
    fn the_depth_clear_stores_pairs_of_pixels_into_the_depth_tiles_and_only_the_rectangle() {
        // 1280 x 1024 at 32 bits: 80 colour tiles, then the depth tiles in a grid 10 across
        let m = gbe::mode::mode(3 * 3 + 2);
        let colour = m.tile_count() as usize;
        let pool = Pool(vec![0; (colour + 80) * TILE_BYTES as usize], Vec::new());
        let mut g = Gdi::new(Fake { rule: Rule::Reversed, log: Vec::new(), status: 1 << 28 }, pool, Rule::Reversed, m, Accel::ALL).with_depth(colour as u32).with_cpu_depth_clear().with_mirror(MirrorMem { va: core::ptr::null_mut(), phys: 0 });
        assert!(g.gl_ready());
        // the rectangle crosses a tile column (x = 128) and a tile row (y = 128); an odd edge widens to the pair
        g.bus_reset();
        g.gl_clear_depth(Rect::new(126, 127, 131, 129), 0xab_cdef);
        assert_eq!(g.bus().0, 6, "three pairs a row, two rows, each a counted store");
        let at = |tile: usize, x: usize, y: usize| (colour + tile) * TILE_BYTES as usize + (y * 128 + x) * 4;
        let mem = &g.mem.0;
        // stencil 0 in the top byte, the depth below it, big-endian by byte address
        assert_eq!(mem[at(0, 126, 127)..][..8], [0, 0xab, 0xcd, 0xef, 0, 0xab, 0xcd, 0xef]);
        assert_eq!(mem[at(1, 0, 127)..][..4], [0, 0xab, 0xcd, 0xef]);
        assert_eq!(mem[at(10, 127, 0)..][..4], [0, 0xab, 0xcd, 0xef]);
        assert_eq!(mem[at(11, 3, 0)..][..4], [0, 0xab, 0xcd, 0xef], "x = 130 is the last inside; 131 is its pair");
        assert_eq!(mem[at(11, 4, 0)..][..4], [0, 0, 0, 0]);
        assert_eq!(mem[at(11, 2, 1)..][..4], [0, 0, 0, 0], "row 129 is outside");
        assert_eq!(mem[at(0, 124, 127)..][..4], [0, 0, 0, 0]);
        // no depth tiles, no clear; and below 32 bits the chip says it draws no triangles
        let pool = Pool(vec![0; colour * TILE_BYTES as usize], Vec::new());
        let mut none = Gdi::new(Fake { rule: Rule::Reversed, log: Vec::new(), status: 1 << 28 }, pool, Rule::Reversed, m, Accel::ALL);
        assert!(!none.gl_ready());
        none.gl_clear_depth(Rect::new(0, 0, 8, 8), 0);
        assert!(none.mem.0.iter().all(|&b| b == 0));
        assert!(!head(Rule::Reversed, 2 * 3 + 1, Accel::ALL).with_depth(1).gl_ready());
    }

    #[test]
    fn the_engine_depth_clear_draws_a_rectangle_with_always_and_puts_the_state_back() {
        let m = gbe::mode::mode(3 * 3 + 2);
        let pool = Pool(vec![0; (m.tile_count() as usize + 80) * TILE_BYTES as usize], Vec::new());
        let mut g = Gdi::new(Fake { rule: Rule::PassThrough, log: Vec::new(), status: 1 << 28 }, pool, Rule::PassThrough, m, Accel::ALL).with_depth(m.tile_count());
        let before = g.draw;
        g.io.log.clear();
        g.gl_clear_depth(Rect::new(100, 100, 356, 292), 0xff_ffff);
        let log: Vec<(u64, u8, u64)> = g.io.log.clone();
        // the corners carry the 4096 bias as the triangles' vertices do, and the far corner is sent as given
        let want = [
            (0x2050u64, 4u8, 0xf000_f000u64),
            (0x2058, 4, 0xf000_f000),
            (0x21c0, 4, 0x0e00_0000u64 | 1 << 25 | 0xff_ffff),
            (0x2018, 4, 0x0040_0006),
            (0x2060, 4, 0x0302_0000),
            (0x2080, 4, (100 + 0x21000) << 6),
            (0x2084, 4, (100 + 0x21000) << 6),
            (0x2088, 4, (356 + 0x21000) << 6),
            (0x208c, 4, (292 + 0x21000) << 6),
            (0x21d0, 8, 0),
            (0x21d8, 8, 0),
            // 1.0 rounds to 2^30 in single precision and the register is that times 64: 2^36, which the engine clamps
            (0x29c8, 8, 1 << 36),
            (0x2018, 4, before as u64),
            (0x21c0, 4, 1 << 25 | 0xff_ffff),
            (0x2050, 4, 0),
            (0x2058, 4, 0),
        ];
        // the rectangle commits through Zs's start alias, +0x29c8
        assert_eq!(log.iter().map(|w| (w.0, w.1, w.2)).collect::<Vec<_>>(), want);
        // no CPU stores into the tiles
        assert!(g.mem.0.iter().all(|&b| b == 0));
    }

    #[test]
    fn a_window_away_from_the_screen_origin_is_placed_by_winoffset_and_its_vertices_stay_window_relative() {
        use crate::tri::{Shading, Vertex, ZMode};
        let c = [255.0, 0.0, 0.0, 255.0];
        // screen (260, 140), (276, 140), (260, 156) in a window whose top left is at (256, 128)
        let t = [Vertex { x: 260.0, y: 140.0, z: 0.5, rgba: c }, Vertex { x: 276.0, y: 140.0, z: 0.5, rgba: c }, Vertex { x: 260.0, y: 156.0, z: 0.5, rgba: c }];
        let mut g = head(Rule::PassThrough, 2 * 3 + 2, Accel::ALL).with_depth(1000);
        g.gl_window(Point { x: 256, y: 128 });
        g.io.log.clear();
        assert!(g.gl_triangle(&t, Shading::Flat(c), ZMode::Off, 1));
        for off in [re::winoffset_src::OFFSET, re::winoffset_dst::OFFSET] {
            assert_eq!(written(&g, off), [0xf100_f080, 0]);
        }
        let bias = re::VTX_TRI_BASE as u64;
        assert_eq!(written(&g, 0x2080), [(bias + 4 * 64) << 32 | (bias + 12 * 64)]);
        // the clear takes the same origin: window pixels (100, 100) to (356, 292)
        g.io.log.clear();
        g.gl_clear_depth(Rect::new(356, 228, 612, 420), 0);
        for off in [re::winoffset_src::OFFSET, re::winoffset_dst::OFFSET] {
            assert_eq!(written(&g, off), [0xf100_f080, 0]);
        }
        assert_eq!(written(&g, 0x2080), [(100 + 0x21000) << 6]);
        assert_eq!(written(&g, 0x208c), [(292 + 0x21000) << 6]);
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
        let mut g = head(Rule::Reversed, 2 * 3, PIPE);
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

    #[test]
    fn the_idle_wait_reads_the_status_word_in_place_under_either_rule() {
        for rule in [Rule::Reversed, Rule::PassThrough] {
            let mut g = head(rule, 2 * 3, PIPE);
            g.fill(Rect::new(0, 0, 8, 8), 1);
            let pix = vec![9u8; 1024 * 768];
            let m = unsafe { Mirror::new(pix.as_ptr(), 1024, 1024, 768, 1) };
            g.push(&m, Rect::new(0, 0, 8, 1));
            assert!(!g.busy, "{rule:?}");
        }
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
            fn load(&mut self, off: usize, bytes: usize) -> u64 {
                let mut le = [0u8; 8];
                le[..bytes].copy_from_slice(&self.0[off..off + bytes]);
                u64::from_le_bytes(le)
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
            rig_with(rule, bits, PIPE)
        }

        fn rig_with(rule: Rule, bits: usize, accel: Accel) -> Rig {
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
            let g = Gdi::new(Bus(rule, log.clone()), pool, rule, m, accel).with_mirror(mem);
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

        #[test]
        fn a_span_fill_by_the_transfer_engine_gives_it_the_same_colour_word_and_the_rectangle_in_bytes() {
            let mut r = rig_with(Rule::Reversed, 32, Accel::ALL);
            let win = Rect::new(100, 50, 200, 150);
            assert_eq!(r.stream(win, 32, &[wire::SPAN_FILL, 10 | 20 << 16, 30 | 8 << 16, 0xff00_0000 | 0x44 << 16 | 0x88 << 8 | 0xcc]), Ok(1));
            let ev = r.events();
            assert_eq!(regs(&ev, mte::fg::OFFSET), [0xcc88_4400]);
            assert_eq!(regs(&ev, mte::dst0::OFFSET), [(110 * 4) << 16 | 70]);
            assert_eq!(ev.last(), Some(&Ev::Reg(mte::dst1::OFFSET | GO as u64, ((140 * 4 - 1) << 16 | 77) as u64)), "the end commits last");
            assert!(regs(&ev, re::vertex_x::OFFSET).is_empty());
            assert_eq!((r.plat.stats.hw_fills, r.plat.stats.pushes), (1, 0));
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

        /// A triangle op for the window's coordinates (row 0 at the bottom), flat red.
        fn tri_op(v: [(f32, f32); 3]) -> Vec<u32> {
            let mut w = vec![wire::ENG_TRI, 0];
            for (x, y) in v {
                w.extend([x, y, 0.5, 1.0, 0.0, 0.0, 1.0].map(f32::to_bits));
            }
            w
        }

        /// A rig whose tiles already hold what the engine drew: a pattern of nonzero bytes, as the display reads it.
        fn drawn_rig() -> Rig {
            let mut r = rig(Rule::Reversed, 32);
            for (i, b) in r.plat.chip.mem.0.iter_mut().enumerate() {
                *b = 1 + (i % 251) as u8;
            }
            r
        }

        const FRAME_WIN: Rect = Rect { left: 100, top: 50, right: 356, bottom: 242 };
        // window (10,10), (200,10), (10,150): screen (109.5,231.5), (299.5,231.5), (109.5,91.5)
        const BIG: [(f32, f32); 3] = [(10.0, 10.0), (200.0, 10.0), (10.0, 150.0)];

        #[test]
        fn an_engine_frame_is_read_back_into_the_mirror_where_the_triangle_drew() {
            let mut r = drawn_rig();
            assert_eq!(r.stream(FRAME_WIN, 32, &tri_op(BIG)), Ok(1));
            // every pixel of the triangle's box shows what the engine put in the tiles, and nothing else moved
            for (x, y) in [(150, 200), (120, 100), (290, 230), (109, 91), (299, 231)] {
                assert_eq!(r.mirror_px(x, y), &r.shown(Rule::Reversed, x, y)[..], "at {x},{y}");
                assert_ne!(r.mirror_px(x, y), &[0; 4][..], "at {x},{y}");
            }
            for (x, y) in [(0, 0), (50, 200), (600, 500), (1023, 767), (150, 60), (330, 200)] {
                assert_eq!(r.mirror_px(x, y), &[0; 4][..], "outside the box at {x},{y}");
            }
        }

        #[test]
        fn a_push_over_an_engine_frame_leaves_the_screen_as_the_engine_drew_it() {
            let mut r = drawn_rig();
            assert_eq!(r.stream(FRAME_WIN, 32, &tri_op(BIG)), Ok(1));
            let before = r.plat.chip.mem.0.clone();
            // 8 by 8 pixels is under the transfer's minimum, so the CPU stores the mirror's pixels over the triangle
            let p = &mut r.plat;
            p.chip.push(&p.mirror, Rect::new(140, 190, 148, 198));
            assert_eq!(r.plat.chip.mem.0, before);
        }

        #[test]
        fn a_triangle_with_no_area_draws_nothing_and_the_mirror_is_not_read_back() {
            let mut r = drawn_rig();
            assert_eq!(r.stream(FRAME_WIN, 32, &tri_op([(10.0, 10.0), (20.0, 10.0), (30.0, 10.0)])), Ok(1));
            assert!(r.pix.iter().all(|&b| b == 0));
        }

        #[test]
        fn the_chip_takes_engine_frames_only_with_a_mirror_it_can_keep_current() {
            let r = rig(Rule::Reversed, 32);
            let mut g = r.plat.chip.with_depth(1);
            assert!(g.gl_ready());
            g.mirror = None;
            assert!(!g.gl_ready(), "no mirror memory: the platform's own would go stale");
            // under the pass-through rule the platform keeps its own mirror, which the chip cannot reach
            let mut g = rig(Rule::PassThrough, 32).plat.chip.with_depth(1);
            assert!(!g.gl_ready());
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

    /// A head over 1280 by 1024 at 32 bits with the depth tiles and a texture area after the colour tiles, as the miniport lays them out.
    const TEX_AT: u32 = 0x0200_0000;

    fn tex_head(rule: Rule) -> Gdi<Fake, Pool> {
        let m = gbe::mode::mode(3 * 3 + 2);
        let colour = m.tile_count();
        let pool = Pool(vec![0; (colour + 80 + TEX_POOL_TILES) as usize * TILE_BYTES as usize], Vec::new());
        Gdi::new(Fake { rule, log: Vec::new(), status: 1 << 28 }, pool, rule, m, Accel::ALL).with_depth(colour).with_textures(TEX_AT, colour + 80, TEX_POOL_TILES)
    }

    fn params() -> GlTexParams {
        GlTexParams { min_linear: true, mag_linear: true, repeat_s: true, repeat_t: false, func: GlTexFunc::Modulate }
    }

    /// Defines texture `id` of `w` by `h` and fills it with `px(x, y)`.
    fn texture(g: &mut Gdi<Fake, Pool>, id: u32, w: u32, h: u32, px: impl Fn(u32, u32) -> u32) {
        assert!(g.gl_tex_define(id, w, h));
        for y in 0..h {
            let row: Vec<u32> = (0..w).map(|x| px(x, y)).collect();
            assert!(g.gl_tex_row(id, y, &row));
        }
    }

    #[test]
    fn a_head_draws_textures_only_with_the_depth_tiles_the_texture_area_and_32_bit_pixels() {
        assert!(tex_head(Rule::Reversed).gl_textures());
        let m = gbe::mode::mode(3 * 3 + 2);
        let plain = Gdi::new(Fake { rule: Rule::Reversed, log: Vec::new(), status: 1 << 28 }, Pool(vec![0; 4], Vec::new()), Rule::Reversed, m, Accel::ALL).with_depth(m.tile_count());
        assert!(!plain.gl_textures(), "no texture area");
        let small = tex_head(Rule::Reversed).with_textures(TEX_AT, 1, TEX_POOL_TILES - 1);
        assert!(!small.gl_textures(), "an area under the budget the ICD keeps to");
        assert!(!head(Rule::Reversed, 2 * 3 + 1, Accel::ALL).with_depth(1).with_textures(TEX_AT, 2, TEX_POOL_TILES).gl_textures());
    }

    #[test]
    fn a_texel_is_stored_big_endian_at_its_subtiled_place_in_the_textures_own_tile_under_each_rule() {
        for rule in [Rule::Reversed, Rule::PassThrough] {
            let mut g = tex_head(rule);
            let first = g.tex_first as usize;
            // an 8 by 8 texture first, so the 256 by 256 one starts at the second texture tile
            texture(&mut g, 1, 8, 8, |_, _| 0);
            let px = |x: u32, y: u32| (x as u8 as u32) | (y as u8 as u32) << 8 | 0x40 << 16 | 0x80 << 24;
            texture(&mut g, 2, 256, 256, px);
            let shown = display(rule, &g.mem.0);
            let l = Layout::new(Kind::Rgba8, 256, 256).unwrap();
            for (x, y) in [(0, 0), (1, 0), (0, 1), (127, 0), (128, 0), (130, 129), (255, 255), (77, 200)] {
                let (j, off) = l.locate(x, y);
                let at = (first + 1 + j as usize) * TILE_BYTES as usize + off as usize;
                // red, green, blue, alpha in byte order
                assert_eq!(shown[at..at + 4], [x as u8, y as u8, 0x40, 0x80], "{rule:?} ({x}, {y})");
            }
            // the 8 by 8 texture's tile is untouched by the other's rows
            assert!(shown[first * TILE_BYTES as usize..][..TILE_BYTES as usize].iter().all(|&b| b == 0));
        }
    }

    #[test]
    fn a_row_goes_in_doublewords_of_two_texels_and_a_one_texel_row_pads_the_second() {
        let mut g = tex_head(Rule::Reversed);
        let before = g.bus().0;
        texture(&mut g, 1, 8, 8, |_, _| 0xffff_ffff);
        assert_eq!(g.bus().0 - before, 8 * 4, "four doublewords a row");
        texture(&mut g, 2, 1, 8, |_, y| y + 1);
        let l = Layout::new(Kind::Rgba8, 1, 8).unwrap();
        let (j, off) = l.locate(0, 3);
        let at = (g.tex_first + 1 + j) as usize * TILE_BYTES as usize + off as usize;
        assert_eq!(g.mem.0[at..at + 8], [4, 0, 0, 0, 0, 0, 0, 0]);
    }

    #[test]
    fn a_bind_loads_the_texture_table_the_mode_and_the_format_and_a_repeat_bind_stores_nothing() {
        let mut g = tex_head(Rule::PassThrough);
        texture(&mut g, 1, 8, 8, |_, _| 0);
        texture(&mut g, 7, 256, 128, |_, _| 0);
        g.io.log.clear();
        assert!(g.gl_tex_bind(7, &params()));
        // 256 by 128 at 32 bits is two tiles across at slot 2: entries 80 and 81, in the texture area after the first texture's tile
        let base = TEX_AT + (g.tex_first + 1) * TILE_BYTES;
        let tiles = [(base >> 16) | 0x8000, ((base + 0x10000) >> 16) | 0x8000];
        let table: Vec<_> = g.io.log.iter().filter(|w| w.0 >= 0x1600 && w.0 < 0x1700).collect();
        assert_eq!(table.len(), 28);
        assert_eq!(table[20].2, (tiles[0] as u64) << 48 | (tiles[1] as u64) << 32);
        assert_eq!(table.iter().filter(|w| w.2 != 0).count(), 1);
        assert_eq!(written(&g, 0x4008), [0], "the zero store after a table load");
        // type 2, depth 2, mapLevel 2, maxLevel 8, min and mag linear, repeat s, clamp t, modulate
        assert_eq!(written(&g, re::tex_mode::OFFSET), [1 << 24 | 2 << 20 | 2 << 18 | 2 << 14 | 8 << 10 | 1 << 7 | 1 << 6 | 1 << 4 | 2 << 2]);
        assert_eq!(written(&g, re::tex_format::OFFSET), [2 << 44 | 3 << 40 | 8 << 36 | 7 << 32 | 0xfff << 16 | 0x7ff]);
        // the same bind again is free; another filter rewrites the mode and not the table
        g.io.log.clear();
        assert!(g.gl_tex_bind(7, &params()));
        assert!(g.io.log.is_empty());
        assert!(g.gl_tex_bind(7, &GlTexParams { min_linear: false, func: GlTexFunc::Replace, ..params() }));
        assert_eq!(g.io.log.len(), 2);
        assert_eq!(written(&g, re::tex_mode::OFFSET).len(), 1);
        // another texture loads its own table
        g.io.log.clear();
        assert!(g.gl_tex_bind(1, &params()));
        assert_eq!(g.io.log.iter().filter(|w| w.0 >= 0x1600 && w.0 < 0x1700).count(), 28);
    }

    #[test]
    fn a_textured_triangle_needs_a_bound_texture_sets_the_texture_bit_and_commits_through_qs_and_an_untextured_one_clears_the_bit() {
        let c = [255.0, 255.0, 255.0, 255.0];
        let tri = |tex| GlTri { xyz: [[4.0, 4.0, 0.5], [20.0, 4.0, 0.5], [4.0, 20.0, 0.5]], rgba: [c; 3], smooth: false, depth: false, depth_func: 1, depth_write: true, tex };
        let st = Some([[0.0, 0.0, 1.0], [1.0, 0.0, 1.0], [0.0, 1.0, 1.0]]);
        let mut g = tex_head(Rule::Reversed);
        assert!(!Chip::gl_triangle(&mut g, &tri(st)), "no texture is bound");
        assert_eq!(g.triangles(), 0);
        texture(&mut g, 3, 64, 64, |_, _| 0);
        assert!(g.gl_tex_bind(3, &params()));
        g.io.log.clear();
        assert!(Chip::gl_triangle(&mut g, &tri(st)));
        assert_eq!(written(&g, re::drawmode::OFFSET), [0x0040_8078]);
        let last = g.io.log.iter().rposition(|w| w.0 == 0x2930).unwrap();
        assert_eq!(last, g.io.log.len() - 3, "Qs commits, then the window offsets are put back");
        assert_eq!(g.io.log[last].1, 4);
        // an untextured triangle puts DrawMode back without the texture bit and commits through the colour
        g.io.log.clear();
        assert!(Chip::gl_triangle(&mut g, &tri(None)));
        assert_eq!(written(&g, re::drawmode::OFFSET), [0x0040_0078]);
        assert!(g.io.log.iter().all(|w| w.0 != 0x2930));
        assert_eq!(g.triangles(), 2);
    }

    #[test]
    fn the_texture_area_the_slots_and_the_sizes_the_table_covers_bound_what_a_frame_can_define() {
        let mut g = tex_head(Rule::Reversed);
        // 512 by 512 is 16 tiles: two fit in the area of 32 and a third does not
        assert!(g.gl_tex_define(1, 512, 512));
        assert!(g.gl_tex_define(2, 512, 512));
        assert!(!g.gl_tex_define(3, 8, 8), "the area is full");
        // a reset frees it, and the old ids with it
        g.gl_tex_reset();
        assert!(!g.gl_tex_bind(1, &params()));
        assert!(g.gl_tex_define(3, 8, 8));
        assert!(!g.gl_tex_define(4, 4, 4), "under 8 texels has no placement");
        assert!(!g.gl_tex_define(4, 24, 8), "not a power of two");
        assert!(!g.gl_tex_define(4, 2048, 8), "past 1024");
        // as many one-tile textures as there are tiles, then no slot or tile is left
        g.gl_tex_reset();
        for id in 0..TEX_POOL_TILES {
            assert!(g.gl_tex_define(id, 16, 16), "{id}");
        }
        assert!(!g.gl_tex_define(99, 16, 16));
        // redefining an id leaves its old place unreachable, not both bound
        g.gl_tex_reset();
        assert!(g.gl_tex_define(5, 8, 8) && g.gl_tex_define(5, 16, 16));
        assert_eq!(g.tex.iter().flatten().filter(|t| t.id == 5).count(), 1);
        assert!(g.gl_tex_bind(5, &params()));
        assert_eq!(g.tex[g.tex_bound.unwrap().0].unwrap().layout.w, 16);
    }

    #[test]
    fn a_row_for_a_texture_the_head_does_not_hold_the_wrong_width_or_past_the_last_row_is_refused() {
        let mut g = tex_head(Rule::Reversed);
        assert!(!g.gl_tex_row(1, 0, &[0; 8]));
        assert!(g.gl_tex_define(1, 8, 8));
        assert!(!g.gl_tex_row(1, 0, &[0; 7]));
        assert!(!g.gl_tex_row(1, 0, &[0; 16]));
        assert!(!g.gl_tex_row(1, 8, &[0; 8]));
        assert!(g.gl_tex_row(1, 7, &[0; 8]));
        assert!(!g.gl_tex_bind(2, &params()));
    }

    #[test]
    fn a_reset_lets_the_engine_go_idle_before_the_next_frames_texels_overwrite_the_last() {
        let mut g = tex_head(Rule::Reversed);
        texture(&mut g, 1, 8, 8, |_, _| 0);
        assert!(g.gl_tex_bind(1, &params()));
        let c = [255.0, 255.0, 255.0, 255.0];
        let t = GlTri { xyz: [[4.0, 4.0, 0.5], [20.0, 4.0, 0.5], [4.0, 20.0, 0.5]], rgba: [c; 3], smooth: false, depth: false, depth_func: 1, depth_write: true, tex: Some([[0.0, 0.0, 1.0]; 3]) };
        assert!(Chip::gl_triangle(&mut g, &t));
        g.bus_reset();
        g.gl_tex_reset();
        assert!(g.bus().1 > 0, "the status word is read");
    }

    fn plain_tri() -> GlTri {
        let c = [255.0, 255.0, 255.0, 255.0];
        GlTri { xyz: [[4.0, 4.0, 0.5], [20.0, 4.0, 0.5], [4.0, 20.0, 0.5]], rgba: [c; 3], smooth: false, depth: false, depth_func: 1, depth_write: true, tex: None }
    }

    #[test]
    fn blending_stores_blend_func_once_per_change_and_sets_the_draw_mode_bit_for_the_triangles_it_covers() {
        let mut g = tex_head(Rule::Reversed);
        let (src, dst) = (crate::blend::gl::SRC_ALPHA, crate::blend::gl::ONE_MINUS_SRC_ALPHA);
        assert!(Chip::gl_triangle(&mut g, &plain_tri()));
        assert!(g.io.log.iter().all(|w| w.0 != re::blend_func::OFFSET));
        g.io.log.clear();
        assert!(g.gl_blend(true, src, dst));
        for _ in 0..2 {
            assert!(Chip::gl_triangle(&mut g, &plain_tri()));
        }
        assert_eq!(written(&g, re::blend_func::OFFSET), [0x45]);
        assert_eq!(written(&g, re::drawmode::OFFSET).len(), 1);
        assert_eq!(written(&g, re::drawmode::OFFSET)[0] & 1 << 10, 1 << 10);
        // off again: the bit goes and the word is not stored again
        g.io.log.clear();
        assert!(g.gl_blend(false, 0, 0));
        assert!(Chip::gl_triangle(&mut g, &plain_tri()));
        assert_eq!(written(&g, re::drawmode::OFFSET)[0] & 1 << 10, 0);
        assert!(written(&g, re::blend_func::OFFSET).is_empty());
    }

    #[test]
    fn a_factor_the_head_has_no_word_for_is_refused_and_the_screens_missing_alpha_rewrites_dst_alpha() {
        let mut g = tex_head(Rule::Reversed);
        use crate::blend::gl::*;
        // SRC_COLOR is no source factor, DST_COLOR no destination factor, and the constant ones need a colour the stream lacks
        for (s, d) in [(SRC_COLOR, ZERO), (ONE, DST_COLOR), (ONE, SRC_ALPHA_SATURATE), (CONSTANT_COLOR, ZERO), (ONE, ONE_MINUS_CONSTANT_ALPHA), (0x1234, ONE)] {
            assert!(!g.gl_blend(true, s, d), "{s:#x} {d:#x}");
        }
        assert!(Chip::gl_triangle(&mut g, &plain_tri()));
        assert_eq!(g.blend, None, "a refused pair leaves blending off");
        // no destination alpha on the screen: DST_ALPHA reads as ONE, its complement and saturate as ZERO
        g.io.log.clear();
        assert!(g.gl_blend(true, SRC_ALPHA_SATURATE, ONE_MINUS_DST_ALPHA));
        assert!(Chip::gl_triangle(&mut g, &plain_tri()));
        assert_eq!(written(&g, re::blend_func::OFFSET), [0x00]);
        assert!(g.gl_blend(true, DST_ALPHA, DST_ALPHA));
        assert!(Chip::gl_triangle(&mut g, &plain_tri()));
        assert_eq!(written(&g, re::blend_func::OFFSET), [0x00, 0x11]);
    }

    #[test]
    fn a_blend_bind_stores_the_environment_colour_before_the_mode_and_only_then() {
        let mut g = tex_head(Rule::Reversed);
        texture(&mut g, 1, 8, 8, |_, _| 0);
        assert!(g.gl_tex_env(0xff7f_00ff));
        g.io.log.clear();
        assert!(g.gl_tex_bind(1, &GlTexParams { func: GlTexFunc::Blend, ..params() }));
        assert_eq!(written(&g, re::tex_envcolor::OFFSET), [0xff7f_00ff]);
        assert_eq!(written(&g, re::tex_mode::OFFSET)[0] & 3, 2);
        let at = |off: u64| g.io.log.iter().position(|w| w.0 == off).unwrap();
        assert!(at(re::tex_envcolor::OFFSET) < at(re::tex_mode::OFFSET));
        // a new colour is a new bind; a function that ignores the colour is not affected by it
        g.io.log.clear();
        assert!(g.gl_tex_env(0));
        assert!(g.gl_tex_bind(1, &GlTexParams { func: GlTexFunc::Blend, ..params() }));
        assert_eq!(written(&g, re::tex_envcolor::OFFSET), [0]);
        g.io.log.clear();
        assert!(g.gl_tex_bind(1, &GlTexParams { func: GlTexFunc::Modulate, ..params() }));
        assert!(written(&g, re::tex_envcolor::OFFSET).is_empty());
        assert!(g.gl_tex_env(0x1234_5678));
        assert!(g.gl_tex_bind(1, &GlTexParams { func: GlTexFunc::Modulate, ..params() }));
        assert_eq!(g.io.log.iter().filter(|w| w.0 == re::tex_mode::OFFSET).count(), 1, "the colour does not matter to MODULATE");
    }
}
