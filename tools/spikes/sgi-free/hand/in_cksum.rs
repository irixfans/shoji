const CKSUM_ADD: u32 = 0x8104_0edc; // sum a byte range, unnamed in chips
const CKSUM_SWAP: u32 = 0x8104_0f54; // byte-swap the 16-bit sum, unnamed in chips
const PRINTF: u32 = 0x8104_42dc;
const RAN_OUT_OF_DATA: u32 = 0x8104_f118; // "in_cksum, ran out of data, %d bytes left\n"

/// Internet checksum of `len` bytes of a buffer chain element's data, clipped to the length its header holds.
pub unsafe fn in_cksum(g: &mut Regs, pkt: u32, len: i32) -> u32 {
    let hdr_len = ld16(pkt) as i16 as i32;
    let take = len.min(hdr_len);
    let data = pkt.wrapping_add(ld32(pkt.wrapping_add(0x14))).wrapping_add(0x18);
    let mut sum = callg(g, CKSUM_ADD, &[data, take as u32, 0]);
    if data & 1 != 0 {
        sum = callg(g, CKSUM_SWAP, &[sum & 0xffff]);
    }
    let missing = len - take;
    if missing != 0 {
        callg(g, PRINTF, &[RAN_OUT_OF_DATA, missing as u32]);
    }
    !sum & 0xffff
}

pub unsafe fn h_810216f0(g: &mut Regs) {
    let v = in_cksum(g, g.r[4] as u32, g.r[5] as i32);
    g.r[2] = sx32(v);
}
