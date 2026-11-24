//! The Origin node's Hub: its register blocks as NT sees them (OrigiNT design, section 3). All
//! addresses are physical, reached through the KX window; node 0 owns physical 0 to 0xffff_ffff.
#![no_std]

#[cfg(any(test, feature = "rec"))]
extern crate std;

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

/// Small window of widget `w`: 16 MiB at `w << 24`.
pub const fn widget_base(w: u8) -> u64 {
    (w as u64) << 24
}
