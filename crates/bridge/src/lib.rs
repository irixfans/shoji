//! The Origin Bridge (XIO to PCI): registers, configuration space and device windows (Bridge spec
//! tables 31 to 43), and the byte-order choices for a little-endian CPU (OrigiNT design, sections 2
//! and 4.1). Each constant is a hardware or model unknown that one line settles.
#![no_std]

#[cfg(any(test, feature = "rec"))]
extern crate std;

use mmio::Io;

pub mod pci;

pub const WIDGET: u8 = 8;
pub const ID: u64 = 0x000;
pub const STATUS: u64 = 0x008;
pub const CONTROL: u64 = 0x020;
pub const DIRECT_MAP: u64 = 0x080;
/// Direct map bits 23:20: the widget of the Hub the mapped RAM is behind.
pub const DIRECT_WIDGET: u32 = 0xf << 20;
pub const INT_DEST_UPPER: u64 = 0x30;
pub const INT_DEST_LOWER: u64 = 0x38;
pub const INT_STATUS: u64 = 0x100;
pub const INT_ENABLE: u64 = 0x108;
pub const INT_RESET: u64 = 0x110;
pub const INT_MODE: u64 = 0x118;
pub const INT_DEVICE: u64 = 0x120;
pub const fn int_host(pin: u8) -> u64 {
    0x130 + 8 * pin as u64
}
pub const fn device(n: u8) -> u64 {
    0x200 + 8 * n as u64
}
pub const CFG0_BASE: u64 = 0x2_0000;
pub const CFG_DEVICE_STRIDE: u64 = 0x1000;
pub const CFG_FUNCTION_STRIDE: u64 = 0x100;
pub const DEVICES: u8 = 8;
pub const PINS: u8 = 8;
pub const WINDOW_BASE: u64 = 0x20_0000;
/// Control bit 9: little-endian system mode (`SYS_END`); the HAL requires it clear.
pub const CONTROL_SYS_END: u32 = 1 << 9;
pub const DEV_MEMORY_SPACE: u32 = 1 << 12;
pub const DEV_WINDOW_BASE: u32 = 0xfff;
/// Bridge maps PCI 0x8000_0000 and up to RAM through the 32-bit direct map.
pub const PCI_DIRECT_BASE: u32 = 0x8000_0000;
/// Interrupt host register: level in bits 7:0, destination address bits in 17:8.
pub const INT_HOST_LEVEL: u32 = 0xff;

/// The QEMU Origin 200 spike branch predates the Bridge little-endian change: its Bridge keeps
/// the big-endian lanes, so a 32-bit register sits at slot offset 4 and reads byte-swapped, and
/// configuration lanes are `offset ^ (4 - size)`. Build with `spike-model` to run against it (the `ioc3` crate takes the same feature).
pub const SPIKE_MODEL: bool = cfg!(feature = "spike-model");
/// Where a Bridge 32-bit register sits within its 8-byte slot for a little-endian CPU
/// (model approximation: slot offset 0, Bridge LE change B5).
pub const BRIDGE_REG_LANE: u64 = if SPIKE_MODEL { 4 } else { 0 };
/// Configuration cycles use natural lanes (model approximation, B2): no `offset ^ (4 - size)`.
pub const CONFIG_LANE_XOR: bool = SPIKE_MODEL;
/// Bridge 32-bit registers and configuration dwords are byte-swapped (spike model only).
pub const BRIDGE_WORD_SWAP: bool = SPIKE_MODEL;

fn word(v: u32) -> u32 {
    if BRIDGE_WORD_SWAP { v.swap_bytes() } else { v }
}

/// Where widget 0's 16 MiB small window sits: at 0 on the Origins, whose widget windows are `widget << 24`
/// of the node's I/O space, and at `0x10000000` on the Octane (feature `octane-map`).
pub const SMALL_WINDOW_BASE: u64 = if cfg!(feature = "octane-map") { 0x1000_0000 } else { 0 };

pub fn bridge_base(widget: u8) -> u64 {
    SMALL_WINDOW_BASE + hub::widget_base(widget)
}

pub fn bridge32<B: Io>(b: &mut B, widget: u8, reg: u64) -> u32 {
    word(b.io_read(bridge_base(widget) + reg + BRIDGE_REG_LANE, 4) as u32)
}

pub fn set_bridge32<B: Io>(b: &mut B, widget: u8, reg: u64, v: u32) {
    b.io_write(bridge_base(widget) + reg + BRIDGE_REG_LANE, 4, word(v) as u64);
}

/// Physical address of configuration register `reg` of `device`, function `func`.
pub fn cfg_addr(widget: u8, device: u8, func: u8, reg: u16) -> u64 {
    bridge_base(widget)
        + CFG0_BASE
        + device as u64 * CFG_DEVICE_STRIDE
        + func as u64 * CFG_FUNCTION_STRIDE
        + reg as u64
}

fn lane(reg: u16, bytes: u8) -> u16 {
    if CONFIG_LANE_XOR { reg ^ (4 - bytes as u16) } else { reg }
}

pub fn cfg32<B: Io>(b: &mut B, widget: u8, device: u8, reg: u16) -> u32 {
    word(b.io_read(cfg_addr(widget, device, 0, lane(reg, 4)), 4) as u32)
}

pub fn set_cfg32<B: Io>(b: &mut B, widget: u8, device: u8, reg: u16, v: u32) {
    b.io_write(cfg_addr(widget, device, 0, lane(reg, 4)), 4, word(v) as u64);
}

pub fn cfg16<B: Io>(b: &mut B, widget: u8, device: u8, reg: u16) -> u16 {
    b.io_read(cfg_addr(widget, device, 0, lane(reg, 2)), 2) as u16
}

pub fn cfg8<B: Io>(b: &mut B, widget: u8, device: u8, reg: u16) -> u8 {
    b.io_read(cfg_addr(widget, device, 0, lane(reg, 1)), 1) as u8
}

pub fn set_cfg8<B: Io>(b: &mut B, widget: u8, device: u8, reg: u16, v: u8) {
    b.io_write(cfg_addr(widget, device, 0, lane(reg, 1)), 1, v as u64);
}

#[cfg(test)]
mod tests {
    use super::*;
    use mmio::rec::Recorder;

    #[test]
    fn a_bridge_register_goes_through_the_rule() {
        let mut r = Recorder::new();
        set_bridge32(&mut r, 8, 0x108, 0x0000_0003);
        let (pa, bytes, v) = r.io_writes()[0];
        assert_eq!((pa, bytes), (0x0800_0108 + BRIDGE_REG_LANE, 4));
        assert_eq!(v, if SPIKE_MODEL { 0x0300_0000 } else { 3 });
        assert_eq!(bridge32(&mut r, 8, 0x108), 3);
    }

    #[test]
    fn configuration_addresses_follow_the_device_and_function_strides() {
        assert_eq!(cfg_addr(8, 2, 0, 0x10), 0x0802_2010);
        assert_eq!(cfg_addr(8, 0, 1, 0), 0x0802_0100);
        let want = |reg: u64, bytes: u16| 0x0802_1000 + if CONFIG_LANE_XOR { reg ^ (4 - bytes as u64) } else { reg };
        let mut r = Recorder::new();
        cfg8(&mut r, 8, 1, 0x0e);
        cfg16(&mut r, 8, 1, 0x04);
        cfg32(&mut r, 8, 1, 0x00);
        assert_eq!(r.io_reads(), [(want(0x0e, 1), 1), (want(0x04, 2), 2), (want(0, 4), 4)]);
    }
}
