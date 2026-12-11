//! The PIC, the XIO to PCI-X bridge of the Origin 350, Onyx 350 and Tezro: two PCI heads on one
//! crossbar widget. Registers are 64 bits and only `ld`/`sd` reach them. Layouts follow the chips
//! repository's `devices/pic` page (`08c8955d`) and OpenBSD's `xbridge.c`; the little-endian
//! system mode is rule R of the IP35 design (section 2.3), an approximation: no specification is held.
#![no_std]

#[cfg(test)]
extern crate std;

use mmio::Io;

pub mod behind;
pub mod big;
pub mod block;
pub mod cfg;
pub mod dma;
pub mod irq;
pub mod pics;
pub mod window;
pub use pics::Pics;
#[cfg(test)]
mod tests;

/// The widget a PIC sits at on every board but a Tezro's second PIC (widget 11).
pub const WIDGET: u8 = 15;
pub const SECOND_WIDGET: u8 = 11;
/// Head 1's registers start this far into the widget.
pub const HEAD_STRIDE: u64 = 0x80_0000;
pub const PINS: u8 = 8;
/// Heads per PIC.
pub const HEADS: u8 = 2;
/// Internal slots per head; slot *n* answers configuration device *n* + 1.
pub const SLOTS: u8 = 4;

pub const ID: u64 = 0x00;
pub const STATUS: u64 = 0x08;
pub const CONTROL: u64 = 0x20;
pub const REQ_TIMEOUT: u64 = 0x28;
pub const INT_DEST_WIDGET: u64 = 0x38;
pub const DIRECT_MAP: u64 = 0x80;
pub const INT_STATUS: u64 = 0x100;
pub const INT_ENABLE: u64 = 0x108;
pub const INT_RESET: u64 = 0x110;
pub const INT_MODE: u64 = 0x118;
pub const INT_DEVICE: u64 = 0x120;
pub const INT_HOST_ERR: u64 = 0x128;
pub const RRB_EVEN: u64 = 0x280;
pub const RRB_ODD: u64 = 0x288;
pub const fn int_addr(pin: u8) -> u64 {
    0x130 + 8 * pin as u64
}
pub const fn force_pin(pin: u8) -> u64 {
    0x1c0 + 8 * pin as u64
}
pub const fn device(slot: u8) -> u64 {
    0x200 + 8 * slot as u64
}

/// Control: the widget number, and the bus number NT sees the head as.
pub const CONTROL_WIDGET: u64 = 0xf;
pub const CONTROL_BUS_SHIFT: u32 = 48;
/// Control bit 9: big-endian system mode (`sys_end`, sense inferred: the PROM sets it, the SN2 PROM clears it).
pub const CONTROL_SYS_END: u64 = 1 << 9;
/// Control bit 22: byte swap of the PCI memory alias.
pub const CONTROL_MEM_SWAP: u64 = 1 << 22;
/// Control bits 5:4: bus speed; 0 is 33 MHz and any other code 66 MHz or more.
pub const CONTROL_SPEED_SHIFT: u32 = 4;
/// Status bit 33: the head's bus runs PCI-X.
pub const STATUS_PCIX: u64 = 1 << 33;
/// Device(n) bits: 13 swaps programmed I/O, 19 swaps 32-bit direct DMA.
pub const DEVICE_SWAPS: u64 = 1 << 13 | 1 << 19;
/// Response buffers valid on virtual channel 0, four to each of a pair of slots, as the SN2 PROM sets them.
pub const RRB_DEFAULT: u64 = 0x8888_9999;
/// Request timeout the IRIX attach sets on revision 1 only.
pub const REQ_TIMEOUT_REV1: u64 = 0x750;
/// Direct map: Bedrock widget in 23:20; offset in 2 GiB units in 16:0; bit 17 adds 512 MiB to a zero offset.
pub const DIRECT_WIDGET_SHIFT: u32 = 20;
pub const DIRECT_OFFSET: u64 = 0x1_ffff;
pub const DIRECT_ADD_512MB: u64 = 1 << 17;
pub const PCI_DIRECT_BASE: u32 = 0x8000_0000;
/// A pin's destination: the vector (the Bedrock level) in 55:48, the packet address in 47:0.
const PIN_KEEP: u64 = 0xff00_0000_0000_0000;
const ADDR_MASK: u64 = 0xffff_ffff_ffff;
/// Interrupt-device words: three bits per pin naming the slot whose write buffer is flushed first.
const SLOT_BITS: u32 = 3;

/// Whether a processor `ld`/`sd` of a PIC register sees the numeric doubleword in little-endian
/// system mode (rule R: Control bit 9 clear, no swapper on). One line settles it.
pub const LE_NUMERIC: bool = true;

/// The identity word's low 32 bits: revision 31:28, part 27:12, manufacturer 11:1.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Id(pub u32);

impl Id {
    pub const MANUFACTURER: u32 = 0x24;
    pub fn revision(self) -> u8 {
        (self.0 >> 28) as u8
    }
    pub fn part(self) -> u16 {
        (self.0 >> 12) as u16
    }
    pub fn manufacturer(self) -> u32 {
        (self.0 >> 1) & 0x7ff
    }
    /// The identity and byte order (`true`: little-endian system mode) of a raw read of the identity doubleword, if it is a PIC's.
    pub fn identify(raw: u64) -> Option<(Id, bool)> {
        let (le, be) = if LE_NUMERIC { (raw, raw.swap_bytes()) } else { (raw.swap_bytes(), raw) };
        if Id(le as u32).is_pic() {
            Some((Id(le as u32), true))
        } else if Id(be as u32).is_pic() {
            Some((Id(be as u32), false))
        } else {
            None
        }
    }
    /// IRIX's and the PROMs' acceptance: part `0xd102` or `0xd112` at revision 1 to 3 (either part on either head).
    pub fn is_pic(self) -> bool {
        self.manufacturer() == Self::MANUFACTURER
            && matches!(self.part(), 0xd102 | 0xd112)
            && (1..=3).contains(&self.revision())
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BusMode {
    Pci,
    PciX,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Error {
    /// No PIC identity answers at the head, in either byte order.
    NotAPic(u64),
    /// Control did not read back with the widget number written and bit 9 clear (the value read).
    ControlReadback(u64),
    /// `check` found the head still in big-endian system mode.
    BigEndian(Id),
    /// The direct map (the value read) names no crossbar I/O port other than the head's own.
    DirectMap(u64),
}

/// One head of one PIC: a crossbar widget and head 0 or 1.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Head {
    pub widget: u8,
    pub head: u8,
}

/// What `bring_up` is given.
#[derive(Clone, Copy, Debug)]
pub struct Config {
    /// The bus number NT sees the head as (Control 55:48).
    pub bus: u8,
    /// The crossbar widget the Bedrock enters at.
    pub bedrock_widget: u8,
    /// The direct window's offset into the node's memory, in 2 GiB units.
    pub dma_offset: u32,
}

/// What `bring_up` found.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Info {
    pub id: Id,
    pub mode: BusMode,
    /// Control bits 5:4.
    pub speed: u8,
}

impl Head {
    pub const fn new(widget: u8, head: u8) -> Head {
        Head { widget, head }
    }

    pub fn base(self) -> u64 {
        bedrock::widget_base(self.widget) + self.head as u64 * HEAD_STRIDE
    }

    /// A register in little-endian system mode.
    pub fn read<B: Io>(self, b: &mut B, off: u64) -> u64 {
        let v = b.io_read(self.base() + off, 8);
        if LE_NUMERIC { v } else { v.swap_bytes() }
    }

    pub fn write<B: Io>(self, b: &mut B, off: u64, v: u64) {
        b.io_write(self.base() + off, 8, if LE_NUMERIC { v } else { v.swap_bytes() });
    }

    /// A register while the head is still in big-endian system mode: the doubleword's bytes reversed.
    pub fn read_be<B: Io>(self, b: &mut B, off: u64) -> u64 {
        b.io_read(self.base() + off, 8).swap_bytes()
    }

    pub fn write_be<B: Io>(self, b: &mut B, off: u64, v: u64) {
        b.io_write(self.base() + off, 8, v.swap_bytes());
    }

    /// The identity word and the byte order the head is in (`true`: little-endian system mode).
    /// Both orders are tried because the chip comes out of reset big-endian.
    pub fn probe<B: Io>(self, b: &mut B) -> Result<(Id, bool), Error> {
        let raw = b.io_read(self.base() + ID, 8);
        Id::identify(raw).ok_or(Error::NotAPic(raw))
    }

    /// The Bedrock widget the PROM left in the direct map, read before `bring_up` overwrites it. Crossbar I/O ports are 8 to 0xf
    /// and the Bedrock is never the head's own widget; an unwritten register (zero) fails both.
    pub fn prom_bedrock_widget<B: Io>(self, b: &mut B) -> Result<u8, Error> {
        let (_, le) = self.probe(b)?;
        let dm = if le { self.read(b, DIRECT_MAP) } else { self.read_be(b, DIRECT_MAP) };
        let w = (dm >> DIRECT_WIDGET_SHIFT & 0xf) as u8;
        if w < 8 || w == self.widget { Err(Error::DirectMap(dm)) } else { Ok(w) }
    }

    pub fn bus_mode<B: Io>(self, b: &mut B) -> BusMode {
        if self.read(b, STATUS) & STATUS_PCIX != 0 { BusMode::PciX } else { BusMode::Pci }
    }

    /// What a later stage verifies of a head `bring_up` already set: little-endian mode, every
    /// swapper off and the direct map naming the Bedrock's widget. Fixes the last two; returns the identity.
    pub fn check<B: Io>(self, b: &mut B, bedrock_widget: u8) -> Result<Id, Error> {
        let (id, le) = self.probe(b)?;
        if !le || self.read(b, CONTROL) & CONTROL_SYS_END != 0 {
            return Err(Error::BigEndian(id));
        }
        for slot in 0..SLOTS {
            let old = self.read(b, device(slot));
            if old & DEVICE_SWAPS != 0 {
                self.write(b, device(slot), old & !DEVICE_SWAPS);
            }
        }
        let dm = self.read(b, DIRECT_MAP);
        let want = dm & !(0xf << DIRECT_WIDGET_SHIFT) | (bedrock_widget as u64) << DIRECT_WIDGET_SHIFT;
        if dm != want {
            self.write(b, DIRECT_MAP, want);
        }
        Ok(id)
    }

    /// Brings the head to the state the HAL relies on (IP35 design section 4.9): identity checked,
    /// Control written with the swappers off and big-endian mode cleared last, interrupts masked
    /// and cleared, the direct window and response buffers set. A head still big-endian is
    /// written in that order until bit 9 is clear; after it every access is little-endian.
    pub fn bring_up<B: Io>(self, b: &mut B, c: &Config) -> Result<Info, Error> {
        let (id, le) = self.probe(b)?;
        let rd = |b: &mut B, le: bool, off| if le { self.read(b, off) } else { self.read_be(b, off) };
        let wr = |b: &mut B, le: bool, off, v| if le { self.write(b, off, v) } else { self.write_be(b, off, v) };

        for slot in 0..SLOTS {
            let old = rd(b, le, device(slot));
            if old & DEVICE_SWAPS != 0 {
                wr(b, le, device(slot), old & !DEVICE_SWAPS);
            }
        }
        let rev1 = id.revision() == 1;
        let keep = !(CONTROL_WIDGET | 0xff << CONTROL_BUS_SHIFT | 3 << 61 | 0xff << 40 | 1 << 21 | CONTROL_MEM_SWAP);
        let mut ctl = rd(b, le, CONTROL) & keep;
        ctl |= self.widget as u64 & CONTROL_WIDGET | (c.bus as u64) << CONTROL_BUS_SHIFT | 3 << 30;
        if !rev1 {
            ctl |= 1 << 29;
        }
        wr(b, le, CONTROL, ctl);
        let want = ctl & !CONTROL_SYS_END;
        if want != ctl {
            wr(b, le, CONTROL, want);
        }
        // Only the widget number and bit 9 are checked: a part may drop the bits that matter to nobody here.
        let got = self.read(b, CONTROL);
        if (got ^ want) & (CONTROL_WIDGET | CONTROL_SYS_END) != 0 {
            return Err(Error::ControlReadback(got));
        }

        self.write(b, INT_ENABLE, 0);
        self.write(b, INT_RESET, !0);
        self.write(b, INT_HOST_ERR, 0);
        self.write(b, DIRECT_MAP, (c.bedrock_widget as u64) << DIRECT_WIDGET_SHIFT | c.dma_offset as u64 & DIRECT_OFFSET);
        self.write(b, RRB_EVEN, RRB_DEFAULT);
        self.write(b, RRB_ODD, RRB_DEFAULT);
        if rev1 {
            self.write(b, REQ_TIMEOUT, REQ_TIMEOUT_REV1);
        }
        Ok(Info { id, mode: self.bus_mode(b), speed: (got >> CONTROL_SPEED_SHIFT) as u8 & 3 })
    }
}
