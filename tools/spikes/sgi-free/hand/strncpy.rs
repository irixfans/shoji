/// strncpy: copy up to `n` bytes of `src` including its NUL, then pad `dst` with NULs up to `n`; returns `dst`.
pub unsafe fn strncpy(dst: u32, src: u32, n: i32) -> u32 {
    let mut i = 0;
    while i < n {
        let c = ld8(src.wrapping_add(i as u32));
        st8(dst.wrapping_add(i as u32), c);
        i += 1;
        if c == 0 {
            while i < n {
                st8(dst.wrapping_add(i as u32), 0);
                i += 1;
            }
            break;
        }
    }
    dst
}

pub unsafe fn h_8104735c(g: &mut Regs) {
    let v = strncpy(g.r[4] as u32, g.r[5] as u32, g.r[6] as i32);
    g.r[2] = sx32(v);
}
