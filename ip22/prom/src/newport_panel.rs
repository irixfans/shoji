//! The flat panel's I2C bus: a PCD8584 at display-bus address 12, with a PCD8574 expander and a PCD8425 audio chip behind it.
//! Transfers as the newport page's "The panel transfers" lists them; names of the registers' bits are unchecked.

use super::*;

const EXPANDER: u8 = 0x70;
const AUDIO: u8 = 0x82;
/// PCD8584 control values and status bits.
const S1_ENABLE: u8 = 0x40;
const S1_START: u8 = 0x44;
const S1_STOP: u8 = 0xc2;
const S1_IDLE: u8 = 0x81;
const S1_PENDING: u8 = 0x80;
const S1_NO_ACK: u8 = 0x08;
const S1_ERRORS: u8 = 0x37;

impl<H: Hw> Newport<'_, H> {
    fn i2c_put(&mut self, mode: u32, v: u8) -> Option<()> {
        self.back_idle().ok()?;
        self.dcb_write(mode, u32::from(v) << 24);
        Some(())
    }

    fn i2c_get(&mut self, mode: u32) -> Option<u8> {
        self.back_idle().ok()?;
        Some((self.dcb_read(mode) >> 24) as u8)
    }

    /// The status once the byte in flight is done.
    fn i2c_done(&mut self) -> Option<u8> {
        for _ in 0..100 {
            let s = self.i2c_get(dcbmode::I2C_CTRL)?;
            if s & S1_PENDING == 0 {
                return Some(s);
            }
        }
        None
    }

    fn i2c_start(&mut self, addr: u8) -> Option<()> {
        self.i2c_put(dcbmode::I2C_CTRL, S1_ENABLE)?;
        if self.i2c_get(dcbmode::I2C_CTRL)? != S1_IDLE {
            return None;
        }
        self.i2c_put(dcbmode::I2C_DATA, addr)?;
        self.i2c_put(dcbmode::I2C_CTRL, S1_START)?;
        if self.i2c_done()? & S1_NO_ACK != 0 {
            return None;
        }
        // A read's first fetch starts the reception and holds no data.
        if addr & 1 != 0 {
            self.i2c_get(dcbmode::I2C_DATA)?;
        }
        Some(())
    }

    fn i2c_send(&mut self, v: u8) -> Option<()> {
        self.i2c_put(dcbmode::I2C_DATA, v)?;
        (self.i2c_done()? & (S1_ERRORS | S1_NO_ACK) == 0).then_some(())
    }

    fn i2c_stop(&mut self) {
        if self.i2c_put(dcbmode::I2C_CTRL, S1_STOP).is_some() {
            for _ in 0..10 {
                if self.i2c_get(dcbmode::I2C_CTRL) == Some(S1_IDLE) {
                    break;
                }
            }
        }
    }

    /// One write transfer of `bytes`, `times` over.
    fn i2c_write(&mut self, addr: u8, bytes: &[u8], times: u32) -> bool {
        let mut ok = self.i2c_start(addr).is_some();
        for _ in 0..times {
            for &b in bytes {
                ok = ok && self.i2c_send(b).is_some();
            }
        }
        self.i2c_stop();
        ok
    }

    /// Step 21: the monitor ID of the flat panel on this board, if one answers. A CRT board has no bus master.
    pub(super) fn panel_id(&mut self) -> Option<u8> {
        self.dcb_write(dcbmode::I2C_DATA, 0);
        if (0..5).all(|_| self.get(rex::USER_STATUS) & rex::BACK_BUSY != 0) {
            self.set(rex::DCBRESET, 0);
            return None;
        }
        // Set-up: own address, then a 90 kHz bus from a 12 MHz clock, then enable.
        for &(mode, v) in &[
            (dcbmode::I2C_CTRL, 0),
            (dcbmode::I2C_DATA, 0x7f),
            (dcbmode::I2C_CTRL, 0x20),
            (dcbmode::I2C_DATA, 0x1c),
            (dcbmode::I2C_CTRL, S1_ENABLE),
        ] {
            self.i2c_put(mode, v)?;
        }
        let byte = match self.i2c_start(EXPANDER | 1) {
            Some(()) => self.i2c_done().filter(|s| s & S1_ERRORS == 0).and_then(|_| self.i2c_get(dcbmode::I2C_DATA)),
            None => None,
        };
        self.i2c_stop();
        match byte? >> 5 {
            3 => Some(0x82),
            4 => Some(0x83),
            _ => None,
        }
    }

    /// Step 56: the panel on, the audio chip set and the backlight stepped. False at the first transfer nobody acknowledges.
    pub(super) fn panel_power_up(&mut self) -> bool {
        static AUDIO_SET: [[u8; 2]; 5] = [[0, 0xf6], [1, 0xf6], [2, 0xf6], [3, 0xf6], [8, 0xce]];
        static STEP: [u8; 4] = [0xe6, 0xe4, 0xe6, 0xe7];
        self.i2c_write(EXPANDER, &[0xe7], 1)
            && AUDIO_SET.iter().all(|set| self.i2c_write(AUDIO, set, 1))
            && self.i2c_write(EXPANDER, &STEP, 100)
            && self.i2c_write(EXPANDER, &[0xef], 1)
    }
}

#[cfg(test)]
mod tests {
    use super::super::*;
    use std::vec::Vec;

    /// A PCD8584 behind the display bus. `expander` is what a read of the expander returns, None for a board with no master.
    struct Bus {
        expander: Option<u8>,
        mode: u32,
        data: u8,
        /// Each transfer's bytes on the wire, address first.
        sent: Vec<Vec<u8>>,
        open: bool,
        nack: Option<u8>,
        refused: bool,
    }

    impl Bus {
        fn new(expander: Option<u8>) -> Bus {
            Bus { expander, mode: 0, data: 0, sent: Vec::new(), open: false, nack: None, refused: false }
        }
    }

    impl Hw for Bus {
        fn mc_read(&mut self, _: u32) -> u32 { 0 }
        fn mc_write(&mut self, _: u32, _: u32) {}
        fn ioc_id(&mut self) -> u8 { 0 }
        fn port_config(&mut self) -> u8 { 0 }
        fn set_port_config(&mut self, _: u8) {}
        fn flash_byte(&mut self, _: u32) -> u8 { 0xff }
        fn say(&mut self, _: &str) {}
        fn say_hex(&mut self, _: u32) {}
        fn say_dec(&mut self, _: u32) {}
        fn rex_write(&mut self, off: u32, v: u32) {
            let byte = (v >> 24) as u8;
            match (off, self.mode) {
                (rex::DCBMODE, _) => self.mode = v,
                (rex::DCBDATA0, dcbmode::I2C_DATA) => {
                    self.data = byte;
                    if self.open {
                        self.sent.last_mut().unwrap().push(byte);
                        self.refused = self.nack == Some(self.sent.last().unwrap()[0]);
                    }
                }
                (rex::DCBDATA0, dcbmode::I2C_CTRL) if byte == 0x44 => {
                    self.open = true;
                    self.sent.push(std::vec![self.data]);
                    self.refused = self.nack == Some(self.data);
                }
                (rex::DCBDATA0, dcbmode::I2C_CTRL) if byte == 0xc2 => self.open = false,
                _ => {}
            }
        }
        fn rex_read(&mut self, off: u32) -> u32 {
            if off != rex::DCBDATA0 {
                return 0;
            }
            let Some(expander) = self.expander else { return 0 };
            let v = match self.mode {
                dcbmode::I2C_CTRL if !self.open => 0x81,
                dcbmode::I2C_CTRL => u8::from(self.refused) << 3,
                _ => expander,
            };
            u32::from(v) << 24
        }
    }

    fn newport(h: &mut Bus) -> Newport<'_, Bus> {
        Newport { h, lanes: Lanes::Fixed, config: CONFIG }
    }

    #[test]
    fn the_expanders_top_three_bits_name_the_panel() {
        for (byte, id) in [(0x60, Some(0x82)), (0x7f, Some(0x82)), (0x80, Some(0x83)), (0x40, None), (0xff, None)] {
            let mut h = Bus::new(Some(byte));
            assert_eq!(newport(&mut h).panel_id(), id, "expander byte {byte:#x}");
            assert_eq!(h.sent, [std::vec![0x71]]);
            assert!(!h.open, "the bus is stopped");
        }
    }

    #[test]
    fn a_board_with_no_bus_master_has_no_panel() {
        let mut h = Bus::new(None);
        assert_eq!(newport(&mut h).panel_id(), None);
        assert!(h.sent.is_empty());
    }

    #[test]
    fn power_up_switches_the_panel_on_sets_the_audio_chip_and_steps_the_backlight() {
        let mut h = Bus::new(Some(0x60));
        assert!(newport(&mut h).panel_power_up());
        assert_eq!(h.sent[0], [0x70, 0xe7]);
        assert_eq!(h.sent[1..6], [[0x82, 0, 0xf6], [0x82, 1, 0xf6], [0x82, 2, 0xf6], [0x82, 3, 0xf6], [0x82, 8, 0xce]].map(|t| t.to_vec()));
        assert_eq!(h.sent[6].len(), 1 + 400);
        assert_eq!(h.sent[6][..5], [0x70, 0xe6, 0xe4, 0xe6, 0xe7]);
        assert_eq!(h.sent[7], [0x70, 0xef]);
        assert_eq!(h.sent.len(), 8);
    }

    #[test]
    fn power_up_stops_at_the_first_transfer_nobody_acknowledges() {
        let mut h = Bus::new(Some(0x60));
        h.nack = Some(0x82);
        assert!(!newport(&mut h).panel_power_up());
        assert_eq!(h.sent.len(), 2);
        assert!(!h.open);
    }
}
