//! Fonts, icons and the other bitmaps of SGI's graphical console, copied at build time from the
//! user's own stock firmware segment (`assets.d/*.txt` names the byte ranges). Nothing here is
//! committed; without the segment the data reads as zeros and `PRESENT` is false.

include!(concat!(env!("OUT_DIR"), "/assets_table.rs"));

#[repr(C, align(16))]
struct Blob([u8; LEN]);

// In the data chunk: the read-only chunk has SGI's length and is full without the 30 KB of bitmaps.
#[cfg_attr(target_arch = "mips", unsafe(link_section = ".data.assets"))]
static BLOB: Blob = Blob(*include_bytes!(concat!(env!("OUT_DIR"), "/assets.bin")));

/// The byte `addr` names in the stock segment's run-time layout, which must lie in a listed range.
pub fn at(addr: u32) -> *const u8 {
    for &(lo, hi, off) in RANGES {
        if addr >= lo && addr < hi {
            return unsafe { BLOB.0.as_ptr().add(off as usize + (addr - lo) as usize) };
        }
    }
    panic_unlisted(addr)
}

#[cold]
fn panic_unlisted(addr: u32) -> ! {
    let _ = addr;
    #[cfg(target_arch = "mips")]
    crate::unreached("asset address not in assets.d");
    #[cfg(not(target_arch = "mips"))]
    panic!("asset address {addr:#x} is not in assets.d");
}

/// The big-endian word at `addr` (a pointer or length held in a stock table).
pub fn word(addr: u32) -> u32 {
    let p = at(addr);
    unsafe { u32::from_be_bytes([p.read(), p.add(1).read(), p.add(2).read(), p.add(3).read()]) }
}

pub fn byte(addr: u32) -> u8 {
    unsafe { at(addr).read() }
}
