//! HEART, the Octane's processor interface and memory controller (widget 8): the register blocks NT
//! uses, the interrupt vector arithmetic and the bank descriptors. Registers are 64-bit big-endian and
//! reached through the KX window by physical address, as the Hub's are.
#![no_std]

#[cfg(any(test, feature = "rec"))]
extern crate std;

use mmio::Io;

/// A little-endian CPU reads and writes a HEART doubleword byte-reversed in the model; whether the
/// chip does is unknown (OrigiNT's Hub has the same open question). One constant settles it.
pub const HEART_REG_SWAP: bool = true;

pub fn heart64<B: Io>(b: &mut B, pa: u64) -> u64 {
    let v = b.io_read(pa, 8);
    if HEART_REG_SWAP { v.swap_bytes() } else { v }
}

pub fn set_heart64<B: Io>(b: &mut B, pa: u64, v: u64) {
    b.io_write(pa, 8, if HEART_REG_SWAP { v.swap_bytes() } else { v });
}

/// HEART as a Crossbow widget, and the processor-interface block (software expectation: OpenBSD
/// `ip30.h`, Linux `heart.h`).
pub const WIDGET: u8 = 8;
pub const PI: u64 = 0x0ff0_0000;
/// The widget's own register window (small window of widget 8): identification word at offset 0.
pub const WIDGET_ID: u64 = 0x1800_0000;

pub mod pi {
    pub const MODE: u64 = 0x0;
    pub const BANK0: u64 = 0x20;
    pub const BANKS: u32 = 4;
    pub const IMR0: u64 = 0x1_0000;
    /// Processor `cpu`'s interrupt mask: one per processor, 8 bytes apart.
    pub const fn imr(cpu: u8) -> u64 {
        IMR0 + 8 * cpu as u64
    }
    pub const STATUS: u64 = 0x80;
    pub const SET_ISR: u64 = 0x1_0020;
    pub const CLR_ISR: u64 = 0x1_0028;
    pub const ISR: u64 = 0x1_0030;
    pub const IMSR: u64 = 0x1_0038;
    pub const CAUSE: u64 = 0x1_0040;
    pub const COUNT: u64 = 0x2_0000;
    pub const COMPARE: u64 = 0x3_0000;
    pub const PRID: u64 = 0x5_0000;
    /// The 52-bit counter's rate (established for revision F, 12.5011 MHz measured; the model keeps 12.5 MHz).
    pub const COUNT_HZ: u64 = 12_500_000;
    pub const COUNT_MASK: u64 = (1 << 52) - 1;
}

/// Status bits 7:4 hold one present bit for each processor found (software expectation: the PROM and the
/// IRIX kernel read them); a set disable bit leaves them set. The boot processor is always there.
pub const fn cpus_present(status: u64) -> u8 {
    let n = ((status >> 4) & 0xf).count_ones() as u8;
    if n == 0 { 1 } else { n }
}

/// Processor `cpu`'s interprocessor interrupt is pending bit 46 + `cpu`, set through `pi::SET_ISR` and cleared through
/// `pi::CLR_ISR` (software expectation: Linux `ip30-smp.c`, OpenBSD `xheartreg.h`, the IRIX kernel). Level 2, so IP4.
pub const IPI_VECTOR_BASE: u8 = 46;

pub const fn ipi_vector(cpu: u8) -> u8 {
    IPI_VECTOR_BASE + cpu
}

/// Processor `cpu`'s debugger-stop vector is 42 + `cpu` (level 2), armed with its IPI, bus-error and exception vectors in that processor's own
/// mask (established: the IRIX kernel's per-processor mask set-up; chips `platforms/ip30/dual-processor.md` G5, G7).
pub const DEBUGGER_VECTOR_BASE: u8 = 42;

pub const fn debugger_vector(cpu: u8) -> u8 {
    DEBUGGER_VECTOR_BASE + cpu
}

/// Processor `cpu`'s bus-error vector is 59 + `cpu` (level 4, Cause IP6; same sources as the debugger vector).
pub const BUS_ERROR_VECTOR_BASE: u8 = 59;

pub const fn bus_error_vector(cpu: u8) -> u8 {
    BUS_ERROR_VECTOR_BASE + cpu
}

/// The HEART exception vector, armed in every processor's mask.
pub const EXC_VECTOR: u8 = 63;

/// A Crossbow widget's error vector is `51 + ((widget + 7) & 7)`: widgets 9 to 15 give 51 to 57, widget 0 gives 58 (established: the IRIX kernel's
/// `do_heart_intr_alloc`, as chips `devices/octane-pci-module` records it).
pub const fn widget_error_vector(widget: u8) -> u8 {
    51 + ((widget + 7) & 7)
}

/// The pending bit of vector `v`.
pub const fn bit(v: u8) -> u64 {
    1 << v
}

/// HEART MODE bit 22, the software reset the stock PROM sets to restart the machine (software expectation: chips
/// `platforms/ip30/dual-processor.md` G13). Bit 23 is Linux's cold reset; the HAL does not use it.
pub const MODE_SW_RESET: u64 = 1 << 22;

/// Interrupt vectors in five levels, one per Cause line IP2 to IP6 (software expectation: Linux
/// `heart.h`, OpenBSD `xheartreg.h`): 0 to 15, 16 to 31, 32 to 49, the timer at 50, errors 51 to 63.
pub const fn level_of(vector: u8) -> u8 {
    match vector {
        0..=15 => 0,
        16..=31 => 1,
        32..=49 => 2,
        50 => 3,
        _ => 4,
    }
}

/// The Cause bit the level's line is (IP2 is Cause bit 10).
pub const fn cause_bit(level: u8) -> u32 {
    1 << (10 + level as u32)
}

/// The vectors the HAL gives Bridge pins 0 to 7: level 0, clear of the vectors Linux and the PROM use
/// (the PROM unmasks 0, 2 to 5; Linux reserves 41, 46 to 49, 57 and the error bits).
pub const PIN_VECTOR_BASE: u8 = 8;

pub const fn pin_vector(pin: u8) -> u8 {
    PIN_VECTOR_BASE + pin
}

pub const fn vector_pin(vector: u8) -> Option<u8> {
    if vector >= PIN_VECTOR_BASE && vector < PIN_VECTOR_BASE + 8 { Some(vector - PIN_VECTOR_BASE) } else { None }
}

/// The level 0 vectors the HAL routes Bridge pins to: the onboard Bridge's 8 to 15 and the first `expansion_pins` for the expansions' Bridges.
/// Every other level 0 vector is free for a widget that raises its own (the VPro board's sources).
pub const fn pin_vectors(expansion_pins: u32) -> u64 {
    (0xffu64 << PIN_VECTOR_BASE) | ((1u64 << expansion_pins) - 1)
}

/// The Bridge inputs an expansion with cards in the device slots of `present` (bit d: device d) can raise: each device's own and its partner's
/// (`bridge::pci::octane_module_pin`, software expectation).
pub const fn module_pins(present: u8) -> u8 {
    let mut m = 0;
    let mut d = 0;
    while d < 8 {
        if present >> d & 1 != 0 {
            m |= 1 << d | 1 << (d ^ 4);
        }
        d += 1;
    }
    m
}

/// HEART's revision: the top nibble of its widget identification word (software expectation: the IRIX kernel's allocator tests it against 3).
pub const fn revision(widget_id: u32) -> u8 {
    (widget_id >> 28) as u8
}

/// A Bridge interrupt packet reaches HEART as a Crosstalk write to widget 8, address `0x80`
/// (the destination OpenBSD and Linux program into the onboard Bridge).
pub const INT_DEST_ADDRESS: u32 = 0x80;

/// The Bridge's interrupt destination pair for HEART: upper holds the widget in bits 19:16 and address
/// bits 47:32, lower the address bits 31:0.
pub const fn int_destination() -> (u32, u32) {
    ((WIDGET as u32) << 16, INT_DEST_ADDRESS)
}

/// HEART's own widget-error registers, in widget 8's small window, and the bits a failed probe leaves (established for the accesses: the
/// IRIX kernel's `badaddr`; chips `platforms/ip30/dual-processor.md`). That an empty widget sets exactly these two is a software expectation.
pub mod widget_err {
    pub const CMDWORD: u64 = super::WIDGET_ID + 0x40;
    pub const TYPE: u64 = super::WIDGET_ID + 0x60;
    /// WID_ERR_TYPE bit 3: a PIO read nothing answered.
    pub const PIO_RD_TIMEOUT: u64 = 1 << 3;
    /// CAUSE bit 16: a widget holds an error.
    pub const CAUSE_WIDGET_ERR: u64 = 1 << 16;
}

/// Clears what an earlier probe left: the command word to zero, then WID_ERR_TYPE and CAUSE written back as read (write-one-to-clear, inferred).
pub fn clear_widget_errors<B: Io>(b: &mut B) {
    set_heart64(b, widget_err::CMDWORD, 0);
    let ty = heart64(b, widget_err::TYPE);
    set_heart64(b, widget_err::TYPE, ty);
    let cause = heart64(b, PI + pi::CAUSE);
    set_heart64(b, PI + pi::CAUSE, cause);
}

/// Runs `access` the way the IRIX kernel probes an address that may not answer: error state cleared first, and afterwards a read time-out
/// or CAUSE bit 16 means nothing answered, whatever `access` returned. The state is cleared again so the HAL never sees the probe's error.
pub fn guarded_access<B: Io, T>(b: &mut B, access: impl FnOnce(&mut B) -> Option<T>) -> Option<T> {
    clear_widget_errors(b);
    let got = access(b);
    b.sync();
    let cause = heart64(b, PI + pi::CAUSE);
    let ty = heart64(b, widget_err::TYPE);
    clear_widget_errors(b);
    if cause & widget_err::CAUSE_WIDGET_ERR != 0 || ty & widget_err::PIO_RD_TIMEOUT != 0 { None } else { got }
}

/// Memory bank descriptors (32-bit words at `pi::BANK0`): bit 31 valid, bits 21:16 the size in 32 MiB
/// units less one, bits 8:0 the base in 32 MiB units above `0x20000000`.
pub mod bank {
    pub const VALID: u32 = 1 << 31;
    pub const UNIT: u64 = 32 << 20;
    pub const BASE_MASK: u32 = 0x1ff;
    /// The base that, with `x-heart-bank-wrap` in QEMU, puts a bank at physical 0 (not hardware).
    pub const WRAP_BASE: u32 = 0x1f0;

    pub const fn valid(d: u32) -> bool {
        d & VALID != 0
    }

    pub const fn bytes(d: u32) -> u64 {
        if valid(d) { (((d >> 16) & 0x3f) as u64 + 1) * UNIT } else { 0 }
    }

    /// Where the processor sees the bank: `0x20000000` plus the base, modulo 2^34.
    pub const fn phys(d: u32) -> u64 {
        (0x2000_0000 + (d & BASE_MASK) as u64 * UNIT) & ((1 << 34) - 1)
    }

    /// The descriptor with its base moved to the wrap.
    pub const fn wrapped(d: u32) -> u32 {
        (d & !BASE_MASK) | (((d & BASE_MASK) + WRAP_BASE) & BASE_MASK)
    }
}

/// The PROM's restart: ORs MODE's software-reset bit (inferred to reset the machine; the PROM's stores to it are established).
pub fn software_reset<B: Io>(b: &mut B) {
    let mode = heart64(b, PI + pi::MODE);
    set_heart64(b, PI + pi::MODE, mode | MODE_SW_RESET);
}

/// A recorder whose HEART counter and CP0 Count follow one clock, Count at `count_hz`.
#[cfg(any(test, feature = "rec"))]
pub fn recorder_with_clock(count_hz: u64) -> mmio::rec::Recorder {
    mmio::rec::Recorder::with_clock(count_hz, mmio::rec::RtClock { pa: PI + pi::COUNT, hz: pi::COUNT_HZ, swapped: HEART_REG_SWAP })
}

#[cfg(test)]
mod tests {
    use super::*;
    use mmio::rec::Recorder;

    #[test]
    fn a_software_reset_ors_bit_22_into_mode_and_keeps_the_rest() {
        let mut r = Recorder::new();
        r.regs.insert(PI + pi::MODE, 0x0920_0000_0000_0000u64.swap_bytes());
        software_reset(&mut r);
        assert_eq!(r.io_writes(), [(PI + pi::MODE, 8, (0x0920_0000_0000_0000u64 | MODE_SW_RESET).swap_bytes())]);
    }

    #[test]
    fn the_restart_bit_is_the_proms_software_reset_and_not_linuxs_cold_reset() {
        assert_eq!(MODE_SW_RESET, 0x40_0000);
    }

    #[test]
    fn vectors_fall_into_the_five_levels_by_cause_line() {
        assert_eq!([level_of(0), level_of(15), level_of(16), level_of(31), level_of(32), level_of(49)], [0, 0, 1, 1, 2, 2]);
        assert_eq!([level_of(50), level_of(51), level_of(63)], [3, 4, 4]);
        assert_eq!([cause_bit(0), cause_bit(1), cause_bit(4)], [1 << 10, 1 << 11, 1 << 14]);
    }

    #[test]
    fn bridge_pins_take_level_0_vectors_the_prom_leaves_alone() {
        for pin in 0..8 {
            let v = pin_vector(pin);
            assert_eq!(level_of(v), 0);
            assert_eq!(vector_pin(v), Some(pin));
            assert!(![0, 2, 3, 4, 5].contains(&v), "the PROM's device bits");
        }
        assert_eq!(vector_pin(7), None);
        assert_eq!(vector_pin(16), None);
    }

    #[test]
    fn the_pin_vectors_are_the_onboard_bridges_and_the_first_few_below_them() {
        assert_eq!(pin_vectors(0), 0xff00);
        assert_eq!(pin_vectors(6), 0xff00 | 0b11_1111);
        assert_eq!(pin_vectors(8), 0xffff);
    }

    #[test]
    fn a_module_with_cards_in_devices_1_to_3_raises_six_inputs() {
        assert_eq!(module_pins(0b1110), 0b1110_1110);
        assert_eq!(module_pins(0b0010), 0b0010_0010);
        assert_eq!(module_pins(0), 0);
    }

    #[test]
    fn the_revision_is_the_top_nibble_of_the_widget_id() {
        assert_eq!([revision(0x3c01_0c01), revision(0xf000_0000), revision(0x0fff_ffff)], [3, 15, 0]);
    }

    #[test]
    fn each_processor_has_its_own_mask_and_ipi_bit() {
        assert_eq!((pi::imr(0), pi::imr(1)), (pi::IMR0, pi::IMR0 + 8));
        assert_eq!((ipi_vector(0), ipi_vector(1)), (46, 47));
        assert_eq!(level_of(ipi_vector(1)), 2, "an IPI is a level 2 bit, Cause IP4");
    }

    #[test]
    fn the_per_processor_vectors_follow_the_chips_page() {
        assert_eq!((debugger_vector(0), debugger_vector(1)), (42, 43));
        assert_eq!((bus_error_vector(0), bus_error_vector(1)), (59, 60));
        assert_eq!(EXC_VECTOR, 63);
        for cpu in 0..2 {
            assert_eq!(level_of(debugger_vector(cpu)), 2, "Cause IP4, with the IPI");
            assert_eq!(level_of(bus_error_vector(cpu)), 4, "Cause IP6");
        }
        assert_eq!(bit(ipi_vector(1)), 1 << 47);
    }

    #[test]
    fn a_widgets_error_vector_wraps_with_heart_on_58() {
        assert_eq!([9, 10, 13, 15].map(widget_error_vector), [51, 52, 55, 57]);
        assert_eq!(widget_error_vector(0), 58, "the Crossbow's own widget");
        assert!((9..=15).all(|w| level_of(widget_error_vector(w)) == 4));
    }

    #[test]
    fn the_processor_count_is_the_present_bits_of_status() {
        assert_eq!(cpus_present(0x118), 1, "revision 4, one processor");
        assert_eq!(cpus_present(0x8118), 1, "revision F, one processor");
        assert_eq!(cpus_present(0x138), 2);
        assert_eq!(cpus_present(0x8138), 2);
        assert_eq!(cpus_present(0x100), 1, "the boot processor is always there");
    }

    #[test]
    fn the_destination_names_widget_8_and_offset_0x80() {
        assert_eq!(int_destination(), (0x0008_0000, 0x80));
    }

    #[test]
    fn a_256_mib_bank_wraps_to_physical_zero() {
        let d = 0x8147_0000;
        assert_eq!(bank::bytes(d), 256 << 20);
        assert_eq!(bank::phys(d), 0x2000_0000);
        let w = bank::wrapped(d);
        assert_eq!(w, 0x8147_01f0);
        assert_eq!(bank::phys(w), 0, "base 0x1f0 lands at 2^34, which is physical 0");
        assert_eq!(bank::phys(bank::wrapped(0x8107_0008)), 0x1000_0000, "a second bank follows the first");
        assert!(!bank::valid(0));
        assert_eq!(bank::bytes(0), 0);
    }

    /// A widget 8 that latches errors for reads of `dead` and clears the written-back bits, as the probe protocol assumes.
    struct Heart {
        regs: std::collections::BTreeMap<u64, u64>,
        dead: u64,
    }

    impl Io for Heart {
        fn io_read(&mut self, pa: u64, _: u8) -> u64 {
            if pa == self.dead {
                *self.regs.entry(PI + pi::CAUSE).or_default() |= widget_err::CAUSE_WIDGET_ERR;
                *self.regs.entry(widget_err::TYPE).or_default() |= widget_err::PIO_RD_TIMEOUT;
                return 0xffff_ffff;
            }
            self.regs.get(&pa).copied().unwrap_or(0).swap_bytes()
        }
        fn io_write(&mut self, pa: u64, _: u8, v: u64) {
            let e = self.regs.entry(pa).or_default();
            *e = if pa == widget_err::TYPE || pa == PI + pi::CAUSE { *e & !v.swap_bytes() } else { v.swap_bytes() };
        }
        fn sync(&mut self) {}
    }

    #[test]
    fn a_read_nothing_answers_fails_and_leaves_no_error_behind() {
        let mut h = Heart { regs: Default::default(), dead: 0x1e00_0004 };
        assert_eq!(guarded_access(&mut h, |b| Some(b.io_read(0x1e00_0004, 4) as u32)), None);
        assert_eq!(h.regs[&widget_err::TYPE], 0);
        assert_eq!(h.regs[&(PI + pi::CAUSE)], 0);
        assert_eq!(guarded_access(&mut h, |b| Some(b.io_read(0x1d00_0004, 4) as u32)), Some(0));
    }

    #[test]
    fn a_bus_error_on_the_access_fails_it() {
        let mut h = Heart { regs: Default::default(), dead: 0 };
        assert_eq!(guarded_access::<_, u32>(&mut h, |_| None), None);
    }

    #[test]
    fn an_error_an_earlier_probe_left_does_not_fail_the_next_one() {
        let mut h = Heart { regs: Default::default(), dead: 0x1e00_0004 };
        h.regs.insert(widget_err::TYPE, widget_err::PIO_RD_TIMEOUT);
        h.regs.insert(PI + pi::CAUSE, widget_err::CAUSE_WIDGET_ERR);
        assert_eq!(guarded_access(&mut h, |_| Some(7u32)), Some(7));
    }

    #[test]
    fn a_register_goes_byte_reversed_to_the_model() {
        let mut r = Recorder::new();
        set_heart64(&mut r, PI + pi::IMR0, 0x0102);
        assert_eq!(r.io_writes(), [(PI + pi::IMR0, 8, 0x0102u64.swap_bytes())]);
        assert_eq!(heart64(&mut r, PI + pi::IMR0), 0x0102);
    }

    #[test]
    fn the_counter_reads_through_the_clock_model() {
        let mut r = recorder_with_clock(97_500_000);
        let a = heart64(&mut r, PI + pi::COUNT);
        let b = heart64(&mut r, PI + pi::COUNT);
        assert!(b >= a);
    }
}
