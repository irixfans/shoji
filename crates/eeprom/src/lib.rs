//! The CPU-config EEPROM, a 93C56-style serial part on the MC's EEROM register, read a bit at a
//! time (software expectation: Linux `ip22-nvram.c`). Word 17 holds the board-level secondary
//! cache size in 4 KiB pages, 0 for none.
#![no_std]

use mc;
use mips_cpu::Cp0;
use mmio::Io;

const EEROM: u32 = 0x30;
/// Protect line, high between reads.
pub const EPROT: u32 = 0x01;
const CSEL: u32 = 0x02;
const ECLK: u32 = 0x04;
const DATO: u32 = 0x08;
const DATI: u32 = 0x10;

const READ: u16 = 0xc000;
const COMMAND_BITS: u32 = 11;
/// Word 17: secondary cache size in pages.
pub const SCACHE_PAGES: u32 = 17;

/// Count ticks between clock edges: at least a microsecond on any CPU this runs on.
pub const HALF_CLOCK: u32 = 200;

fn delay<H: Io + Cp0>(h: &mut H) {
    let t0 = h.count();
    while h.count().wrapping_sub(t0) < HALF_CLOCK {}
}

fn update<H: Io + Cp0>(h: &mut H, set: u32, clear: u32) {
    let v = mc::read(h, EEROM);
    mc::write(h, EEROM, (v & !clear) | set);
}

pub fn read_word<H: Io + Cp0>(h: &mut H, n: u32) -> u16 {
    update(h, 0, EPROT);
    update(h, 0, DATO);
    update(h, 0, ECLK);
    update(h, 0, EPROT);
    delay(h);
    update(h, CSEL, 0);
    update(h, ECLK, 0);

    let cmd = READ | ((n as u16) << (16 - COMMAND_BITS));
    for i in 0..COMMAND_BITS {
        if cmd & (0x8000 >> i) != 0 {
            update(h, DATO, 0);
        } else {
            update(h, 0, DATO);
        }
        update(h, 0, ECLK);
        delay(h);
        update(h, ECLK, 0);
        delay(h);
    }
    update(h, 0, DATO);

    let mut word = 0u16;
    for _ in 0..16 {
        update(h, 0, ECLK);
        delay(h);
        update(h, ECLK, 0);
        delay(h);
        word = word << 1 | (mc::read(h, EEROM) & DATI != 0) as u16;
    }

    update(h, 0, ECLK);
    update(h, 0, CSEL);
    update(h, EPROT, 0);
    update(h, ECLK, 0);
    word
}
