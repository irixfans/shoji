//! The OpenGL side of a display driver: the head's pixel formats, the escapes `opengl32` and an ICD use, and the surface the
//! ICD's pixels land on until `DrvSwapBuffers` puts them on the screen. The wire form is in [`wire`] and is plain data,
//! so the host tests cover it; the win32k glue that calls it is in [`crate::nt`].
//!
//! Sources: Microsoft's *OpenGL Installable Client Driver Reference Guide* (`OPENGL_GETINFO`, `OPENGL_CMD`, the pixel
//! format and swap entry points; established) and the 2026-11-27 loader probe in the graphics notebook (the order
//! `opengl32` calls them in; observed). The sub-escapes are ours.

/// What an ICD sends: `ExtEscape(hdc, OPENGL_CMD, ...)` with this header, then the sub-escape's words.
pub mod wire {
    pub const OPENGL_CMD: u32 = 0x1100;
    pub const OPENGL_GETINFO: u32 = 0x1101;
    /// Header: sub-escape, flags, then two pointers win32k fills in (the window and the translation object).
    pub const HEADER: usize = 16;
    /// x, y, w, h: size the surface to the window at that screen position.
    pub const SURFACE: u32 = 0x40;
    /// first row, row count, then that many rows of `w` pixels, top row first; a pixel is red, green, blue, alpha bytes.
    pub const PIXELS: u32 = 0x41;
    /// A run of span-stream ops (`gl-core`'s `span` module), drawn on the screen by the chip.
    pub const STREAM: u32 = 0x42;
    /// `SURFACE`'s optional fifth word: the surface is drawn by `STREAM` ops and holds no pixels of its own.
    pub const SURFACE_STREAM: u32 = 1;
    /// The span stream's op codes.
    pub const SPAN_FILL: u32 = 1;
    pub const SPAN_RUN: u32 = 2;
    /// Whether the display driver's chip draws triangles itself: the escape returns the screen's width | height << 16, or 0 if not.
    pub const ENGINE: u32 = 0x43;
    /// Engine ops: `ENG_CLEAR` is (op, rgba, depth); `ENG_TRI` is (op, flags, then per vertex x, y, z in window coordinates with
    /// row 0 at the bottom and r, g, b, a in 0 to 1, each the bits of an f32).
    pub const ENG_CLEAR: u32 = 3;
    pub const ENG_TRI: u32 = 4;
    pub const ENG_CLEAR_LEN: usize = 3;
    pub const ENG_TRI_LEN: usize = 2 + 3 * 7;
    /// `ENG_TRI`'s flag bits.
    pub const ENG_SMOOTH: u32 = 1;
    pub const ENG_DEPTH: u32 = 2;
    /// With `ENG_DEPTH`: the comparison in bits 4:2 (GL's function less `GL_NEVER`, 0 to 7), and bit 5 set when the depth is not written.
    pub const ENG_DEPTH_FUNC_SHIFT: u32 = 2;
    pub const ENG_DEPTH_FUNC_MASK: u32 = 7 << ENG_DEPTH_FUNC_SHIFT;
    pub const ENG_DEPTH_READ_ONLY: u32 = 1 << 5;
    /// Whether the chip also draws textured triangles from the texture ops below: the escape returns 1 or 0.
    pub const ENGINE_TEXTURES: u32 = 0x44;
    /// Texture ops. A frame that uses textures starts them with `ENG_TEX_RESET`, which frees every texture the chip holds; a
    /// texture is then `ENG_TEX_DEFINE` (op, id, w | h << 16), one `ENG_TEX_ROW` for each of its rows (op | w << 8, id, row,
    /// then w texels, red in the low byte, row 0 the top row of the image) and `ENG_TEX_BIND` (op, id, params) before the
    /// triangles that use it. `ENG_TRI_TEX` is `ENG_TRI` with s, t and 1/w (the bits of an f32 each) after each vertex's colour.
    pub const ENG_TEX_RESET: u32 = 6;
    pub const ENG_TEX_DEFINE: u32 = 7;
    pub const ENG_TEX_ROW: u32 = 8;
    pub const ENG_TEX_BIND: u32 = 9;
    pub const ENG_TRI_TEX: u32 = 10;
    /// `ENG_TEX_ENV` (op, rgba) sets the environment colour a bind with the BLEND function uses, red in bits 31:24, so it goes
    /// before that bind. `ENG_BLEND` (op, on, source factor, destination factor) sets the blend state for the triangles after
    /// it, the factors GL's enumerants; a frame's first triangle is preceded by one.
    pub const ENG_TEX_ENV: u32 = 11;
    pub const ENG_BLEND: u32 = 12;
    pub const ENG_TEX_ENV_LEN: usize = 2;
    pub const ENG_BLEND_LEN: usize = 4;
    pub const ENG_TEX_RESET_LEN: usize = 1;
    pub const ENG_TEX_DEFINE_LEN: usize = 3;
    pub const ENG_TEX_ROW_HEAD: usize = 3;
    pub const ENG_TEX_BIND_LEN: usize = 3;
    pub const ENG_TRI_TEX_LEN: usize = 2 + 3 * 10;
    /// The widest texture row an op may carry.
    pub const ENG_TEX_MAX_ROW: usize = 256;
    /// `ENG_TEX_BIND`'s params: bit 0 minification and bit 1 magnification linear (else nearest), bit 2 and bit 3 repeat s and t
    /// (else clamp to the edge), and the environment function in bits 5:4 (0 modulate, 1 decal, 2 blend, 3 replace).
    pub const TEX_MIN_LINEAR: u32 = 1;
    pub const TEX_MAG_LINEAR: u32 = 2;
    pub const TEX_REPEAT_S: u32 = 4;
    pub const TEX_REPEAT_T: u32 = 8;
    pub const TEX_FUNC_SHIFT: u32 = 4;
    pub const TEX_FUNC_MASK: u32 = 3 << TEX_FUNC_SHIFT;
    /// Command words for a board that runs the GL stream itself (IMPACT): the body is the words, little-endian, whole commands
    /// only, at most `MAX_TOKEN_WORDS`. The escape returns 1 when the chip took them and -1 when it refused them.
    pub const TOKENS: u32 = 0x45;
    pub const MAX_TOKEN_WORDS: usize = 1024;
    /// A head's own sub-escapes (create a context, submit a run) are numbered from here to `HEAD_LAST`; the head's chip answers them.
    pub const HEAD_FIRST: u32 = 0x60;
    pub const HEAD_LAST: u32 = 0xff;
    /// The answers of `TOKENS` and of the head sub-escapes that follow SGI's: done, a bad argument or a given-up board.
    pub const DONE: i32 = 1;
    pub const BAD: i32 = -1;
    /// A clear of the depth alone over the whole window: (op, depth), the depth as in `ENG_CLEAR`.
    pub const ENG_CLEAR_DEPTH: u32 = 5;
    pub const ENG_CLEAR_DEPTH_LEN: usize = 2;
    /// `ENG_CLEAR`'s depth word when only the colour is cleared.
    pub const NO_DEPTH: u32 = 0xffff_ffff;
    /// Largest surface, in pixels.
    pub const MAX_PIXELS: u32 = 1 << 20;

    pub fn word(b: &[u8], i: usize) -> Option<u32> {
        b.get(i * 4..i * 4 + 4).map(|w| u32::from_le_bytes([w[0], w[1], w[2], w[3]]))
    }
}

pub const PFD_DOUBLEBUFFER: u32 = 1;
pub const PFD_DRAW_TO_WINDOW: u32 = 4;
pub const PFD_SUPPORT_OPENGL: u32 = 0x20;

/// What draws a format's frames: the board, or the CPU path through the surface and `DrvSwapBuffers`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Backend {
    Cpu,
    Board,
}

/// One entry of a head's pixel-format list, the fields of a `PIXELFORMATDESCRIPTOR` that differ between formats. The
/// colour channels are RGBA with (bits, shift) each; the rest of the descriptor is zero.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PixelFormat {
    pub flags: u32,
    pub color_bits: u8,
    pub red: (u8, u8),
    pub green: (u8, u8),
    pub blue: (u8, u8),
    pub alpha: (u8, u8),
    pub depth_bits: u8,
    pub stencil_bits: u8,
    pub backend: Backend,
}

/// Double-buffered RGBA 8888 with a 24-bit depth buffer: the CPU path's format on every head. A device format (neither
/// generic bit set), so `opengl32` hands its calls to the ICD.
pub const CPU_RGBA8888: PixelFormat = PixelFormat {
    flags: PFD_DRAW_TO_WINDOW | PFD_SUPPORT_OPENGL | PFD_DOUBLEBUFFER,
    color_bits: 24,
    red: (8, 0),
    green: (8, 8),
    blue: (8, 16),
    alpha: (8, 24),
    depth_bits: 24,
    stencil_bits: 0,
    backend: Backend::Cpu,
};

/// The list of a head that has no board formats.
pub const CPU_ONLY: &[PixelFormat] = &[CPU_RGBA8888];

/// Writes `f` as a 40-byte `PIXELFORMATDESCRIPTOR` to `out`. False when `out` is too short.
pub fn describe(f: &PixelFormat, out: &mut [u8]) -> bool {
    if out.len() < 40 {
        return false;
    }
    out[..40].fill(0);
    out[0..2].copy_from_slice(&40u16.to_le_bytes());
    out[2..4].copy_from_slice(&1u16.to_le_bytes());
    out[4..8].copy_from_slice(&f.flags.to_le_bytes());
    // pixel type 0 is RGBA
    out[9] = f.color_bits;
    out[10..18].copy_from_slice(&[f.red.0, f.red.1, f.green.0, f.green.1, f.blue.0, f.blue.1, f.alpha.0, f.alpha.1]);
    out[23] = f.depth_bits;
    out[24] = f.stencil_bits;
    true
}

/// `DrvDescribePixelFormat`'s answer: `index` 0 asks for the count of `list`; an index in 1..=count with `out` fills the
/// descriptor and answers the count; `out` None asks only for the count. 0: no such format, or `out` too short.
pub fn describe_index(list: &[PixelFormat], index: i32, out: Option<&mut [u8]>) -> i32 {
    let n = list.len() as i32;
    match out {
        Some(out) if index >= 1 => match list.get(index as usize - 1) {
            Some(f) if describe(f, out) => n,
            _ => 0,
        },
        _ => n,
    }
}

/// Where the surface's pixels live: the kernel's pool in a driver, a `Vec` in a test. Never freed by the surface.
pub trait Storage {
    /// Pixel memory for exactly `n` pixels, replacing what was there; None when it cannot be had.
    fn resize(&mut self, n: usize) -> Option<&mut [u32]>;
    fn pixels(&mut self) -> &mut [u32];
}

/// The surface and what has been done to it.
#[derive(Default)]
pub struct Surface {
    pub x: i32,
    pub y: i32,
    pub w: u32,
    pub h: u32,
    pub commands: u32,
    pub rows: u32,
    pub presents: u32,
    /// Drawn by span streams: the surface holds no pixels and the screen is where the frame is.
    pub stream: bool,
    /// Span-stream ops executed.
    pub ops: u32,
}

impl Surface {
    /// Handles one `OPENGL_CMD` payload (after the header). False: not understood or out of range.
    pub fn command(&mut self, mem: &mut dyn Storage, sub: u32, p: &[u8]) -> bool {
        self.commands += 1;
        match sub {
            wire::SURFACE => {
                let (Some(x), Some(y), Some(w), Some(h)) = (wire::word(p, 0), wire::word(p, 1), wire::word(p, 2), wire::word(p, 3)) else { return false };
                if w == 0 || h == 0 || w as u64 * h as u64 > wire::MAX_PIXELS as u64 {
                    return false;
                }
                let was_stream = self.stream;
                self.stream = wire::word(p, 4) == Some(wire::SURFACE_STREAM);
                if self.stream {
                    (self.x, self.y, self.w, self.h) = (x as i32, y as i32, w, h);
                    return true;
                }
                if was_stream {
                    // the pixel memory, if any, is from before the stream took over: size it again
                    (self.w, self.h) = (0, 0);
                }
                if (w, h) != (self.w, self.h) {
                    self.w = 0;
                    self.h = 0;
                    match mem.resize((w * h) as usize) {
                        Some(px) => px.fill(0),
                        None => return false,
                    }
                    self.w = w;
                    self.h = h;
                }
                self.x = x as i32;
                self.y = y as i32;
                true
            }
            wire::PIXELS => {
                let (Some(first), Some(n)) = (wire::word(p, 0), wire::word(p, 1)) else { return false };
                let words = (n as usize).checked_mul(self.w as usize);
                match words {
                    Some(words) if first as u64 + n as u64 <= self.h as u64 && p.len() >= 8 + words * 4 => {
                        for (i, d) in mem.pixels()[first as usize * self.w as usize..][..words].iter_mut().enumerate() {
                            *d = wire::word(p, 2 + i).unwrap_or(0);
                        }
                        self.rows += n;
                        true
                    }
                    _ => false,
                }
            }
            _ => false,
        }
    }
}

/// How one screen format takes a pixel: a palette of 256 colours, or three bit masks.
pub enum Format<'a> {
    Palette(&'a [[u8; 3]; 256]),
    Masks { r: u32, g: u32, b: u32, bytes: usize },
}

/// The palette entry nearest each point of the 3-3-2 colour cube (red in the low three bits).
pub fn cube_lut(pal: &[[u8; 3]; 256]) -> [u8; 256] {
    let mut lut = [0u8; 256];
    for (i, o) in lut.iter_mut().enumerate() {
        let c = [(i as i32 & 7) * 255 / 7, (i as i32 >> 3 & 7) * 255 / 7, (i as i32 >> 6) * 85];
        let mut best = (i32::MAX, 0);
        for (k, e) in pal.iter().enumerate() {
            let d: i32 = (0..3).map(|j| (c[j] - e[j] as i32) * (c[j] - e[j] as i32)).sum();
            if d < best.0 {
                best = (d, k);
            }
        }
        *o = best.1 as u8;
    }
    lut
}

fn field(v: u32, mask: u32) -> u32 {
    if mask == 0 {
        return 0;
    }
    let (shift, bits) = (mask.trailing_zeros(), mask.count_ones());
    (v >> (8 - bits.min(8))) << shift
}

/// One row of surface pixels in the screen's format, written to `out`, which holds exactly `src.len()` screen pixels.
pub fn convert_row(src: &[u32], f: &Format, lut: Option<&[u8; 256]>, out: &mut [u8]) {
    let bytes = match f {
        Format::Palette(_) => 1,
        Format::Masks { bytes, .. } => *bytes,
    };
    for (&p, o) in src.iter().zip(out.chunks_exact_mut(bytes)) {
        let (r, g, b) = (p & 255, p >> 8 & 255, p >> 16 & 255);
        match f {
            Format::Palette(_) => o[0] = lut.map_or(0, |l| l[(r >> 5 | (g >> 5) << 3 | (b >> 6) << 6) as usize]),
            Format::Masks { r: mr, g: mg, b: mb, bytes } => o.copy_from_slice(&(field(r, *mr) | field(g, *mg) | field(b, *mb)).to_le_bytes()[..*bytes]),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use alloc::vec::Vec;

    /// The 40 bytes the one fixed format answered before the list: double-buffered RGBA 8888, 24 colour bits, 24 depth.
    const FORMER_ANSWER: [u8; 40] = [
        40, 0, 1, 0, 0x25, 0, 0, 0, 0, 24, 8, 0, 8, 8, 8, 16, 8, 24, 0, 0, 0, 0, 0, 24, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
    ];

    #[test]
    fn the_cpu_format_describes_as_the_one_fixed_format_did() {
        let mut b = [0xAAu8; 40];
        assert!(describe(&CPU_RGBA8888, &mut b));
        assert_eq!(b, FORMER_ANSWER);
        assert!(!describe(&CPU_RGBA8888, &mut [0u8; 39]));
    }

    #[test]
    fn a_one_entry_list_answers_describe_pixel_format_as_the_fixed_format_did() {
        let mut b = [0xAAu8; 40];
        assert_eq!(describe_index(CPU_ONLY, 0, None), 1, "the count");
        assert_eq!(describe_index(CPU_ONLY, 0, Some(&mut b)), 1);
        assert_eq!(b, [0xAA; 40], "index 0 writes nothing");
        assert_eq!(describe_index(CPU_ONLY, 1, Some(&mut b)), 1);
        assert_eq!(b, FORMER_ANSWER);
        assert_eq!(describe_index(CPU_ONLY, 1, None), 1);
        assert_eq!(describe_index(CPU_ONLY, 2, Some(&mut b)), 0);
        assert_eq!(describe_index(CPU_ONLY, 1, Some(&mut [0u8; 39])), 0);
    }

    #[test]
    fn a_longer_list_is_counted_and_indexed_from_one() {
        let single = PixelFormat { flags: PFD_DRAW_TO_WINDOW | PFD_SUPPORT_OPENGL, stencil_bits: 8, backend: Backend::Board, ..CPU_RGBA8888 };
        let list = [CPU_RGBA8888, single];
        let mut b = [0u8; 40];
        assert_eq!(describe_index(&list, 0, None), 2);
        assert_eq!(describe_index(&list, 2, Some(&mut b)), 2);
        assert_eq!((b[4], b[24]), (0x24, 8));
        assert_eq!(describe_index(&list, 3, Some(&mut b)), 0);
    }

    fn payload(words: &[u32]) -> Vec<u8> {
        words.iter().flat_map(|w| w.to_le_bytes()).collect()
    }

    struct Mem(Vec<u32>);
    impl Storage for Mem {
        fn resize(&mut self, n: usize) -> Option<&mut [u32]> {
            self.0 = alloc::vec![7; n];
            Some(&mut self.0)
        }
        fn pixels(&mut self) -> &mut [u32] {
            &mut self.0
        }
    }

    #[test]
    fn rows_land_where_the_header_says_and_nowhere_else() {
        let (mut s, mut m) = (Surface::default(), Mem(Vec::new()));
        assert!(!s.command(&mut m, wire::PIXELS, &payload(&[0, 1, 1, 2])), "no surface yet");
        assert!(s.command(&mut m, wire::SURFACE, &payload(&[10, 20, 2, 3])));
        assert_eq!((s.x, s.y, m.0.len(), m.0[0]), (10, 20, 6, 0), "a new surface is cleared");
        assert!(s.command(&mut m, wire::PIXELS, &payload(&[1, 2, 7, 8, 9, 10])));
        assert_eq!(m.0, [0, 0, 7, 8, 9, 10]);
        assert!(s.command(&mut m, wire::SURFACE, &payload(&[11, 21, 2, 3])), "moved, same size: pixels kept");
        assert_eq!((s.x, m.0[2]), (11, 7));
        assert!(!s.command(&mut m, wire::PIXELS, &payload(&[2, 2, 1, 1, 1, 1])), "rows 2 and 3 are outside");
        assert!(!s.command(&mut m, wire::PIXELS, &payload(&[0, 1, 1])), "short");
        assert!(!s.command(&mut m, wire::SURFACE, &payload(&[0, 0, 0, 5])));
        assert!(!s.command(&mut m, wire::SURFACE, &payload(&[0, 0, 70000, 70000])));
        assert!(!s.command(&mut m, 0x99, &[]));
    }

    #[test]
    fn a_stream_surface_holds_no_pixels_and_a_return_to_pixels_sizes_them_again() {
        let (mut s, mut m) = (Surface::default(), Mem(Vec::new()));
        assert!(s.command(&mut m, wire::SURFACE, &payload(&[10, 20, 2, 3, wire::SURFACE_STREAM])));
        assert_eq!((s.stream, s.x, s.w, s.h, m.0.len()), (true, 10, 2, 3, 0));
        assert!(s.command(&mut m, wire::SURFACE, &payload(&[10, 20, 2, 3])));
        assert_eq!((s.stream, m.0.len()), (false, 6));
    }

    #[test]
    fn rgba_converts_to_masks_and_to_the_nearest_palette_entry() {
        let mut out = [0u8; 4];
        let px = [0xff30_2010u32];
        convert_row(&px, &Format::Masks { r: 0xff, g: 0xff00, b: 0xff0000, bytes: 4 }, None, &mut out);
        assert_eq!(out, [0x10, 0x20, 0x30, 0]);
        let mut out2 = [0u8; 2];
        convert_row(&px, &Format::Masks { r: 0xf800, g: 0x7e0, b: 0x1f, bytes: 2 }, None, &mut out2);
        assert_eq!(out2, (0x30u32 >> 3 | (0x20 >> 2) << 5 | (0x10 >> 3) << 11).to_le_bytes()[..2]);
        let mut pal = [[0u8; 3]; 256];
        pal[9] = [255, 0, 0];
        pal[200] = [0, 0, 250];
        let lut = cube_lut(&pal);
        assert_eq!(lut[7], 9);
        assert_eq!(lut[3 << 6], 200);
        let mut o = [0u8; 1];
        convert_row(&[0xff00_00ff], &Format::Palette(&pal), Some(&lut), &mut o);
        assert_eq!(o, [9]);
    }
}
