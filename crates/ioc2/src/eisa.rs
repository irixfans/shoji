//! The Indigo2's EISA I/O space as the shipped kernel uses it: byte ports at physical `0x80000 + port`, the interface unit's
//! presence probe and the four-byte product ID at `0xzC80` of slots 1 to 4 (chips platforms/ip22/eisa-slots.md). Only byte
//! accesses are offered: the 16- and 32-bit lanes, EISA memory and the interface unit's fields are unknown.

use mmio::Io;

/// The EISA I/O space, 64 KiB (MC specification, section 4).
pub const IO_BASE: u32 = 0x0008_0000;
/// A word the kernel reads without faulting to learn whether the interface unit exists (the mode register, `0x9ffc0` in the
/// alias window). A bus error means no EISA (established, `eisa.o`).
pub const EIU_PROBE: u32 = 0x0009_ffc0;
/// Slots 1 to 4 are probed; the chassis connector count is unknown.
pub const SLOTS: core::ops::RangeInclusive<u32> = 1..=4;
/// The ID's first port, from the slot's own I/O space `0xz000`.
const ID_PORT: u32 = 0x0c80;

/// The address a byte access to I/O port `port` is issued at. A big-endian CPU uses `IO_BASE + port` as written (established);
/// a little-endian CPU puts the byte on the mirrored lane, as for the board's other byte devices (inferred, nothing held
/// measures an EISA lane under a little-endian CPU).
pub const fn port_addr(port: u32) -> u32 {
    IO_BASE + (port ^ 3)
}

/// What a slot's ID reads said.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SlotId {
    /// All four bytes read 0xff, which the kernel takes as no board.
    Empty,
    /// The four bytes in port order (vendor, product, revision).
    Board([u8; 4]),
    /// The first byte kept a 0x7 high nibble past the retry bound: the board never became ready (the kernel waits for ever).
    NotReady,
}

/// How long to wait for a not-ready first byte; the kernel has no bound and the hardware's time is unknown.
const READY_TRIES: u32 = 1000;

/// `eisaprobe`'s reads for one slot: the first byte again while its high nibble is 0x7, then the other three. `None` for a slot
/// outside 1 to 4.
pub fn slot_id<H: Io>(h: &mut H, slot: u32) -> Option<SlotId> {
    if !SLOTS.contains(&slot) {
        return None;
    }
    let first = slot * 0x1000 + ID_PORT;
    let mut b0 = h.read8(port_addr(first));
    let mut tries = 0;
    while b0 >> 4 == 0x7 {
        tries += 1;
        if tries > READY_TRIES {
            return Some(SlotId::NotReady);
        }
        b0 = h.read8(port_addr(first));
    }
    let id = [b0, h.read8(port_addr(first + 1)), h.read8(port_addr(first + 2)), h.read8(port_addr(first + 3))];
    Some(if id == [0xff; 4] { SlotId::Empty } else { SlotId::Board(id) })
}
