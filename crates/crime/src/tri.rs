//! The engine writes for one flat or Gouraud triangle, with or without Z, as the shipped OpenGL driver sends them (crime
//! `software/opengl/opengl.md`; registers from `crime_defs::re`), at its store widths ("Store widths shipped code uses").
use crate::gdi::RE_BASE;
use crate::rule::Rule;
use crime_defs::re;
use mmio::Io;

/// The start alias: adding it to a pixel-pipe register's offset writes the register and commits the primitive.
pub const START: u64 = 1 << re::START_ALIAS_BIT;
/// `DrawMode`: GL mode, the four colour bytes, and per triangle the shade bit and the depth test and write bits.
const DM_GL: u32 = 1 << 22;
const DM_BYTES: u32 = 0xf << 3;
const DM_SHADE: u32 = 1 << 16;
const DM_DEPTH_TEST: u32 = 1 << 2;
const DM_DEPTH_MASK: u32 = 1 << 1;
const DM_TEXTURE: u32 = 1 << 15;
/// `DrawMode` bit 10: blend with `Blend.func`.
pub const DM_BLEND: u32 = 1 << re::drawmode::alpha_blend::SHIFT;
/// Window z runs 0 to 0x3fffffff and the register is that times 64: a 24-bit depth with 12 fraction bits.
const WINDOW_Z_MAX: f32 = 0x3fff_ffff as f32;
const DEPTH_SCALE: f32 = 64.0;
const COLOR_SCALE: f32 = 4096.0;
/// The pixels added to every GL vertex and clear corner (`re::VTX_TRI_BASE` is 2^17 plus this, as a float).
const GL_BIAS: i32 = 4096;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Vertex {
    /// Window position in pixels, y down.
    pub x: f32,
    pub y: f32,
    /// Window depth, 0.0 to 1.0.
    pub z: f32,
    /// Red, green, blue, alpha, each 0.0 to 255.0.
    pub rgba: [f32; 4],
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Shading {
    /// One colour for every pixel (the provoking vertex's), through `Shade.fgColor`.
    Flat([f32; 4]),
    /// The vertices' colours, stepped across the triangle by the shade registers.
    Smooth,
}

/// One engine store: a register offset from the engine window, its width in bytes (4 or 8) and the value.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Store {
    pub off: u64,
    pub width: u8,
    pub v: u64,
}

/// The stores for one triangle, in order, the last one committing.
#[derive(Clone, Debug, PartialEq)]
pub struct Setup {
    pub draw_mode: u32,
    n: usize,
    w: [Store; 28],
}

impl Setup {
    pub fn stores(&self) -> &[Store] {
        &self.w[..self.n]
    }
    /// A 32-bit store of `v` at the register's own address.
    fn w32(&mut self, off: u64, v: u32) {
        self.w[self.n] = Store { off, width: 4, v: v as u64 };
        self.n += 1;
    }
    /// A 64-bit store of `v`; for a register pair, `pair(first, second)`.
    fn w64(&mut self, off: u64, v: u64) {
        self.w[self.n] = Store { off, width: 8, v };
        self.n += 1;
    }
}

fn floor(x: f32) -> f32 {
    let i = x as i32 as f32;
    if i > x {
        i - 1.0
    } else {
        i
    }
}

/// A window coordinate in the engine's 1/64 pixel units, rounded half away from zero.
fn snap(v: f32) -> i32 {
    let t = v * 64.0;
    (if t >= 0.0 { t + 0.5 } else { t - 0.5 }) as i32
}

/// A window coordinate as the driver sends it: the raw bits of 135168.0 plus the coordinate, one unit in 1/64.
fn gl_coord(v: f32) -> u32 {
    re::VTX_TRI_BASE.wrapping_add(snap(v) as u32)
}

/// `WinOffset` for a GL draw in a window whose top left is at screen (`x`, `y`): the origin less the 4096-pixel bias the vertices
/// carry, in each 16-bit half, as IRIX loads it (software expectation; that the engine adds it is inferred, crime `opengl.md`).
pub fn win_offset(x: i32, y: i32) -> u32 {
    ((x - GL_BIAS) as u32 & 0xffff) << 16 | (y - GL_BIAS) as u32 & 0xffff
}

fn pair(hi: u32, lo: u32) -> u64 {
    (hi as u64) << 32 | lo as u64
}

fn byte(c: f32) -> u32 {
    (if c < 0.0 { 0.0 } else if c > 255.0 { 255.0 } else { c }) as u32
}

/// The plane of one attribute through the three vertices, evaluated at the start vertex's whole-pixel corner (crime
/// `opengl.md`, "Where the starting values are evaluated": the float word's low six bits cleared, which floors the coordinate).
struct Plane {
    at: [f32; 2],
    area: f32,
    /// The same area from the integer terms, for the texture steppers' double precision.
    area64: f64,
    start: usize,
}

impl Plane {
    fn new(v: &[Vertex; 3], start: usize, d: i64) -> Plane {
        let at = [floor(v[start].x) - v[start].x, floor(v[start].y) - v[start].y];
        Plane { at, area: d as f32 / 4096.0, area64: d as f64 / 4096.0, start }
    }

    /// [`Plane::solve`] in double precision.
    fn solve64(&self, v: &[Vertex; 3], a: [f64; 3]) -> (f64, f64, f64) {
        let (e1, e2) = ((v[1].x as f64 - v[0].x as f64, v[1].y as f64 - v[0].y as f64), (v[2].x as f64 - v[0].x as f64, v[2].y as f64 - v[0].y as f64));
        let (da1, da2) = (a[1] - a[0], a[2] - a[0]);
        let dx = (da1 * e2.1 - da2 * e1.1) / self.area64;
        let dy = (da2 * e1.0 - da1 * e2.0) / self.area64;
        (a[self.start] + dx * self.at[0] as f64 + dy * self.at[1] as f64, dx, dy)
    }

    /// (start, d/dx, d/dy) of `a`, the attribute at each vertex.
    fn solve(&self, v: &[Vertex; 3], a: [f32; 3]) -> (f32, f32, f32) {
        let (e1, e2) = ((v[1].x - v[0].x, v[1].y - v[0].y), (v[2].x - v[0].x, v[2].y - v[0].y));
        let (da1, da2) = (a[1] - a[0], a[2] - a[0]);
        let dx = (da1 * e2.1 - da2 * e1.1) / self.area;
        let dy = (da2 * e1.0 - da1 * e2.0) / self.area;
        (a[self.start] + dx * self.at[0] + dy * self.at[1], dx, dy)
    }
}

/// What the engine does with depth for a triangle: nothing, test and write, or test only (`glDepthMask(GL_FALSE)`). The
/// comparison is `Depth.func`, stored apart ([`depth_func_store`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ZMode {
    Off,
    Write,
    ReadOnly,
}

/// `DrawMode` for a triangle: depth test is bit 2 and depth write mask bit 1 (crime `CRIME_RE.h`, `DM_DEPTH_TEST` and `DM_DEPTH_MASK`).
pub const fn draw_mode(shading_smooth: bool, z: ZMode) -> u32 {
    let zbits = match z {
        ZMode::Off => 0,
        ZMode::Write => DM_DEPTH_TEST | DM_DEPTH_MASK,
        ZMode::ReadOnly => DM_DEPTH_TEST,
    };
    DM_GL | DM_BYTES | if shading_smooth { DM_SHADE } else { 0 } | zbits
}

/// One vertex's texture coordinates as GL gives them, and `q`, the reciprocal of the clip-space w.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TexVertex {
    pub s: f32,
    pub t: f32,
    pub q: f32,
}

/// A triangle's texture mapping: the three vertices' coordinates, in the order the vertices are given, and whether s and t
/// repeat (the wrap mode of the bound texture).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TexMap {
    pub v: [TexVertex; 3],
    pub repeat: [bool; 2],
}

/// `DrawMode` for a textured triangle: a triangle's, with the texture bit.
pub const fn draw_mode_textured(shading_smooth: bool, z: ZMode) -> u32 {
    draw_mode(shading_smooth, z) | DM_TEXTURE
}

/// The stores for one triangle, or `None` when it has no area on the engine's 1/64 grid; the vertices are snapped first, so D
/// and the starts are those of the points sent. Order and commit as crime `opengl.md`, "Driver first-slice facts" (24123b8).
pub fn setup(v: &[Vertex; 3], shading: Shading, z: ZMode) -> Option<Setup> {
    build(v, shading, z, None)
}

/// [`setup`] for a textured triangle: the shade and depth stores go out without committing, then the texture's, and the last
/// of those, `Texture.Qs` through its start alias, commits (crime `CRIME_RE.h`, "Start alias"). `None` also for a vertex whose
/// `q` is not positive and finite, or a coordinate that is not finite.
pub fn setup_textured(v: &[Vertex; 3], tex: &TexMap, shading: Shading, z: ZMode) -> Option<Setup> {
    build(v, shading, z, Some(tex))
}

fn build(v: &[Vertex; 3], shading: Shading, z: ZMode, tex: Option<&TexMap>) -> Option<Setup> {
    let depth = z != ZMode::Off;
    if v.iter().any(|p| p.x.is_nan() || p.y.is_nan()) {
        return None;
    }
    let mut t = v.map(|p| Vertex { x: snap(p.x) as f32 / 64.0, y: snap(p.y) as f32 / 64.0, ..p });
    // the texture coordinates follow their vertices through the sort
    let mut order = [0usize, 1, 2];
    // strict less-than compares, so equal y keeps the order given
    if t[1].y < t[0].y {
        t.swap(0, 1);
        order.swap(0, 1);
    }
    if t[2].y < t[1].y {
        t.swap(1, 2);
        order.swap(1, 2);
    }
    if t[1].y < t[0].y {
        t.swap(0, 1);
        order.swap(0, 1);
    }
    let g = |i: usize| (snap(t[i].x) as i64, snap(t[i].y) as i64);
    let ((x1, y1), (x2, y2), (x3, y3)) = (g(0), g(1), g(2));
    let (dx13, d) = (x1 - x3, (x1 - x3) * (y2 - y3) - (x2 - x3) * (y1 - y3));
    if d == 0 {
        return None;
    }
    let (edge, start) = match (dx13 < 0, d > 0) {
        (false, true) => (0, 2),
        (true, false) => (1, 2),
        (true, true) => (2, 0),
        (false, false) => (3, 0),
    };
    let plane = Plane::new(&t, start, d);
    let regs = match tex {
        Some(m) => Some(tex_regs(&plane, &t, &order.map(|i| m.v[i]), m.repeat)?),
        None => None,
    };
    // the last store of the shade and depth part commits unless the texture's follow
    let go = if regs.is_some() { 0 } else { START };
    let smooth = matches!(shading, Shading::Smooth);
    let draw_mode = if regs.is_some() { draw_mode_textured(smooth, z) } else { draw_mode(smooth, z) };
    let mut s = Setup { draw_mode, n: 0, w: [Store { off: 0, width: 4, v: 0 }; 28] };
    s.w32(re::primitive::OFFSET, re::PRIM_TRIANGLE | edge << re::primitive::edge::SHIFT);
    for (i, vx) in t.iter().enumerate() {
        s.w64(re::vertex_gl::OFFSET + 8 * i as u64, pair(gl_coord(vx.x), gl_coord(vx.y)));
    }
    let z = |i: usize| t[i].z * WINDOW_Z_MAX * DEPTH_SCALE;
    let zplane = |s: &mut Setup| {
        let (zs, dzdx, dzdy) = plane.solve(&t, [z(0), z(1), z(2)]);
        s.w64(re::depth_dzdx::OFFSET, dzdx as i64 as u64);
        s.w64(re::depth_dzdy::OFFSET, dzdy as i64 as u64);
        zs as i64 as u64
    };
    match shading {
        Shading::Flat(c) => {
            let fg = byte(c[0]) << 24 | byte(c[1]) << 16 | byte(c[2]) << 8 | byte(c[3]);
            if depth {
                // the flat routine evaluates no start; with depth the plain Zs goes first and the colour commits
                let zs = zplane(&mut s);
                s.w64(re::depth_zs::OFFSET, zs);
            }
            s.w32(re::fg_color::OFFSET | go, fg);
        }
        Shading::Smooth => {
            let mut st = [0u32; 3];
            let mut dx = [0u32; 3];
            let mut dy = [0u32; 3];
            for k in 0..3 {
                let (a, ddx, ddy) = plane.solve(&t, [t[0].rgba[k], t[1].rgba[k], t[2].rgba[k]]);
                st[k] = (a * COLOR_SCALE) as i32 as u32;
                dx[k] = (ddx * COLOR_SCALE) as i32 as u32;
                dy[k] = (ddy * COLOR_SCALE) as i32 as u32;
            }
            // the smooth RGB routine: the slopes, the red and green starts, then blue's; no alpha stepper
            for (off, v) in [(0x20f0, dx[0]), (0x20f8, dy[0]), (0x20f4, dx[1]), (0x20fc, dy[1]), (re::shade_start::OFFSET, st[0]), (re::shade_start::OFFSET + 4, st[1]), (0x2100, dx[2]), (0x2108, dy[2])] {
                s.w32(off, v);
            }
            let bs = re::shade_start::OFFSET + 8;
            if depth {
                let zs = zplane(&mut s);
                s.w32(bs, st[2]);
                s.w64(re::depth_zs::OFFSET | go, zs);
            } else {
                s.w32(bs | go, st[2]);
            }
        }
    }
    if let Some(r) = regs {
        // the flags go before the steppers, as the shipped span writers do
        s.w32(re::tex_stflags::OFFSET, 0);
        s.w64(re::tex_sqs::OFFSET, r.sq[0] as u64);
        s.w64(re::tex_tqs::OFFSET, r.tq[0] as u64);
        s.w64(re::tex_dsqdx::OFFSET, r.sq[1] as u64);
        s.w64(re::tex_dsqdy::OFFSET, r.sq[2] as u64);
        s.w64(re::tex_dtqdx::OFFSET, r.tq[1] as u64);
        s.w64(re::tex_dtqdy::OFFSET, r.tq[2] as u64);
        s.w32(re::tex_dqdx::OFFSET, r.q[1] as u32);
        s.w32(re::tex_dqdy::OFFSET, r.q[2] as u32);
        s.w32(re::tex_qs::OFFSET | START, r.q[0] as u32);
    }
    Some(s)
}

/// s/w and t/w are stepped at 2^43 and 1/w at 2^29, the starts with 2048 added after truncation toward zero (crime
/// `pixel-arithmetic.md`, "Coordinates reaching the filter").
const ST_SCALE: f64 = (1u64 << 43) as f64;
const Q_SCALE: f64 = (1u64 << 29) as f64;
const START_HALF: i64 = 2048;
/// The shipped driver leaves a coordinate unflagged while its vertex values of s/w lie between -8 and 6 (crime `memory.md`,
/// "Texture.stflags"); these are that range, the room a start has beyond it (it is taken up to a pixel from its vertex), and
/// the same for 1/w, whose register holds under 4.0 at its scale. The flag word, which the driver uses to reach further, is
/// left zero: a triangle that needs more is scaled down instead.
const ST_VERTEX_MAX: f64 = 6.0;
const ST_START_MAX: f64 = 14.0;
const Q_VERTEX_MAX: f64 = 2.0;
const Q_START_MAX: f64 = 3.5;

/// A stepper as its register holds it: the start, the x slope and the y slope.
struct TexRegs {
    sq: [i64; 3],
    tq: [i64; 3],
    q: [i32; 3],
}

fn abs64(x: f64) -> f64 {
    if x < 0.0 {
        -x
    } else {
        x
    }
}

fn floor64(x: f64) -> f64 {
    if abs64(x) >= 4_503_599_627_370_496.0 {
        return x;
    }
    let i = x as i64 as f64;
    if i > x {
        i - 1.0
    } else {
        i
    }
}

/// The texture steppers for the triangle `t` (sorted, snapped) whose vertices' coordinates are `m`, in that order.
///
/// A repeating coordinate is first moved down by a whole number of repeats until its smallest value lies in [1, 2), as the
/// driver does: the index masks wrap it, so the picture is the same. The engine divides s/w by 1/w, so the three steppers
/// can all be scaled by one power of two without changing the coordinate it computes; that is done only when a value would
/// leave the room above, and is this crate's choice, not the driver's.
fn tex_regs(plane: &Plane, t: &[Vertex; 3], m: &[TexVertex; 3], repeat: [bool; 2]) -> Option<TexRegs> {
    let q = m.map(|p| p.q as f64);
    let mut c = [m.map(|p| p.s as f64), m.map(|p| p.t as f64)];
    if q.iter().chain(c[0].iter()).chain(c[1].iter()).any(|x| !x.is_finite()) || q.iter().any(|&x| x <= 0.0) {
        return None;
    }
    for (k, cv) in c.iter_mut().enumerate() {
        if repeat[k] {
            let min = cv.iter().fold(f64::MAX, |a, &x| if x < a { x } else { a });
            let n = floor64(min) - 1.0;
            cv.iter_mut().for_each(|x| *x -= n);
        }
    }
    let sq = plane.solve64(t, [c[0][0] * q[0], c[0][1] * q[1], c[0][2] * q[2]]);
    let tq = plane.solve64(t, [c[1][0] * q[0], c[1][1] * q[1], c[1][2] * q[2]]);
    let qq = plane.solve64(t, q);
    let big = |a: [f64; 3]| a.iter().fold(0.0, |m, &x| if abs64(x) > m { abs64(x) } else { m });
    let vertex = big([c[0][0] * q[0], c[0][1] * q[1], c[0][2] * q[2]]).max(big([c[1][0] * q[0], c[1][1] * q[1], c[1][2] * q[2]]));
    let start = abs64(sq.0).max(abs64(tq.0));
    let mut k = 1.0;
    while k > 1e-12 && (vertex * k > ST_VERTEX_MAX || start * k > ST_START_MAX || big(q) * k > Q_VERTEX_MAX || abs64(qq.0) * k > Q_START_MAX) {
        k *= 0.5;
    }
    let st = |v: f64| (v * k * ST_SCALE) as i64;
    let q32 = |v: f64| (v * k * Q_SCALE) as i64;
    Some(TexRegs {
        sq: [st(sq.0) + START_HALF, st(sq.1), st(sq.2)],
        tq: [st(tq.0) + START_HALF, st(tq.1), st(tq.2)],
        q: [(q32(qq.0) + START_HALF) as i32, q32(qq.1) as i32, q32(qq.2) as i32],
    })
}

/// Sends `s` to the engine, each store at its width.
pub fn emit<I: Io>(io: &mut I, rule: Rule, s: &Setup) {
    for st in s.stores() {
        if st.width == 4 {
            rule.write32(io, RE_BASE + st.off, st.v as u32);
        } else {
            rule.write64(io, RE_BASE + st.off, st.v);
        }
    }
}

/// The stores of the driver's depth clear to `value` over `r` (left, top, right, bottom, window-relative; the far corner goes
/// out as given), then DrawMode and Depth.func put back from `draw` and `func` (crime `opengl.md`, "Clearing the depth buffer").
pub fn clear_depth_stores(r: [i32; 4], value: u32, func: u32, draw: u32) -> ([Store; 14], usize) {
    let v = |x: i32| ((x + 0x20000 + GL_BIAS) << 6) as u32 as u64;
    let d = value.min(0xff_ffff) as f64 / 0xff_ffff as f64;
    // the driver converts the clamped depth to 0x3fffffff steps, then to single precision (which rounds 1.0 to exactly 2^30)
    let z = (0x3fff_ffffu32 as f64 * d) as i32 as f32;
    let zs = (z * DEPTH_SCALE) as i64 as u64;
    let mut out = [Store { off: 0, width: 4, v: 0 }; 14];
    let list = [
        (re::depth_func::OFFSET, 4, (func | 0x0e00_0000) as u64),
        (re::drawmode::OFFSET, 4, (0x0040_0006 | (draw & 1 << 20)) as u64),
        (re::primitive::OFFSET, 4, 0x0302_0000),
        (re::vertex_gl::OFFSET, 4, v(r[0])),
        (re::vertex_gl::OFFSET + 4, 4, v(r[1])),
        (re::vertex_gl::OFFSET + 8, 4, v(r[2])),
        (re::vertex_gl::OFFSET + 12, 4, v(r[3])),
        (re::depth_dzdx::OFFSET, 8, 0),
        (re::depth_dzdy::OFFSET, 8, 0),
        (re::depth_zs::OFFSET | START, 8, zs),
        (re::drawmode::OFFSET, 4, draw as u64),
        (re::depth_func::OFFSET, 4, func as u64),
    ];
    for (i, (off, width, v)) in list.into_iter().enumerate() {
        out[i] = Store { off, width, v };
    }
    (out, list.len())
}

/// `DrawMode` is one register at an 8-byte offset: its doubleword has the register in the upper half.
pub fn draw_mode_store(mode: u32) -> (u64, u64) {
    (re::drawmode::OFFSET, pair(mode, 0))
}

/// `Depth.func`: the comparison (GL function minus `GL_NEVER`) and the 24-bit clear value, stored as a word as shipped code does
/// (crime `devices/re/memory.md`, "CPU access widths").
pub fn depth_func_store(func: u32, clear: u32) -> (u64, u32) {
    (re::depth_func::OFFSET, (func & 7) << 25 | clear & 0xff_ffff)
}

/// A depth/stencil pixel as the engine keeps it, in a buffer of its own: stencil in bits 31:24, depth in 23:0 (inferred from the
/// specification's figure, crime 2698e9eb), big-endian by byte address.
pub const DEPTH_CLEAR: u32 = 0x00ff_ffff;

/// The little-endian integer to store at an 8-byte-aligned offset of a depth tile to leave two pixels of `word`.
pub fn depth_pair(rule: Rule, word: u32) -> u64 {
    let b = word.to_be_bytes();
    rule.ram_store(0, &[b[0], b[1], b[2], b[3], b[0], b[1], b[2], b[3]]).1
}

/// The depth buffer's grid of 128 by 128 pixel tiles for a screen: tiles across, tile rows.
pub fn depth_grid(width: u32, height: u32) -> (u32, u32) {
    (width.div_ceil(128), height.div_ceil(128))
}

/// The engine's translation tables hold 16 tiles a row and 16 rows, 256 entries (established, crime 2698e9eb).
pub const TABLE_SIDE: u32 = 16;

/// Loads translation group C, the depth buffer's (the driver's choice, a software expectation: no register names the group), with
/// `tile_phys` of a `across` by `rows` tile grid. A grid beyond the table's 16 by 16 stores nothing and returns `false`.
pub fn load_depth_table<I: Io>(io: &mut I, rule: Rule, across: u32, rows: u32, tile_phys: impl Fn(u32) -> u32) -> bool {
    if across > TABLE_SIDE || rows > TABLE_SIDE {
        return false;
    }
    for ty in 0..rows {
        for g in 0..4 {
            let entry = |tx: u32| if tx < across { re::tlbtile::valid::set(0, 1) | tile_phys(ty * across + tx) >> re::TLB_TILE_SHIFT } else { 0 };
            let v = (0..4).fold(0u64, |v, k| v << 16 | entry(4 * g + k) as u64);
            rule.write64(io, RE_BASE + re::tlb_fb_c::OFFSET + 8 * (4 * ty + g) as u64, v);
        }
    }
    true
}

#[cfg(test)]
extern crate std;

#[cfg(test)]
mod tests {
    use super::*;
    use std::vec::Vec;

    /// Every engine store the chip saw, as (offset, width, value) with the rule undone.
    struct Fake {
        rule: Rule,
        log: Vec<(u64, u8, u64)>,
    }

    impl Io for Fake {
        fn io_read(&mut self, _: u64, _: u8) -> u64 {
            unreachable!("no read")
        }
        fn io_write(&mut self, pa: u64, bytes: u8, v: u64) {
            let (off, v) = match (self.rule, bytes) {
                (Rule::Reversed, 8) => (pa - RE_BASE, v.swap_bytes()),
                (Rule::PassThrough, 8) => (pa - RE_BASE, v),
                (Rule::Reversed, 4) => (pa - RE_BASE, (v as u32).swap_bytes() as u64),
                (Rule::PassThrough, 4) => ((pa - RE_BASE) ^ 4, v),
                _ => panic!("store of {bytes} bytes at {pa:#x}"),
            };
            assert!(bytes == 4 || off % 8 == 0, "unaligned doubleword {off:#x}");
            self.log.push((off, bytes, v));
        }
        fn sync(&mut self) {}
    }

    fn v(x: f32, y: f32, z: f32, rgba: [f32; 4]) -> Vertex {
        Vertex { x, y, z, rgba }
    }

    fn run(s: &Setup, rule: Rule) -> Vec<(u64, u8, u64)> {
        let mut f = Fake { rule, log: Vec::new() };
        emit(&mut f, rule, s);
        f.log
    }

    fn offs(s: &Setup) -> Vec<u64> {
        s.stores().iter().map(|w| w.off).collect()
    }

    const RED: [f32; 4] = [255.0, 0.0, 0.0, 255.0];
    const BLACK: [f32; 4] = [0.0, 0.0, 0.0, 255.0];

    #[test]
    fn a_flat_triangle_is_primitive_three_sorted_vertex_pairs_and_the_colour_through_the_start_alias() {
        // given out of order: sorted by y they are (10, 20), (30, 20) and (10, 40.5)
        let t = [v(10.0, 40.5, 0.0, RED), v(10.0, 20.0, 0.0, RED), v(30.0, 20.0, 0.0, RED)];
        let s = setup(&t, Shading::Flat([255.0, 128.0, 7.9, 255.0]), ZMode::Off).unwrap();
        let bias = re::VTX_TRI_BASE;
        // x1 - x3 is zero and D is 410: edge type 0
        let want = [
            (0x2060, 4, 0x0200_0000u64),
            (0x2080, 8, ((bias + 640) as u64) << 32 | (bias + 1280) as u64),
            (0x2088, 8, ((bias + 1920) as u64) << 32 | (bias + 1280) as u64),
            (0x2090, 8, ((bias + 640) as u64) << 32 | (bias + 2592) as u64),
            (0x28d0, 4, 0xff80_07ff),
        ];
        assert_eq!(s.stores().iter().map(|w| (w.off, w.width, w.v)).collect::<Vec<_>>(), want);
        assert_eq!(s.draw_mode, 0x0040_0078);
        for rule in [Rule::Reversed, Rule::PassThrough] {
            assert_eq!(run(&s, rule), want, "the same stores reach the chip under either rule");
        }
    }

    #[test]
    fn the_edge_type_follows_the_sign_of_x1_minus_x3_and_of_the_area_term_and_a_zero_area_draws_nothing() {
        // crime opengl.md "Triangle set-up": V1, V2, V3 sorted by y; one triangle for each row of the table
        let prim = |t: [Vertex; 3]| setup(&t, Shading::Flat(RED), ZMode::Off).unwrap().stores()[0].v;
        let p = |x, y| v(x, y, 0.0, RED);
        // each triangle is given back to front, so the sort has to put it right
        assert_eq!(prim([p(10.0, 40.0), p(30.0, 30.0), p(10.0, 20.0)]), 0x0200_0000, "x1 - x3 = 0, D > 0");
        assert_eq!(prim([p(10.0, 20.0), p(0.0, 10.0), p(0.0, 0.0)]), 0x0201_0000, "x1 - x3 < 0, D < 0");
        assert_eq!(prim([p(10.0, 20.0), p(10.0, 10.0), p(0.0, 0.0)]), 0x0202_0000, "x1 - x3 < 0, D > 0");
        assert_eq!(prim([p(0.0, 20.0), p(0.0, 10.0), p(10.0, 0.0)]), 0x0203_0000, "x1 - x3 > 0, D < 0");
        // collinear: D = 0
        assert!(setup(&[p(0.0, 0.0), p(5.0, 5.0), p(10.0, 10.0)], Shading::Flat(RED), ZMode::Off).is_none());
    }

    #[test]
    fn the_start_vertex_is_v1_for_the_top_to_bottom_edges() {
        // edge type 2: V1 = (0.5, 0.5) red 255, then two black vertices; red falls 25.5 a pixel along x and the start is at the
        // corner (0, 0): 255 + 25.5 * 0.5 = 267.75, times 4096
        let t = [v(0.5, 0.5, 0.0, RED), v(10.5, 10.5, 0.0, BLACK), v(10.5, 20.5, 0.0, BLACK)];
        let s = setup(&t, Shading::Smooth, ZMode::Off).unwrap();
        assert_eq!(s.stores()[0].v, 0x0202_0000);
        assert_eq!(s.stores().iter().find(|w| w.off == 0x20e0).unwrap().v as u32, 1_096_704);
    }

    #[test]
    fn a_gouraud_triangle_with_z_steps_red_across_x_and_depth_across_x_and_commits_through_the_zs_alias() {
        // red 0 to 255 along x over 16 pixels, z 0 to 0.5 along x; both flat along y
        let t = [v(0.0, 0.0, 0.0, BLACK), v(16.0, 0.0, 0.5, RED), v(0.0, 16.0, 0.0, BLACK)];
        let s = setup(&t, Shading::Smooth, ZMode::Write).unwrap();
        assert_eq!(s.draw_mode, 0x0041_007e);
        assert_eq!(offs(&s), [0x2060, 0x2080, 0x2088, 0x2090, 0x20f0, 0x20f8, 0x20f4, 0x20fc, 0x20e0, 0x20e4, 0x2100, 0x2108, 0x21d0, 0x21d8, 0x20e8, 0x29c8]);
        let st = |o: u64| *s.stores().iter().find(|w| w.off == o).unwrap();
        // word stores for the shade registers, doublewords for the depth ones
        for o in [0x2060, 0x20f0, 0x20e0, 0x20e8] {
            assert_eq!(st(o).width, 4, "{o:#x}");
        }
        for o in [0x2080, 0x21d0, 0x21d8, 0x29c8] {
            assert_eq!(st(o).width, 8, "{o:#x}");
        }
        // red slope 255 * 4096 / 16; the start vertex V3 is (0, 16) with no red and no depth
        assert_eq!(st(0x20f0).v, 65280);
        assert_eq!(st(0x20f8).v, 0);
        assert_eq!(st(0x20e0).v, 0);
        // window z of 0.5 is 2^29 (0x3fffffff rounds to 2^30 in single precision); times 64 over 16 pixels is 2^31
        assert_eq!(st(0x21d0).v, 1 << 31);
        assert_eq!(st(0x21d8).v, 0);
        assert_eq!(st(0x29c8).v, 0);
        let rule_stores = |rule| run(&s, rule).iter().map(|w| w.2).collect::<Vec<_>>();
        assert_eq!(rule_stores(Rule::Reversed), rule_stores(Rule::PassThrough));
    }

    #[test]
    fn the_commit_register_of_each_routine_is_the_last_store() {
        let t = [v(0.0, 0.0, 0.0, BLACK), v(16.0, 0.0, 0.5, RED), v(0.0, 16.0, 0.0, BLACK)];
        let last = |sh, z| *setup(&t, sh, z).unwrap().stores().last().unwrap();
        assert_eq!((last(Shading::Flat(RED), ZMode::Off).off, last(Shading::Flat(RED), ZMode::Off).width), (0x28d0, 4));
        assert_eq!((last(Shading::Flat(RED), ZMode::Write).off, last(Shading::Flat(RED), ZMode::Write).width), (0x28d0, 4));
        assert_eq!(offs(&setup(&t, Shading::Flat(RED), ZMode::Write).unwrap()), [0x2060, 0x2080, 0x2088, 0x2090, 0x21d0, 0x21d8, 0x21c8, 0x28d0]);
        assert_eq!(last(Shading::Smooth, ZMode::Off).off, 0x28e8);
        assert_eq!(last(Shading::Smooth, ZMode::Write).off, 0x29c8);
    }

    #[test]
    fn the_shade_and_depth_starts_are_at_the_whole_pixel_corner_of_the_start_vertex() {
        let t = [v(10.5, 10.5, 0.0, BLACK), v(26.5, 10.5, 0.0, RED), v(10.5, 26.5, 0.0, BLACK)];
        let s = setup(&t, Shading::Smooth, ZMode::Off).unwrap();
        // the start vertex is V3 (edge 0), black: 0.5 pixel left of it at 255/16 per pixel is -7.96875, times 4096, truncated
        let rs = s.stores().iter().find(|w| w.off == 0x20e0).unwrap().v;
        assert_eq!(rs as u32 as i32, -32640);
    }

    #[test]
    fn the_depth_clear_draw_mode_carries_only_the_saved_scissor_bit() {
        let mode = |draw: u32| {
            let (w, n) = clear_depth_stores([0, 0, 8, 8], 0, 1 << 25, draw);
            w[..n].iter().find(|s| s.off == 0x2018).unwrap().v
        };
        // bit 20 comes from the saved word; every other bit of it, the depth test and the colour bits included, is dropped
        assert_eq!(mode(0x0000_0000), 0x0040_0006);
        assert_eq!(mode(0x0010_0000), 0x0050_0006);
        assert_eq!(mode(0xffef_ffff), 0x0040_0006);
    }

    #[test]
    fn winoffset_is_the_window_origin_less_the_vertex_bias_in_each_half() {
        assert_eq!(win_offset(0, 0), 0xf000_f000);
        assert_eq!(win_offset(256, 256), 0xf100_f100);
        assert_eq!(win_offset(300, 128), 0xf12c_f080);
        // a window partly off the left edge: -8 - 4096 as 16 bits
        assert_eq!(win_offset(-8, 0), 0xeff8_f000);
    }

    #[test]
    fn a_triangle_with_no_area_is_not_drawn() {
        let t = [v(0.0, 0.0, 0.0, RED), v(5.0, 5.0, 0.0, RED), v(10.0, 10.0, 0.0, RED)];
        assert_eq!(setup(&t, Shading::Smooth, ZMode::Write), None);
    }

    #[test]
    fn a_sliver_with_no_area_on_the_engines_sixty_fourth_pixel_grid_is_not_drawn() {
        // the middle vertex is 0.004 off the line, less than half a 64th: the engine is sent three collinear points
        let t = [v(0.0, 0.0, 0.0, RED), v(100.0, 0.004, 0.0, RED), v(200.0, 0.0, 0.0, RED)];
        assert_eq!(setup(&t, Shading::Flat(RED), ZMode::Off), None);
        // one 64th off the line has area
        let t = [v(0.0, 0.0, 0.0, RED), v(100.0, 0.016, 0.0, RED), v(200.0, 0.0, 0.0, RED)];
        assert!(setup(&t, Shading::Flat(RED), ZMode::Off).is_some());
    }

    #[test]
    fn the_start_is_taken_at_the_pixel_the_engine_sees_after_the_vertex_is_snapped() {
        // 9.999 is the engine's 10.0, whose whole-pixel corner is 10, not 9: the start vertex's red is the start as it stands
        let t = [v(9.999, 9.999, 0.0, RED), v(26.0, 26.0, 0.0, BLACK), v(26.0, 40.0, 0.0, BLACK)];
        let s = setup(&t, Shading::Smooth, ZMode::Off).unwrap();
        assert_eq!(s.stores().iter().find(|w| w.off == 0x20e0).unwrap().v as u32, 255 * 4096);
    }

    #[test]
    fn the_depth_function_is_the_one_word_store_and_the_clear_value_has_24_bits() {
        // glDepthFunc(GL_LESS) is 1; glClearDepth(1.0) is 0xffffff
        assert_eq!(depth_func_store(1, DEPTH_CLEAR), (0x21c0, 0x0200_0000 | 0xff_ffff));
        assert_eq!(depth_func_store(0x1f, 0xff00_0001), (0x21c0, 7 << 25 | 1));
    }

    #[test]
    fn the_depth_write_mask_is_drawmode_bit_1_and_the_depth_test_bit_2() {
        let t = [v(0.0, 0.0, 0.0, BLACK), v(16.0, 0.0, 0.5, RED), v(0.0, 16.0, 0.0, BLACK)];
        let (off, rw, rwrite) = (draw_mode(false, ZMode::Off), setup(&t, Shading::Flat(RED), ZMode::ReadOnly).unwrap(), setup(&t, Shading::Flat(RED), ZMode::Write).unwrap());
        assert_eq!((off, rw.draw_mode, rwrite.draw_mode), (0x0040_0078, 0x0040_007c, 0x0040_007e));
        // the stores are the same: the mask only changes whether a passing fragment writes its depth
        assert_eq!(rw.stores(), rwrite.stores());
        assert_eq!(draw_mode(true, ZMode::ReadOnly), 0x0041_007c);
    }

    #[test]
    fn every_gl_depth_function_is_its_code_from_never_in_bits_27_to_25() {
        // NEVER, LESS, EQUAL, LEQUAL, GREATER, NOTEQUAL, GEQUAL, ALWAYS are 0 to 7 (crime `pixel-arithmetic.md`, "The depth buffer and the test")
        let words: std::vec::Vec<u32> = (0..8).map(|f| depth_func_store(f, DEPTH_CLEAR).1).collect();
        assert_eq!(words, [0x00ff_ffff, 0x02ff_ffff, 0x04ff_ffff, 0x06ff_ffff, 0x08ff_ffff, 0x0aff_ffff, 0x0cff_ffff, 0x0eff_ffff]);
    }

    #[test]
    fn a_cleared_depth_pixel_pair_reads_back_as_ffffff_big_endian_under_each_rule() {
        assert_eq!(depth_pair(Rule::Reversed, DEPTH_CLEAR), 0xffff_ff00_ffff_ff00);
        assert_eq!(depth_pair(Rule::PassThrough, DEPTH_CLEAR), 0x00ff_ffff_00ff_ffff);
    }

    #[test]
    fn the_depth_table_is_translation_group_c() {
        let mut f = Fake { rule: Rule::PassThrough, log: Vec::new() };
        assert!(load_depth_table(&mut f, Rule::PassThrough, 10, 8, |t| 0x0300_0000 + t * 0x10000));
        assert_eq!(f.log.len(), 8 * 4);
        assert_eq!(f.log[0], (0x1400, 8, 0x8300_8301_8302_8303));
        assert_eq!(f.log[2].2, 0x8308_8309_0000_0000);
    }

    #[test]
    fn a_depth_grid_wider_or_taller_than_the_table_is_refused_without_a_store() {
        for (across, rows) in [(17, 1), (1, 17), (32, 32)] {
            let mut f = Fake { rule: Rule::PassThrough, log: Vec::new() };
            assert!(!load_depth_table(&mut f, Rule::PassThrough, across, rows, |t| t << 16), "{across} by {rows}");
            assert!(f.log.is_empty());
        }
        let mut f = Fake { rule: Rule::PassThrough, log: Vec::new() };
        assert!(load_depth_table(&mut f, Rule::PassThrough, 16, 16, |t| t << 16), "the whole table fits");
        assert_eq!(f.log.len(), 16 * 4);
    }

    #[test]
    fn every_mode_the_miniport_offers_has_a_depth_grid_the_table_holds() {
        for i in 0..gbe::mode::MODE_COUNT {
            let f = gbe::mode::mode(i).format;
            let (across, rows) = depth_grid(f.width, f.height);
            assert!(across <= TABLE_SIDE && rows <= TABLE_SIDE, "mode {i}: {} by {}", f.width, f.height);
        }
    }

    fn tv(s: f32, t: f32, q: f32) -> TexVertex {
        TexVertex { s, t, q }
    }

    /// V1 (0, 0), V2 (16, 0), V3 (0, 16): edge type 0 with the start at V3, whose corner is the vertex itself.
    fn corner() -> [Vertex; 3] {
        [v(0.0, 0.0, 0.0, BLACK), v(16.0, 0.0, 0.5, RED), v(0.0, 16.0, 0.0, BLACK)]
    }

    fn map(v: [TexVertex; 3], repeat: [bool; 2]) -> TexMap {
        TexMap { v, repeat }
    }

    fn at(s: &Setup, off: u64) -> Store {
        *s.stores().iter().find(|w| w.off == off).unwrap()
    }

    const TWO43: u64 = 1 << 43;

    #[test]
    fn a_textured_flat_triangle_sets_the_colour_without_committing_then_the_texture_and_commits_through_qs() {
        // s runs 0 to 1 along x and t 0 to 1 along y over 16 pixels; q is 1 everywhere
        let m = map([tv(0.0, 0.0, 1.0), tv(1.0, 0.0, 1.0), tv(0.0, 1.0, 1.0)], [false, false]);
        let s = setup_textured(&corner(), &m, Shading::Flat(RED), ZMode::Off).unwrap();
        assert_eq!(offs(&s), [0x2060, 0x2080, 0x2088, 0x2090, 0x20d0, 0x2134, 0x2120, 0x2128, 0x2138, 0x2140, 0x2148, 0x2150, 0x2158, 0x215c, 0x2930]);
        let widths: Vec<u8> = s.stores().iter().map(|w| w.width).collect();
        assert_eq!(widths, [4, 8, 8, 8, 4, 4, 8, 8, 8, 8, 8, 8, 4, 4, 4]);
        assert_eq!(s.draw_mode, 0x0040_8078, "the texture bit is DrawMode bit 15");
        assert_eq!(at(&s, 0x2134).v, 0, "no coordinate is flagged");
        // the start vertex V3 has s = 0 and t = 1; the starts carry the half-unit 2048
        assert_eq!(at(&s, 0x2120).v, 2048);
        assert_eq!(at(&s, 0x2128).v, TWO43 + 2048);
        // one unit over 16 pixels: 2^43 / 16 along x for s and along y for t
        assert_eq!((at(&s, 0x2138).v, at(&s, 0x2140).v), (TWO43 / 16, 0));
        assert_eq!((at(&s, 0x2148).v, at(&s, 0x2150).v), (0, TWO43 / 16));
        // 1/w is 2^29 with the half-unit and no slope
        assert_eq!((at(&s, 0x2930).v, at(&s, 0x2158).v, at(&s, 0x215c).v), ((1 << 29) + 2048, 0, 0));
        for rule in [Rule::Reversed, Rule::PassThrough] {
            let log = run(&s, rule);
            assert_eq!(log.len(), 15);
            assert_eq!(log.iter().map(|w| w.2).collect::<Vec<_>>(), s.stores().iter().map(|w| w.v).collect::<Vec<_>>());
        }
    }

    #[test]
    fn only_the_last_store_of_a_textured_triangle_commits_whatever_the_shading_and_depth() {
        let m = map([tv(0.0, 0.0, 1.0), tv(1.0, 0.0, 1.0), tv(0.0, 1.0, 1.0)], [true, true]);
        for shading in [Shading::Flat(RED), Shading::Smooth] {
            for z in [ZMode::Off, ZMode::Write, ZMode::ReadOnly] {
                let s = setup_textured(&corner(), &m, shading, z).unwrap();
                let go = s.stores().iter().map(|w| w.off & 0x800 != 0).collect::<Vec<_>>();
                assert_eq!(go.iter().filter(|&&g| g).count(), 1, "{shading:?} {z:?}");
                assert_eq!(s.stores().last().unwrap().off, 0x2930);
                assert_eq!(s.draw_mode, draw_mode(matches!(shading, Shading::Smooth), z) | 1 << 15);
            }
        }
        // the shade and depth stores are the untextured triangle's, less the commit
        let plain = setup(&corner(), Shading::Smooth, ZMode::Write).unwrap();
        let tex = setup_textured(&corner(), &m, Shading::Smooth, ZMode::Write).unwrap();
        let strip = |s: &Setup| s.stores().iter().map(|w| (w.off & !0x800, w.width, w.v)).collect::<Vec<_>>();
        assert_eq!(strip(&tex)[..strip(&plain).len()], strip(&plain)[..]);
    }

    #[test]
    fn the_texture_coordinates_follow_their_vertices_through_the_sort() {
        // three distinct rows, so the sort has to move them; every order of the same triangle gives the same stores
        let p = [v(10.0, 2.0, 0.2, RED), v(30.0, 10.0, 0.4, BLACK), v(0.0, 20.0, 0.6, RED)];
        let c = [tv(0.1, 0.9, 1.0), tv(0.6, 0.3, 0.5), tv(0.8, 0.5, 0.25)];
        let want = setup_textured(&p, &map(c, [false, false]), Shading::Smooth, ZMode::Write).unwrap();
        for order in [[0, 2, 1], [1, 0, 2], [1, 2, 0], [2, 0, 1], [2, 1, 0]] {
            let (pp, cc) = (order.map(|i| p[i]), order.map(|i| c[i]));
            let got = setup_textured(&pp, &map(cc, [false, false]), Shading::Smooth, ZMode::Write).unwrap();
            assert_eq!(got.stores(), want.stores(), "{order:?}");
        }
    }

    #[test]
    fn the_steppers_are_the_plane_through_the_three_vertices_in_perspective() {
        // 1/w halves along x (1 at V1, 0.5 at V2) and s/w = s * q: s is 0, 1, 0 so s/w is 0, 0.5, 0
        let m = map([tv(0.0, 0.0, 1.0), tv(1.0, 0.0, 0.5), tv(0.0, 0.0, 1.0)], [false, false]);
        let s = setup_textured(&corner(), &m, Shading::Flat(RED), ZMode::Off).unwrap();
        assert_eq!(at(&s, 0x2138).v as i64, (TWO43 / 32) as i64);
        assert_eq!(at(&s, 0x2158).v as u32 as i32, -((1 << 29) / 32), "q falls by 0.5 over 16 pixels");
        // the start vertex is V3: s/w = 0, 1/w = 1
        assert_eq!(at(&s, 0x2120).v, 2048);
        assert_eq!(at(&s, 0x2930).v, (1 << 29) + 2048);
    }

    #[test]
    fn a_negative_slope_is_stored_as_a_twos_complement_doubleword_truncated_toward_zero() {
        // s falls from 1 at V1 to 0 at V2 along x: slope -1/16, and the start vertex V3 has s = 1
        let m = map([tv(1.0, 0.0, 1.0), tv(0.0, 0.0, 1.0), tv(1.0, 0.0, 1.0)], [false, false]);
        let s = setup_textured(&corner(), &m, Shading::Flat(RED), ZMode::Off).unwrap();
        assert_eq!(at(&s, 0x2138).v as i64, -((TWO43 / 16) as i64));
        assert_eq!(at(&s, 0x2120).v, TWO43 + 2048);
    }

    #[test]
    fn a_repeating_coordinate_is_moved_down_so_its_smallest_value_lies_between_one_and_two() {
        // s is 5.5 everywhere: four repeats down is 1.5
        let c = [tv(5.5, 0.0, 1.0); 3];
        let rep = setup_textured(&corner(), &map(c, [true, false]), Shading::Flat(RED), ZMode::Off).unwrap();
        assert_eq!(at(&rep, 0x2120).v, TWO43 + TWO43 / 2 + 2048);
        // clamped it is left alone
        let clamp = setup_textured(&corner(), &map(c, [false, false]), Shading::Flat(RED), ZMode::Off).unwrap();
        assert_eq!(at(&clamp, 0x2120).v, 5 * TWO43 + TWO43 / 2 + 2048);
        // a negative coordinate repeats too: -2.25 is 3 repeats up, 0.75 + 1 = 1.75
        let neg = setup_textured(&corner(), &map([tv(-2.25, 0.0, 1.0); 3], [true, true]), Shading::Flat(RED), ZMode::Off).unwrap();
        assert_eq!(at(&neg, 0x2120).v, TWO43 + TWO43 * 3 / 4 + 2048);
    }

    #[test]
    fn values_outside_the_steppers_room_are_scaled_down_together_so_the_coordinate_they_divide_to_is_unchanged() {
        // 1/w of 8 is past the register's room (under 4 at 2^29): all three are quartered, s/w = 4 becomes 1 and q becomes 2
        let m = map([tv(0.5, 0.0, 8.0); 3], [false, false]);
        let s = setup_textured(&corner(), &m, Shading::Flat(RED), ZMode::Off).unwrap();
        assert_eq!(at(&s, 0x2120).v, TWO43 + 2048);
        assert_eq!(at(&s, 0x2930).v, (1 << 30) + 2048);
        // s / q is still 0.5 before the half-units
        assert_eq!((at(&s, 0x2120).v - 2048) as f64 / TWO43 as f64 / (((at(&s, 0x2930).v - 2048) as f64) / (1u64 << 29) as f64), 0.5);
        // a clamped coordinate far out of range is scaled too, not wrapped: s = 100 with q = 1 is 100 / 16 = 6.25 at 1/16
        let far = setup_textured(&corner(), &map([tv(100.0, 0.0, 1.0); 3], [false, false]), Shading::Flat(RED), ZMode::Off).unwrap();
        assert!((at(&far, 0x2120).v - 2048) as i64 <= (6.0 * TWO43 as f64) as i64);
        assert!(at(&far, 0x2120).v > TWO43);
    }

    #[test]
    fn a_vertex_with_no_positive_finite_reciprocal_w_or_a_coordinate_that_is_not_finite_draws_nothing() {
        let ok = [tv(0.0, 0.0, 1.0); 3];
        for bad in [tv(0.0, 0.0, 0.0), tv(0.0, 0.0, -1.0), tv(0.0, 0.0, f32::NAN), tv(0.0, 0.0, f32::INFINITY), tv(f32::NAN, 0.0, 1.0), tv(0.0, f32::INFINITY, 1.0)] {
            for i in 0..3 {
                let mut c = ok;
                c[i] = bad;
                assert_eq!(setup_textured(&corner(), &map(c, [false, false]), Shading::Flat(RED), ZMode::Off), None, "{bad:?} at {i}");
            }
        }
        assert!(setup_textured(&corner(), &map(ok, [false, false]), Shading::Flat(RED), ZMode::Off).is_some());
    }

    #[test]
    fn a_textured_triangle_with_no_area_is_not_drawn_either() {
        let t = [v(0.0, 0.0, 0.0, RED), v(5.0, 5.0, 0.0, RED), v(10.0, 10.0, 0.0, RED)];
        assert_eq!(setup_textured(&t, &map([tv(0.0, 0.0, 1.0); 3], [false, false]), Shading::Smooth, ZMode::Off), None);
    }
}
