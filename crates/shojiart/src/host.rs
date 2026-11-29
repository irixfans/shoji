//! Host-side canvas for tests and previews: palette indices in memory, a stable hash, PPM and PNG.

use crate::Canvas;
use std::io::{self, Write};
use std::vec::Vec;

/// The O2 PROM's stock palette entries the art draws with (index, r, g, b); the rest start black.
const STOCK: [(u8, u8, u8, u8); 23] = [
    (0, 0, 0, 0), (1, 255, 0, 0), (2, 0, 255, 0), (3, 255, 255, 0), (4, 0, 0, 255), (5, 255, 0, 255),
    (6, 0, 255, 255), (7, 240, 240, 240), (9, 0x60, 0x60, 0x70), (10, 0x60, 0x60, 0x70),
    (35, 42, 42, 42), (36, 85, 85, 85), (37, 128, 128, 128), (38, 170, 170, 170), (39, 213, 213, 213),
    (48, 255, 255, 0), (49, 75, 0, 131), (50, 95, 95, 146), (51, 85, 85, 85), (52, 198, 113, 113),
    (53, 113, 198, 113), (54, 142, 142, 56), (55, 113, 113, 198),
];

pub struct MemCanvas {
    w: i32,
    h: i32,
    px: Vec<u8>,
    pal: [[u8; 3]; 256],
    cur: u8,
    used: [bool; 256],
    clipped: usize,
}

impl MemCanvas {
    /// A black canvas (index 0) with the stock entries loaded.
    pub fn new(w: usize, h: usize) -> Self {
        let mut pal = [[0u8; 3]; 256];
        for (i, r, g, b) in STOCK {
            pal[i as usize] = [r, g, b];
        }
        MemCanvas { w: w as i32, h: h as i32, px: std::vec![0; w * h], pal, cur: 0, used: [false; 256], clipped: 0 }
    }

    /// The index at `(x, y)`, y up.
    pub fn pixel(&self, x: i32, y: i32) -> u8 {
        self.px[(y * self.w + x) as usize]
    }

    /// Fills that reached past the canvas (they are clipped, and a test wants none).
    pub fn clipped(&self) -> usize {
        self.clipped
    }

    /// The palette indices any fill has used.
    pub fn colours_used(&self) -> Vec<u8> {
        (0..=255u8).filter(|&i| self.used[i as usize]).collect()
    }

    /// FNV-1a over the indices, rows from y = 0 up: the hash `render.py --art` records.
    pub fn hash(&self) -> u32 {
        self.px.iter().fold(0x811c_9dc5u32, |h, &b| (h ^ u32::from(b)).wrapping_mul(0x0100_0193))
    }

    /// RGB rows top first, each pixel repeated `scale` times each way.
    fn rgb(&self, scale: usize) -> Vec<u8> {
        let (w, h) = (self.w as usize, self.h as usize);
        let mut out = Vec::with_capacity(w * h * scale * scale * 3);
        for y in (0..h).rev() {
            let mut row = Vec::with_capacity(w * scale * 3);
            for x in 0..w {
                for _ in 0..scale {
                    row.extend_from_slice(&self.pal[self.px[y * w + x] as usize]);
                }
            }
            for _ in 0..scale {
                out.extend_from_slice(&row);
            }
        }
        out
    }

    pub fn write_ppm<W: Write>(&self, out: &mut W, scale: usize) -> io::Result<()> {
        write!(out, "P6\n{} {}\n255\n", self.w as usize * scale, self.h as usize * scale)?;
        out.write_all(&self.rgb(scale))
    }

    /// An uncompressed PNG (stored deflate blocks): big, but no codec to depend on.
    pub fn write_png<W: Write>(&self, out: &mut W, scale: usize) -> io::Result<()> {
        let (w, h) = (self.w as usize * scale, self.h as usize * scale);
        let mut raw = Vec::with_capacity((w * 3 + 1) * h);
        for row in self.rgb(scale).chunks(w * 3) {
            raw.push(0);
            raw.extend_from_slice(row);
        }
        let mut z = std::vec![0x78, 0x01];
        let mut blocks = raw.chunks(65535).peekable();
        while let Some(b) = blocks.next() {
            z.push(u8::from(blocks.peek().is_none()));
            z.extend_from_slice(&(b.len() as u16).to_le_bytes());
            z.extend_from_slice(&(!(b.len() as u16)).to_le_bytes());
            z.extend_from_slice(b);
        }
        z.extend_from_slice(&adler32(&raw).to_be_bytes());
        let mut ihdr = Vec::new();
        ihdr.extend_from_slice(&(w as u32).to_be_bytes());
        ihdr.extend_from_slice(&(h as u32).to_be_bytes());
        ihdr.extend_from_slice(&[8, 2, 0, 0, 0]);
        out.write_all(b"\x89PNG\r\n\x1a\n")?;
        chunk(out, b"IHDR", &ihdr)?;
        chunk(out, b"IDAT", &z)?;
        chunk(out, b"IEND", &[])
    }
}

impl Canvas for MemCanvas {
    fn size(&self) -> (i32, i32) {
        (self.w, self.h)
    }
    fn colour(&mut self, idx: u8) {
        self.cur = idx;
    }
    fn fill(&mut self, x: i32, y: i32, w: i32, h: i32) {
        self.used[self.cur as usize] = true;
        self.clipped += usize::from(x < 0 || y < 0 || x + w > self.w || y + h > self.h);
        for yy in y.max(0)..(y + h).min(self.h) {
            for xx in x.max(0)..(x + w).min(self.w) {
                self.px[(yy * self.w + xx) as usize] = self.cur;
            }
        }
    }
    fn set_palette(&mut self, idx: u8, r: u8, g: u8, b: u8) {
        self.pal[idx as usize] = [r, g, b];
    }
}

fn adler32(d: &[u8]) -> u32 {
    let (mut a, mut b) = (1u32, 0u32);
    for &x in d {
        a = (a + u32::from(x)) % 65521;
        b = (b + a) % 65521;
    }
    b << 16 | a
}

fn crc32(parts: &[&[u8]]) -> u32 {
    let mut c = !0u32;
    for &x in parts.iter().flat_map(|p| p.iter()) {
        c ^= u32::from(x);
        for _ in 0..8 {
            c = if c & 1 != 0 { 0xedb8_8320 ^ (c >> 1) } else { c >> 1 };
        }
    }
    !c
}

fn chunk<W: Write>(out: &mut W, kind: &[u8; 4], data: &[u8]) -> io::Result<()> {
    out.write_all(&(data.len() as u32).to_be_bytes())?;
    out.write_all(kind)?;
    out.write_all(data)?;
    out.write_all(&crc32(&[kind, data]).to_be_bytes())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn png_and_ppm_have_the_right_framing() {
        let mut cv = MemCanvas::new(3, 2);
        cv.colour(1);
        cv.fill(0, 0, 1, 1);
        let mut ppm = Vec::new();
        cv.write_ppm(&mut ppm, 2).unwrap();
        assert!(ppm.starts_with(b"P6\n6 4\n255\n") && ppm.len() == 11 + 6 * 4 * 3);
        assert_eq!(&ppm[11 + 6 * 3 * 3..][..3], &[255, 0, 0]); // y = 0 is the last row
        let mut png = Vec::new();
        cv.write_png(&mut png, 1).unwrap();
        assert_eq!(&png[..8], b"\x89PNG\r\n\x1a\n");
        assert_eq!(crc32(&[b"IEND"]), 0xae42_6082);
        assert!(png.ends_with(&[0xae, 0x42, 0x60, 0x82]));
    }
}
