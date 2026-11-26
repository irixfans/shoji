//! The one line the HAL prints on the IOC3 UART when phase 0 ends (design 6).
use core::fmt::{self, Write};

/// The HAL's name: the banner's first words, and the name winmsd shows.
pub const NAME: &str = "OrigiNT HAL (IP30)";

pub struct Info {
    pub bridge_id: u32,
    pub bridge_widget: u8,
    pub heart_id: u32,
    pub count_hz: u32,
}

pub struct Line {
    buf: [u8; 160],
    len: usize,
}

impl Write for Line {
    fn write_str(&mut self, s: &str) -> fmt::Result {
        let n = s.len().min(self.buf.len() - self.len);
        self.buf[self.len..self.len + n].copy_from_slice(&s.as_bytes()[..n]);
        self.len += n;
        if n == s.len() { Ok(()) } else { Err(fmt::Error) }
    }
}

impl Line {
    pub fn bytes(&self) -> &[u8] {
        &self.buf[..self.len]
    }
}

pub fn format(i: &Info) -> Line {
    let mut l = Line { buf: [0; 160], len: 0 };
    let _ = write!(
        l,
        "{NAME}: HEART {:#010x}, Bridge {:#010x} at widget {}, Count {} Hz\n",
        i.heart_id,
        i.bridge_id,
        i.bridge_widget,
        i.count_hz
    );
    l
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_banner_names_heart_the_bridge_and_the_count_rate() {
        let l = format(&Info { bridge_id: 0x4c00_206d, bridge_widget: 15, heart_id: 0x6c00_106d, count_hz: 97_500_000 });
        assert_eq!(
            core::str::from_utf8(l.bytes()).unwrap(),
            "OrigiNT HAL (IP30): HEART 0x6c00106d, Bridge 0x4c00206d at widget 15, Count 97500000 Hz\n"
        );
    }
}
