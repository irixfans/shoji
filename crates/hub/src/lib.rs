//! The Origin node's Hub: its register blocks as NT sees them (OrigiNT design, section 3). All
//! addresses are physical, reached through the KX window; node 0 owns physical 0 to 0xffff_ffff.
#![no_std]

#[cfg(any(test, feature = "rec"))]
extern crate std;

pub mod elsc;
pub mod net;

use mmio::Backend;

/// A little-endian CPU reads a 64-bit Hub register byte-reversed in the model; hardware
/// probably preserves the doubleword (inferred, R10000 lane rule). Swap until that is settled.
pub const HUB_REG_SWAP: bool = true;

pub fn hub64<B: Backend>(b: &mut B, pa: u64) -> u64 {
    let v = b.io_read(pa, 8);
    if HUB_REG_SWAP { v.swap_bytes() } else { v }
}

pub fn set_hub64<B: Backend>(b: &mut B, pa: u64, v: u64) {
    b.io_write(pa, 8, if HUB_REG_SWAP { v.swap_bytes() } else { v });
}

/// A recorder whose Hub real-time counter and CP0 Count follow one clock, Count at `count_hz`.
#[cfg(any(test, feature = "rec"))]
pub fn recorder_with_clock(count_hz: u64) -> mmio::rec::Recorder {
    mmio::rec::Recorder::with_clock(count_hz, mmio::rec::RtClock { pa: HUB_PI + pi::RT_COUNT, hz: pi::RT_HZ, swapped: HUB_REG_SWAP })
}

/// Hub register blocks of the node's own Hub (I/O space, widget 0 small window).
pub const HUB: u64 = 0x0100_0000;
pub const HUB_PI: u64 = HUB;
/// Hub registers of the node named in the address' node field (the same registers as `HUB`, but of that node).
pub const HUB_NAMED: u64 = 0x0180_0000;
pub const HUB_MD: u64 = HUB + 0x20_0000;
pub const HUB_II: u64 = HUB + 0x40_0000;
pub const HUB_NI: u64 = HUB + 0x60_0000;

/// Processor interface registers (offsets from `HUB_PI`).
pub mod pi {
    pub const CPU_NUM: u64 = 0x20;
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
    /// The real-time counter's rate (software expectation: OpenBSD and the PROM).
    pub const RT_HZ: u64 = 1_250_000;
    /// First Hub level free for Bridge pins: bits 0 to 6 of the first bank are the Hub's own.
    pub const FIRST_PIN_LEVEL: u8 = 16;
}

/// XIO address of the node's `PI_INT_PEND_MOD` as a Bridge's interrupt packet names it: I/O view
/// (bit 47), the node number at 46:38, and the node-explicit register window `0x0180_0000 + 0x90`
/// (the Hub model's inbound decode; Linux's IP27 setup builds the same address).
pub const fn int_pend_mod_xio(nasid: u8) -> u64 {
    (1 << 47) | ((nasid as u64) << 38) | 0x0180_0000 + pi::INT_PEND_MOD
}

pub const HUB_II_WIDGET_ID: u64 = HUB_II;
/// Network interface port reset: bit 0 resets the whole Hub (written with the bits the PROM uses).
pub const HUB_NI_PORT_RESET: u64 = HUB_NI + 0x08;
pub const PORT_RESET_WHOLE_HUB: u64 = 0x81;

/// The register IRIX's restart uses to leave the PROM a request word across the reset, by node alias (`+0x1800418`; established,
/// chips `platforms/ip27/restart-halt-and-power-off.md`). The PROM reads bit 8 as "skip diagnostics" and the base I/O PROM the whole value.
pub const fn restart_word(nasid: u8) -> u64 {
    ((nasid as u64) << 32) | HUB_NAMED + 0x418
}
pub const RESTART_WORD_RESTART: u64 = 0x0ead_0030;
pub const RESTART_WORD_REBOOT: u64 = 0x0ead_0040;
pub const RESTART_WORD_SKIP_DIAGS: u64 = 0x100;

/// The Hub's I/O big windows (software expectation: Linux `asm/sn/io.h`, QEMU `hub.rst`): a table of seven
/// `IIO_ITTE` entries, each aiming a 512 MiB window of the node's I/O space at a widget. A memory-space
/// entry holds the slice of the widget's address space in bits 4:0 and the widget in bits 11:8; slices 2 and 3
/// of a Bridge are PCI memory from address 0 (the Bridge's large range, inferred).
pub mod big {
    use super::HUB_II;
    pub const ITTE: u64 = HUB_II + 0x160;
    /// Entry 0 serves widget 0 for the PROM; the HAL leaves it alone.
    pub const FIRST: u32 = 1;
    pub const ENTRIES: u32 = 7;
    pub const WINDOW: u64 = 0x2000_0000;
    pub const fn itte(n: u32) -> u64 {
        ITTE + 8 * n as u64
    }
    /// The entry that aims window `n` at `slice` of `widget`'s memory space.
    pub const fn entry(widget: u8, slice: u8) -> u64 {
        (slice as u64 & 0x1f) | (widget as u64 & 0xf) << 8
    }
    /// The slice of a Bridge's address space holding PCI memory address `pci` below 1 GiB: slices 2 and 3
    /// are PCI `0` to `0x3fff_ffff`, 512 MiB each.
    pub const fn bridge_slice(pci: u32) -> u8 {
        2 + (pci >> 29) as u8
    }
    /// Aims window `n` (1 to 7) at `slice` of `widget`'s memory space.
    pub fn aim<B: mmio::Io>(b: &mut B, n: u32, widget: u8, slice: u8) {
        let v = entry(widget, slice);
        b.write64(itte(n), if super::HUB_REG_SWAP { v.swap_bytes() } else { v });
    }
    /// Where PCI address `pci` appears in the node's I/O space through window `n` aimed at `bridge_slice(pci)`.
    pub const fn io_address(n: u32, pci: u32) -> u64 {
        WINDOW * (n as u64 + 1) + (pci & 0x1fff_ffff) as u64
    }
}

/// Small window of widget `w`: 16 MiB at `w << 24`.
pub const fn widget_base(w: u8) -> u64 {
    (w as u64) << 24
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_bar_at_pci_0x30000000_through_window_1_of_widget_8() {
        assert_eq!(big::itte(1), 0x0140_0168, "I/O offset 0x01000000 + 0x400160 + 8");
        assert_eq!(big::bridge_slice(0x3000_0000), 3);
        assert_eq!(big::bridge_slice(0x1000_0000), 2);
        assert_eq!(big::entry(8, 3), 0x803);
        assert_eq!(big::io_address(1, 0x3000_0000), 0x5000_0000);
        assert_eq!(big::io_address(1, 0x30ff_fffc), 0x50ff_fffc);
    }

    #[test]
    fn aiming_a_window_writes_the_byte_swapped_entry_to_its_table_slot() {
        let mut r = mmio::rec::Recorder::new();
        big::aim(&mut r, 1, 8, 3);
        assert_eq!(r.io_writes(), [(0x0140_0168, 8, 0x803u64.swap_bytes())]);
    }
}
