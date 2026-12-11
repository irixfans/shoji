//! The span raster back end: the CPU rasteriser's finished pixels as the rectangles and pixel runs a board draws, for a head
//! whose board can draw into the screen but cannot be read back (Newport). It is the CPU back end with a [`SpanStream`] as
//! its sink: primitives arrive as window-space triangles, lines and points, and what leaves is the stream. Transform,
//! lighting, depth and texturing stay on the CPU, as they did on the board's own OpenGL; the board only paints what the
//! CPU decided.
//!
//! A fragment only widens its row's dirty extent; the pixels are read from the colour buffer when the stream is flushed, so
//! a pixel drawn over is sent once, in its final colour, and recording is a min and a max per fragment.
//!
//! Wire form, little-endian words, coordinates window-relative with the origin at the top left:
//! `FILL`: `[1, x | y << 16, w | h << 16, rgba]`; `RUN`: `[2 | n << 8, x | y << 16, rgba * n]`.
//! A pixel is the colour buffer's word (red in the low byte). The display driver clips every op to the window, so a bad
//! stream cannot draw elsewhere.
use alloc::vec::Vec;

use crate::gl::Gl;
use crate::consts::*;
use crate::raster::{CpuRaster, DepthTest, Raster, Sink, TexUse, Win};

pub const FILL: u32 = 1;
pub const RUN: u32 = 2;
/// The engine ops (see `gdi-core`'s `glesc::wire`): a whole-window clear `[3, rgba, depth]` (depth `NO_DEPTH` for none) and a
/// triangle `[4, flags, 3 * (x, y, z, r, g, b, a)]`, the floats as bits, x and y in window pixels with row 0 at the bottom.
pub const ENG_CLEAR: u32 = 3;
pub const ENG_TRI: u32 = 4;
/// A clear of the depth alone over the whole window: `[5, depth]`.
pub const ENG_CLEAR_DEPTH: u32 = 5;
pub const NO_DEPTH: u32 = 0xffff_ffff;
pub const ENG_SMOOTH: u32 = 1;
pub const ENG_DEPTH: u32 = 2;
/// With `ENG_DEPTH`: the comparison (GL's function less `GL_NEVER`) in bits 4:2, and bit 5 when the depth is not written.
pub const ENG_DEPTH_FUNC_SHIFT: u32 = 2;
pub const ENG_DEPTH_READ_ONLY: u32 = 1 << 5;
/// The texture ops: `[6]` resets the head's textures, `[7, uid, w | h << 16]` defines one, `[8 | w << 8, uid, row, texels]`
/// is a row of it, `[9, uid, params]` binds it, and `[10, flags, 3 * (x, y, z, r, g, b, a, s, t, 1/w)]` is a triangle.
pub const ENG_TEX_RESET: u32 = 6;
pub const ENG_TEX_DEFINE: u32 = 7;
pub const ENG_TEX_ROW: u32 = 8;
pub const ENG_TEX_BIND: u32 = 9;
pub const ENG_TRI_TEX: u32 = 10;
/// `[11, rgba]` sets the colour a BLEND bind mixes in (red in 31:24); `[12, on, source, destination]` sets the blend state for
/// the triangles after it, GL's factor enumerants. A frame that leaves blending on ends with `[12, 0, 1, 0]`.
pub const ENG_TEX_ENV: u32 = 11;
pub const ENG_BLEND: u32 = 12;
/// `[9]`'s params: bits 0 and 1 linear minify and magnify, bits 2 and 3 repeat s and t, bits 5:4 the function (0 modulate,
/// 1 decal, 2 blend, 3 replace).
pub const TEX_MIN_LINEAR: u32 = 1;
pub const TEX_MAG_LINEAR: u32 = 2;
pub const TEX_REPEAT_S: u32 = 4;
pub const TEX_REPEAT_T: u32 = 8;
pub const TEX_FUNC_SHIFT: u32 = 4;
/// The head's tiles for a frame's textures, 128 by 128 texels each (`crime::gdi::TEX_POOL_TILES` is the same number).
pub const ENG_TEX_TILES: u32 = 32;
/// Smallest larger side the head places.
const ENG_TEX_MIN: u32 = 8;
/// The box before any triangle: nothing inside it.
const EMPTY_BOX: [f32; 4] = [f32::MAX, f32::MAX, f32::MIN, f32::MIN];
/// A flat stretch shorter than this stays inside the pixel run: a fill costs more stores than a few pixels do.
const MIN_FLAT: usize = 8;
/// A row with nothing written: `lo` above `hi`.
const CLEAN: [i32; 2] = [i32::MAX, i32::MIN];

/// What the stream held, for the ICD's counters.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct StreamStats {
    pub fills: u32,
    pub runs: u32,
    pub run_pixels: u32,
}

/// A rectangle waiting to grow by one more row of the same extent and colour: screen rows `y0..y1`.
#[derive(Clone, Copy)]
struct Rect {
    x0: i32,
    x1: i32,
    y0: i32,
    y1: i32,
    rgba: u32,
}

/// The CPU back end recording its writes as a span stream, once [`Gl::hw_enable`] turned that on.
pub type SpanRaster = CpuRaster<Option<SpanStream>>;

impl SpanRaster {
    pub fn spans(w: u32, h: u32) -> Self {
        CpuRaster::with_sink(w, h, None)
    }
}

impl Gl<SpanRaster> {
    pub fn new_spans(w: u32, h: u32, vendor: &'static str, renderer: &'static str) -> Self {
        Gl::with_raster(w, h, vendor, renderer, SpanRaster::spans(w, h))
    }

    /// Starts or stops recording the colour buffer's writes as a [`SpanStream`]. Turning it on drops nothing
    /// the screen already shows: the next frame's clear repaints the window.
    pub fn hw_enable(&mut self, on: bool) {
        let sink = &mut self.raster.sink;
        match (on, sink.is_some()) {
            (true, false) => *sink = Some(SpanStream::new(self.h)),
            (false, true) => *sink = None,
            _ => {}
        }
    }

    pub fn hw_enabled(&self) -> bool {
        self.raster.sink.is_some()
    }

    /// Lets the stream collect the ops of a triangle engine ([`Gl::hw_take_engine`]) beside the spans, or stops it.
    pub fn hw_engine(&mut self, on: bool) {
        if let Some(s) = &mut self.raster.sink {
            s.set_engine(on);
        }
    }

    /// Lets the engine ops carry textures, for a head that holds them; a frame with a textured triangle is the CPU's otherwise.
    pub fn hw_engine_textures(&mut self, on: bool) {
        if let Some(s) = &mut self.raster.sink {
            s.eng_tex_on = on;
        }
    }

    /// The frame's engine ops if the engine takes every primitive and the triangles lie in `visible` ([`visible_part`]), and
    /// the span ops are then dropped. Starts the next frame either way: call it once a frame, after [`Gl::hw_flush`].
    pub fn hw_take_engine(&mut self, visible: [i32; 4]) -> Option<Vec<u32>> {
        let ops = self.raster.sink.as_mut()?.end_frame(visible);
        ops
    }

    /// The first engine ops of `ops` that fit in `max` words (always at least one), removed from it.
    pub fn hw_split(ops: &mut Vec<u32>, max: usize) -> Vec<u32> {
        let mut n = 0;
        while n < ops.len() {
            let w = op_len(ops[n]);
            if n > 0 && n + w > max {
                break;
            }
            n += w;
        }
        let rest = ops.split_off(n);
        core::mem::replace(ops, rest)
    }

    /// Triangles in the engine ops of the frame being collected.
    pub fn hw_engine_triangles(&self) -> u32 {
        self.raster.sink.as_ref().map_or(0, |s| s.eng_tris)
    }

    /// Words waiting in the stream, not counting a row or rectangle still being collected.
    pub fn hw_pending(&self) -> usize {
        self.raster.sink.as_ref().map_or(0, |s| s.len())
    }

    /// Closes what is being collected; the next [`Gl::hw_take`] returns all of it.
    pub fn hw_flush(&mut self) {
        self.raster.flush();
    }

    /// The first ops of the stream that fit in `max` words, removed from it.
    pub fn hw_take(&mut self, max: usize) -> Vec<u32> {
        self.raster.sink.as_mut().map_or_else(Vec::new, |s| s.take(max))
    }

    pub fn hw_stats(&self) -> StreamStats {
        self.raster.sink.as_ref().map(|s| s.stats).unwrap_or_default()
    }
}

impl Sink for Option<SpanStream> {
    #[inline]
    fn pixel(&mut self, x: i32, y: i32) {
        if let Some(s) = self {
            s.pixel(x, y);
        }
    }

    #[inline]
    fn row(&mut self, x0: i32, x1: i32, y: i32) {
        if let Some(s) = self {
            s.row(x0, x1, y);
        }
    }

    fn cleared(&mut self, [x, y, w, h]: [i32; 4], rgba: u32) {
        if let Some(s) = self {
            s.fill(x, y, x + w, y + h, rgba);
        }
    }

    fn flush(&mut self, color: &[u32], w: usize) {
        if let Some(s) = self {
            s.flush(color, w);
        }
    }

    fn resize(&mut self, h: u32) {
        if let Some(s) = self {
            s.set_height(h);
        }
    }

    fn cleared_to(&mut self, whole: bool, color: Option<u32>, depth: Option<u32>) {
        if let Some(s) = self {
            s.eng_clear(whole, color, depth);
        }
    }

    #[inline]
    fn triangle(&mut self, engine: bool, v: [&Win; 3], flat: [f32; 4], smooth: bool, depth: Option<DepthTest>, tex: Option<TexUse>, blend: Option<[u32; 2]>) {
        if let Some(s) = self {
            s.eng_tri(engine, v, flat, smooth, depth, tex, blend);
        }
    }

    fn cpu_only(&mut self) {
        if let Some(s) = self {
            s.eng_ok = false;
        }
    }
}

pub struct SpanStream {
    h: i32,
    out: Vec<u32>,
    /// Per GL row, the columns `[lo, hi)` written since the last flush.
    dirty: Vec<[i32; 2]>,
    rect: Option<Rect>,
    pub stats: StreamStats,
    /// Engine ops of the frame so far, collected only while `eng_on`, and whether every primitive so far could go to the engine.
    eng: Vec<u32>,
    eng_on: bool,
    eng_ok: bool,
    /// Triangles in `eng`, and whether a clear of the depth buffer came first (a depth-tested triangle needs one).
    pub eng_tris: u32,
    eng_depth: bool,
    /// The triangles' bounding box: left, bottom, right, top.
    eng_box: [f32; 4],
    /// Whether the head takes textures; the textures sent this frame and the tiles they take; and the one last bound, as its
    /// uid and params.
    eng_tex_on: bool,
    eng_tex: Vec<u32>,
    eng_tex_tiles: u32,
    eng_bound: Option<(u32, u32, u32)>,
    /// The blend state the head holds at this point of the frame's ops: None is off, as it is at the start of every frame.
    eng_blend: Option<[u32; 2]>,
}

impl SpanStream {
    pub fn new(h: u32) -> Self {
        SpanStream { h: h as i32, out: Vec::new(), dirty: alloc::vec![CLEAN; h as usize], rect: None, stats: StreamStats::default(), eng: Vec::new(), eng_on: false, eng_ok: true, eng_tris: 0, eng_depth: false, eng_box: EMPTY_BOX, eng_tex_on: false, eng_tex: Vec::new(), eng_tex_tiles: 0, eng_bound: None, eng_blend: None }
    }

    pub fn set_height(&mut self, h: u32) {
        self.reset();
        self.h = h as i32;
        self.dirty = alloc::vec![CLEAN; h as usize];
    }

    fn set_engine(&mut self, on: bool) {
        self.eng_on = on;
        self.restart_engine();
    }

    fn restart_engine(&mut self) {
        self.eng.clear();
        self.eng_ok = true;
        self.eng_tris = 0;
        self.eng_depth = false;
        self.eng_box = EMPTY_BOX;
        self.eng_tex.clear();
        self.eng_tex_tiles = 0;
        self.eng_bound = None;
        self.eng_blend = None;
    }

    fn eng_clear(&mut self, whole: bool, color: Option<u32>, depth: Option<u32>) {
        if !self.eng_on {
            return;
        }
        // a partial clear is not one the engine's ops can say
        if !whole {
            self.eng_ok = false;
            return;
        }
        match (color, depth) {
            (Some(c), d) => self.eng.extend_from_slice(&[ENG_CLEAR, c, d.unwrap_or(NO_DEPTH)]),
            (None, Some(d)) => self.eng.extend_from_slice(&[ENG_CLEAR_DEPTH, d]),
            // no buffer was cleared (depth mask off): left to the CPU path, as before
            (None, None) => self.eng_ok = false,
        }
        self.eng_depth |= depth.is_some();
    }

    fn eng_tri(&mut self, engine: bool, v: [&Win; 3], flat: [f32; 4], smooth: bool, depth: Option<DepthTest>, tex: Option<TexUse>, blend: Option<[u32; 2]>) {
        if !self.eng_on || !self.eng_ok {
            return;
        }
        if !engine || (depth.is_some() && !self.eng_depth) || blend.map_or(false, |b| !engine_blend(b)) || tex.map_or(false, |t| !self.eng_texture(t)) {
            self.eng_ok = false;
            return;
        }
        if self.eng_blend != blend {
            let [s, d] = blend.unwrap_or([1, 0]);
            self.eng.extend_from_slice(&[ENG_BLEND, blend.is_some() as u32, s, d]);
            self.eng_blend = blend;
        }
        let z = depth.map_or(0, |d| ENG_DEPTH | d.func << ENG_DEPTH_FUNC_SHIFT | if d.write { 0 } else { ENG_DEPTH_READ_ONLY });
        self.eng.extend_from_slice(&[if tex.is_some() { ENG_TRI_TEX } else { ENG_TRI }, smooth as u32 * ENG_SMOOTH | z]);
        for p in v {
            let b = &mut self.eng_box;
            *b = [b[0].min(p.x), b[1].min(p.y), b[2].max(p.x), b[3].max(p.y)];
            let c = if smooth { p.c } else { flat };
            self.eng.extend_from_slice(&[p.x.to_bits(), p.y.to_bits(), p.z.to_bits(), c[0].to_bits(), c[1].to_bits(), c[2].to_bits(), c[3].to_bits()]);
            if tex.is_some() {
                self.eng.extend_from_slice(&[p.t[0].to_bits(), p.t[1].to_bits(), p.iw.to_bits()]);
            }
        }
        self.eng_tris += 1;
    }

    /// Adds the ops that make `u` the texture the next triangles use (reset, define and rows once a frame, bind on a change).
    /// False, adding nothing, when the head cannot draw it: no textures, an unplaceable size, or past the frame's budget.
    fn eng_texture(&mut self, u: TexUse) -> bool {
        let t = u.tex;
        let func = match u.env {
            MODULATE => 0,
            DECAL => 1,
            REPLACE => 3,
            BLEND => 2,
            _ => return false,
        };
        let (w, h) = (t.w, t.h);
        let larger = w.max(h);
        if !self.eng_tex_on || t.uid == 0 || (w * h) as usize != t.px.len() || larger < ENG_TEX_MIN || w > 256 || h > 256 {
            return false;
        }
        if !self.eng_tex.contains(&t.uid) {
            let tiles = w.div_ceil(128) * h.div_ceil(128);
            if self.eng_tex_tiles + tiles > ENG_TEX_TILES || self.eng_tex.len() as u32 >= ENG_TEX_TILES {
                return false;
            }
            if self.eng_tex.is_empty() {
                self.eng.push(ENG_TEX_RESET);
            }
            self.eng.extend_from_slice(&[ENG_TEX_DEFINE, t.uid, w | h << 16]);
            for (row, texels) in t.px.chunks(w as usize).enumerate() {
                self.eng.extend_from_slice(&[ENG_TEX_ROW | w << 8, t.uid, row as u32]);
                self.eng.extend_from_slice(texels);
            }
            self.eng_tex.push(t.uid);
            self.eng_tex_tiles += tiles;
        }
        // only level 0 is kept, so the linear mipmap filters minify linearly from it
        let min_linear = !matches!(t.min, NEAREST | 0x2700 | 0x2702);
        let params = min_linear as u32 * TEX_MIN_LINEAR
            | (t.mag == LINEAR) as u32 * TEX_MAG_LINEAR
            | (t.wrap_s == REPEAT) as u32 * TEX_REPEAT_S
            | (t.wrap_t == REPEAT) as u32 * TEX_REPEAT_T
            | func << TEX_FUNC_SHIFT;
        // the environment colour matters to the BLEND function only
        let env = if u.env == BLEND { env_word(u.env_color) } else { 0 };
        if self.eng_bound != Some((t.uid, params, env)) {
            if u.env == BLEND {
                self.eng.extend_from_slice(&[ENG_TEX_ENV, env]);
            }
            self.eng.extend_from_slice(&[ENG_TEX_BIND, t.uid, params]);
            self.eng_bound = Some((t.uid, params, env));
        }
        true
    }

    /// Ends the frame's engine collection: its ops when the frame goes to the engine, and the span ops of the frame are dropped.
    fn end_frame(&mut self, vis: [i32; 4]) -> Option<Vec<u32>> {
        let b = self.eng_box;
        let seen = b[0] >= vis[0] as f32 && b[1] >= vis[1] as f32 && b[2] <= vis[2] as f32 && b[3] <= vis[3] as f32;
        let go = self.eng_on && self.eng_ok && self.eng_tris > 0 && seen;
        if go && self.eng_blend.is_some() {
            self.eng.extend_from_slice(&[ENG_BLEND, 0, 1, 0]);
        }
        let ops = core::mem::take(&mut self.eng);
        self.restart_engine();
        if go {
            self.reset();
            Some(ops)
        } else {
            None
        }
    }

    /// Drops everything not yet taken.
    pub fn reset(&mut self) {
        self.out.clear();
        self.dirty.fill(CLEAN);
        self.rect = None;
    }

    /// One fragment written at window pixel (x, y), row 0 at the bottom as in GL; `y` lies inside the window.
    #[inline]
    pub fn pixel(&mut self, x: i32, y: i32) {
        let d = &mut self.dirty[y as usize];
        d[0] = d[0].min(x);
        d[1] = d[1].max(x + 1);
    }

    /// The columns `[x0, x1)` of row `y` were written: what `pixel` records, for a run.
    #[inline]
    pub fn row(&mut self, x0: i32, x1: i32, y: i32) {
        let d = &mut self.dirty[y as usize];
        d[0] = d[0].min(x0);
        d[1] = d[1].max(x1);
    }

    /// A rectangle of one colour, GL rows `y0..y1` (a clear). The caller flushed first and clears the colour buffer after.
    pub fn fill(&mut self, x0: i32, y0: i32, x1: i32, y1: i32, rgba: u32) {
        if x0 >= x1 || y0 >= y1 {
            return;
        }
        self.end_rect();
        self.put_fill(Rect { x0, x1, y0: self.h - y1, y1: self.h - y0, rgba });
    }

    /// Turns what was written since the last flush into ops, from the pixels now in `color` (`w` words a row, GL row 0 first).
    pub fn flush(&mut self, color: &[u32], w: usize) {
        for sy in 0..self.h {
            let y = (self.h - 1 - sy) as usize;
            let [lo, hi] = self.dirty[y];
            if lo >= hi {
                continue;
            }
            self.dirty[y] = CLEAN;
            let row = &color[y * w + lo as usize..y * w + hi as usize];
            self.scan_row(lo, sy, row);
        }
        self.end_rect();
    }

    pub fn len(&self) -> usize {
        self.out.len()
    }

    pub fn is_empty(&self) -> bool {
        self.out.is_empty()
    }

    /// The first ops that fit in `max` words (at least one op), removed from the stream.
    pub fn take(&mut self, max: usize) -> Vec<u32> {
        let mut n = 0;
        while n < self.out.len() {
            let w = op_len(self.out[n]);
            if n > 0 && n + w > max {
                break;
            }
            n += w;
        }
        let rest = self.out.split_off(n);
        core::mem::replace(&mut self.out, rest)
    }

    /// One screen row's touched pixels `px`, the first at column `x0`: long flat stretches become rectangles, the rest runs.
    fn scan_row(&mut self, x0: i32, y: i32, px: &[u32]) {
        let (mut i, mut lit) = (0, 0);
        while i < px.len() {
            let mut j = i + 1;
            while j < px.len() && px[j] == px[i] {
                j += 1;
            }
            if j - i >= MIN_FLAT {
                self.put_run(x0 + lit as i32, y, &px[lit..i]);
                self.span(x0 + i as i32, x0 + j as i32, y, px[i]);
                lit = j;
            }
            i = j;
        }
        self.put_run(x0 + lit as i32, y, &px[lit..]);
    }

    /// A flat stretch of a row: joins the waiting rectangle when it sits directly above or below it with the same extent.
    fn span(&mut self, x0: i32, x1: i32, y: i32, rgba: u32) {
        if let Some(r) = &mut self.rect {
            if r.x0 == x0 && r.x1 == x1 && r.rgba == rgba {
                if y == r.y1 {
                    r.y1 += 1;
                    return;
                }
                if y == r.y0 - 1 {
                    r.y0 -= 1;
                    return;
                }
            }
        }
        self.end_rect();
        self.rect = Some(Rect { x0, x1, y0: y, y1: y + 1, rgba });
    }

    fn end_rect(&mut self) {
        if let Some(r) = self.rect.take() {
            self.put_fill(r);
        }
    }

    fn put_fill(&mut self, r: Rect) {
        let (w, h) = (r.x1 - r.x0, r.y1 - r.y0);
        self.out.extend_from_slice(&[FILL, pack(r.x0, r.y0), pack(w, h), r.rgba]);
        self.stats.fills += 1;
    }

    /// A run of pixels. A waiting rectangle goes first so the ops stay in drawing order.
    fn put_run(&mut self, x: i32, y: i32, px: &[u32]) {
        if px.is_empty() {
            return;
        }
        self.end_rect();
        for (k, part) in px.chunks(0xff_ffff).enumerate() {
            self.out.push(RUN | (part.len() as u32) << 8);
            self.out.push(pack(x + (k * 0xff_ffff) as i32, y));
            self.out.extend_from_slice(part);
        }
        self.stats.runs += 1;
        self.stats.run_pixels += px.len() as u32;
    }
}

fn pack(a: i32, b: i32) -> u32 {
    (a as u32 & 0xffff) | (b as u32) << 16
}

/// The part of a window on the screen, as [left, bottom, right, top] in window coordinates (row 0 at the bottom): `win` is the
/// window's screen position and size (x, y, w, h), `screen` the screen's. Empty (right before left) when none of it shows.
pub fn visible_part(win: [i32; 4], screen: (i32, i32)) -> [i32; 4] {
    let [x, y, w, h] = win;
    [x.max(0) - x, y + h - (y + h).min(screen.1), (x + w).min(screen.0) - x, y + h - y.max(0)]
}

/// Whether the engine takes this source and destination factor pair for sure: the ones that read neither destination alpha (the
/// screen has none, so the engine would read it as constant) nor a constant colour (there is no `glBlendColor` here).
fn engine_blend([s, d]: [u32; 2]) -> bool {
    matches!(s, ZERO | ONE | DST_COLOR | ONE_MINUS_DST_COLOR | SRC_ALPHA | ONE_MINUS_SRC_ALPHA)
        && matches!(d, ZERO | ONE | SRC_COLOR | ONE_MINUS_SRC_COLOR | SRC_ALPHA | ONE_MINUS_SRC_ALPHA)
}

/// The environment colour as the engine's register takes it: each component scaled to 255 and truncated, red on top.
fn env_word(c: [f32; 4]) -> u32 {
    c.iter().fold(0, |w, &x| w << 8 | (x * 255.0) as u32 & 0xff)
}

/// Words in the op whose first word is `head`; a word that is no op counts as one so a walk always ends.
pub fn op_len(head: u32) -> usize {
    match head & 0xff {
        FILL => 4,
        RUN => 2 + (head >> 8) as usize,
        ENG_CLEAR => 3,
        ENG_CLEAR_DEPTH => 2,
        ENG_TRI => 2 + 3 * 7,
        ENG_TEX_DEFINE | ENG_TEX_BIND => 3,
        ENG_TEX_ENV => 2,
        ENG_BLEND => 4,
        ENG_TEX_ROW => 3 + (head >> 8) as usize,
        ENG_TRI_TEX => 2 + 3 * 10,
        _ => 1,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::vec;

    fn ops(w: &[u32]) -> Vec<Vec<u32>> {
        let (mut v, mut i) = (Vec::new(), 0);
        while i < w.len() {
            let n = op_len(w[i]);
            v.push(w[i..i + n].to_vec());
            i += n;
        }
        v
    }

    /// A colour buffer `w` by `h` and a stream over it: `put` writes a pixel and records it, as a fragment does.
    struct Frame {
        s: SpanStream,
        color: Vec<u32>,
        w: usize,
    }

    impl Frame {
        fn new(w: usize, h: usize) -> Self {
            Frame { s: SpanStream::new(h as u32), color: vec![0; w * h], w }
        }
        fn put(&mut self, x: i32, y: i32, p: u32) {
            self.color[y as usize * self.w + x as usize] = p;
            self.s.pixel(x, y);
        }
        fn flush(&mut self) {
            self.s.flush(&self.color, self.w);
        }
    }

    #[test]
    fn rows_of_one_flat_colour_and_extent_become_one_fill_whichever_way_they_stack() {
        let mut f = Frame::new(32, 10);
        // GL rows 2, 3, 4 are screen rows 7, 6, 5
        for y in [2, 3, 4] {
            for x in 5..20 {
                f.put(x, y, 0xff00_00ff);
            }
        }
        f.flush();
        assert_eq!(ops(&f.s.take(1000)), [[FILL, 5 | 5 << 16, 15 | 3 << 16, 0xff00_00ff]]);
        assert_eq!((f.s.stats.fills, f.s.stats.runs), (1, 0));
    }

    #[test]
    fn a_row_that_changes_is_a_pixel_run_with_its_long_flat_stretches_cut_out() {
        let mut f = Frame::new(120, 4);
        let row: Vec<u32> = (0..3).map(|i| 10 + i).chain([7; 9]).chain((0..2).map(|i| 50 + i)).collect();
        for (i, &p) in row.iter().enumerate() {
            f.put(100 + i as i32, 0, p);
        }
        f.flush();
        let o = ops(&f.s.take(1000));
        assert_eq!(o.len(), 3);
        // screen row 3: the first three pixels, then the flat nine, then the last two; the rectangle goes out before the run after it
        assert_eq!(o[0], [RUN | 3 << 8, 100 | 3 << 16, 10, 11, 12]);
        assert_eq!(o[1], [FILL, 103 | 3 << 16, 9 | 1 << 16, 7]);
        assert_eq!(o[2], [RUN | 2 << 8, 112 | 3 << 16, 50, 51]);
    }

    #[test]
    fn a_short_flat_stretch_stays_in_the_run_and_a_pixel_drawn_over_goes_out_once_in_its_last_colour() {
        let mut f = Frame::new(16, 2);
        for (x, p) in [(0, 1), (1, 1), (2, 1), (3, 2)] {
            f.put(x, 1, p);
        }
        f.put(1, 1, 9);
        f.flush();
        assert_eq!(ops(&f.s.take(100)), [vec![RUN | 4 << 8, 0, 1, 9, 1, 2]]);
        // a second flush has nothing new to say
        f.flush();
        assert!(f.s.is_empty());
    }

    #[test]
    fn a_clear_goes_out_after_what_came_before_it_and_before_what_follows() {
        let mut f = Frame::new(8, 8);
        f.put(1, 0, 5);
        // the clear: what was drawn is flushed from the buffer as it stands, then the buffer is cleared and the fill recorded
        f.flush();
        f.color.fill(0xff10_2030);
        f.s.fill(0, 0, 8, 8, 0xff10_2030);
        f.put(2, 3, 7);
        f.flush();
        let o = ops(&f.s.take(100));
        assert_eq!(o, [vec![RUN | 1 << 8, 1 | 7 << 16, 5], vec![FILL, 0, 8 | 8 << 16, 0xff10_2030], vec![RUN | 1 << 8, 2 | 4 << 16, 7]]);
    }

    #[test]
    fn take_cuts_at_op_boundaries_and_always_makes_progress() {
        let mut s = SpanStream::new(2);
        s.fill(0, 0, 1, 1, 1);
        s.fill(2, 0, 3, 1, 2);
        s.fill(4, 0, 5, 1, 3);
        assert_eq!(s.take(7).len(), 4);
        assert_eq!(s.len(), 8);
        assert_eq!(s.take(1).len(), 4);
        assert_eq!(s.take(100).len(), 4);
        assert!(s.is_empty());
    }
}
