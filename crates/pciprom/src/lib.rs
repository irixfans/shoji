//! How the Octane (IP30) PROM places the base address registers of the cards behind a Bridge or XBridge widget, so a stage
//! that does it puts them where the PROM would and NT finds them there (chips `platforms/ip30/prom-pci-assignment.md`,
//! read from the 6.5.30 PROM, Rev 4.17; every step below is "established" there unless a comment says otherwise).
//!
//! A card's BARs are placed in register order from `0x10` up to (not including) `0x28`; the walk stops at the first BAR that
//! sizes to zero. Each is put at the running cursor of its pool, rounded up to its size (at least `0x4000`). Slots 0 and 1
//! start on 2 MiB granules, slots 2 to 7 on 1 MiB ones. Nothing here reads the class code; only the IOC3 is special.
#![no_std]

#[cfg(test)]
extern crate std;

/// Configuration space of one Bridge: the stage's access to a slot's registers and Device register.
pub trait Bridge {
    /// Configuration word `reg` (a byte offset) of device `slot`.
    fn cfg_read(&mut self, slot: u32, reg: u32) -> u32;
    fn cfg_write(&mut self, slot: u32, reg: u32, v: u32);
    /// The Device register of `slot` (the widget's `0x200 + 8 * slot`).
    fn set_device(&mut self, slot: u32, v: u32);
}

/// The identification word's part number field (bits 27:12) of an XBridge.
pub const XBRIDGE_PART: u32 = 0xd002;
/// The Bridge's Status bit 5: PCI mode.
pub const STATUS_PCI_MODE: u32 = 0x20;

/// The PROM runs the pass for every XBridge and for a Bridge whose Status says PCI mode (`bridge_init`; the callers of
/// `bridge_init` were not read).
pub const fn runs_for(id_word: u32, status: u32) -> bool {
    (id_word >> 12) & 0xffff == XBRIDGE_PART || status & STATUS_PCI_MODE != 0
}

pub const SLOTS: u32 = 8;
const COMMAND: u32 = 0x04;
const FIRST_BAR: u32 = 0x10;
const END_BARS: u32 = 0x28;
const ROM: u32 = 0x30;
const MIN_ALIGN: u32 = 0x4000;
/// Device register: error lock enable (bit 28) and coherent (bit 16), then the window's PCI megabyte in bits 11:0 and, for a
/// memory BAR 0, the memory-space bit 12 (the field meanings are the Bridge specification's, Table 36; the PROM stores this).
const DEVICE_BASE: u32 = 0x1001_0000;
const DEVICE_MEMORY: u32 = 0x1000;
/// The IOC3's identification word: vendor 0x10a9, device 0x0003.
const IOC3_ID: u32 = 0x0003_10a9;
/// Command word: I/O decode, memory decode and bus master.
const COMMAND_ENABLE: u32 = 7;

/// A pool's running cursor and its last usable address.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Pool {
    cursor: u32,
    limit: u32,
}

impl Pool {
    /// Where a BAR of `size` goes, or none when the PROM's walk for the slot ends: the cursor rounded up to the BAR's alignment, zero
    /// or past the limit, or the size not fitting below it.
    fn place(&self, size: u32) -> Option<u32> {
        let align = size.max(MIN_ALIGN);
        let at = self.cursor.checked_next_multiple_of(align)?;
        (at != 0 && at <= self.limit && size - 1 <= self.limit - at).then_some(at)
    }

    fn round(&mut self, granule: u32) {
        self.cursor = self.cursor.checked_next_multiple_of(granule).unwrap_or(u32::MAX);
    }
}

/// What a pass placed, for the caller's log.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Placed {
    Bar { slot: u32, reg: u32, addr: u32, size: u32, io: bool },
    Rom { slot: u32, addr: u32, size: u32 },
    Device { slot: u32, value: u32 },
}

/// The 2 MiB granule of slots 0 and 1, the 1 MiB one of the rest.
pub const fn granule(slot: u32) -> u32 {
    if slot < 2 { 0x20_0000 } else { 0x10_0000 }
}

/// The lowest set bit of `v`, the size a BAR's read-back mask gives; 0 when nothing is set.
fn lowest_bit(v: u32) -> u32 {
    v & v.wrapping_neg()
}

/// Runs the PROM's assignment over the device slots in `present` (bit n: a card answers at device n), calling `log` for each
/// register it writes that places something. The PROM walks all eight and skips a zero identification word; the stage names
/// the slots it knows hold a card, and an all-ones word skips too (what an unanswered read returns is not shown).
pub fn assign<B: Bridge>(b: &mut B, present: u32, mut log: impl FnMut(Placed)) {
    let mut io = Pool { cursor: 0x10, limit: u32::MAX };
    let mut low = Pool { cursor: 0x10, limit: 0xf_ffff };
    let mut mem = Pool { cursor: 0x10_0000, limit: 0x3fff_ffff };
    for slot in (0..SLOTS).filter(|s| present >> s & 1 != 0) {
        let id = b.cfg_read(slot, 0);
        if id == 0 || id == u32::MAX {
            continue;
        }
        b.cfg_write(slot, COMMAND, 0);
        io.round(granule(slot));
        mem.round(granule(slot));
        let mut reg = FIRST_BAR;
        let mut place_rom = true;
        while reg < END_BARS {
            b.cfg_write(slot, reg, 0);
            let kind = b.cfg_read(slot, reg);
            let is_io = kind & 1 != 0;
            let wide = !is_io && kind & 7 == 4;
            let below_1m = !is_io && kind & 7 == 2;
            let mask = if is_io { !3 } else { !0xf };
            b.cfg_write(slot, reg, u32::MAX);
            let ones = b.cfg_read(slot, reg);
            b.cfg_write(slot, reg, 0);
            let size = lowest_bit(ones & mask);
            if size == 0 {
                break;
            }
            let pool = if is_io { &mut io } else if below_1m { &mut low } else { &mut mem };
            let Some(addr) = pool.place(size) else { break };
            b.cfg_write(slot, reg, addr);
            pool.cursor = addr + size;
            log(Placed::Bar { slot, reg, addr, size, io: is_io });
            if reg == FIRST_BAR {
                let value = DEVICE_BASE | ((addr & !(granule(slot) - 1)) >> 20) | if is_io { 0 } else { DEVICE_MEMORY };
                b.set_device(slot, value);
                log(Placed::Device { slot, value });
                if id == IOC3_ID {
                    place_rom = false;
                    break;
                }
            }
            if wide && reg + 4 < END_BARS {
                b.cfg_write(slot, reg + 4, 0);
                reg += 4;
            }
            reg += 4;
        }
        if place_rom {
            b.cfg_write(slot, ROM, 0xffff_f000);
            let size = lowest_bit(b.cfg_read(slot, ROM) & 0xffff_f000);
            if size != 0 {
                // the page states no limit on the ROM; a pool that cannot hold it gets the register cleared again
                let at = mem.place(size);
                b.cfg_write(slot, ROM, at.unwrap_or(0));
                if let Some(addr) = at {
                    mem.cursor = addr + size;
                    log(Placed::Rom { slot, addr, size });
                }
            }
        }
        let cmd = b.cfg_read(slot, COMMAND);
        b.cfg_write(slot, COMMAND, cmd | COMMAND_ENABLE);
    }
}

#[cfg(test)]
mod tests;
