//! The one line the HAL prints on the IOC3 UART when phase 0 ends (design 4.2 step 6).
use core::fmt::{self, Write};

/// The HAL's name: the banner's first words, and the name winmsd shows.
pub const NAME: &str = "OrigiNT HAL (IP27)";

pub struct Info {
    pub bridge_id: u32,
    pub bridge_widget: u8,
    pub hub_id: u32,
    pub nasid: u8,
    pub cpu: u8,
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
        "{NAME}: Hub {:#010x}, Bridge {:#010x} at widget {}, nasid {}, cpu {}, Count {} Hz\n",
        i.hub_id,
        i.bridge_id,
        i.bridge_widget,
        i.nasid,
        if i.cpu == 0 { 'A' } else { 'B' },
        i.count_hz
    );
    l
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_banner_names_the_hub_the_bridge_the_node_the_cpu_and_the_count_rate() {
        let l = format(&Info { bridge_id: 0x4c00_206d, bridge_widget: 8, hub_id: 0x1c10_1001, nasid: 0, cpu: 0, count_hz: 97_500_000 });
        assert_eq!(
            core::str::from_utf8(l.bytes()).unwrap(),
            "OrigiNT HAL (IP27): Hub 0x1c101001, Bridge 0x4c00206d at widget 8, nasid 0, cpu A, Count 97500000 Hz\n"
        );
    }
}
