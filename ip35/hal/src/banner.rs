//! The one line the HAL prints on the UART (not the display) when phase 0 ends (design 4.2 step 6).
use core::fmt::{self, Write};

/// The HAL's name: the banner's first words, and the name winmsd shows.
pub const NAME: &str = "Sindows HAL (IP35)";

pub struct Info {
    pub bridge_id: u32,
    /// The chip's name: XBridge or PIC.
    pub bridge: &'static str,
    pub bridge_widget: u8,
    pub bedrock_id: u32,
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
        "{NAME}: Bedrock {:#010x}, {} {:#010x} at widget {}, nasid {}, cpu {}, Count {} Hz\n",
        i.bedrock_id,
        i.bridge,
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
    fn the_banner_names_the_bedrock_the_bridge_the_node_the_cpu_and_the_count_rate() {
        let l = format(&Info { bridge_id: 0x2d00_2049, bridge: "XBridge", bridge_widget: 14, bedrock_id: 0x2c11_006c, nasid: 0, cpu: 0, count_hz: 250_000_000 });
        assert_eq!(
            core::str::from_utf8(l.bytes()).unwrap(),
            "Sindows HAL (IP35): Bedrock 0x2c11006c, XBridge 0x2d002049 at widget 14, nasid 0, cpu A, Count 250000000 Hz\n"
        );
    }
}
