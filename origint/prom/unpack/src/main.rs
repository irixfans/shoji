//! Unpacker for the packed IP27 PROM: `tools/pack/ip27pack.py` points SGI's copy of the image to RAM (flash 0x5668) here, same arguments.
//! The descriptor at flash 0x5b000 lists raw pieces, LZMA streams (lc 3, lp 0, pb 2) and the flash chunks the streams are stored in.
#![no_std]
#![no_main]
#![no_builtins]

mod lzma;

const DESC: u64 = 0x5b000;
const CHUNKS: u64 = DESC + 0xb0;
const LC: u32 = 3;
const LP: u32 = 0;
const PB: u32 = 2;

#[panic_handler]
fn panic(_: &core::panic::PanicInfo) -> ! {
    loop {}
}

/// The decoder's input: the flash ranges of the descriptor's chunk table read as one string of bytes.
struct ChunkIn {
    ip: *const u8,
    end: *const u8,
    next: u64,
    left: u64,
    src: u64,
}

impl ChunkIn {
    /// Starts at byte `v` of the chunks' string.
    unsafe fn seek(src: u64, mut v: u64) -> ChunkIn {
        unsafe {
            let mut c = ChunkIn { ip: 0 as *const u8, end: 0 as *const u8, next: CHUNKS + 4, left: rd32(src + CHUNKS), src };
            loop {
                let len = rd32(src + c.next + 4);
                if v < len {
                    c.ip = (src + rd32(src + c.next) + v) as *const u8;
                    c.end = (src + rd32(src + c.next) + len) as *const u8;
                    c.next += 8;
                    c.left -= 1;
                    return c;
                }
                v -= len;
                c.next += 8;
                c.left -= 1;
            }
        }
    }
}

impl lzma::Input for ChunkIn {
    #[inline(always)]
    unsafe fn byte(&mut self) -> u32 {
        unsafe {
            let b = *self.ip as u32;
            self.ip = self.ip.add(1);
            if self.ip == self.end && self.left > 0 {
                self.ip = (self.src + rd32(self.src + self.next)) as *const u8;
                self.end = self.ip.add(rd32(self.src + self.next + 4) as usize);
                self.next += 8;
                self.left -= 1;
            }
            b
        }
    }
}

unsafe fn rd32(p: u64) -> u64 {
    unsafe { core::ptr::read(p as *const u32) as u64 }
}

/// `(src, dst, len)` as SGI's copy: the flash window, the RAM address, the image length. Returns 0, or -1
/// when a stream is bad (the PROM's own sum then stops the boot).
#[unsafe(no_mangle)]
#[unsafe(link_section = ".text.unpack")]
pub unsafe extern "C" fn unpack(src: u64, dst: u64, _len: u64) -> i64 {
    unsafe {
        let n = rd32(src + DESC + 4);
        let mut k = 0;
        while k < n {
            let e = src + DESC + 8 + k * 20;
            let (kind, doff, olen, ioff, poff) = (rd32(e), rd32(e + 4), rd32(e + 8), rd32(e + 12), rd32(e + 16));
            let out = (dst + doff) as *mut u8;
            if kind == 1 {
                let input = (src + ioff) as *const u8;
                let mut i = 0;
                while i < olen as usize {
                    *out.add(i) = *input.add(i);
                    i += 1;
                }
            } else if !lzma::decode::<_, LC, LP, PB>(ChunkIn::seek(src, ioff), out, olen as usize, (dst + poff) as *mut u16) {
                return -1;
            }
            k += 1;
        }
        0
    }
}
