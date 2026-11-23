//! The byte-order choices, in one place (OrigiNT design, sections 2 and 4.1). Each constant is a
//! hardware or model unknown that one line settles.
use crate::map::{self, bridge};
use crate::Backend;

/// A little-endian CPU reads a 64-bit Hub register byte-reversed in the model; hardware
/// probably preserves the doubleword (inferred, R10000 lane rule). Swap until that is settled.
pub const HUB_REG_SWAP: bool = true;
/// The QEMU Origin 200 spike branch predates the Bridge little-endian change: its Bridge keeps
/// the big-endian lanes, so a 32-bit register sits at slot offset 4 and reads byte-swapped, and
/// configuration lanes are `offset ^ (4 - size)`. Build with `spike-model` to run against it.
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

/// The model's IOC3 SuperIO byte registers sit at the address XOR 3 once the Bridge is in
/// little-endian system mode (measured on QEMU's Bridge little-endian branch: a byte store at
/// UART+3 reached register 0); the spike branch's big-endian lanes need none. Whether hardware
/// does is unknown.
pub const SUPERIO_BYTE_XOR: u64 = if SPIKE_MODEL { 0 } else { 3 };

pub fn hub64<B: Backend>(b: &mut B, pa: u64) -> u64 {
    let v = b.io_read(pa, 8);
    if HUB_REG_SWAP { v.swap_bytes() } else { v }
}

pub fn set_hub64<B: Backend>(b: &mut B, pa: u64, v: u64) {
    b.io_write(pa, 8, if HUB_REG_SWAP { v.swap_bytes() } else { v });
}

pub fn bridge_base(widget: u8) -> u64 {
    map::widget_base(widget)
}

pub fn bridge32<B: Backend>(b: &mut B, widget: u8, reg: u64) -> u32 {
    word(b.io_read(bridge_base(widget) + reg + BRIDGE_REG_LANE, 4) as u32)
}

pub fn set_bridge32<B: Backend>(b: &mut B, widget: u8, reg: u64, v: u32) {
    b.io_write(bridge_base(widget) + reg + BRIDGE_REG_LANE, 4, word(v) as u64);
}

/// Physical address of configuration register `reg` of `device`, function `func`.
pub fn cfg_addr(widget: u8, device: u8, func: u8, reg: u16) -> u64 {
    bridge_base(widget)
        + bridge::CFG0_BASE
        + device as u64 * bridge::CFG_DEVICE_STRIDE
        + func as u64 * bridge::CFG_FUNCTION_STRIDE
        + reg as u64
}

fn lane(reg: u16, bytes: u8) -> u16 {
    if CONFIG_LANE_XOR { reg ^ (4 - bytes as u16) } else { reg }
}

pub fn cfg32<B: Backend>(b: &mut B, widget: u8, device: u8, reg: u16) -> u32 {
    word(b.io_read(cfg_addr(widget, device, 0, lane(reg, 4)), 4) as u32)
}

pub fn set_cfg32<B: Backend>(b: &mut B, widget: u8, device: u8, reg: u16, v: u32) {
    b.io_write(cfg_addr(widget, device, 0, lane(reg, 4)), 4, word(v) as u64);
}

pub fn cfg16<B: Backend>(b: &mut B, widget: u8, device: u8, reg: u16) -> u16 {
    b.io_read(cfg_addr(widget, device, 0, lane(reg, 2)), 2) as u16
}

pub fn cfg8<B: Backend>(b: &mut B, widget: u8, device: u8, reg: u16) -> u8 {
    b.io_read(cfg_addr(widget, device, 0, lane(reg, 1)), 1) as u8
}

pub fn set_cfg8<B: Backend>(b: &mut B, widget: u8, device: u8, reg: u16, v: u8) {
    b.io_write(cfg_addr(widget, device, 0, lane(reg, 1)), 1, v as u64);
}

/// Plain device-space accesses at natural lanes (Bridge LE change B1).
pub fn read8<B: Backend>(b: &mut B, pa: u64) -> u8 {
    b.io_read(pa, 1) as u8
}
pub fn write8<B: Backend>(b: &mut B, pa: u64, v: u8) {
    b.io_write(pa, 1, v as u64)
}
pub fn read32<B: Backend>(b: &mut B, pa: u64) -> u32 {
    b.io_read(pa, 4) as u32
}
pub fn write32<B: Backend>(b: &mut B, pa: u64, v: u32) {
    b.io_write(pa, 4, v as u64)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rec::Recorder;

    #[test]
    fn the_hub_register_is_swapped_and_a_bridge_register_goes_through_the_rule() {
        let mut r = Recorder::new();
        set_hub64(&mut r, 0x0100_0090, 0x0102);
        assert_eq!(r.io_writes(), [(0x0100_0090, 8, 0x0102u64.swap_bytes())]);
        set_bridge32(&mut r, 8, 0x108, 0x0000_0003);
        let (pa, bytes, v) = r.io_writes()[1];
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
