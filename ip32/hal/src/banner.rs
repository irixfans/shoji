//! The line HalInitSystem writes to UART 1 once the hardware has been read (design 3.2, step 9).
use core::fmt::{self, Write};

/// The HAL's name: the banner's first words, and the name winmsd shows.
pub const NAME: &str = "Windo2 HAL (IP32)";

/// Longest banner, with its CR LF.
pub const MAX: usize = 160;

pub struct Banner {
    buf: [u8; MAX],
    len: usize,
}

impl Write for Banner {
    fn write_str(&mut self, s: &str) -> fmt::Result {
        let b = s.as_bytes();
        if self.len + b.len() > MAX {
            return Err(fmt::Error);
        }
        self.buf[self.len..self.len + b.len()].copy_from_slice(b);
        self.len += b.len();
        Ok(())
    }
}

impl Banner {
    pub fn as_bytes(&self) -> &[u8] {
        &self.buf[..self.len]
    }
}

/// `crime_id` is the CRIME ID register, `mace_rev` the MACE PCI revision word, `count_hz` the
/// measured Count rate, 0 if the calibration timed out.
pub fn banner(crime_id: u64, mace_rev: u32, count_hz: u32, count_ticks: u64, timer_ticks: u64) -> Banner {
    let mut b = Banner { buf: [0; MAX], len: 0 };
    let _ = write!(b, "{NAME}: CRIME id {:#04x}, MACE rev {:#x}, Count ", crime_id & 0xff, mace_rev);
    if count_hz == 0 {
        let _ = write!(b, "rate unknown\r\n");
    } else {
        let _ = write!(b, "{count_hz} Hz ({count_ticks} Count in {timer_ticks} CRIME ticks)\r\n");
    }
    b
}

/// The UART line naming the byte-order rule read from CRIME at start-up.
pub fn rule_line(rule: crime::rule::Rule) -> &'static str {
    match rule {
        crime::rule::Rule::Reversed => "windo2 HAL: CRIME byte order: reversed\r\n",
        crime::rule::Rule::PassThrough => "windo2 HAL: CRIME byte order: pass-through\r\n",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_line_with_both_revisions_and_the_rate() {
        let b = banner(0xa1, 0x1, 100_250_000, 140_976, 140_976);
        assert_eq!(core::str::from_utf8(b.as_bytes()).unwrap(), "Windo2 HAL (IP32): CRIME id 0xa1, MACE rev 0x1, Count 100250000 Hz (140976 Count in 140976 CRIME ticks)\r\n");
    }

    #[test]
    fn a_failed_calibration_says_so() {
        let b = banner(0x11, 0x0, 0, 0, 0);
        assert!(core::str::from_utf8(b.as_bytes()).unwrap().ends_with("Count rate unknown\r\n"));
    }

    #[test]
    fn it_fits_in_the_buffer_at_the_widest_values() {
        let b = banner(u64::MAX, u32::MAX, u32::MAX, u64::MAX, u64::MAX);
        assert!(b.as_bytes().ends_with(b"ticks)\r\n"));
        assert!(b.as_bytes().len() <= MAX);
    }
}
