//! The module controller (ELSC) as IRIX's `elsc_command` reaches it: a length-prefixed text packet over the node's Hub I2C master
//! (a PCF8584-style controller on the junk bus) to slave 8, then the reply packet (chips `devices/l1/README.md` "IP27 ELSC" and
//! `devices/hub/README.md`). The register sequence is established from `i2c_master_xmit_recv`; the status bit meanings are inferred.
use crate::HUB_REG_SWAP;
use mmio::Io;

/// The I2C master's data and status registers, by node alias (`0x9200000001a20000 + (node << 32)` in the kernel).
const fn window(nasid: u8) -> u64 {
    ((nasid as u64) << 32) | 0x01a2_0000
}
const DATA: u64 = 0;
const STATUS: u64 = 8;
const SLAVE: u64 = 8;

const S_BUSY: u64 = 0x80;
const S_NOT_BUSY: u64 = 0x01;
const S_NO_ACK: u64 = 0x08;
const S_ERRORS: u64 = 0x16;
const START: u64 = 0xc5;
const STOP: u64 = 0xc2;
const NEXT: u64 = 0x45;
const LAST_BYTE: u64 = 0x40;
const IDLE_PATTERNS: [u64; 2] = [0xe0, 0xe8];

/// Real-time ticks: a bus-free pattern must hold 250 of them (0.2 ms), and no wait is allowed more than 10 ms, the arbitration 100 ms.
const HOLD: u64 = 250;
const WAIT: u64 = crate::pi::RT_HZ / 100;
const ARBITRATE: u64 = crate::pi::RT_HZ / 10;
/// The longest reply the kernel's buffer takes.
const REPLY_MAX: usize = 96;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Error {
    /// The bus never went idle: no controller, or nobody set the master up.
    NoBus,
    Timeout,
    /// An error bit, or the slave did not acknowledge.
    Bus,
    TooLong,
}

fn rd<B: Io>(b: &mut B, nasid: u8, reg: u64) -> u64 {
    let v = b.io_read(window(nasid) + reg, 8);
    if HUB_REG_SWAP { v.swap_bytes() } else { v }
}

fn wr<B: Io>(b: &mut B, nasid: u8, reg: u64, v: u64) {
    b.io_write(window(nasid) + reg, 8, if HUB_REG_SWAP { v.swap_bytes() } else { v });
}

/// The packet: a length byte, the command text and a byte that makes the sum zero.
pub fn packet(text: &[u8], out: &mut [u8; 64]) -> Result<usize, Error> {
    let n = text.len();
    if n + 2 > out.len() {
        return Err(Error::TooLong);
    }
    out[0] = n as u8;
    out[1..=n].copy_from_slice(text);
    out[n + 1] = out[..=n].iter().fold(0u8, |s, &b| s.wrapping_add(b)).wrapping_neg();
    Ok(n + 2)
}

/// `i2c_arb`: waits for the bus-free status and an idle pattern in the data register, and for the pattern to hold.
fn arbitrate<B: Io>(b: &mut B, nasid: u8, rt: &mut impl FnMut(&mut B) -> u64) -> Result<(), Error> {
    let start = rt(b);
    let mut since = None;
    while rt(b).wrapping_sub(start) < ARBITRATE {
        let idle = rd(b, nasid, STATUS) & S_NOT_BUSY != 0 && IDLE_PATTERNS.contains(&(rd(b, nasid, DATA) & 0xff));
        match (idle, since) {
            (true, None) => since = Some(rt(b)),
            (true, Some(t)) if rt(b).wrapping_sub(t) >= HOLD => return Ok(()),
            (false, _) => since = None,
            _ => {}
        }
    }
    Err(Error::NoBus)
}

/// Waits for the pending bit to clear. An error bit ends the wait.
fn settle<B: Io>(b: &mut B, nasid: u8, rt: &mut impl FnMut(&mut B) -> u64) -> Result<u64, Error> {
    let start = rt(b);
    loop {
        let s = rd(b, nasid, STATUS);
        if s & S_ERRORS != 0 {
            return Err(Error::Bus);
        }
        if s & S_BUSY == 0 {
            return Ok(s);
        }
        if rt(b).wrapping_sub(start) >= WAIT {
            return Err(Error::Timeout);
        }
    }
}

/// One write-then-read transaction with the controller on node `nasid`: the text as a packet, then the reply, which is read and
/// dropped (IRIX parses it and only prints a warning on failure). `rt` reads the Hub's real-time counter.
pub fn command<B: Io>(b: &mut B, nasid: u8, text: &[u8], rt: &mut impl FnMut(&mut B) -> u64) -> Result<(), Error> {
    let mut pkt = [0u8; 64];
    let n = packet(text, &mut pkt)?;
    if rd(b, nasid, STATUS) & S_ERRORS != 0 {
        return Err(Error::Bus);
    }
    arbitrate(b, nasid, rt)?;
    wr(b, nasid, DATA, SLAVE << 1);
    wr(b, nasid, STATUS, START);
    let result = transfer(b, nasid, &pkt[..n], rt);
    wr(b, nasid, STATUS, STOP);
    result
}

fn transfer<B: Io>(b: &mut B, nasid: u8, pkt: &[u8], rt: &mut impl FnMut(&mut B) -> u64) -> Result<(), Error> {
    if settle(b, nasid, rt)? & S_NO_ACK != 0 {
        return Err(Error::Bus);
    }
    for &byte in pkt {
        wr(b, nasid, DATA, u64::from(byte));
        if settle(b, nasid, rt)? & S_NO_ACK != 0 {
            break;
        }
    }
    wr(b, nasid, STATUS, NEXT);
    wr(b, nasid, DATA, SLAVE << 1 | 1);
    if settle(b, nasid, rt)? & S_NO_ACK != 0 {
        return Err(Error::Bus);
    }
    // the reply's first byte is its length, which does not count itself or the check byte
    let mut want = REPLY_MAX;
    let mut got = 0;
    while got < want {
        settle(b, nasid, rt)?;
        if got + 2 == want {
            wr(b, nasid, STATUS, LAST_BYTE);
        }
        let byte = rd(b, nasid, DATA) as u8;
        if got == 0 {
            want = (usize::from(byte) + 2).min(REPLY_MAX);
        }
        got += 1;
    }
    wr(b, nasid, STATUS, NEXT);
    wr(b, nasid, DATA, 0xfe);
    settle(b, nasid, rt)?;
    Ok(())
}

/// IRIX's `sysctlr_power_off` for one module: the display text `PowerOff`, then `pwr d 1` (power down in one second). Both go
/// through the module's first node. Returns the first error.
pub fn power_off<B: Io>(b: &mut B, nasid: u8, rt: &mut impl FnMut(&mut B) -> u64) -> Result<(), Error> {
    command(b, nasid, b"dsp PowerOff", rt)?;
    command(b, nasid, b"pwr d 1", rt)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::vec::Vec;

    /// A controller as the kernel's routines see it: idle bus, the slave acknowledges, and a reply of one length byte of 0
    /// (the length does not count itself and the check byte).
    #[derive(Default)]
    struct Bus {
        /// (register offset, value) in order, as the CPU wrote them (byte-order rule undone).
        writes: Vec<(u64, u64)>,
        reading: bool,
        replied: usize,
        absent: bool,
    }

    impl Io for Bus {
        fn io_read(&mut self, pa: u64, bytes: u8) -> u64 {
            assert_eq!(bytes, 8);
            let v = match pa - window(0) {
                _ if self.absent => 0,
                STATUS => S_NOT_BUSY,
                DATA if self.reading => {
                    self.replied += 1;
                    0
                }
                DATA => 0xe8,
                _ => panic!("register {pa:#x}"),
            };
            v.swap_bytes()
        }
        fn io_write(&mut self, pa: u64, bytes: u8, v: u64) {
            assert_eq!(bytes, 8);
            let (reg, v) = (pa - window(0), v.swap_bytes());
            if reg == DATA && v & 1 == 1 && v != 0xff && self.writes.last() == Some(&(STATUS, NEXT)) {
                self.reading = true;
            }
            if (reg, v) == (STATUS, STOP) {
                self.reading = false;
            }
            self.writes.push((reg, v));
        }
        fn sync(&mut self) {}
    }

    fn clock() -> impl FnMut(&mut Bus) -> u64 {
        let mut t = 0;
        move |_| {
            t += 100;
            t
        }
    }

    #[test]
    fn a_packet_is_its_length_the_text_and_a_byte_that_zeroes_the_sum() {
        let mut out = [0u8; 64];
        let n = packet(b"pwr d 1", &mut out).unwrap();
        assert_eq!((n, out[0], &out[1..8]), (9, 7, &b"pwr d 1"[..]));
        assert_eq!(out[..n].iter().fold(0u8, |s, &b| s.wrapping_add(b)), 0);
    }

    #[test]
    fn one_command_writes_the_address_the_packet_then_reads_the_reply_and_stops() {
        let mut bus = Bus::default();
        command(&mut bus, 0, b"pwr d 1", &mut clock()).unwrap();
        let mut pkt = [0u8; 64];
        let n = packet(b"pwr d 1", &mut pkt).unwrap();
        let mut want = std::vec![(DATA, 0x10), (STATUS, START)];
        want.extend(pkt[..n].iter().map(|&b| (DATA, u64::from(b))));
        want.extend([(STATUS, NEXT), (DATA, 0x11)]);
        // a reply of length 0 is two bytes
        want.extend([(STATUS, NEXT), (DATA, 0xfe), (STATUS, STOP)]);
        assert_eq!(bus.writes, want);
        assert_eq!(bus.replied, 2);
    }

    #[test]
    fn power_off_shows_the_text_then_powers_down_in_one_second() {
        let mut bus = Bus::default();
        power_off(&mut bus, 0, &mut clock()).unwrap();
        let mut texts: Vec<Vec<u8>> = Vec::new();
        let mut at = 0;
        while let Some(i) = bus.writes[at..].iter().position(|w| *w == (STATUS, START)) {
            let pkt: Vec<u8> = bus.writes[at + i + 1..].iter().take_while(|w| **w != (STATUS, NEXT)).map(|w| w.1 as u8).collect();
            texts.push(pkt[1..=pkt[0] as usize].to_vec());
            at += i + 1;
        }
        assert_eq!(texts, [b"dsp PowerOff".to_vec(), b"pwr d 1".to_vec()]);
    }

    #[test]
    fn a_missing_controller_ends_the_attempt_without_a_write() {
        let mut bus = Bus { absent: true, ..Bus::default() };
        assert_eq!(power_off(&mut bus, 0, &mut clock()), Err(Error::NoBus));
        assert!(bus.writes.is_empty());
    }

    #[test]
    fn the_node_alias_carries_the_node_number() {
        assert_eq!(window(2), (2 << 32) | 0x01a2_0000);
    }
}
