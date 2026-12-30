//! One LZ4 block unpacked over a `Bus`: by `post1`, and by the Indy's packed code (recomp/rt).

/// Memory as the load-map copy sees it.
pub trait Bus {
    fn r8(&mut self, a: u32) -> u8;
    fn r32(&mut self, a: u32) -> u32;
    fn w8(&mut self, a: u32, v: u8);
    fn w32(&mut self, a: u32, v: u32);
}

/// Unpack `src..end` to the `len` bytes at `dst`; false when the block does not give exactly that.
pub fn block(b: &mut impl Bus, mut src: u32, end: u32, dst: u32, len: u32) -> bool {
    let mut out = 0;
    while src < end {
        let token = u32::from(b.r8(src));
        src += 1;
        let literals = length(b, &mut src, end, token >> 4);
        if literals > end - src || literals > len - out {
            return false;
        }
        for _ in 0..literals {
            let v = b.r8(src);
            b.w8(dst + out, v);
            (src, out) = (src + 1, out + 1);
        }
        // the last sequence is literals only
        if src == end {
            break;
        }
        if end - src < 2 {
            return false;
        }
        let back = u32::from(b.r8(src)) | u32::from(b.r8(src + 1)) << 8;
        src += 2;
        let run = length(b, &mut src, end, token & 15) + 4;
        if back == 0 || back > out || run > len - out {
            return false;
        }
        for _ in 0..run {
            let v = b.r8(dst + out - back);
            b.w8(dst + out, v);
            out += 1;
        }
    }
    out == len
}

/// An LZ4 length: 15 in the token goes on in bytes, up to the first that is not 255.
fn length(b: &mut impl Bus, src: &mut u32, end: u32, mut n: u32) -> u32 {
    let mut more = n == 15;
    while more && *src < end {
        let v = b.r8(*src);
        *src += 1;
        n += u32::from(v);
        more = v == 255;
    }
    n
}
