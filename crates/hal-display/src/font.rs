//! The OEM font osloader leaves in memory: a Windows FNT resource (version 2 or 3), fixed pitch,
//! up to 8 pixels wide. Glyph rows are copied out because the loader's memory is reused. The font
//! is Microsoft's `vgaoem.fon` from the NT CD; no glyph data is in this repository.

const MAX_HEIGHT: usize = 16;

/// One row byte per scan line per character, bit 7 leftmost. Kept in static storage by the
/// caller: built by value it overflows NT's kernel stack as it is moved.
pub type Rows = [[u8; MAX_HEIGHT]; 256];

pub struct Font<'a> {
    pub width: u32,
    pub height: u32,
    rows: &'a mut Rows,
}

fn u16_at(b: &[u8], o: usize) -> Option<usize> {
    Some(u16::from_le_bytes(b.get(o..o + 2)?.try_into().ok()?) as usize)
}

fn u32_at(b: &[u8], o: usize) -> Option<usize> {
    Some(u32::from_le_bytes(b.get(o..o + 4)?.try_into().ok()?) as usize)
}

impl<'a> Font<'a> {
    /// `fnt` is the resource from its first byte; the fields read are version (+0), width (+0x56),
    /// height (+0x58), first, last and default character (+0x5f, +0x60, +0x61) and the character table.
    pub fn parse(fnt: &[u8], rows: &'a mut Rows) -> Option<Font<'a>> {
        let (width, height) = (u16_at(fnt, 0x56)?, u16_at(fnt, 0x58)?);
        if width == 0 || width > 8 || height == 0 || height > MAX_HEIGHT {
            return None;
        }
        let (first, last, default) = (*fnt.get(0x5f)? as usize, *fnt.get(0x60)? as usize, *fnt.get(0x61)? as usize);
        // version 2 entries are width and a 16-bit offset, version 3 width and a 32-bit one
        let (table, step) = if u16_at(fnt, 0)? >= 0x300 { (0x94, 6) } else { (0x76, 4) };
        let f = Font { width: width as u32, height: height as u32, rows };
        for c in first..=last {
            let e = table + (c - first) * step;
            let off = if step == 6 { u32_at(fnt, e + 2)? } else { u16_at(fnt, e + 2)? };
            f.rows[c][..height].copy_from_slice(fnt.get(off..off + height)?);
        }
        if default >= first && default <= last {
            for c in (0..first).chain(last + 1..256) {
                f.rows[c] = f.rows[default];
            }
        }
        Some(f)
    }

    /// A font from `bytes`, glyph after glyph of `height` row bytes for characters 0 up, bit 7 leftmost, `width` pixels wide. Characters
    /// past the last glyph are blank. Nothing is written to `rows` unless the whole font is taken.
    pub fn from_glyphs(width: u32, height: u32, bytes: &[u8], rows: &'a mut Rows) -> Option<Font<'a>> {
        let h = height as usize;
        if width == 0 || width > 8 || h == 0 || h > MAX_HEIGHT || bytes.is_empty() || bytes.len() % h != 0 || bytes.len() / h > 256 {
            return None;
        }
        rows.fill([0; MAX_HEIGHT]);
        for (c, g) in bytes.chunks(h).enumerate() {
            rows[c][..h].copy_from_slice(g);
        }
        Some(Font { width, height, rows })
    }

    pub fn glyph(&self, c: u8) -> &[u8] {
        &self.rows[c as usize][..self.height as usize]
    }
}

/// A synthetic FNT and glyph storage for tests here and in the backends' crates.
#[cfg(any(test, feature = "fixture"))]
pub mod fixture {
    use super::*;
    use std::vec;
    use std::vec::Vec;

    pub fn rows() -> std::boxed::Box<Rows> {
        std::boxed::Box::new([[0; MAX_HEIGHT]; 256])
    }

    /// A version 2 FNT with 8x12 glyphs 1..=3 whose rows all hold the character code.
    pub fn fnt() -> Vec<u8> {
        let mut b = vec![0u8; 0x76 + 3 * 4 + 3 * 12];
        b[0..2].copy_from_slice(&0x200u16.to_le_bytes());
        b[0x56..0x58].copy_from_slice(&8u16.to_le_bytes());
        b[0x58..0x5a].copy_from_slice(&12u16.to_le_bytes());
        b[0x5f] = 1;
        b[0x60] = 3;
        b[0x61] = 2;
        for i in 0..3 {
            let (e, bits) = (0x76 + 4 * i, 0x76 + 12 + 12 * i);
            b[e..e + 2].copy_from_slice(&8u16.to_le_bytes());
            b[e + 2..e + 4].copy_from_slice(&(bits as u16).to_le_bytes());
            b[bits..bits + 12].fill(i as u8 + 1);
        }
        b
    }
}

#[cfg(test)]
mod tests {
    use super::fixture::{fnt, rows};
    use super::*;
    use std::vec;
    use std::vec::Vec;

    #[test]
    fn glyph_rows_come_from_the_character_table() {
        let mut r = rows();
        let f = Font::parse(&fnt(), &mut r).unwrap();
        assert_eq!((f.width, f.height), (8, 12));
        assert_eq!(f.glyph(1), [1; 12]);
        assert_eq!(f.glyph(3), [3; 12]);
    }

    #[test]
    fn glyph_bytes_are_taken_in_order_and_the_rest_are_blank() {
        let mut r = rows();
        r[200] = [0xff; MAX_HEIGHT];
        let bytes: Vec<u8> = (0..3 * 15).map(|i| i as u8 / 15 + 1).collect();
        let f = Font::from_glyphs(8, 15, &bytes, &mut r).unwrap();
        assert_eq!((f.width, f.height), (8, 15));
        assert_eq!((f.glyph(0), f.glyph(2)), (&[1u8; 15][..], &[3u8; 15][..]));
        assert_eq!((f.glyph(3), f.glyph(200)), (&[0u8; 15][..], &[0u8; 15][..]), "stale rows are cleared");
    }

    #[test]
    fn glyph_bytes_that_are_not_whole_glyphs_or_too_wide_are_refused_and_leave_the_rows_alone() {
        let mut r = rows();
        r[1] = [7; MAX_HEIGHT];
        assert!(Font::from_glyphs(8, 15, &[0; 16], &mut r).is_none());
        assert!(Font::from_glyphs(9, 15, &[0; 15], &mut r).is_none());
        assert!(Font::from_glyphs(8, 17, &[0; 17], &mut r).is_none());
        assert!(Font::from_glyphs(8, 15, &[], &mut r).is_none());
        assert_eq!(r[1], [7; MAX_HEIGHT]);
    }

    #[test]
    fn a_character_outside_the_font_takes_the_default_glyph() {
        let mut r = rows();
        let f = Font::parse(&fnt(), &mut r).unwrap();
        assert_eq!((f.glyph(0), f.glyph(200)), (&[2u8; 12][..], &[2u8; 12][..]));
    }

    #[test]
    fn a_wide_or_truncated_font_is_refused() {
        let mut b = fnt();
        b[0x56] = 9;
        assert!(Font::parse(&b, &mut rows()).is_none());
        assert!(Font::parse(&fnt()[..0x80], &mut rows()).is_none());
    }

    #[test]
    fn a_version_3_table_has_32_bit_offsets() {
        let mut b = vec![0u8; 0x94 + 6 + 12];
        b[0..2].copy_from_slice(&0x300u16.to_le_bytes());
        b[0x56] = 8;
        b[0x58] = 12;
        b[0x5f] = 65;
        b[0x60] = 65;
        b[0x94 + 2..0x94 + 6].copy_from_slice(&(0x94u32 + 6).to_le_bytes());
        b[0x94 + 6..].fill(0x5a);
        assert_eq!(Font::parse(&b, &mut rows()).unwrap().glyph(65), [0x5a; 12]);
    }
}
