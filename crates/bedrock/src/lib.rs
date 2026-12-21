//! The IP35 node's Bedrock: its register blocks as NT sees them (IP35 design, section 3.2). All
//! addresses are physical, reached through the KX window; node 0 owns physical 0 to 0xffff_ffff.
#![no_std]

#[cfg(any(test, feature = "rec"))]
extern crate std;

use mmio::Backend;

pub mod big;
pub mod cpu;
pub mod l1;
pub mod rate;

/// A little-endian CPU reads a 64-bit Bedrock register byte-reversed in the model; hardware
/// probably preserves the doubleword (inferred, R10000 lane rule). Swap until that is settled.
pub const REG_SWAP: bool = true;

pub fn bedrock64<B: Backend>(b: &mut B, pa: u64) -> u64 {
    let v = b.io_read(pa, 8);
    if REG_SWAP { v.swap_bytes() } else { v }
}

pub fn set_bedrock64<B: Backend>(b: &mut B, pa: u64, v: u64) {
    b.io_write(pa, 8, if REG_SWAP { v.swap_bytes() } else { v });
}

/// A recorder whose real-time counter and CP0 Count follow one clock, Count at `count_hz`.
#[cfg(any(test, feature = "rec"))]
pub fn recorder_with_clock(count_hz: u64) -> mmio::rec::Recorder {
    mmio::rec::Recorder::with_clock(count_hz, mmio::rec::RtClock { pa: PI + pi::RT_COUNT, hz: pi::RT_HZ, swapped: REG_SWAP })
}

/// The node's own register window: crosstalk widget 1 of its I/O space, as the processor reaches it.
pub const NODE: u64 = 0x0100_0000;
pub const PI: u64 = NODE;
/// Registers of the node named in the address' node field (the same registers as `NODE`, but of that node).
pub const NODE_NAMED: u64 = 0x0180_0000;
pub const II: u64 = NODE + 0x40_0000;
pub const LB: u64 = NODE + 0x60_0000;
pub const NI: u64 = NODE + 0x68_0000;
pub const XB: u64 = NODE + 0x70_0000;
pub const MD: u64 = NODE + 0x78_0000;

/// Processor interface registers (offsets from `PI`).
pub mod pi {
    /// The second processor interface's registers are the first one's at this offset.
    pub const PI1_OFFSET: u64 = 0x20_0000;
    pub const CPU_NUM: u64 = 0x20;
    pub const CPU_PRESENT_A: u64 = 0x40;
    pub const CPU_PRESENT_B: u64 = 0x48;
    pub const INT_PEND_MOD: u64 = 0x90;
    pub const INT_PEND0: u64 = 0x98;
    pub const INT_PEND1: u64 = 0xa0;
    pub const INT_MASK0_A: u64 = 0xa8;
    pub const INT_MASK1_A: u64 = 0xb0;
    pub const INT_MASK0_B: u64 = 0xb8;
    pub const INT_MASK1_B: u64 = 0xc0;
    pub const RT_COMPARE_A: u64 = 0x108;
    pub const RT_COMPARE_B: u64 = 0x110;
    pub const RT_PEND_A: u64 = 0x120;
    pub const RT_PEND_B: u64 = 0x128;
    pub const RT_ENABLE_A: u64 = 0x140;
    pub const RT_ENABLE_B: u64 = 0x148;
    pub const RT_COUNT: u64 = 0x3_0100;
    /// The real-time counter's rate (software expectation: OpenBSD, Linux SN1 and the PROM).
    pub const RT_HZ: u64 = 1_250_000;
    /// First level free for bridge pins: pending-0 bits 0 to 6 are the Bedrock's own (graphics
    /// flow control 1 and 2, the L1's UART 4, coherency 5 and 6).
    pub const FIRST_PIN_LEVEL: u8 = 16;
}

/// Bit shift of the node number in a processor's physical address for the node-named register
/// window (OpenBSD `hub.h` `REMOTE_HUB_ADDR`, software expectation).
pub const NASID_SHIFT: u32 = 33;

/// A processor-interface register of node `nasid`'s interface `pi` by name, not by whichever
/// interface the issuing processor sits on (the local window reaches the sender's own).
pub const fn named(nasid: u8, pi: u8, reg: u64) -> u64 {
    ((nasid as u64) << NASID_SHIFT) | NODE_NAMED + pi as u64 * pi::PI1_OFFSET + reg
}

/// Memory and directory registers (offsets from `MD`).
pub mod md {
    pub const MEMORY_CONFIG: u64 = 0x8;
}

/// Bit shift of the node number in a crosstalk interrupt packet's address (OpenBSD `ip27_machdep.c`
/// lines 350-353, Linux `xtalkaddrs.h`): 39 on IP35, 38 on IP27.
pub const NODE_SHIFT: u32 = 39;

/// XIO address of the node's `PI_INT_PEND_MOD` as a bridge's interrupt packet names it: I/O view
/// (bit 47), the node number from bit 39, and the node-named register window `0x0180_0000 + 0x90`.
pub const fn int_pend_mod_xio(nasid: u8) -> u64 {
    (1 << 47) | ((nasid as u64) << NODE_SHIFT) | NODE_NAMED + pi::INT_PEND_MOD
}

/// The I/O interface's widget identification register: part 0xc110.
pub const II_WIDGET_ID: u64 = II;
/// Network interface port reset: bit 2 is a local reset of the node (hubni_next.h).
pub const NI_PORT_RESET: u64 = NI + 0x08;
pub const PORT_RESET_LOCAL: u64 = 0x4;
/// Warm reset (bit 1) plus local reset (bit 2): the value IRIX's restart routine and the PROM's `reset` command store (established).
pub const PORT_RESET_WARM_LOCAL: u64 = 0x6;
/// The reset enable the same two paths store first (established).
pub const NI_RESET_ENABLE: u64 = NI + 0x10;
pub const RESET_ENABLE: u64 = 1;

/// The word IRIX's restart leaves in a node's local block for the PROM to read after the reset (offset `+0x8010`, by node alias;
/// established, chips `platforms/ip35/restart-halt-and-power-off.md`). The PROM reads bit 8 as "skip diagnostics" only.
pub const fn restart_word(nasid: u8) -> u64 {
    ((nasid as u64) << NASID_SHIFT) | NODE_NAMED + (LB - NODE) + 0x8010
}
pub const RESTART_WORD_RESTART: u64 = 0x0ead_0030;
pub const RESTART_WORD_REBOOT: u64 = 0x0ead_0040;
pub const RESTART_WORD_SKIP_DIAGS: u64 = 0x100;

/// Small window of widget `w`: 16 MiB at `w << 24`.
pub const fn widget_base(w: u8) -> u64 {
    (w as u64) << 24
}

#[cfg(test)]
mod tests {
    use super::*;
    use mmio::rec::Recorder;

    #[test]
    fn a_register_goes_through_the_byte_order_rule() {
        let mut r = Recorder::new();
        set_bedrock64(&mut r, PI + pi::INT_MASK0_A, 0x1);
        let (pa, bytes, v) = r.io_writes()[0];
        assert_eq!((pa, bytes), (0x0100_00a8, 8));
        assert_eq!(v, if REG_SWAP { 0x0100_0000_0000_0000 } else { 1 });
        assert_eq!(bedrock64(&mut r, PI + pi::INT_MASK0_A), 1);
    }

    #[test]
    fn the_unit_blocks_sit_where_the_model_maps_them() {
        assert_eq!((II, LB, NI, XB, MD), (0x0140_0000, 0x0160_0000, 0x0168_0000, 0x0170_0000, 0x0178_0000));
        assert_eq!(MD + md::MEMORY_CONFIG, 0x0178_0008);
    }

    #[test]
    fn the_interrupt_packet_names_the_node_from_bit_39() {
        assert_eq!(int_pend_mod_xio(0), (1 << 47) | 0x0180_0090);
        assert_eq!(int_pend_mod_xio(1), (1 << 47) | (1 << 39) | 0x0180_0090);
    }

    #[test]
    fn a_named_register_picks_its_interface_whatever_processor_asks() {
        assert_eq!(named(0, 0, pi::INT_PEND_MOD), 0x0180_0090);
        assert_eq!(named(0, 1, pi::INT_PEND_MOD), 0x01a0_0090);
        assert_eq!(named(1, 0, pi::INT_PEND_MOD), 0x2_0180_0090);
    }

    #[test]
    fn widget_windows_are_16_mib_apart() {
        assert_eq!(widget_base(14), 0x0e00_0000);
        assert_eq!(widget_base(15), 0x0f00_0000);
    }
}
