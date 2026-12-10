//! The configuration the board's EEPROM holds, which the chip does not load by itself: the driver copies it into the controller
//! registers (the datasheet says so, and `mad_set_eeprom` does it).

use crate::defs::{
    ccs_ac97_config, ccs_gpio_data, ccs_gpio_data_hi, ccs_gpio_direction, ccs_gpio_mask, ccs_gpio_mask_hi, ccs_i2c_byte, ccs_i2c_data,
    ccs_i2c_device, ccs_i2c_status, ccs_i2s_features, ccs_spdif_config, ccs_system_config,
};
use crate::{Chip, Regs, Space, Variant};

/// The bytes `mad_read_eeprom` reads: 0 to 3 are the subsystem IDs, 4 the size, 5 the version, then the values for the registers.
pub const EEPROM_BYTES: usize = 19;
/// The EEPROM's I2C address, as the byte written to CCS10 for a read (device `1010000`, direction bit 0 = read).
const EEPROM_READ: u8 = 0xa0;
/// Polls of the busy bit before the EEPROM is given up on, 10 microseconds apart. A byte takes under a millisecond at the 31.25 kHz
/// clock, so this is far past it.
const BUSY_POLLS: u32 = 10_000;

/// Where the controller configuration came from.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ConfigSource {
    /// The EEPROM answered with a configured image and its bytes were copied.
    Eeprom,
    /// No EEPROM answered, or its first word was blank: the defaults below were written.
    Defaults,
}

// What the chip is given when no image answers (CCS04 to CCS07). unknown: the DM8's own image was never captured. The no-EEPROM value
// the shipped driver stores in CCS04 is 0x40 (a 49.152 MHz crystal, one stereo DAC); the Revolution wiring has four, so it gets 0x43.
// The rest are the datasheet's reset values, except the I2S converter bit the Revolution wiring needs.
const SYSTEM_CONFIG: u8 = 0x40;
const SYSTEM_CONFIG_REVOLUTION: u8 = 0x43;
const AC97_CONFIG_REVOLUTION: u8 = 0x80;
const I2S_FEATURES: u8 = 0x01;
const SPDIF_CONFIG: u8 = 0x01;
const GPIO_DIRECTION: u32 = crate::converter::PINS;
const GPIO_DATA: u32 = crate::converter::CCLK | crate::converter::SELECTS;

impl<R: Regs> Chip<R> {
    fn i2c_idle(&mut self) -> bool {
        for _ in 0..BUSY_POLLS {
            if self.ccs8(ccs_i2c_status::OFFSET) & 1 == 0 {
                return true;
            }
            self.regs.stall_us(10);
        }
        false
    }

    /// One byte of the EEPROM at word address `at`: the byte address, then the device byte that starts the transfer.
    fn eeprom_byte(&mut self, at: u8) -> Option<u8> {
        if !self.i2c_idle() {
            return None;
        }
        self.put_ccs8(ccs_i2c_byte::OFFSET, at);
        self.put_ccs8(ccs_i2c_device::OFFSET, EEPROM_READ);
        if !self.i2c_idle() {
            return None;
        }
        Some(self.ccs8(ccs_i2c_data::OFFSET))
    }

    /// The EEPROM image, or `None` when CCS13 bit 7 says none is fitted, a read does not finish, or the first word is all ones (blank).
    fn read_eeprom(&mut self) -> Option<[u8; EEPROM_BYTES]> {
        if ccs_i2c_status::eeprom_present::get(self.ccs8(ccs_i2c_status::OFFSET) as u32) == 0 {
            return None;
        }
        let mut image = [0u8; EEPROM_BYTES];
        for (i, b) in image.iter_mut().enumerate() {
            *b = self.eeprom_byte(i as u8)?;
        }
        (image[..4] != [0xff; 4]).then_some(image)
    }

    fn ccs16(&mut self, off: u64, v: u32) {
        self.regs.write(Space::Ccs, off as u32, 2, v)
    }

    /// Writes the GPIO registers in `mad_set_eeprom`'s order: direction, then the write mask, then the data, with a 10 microsecond
    /// delay between. A data bit takes a write only while its mask bit is clear, so the mask comes first.
    fn load_gpio(&mut self, direction: u32, mask: u32, data: u32) {
        self.regs.write(Space::Ccs, ccs_gpio_direction::OFFSET as u32, 4, direction);
        self.regs.stall_us(10);
        self.ccs16(ccs_gpio_mask::OFFSET, mask & 0xffff);
        self.put_ccs8(ccs_gpio_mask_hi::OFFSET, (mask >> 16) as u8);
        self.regs.stall_us(10);
        self.ccs16(ccs_gpio_data::OFFSET, data & 0xffff);
        self.put_ccs8(ccs_gpio_data_hi::OFFSET, (data >> 16) as u8);
        self.gpio = data & 0x7f_ffff;
    }

    /// Copies the EEPROM image into the controller, or writes the defaults when there is none.
    pub(crate) fn load_config(&mut self) -> ConfigSource {
        let Some(e) = self.read_eeprom() else {
            if self.variant == Variant::Ac97 {
                // all the shipped driver does without an EEPROM
                self.put_ccs8(ccs_system_config::OFFSET, SYSTEM_CONFIG);
            } else {
                for (r, v) in [
                    (ccs_system_config::OFFSET, SYSTEM_CONFIG_REVOLUTION),
                    (ccs_ac97_config::OFFSET, AC97_CONFIG_REVOLUTION),
                    (ccs_i2s_features::OFFSET, I2S_FEATURES),
                    (ccs_spdif_config::OFFSET, SPDIF_CONFIG),
                ] {
                    self.put_ccs8(r, v);
                }
                // every pin but the converter pins stays an input and masked
                self.load_gpio(GPIO_DIRECTION, !GPIO_DIRECTION & 0x7f_ffff, GPIO_DATA);
            }
            return ConfigSource::Defaults;
        };
        // bytes 6 to 9 are CCS04 to CCS07, which sit side by side
        for (i, &b) in e[6..10].iter().enumerate() {
            self.put_ccs8(ccs_system_config::OFFSET + i as u64, b);
        }
        let word = |at: usize, n: usize| e[at..at + n].iter().enumerate().fold(0u32, |a, (i, &b)| a | (b as u32) << (8 * i));
        self.load_gpio(word(10, 3), word(13, 3), word(16, 3));
        ConfigSource::Eeprom
    }
}
