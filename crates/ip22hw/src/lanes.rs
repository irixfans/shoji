//! The MC registers as the big-endian boot program (`chainload/ip22`, which includes this file) reaches them.

/// The word of the MC register at `off` that a big-endian CPU reaches. Each register answers at two
/// word addresses four apart: the odd one for a big-endian CPU, the even one for a little-endian
/// CPU (established; MC specification 5).
pub const fn mc_big_endian_word(off: u32) -> u32 {
    0x1fa0_0000 + (off & !4) + 4
}

/// CPUCTRL0 as a big-endian CPU stores it to restart little-endian: the value read, `LITTLE` and
/// `WR_ST` set, `SIN` and `WRST` clear.
pub const fn restart_little(cpuctrl0: u32) -> u32 {
    const SIN: u32 = 1 << 9;
    const WRST: u32 = 1 << 19;
    cpuctrl0 & !(SIN | WRST) | 1 << 18 | 1 << 16
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_big_endian_cpu_reaches_the_odd_word_of_the_registers_the_boot_program_uses() {
        assert_eq!(mc_big_endian_word(mc::CPUCTRL0), 0x1fa0_0004);
        assert_eq!((mc_big_endian_word(0xc0), mc_big_endian_word(0xc8)), (0x1fa0_00c4, 0x1fa0_00cc));
        assert_eq!(mc_big_endian_word(0xc4), mc_big_endian_word(0xc0), "an offset already odd names the same register");
        assert_eq!(mc_big_endian_word(mc::CPUCTRL0) - 4, mc::MC, "the little-endian view is the even word");
    }

    #[test]
    fn the_restart_value_is_the_read_value_with_little_and_wr_st_and_no_other_request() {
        use mc::cpuctrl0::*;
        let read = INT_EN | 0x40 | SIN | WRST;
        assert_eq!(restart_little(read), mc::with_little(read) | WR_ST);
        assert_eq!(restart_little(read), INT_EN | 0x40 | LITTLE | WR_ST);
    }
}
