//! The board's interrupt sources: five crossbar interrupts (crossbar error, flags, DMA, retrace, software sync) that the
//! host's allocator numbers and the driver writes into the board's routing registers (odsy `devices/buzz/README.md` section 6
//! and `devices/board/widget-placement.md`), and the vectors each host hands out. Grades are the page's: the stores are
//! established, what each host chip does with them is software expectation.
use crate::Window;
use mmio::Io;
use odsy_defs::board::*;

/// The five sources in the order the driver allocates them.
pub mod source {
    pub const ERROR: usize = 0;
    pub const FLAGS: usize = 1;
    pub const DMA: usize = 2;
    pub const RETRACE: usize = 3;
    pub const SSYNC: usize = 4;
}
pub const SOURCES: usize = 5;

/// What the host's allocator gave, as `odsyInitInterrupts` reads it back: the host widget's number, the vector of each source and
/// the Crosstalk address of the crossbar-error source and of the flags source (sources 2 to 4 share the flags source's address).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Route {
    pub target: u8,
    pub vectors: [u8; SOURCES],
    pub error_addr: u64,
    pub flags_addr: u64,
}

/// Bit 21 of the error-source word: its enable.
const ERROR_ENABLE: u32 = 1 << 21;
/// Bits 18:16 of the control word: the enables of DMA, retrace and software sync (which bit is which is inferred).
const ROUTED_ENABLES: u32 = 0x7 << 16;

/// One ten-bit interrupt header: barrier bit 0, the value 7 in bits 5:3 and the target in bits 9:6.
const fn group(target: u8) -> u32 {
    (target as u32 & 0xf) << 6 | 0x38 | 1
}

/// The packet header word: the same group three times (bits 9:0, 19:10 and 29:20).
pub const fn header_word(target: u8) -> u32 {
    let g = group(target);
    g | g << 10 | g << 20
}

/// The registers, in the order `odsyInitInterrupts` stores them, with the words read-modify-written from `cur`.
/// The shipped driver sets bits 23 to 21 of the error word; bit 21 is the error source's enable, left clear here with the three
/// routed sources' enables (bits 18:16 of the control word, kept as they are): nothing here services them.
pub fn route_stores(r: &Route, cur: impl Fn(u32) -> u32) -> [(u32, u32); 7] {
    let t = r.target as u32 & 0xf;
    let v = |i: usize| r.vectors[i] as u32;
    let error = cur(BOARD_INTR_DEST_HI) & !(0xff << 24 | ERROR_ENABLE | 0xf << 16 | 0xffff) | v(source::ERROR) << 24 | 0x3 << 22 | t << 16 | (r.error_addr >> 32) as u32 & 0xffff;
    let config = cur(BOARD_XBAR_INTR_CONFIG) & !0x1f00 | 1 << 13 | 0x7 << 10 | 0xff;
    let control = cur(BOARD_INTR_CTL_HI) & (0x3 << 30 | ROUTED_ENABLES) | t << 25 | 1 << 29 | 0x7 << 22 | 1 << 19 | (r.flags_addr >> 32) as u32 & 0xffff;
    [
        (BOARD_INTR_DEST_LO, r.error_addr as u32),
        (BOARD_INTR_DEST_HI, error),
        (BOARD_XBAR_INTR_CONFIG, config),
        (BOARD_INTR_VECTOR, v(1) | v(2) << 8 | v(3) << 16 | v(4) << 24),
        (BOARD_INTR_CTL_LO, r.flags_addr as u32),
        (BOARD_INTR_HEADER, header_word(r.target)),
        (BOARD_INTR_CTL_HI, control),
    ]
}

/// Writes the routing, enabling no source (the routed sources' bits stay as the board has them, clear after a reset).
pub fn route<B: Io>(b: &mut B, win: &Window, r: &Route) {
    let mut cur = |off| win.rd(b, off);
    let words: [u32; 3] = [cur(BOARD_INTR_DEST_HI), cur(BOARD_XBAR_INTR_CONFIG), cur(BOARD_INTR_CTL_HI)];
    let at = |off| match off {
        BOARD_INTR_DEST_HI => words[0],
        BOARD_XBAR_INTR_CONFIG => words[1],
        _ => words[2],
    };
    for (off, v) in route_stores(r, at) {
        win.wr(b, off, v);
    }
}

/// What `odsyDisableInterrupts` does: clears the error source's enable and the three routed enables and sets every flag-disable bit.
pub fn disable<B: Io>(b: &mut B, win: &Window) {
    let e = win.rd(b, BOARD_INTR_DEST_HI);
    win.wr(b, BOARD_INTR_DEST_HI, e & !ERROR_ENABLE);
    let c = win.rd(b, BOARD_INTR_CTL_HI);
    win.wr(b, BOARD_INTR_CTL_HI, c & !ROUTED_ENABLES);
    win.wr(b, BOARD_FLAG_INTR_DISABLE, 0xffff_ffff);
}

/// The flags source, one pass as `odsyFlagInterrupt` does it: the flags AND the enables, acknowledged by storing that set to the
/// write-one-to-clear register. `None` when none is pending, so the interrupt is not this board's.
pub fn flags_interrupt<B: Io>(b: &mut B, win: &Window) -> Option<u32> {
    let pending = win.rd(b, BOARD_FLAGS) & win.rd(b, BOARD_FLAG_INTR_ENABLE);
    if pending == 0 {
        return None;
    }
    win.wr(b, BOARD_FLAG_CLEAR, pending);
    Some(pending)
}

/// The HEART widget the host chip of an Octane is, which each header group names as the target (inferred: no shipped code stores a
/// literal).
pub const HEART_WIDGET: u8 = 8;

/// `heart_ivec_free` at boot: bits 3 to 15, 32 to 41 and the rest of the level 2 group are free.
pub const HEART_FREE_AT_BOOT: u64 = 0x07f8_03ff_ffff_fff8;

/// The vectors `heart_intr_level_alloc` gives five level-0 requests (hardware level 0 is inferred from the driver's software level): the
/// lowest free bit of 15:0 (from HEART revision 3), then 31:16, then 49:32. Returns them and the bits still free.
pub fn heart_vectors(mut free: u64, heart_rev: u8) -> Option<([u8; SOURCES], u64)> {
    const GROUPS: [u64; 3] = [0xffff, 0xffff_0000, 0x0003_ffff_0000_0000];
    let from = if heart_rev >= 3 { 0 } else { 1 };
    let mut out = [0u8; SOURCES];
    for v in out.iter_mut() {
        let bit = GROUPS[from..].iter().map(|g| free & g).find(|m| *m != 0)?.trailing_zeros();
        free &= !(1 << bit);
        *v = bit as u8;
    }
    Some((out, free))
}

/// Block-0 levels the Bedrock kernel reserves per interface before any driver: 0 to 9.
pub const BEDROCK_RESERVED: u64 = 0x3ff;

/// The levels the Bedrock allocator gives five requests with `used` block-0 levels already taken (bit n is level n): the first
/// free ones from 0, so 10 to 14 on a fresh interface. Software expectation: earlier allocations on the interface move them.
pub fn bedrock_levels(used: u64) -> Option<([u8; SOURCES], u64)> {
    let mut used = used | BEDROCK_RESERVED;
    let mut out = [0u8; SOURCES];
    for v in out.iter_mut() {
        let bit = (!used).trailing_zeros();
        if bit >= 64 {
            return None;
        }
        used |= 1 << bit;
        *v = bit as u8;
    }
    Some((out, used))
}

#[cfg(test)]
mod tests {
    use super::*;
    use mmio::rec::Recorder;
    use std::vec::Vec;
    use mmio::Lane;

    const BASE: u64 = 0x1_0000_0000;

    fn win() -> Window {
        Window { base: BASE, lane: Lane::Through }
    }

    fn route_of() -> Route {
        Route { target: 8, vectors: [3, 4, 5, 6, 7], error_addr: 0x0000_8765_1234_5680, flags_addr: 0x0000_4321_89ab_cd80 }
    }

    #[test]
    fn the_header_is_the_same_ten_bit_group_three_times() {
        assert_eq!(header_word(8), 0x2398_e639, "the Octane's host widget");
        assert_eq!(group(5), 0x179, "target 5");
    }

    #[test]
    fn the_routing_words_carry_vectors_targets_and_address_halves() {
        let w = route_stores(&route_of(), |_| 0);
        assert_eq!(w[0], (0x3c, 0x1234_5680));
        // vector 3 in 31:24, 3 in 23:22 (bit 21 is the enable), target 8 in 19:16, address bits 47:32 in 15:0
        assert_eq!(w[1], (0x34, 3 << 24 | 3 << 22 | 8 << 16 | 0x8765));
        // bit 13 set, 12:10 and 7:0 set, 9:8 clear
        assert_eq!(w[2], (0x5c, 0x2000 | 0x1c00 | 0xff));
        assert_eq!(w[3], (0x1054, 0x0706_0504));
        assert_eq!(w[4], (0x104c, 0x89ab_cd80));
        assert_eq!(w[5], (0x105c, 0x2398_e639));
        // target in 28:25, bit 29, 24:22 = 7, bit 19, 15:0 = address bits 47:32; the routed enables stay clear
        assert_eq!(w[6], (0x1044, 8 << 25 | 1 << 29 | 7 << 22 | 1 << 19 | 0x4321));
    }

    #[test]
    fn the_read_modify_write_keeps_what_the_board_has_outside_the_fields() {
        let w = route_stores(&route_of(), |off| if off == 0x1044 { 0xc007_0000 } else { 0x0010_0300 });
        // bit 20 of the error word stays; the old vector, target and address fields do not
        assert_eq!(w[1].1 & 0x0010_0000, 0x0010_0000);
        assert_eq!(w[2].1 & 0x1f00, 0x1c00);
        // bits 31:30 and the routed enables are kept in the control word
        assert_eq!(w[6].1 >> 30, 3);
        assert_eq!(w[6].1 & 0x7_0000, 0x7_0000);
    }

    #[test]
    fn routing_writes_in_the_drivers_order_and_enables_nothing() {
        let mut b = Recorder::new();
        b.regs.insert(BASE + 0x34, 0x0020_0000);
        route(&mut b, &win(), &route_of());
        let offs: Vec<u64> = b.io_writes().iter().map(|w| w.0 - BASE).collect();
        assert_eq!(offs, [0x3c, 0x34, 0x5c, 0x1054, 0x104c, 0x105c, 0x1044]);
        let stored = b.io_writes();
        assert_eq!(stored[1].2 & ERROR_ENABLE as u64, 0, "the error source's enable was cleared");
    }

    #[test]
    fn disabling_clears_the_enables_and_sets_every_flag_disable_bit() {
        let mut b = Recorder::new();
        b.regs.insert(BASE + 0x34, 0xffff_ffff);
        b.regs.insert(BASE + 0x1044, 0xffff_ffff);
        disable(&mut b, &win());
        let w = b.io_writes();
        assert_eq!((w[0].0 - BASE, w[0].2), (0x34, 0xffdf_ffff));
        assert_eq!((w[1].0 - BASE, w[1].2), (0x1044, 0xfff8_ffff));
        assert_eq!((w[2].0 - BASE, w[2].2), (0x103c, 0xffff_ffff));
    }

    #[test]
    fn the_flags_source_acknowledges_what_was_pending_and_enabled_once() {
        let mut b = Recorder::new();
        b.regs.insert(BASE + 0x1014, 0x0000_0a01);
        b.regs.insert(BASE + 0x1034, 0x0000_0200);
        assert_eq!(flags_interrupt(&mut b, &win()), Some(0x200));
        let w = b.io_writes();
        assert_eq!(w.len(), 1);
        assert_eq!((w[0].0 - BASE, w[0].2), (0x101c, 0x200));
        // a flag that is raised but not enabled is not this interrupt
        let mut b = Recorder::new();
        b.regs.insert(BASE + 0x1014, 0x1);
        assert_eq!(flags_interrupt(&mut b, &win()), None);
        assert!(b.io_writes().is_empty());
    }

    #[test]
    fn a_fresh_heart_gives_vectors_3_to_7_and_the_next_batch_continues() {
        let (v, free) = heart_vectors(HEART_FREE_AT_BOOT, 6).unwrap();
        assert_eq!(v, [3, 4, 5, 6, 7]);
        assert_eq!(heart_vectors(free, 6).unwrap().0, [8, 9, 10, 11, 12]);
    }

    #[test]
    fn heart_falls_to_the_next_group_when_the_first_is_full_and_old_revisions_skip_the_first() {
        // only bit 14 and 15 free below 16: three more come from 31:16 (bits 16 to 18 are free here)
        let free = 0xc000 | 0x7_0000;
        assert_eq!(heart_vectors(free, 3).unwrap().0, [14, 15, 16, 17, 18]);
        assert_eq!(heart_vectors(HEART_FREE_AT_BOOT, 2).unwrap().0, [16, 17, 18, 19, 20], "bits 15:0 are skipped");
        assert_eq!(heart_vectors(0x7, 6), None, "not enough free bits");
    }

    #[test]
    fn bedrock_levels_start_after_the_reserved_ten() {
        let (v, used) = bedrock_levels(0).unwrap();
        assert_eq!(v, [10, 11, 12, 13, 14]);
        assert_eq!(bedrock_levels(used).unwrap().0, [15, 16, 17, 18, 19]);
        assert_eq!(bedrock_levels(1 << 10 | 1 << 12).unwrap().0, [11, 13, 14, 15, 16], "taken levels are skipped");
        assert_eq!(bedrock_levels(u64::MAX), None);
    }
}
