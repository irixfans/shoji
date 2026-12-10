//! The station address, read from the IOC3's one-wire ID part the way the PROM's `eaddr` is (chips `platforms/ip30/prom-environment.md`:
//! "the PROM reads the Ethernet address from the IOC3's serial ID part"). Register layout, slot timings and page layout: Launcher
//! `docs/datasheets/ioc3.md` (MicroLAN control, "The Ethernet-address NIC's read protocol"), agreed by OpenBSD `owmac` and Linux
//! `w1`/`ioc3eth` and, for the leading CRC-8 `0x8d`, by IRIX's own reader.
use mmio::Io;

const MICROLAN: u64 = 0x30;
const GPCR_S: u64 = 0x34;
/// Control set bit 21 routes the MicroLAN engine to its pin; nothing on the bus answers before it is set.
const NIC_ENABLE: u32 = 1 << 21;
const DONE: u32 = 1 << 1;
const LINE: u32 = 1;
/// Bounded so a chip that never completes a slot cannot hang the call; the longest slot is under 600 us.
const POLL_LIMIT: u32 = 100_000;

const SKIP_ROM: u8 = 0xcc;
const READ_MEMORY: u8 = 0xf0;
const PAGE_MARKER: u8 = 0x0a;
/// A CRC-16 run over the page's thirteen bytes, its stored inverted check included, ends on this.
const CRC16_RESIDUE: u16 = 0xb001;
const PAGE_BYTES: usize = 13;
/// The PROM tries the part twice before it reports a failure.
const TRIES: u32 = 2;

#[derive(Debug, PartialEq, Eq, Clone, Copy)]
pub enum Error {
    /// The bus stayed high after a reset: no part answered, or the engine is not routed to its pin.
    NoPart,
    /// A slot never completed.
    Timeout,
    /// The part's CRC-8 after the command, or the page's CRC-16, did not check.
    BadCrc,
    /// The page does not start with the marker byte both guests require.
    BadPage,
}

/// The Dallas CRC-8 (x^8+x^5+x^4+1), reflected, from zero.
fn crc8(data: &[u8]) -> u8 {
    data.iter().fold(0, |mut c, &b| {
        for k in 0..8 {
            let fb = (c ^ (b >> k)) & 1 != 0;
            c >>= 1;
            if fb {
                c ^= 0x8c;
            }
        }
        c
    })
}

/// The reflected CRC-16 (0xa001) from zero, as Linux's `crc16` with `CRC16_INIT`.
fn crc16(data: &[u8]) -> u16 {
    data.iter().fold(0, |mut c, &b| {
        c ^= b as u16;
        for _ in 0..8 {
            c = if c & 1 != 0 { (c >> 1) ^ 0xa001 } else { c >> 1 };
        }
        c
    })
}

struct Wire<'a, B, S> {
    b: &'a mut B,
    bar0: u64,
    stall: &'a mut S,
}

impl<B: Io, S: FnMut(u32)> Wire<'_, B, S> {
    /// One timed slot: the bus is held low for `pulse` us and the slot lasts `sample` us more. The line level at the end of the
    /// slot comes back.
    fn slot(&mut self, pulse: u32, sample: u32) -> Result<bool, Error> {
        self.b.write32(self.bar0 + MICROLAN, (pulse << 10) | (sample << 2));
        for _ in 0..POLL_LIMIT {
            let v = self.b.read32(self.bar0 + MICROLAN);
            if v & DONE != 0 {
                return Ok(v & LINE != 0);
            }
        }
        Err(Error::Timeout)
    }

    /// Reset and presence detect: a part answers by pulling the line low.
    fn reset(&mut self) -> Result<(), Error> {
        let high = self.slot(520, 65)?;
        (self.stall)(500);
        if high { Err(Error::NoPart) } else { Ok(()) }
    }

    fn write_byte(&mut self, byte: u8) -> Result<(), Error> {
        for k in 0..8 {
            if byte >> k & 1 != 0 { self.slot(6, 110)? } else { self.slot(80, 30)? };
        }
        Ok(())
    }

    fn read_byte(&mut self) -> Result<u8, Error> {
        let mut v = 0;
        for k in 0..8 {
            let bit = self.slot(6, 13)?;
            (self.stall)(100);
            v |= (bit as u8) << k;
        }
        Ok(v)
    }

    fn try_read(&mut self) -> Result<[u8; 6], Error> {
        self.reset()?;
        let cmd = [READ_MEMORY, 0, 0];
        self.write_byte(SKIP_ROM)?;
        for b in cmd {
            self.write_byte(b)?;
        }
        if self.read_byte()? != crc8(&cmd) {
            return Err(Error::BadCrc);
        }
        let mut page = [0u8; PAGE_BYTES];
        for p in &mut page {
            *p = self.read_byte()?;
        }
        // Ends the read; a part that does not answer here is still not a reason to drop the page it already sent.
        let _ = self.reset();
        if page[0] != PAGE_MARKER {
            return Err(Error::BadPage);
        }
        if crc16(&page) != CRC16_RESIDUE {
            return Err(Error::BadCrc);
        }
        // Bytes 5 to 10, reversed: byte 10 is the first octet.
        Ok(core::array::from_fn(|i| page[10 - i]))
    }
}

/// The six station address bytes in the order a guest shows them. `stall` waits for the given microseconds.
pub fn read_eaddr<B: Io>(b: &mut B, bar0: u64, stall: &mut impl FnMut(u32)) -> Result<[u8; 6], Error> {
    b.write32(bar0 + GPCR_S, NIC_ENABLE);
    let mut w = Wire { b, bar0, stall };
    let mut r = Err(Error::NoPart);
    for _ in 0..TRIES {
        r = w.try_read();
        if r.is_ok() {
            break;
        }
    }
    r
}

/// `xx:xx:xx:xx:xx:xx`, lower case, as the `eaddr` variable reads on SGI firmware.
pub fn format(mac: &[u8; 6]) -> [u8; 17] {
    let mut s = [b':'; 17];
    for (i, &m) in mac.iter().enumerate() {
        s[3 * i] = char::from_digit((m >> 4) as u32, 16).unwrap() as u8;
        s[3 * i + 1] = char::from_digit((m & 15) as u32, 16).unwrap() as u8;
    }
    s
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use std::{vec, vec::Vec};

    const BAR0: u64 = 0x1f60_0000;
    const MAC: [u8; 6] = [0x08, 0x00, 0x69, 0x0e, 0x9a, 0x12];

    /// A part with the page layout the datasheet gives, behind the MicroLAN engine. It decodes the waveform (a short low is a one
    /// or a read, a long one a zero) and follows the command sequence, so a wrong byte or order fails the read.
    pub(crate) struct Part {
        enabled: bool,
        pub present: bool,
        page: [u8; 32],
        /// Reads of the control register that report the slot unfinished before it completes.
        slow: u32,
        pending: u32,
        out_bit: bool,
        state: State,
        bits: Vec<bool>,
        cmd: Vec<u8>,
        tx: Vec<u8>,
        pos: usize,
        resets: u32,
        stalled: u32,
        control_writes: Vec<u32>,
    }

    #[derive(PartialEq, Debug)]
    enum State {
        Idle,
        Command,
        Sending,
    }

    pub(crate) fn page_for(mac: [u8; 6]) -> [u8; 32] {
        let mut p = [0u8; 32];
        p[0] = PAGE_MARKER;
        for i in 0..6 {
            p[10 - i] = mac[i];
        }
        let c = !crc16(&p[..11]);
        p[11] = c as u8;
        p[12] = (c >> 8) as u8;
        p
    }

    impl Part {
        pub fn new(page: [u8; 32]) -> Self {
            Part {
                enabled: false,
                present: true,
                page,
                slow: 0,
                pending: 0,
                out_bit: true,
                state: State::Idle,
                bits: Vec::new(),
                cmd: Vec::new(),
                tx: Vec::new(),
                pos: 0,
                resets: 0,
                stalled: 0,
                control_writes: Vec::new(),
            }
        }

        fn run_slot(&mut self, pulse: u32) {
            self.control_writes.push(pulse);
            if pulse >= 480 {
                self.resets += 1;
                self.state = State::Command;
                self.bits.clear();
                self.cmd.clear();
                self.tx.clear();
                self.pos = 0;
                self.out_bit = !(self.enabled && self.present);
                return;
            }
            if self.state == State::Idle || !self.enabled {
                self.out_bit = true;
                return;
            }
            if self.state == State::Sending {
                // every slot after the command is a read
                assert!(pulse < 15, "a read slot is a short pulse");
                let byte = self.tx[self.pos / 8];
                self.out_bit = byte >> (self.pos % 8) & 1 != 0;
                self.pos += 1;
                return;
            }
            self.bits.push(pulse < 15);
            self.out_bit = true;
            if self.bits.len() == 8 {
                let b = (0..8).fold(0u8, |v, k| v | (self.bits[k] as u8) << k);
                self.bits.clear();
                self.cmd.push(b);
                match self.cmd.as_slice() {
                    [c] => assert_eq!(*c, SKIP_ROM),
                    [_, c] => assert_eq!(*c, READ_MEMORY),
                    [_, _, a, b] => {
                        let addr = (*a as usize) | (*b as usize) << 8;
                        let mut t = vec![crc8(&self.cmd[1..])];
                        t.extend_from_slice(&self.page[addr..]);
                        self.tx = t;
                        self.state = State::Sending;
                    }
                    _ => {}
                }
            }
        }
    }

    impl Io for Part {
        fn io_read(&mut self, pa: u64, bytes: u8) -> u64 {
            assert_eq!((pa, bytes), (BAR0 + MICROLAN, 4));
            if self.pending > 0 {
                self.pending -= 1;
                return 0;
            }
            (DONE | self.out_bit as u32) as u64
        }
        fn io_write(&mut self, pa: u64, bytes: u8, v: u64) {
            assert_eq!(bytes, 4);
            let v = v as u32;
            if pa == BAR0 + GPCR_S {
                assert_eq!(v, 1 << 21, "only the MicroLAN route is set");
                self.enabled = true;
                return;
            }
            assert_eq!(pa, BAR0 + MICROLAN);
            self.run_slot(v >> 10);
            self.pending = self.slow;
        }
        fn sync(&mut self) {}
    }

    fn read(p: &mut Part) -> Result<[u8; 6], Error> {
        let mut st = 0;
        let r = read_eaddr(p, BAR0, &mut |us| st += us);
        p.stalled = st;
        r
    }

    #[test]
    fn the_part_gives_the_reversed_address_bytes() {
        let mut p = Part::new(page_for(MAC));
        assert_eq!(read(&mut p), Ok(MAC));
    }

    #[test]
    fn the_crc8_of_the_read_memory_command_is_the_value_irix_requires() {
        assert_eq!(crc8(&[0xf0, 0, 0]), 0x8d);
    }

    #[test]
    fn the_stored_crc16_leaves_the_residue_guests_check() {
        let p = page_for(MAC);
        assert_eq!(crc16(&p[..13]), CRC16_RESIDUE);
    }

    #[test]
    fn the_bus_is_reset_before_the_read_and_after_it() {
        let mut p = Part::new(page_for(MAC));
        read(&mut p).unwrap();
        assert_eq!(p.resets, 2);
        assert_eq!(p.control_writes[0], 520);
        assert!(p.stalled >= 500 + 8 * 14 * 100, "reset recovery and a pause after each read slot: {}", p.stalled);
    }

    #[test]
    fn a_slot_that_finishes_late_is_waited_for() {
        let mut p = Part::new(page_for(MAC));
        p.slow = 600;
        assert_eq!(read(&mut p), Ok(MAC));
    }

    #[test]
    fn a_silent_bus_is_no_part_and_is_not_read() {
        let mut p = Part::new(page_for(MAC));
        p.present = false;
        assert_eq!(read(&mut p), Err(Error::NoPart));
        assert_eq!(p.resets, 2, "one reset per try and no commands");
        assert_eq!(p.control_writes.len(), 2);
    }

    #[test]
    fn a_slot_that_never_finishes_times_out() {
        let mut p = Part::new(page_for(MAC));
        p.slow = u32::MAX;
        assert_eq!(read(&mut p), Err(Error::Timeout));
    }

    #[test]
    fn a_page_whose_crc16_fails_is_refused_after_two_tries() {
        let mut page = page_for(MAC);
        page[7] ^= 1;
        let mut p = Part::new(page);
        assert_eq!(read(&mut p), Err(Error::BadCrc));
    }

    #[test]
    fn a_page_without_the_marker_is_refused() {
        let mut page = page_for(MAC);
        page[0] = 0;
        let c = !crc16(&page[..11]);
        page[11] = c as u8;
        page[12] = (c >> 8) as u8;
        let mut p = Part::new(page);
        assert_eq!(read(&mut p), Err(Error::BadPage));
    }

    #[test]
    fn the_address_is_written_as_lower_case_hex_with_colons() {
        assert_eq!(&format(&MAC), b"08:00:69:0e:9a:12");
        assert_eq!(&format(&[0xab, 0xcd, 0xef, 0, 1, 0xff]), b"ab:cd:ef:00:01:ff");
    }
}
