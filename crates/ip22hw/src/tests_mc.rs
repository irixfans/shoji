#[cfg(test)]
mod tests {
    use mc::*;
    use crate::map::MC;
    use crate::rec::{Op, Recorder};

    #[test]
    fn mc_registers_use_the_even_word() {
        let mut r = Recorder::new();
        r.set(32, MC + 0x18, 0x0000_0005);
        assert_eq!(revision(&mut r), 5);
        // asking for the big-endian word address reaches the same register
        read(&mut r, SYSID + 4);
        assert_eq!(r.ops, [Op::Read32(MC + 0x18, 5), Op::Read32(MC + 0x18, 5)]);
    }


    #[test]
    fn a_cpuctrl0_update_keeps_the_other_bits() {
        let mut r = Recorder::new();
        r.set(32, MC, cpuctrl0::INT_EN | 0x40);
        set_cpuctrl0_bits(&mut r, cpuctrl0::WR_ST);
        assert_eq!(r.writes32(), [(MC, cpuctrl0::INT_EN | 0x40 | cpuctrl0::WR_ST)]);
    }

    #[test]
    fn setting_little_keeps_the_other_bits_and_never_writes_a_reset_request_back() {
        let mut r = Recorder::new();
        r.set(32, MC, cpuctrl0::INT_EN | cpuctrl0::WR_ST | cpuctrl0::SIN | 0x40);
        set_little(&mut r);
        assert_eq!(r.writes32(), [(MC, cpuctrl0::INT_EN | 0x40 | cpuctrl0::LITTLE)]);
        assert_eq!(cpuctrl0::LITTLE, 0x4_0000, "bit 18, not the 0x20000 of Linux's mc.h");
    }

    #[test]
    fn a_bus_error_is_read_then_cleared_by_writing_zero() {
        let mut r = Recorder::new();
        r.set(32, MC + 0xe0, 0x1234_5678);
        r.set(32, MC + 0xe8, 0x40);
        let e = read_bus_error(&mut r);
        assert!(e.pending());
        assert_eq!((e.cpu_addr, e.cpu_status), (0x1234_5678, 0x40));
        clear_bus_error(&mut r);
        assert_eq!(r.writes32(), [(MC + 0xe8, 0), (MC + 0xf8, 0)]);
    }
}
