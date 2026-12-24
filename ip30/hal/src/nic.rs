//! The station address, read from the IOC3's one-wire ID part the way the PROM's `eaddr` is (chips `platforms/ip30/prom-environment.md`:
//! a Search ROM walk, then Read Memory on the part left selected; never Skip ROM, which the three parts on an Octane's IOC3 bus would all answer).
//! Register layout, slot timings and page layout: unpublished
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

const SEARCH_ROM: u8 = 0xf0;
const MATCH_ROM: u8 = 0x55;
const READ_MEMORY: u8 = 0xf0;
/// Family bytes the PROM's walk accepts (chips `prom-environment.md`, decoded from its compare chain); the kernel's reader takes only 0x91.
const FAMILIES: [u8; 8] = [0x04, 0x06, 0x08, 0x09, 0x0a, 0x0c, 0x89, 0x91];
/// An IOC3 bus holds three parts (the Ethernet address, the frontplane and the power supply); the walk stops after this many.
const MAX_PARTS: usize = 8;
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
    /// The part's CRC-8 after the command, a ROM id's CRC-8 or the page's CRC-16 did not check.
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

    fn write_bit(&mut self, one: bool) -> Result<(), Error> {
        if one { self.slot(6, 110)? } else { self.slot(80, 30)? };
        Ok(())
    }

    fn read_bit(&mut self) -> Result<bool, Error> {
        let bit = self.slot(6, 13)?;
        (self.stall)(100);
        Ok(bit)
    }

    /// The next ROM id of a Search ROM pass (Maxim AN187's walk): the bus is reset, each of the 64 bits is read with its complement and the
    /// side to follow at a collision is written back. `None` when no part answers the bits.
    fn search_next(&mut self, st: &mut Search) -> Result<Option<[u8; 8]>, Error> {
        self.reset()?;
        self.write_byte(SEARCH_ROM)?;
        let mut rom = [0u8; 8];
        let mut last_zero = 0;
        for n in 1..=64u8 {
            let (id, cmp) = (self.read_bit()?, self.read_bit()?);
            if id && cmp {
                return Ok(None);
            }
            let at = (n as usize - 1) / 8;
            let mask = 1 << ((n - 1) % 8);
            let dir = if id != cmp {
                id
            } else {
                let d = if n < st.last_discrepancy { st.rom[at] & mask != 0 } else { n == st.last_discrepancy };
                if !d {
                    last_zero = n;
                }
                d
            };
            if dir {
                rom[at] |= mask;
            }
            self.write_bit(dir)?;
        }
        st.last_discrepancy = last_zero;
        st.rom = rom;
        st.done = last_zero == 0;
        if crc8(&rom) != 0 {
            return Err(Error::BadCrc);
        }
        Ok(Some(rom))
    }

    /// The station address page of the part with ROM id `rom`: Match ROM selects it alone, then Read Memory from address 0.
    fn read_page(&mut self, rom: [u8; 8]) -> Result<[u8; 6], Error> {
        self.reset()?;
        self.write_byte(MATCH_ROM)?;
        for b in rom {
            self.write_byte(b)?;
        }
        let cmd = [READ_MEMORY, 0, 0];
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

    /// Walks the bus and returns the first accepted-family part whose page holds a station address.
    fn try_read(&mut self) -> Result<[u8; 6], Error> {
        let mut st = Search { rom: [0; 8], last_discrepancy: 0, done: false };
        let mut why = Error::NoPart;
        for _ in 0..MAX_PARTS {
            let Some(rom) = self.search_next(&mut st)? else { break };
            if FAMILIES.contains(&rom[0]) {
                match self.read_page(rom) {
                    Ok(mac) => return Ok(mac),
                    Err(e) => why = e,
                }
            }
            if st.done {
                break;
            }
        }
        Err(why)
    }
}

/// Where a Search ROM walk stands between two parts.
struct Search {
    rom: [u8; 8],
    last_discrepancy: u8,
    done: bool,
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

    /// One responder: its ROM id and 32-byte memory.
    #[derive(Clone)]
    pub(crate) struct Dev {
        pub rom: [u8; 8],
        pub page: [u8; 32],
        active: bool,
    }

    /// A ROM id with the family byte, a serial and the CRC-8 the part carries.
    pub(crate) fn rom(family: u8, serial: u8) -> [u8; 8] {
        let mut r = [family, serial, 0xa5, 0, 0, 0, 0x11, 0];
        r[7] = crc8(&r[..7]);
        r
    }

    impl Dev {
        pub fn new(rom: [u8; 8], page: [u8; 32]) -> Dev {
            Dev { rom, page, active: true }
        }

        fn rom_bit(&self, n: usize) -> bool {
            self.rom[n / 8] >> (n % 8) & 1 != 0
        }
    }

    #[derive(PartialEq, Debug, Clone)]
    enum Mode {
        Idle,
        RomCommand(Vec<bool>),
        /// Search ROM: bit number and phase (0 id bit, 1 its complement, 2 the master's choice).
        Search(usize, u8),
        Match(usize),
        MemCommand(Vec<bool>),
        Sending(usize),
    }

    /// The bus behind the MicroLAN engine, shared by every responder: it decodes the waveform (a short low is a one or a read, a long
    /// one a zero), answers each read slot with the wired-AND of the parts still selected, and follows the ROM and memory command
    /// sequences, so a wrong byte or order fails the read. Skip ROM is refused outright: three parts would answer together.
    pub(crate) struct Part {
        enabled: bool,
        pub present: bool,
        pub devs: Vec<Dev>,
        /// Reads of the control register that report the slot unfinished before it completes.
        slow: u32,
        pending: u32,
        out_bit: bool,
        mode: Mode,
        cmd: Vec<u8>,
        tx: Vec<Vec<u8>>,
        resets: u32,
        stalled: u32,
        control_writes: Vec<u32>,
        /// The ROM ids Match ROM selected, in order.
        pub matched: Vec<[u8; 8]>,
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

    fn bits_to_byte(b: &[bool]) -> u8 {
        (0..8).fold(0u8, |v, k| v | (b[k] as u8) << k)
    }

    impl Part {
        /// A bus with the Ethernet-address part alone on it.
        pub fn new(page: [u8; 32]) -> Self {
            Part::with(vec![Dev::new(rom(0x91, 1), page)])
        }

        pub fn with(devs: Vec<Dev>) -> Self {
            Part {
                enabled: false,
                present: true,
                devs,
                slow: 0,
                pending: 0,
                out_bit: true,
                mode: Mode::Idle,
                cmd: Vec::new(),
                tx: Vec::new(),
                resets: 0,
                stalled: 0,
                control_writes: Vec::new(),
                matched: Vec::new(),
            }
        }

        fn and_of(&self, f: impl Fn(&Dev) -> bool) -> bool {
            self.devs.iter().filter(|d| d.active).all(f)
        }

        fn run_slot(&mut self, pulse: u32) {
            self.control_writes.push(pulse);
            if pulse >= 480 {
                self.resets += 1;
                for d in &mut self.devs {
                    d.active = true;
                }
                self.mode = Mode::RomCommand(Vec::new());
                self.cmd.clear();
                self.out_bit = !(self.enabled && self.present && !self.devs.is_empty());
                return;
            }
            self.out_bit = true;
            if !self.enabled || !self.present {
                return;
            }
            let one = pulse < 15;
            match self.mode.clone() {
                Mode::Idle => {}
                Mode::RomCommand(mut bits) => {
                    bits.push(one);
                    if bits.len() < 8 {
                        self.mode = Mode::RomCommand(bits);
                        return;
                    }
                    self.mode = match bits_to_byte(&bits) {
                        SEARCH_ROM => Mode::Search(0, 0),
                        MATCH_ROM => Mode::Match(0),
                        c => panic!("ROM command {c:#x}: Skip ROM would be answered by every part, and nothing else is used"),
                    };
                    self.cmd.clear();
                }
                Mode::Search(n, phase) => match phase {
                    0 => {
                        self.out_bit = self.and_of(|d| d.rom_bit(n));
                        self.mode = Mode::Search(n, 1);
                    }
                    1 => {
                        self.out_bit = self.and_of(|d| !d.rom_bit(n));
                        self.mode = Mode::Search(n, 2);
                    }
                    _ => {
                        for d in &mut self.devs {
                            d.active &= d.rom_bit(n) == one;
                        }
                        self.mode = if n == 63 { Mode::Idle } else { Mode::Search(n + 1, 0) };
                    }
                },
                Mode::Match(n) => {
                    for d in &mut self.devs {
                        d.active &= d.rom_bit(n) == one;
                    }
                    if n == 63 {
                        self.matched.extend(self.devs.iter().filter(|d| d.active).map(|d| d.rom));
                        self.mode = Mode::MemCommand(Vec::new());
                    } else {
                        self.mode = Mode::Match(n + 1);
                    }
                }
                Mode::MemCommand(mut bits) => {
                    bits.push(one);
                    if bits.len() % 8 != 0 {
                        self.mode = Mode::MemCommand(bits);
                        return;
                    }
                    self.cmd.push(bits_to_byte(&bits[bits.len() - 8..]));
                    if self.cmd.len() == 1 {
                        assert_eq!(self.cmd[0], READ_MEMORY);
                    }
                    if self.cmd.len() < 3 {
                        self.mode = Mode::MemCommand(bits);
                        return;
                    }
                    let addr = self.cmd[1] as usize | (self.cmd[2] as usize) << 8;
                    let crc = crc8(&self.cmd);
                    self.tx = self
                        .devs
                        .iter()
                        .filter(|d| d.active)
                        .map(|d| {
                            let mut t = vec![crc];
                            t.extend_from_slice(&d.page[addr..]);
                            t
                        })
                        .collect();
                    self.mode = Mode::Sending(0);
                }
                Mode::Sending(pos) => {
                    // every slot after the command is a read
                    assert!(one, "a read slot is a short pulse");
                    self.out_bit = self.tx.iter().all(|t| t[pos / 8] >> (pos % 8) & 1 != 0);
                    self.mode = Mode::Sending(pos + 1);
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

    /// Frontplane and power-supply records: parts whose memory is not a station address page. Search ROM takes the low ROM bit first, so
    /// family 0x04 sorts before the Ethernet part (0x91) and family 0x09 after it.
    fn board(family: u8, serial: u8, fill: u8) -> Dev {
        Dev::new(rom(family, serial), [fill; 32])
    }

    #[test]
    fn the_part_gives_the_reversed_address_bytes() {
        let mut p = Part::new(page_for(MAC));
        assert_eq!(read(&mut p), Ok(MAC));
        assert_eq!(p.matched, [rom(0x91, 1)], "the part is selected by its ROM id");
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
    fn the_address_part_is_found_among_the_three_on_an_octanes_bus_wherever_it_sorts() {
        let nic = |serial| Dev::new(rom(0x91, serial), page_for(MAC));
        for devs in [
            vec![nic(1), board(0x09, 2, 0x55), board(0x09, 3, 0xaa)],
            vec![board(0x04, 1, 0x55), nic(2), board(0x09, 3, 0xaa)],
            vec![board(0x04, 1, 0x55), board(0x04, 2, 0xaa), nic(3)],
        ] {
            let mut p = Part::with(devs);
            assert_eq!(read(&mut p), Ok(MAC));
        }
    }

    #[test]
    fn the_walk_visits_every_part_once_in_rom_order() {
        let mut p = Part::with(vec![board(0x09, 3, 0), Dev::new(rom(0x91, 1), page_for(MAC)), board(0x04, 2, 0)]);
        p.enabled = true;
        let mut w = Wire { b: &mut p, bar0: BAR0, stall: &mut |_| {} };
        let mut st = Search { rom: [0; 8], last_discrepancy: 0, done: false };
        let mut seen = Vec::new();
        while !st.done {
            seen.push(w.search_next(&mut st).unwrap().unwrap());
        }
        assert_eq!(seen, [rom(0x04, 2), rom(0x91, 1), rom(0x09, 3)]);
    }

    #[test]
    fn a_part_that_holds_no_station_address_is_skipped_and_the_walk_goes_on() {
        let mut p = Part::with(vec![board(0x04, 1, 0x77), Dev::new(rom(0x91, 4), page_for(MAC))]);
        assert_eq!(read(&mut p), Ok(MAC));
        assert_eq!(p.matched, [rom(0x04, 1), rom(0x91, 4)], "the board record is read, found wanting, and the address part follows");
    }

    #[test]
    fn a_family_the_prom_does_not_accept_is_never_selected() {
        let mut p = Part::with(vec![Dev::new(rom(0x01, 1), page_for(MAC))]);
        assert_eq!(read(&mut p), Err(Error::NoPart));
        assert!(p.matched.is_empty());
        let mut p = Part::with(vec![Dev::new(rom(0x01, 1), page_for([1; 6])), Dev::new(rom(0x91, 2), page_for(MAC))]);
        assert_eq!(read(&mut p), Ok(MAC));
    }

    #[test]
    fn a_rom_id_whose_crc8_fails_is_refused() {
        let mut bad = rom(0x91, 1);
        bad[7] ^= 1;
        let mut p = Part::with(vec![Dev::new(bad, page_for(MAC))]);
        assert_eq!(read(&mut p), Err(Error::BadCrc));
        assert!(p.matched.is_empty());
    }

    #[test]
    fn the_bus_is_reset_before_each_command_and_after_the_read() {
        let mut p = Part::new(page_for(MAC));
        read(&mut p).unwrap();
        // one search (which finds the part and ends), one reset for Match ROM and one to end the read
        assert_eq!(p.resets, 3);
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
        assert_eq!(p.matched.len(), 2);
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
