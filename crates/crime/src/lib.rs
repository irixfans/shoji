//! CRIME, the O2's system controller (CRIME and MACE share one bus rule, see [`rule`]).
#![no_std]
#![cfg_attr(all(target_arch = "mips", feature = "nt"), feature(asm_experimental_arch))]

pub mod blend;
pub mod gdi;
pub mod probe;
pub mod refresh;
pub mod tex;
pub mod tri;
#[cfg(all(target_arch = "mips", feature = "nt"))]
pub mod nt_io;

/// The register-access trait the probe and the tables are written against, for a driver that builds its own windows.
pub use mmio::Io;

pub const BASE: u64 = 0x1400_0000;
pub const ID: u64 = BASE;
pub const CONTROL: u64 = BASE + 0x08;
pub const INT_STATUS: u64 = BASE + 0x10;
pub const INT_MASK: u64 = BASE + 0x18;
pub const TIMER: u64 = BASE + 0x38;
/// CPU interface control: bit 11 is the cold reset.
pub const CONTROL_COLD_RESET: u64 = 1 << 11;

/// How a little-endian CPU sees CRIME and MACE wide registers, read from the machine by [`rule::init`].
/// Pass-through is the chips page's inference (`devices/re/memory.md`, "CPU access widths"), reversal is
/// unknown there and is what the QEMU O2 model implements.
pub mod rule {
    use super::BASE;
    use core::sync::atomic::{AtomicU8, Ordering::Relaxed};
    use mmio::{Io, Lane};

    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub enum Rule {
        Reversed = 0,
        PassThrough = 1,
    }

    /// Non-zero so the static lands in `.data`; drivers' images refuse a `.bss` section.
    const UNSET: u8 = 0xff;
    static RULE: AtomicU8 = AtomicU8::new(UNSET);

    /// The detected rule. Host tests that never call [`init`] get `Reversed`; on the target an access before
    /// detection panics rather than guess.
    pub fn current() -> Rule {
        match RULE.load(Relaxed) {
            0 => Rule::Reversed,
            1 => Rule::PassThrough,
            _ if cfg!(target_os = "none") => panic!("CRIME byte-order rule not detected"),
            _ => Rule::Reversed,
        }
    }

    /// Reads the CRIME ID with one `ld` at `base` and stores the rule it shows; on an ID that fits neither
    /// pattern stores nothing and returns the value read. `base` is where the CRIME registers are mapped.
    pub fn init_at<B: Io>(b: &mut B, base: u64) -> Result<Rule, u64> {
        let r = Rule::detect(b, base)?;
        RULE.store(r as u8, Relaxed);
        Ok(r)
    }

    pub fn init<B: Io>(b: &mut B) -> Result<Rule, u64> {
        init_at(b, BASE)
    }

    /// Family 0xa is the specification's; 0xb is accepted too (an earlier model build read 0xb1).
    fn id_byte(v: u64) -> bool {
        v >> 8 == 0 && matches!(v >> 4, 0xa | 0xb)
    }

    impl Rule {
        /// The ID is a byte in the low lane under pass-through and in the top lane when reversed.
        pub fn detect<B: Io>(b: &mut B, base: u64) -> Result<Rule, u64> {
            let v = b.read64(base);
            if id_byte(v) {
                Ok(Rule::PassThrough)
            } else if id_byte(v.swap_bytes()) {
                Ok(Rule::Reversed)
            } else {
                Err(v)
            }
        }

        /// The bus rule in `mmio`'s terms: CRIME's pass-through mirrors a narrow access within its doubleword.
        pub const fn lane(self) -> Lane {
            match self {
                Rule::Reversed => Lane::Reversed,
                Rule::PassThrough => Lane::Xor4,
            }
        }

        /// A wide register value as the CPU sees it on the bus (the same conversion both ways).
        pub const fn wire32(self, v: u32) -> u32 {
            self.lane().wire32(v)
        }
        pub const fn wire64(self, v: u64) -> u64 {
            self.lane().wire64(v)
        }

        pub fn read32<B: Io>(self, b: &mut B, pa: u64) -> u32 {
            self.lane().read32(b, pa)
        }
        pub fn write32<B: Io>(self, b: &mut B, pa: u64, v: u32) {
            self.lane().write32(b, pa, v)
        }
        pub fn read64<B: Io>(self, b: &mut B, pa: u64) -> u64 {
            self.lane().read64(b, pa)
        }
        pub fn write64<B: Io>(self, b: &mut B, pa: u64, v: u64) {
            self.lane().write64(b, pa, v)
        }

        /// How to store `b` (1, 2, 4 or 8 bytes) so a device reading RAM by byte address, big-endian, finds them in
        /// order at byte offset `off` (a multiple of `b.len()`): the offset to store at and the little-endian integer to
        /// store there. Reversed keeps byte addresses; PassThrough puts a narrow store in the mirror position of its
        /// doubleword and keeps the value.
        pub fn ram_store(self, off: usize, b: &[u8]) -> (usize, u64) {
            let n = b.len();
            let be = b.iter().fold(0u64, |v, &x| v << 8 | x as u64);
            match self {
                Rule::Reversed => (off, be.swap_bytes() >> (64 - 8 * n)),
                Rule::PassThrough => (off ^ (8 - n), be),
            }
        }

        /// The inverse of [`Rule::ram_store`]: the offset to load `n` bytes from so they are the ones the device sees at
        /// byte offset `off`, and (with [`Rule::ram_bytes`]) the bytes in order from the integer that load returns.
        pub fn ram_load(self, off: usize, n: usize) -> usize {
            match self {
                Rule::Reversed => off,
                Rule::PassThrough => off ^ (8 - n),
            }
        }

        /// The `n` bytes, in the device's byte order, that a load at [`Rule::ram_load`]'s offset returned `v` for.
        pub fn ram_bytes(self, v: u64, n: usize) -> [u8; 8] {
            let mut b = [0u8; 8];
            match self {
                Rule::Reversed => b[..n].copy_from_slice(&v.to_le_bytes()[..n]),
                Rule::PassThrough => b[..n].copy_from_slice(&v.to_be_bytes()[8 - n..]),
            }
            b
        }
    }

    pub fn wire32(v: u32) -> u32 {
        current().wire32(v)
    }
    pub fn wire64(v: u64) -> u64 {
        current().wire64(v)
    }
    pub fn read32<B: Io>(b: &mut B, pa: u64) -> u32 {
        current().read32(b, pa)
    }
    pub fn write32<B: Io>(b: &mut B, pa: u64, v: u32) {
        current().write32(b, pa, v)
    }
    pub fn read64<B: Io>(b: &mut B, pa: u64) -> u64 {
        current().read64(b, pa)
    }
    pub fn write64<B: Io>(b: &mut B, pa: u64, v: u64) {
        current().write64(b, pa, v)
    }

    /// A field of a descriptor in RAM that a device reads: big-endian by byte address.
    pub fn be32(v: u32) -> u32 {
        v.to_be()
    }
    pub fn be64(v: u64) -> u64 {
        v.to_be()
    }
}

pub fn id<B: Io>(b: &mut B) -> u64 {
    rule::read64(b, ID)
}

pub fn control<B: Io>(b: &mut B) -> u64 {
    rule::read64(b, CONTROL)
}

pub fn set_control<B: Io>(b: &mut B, v: u64) {
    rule::write64(b, CONTROL, v)
}

pub fn int_status<B: Io>(b: &mut B) -> u64 {
    rule::read64(b, INT_STATUS)
}

pub fn set_int_mask<B: Io>(b: &mut B, v: u64) {
    rule::write64(b, INT_MASK, v)
}

/// The 64-bit free-running counter the clock calibration reads.
pub fn timer<B: Io>(b: &mut B) -> u64 {
    rule::read64(b, TIMER)
}

#[cfg(test)]
extern crate std;

#[cfg(test)]
mod tests {
    use super::rule::{self, Rule};
    use super::*;
    use std::collections::HashMap;
    use std::sync::Mutex;

    /// The rule is process-wide, so the tests that set it run one at a time.
    static ONE_AT_A_TIME: Mutex<()> = Mutex::new(());

    /// CRIME's registers as a big-endian machine sees them, behind the lanes of each rule.
    struct Bus(Rule, HashMap<u64, u64>);

    impl Bus {
        fn new(rule: Rule, regs: &[(u64, u64)]) -> Bus {
            Bus(rule, regs.iter().copied().collect())
        }
        fn dword(&self, pa: u64) -> u64 {
            self.1.get(&(pa & !7)).copied().unwrap_or(0)
        }
    }

    impl Io for Bus {
        fn io_read(&mut self, pa: u64, bytes: u8) -> u64 {
            let d = self.dword(pa);
            match (self.0, bytes) {
                (Rule::Reversed, 8) => d.swap_bytes(),
                (Rule::Reversed, 4) => ((if pa & 4 == 0 { d >> 32 } else { d }) as u32).swap_bytes() as u64,
                (Rule::PassThrough, 8) => d,
                (Rule::PassThrough, 4) => (if pa & 4 == 0 { d } else { d >> 32 }) as u32 as u64,
                _ => panic!("width {bytes}"),
            }
        }
        fn io_write(&mut self, pa: u64, bytes: u8, v: u64) {
            let d = self.dword(pa);
            let new = match (self.0, bytes) {
                (Rule::Reversed, 8) => v.swap_bytes(),
                (Rule::Reversed, 4) if pa & 4 == 0 => d & 0xffff_ffff | ((v as u32).swap_bytes() as u64) << 32,
                (Rule::Reversed, 4) => d & !0xffff_ffff | (v as u32).swap_bytes() as u64,
                (Rule::PassThrough, 8) => v,
                (Rule::PassThrough, 4) if pa & 4 == 0 => d & !0xffff_ffff | v as u32 as u64,
                (Rule::PassThrough, 4) => d & 0xffff_ffff | v << 32,
                _ => panic!("width {bytes}"),
            };
            self.1.insert(pa & !7, new);
        }
        fn sync(&mut self) {}
    }

    fn crime(rule: Rule) -> Bus {
        Bus::new(rule, &[(ID, 0xb1), (CONTROL, 0x2a0)])
    }

    #[test]
    fn detects_each_rule_from_the_id() {
        let _g = ONE_AT_A_TIME.lock().unwrap_or_else(|e| e.into_inner());
        for r in [Rule::Reversed, Rule::PassThrough] {
            assert_eq!(rule::init(&mut crime(r)), Ok(r));
            assert_eq!(rule::current(), r);
        }
    }

    #[test]
    fn cold_reset_sets_bit_11_under_each_rule() {
        let _g = ONE_AT_A_TIME.lock().unwrap_or_else(|e| e.into_inner());
        for r in [Rule::Reversed, Rule::PassThrough] {
            let mut bus = crime(r);
            rule::init(&mut bus).unwrap();
            assert_eq!(id(&mut bus), 0xb1);
            let c = control(&mut bus);
            set_control(&mut bus, c | CONTROL_COLD_RESET);
            assert_eq!(bus.dword(CONTROL), 0x2a0 | CONTROL_COLD_RESET);
        }
    }

    #[test]
    fn a_word_register_follows_the_lane_of_each_rule() {
        let _g = ONE_AT_A_TIME.lock().unwrap_or_else(|e| e.into_inner());
        for r in [Rule::Reversed, Rule::PassThrough] {
            let mut bus = Bus::new(r, &[(0x1f08_0008, 0x1122_3344_5566_7788)]);
            rule::init_at(&mut crime(r), BASE).unwrap();
            assert_eq!(rule::read32(&mut bus, 0x1f08_0008), 0x1122_3344);
            assert_eq!(rule::read32(&mut bus, 0x1f08_000c), 0x5566_7788);
            rule::write32(&mut bus, 0x1f08_000c, 0xaabb_ccdd);
            assert_eq!(bus.dword(0x1f08_0008), 0x1122_3344_aabb_ccdd);
        }
    }

    #[test]
    fn an_id_that_matches_neither_pattern_is_refused() {
        let _g = ONE_AT_A_TIME.lock().unwrap_or_else(|e| e.into_inner());
        rule::init(&mut crime(Rule::PassThrough)).unwrap();
        for v in [0u64, 0x00b1_0000_0000_0000, 0x0000_0000_0000_01b1, 0x0000_0000_0000_00c1] {
            let mut bus = Bus::new(Rule::PassThrough, &[(ID, v)]);
            assert_eq!(rule::init(&mut bus), Err(v));
            assert_eq!(rule::current(), Rule::PassThrough, "a refused ID keeps the earlier rule");
        }
    }

    /// What a device that reads RAM big-endian by byte address finds after the stores `ram_store` asks for.
    fn device_view(rule: Rule, mem: &mut [u8; 16], off: usize, b: &[u8]) {
        let (at, v) = rule.ram_store(off, b);
        let le = v.to_le_bytes();
        mem[at..at + b.len()].copy_from_slice(&le[..b.len()]);
    }

    #[test]
    fn ram_stores_reach_a_big_endian_device_in_order_under_each_rule() {
        for rule in [Rule::Reversed, Rule::PassThrough] {
            for (off, b) in [(0usize, &[1u8, 2, 3, 4, 5, 6, 7, 8][..]), (8, &[9, 10, 11, 12][..]), (12, &[13, 14][..]), (14, &[15][..])] {
                let mut mem = [0u8; 16];
                device_view(rule, &mut mem, off, b);
                // the device sees memory by byte address (Reversed) or each doubleword's bytes reversed (PassThrough)
                let seen: std::vec::Vec<u8> = match rule {
                    Rule::Reversed => mem.to_vec(),
                    Rule::PassThrough => mem.chunks(8).flat_map(|d| d.iter().rev().copied()).collect(),
                };
                assert_eq!(&seen[off..off + b.len()], b, "{rule:?} at {off}");
            }
        }
    }

    #[test]
    fn a_ram_load_returns_the_bytes_a_ram_store_put_there() {
        for rule in [Rule::Reversed, Rule::PassThrough] {
            for (off, b) in [(0usize, &[1u8, 2, 3, 4, 5, 6, 7, 8][..]), (8, &[9, 10, 11, 12][..]), (12, &[13, 14][..]), (14, &[15][..])] {
                let mut mem = [0u8; 16];
                device_view(rule, &mut mem, off, b);
                let at = rule.ram_load(off, b.len());
                let mut le = [0u8; 8];
                le[..b.len()].copy_from_slice(&mem[at..at + b.len()]);
                assert_eq!(&rule.ram_bytes(u64::from_le_bytes(le), b.len())[..b.len()], b, "{rule:?} at {off}");
            }
        }
    }

    #[test]
    fn descriptor_fields_are_big_endian_by_byte_address() {
        assert_eq!(rule::be32(0x1122_3344).to_le_bytes(), [0x11, 0x22, 0x33, 0x44]);
        assert_eq!(rule::be64(1).to_le_bytes(), [0, 0, 0, 0, 0, 0, 0, 1]);
    }

    /// The rule as it was before it moved to `mmio`: address and value of each access.
    fn old_lane(rule: Rule, pa: u64, bytes: u64) -> u64 {
        match rule {
            Rule::Reversed => pa,
            Rule::PassThrough => pa ^ (8 - bytes),
        }
    }

    fn old_wire32(rule: Rule, v: u32) -> u32 {
        if rule == Rule::Reversed { v.swap_bytes() } else { v }
    }

    fn old_wire64(rule: Rule, v: u64) -> u64 {
        if rule == Rule::Reversed { v.swap_bytes() } else { v }
    }

    const ADDRS: [u64; 5] = [ID, CONTROL, 0x1f08_0008, 0x1f08_000c, 0x1f08_0010];
    const VALUES: [u64; 4] = [0, 0x1122_3344_5566_7788, 0xffff_ffff_0000_0001, 0x8000_0000_0000_00ff];

    #[test]
    fn the_moved_rule_issues_the_old_addresses_and_values() {
        use mmio::rec::Recorder;
        for rule in [Rule::Reversed, Rule::PassThrough] {
            let (mut new, mut old) = (Recorder::new(), Recorder::new());
            for pa in ADDRS {
                for v in VALUES {
                    let v32 = v as u32;
                    rule.write32(&mut new, pa, v32);
                    old.write32(old_lane(rule, pa, 4), old_wire32(rule, v32));
                    rule.write64(&mut new, pa, v);
                    old.write64(old_lane(rule, pa, 8), old_wire64(rule, v));
                    // what each rule's stores left behind is what the loads read back
                    let (r32, r64) = (rule.read32(&mut new, pa), rule.read64(&mut new, pa));
                    assert_eq!((old_wire32(rule, old.read32(old_lane(rule, pa, 4))), old_wire64(rule, old.read64(old_lane(rule, pa, 8)))), (r32, r64));
                    assert_eq!(rule.wire32(v32), old_wire32(rule, v32));
                    assert_eq!(rule.wire64(v), old_wire64(rule, v));
                }
            }
            assert_eq!(new.ops, old.ops, "{rule:?}");
            assert!(!new.ops.is_empty());
        }
    }

    #[test]
    fn the_rules_map_onto_the_mmio_rule() {
        assert_eq!(Rule::Reversed.lane(), mmio::Lane::Reversed);
        assert_eq!(Rule::PassThrough.lane(), mmio::Lane::Xor4);
    }
}
