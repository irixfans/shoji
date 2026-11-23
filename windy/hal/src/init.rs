//! Phase 0 of `HalInitSystem` (design 4.1), as one function over the hardware backend and a
//! small trait for what the kernel offers, so the order is tested on the host.
use crate::banner::Info;
use crate::cache::{self, Geometry, GeometryError};
use crate::{clock, irq};
use hal_common::clock::{stall_scale, TIME_INCREMENT};
use ip22hw::backend::{Layout, Regs};
use ip22hw::cpu::{self, Class};
use ip22hw::hpc3;
use ip22hw::hw::Hw;
use ip22hw::int3::Int3;
use ip22hw::ioc::{self, Board};
use ip22hw::{mc, timer};

pub const MISMATCHED_HAL: u32 = 0x79;
/// R4000, R4400 and R5000 have 48 TLB entries (established), the R4600 too (inferred).
pub const TB_ENTRIES: u32 = 48;
pub const PROCESS_IDS: u32 = 256;
/// `KeSetTimeIncrement(max, min)` in 100 ns units, as the shipped HALs.
pub const TIME_INCREMENT_MIN: u32 = 10_000;

/// `WNDY`: the bug check the HAL raises itself, parameter 1 naming the cause.
pub const HAL_BUGCHECK: u32 = 0x574e_4459;
pub const WHY_UNSUPPORTED_CPU: u32 = 0x10;
pub const WHY_COUNT_DOES_NOT_RUN: u32 = 0x12;
pub const WHY_NO_SECONDARY_SIZE: u32 = 0x15;
pub const WHY_DMA_RANGE: u32 = 0x16;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BugCheck {
    pub code: u32,
    pub a: u32,
    pub b: u32,
}

pub trait Kernel {
    fn prcb_major_version(&self) -> u16;
    fn set_tb_entries(&mut self, n: u32);
    fn set_process_ids(&mut self, n: u32);
    fn install_irql_tables(&mut self, mask: [u8; 32], table: [u8; 9]);
    /// The bus error routines, the cache error routine and the interrupt entries.
    fn install_error_routines(&mut self);
    fn install_interrupt_entries(&mut self);
    fn set_stall_scale(&mut self, scale: u32);
    fn set_dispatch_table_version(&mut self, v: u32);
    fn set_time_increment(&mut self, max: u32, min: u32);
    /// The caches' fill sizes and the kernel's cache policy, once it has them.
    fn geometry(&self, cpu: &cpu::Cpu) -> Result<Geometry, GeometryError>;
}

pub struct Phase0 {
    pub board: Board,
    pub cpu: cpu::Cpu,
    pub geometry: Geometry,
    pub count_hz: u32,
    pub int3: Int3,
    pub banner: Info,
}

pub fn phase0<H: Hw, K: Kernel>(h: &mut H, k: &mut K) -> Result<Phase0, BugCheck> {
    let major = k.prcb_major_version();
    if major != 1 {
        return Err(BugCheck { code: MISMATCHED_HAL, a: 1, b: major as u32 });
    }

    // 1. the board and the revisions, read before anything is changed
    let sysid = ioc::sysid(h);
    let board = Board::from_sysid(sysid);
    let (ioc_chip_rev, ioc_board_rev) = ioc::revisions(sysid);
    let mc_rev = mc::revision(h);

    // 2. the CPU part picks the cache class; a board-level cache is retired before anything runs
    let (prid, config) = (h.prid(), h.config());
    let Some(cpu) = cpu::decode(prid, config) else {
        return Err(BugCheck { code: HAL_BUGCHECK, a: WHY_UNSUPPORTED_CPU, b: prid });
    };
    let geometry = match k.geometry(&cpu) {
        Ok(g) => g,
        Err(GeometryError::NoSecondarySize) => return Err(BugCheck { code: HAL_BUGCHECK, a: WHY_NO_SECONDARY_SIZE, b: prid }),
    };
    if cpu.class == Class::C {
        cache::retire_board_cache(h, &geometry);
    }
    k.set_tb_entries(TB_ENTRIES);
    k.set_process_ids(PROCESS_IDS);

    // 3. tables and error routines
    k.install_irql_tables(irq::irql_mask(), irq::irql_table());
    k.install_error_routines();
    k.install_interrupt_entries();

    // 4. everything on INT3 masked, the 8254 parked and its interrupts cleared; HPC3 reads
    //    descriptors little-endian
    let int3 = Int3::new(board);
    timer::park(h, &int3);
    let mut regs = Regs::new(hpc3::Window { hw: &mut *h, count_hz: 0 }, Layout::SCSI0);
    hpc3::set_descriptor_endian_little(&mut regs);

    // 5. the clock
    let cal = timer::calibrate(h);
    if cal.count_hz == 0 {
        return Err(BugCheck { code: HAL_BUGCHECK, a: WHY_COUNT_DOES_NOT_RUN, b: 0 });
    }
    k.set_stall_scale(stall_scale(cal.count_hz));
    clock::park_compare(h);
    k.set_dispatch_table_version(1);
    k.set_time_increment(TIME_INCREMENT, TIME_INCREMENT_MIN);

    let banner = Info {
        board,
        mc_rev,
        ioc_chip_rev,
        ioc_board_rev,
        cpu: cpu.part,
        count_hz: cal.count_hz,
        disagrees: (!cal.agrees()).then_some(cal.count_hz_rpss),
    };
    Ok(Phase0 { board, cpu, geometry, count_hz: cal.count_hz, int3, banner })
}

#[cfg(test)]
mod tests {
    use super::*;
    use ip22hw::hw::BoardCache;
    use ip22hw::map::{HPC3, IOC, MC, MC_RPSS};
    use ip22hw::rec::{Op, Recorder};
    use std::string::String;
    use std::vec::Vec;

    #[derive(Default)]
    struct Kern {
        major: u16,
        s_size: u32,
        log: Vec<String>,
    }

    impl Kernel for Kern {
        fn prcb_major_version(&self) -> u16 {
            self.major
        }
        fn set_tb_entries(&mut self, n: u32) {
            self.log.push(std::format!("tb {n}"));
        }
        fn set_process_ids(&mut self, n: u32) {
            self.log.push(std::format!("pid {n}"));
        }
        fn install_irql_tables(&mut self, mask: [u8; 32], table: [u8; 9]) {
            self.log.push(std::format!("irql {} {:?}", mask[8], table));
        }
        fn install_error_routines(&mut self) {
            self.log.push("errors".into());
        }
        fn install_interrupt_entries(&mut self) {
            self.log.push("entries".into());
        }
        fn set_stall_scale(&mut self, s: u32) {
            self.log.push(std::format!("stall {s}"));
        }
        fn set_dispatch_table_version(&mut self, v: u32) {
            self.log.push(std::format!("dispatch {v}"));
        }
        fn set_time_increment(&mut self, a: u32, b: u32) {
            self.log.push(std::format!("increment {a} {b}"));
        }
        fn geometry(&self, cpu: &cpu::Cpu) -> Result<Geometry, GeometryError> {
            Geometry::of(cpu, 0x18, self.s_size)
        }
    }

    /// An Indy with an R4400PC: Count at 75 MHz, which the 8254 and the MC counter both see.
    fn indy() -> Recorder {
        let mut r = Recorder::new();
        r.set(8, IOC + 0x58, 0x0a);
        r.set(32, MC + 0x18, 3);
        r.prid = 0x0450;
        r.config = (2 << 9) | (2 << 6) | (1 << 5) | (1 << 4) | (1 << 17);
        for _ in 0..3 {
            // 21 ms: 1_575_000 Count ticks, 210_000 MC ticks
            r.queue(8, IOC + 0xb8, 15_000 & 0xff);
            r.queue(8, IOC + 0xb8, 15_000 >> 8);
            r.queue(8, IOC + 0xb8, 9_000 & 0xff);
            r.queue(8, IOC + 0xb8, 9_000 >> 8);
        }
        for _ in 0..3 {
            for c in [0u32, 1, 1_575_000] {
                r.queue_count(c);
            }
            for v in [0u32, 100_000, 210_000] {
                r.queue(32, MC_RPSS, v);
            }
        }
        r
    }

    #[test]
    fn a_wrong_prcb_version_is_the_first_and_only_thing() {
        let mut r = indy();
        let mut k = Kern { major: 2, ..Default::default() };
        assert_eq!(phase0(&mut r, &mut k).err(), Some(BugCheck { code: 0x79, a: 1, b: 2 }));
        assert!(k.log.is_empty() && r.ops.is_empty());
    }

    #[test]
    fn phase_0_follows_the_design_order() {
        let mut r = indy();
        let mut k = Kern { major: 1, ..Default::default() };
        let ph = phase0(&mut r, &mut k).ok().unwrap();
        let log: Vec<&str> = k.log.iter().map(|s| s.as_str()).collect();
        assert_eq!(&log[..2], ["tb 48", "pid 256"]);
        assert!(log[2].starts_with("irql 7 [255, 254, 252, 248, 240, 192, 128, 0, 0]"));
        assert_eq!(&log[3..5], ["errors", "entries"]);
        assert_eq!(&log[5..], ["stall 75", "dispatch 1", "increment 100000 10000"]);
        assert_eq!(ph.count_hz, 75_000_000);
        assert_eq!((ph.board, ph.cpu.part), (Board::Indy, "R4400PC"));
        assert_eq!(ph.banner.mc_rev, 3);
        assert_eq!(ph.banner.disagrees, None);
    }

    #[test]
    fn interrupts_are_quiet_and_dma_descriptors_are_little_endian_before_the_clock_is_measured() {
        let mut r = indy();
        let mut k = Kern { major: 1, ..Default::default() };
        phase0(&mut r, &mut k).ok().unwrap();
        let masks = r.ops.iter().position(|o| *o == Op::Write8(IOC + 0x84, 0)).unwrap();
        let gio = r.ops.iter().position(|o| *o == Op::Write32(HPC3 + 0x30004, 2)).unwrap();
        let timer = r.ops.iter().position(|o| *o == Op::Write8(IOC + 0xb8, 0x30)).unwrap();
        assert!(masks < gio && gio < timer);
        assert!(r.ops.iter().all(|o| !matches!(o, Op::SetStatus(_))), "phase 0 never touches Status itself");
        assert!(r.ops.contains(&Op::Write8(IOC + 0xa0, 3)), "both timer interrupts are cleared");
    }

    #[test]
    fn compare_is_parked_after_the_calibration() {
        let mut r = indy();
        let mut k = Kern { major: 1, ..Default::default() };
        phase0(&mut r, &mut k).ok().unwrap();
        assert!(matches!(r.ops.last(), Some(Op::SetCompare(_))));
    }

    #[test]
    fn an_unknown_cpu_stops_the_boot_with_its_prid() {
        let mut r = indy();
        r.prid = 0x0900;
        let mut k = Kern { major: 1, ..Default::default() };
        assert_eq!(phase0(&mut r, &mut k).err(), Some(BugCheck { code: HAL_BUGCHECK, a: WHY_UNSUPPORTED_CPU, b: 0x0900 }));
        assert!(k.log.is_empty(), "nothing is installed for a part the HAL cannot run");
    }

    /// An R4400SC: the same Indy with Config.SC clear and SB 1 (32-byte secondary lines).
    fn indy_sc() -> Recorder {
        let mut r = indy();
        r.prid = 0x0450;
        r.config = (2 << 9) | (2 << 6) | (1 << 5) | (1 << 4) | (1 << 22);
        r
    }

    #[test]
    fn a_secondary_cache_part_needs_its_size_from_the_loader() {
        let mut r = indy_sc();
        let mut k = Kern { major: 1, ..Default::default() };
        assert_eq!(phase0(&mut r, &mut k).err(), Some(BugCheck { code: HAL_BUGCHECK, a: WHY_NO_SECONDARY_SIZE, b: 0x0450 }));
        assert!(k.log.is_empty());
        let mut r = indy_sc();
        let mut k = Kern { major: 1, s_size: 1 << 20, ..Default::default() };
        let ph = phase0(&mut r, &mut k).ok().unwrap();
        assert_eq!((ph.cpu.part, ph.geometry.s_size, ph.geometry.s_line), ("R4400SC", 1 << 20, 32));
        assert!(!r.ops.iter().any(|o| matches!(o, Op::BoardCache(_))), "an SC part has no board cache to retire");
    }

    /// An R5000 Indy: two 32 KiB ways, Config IC and DC 3.
    fn indy_r5000() -> Recorder {
        let mut r = indy();
        r.prid = 0x2321;
        r.config = (3 << 9) | (3 << 6) | (1 << 5) | (1 << 4);
        r.count_step = 1000;
        r
    }

    #[test]
    fn an_r5000_board_cache_is_wiped_and_disabled_before_the_kernel_is_configured() {
        let mut r = indy_r5000();
        r.set_eeprom(&[(17, 128)]);
        let mut k = Kern { major: 1, ..Default::default() };
        let ph = phase0(&mut r, &mut k).ok().unwrap();
        assert_eq!((ph.cpu.part, ph.geometry.d_ways), ("R5000", 2));
        let bc: Vec<&Op> = r.ops.iter().filter(|o| matches!(o, Op::BoardCache(_))).collect();
        assert_eq!(bc, [&Op::BoardCache(BoardCache::Wipe { first: 0, last: 0x7ffe0 }), &Op::BoardCache(BoardCache::Disable)]);
    }

    #[test]
    fn an_r5000_without_a_board_cache_is_left_alone() {
        let mut r = indy_r5000();
        r.set_eeprom(&[]);
        let mut k = Kern { major: 1, ..Default::default() };
        phase0(&mut r, &mut k).ok().unwrap();
        assert!(!r.ops.iter().any(|o| matches!(o, Op::BoardCache(_) | Op::Cache(..))));
        // the EEPROM was asked: word 17 is how the HAL knows
        assert_eq!(r.eeprom.as_ref().unwrap().cmd.len(), 11);
    }

    #[test]
    fn a_direct_mapped_part_never_reads_the_eeprom() {
        let mut r = indy();
        let mut k = Kern { major: 1, ..Default::default() };
        phase0(&mut r, &mut k).ok().unwrap();
        assert!(!r.ops.iter().any(|o| matches!(o, Op::Write32(a, _) if *a == MC + 0x30)));
    }

    #[test]
    fn a_count_that_does_not_run_stops_the_boot() {
        // Count never advances: every sample sees zero ticks
        let mut r = Recorder::new();
        r.prid = 0x0450;
        r.config = (2 << 9) | (2 << 6) | (1 << 5) | (1 << 4) | (1 << 17);
        let mut k = Kern { major: 1, ..Default::default() };
        assert_eq!(phase0(&mut r, &mut k).err(), Some(BugCheck { code: HAL_BUGCHECK, a: WHY_COUNT_DOES_NOT_RUN, b: 0 }));
    }

    #[test]
    fn the_board_is_the_indigo2_when_the_system_id_says_so() {
        let mut r = indy();
        r.set(8, IOC + 0x58, 0x01);
        let mut k = Kern { major: 1, ..Default::default() };
        let ph = phase0(&mut r, &mut k).ok().unwrap();
        assert_eq!(ph.board, Board::Indigo2);
        // INT2 sits at its own base
        assert!(r.ops.contains(&Op::Write8(0x1fbd_9004, 0)));
    }
}
