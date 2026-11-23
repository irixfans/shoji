//! The CPU-config EEPROM, a 93C56-style serial part on the MC's EEROM register, read a bit at a
//! time (software expectation: Linux `ip22-nvram.c`). Word 17 holds the board-level secondary
//! cache size in 4 KiB pages, 0 for none.

use crate::hw::Hw;
use crate::mc;

const EEROM: u32 = 0x30;
const EPROT: u32 = 0x01;
const CSEL: u32 = 0x02;
const ECLK: u32 = 0x04;
const DATO: u32 = 0x08;
const DATI: u32 = 0x10;

const READ: u16 = 0xc000;
const COMMAND_BITS: u32 = 11;
/// Word 17: secondary cache size in pages.
pub const SCACHE_PAGES: u32 = 17;

/// Count ticks between clock edges: at least a microsecond on any CPU this runs on.
const HALF_CLOCK: u32 = 200;

fn delay<H: Hw>(h: &mut H) {
    let t0 = h.count();
    while h.count().wrapping_sub(t0) < HALF_CLOCK {}
}

fn update<H: Hw>(h: &mut H, set: u32, clear: u32) {
    let v = mc::read(h, EEROM);
    mc::write(h, EEROM, (v & !clear) | set);
}

pub fn read_word<H: Hw>(h: &mut H, n: u32) -> u16 {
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rec::Recorder;

    fn chip(words: &[(usize, u16)]) -> Recorder {
        let mut r = Recorder::new();
        r.count_step = HALF_CLOCK;
        r.set_eeprom(words);
        r
    }

    #[test]
    fn the_read_command_is_the_opcode_then_the_word_number_most_significant_bit_first() {
        let mut r = chip(&[]);
        read_word(&mut r, 17);
        // 110, then 17 as eight bits
        let bits: std::vec::Vec<u8> = r.eeprom.as_ref().unwrap().cmd.iter().map(|&b| b as u8).collect();
        assert_eq!(bits, [1, 1, 0, 0, 0, 0, 1, 0, 0, 0, 1]);
    }

    #[test]
    fn the_word_is_assembled_from_the_data_in_line_most_significant_bit_first() {
        let mut r = chip(&[(17, 0x0080), (16, 0xffff), (18, 0xffff)]);
        assert_eq!(read_word(&mut r, 17), 0x0080);
        let mut r = chip(&[(17, 0x8001)]);
        assert_eq!(read_word(&mut r, 17), 0x8001);
    }

    #[test]
    fn the_chip_is_deselected_and_protected_afterwards() {
        let mut r = chip(&[]);
        read_word(&mut r, 17);
        let e = r.eeprom.as_ref().unwrap();
        assert!(!e.selected());
        assert_ne!(e.reg & EPROT, 0);
    }
}
