//! The board's expansion ROM: two PCI option ROM images back to back, one for the RAD4 and one for the RAD4-KM, each carrying the 8 by 15
//! text console font its code draws with (psitech `software/firmware/rad4-option-rom.md`, established for the 1.3k package's ROM).
//! The font's place in an image is that ROM's layout, so a ROM whose font does not look like one is refused.
use crate::{DEVICE, DEVICE_KM, VENDOR};

pub const GLYPHS: usize = 128;
pub const GLYPH_ROWS: usize = 15;
pub const GLYPH_WIDTH: u32 = 8;
pub const FONT_BYTES: usize = GLYPHS * GLYPH_ROWS;

/// Where the 128 glyphs start inside the image for each device (established for the held ROM: 0x3104 in image 1, file offset 0x8c2c in image 2
/// which begins at 0x4600).
const fn font_offset(device: u16) -> Option<u32> {
    match device {
        DEVICE => Some(0x3104),
        DEVICE_KM => Some(0x462c),
        _ => None,
    }
}

/// An expansion ROM BAR's offset inside the megabyte the stage gives the card: after BAR0's registers, at the size the BAR asks to be aligned to. `None`
/// for a size that is not a power of two between 2 KiB and 512 KiB, or no ROM at all (the BAR reads zero).
pub fn placement(size: u32) -> Option<u32> {
    (size.is_power_of_two() && (0x800..=0x8_0000).contains(&size)).then_some(size)
}

/// The size an expansion ROM BAR asks for, from what it reads back after the probe store of all ones: the address bits it holds, bit 0 the enable.
pub fn size_from_probe(readback: u32) -> u32 {
    let mask = readback & 0xffff_f800;
    if mask == 0 { 0 } else { (!mask).wrapping_add(1) }
}

/// Reads `device`'s glyphs out of the ROM into `out`, `byte` being a read of the ROM's byte at an offset below `rom_len`. True when the image for
/// `device` is found and its font passes the ROM's own pattern: every glyph's bottom two rows blank, the space blank, and a letter drawn.
pub fn read_font(rom_len: u32, device: u16, mut byte: impl FnMut(u32) -> u8, out: &mut [u8; FONT_BYTES]) -> bool {
    let u16_at = |byte: &mut dyn FnMut(u32) -> u8, o: u32| u16::from_le_bytes([byte(o), byte(o + 1)]);
    let Some(font) = font_offset(device) else { return false };
    let mut image = 0u32;
    // each image has its PCI data structure at a pointer in its header: signature, vendor, device, length in 512-byte units, last-image flag
    for _ in 0..4 {
        if image.saturating_add(0x20) > rom_len || u16_at(&mut byte, image) != 0xaa55 {
            return false;
        }
        let pcir = image + u16_at(&mut byte, image + 0x18) as u32;
        if pcir.saturating_add(0x16) > rom_len || (0..4).any(|i| byte(pcir + i) != b"PCIR"[i as usize]) {
            return false;
        }
        let (vendor, dev, len, last) = (u16_at(&mut byte, pcir + 4), u16_at(&mut byte, pcir + 6), u16_at(&mut byte, pcir + 0x10) as u32 * 512, byte(pcir + 0x15) & 0x80 != 0);
        if vendor == VENDOR && dev == device {
            let at = image + font;
            if at.saturating_add(FONT_BYTES as u32) > rom_len || (len != 0 && font + FONT_BYTES as u32 > len) {
                return false;
            }
            for (i, b) in out.iter_mut().enumerate() {
                *b = byte(at + i as u32);
            }
            return looks_like_the_font(out);
        }
        if last || len == 0 {
            return false;
        }
        image += len;
    }
    false
}

fn looks_like_the_font(f: &[u8; FONT_BYTES]) -> bool {
    let glyph = |c: usize| &f[c * GLYPH_ROWS..(c + 1) * GLYPH_ROWS];
    f.chunks(GLYPH_ROWS).all(|g| g[13] == 0 && g[14] == 0) && glyph(0x20).iter().all(|b| *b == 0) && glyph(b'A' as usize).iter().any(|b| *b != 0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::vec;
    use std::vec::Vec;

    /// Two images like the ROM's: sizes 0x4600 and 0x5e00, the font where the page puts it. The glyph for character c has row 0 set to c.
    fn rom() -> Vec<u8> {
        let mut r = vec![0u8; 0x4600 + 0x5e00];
        for (at, len, dev, last) in [(0usize, 0x4600usize, DEVICE, false), (0x4600, 0x5e00, DEVICE_KM, true)] {
            r[at..at + 2].copy_from_slice(&[0x55, 0xaa]);
            r[at + 0x18..at + 0x1a].copy_from_slice(&0x1cu16.to_le_bytes());
            let p = at + 0x1c;
            r[p..p + 4].copy_from_slice(b"PCIR");
            r[p + 4..p + 6].copy_from_slice(&VENDOR.to_le_bytes());
            r[p + 6..p + 8].copy_from_slice(&dev.to_le_bytes());
            r[p + 0x10..p + 0x12].copy_from_slice(&((len / 512) as u16).to_le_bytes());
            r[p + 0x15] = if last { 0x80 } else { 0 };
            let font = at + font_offset(dev).unwrap() as usize;
            for c in 0..GLYPHS {
                r[font + c * GLYPH_ROWS] = if c == 0x20 { 0 } else { c as u8 };
                r[font + c * GLYPH_ROWS + 1] = if c == 0x20 { 0 } else if dev == DEVICE { 0x11 } else { 0x22 };
            }
        }
        r
    }

    fn read(r: &[u8], dev: u16) -> Option<[u8; FONT_BYTES]> {
        let mut out = [0u8; FONT_BYTES];
        read_font(r.len() as u32, dev, |o| r[o as usize], &mut out).then_some(out)
    }

    #[test]
    fn each_devices_font_comes_from_its_own_image() {
        let r = rom();
        let (a, b) = (read(&r, DEVICE).unwrap(), read(&r, DEVICE_KM).unwrap());
        assert_eq!((a[b'A' as usize * 15], a[b'A' as usize * 15 + 1]), (0x41, 0x11));
        assert_eq!((b[b'A' as usize * 15], b[b'A' as usize * 15 + 1]), (0x41, 0x22), "the KM's image");
    }

    #[test]
    fn a_rom_without_the_devices_image_or_with_no_font_in_the_place_is_refused() {
        let r = rom();
        assert!(read(&r[..0x4600], DEVICE_KM).is_none(), "image 2 is cut off");
        assert!(read(&r, 0x0106).is_none());
        let mut bad = rom();
        bad[0x4600 + 0x462c + 13] = 1;
        assert!(read(&bad, DEVICE_KM).is_none(), "a glyph with a drawn bottom row is not this font");
        assert!(read(&bad, DEVICE).is_some(), "the other image is untouched");
        let mut bad = rom();
        bad[0x4600 + 0x462c + 0x41 * 15..][..2].fill(0);
        assert!(read(&bad, DEVICE_KM).is_none(), "no letter A");
        let mut bad = rom();
        bad[0x1c + 4] = 0;
        assert!(read(&bad, DEVICE).is_none(), "another vendor");
        let mut bad = rom();
        bad[0..2].fill(0);
        assert!(read(&bad, DEVICE_KM).is_none(), "no ROM signature at the start");
    }

    #[test]
    fn the_rom_bar_is_sized_from_its_probe_and_placed_after_the_registers() {
        assert_eq!(size_from_probe(0xffff_0001), 0x1_0000);
        assert_eq!(size_from_probe(0xffff_f801), 0x800);
        assert_eq!(size_from_probe(0), 0, "no ROM");
        assert_eq!(size_from_probe(0x0000_07ff), 0);
        assert_eq!([0, 0x400, 0x1_0000, 0x1_8000, 0x10_0000].map(placement), [None, None, Some(0x1_0000), None, None]);
    }
}
