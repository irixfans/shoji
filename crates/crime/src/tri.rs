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
const DM_DEPTH: u32 = 0x6;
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
    w: [Store; 20],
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
    start: usize,
}

impl Plane {
    fn new(v: &[Vertex; 3], start: usize, area: f32) -> Plane {
        Plane { at: [floor(v[start].x) - v[start].x, floor(v[start].y) - v[start].y], area, start }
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

/// `DrawMode` for a triangle.
pub const fn draw_mode(shading_smooth: bool, depth: bool) -> u32 {
    DM_GL | DM_BYTES | if shading_smooth { DM_SHADE } else { 0 } | if depth { DM_DEPTH } else { 0 }
}

/// The stores for one triangle, or `None` when it has no area on the engine's 1/64 grid; the vertices are snapped first, so D
/// and the starts are those of the points sent. Order and commit as crime `opengl.md`, "Driver first-slice facts" (24123b8).
pub fn setup(v: &[Vertex; 3], shading: Shading, depth: bool) -> Option<Setup> {
    if v.iter().any(|p| p.x.is_nan() || p.y.is_nan()) {
        return None;
    }
    let mut t = v.map(|p| Vertex { x: snap(p.x) as f32 / 64.0, y: snap(p.y) as f32 / 64.0, ..p });
    // strict less-than compares, so equal y keeps the order given
    if t[1].y < t[0].y {
        t.swap(0, 1);
    }
    if t[2].y < t[1].y {
        t.swap(1, 2);
    }
    if t[1].y < t[0].y {
        t.swap(0, 1);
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
    let plane = Plane::new(&t, start, d as f32 / 4096.0);
    let smooth = matches!(shading, Shading::Smooth);
    let mut s = Setup { draw_mode: draw_mode(smooth, depth), n: 0, w: [Store { off: 0, width: 4, v: 0 }; 20] };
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
            s.w32(re::fg_color::OFFSET | START, fg);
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
                s.w64(re::depth_zs::OFFSET | START, zs);
            } else {
                s.w32(bs | START, st[2]);
            }
        }
    }
    Some(s)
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

/// A depth/stencil pixel as the engine keeps it: stencil in bits 31:24, depth in 23:0, big-endian by byte address.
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

/// Loads translation group C, the depth buffer's, with `tiles` (physical addresses) of a `across` by `rows` tile grid.
pub fn load_depth_table<I: Io>(io: &mut I, rule: Rule, across: u32, rows: u32, tile_phys: impl Fn(u32) -> u32) {
    for ty in 0..rows {
        for g in 0..4 {
            let entry = |tx: u32| if tx < across { re::tlbtile::valid::set(0, 1) | tile_phys(ty * across + tx) >> re::TLB_TILE_SHIFT } else { 0 };
            let v = (0..4).fold(0u64, |v, k| v << 16 | entry(4 * g + k) as u64);
            rule.write64(io, RE_BASE + re::tlb_fb_c::OFFSET + 8 * (4 * ty + g) as u64, v);
        }
    }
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
        let s = setup(&t, Shading::Flat([255.0, 128.0, 7.9, 255.0]), false).unwrap();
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
        let prim = |t: [Vertex; 3]| setup(&t, Shading::Flat(RED), false).unwrap().stores()[0].v;
        let p = |x, y| v(x, y, 0.0, RED);
        // each triangle is given back to front, so the sort has to put it right
        assert_eq!(prim([p(10.0, 40.0), p(30.0, 30.0), p(10.0, 20.0)]), 0x0200_0000, "x1 - x3 = 0, D > 0");
        assert_eq!(prim([p(10.0, 20.0), p(0.0, 10.0), p(0.0, 0.0)]), 0x0201_0000, "x1 - x3 < 0, D < 0");
        assert_eq!(prim([p(10.0, 20.0), p(10.0, 10.0), p(0.0, 0.0)]), 0x0202_0000, "x1 - x3 < 0, D > 0");
        assert_eq!(prim([p(0.0, 20.0), p(0.0, 10.0), p(10.0, 0.0)]), 0x0203_0000, "x1 - x3 > 0, D < 0");
        // collinear: D = 0
        assert!(setup(&[p(0.0, 0.0), p(5.0, 5.0), p(10.0, 10.0)], Shading::Flat(RED), false).is_none());
    }

    #[test]
    fn the_start_vertex_is_v1_for_the_top_to_bottom_edges() {
        // edge type 2: V1 = (0.5, 0.5) red 255, then two black vertices; red falls 25.5 a pixel along x and the start is at the
        // corner (0, 0): 255 + 25.5 * 0.5 = 267.75, times 4096
        let t = [v(0.5, 0.5, 0.0, RED), v(10.5, 10.5, 0.0, BLACK), v(10.5, 20.5, 0.0, BLACK)];
        let s = setup(&t, Shading::Smooth, false).unwrap();
        assert_eq!(s.stores()[0].v, 0x0202_0000);
        assert_eq!(s.stores().iter().find(|w| w.off == 0x20e0).unwrap().v as u32, 1_096_704);
    }

    #[test]
    fn a_gouraud_triangle_with_z_steps_red_across_x_and_depth_across_x_and_commits_through_the_zs_alias() {
        // red 0 to 255 along x over 16 pixels, z 0 to 0.5 along x; both flat along y
        let t = [v(0.0, 0.0, 0.0, BLACK), v(16.0, 0.0, 0.5, RED), v(0.0, 16.0, 0.0, BLACK)];
        let s = setup(&t, Shading::Smooth, true).unwrap();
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
        assert_eq!((last(Shading::Flat(RED), false).off, last(Shading::Flat(RED), false).width), (0x28d0, 4));
        assert_eq!((last(Shading::Flat(RED), true).off, last(Shading::Flat(RED), true).width), (0x28d0, 4));
        assert_eq!(offs(&setup(&t, Shading::Flat(RED), true).unwrap()), [0x2060, 0x2080, 0x2088, 0x2090, 0x21d0, 0x21d8, 0x21c8, 0x28d0]);
        assert_eq!(last(Shading::Smooth, false).off, 0x28e8);
        assert_eq!(last(Shading::Smooth, true).off, 0x29c8);
    }

    #[test]
    fn the_shade_and_depth_starts_are_at_the_whole_pixel_corner_of_the_start_vertex() {
        let t = [v(10.5, 10.5, 0.0, BLACK), v(26.5, 10.5, 0.0, RED), v(10.5, 26.5, 0.0, BLACK)];
        let s = setup(&t, Shading::Smooth, false).unwrap();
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
        assert_eq!(setup(&t, Shading::Smooth, true), None);
    }

    #[test]
    fn a_sliver_with_no_area_on_the_engines_sixty_fourth_pixel_grid_is_not_drawn() {
        // the middle vertex is 0.004 off the line, less than half a 64th: the engine is sent three collinear points
        let t = [v(0.0, 0.0, 0.0, RED), v(100.0, 0.004, 0.0, RED), v(200.0, 0.0, 0.0, RED)];
        assert_eq!(setup(&t, Shading::Flat(RED), false), None);
        // one 64th off the line has area
        let t = [v(0.0, 0.0, 0.0, RED), v(100.0, 0.016, 0.0, RED), v(200.0, 0.0, 0.0, RED)];
        assert!(setup(&t, Shading::Flat(RED), false).is_some());
    }

    #[test]
    fn the_start_is_taken_at_the_pixel_the_engine_sees_after_the_vertex_is_snapped() {
        // 9.999 is the engine's 10.0, whose whole-pixel corner is 10, not 9: the start vertex's red is the start as it stands
        let t = [v(9.999, 9.999, 0.0, RED), v(26.0, 26.0, 0.0, BLACK), v(26.0, 40.0, 0.0, BLACK)];
        let s = setup(&t, Shading::Smooth, false).unwrap();
        assert_eq!(s.stores().iter().find(|w| w.off == 0x20e0).unwrap().v as u32, 255 * 4096);
    }

    #[test]
    fn the_depth_function_is_the_one_word_store_and_the_clear_value_has_24_bits() {
        // glDepthFunc(GL_LESS) is 1; glClearDepth(1.0) is 0xffffff
        assert_eq!(depth_func_store(1, DEPTH_CLEAR), (0x21c0, 0x0200_0000 | 0xff_ffff));
        assert_eq!(depth_func_store(0x1f, 0xff00_0001), (0x21c0, 7 << 25 | 1));
    }

    #[test]
    fn a_cleared_depth_pixel_pair_reads_back_as_ffffff_big_endian_under_each_rule() {
        assert_eq!(depth_pair(Rule::Reversed, DEPTH_CLEAR), 0xffff_ff00_ffff_ff00);
        assert_eq!(depth_pair(Rule::PassThrough, DEPTH_CLEAR), 0x00ff_ffff_00ff_ffff);
    }

    #[test]
    fn the_depth_table_is_translation_group_c() {
        let mut f = Fake { rule: Rule::PassThrough, log: Vec::new() };
        load_depth_table(&mut f, Rule::PassThrough, 10, 8, |t| 0x0300_0000 + t * 0x10000);
        assert_eq!(f.log.len(), 8 * 4);
        assert_eq!(f.log[0], (0x1400, 8, 0x8300_8301_8302_8303));
        assert_eq!(f.log[2].2, 0x8308_8309_0000_0000);
    }
}
