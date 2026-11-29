//! The decoders a field-split image would need at boot, for sizing and costing: the shared LZMA decoder at the settings
//! the measurements use, and the inverse of each transform (`../../mipsplit.py`). Words come out in the CPU's own order.
#![no_std]
#![no_main]
#![no_builtins]

#[path = "../../../../../ip27/prom/unpack/src/lzma.rs"]
mod lzma;

#[panic_handler]
fn panic(_: &core::panic::PanicInfo) -> ! {
    loop {}
}

struct Ram(*const u8);

impl lzma::Input for Ram {
    #[inline(always)]
    unsafe fn byte(&mut self) -> u32 {
        unsafe {
            let b = *self.0 as u32;
            self.0 = self.0.add(1);
            b
        }
    }
}

/// Decodes `n` bytes of the LZMA stream at `inp` to `out`; false when the stream is bad. One entry per setting: each is a full
/// copy of the decoder.
macro_rules! lz {
    ($name:ident, $lc:literal, $lp:literal, $pb:literal) => {
        #[unsafe(no_mangle)]
        pub unsafe extern "C" fn $name(inp: *const u8, out: *mut u8, n: usize, probs: *mut u16) -> u32 {
            unsafe { lzma::decode::<_, $lc, $lp, $pb>(Ram(inp), out, n, probs) as u32 }
        }
    };
}
lz!(lz122, 1, 2, 2);
lz!(lz111, 1, 1, 1);

unsafe fn be16(p: *const u8) -> u32 {
    unsafe { (*p as u32) << 8 | *p.add(1) as u32 }
}

/// Branch, REGIMM and the likely forms: opcodes 1, 4 to 7 and 20 to 23.
const BRANCH_OPS: u64 = 1 << 1 | 0xF << 4 | 0xF << 20;

/// The streams of the partial cut that moves branch offsets out: `main` holds each word with a branch's offset cleared and `br`
/// the offsets, two bytes each, in order.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn unsplit_br(main: *const u8, br: *const u8, out: *mut u32, n: usize) {
    unsafe {
        let (mut br, mut i) = (br, 0);
        while i < n {
            let mut w = u32::from_be_bytes(*(main.add(4 * i) as *const [u8; 4]));
            if BRANCH_OPS >> (w >> 26) & 1 != 0 {
                w |= be16(br);
                br = br.add(2);
            }
            *out.add(i) = w;
            i += 1;
        }
    }
}

/// The streams of the full split with registers in the opcode stream: `s` points at `op`, `alu`, `br`, `jt`, `lui` and `mem`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn unsplit_head(s: *const *const u8, out: *mut u32, n: usize) {
    unsafe {
        let mut cur = [*s, *s.add(1), *s.add(2), *s.add(3), *s.add(4), *s.add(5)];
        let mut i = 0;
        while i < n {
            let c = *cur[0] as u32;
            cur[0] = cur[0].add(1);
            let w;
            if c >= 64 {
                let (rs, rt, rd, sa) = (*cur[0] as u32, *cur[0].add(1) as u32, *cur[0].add(2) as u32, *cur[0].add(3) as u32);
                cur[0] = cur[0].add(4);
                w = rs << 21 | rt << 16 | rd << 11 | sa << 6 | (c - 64);
            } else if c == 2 || c == 3 {
                w = c << 26 | u32::from_be_bytes(*(cur[3] as *const [u8; 4]));
                cur[3] = cur[3].add(4);
            } else {
                let (rs, rt) = (*cur[0] as u32, *cur[0].add(1) as u32);
                cur[0] = cur[0].add(2);
                let k = if BRANCH_OPS >> c & 1 != 0 { 2 } else if c >= 32 { 5 } else if c == 15 { 4 } else { 1 };
                w = c << 26 | rs << 21 | rt << 16 | be16(cur[k]);
                cur[k] = cur[k].add(2);
            }
            *out.add(i) = w;
            i += 1;
        }
    }
}
