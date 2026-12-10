//! The two AKM converters, programmed by bit-banging GPIO pins: chip 1 (AK4381, inferred) is the front pair, chip 2 (AK4355,
//! inferred) the other six channels. The pin assignment is the public Revolution 7.1 one and the frame is `mad_dd.o`'s.

use crate::{Chip, Regs, Space};
use crate::defs::{ccs_gpio_data, ccs_gpio_data_hi};

pub(crate) const CCLK: u32 = 1 << 1;
pub(crate) const CDOUT: u32 = 1 << 3;
/// Chip select pins, active low: 4 (the retail card's ADC select, unused here), 5 the front converter, 6 the surround converter.
const CS_FRONT: u32 = 1 << 5;
const CS_SURROUND: u32 = 1 << 6;
pub(crate) const SELECTS: u32 = 0x70;
/// Pin 22: set is normal operation, clear mutes every converter (software expectation, Linux `revo.h`).
const MUTE: u32 = 1 << 22;
/// The pins the driver drives: clock, data out, the three selects and the mute line.
pub(crate) const PINS: u32 = CCLK | CDOUT | SELECTS | MUTE;

/// A register write is a 16-bit frame: chip address in bits 15:14, a fixed write bit, five register bits, eight data bits.
const WRITE: u32 = 0x20;
const FRONT_ADDR: u32 = 1;
const SURROUND_ADDR: u32 = 3;

/// The converters' attenuation registers: two on the front chip (registers 3 and 4), six on the surround chip (4 to 9), in channel
/// order 0 to 7. 255 is no attenuation in both datasheets' defaults; the shipped driver writes 255 at start-up.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Attenuation(pub [u8; 8]);

impl Default for Attenuation {
    fn default() -> Self {
        Attenuation([0xff; 8])
    }
}

/// The speed step of the converters' rate registers: normal below 60 kHz, double below 120 kHz, quad above (`mad_set_rate`).
fn speed_step(rate: u32) -> u8 {
    if rate < 60_000 { 0 } else if rate < 120_000 { 1 } else { 2 }
}

impl<R: Regs> Chip<R> {
    fn gpio_put(&mut self, v: u32) {
        let hi = v >> 16 != self.gpio >> 16;
        self.regs.write(Space::Ccs, ccs_gpio_data::OFFSET as u32, 2, v & 0xffff);
        if hi {
            self.regs.write(Space::Ccs, ccs_gpio_data_hi::OFFSET as u32, 1, (v >> 16) & 0x7f);
        }
        self.gpio = v & 0x7f_ffff;
    }

    /// The converters take no frame unless these pins are outputs and writable; the EEPROM image should say so, and this makes it so.
    pub(crate) fn wire_converter_pins(&mut self) {
        use crate::defs::{ccs_gpio_direction, ccs_gpio_mask, ccs_gpio_mask_hi};
        let dir = self.regs.read(Space::Ccs, ccs_gpio_direction::OFFSET as u32, 4) | PINS;
        let mask = self.regs.read(Space::Ccs, ccs_gpio_mask::OFFSET as u32, 2) as u32 & !PINS & 0xffff;
        let mask_hi = self.regs.read(Space::Ccs, ccs_gpio_mask_hi::OFFSET as u32, 1) as u32 & !(PINS >> 16) & 0xff;
        self.regs.write(Space::Ccs, ccs_gpio_direction::OFFSET as u32, 4, dir & 0x7f_ffff);
        self.regs.stall_us(10);
        self.regs.write(Space::Ccs, ccs_gpio_mask::OFFSET as u32, 2, mask);
        self.regs.write(Space::Ccs, ccs_gpio_mask_hi::OFFSET as u32, 1, mask_hi);
        self.regs.stall_us(10);
        // the pins as they stand, then idle: clock high, selects high, data low
        let lo = self.regs.read(Space::Ccs, ccs_gpio_data::OFFSET as u32, 2);
        let hi = self.regs.read(Space::Ccs, ccs_gpio_data_hi::OFFSET as u32, 1) & 0x7f;
        self.gpio = lo | hi << 16;
        self.gpio_put((self.gpio & !CDOUT) | CCLK | SELECTS);
    }

    /// One frame to a converter: data low and clock high, the select asserted, each bit as clock low, data, clock high with 1 microsecond
    /// between, then the selects released (the converter latches on that rise).
    fn converter_write(&mut self, chip: u32, reg: u32, v: u8) {
        let sel = if chip == FRONT_ADDR { CS_FRONT } else { CS_SURROUND };
        let frame = ((chip << 6 | WRITE | reg & 0x1f) << 8) | v as u32;
        let mut g = (self.gpio & !CDOUT) | CCLK;
        self.gpio_put(g);
        g = (g | SELECTS) & !sel;
        self.gpio_put(g);
        for bit in (0..16).rev() {
            self.gpio_put(g & !CCLK);
            self.regs.stall_us(1);
            g = if frame >> bit & 1 != 0 { g | CDOUT } else { g & !CDOUT };
            self.gpio_put(g & !CCLK);
            self.regs.stall_us(1);
            g |= CCLK;
            self.gpio_put(g);
            self.regs.stall_us(1);
        }
        self.gpio_put(g | SELECTS);
    }

    /// Writes every converter register: the front chip's reset-and-run sequence of `mad_init_revolution` with the speed step for the
    /// rate and the attenuations, and the surround chip's registers 0 to 10 likewise.
    pub(crate) fn program_converters(&mut self) {
        let step = speed_step(self.rate);
        let a = self.att.0;
        // chip 1 (established): 0x0c (reset), 3 | step << 3, 0, attenuations, then 0x0f (run)
        for (r, v) in [(0, 0x0c), (1, 3 | step << 3), (2, 0), (3, a[0]), (4, a[1]), (0, 0x0f)] {
            self.converter_write(FRONT_ADDR, r, v);
        }
        // chip 2: registers 2 (0x0e | step << 4) and 4 to 9 are the shipped driver's; the others are the public driver's init, which
        // runs the same sequence on this board (the shipped values for registers 0, 1, 3 and 10 are not extracted)
        for (r, v) in [
            (1, 0x02), (0, 0x06), (2, 0x0e | step << 4), (3, 0x01),
            (4, a[2]), (5, a[3]), (6, a[4]), (7, a[5]), (8, a[6]), (9, a[7]), (10, 0x00), (1, 0x01),
        ] {
            self.converter_write(SURROUND_ADDR, r, v);
        }
    }

    /// Sets one channel's attenuation register (channels 0 and 1 the front pair, 2 to 7 the rest) and writes it at once.
    pub fn set_attenuation(&mut self, channel: usize, v: u8) {
        if channel >= 8 {
            return;
        }
        self.att.0[channel] = v;
        match channel {
            0 | 1 => self.converter_write(FRONT_ADDR, 3 + channel as u32, v),
            _ => self.converter_write(SURROUND_ADDR, 2 + channel as u32, v),
        }
    }

    /// Mutes or unmutes every converter through pin 22.
    pub fn set_mute(&mut self, mute: bool) {
        let v = if mute { self.gpio & !MUTE } else { self.gpio | MUTE };
        self.gpio_put(v);
    }
}
