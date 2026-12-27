//! What a driver that loads after Win32 leaves for the facts file instead of a console line: two string values under its own
//! `Services\<name>` key, which the bench's registry export reads.
use super::*;

pub const INTERRUPT: &str = "interrupt";
pub const POLLING: &str = "polling";
pub const POLLING_AFTER_GIVE_UP: &str = "polling after the interrupt gave up";

const RTL_REGISTRY_SERVICES: u32 = 1;
const REG_SZ: u32 = 1;
/// Room for the longest value, in UTF-16 units: both rates with their counts, and the NUL.
const CAP: usize = 96;

/// A NUL-terminated UTF-16 string built from ASCII; text beyond `CAP` is cut.
struct Line {
    buf: [u16; CAP],
    len: usize,
}

impl Line {
    fn new() -> Self {
        Line { buf: [0; CAP], len: 0 }
    }

    fn str(&mut self, s: &str) -> &mut Self {
        for b in s.bytes() {
            if let Some(slot) = self.buf.get_mut(self.len).filter(|_| self.len < CAP - 1) {
                *slot = u16::from(b);
                self.len += 1;
            }
        }
        self
    }

    fn dec(&mut self, v: u32) -> &mut Self {
        let mut digits = [0u8; 10];
        let mut at = digits.len();
        let mut rest = v;
        loop {
            at -= 1;
            digits[at] = b'0' + (rest % 10) as u8;
            rest /= 10;
            if rest == 0 {
                break;
            }
        }
        self.str(core::str::from_utf8(&digits[at..]).unwrap_or(""))
    }

    fn put(&self, service: &str, name: *const u16) {
        let mut key = Line::new();
        key.str(service);
        // a failed write only loses the fact; the port works without it
        let bytes = 2 * (self.len as u32 + 1);
        let _ = unsafe { RtlWriteRegistryValue(RTL_REGISTRY_SERVICES, key.buf.as_ptr(), name, REG_SZ, self.buf.as_ptr().cast(), bytes) };
    }
}

/// How the port takes its input, as `Services\<service>\Delivery`. Passive level only.
pub fn mode(service: &str, text: &str) {
    Line::new().str(text).put(service, wstr!("Delivery"));
}

/// Bytes a port has taken since load, as `Services\<service>\Received`. Passive level only.
pub fn received(service: &str, by_irq: u32, by_poll: u32) {
    Line::new().dec(by_irq).str(" by interrupt, ").dec(by_poll).str(" by poll").put(service, wstr!("Received"));
}

/// The load-time loopback at each rate, as `Services\<service>\Loopback`: the bytes that came back right and wrong, or that the
/// chip makes no such rate. Passive level only.
pub fn loopback(service: &str, results: &[(u32, Option<(u32, u32)>)]) {
    let mut line = Line::new();
    for (i, &(baud, result)) in results.iter().enumerate() {
        if i > 0 {
            line.str(", ");
        }
        line.dec(baud);
        match result {
            Some((ok, bad)) => line.str(" ok ").dec(ok).str(" bad ").dec(bad),
            None => line.str(" skipped"),
        };
    }
    line.put(service, wstr!("Loopback"));
}
