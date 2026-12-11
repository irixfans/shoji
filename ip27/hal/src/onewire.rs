//! The station address, from a one-wire memory part on the IOC3's one-wire port. A family `0x91` part (UniqueWare) is read as IRIX
//! reads it: Read Memory at address 0, 14 bytes, `0x8d 0x0a` first, CRC-16 residue `0xb001` over bytes 1 to 13, the address in
//! bytes 11 down to 6 (kudzu `formats/nic_record`, `nic_eaddr`; observed on the Origin 200, inferred on the Origin 2000). The first
//! add-only part (family `0x09`) whose page 0 starts `0x0a` holds it in bytes 10 down to 5: that is the model's part.
use mmio::Io;

/// IOC3 one-wire control: `(pulse << 10) | (sample << 2)` in microseconds starts a slot; bit 1 is done, bit 0 the sampled line.
const MCR: u64 = 0x30;
/// GPIO control set. Bit 21 routes the one-wire engine to its pin; nothing works on the bus before it is set.
const GPCR_S: u64 = 0x34;
const NIC_ENABLE: u32 = 1 << 21;
const MCR_DONE: u32 = 2;
const MCR_LINE: u32 = 1;
/// A part that never finishes a slot must not hang the HAL.
const POLL_LIMIT: u32 = 100_000;

/// UniqueWare: the custom bit on the DS2501 class's family code. Its Read Memory has no echoed command CRC.
const FAMILY_UNIQUEWARE: u8 = 0x91;
/// What IRIX's reader looks for in a record: its first two bytes, its length and the CRC-16 residue of bytes 1 to 13.
const RECORD_BYTES: usize = 14;
const RECORD_MARK: [u8; 2] = [0x8d, 0x0a];
const RECORD_RESIDUE: u16 = 0xb001;
const MATCH_ROM: u8 = 0x55;
const SEARCH_ROM: u8 = 0xf0;
const READ_MEMORY: u8 = 0xf0;
const READ_STATUS: u8 = 0xaa;
/// DS1982 and DS2502 share it.
const FAMILY_ADD_ONLY: u8 = 0x09;
const PAGES: usize = 4;
const PAGE_BYTES: u16 = 32;
/// Page 0 byte 0 of a part that holds an address; the six address bytes are 10 down to 5.
const ADDRESS_MARK: u8 = 0x0a;
/// ROMs one search keeps. The IOC3's bus carries a handful at most.
const MAX_PARTS: usize = 8;

/// CRC-8 of the one-wire parts: x^8 + x^5 + x^4 + 1, bits least significant first, zero start.
pub fn crc8(data: &[u8]) -> u8 {
    let mut crc = 0u8;
    for &byte in data {
        crc ^= byte;
        for _ in 0..8 {
            crc = if crc & 1 != 0 { (crc >> 1) ^ 0x8c } else { crc >> 1 };
        }
    }
    crc
}

/// The reflected CRC-16 (polynomial `0xa001`, zero start) that one-wire memory records end with.
pub fn crc16(data: &[u8]) -> u16 {
    let mut crc = 0u16;
    for &byte in data {
        crc ^= byte as u16;
        for _ in 0..8 {
            crc = if crc & 1 != 0 { (crc >> 1) ^ 0xa001 } else { crc >> 1 };
        }
    }
    crc
}

/// The master on the IOC3 at `bar0`. `delay` waits microseconds.
struct Bus<'a, B: Io> {
    b: &'a mut B,
    bar0: u64,
    delay: &'a mut dyn FnMut(u32),
}

impl<B: Io> Bus<'_, B> {
    /// One slot: pulse the line low for `pulse` us, sample it at `sample` us, then wait `wait` us. The sampled line, or `None`
    /// when the engine never says done.
    fn slot(&mut self, pulse: u32, sample: u32, wait: u32) -> Option<bool> {
        self.b.write32(self.bar0 + MCR, pulse << 10 | sample << 2);
        for _ in 0..POLL_LIMIT {
            let v = self.b.read32(self.bar0 + MCR);
            if v & MCR_DONE != 0 {
                (self.delay)(wait);
                return Some(v & MCR_LINE != 0);
            }
        }
        None
    }

    /// True when a part answered with a presence pulse (the line held low).
    fn reset(&mut self) -> Option<bool> {
        Some(!self.slot(520, 65, 500)?)
    }

    fn write_bit(&mut self, bit: bool) -> Option<()> {
        let (pulse, sample) = if bit { (6, 110) } else { (80, 30) };
        self.slot(pulse, sample, 0).map(drop)
    }

    fn read_bit(&mut self) -> Option<bool> {
        self.slot(6, 13, 100)
    }

    fn write_byte(&mut self, v: u8) -> Option<()> {
        (0..8).try_for_each(|i| self.write_bit(v >> i & 1 != 0))
    }

    fn read_byte(&mut self) -> Option<u8> {
        let mut v = 0;
        for i in 0..8 {
            v |= (self.read_bit()? as u8) << i;
        }
        Some(v)
    }

    /// One Search ROM step: the bit and its complement are read, then `dir` is sent where the parts disagree. 0 is a
    /// disagreement, 1 a bit of 0, 2 a bit of 1, 3 no part left.
    fn triplet(&mut self, dir: bool) -> Option<u8> {
        let rv = (self.read_bit()? as u8) << 1 | self.read_bit()? as u8;
        self.write_bit(match rv {
            0 => dir,
            1 => false,
            _ => true,
        })?;
        Some(rv)
    }

    /// The ROMs on the bus with a good CRC. `None` is a bus that failed part way.
    fn search(&mut self, roms: &mut [u64; MAX_PARTS]) -> Option<usize> {
        let (mut count, mut last, mut lastd) = (0, 0u64, -1i32);
        while count < MAX_PARTS {
            if !self.reset()? {
                break;
            }
            self.write_byte(SEARCH_ROM)?;
            let (mut rom, mut fork) = (0u64, -1i32);
            for i in 0..64i32 {
                // follow the last path to where it chose 0, take 1 there, then 0 below
                let dir = if i == lastd { true } else if i > lastd { false } else { last >> i & 1 != 0 };
                let bit = match self.triplet(dir)? {
                    0 => {
                        if i != lastd && !dir {
                            fork = i;
                        }
                        dir
                    }
                    1 => false,
                    2 => true,
                    _ => return None,
                };
                rom |= (bit as u64) << i;
            }
            (last, lastd) = (rom, fork);
            if rom != 0 && crc8(&rom.to_le_bytes()[..7]) == rom.to_le_bytes()[7] {
                roms[count] = rom;
                count += 1;
            }
            if fork < 0 {
                break;
            }
        }
        Some(count)
    }

    /// Resets the bus and selects `rom`.
    fn select(&mut self, rom: u64) -> Option<()> {
        if !self.reset()? {
            return None;
        }
        self.write_byte(MATCH_ROM)?;
        rom.to_le_bytes().into_iter().try_for_each(|byte| self.write_byte(byte))
    }

    /// Selects `rom`, sends a memory command with its address and checks the CRC the part echoes. The data follows.
    fn command(&mut self, rom: u64, cmd: u8, addr: u16) -> Option<()> {
        self.select(rom)?;
        let head = [cmd, addr as u8, (addr >> 8) as u8];
        for byte in head {
            self.write_byte(byte)?;
        }
        (self.read_byte()? == crc8(&head)).then_some(())
    }

    /// The address a part holds, following the redirection its status memory gives page 0 (byte 1, `0xff` if none).
    fn station_address(&mut self, rom: u64) -> Option<[u8; 6]> {
        let mut redir = [0u8; PAGES];
        self.command(rom, READ_STATUS, 1)?;
        for r in &mut redir {
            *r = self.read_byte()?;
        }
        let page = redirect(&redir, 0)?;
        self.command(rom, READ_MEMORY, page as u16 * PAGE_BYTES)?;
        let mut data = [0u8; 11];
        for d in &mut data {
            *d = self.read_byte()?;
        }
        (data[0] == ADDRESS_MARK).then(|| [data[10], data[9], data[8], data[7], data[6], data[5]])
    }
}

impl<B: Io> Bus<'_, B> {
    /// The address a UniqueWare part holds: Read Memory at address 0 and 14 bytes straight after (no command CRC), the way IRIX's
    /// `nic_eaddr` reads it. The record's address is bytes 11 down to 6.
    fn station_address_record(&mut self, rom: u64) -> Option<[u8; 6]> {
        self.select(rom)?;
        for byte in [READ_MEMORY, 0, 0] {
            self.write_byte(byte)?;
        }
        let mut rec = [0u8; RECORD_BYTES];
        for r in &mut rec {
            *r = self.read_byte()?;
        }
        (rec[..2] == RECORD_MARK && crc16(&rec[1..]) == RECORD_RESIDUE).then(|| [rec[11], rec[10], rec[9], rec[8], rec[7], rec[6]])
    }
}

/// Where page `page`'s data lives: a redirection byte other than `0xff` names the page by its complement. A loop or a page
/// out of range is `None`.
fn redirect(redir: &[u8; PAGES], mut page: usize) -> Option<usize> {
    let mut hops = 0;
    while redir[page] != 0xff {
        hops += 1;
        page = (!redir[page]) as usize;
        if hops >= PAGES || page >= PAGES {
            return None;
        }
    }
    Some(page)
}

/// What one probe of the bus found, kept so the slow bus is read once.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Station {
    Unprobed,
    Absent,
    Found([u8; 6]),
}

impl Station {
    pub const fn new() -> Self {
        Station::Unprobed
    }

    /// The station address, probing the IOC3 at `bar0` the first time. `delay` waits microseconds.
    pub fn get<B: Io>(&mut self, b: &mut B, bar0: u64, delay: &mut dyn FnMut(u32)) -> Option<[u8; 6]> {
        if *self == Station::Unprobed {
            *self = probe(b, bar0, delay).map_or(Station::Absent, Station::Found);
        }
        match *self {
            Station::Found(a) => Some(a),
            _ => None,
        }
    }
}

fn probe<B: Io>(b: &mut B, bar0: u64, delay: &mut dyn FnMut(u32)) -> Option<[u8; 6]> {
    b.write32(bar0 + GPCR_S, NIC_ENABLE);
    b.read32(bar0 + GPCR_S);
    let mut bus = Bus { b, bar0, delay };
    let mut roms = [0u64; MAX_PARTS];
    let n = bus.search(&mut roms)?;
    roms[..n].iter().find_map(|&r| match r as u8 {
        FAMILY_UNIQUEWARE => bus.station_address_record(r),
        FAMILY_ADD_ONLY => bus.station_address(r),
        _ => None,
    })
}

/// `xx:xx:xx:xx:xx:xx`, lower case, as the PROM's `eaddr` reads.
pub fn format(a: &[u8; 6]) -> [u8; 17] {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut s = [b':'; 17];
    for (i, &v) in a.iter().enumerate() {
        s[i * 3] = HEX[(v >> 4) as usize];
        s[i * 3 + 1] = HEX[(v & 15) as usize];
    }
    s
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::VecDeque;
    use std::vec;
    use std::vec::Vec;

    const BAR: u64 = 0x0800_0000;

    /// A DS1982-style part: ROM, 128 bytes of memory in four pages, 8 status bytes.
    #[derive(Clone)]
    struct Part {
        rom: [u8; 8],
        mem: [u8; 128],
        status: [u8; 8],
    }

    fn rom(family: u8, serial: [u8; 6]) -> [u8; 8] {
        let mut r = [family, serial[0], serial[1], serial[2], serial[3], serial[4], serial[5], 0];
        r[7] = crc8(&r[..7]);
        r
    }

    /// Page 0 of a part holding `mac`: the mark, then the address last byte first from byte 5.
    fn mac_part(serial: [u8; 6], mac: [u8; 6]) -> Part {
        let mut mem = [0xff; 128];
        mem[0] = 0x0a;
        for (i, m) in mac.iter().enumerate() {
            mem[10 - i] = *m;
        }
        Part { rom: rom(0x09, serial), mem, status: [0xff; 8] }
    }

    /// A family 0x91 part whose first 14 bytes are IRIX's record for `mac`: the marks, the address in bytes 11 down to 6 and the
    /// inverted CRC-16 of bytes 1 to 11 after it.
    fn record_part(serial: [u8; 6], mac: [u8; 6]) -> Part {
        let mut mem = [0xff; 128];
        mem[0] = 0x8d;
        mem[1] = 0x0a;
        for (i, m) in mac.iter().enumerate() {
            mem[11 - i] = *m;
        }
        let crc = !crc16(&mem[1..12]);
        mem[12] = crc as u8;
        mem[13] = (crc >> 8) as u8;
        Part { rom: rom(FAMILY_UNIQUEWARE, serial), mem, status: [0xff; 8] }
    }

    #[derive(Debug)]
    enum Phase {
        Idle,
        RomCmd,
        Search { bit: usize, step: u8 },
        Match { bits: usize },
        Cmd { got: Vec<u8> },
        Out(VecDeque<u8>),
    }

    /// The IOC3's one-wire engine and the parts on its bus, driven by slot as the hardware does: a pulse of 480 us or more is a
    /// reset, a sample at 15 us or earlier is a read slot, anything else a write slot of the pulse's width.
    struct Ioc3 {
        parts: Vec<Part>,
        active: Vec<bool>,
        phase: Phase,
        enabled: bool,
        mcr: u32,
        acc: u32,
        nbits: u32,
        /// MCR slots run before the enable bit was set, and in all.
        early: u32,
        slots: u32,
        gpcr_writes: Vec<u32>,
        /// Presence pulse withheld, as if the line were not routed.
        stuck: bool,
    }

    impl Ioc3 {
        fn new(parts: Vec<Part>) -> Self {
            let n = parts.len();
            Ioc3 { parts, active: vec![true; n], phase: Phase::Idle, enabled: false, mcr: 2, acc: 0, nbits: 0, early: 0, slots: 0, gpcr_writes: vec![], stuck: false }
        }

        fn line_for_reads(&mut self) -> bool {
            match &mut self.phase {
                Phase::Search { bit, step } => {
                    let mut v = true;
                    for (p, a) in self.parts.iter().zip(&self.active) {
                        if *a {
                            let b = p.rom[*bit / 8] >> (*bit % 8) & 1 != 0;
                            v &= if *step == 0 { b } else { !b };
                        }
                    }
                    *step += 1;
                    v
                }
                Phase::Out(q) => q.pop_front().map_or(true, |b| b != 0),
                _ => true,
            }
        }

        fn selected(&self) -> Option<&Part> {
            self.active.iter().position(|a| *a).map(|i| &self.parts[i])
        }

        fn start_output(&mut self, got: &[u8]) {
            let crc = crc8(got);
            let part = self.selected().cloned().expect("a part is selected");
            let addr = got[1] as usize | (got[2] as usize) << 8;
            let src: &[u8] = if got[0] == READ_STATUS { &part.status } else { &part.mem };
            let mut out: VecDeque<u8> = VecDeque::new();
            // a UniqueWare part answers Read Memory with the data at once, no echoed CRC
            let echo = (part.rom[0] != FAMILY_UNIQUEWARE).then_some(crc);
            for byte in echo.into_iter().chain(src[addr..].iter().copied()) {
                (0..8).for_each(|i| out.push_back(byte >> i & 1));
            }
            self.phase = Phase::Out(out);
        }

        fn written_bit(&mut self, bit: bool) {
            self.acc |= (bit as u32) << self.nbits;
            self.nbits += 1;
            match &mut self.phase {
                Phase::Search { bit: i, step } => {
                    assert_eq!(*step, 2, "the chosen bit follows the bit and its complement");
                    for (p, a) in self.parts.iter().zip(self.active.iter_mut()) {
                        if (p.rom[*i / 8] >> (*i % 8) & 1 != 0) != bit {
                            *a = false;
                        }
                    }
                    *i += 1;
                    *step = 0;
                    self.nbits = 0;
                    self.acc = 0;
                }
                _ if self.nbits < 8 => {}
                Phase::RomCmd => {
                    self.phase = match self.acc as u8 {
                        SEARCH_ROM => Phase::Search { bit: 0, step: 0 },
                        MATCH_ROM => Phase::Match { bits: 0 },
                        c => panic!("ROM command {c:#x}"),
                    };
                    self.nbits = 0;
                    self.acc = 0;
                }
                Phase::Match { .. } => unreachable!(),
                Phase::Cmd { got } => {
                    got.push(self.acc as u8);
                    let got = got.clone();
                    self.nbits = 0;
                    self.acc = 0;
                    if got.len() == 3 {
                        self.start_output(&got);
                    }
                }
                Phase::Idle | Phase::Out(_) => {
                    self.nbits = 0;
                    self.acc = 0;
                }
            }
        }

        fn match_bit(&mut self, bit: bool) {
            let Phase::Match { bits } = &mut self.phase else { unreachable!() };
            let i = *bits;
            for (p, a) in self.parts.iter().zip(self.active.iter_mut()) {
                if (p.rom[i / 8] >> (i % 8) & 1 != 0) != bit {
                    *a = false;
                }
            }
            *bits += 1;
            if *bits == 64 {
                self.phase = Phase::Cmd { got: vec![] };
            }
        }

        fn slot(&mut self, pulse: u32, sample: u32) -> bool {
            self.slots += 1;
            if !self.enabled {
                self.early += 1;
                return true;
            }
            if pulse >= 480 {
                self.active.iter_mut().for_each(|a| *a = true);
                self.phase = Phase::RomCmd;
                self.nbits = 0;
                self.acc = 0;
                return self.stuck || self.parts.is_empty();
            }
            if sample <= 15 {
                return self.line_for_reads();
            }
            let bit = pulse < 15;
            if matches!(self.phase, Phase::Match { .. }) {
                self.match_bit(bit);
            } else {
                self.written_bit(bit);
            }
            true
        }
    }

    impl Io for Ioc3 {
        fn io_read(&mut self, pa: u64, bytes: u8) -> u64 {
            assert_eq!(bytes, 4);
            match pa - BAR {
                0x30 => self.mcr as u64,
                0x34 => 0,
                o => panic!("read of {o:#x}"),
            }
        }
        fn io_write(&mut self, pa: u64, bytes: u8, v: u64) {
            assert_eq!(bytes, 4);
            match pa - BAR {
                0x30 => {
                    let (pulse, sample) = ((v >> 10) as u32, (v >> 2) as u32 & 0xff);
                    let line = self.slot(pulse, sample);
                    self.mcr = 2 | line as u32;
                }
                0x34 => {
                    self.gpcr_writes.push(v as u32);
                    self.enabled |= v & 0x20_0000 != 0;
                }
                o => panic!("write of {o:#x}"),
            }
        }
        fn sync(&mut self) {}
    }

    fn eaddr(io: &mut Ioc3) -> Option<[u8; 6]> {
        Station::new().get(io, BAR, &mut |_| {})
    }

    const MAC: [u8; 6] = [0x08, 0x00, 0x69, 0x0c, 0x4c, 0x3b];

    #[test]
    fn the_crc_matches_the_manufacturers_worked_example() {
        assert_eq!(crc8(&[0x02, 0x1c, 0xb8, 0x01, 0, 0, 0]), 0xa2);
    }

    #[test]
    fn the_address_is_page_zero_bytes_ten_down_to_five() {
        let mut io = Ioc3::new(vec![mac_part([1, 2, 3, 4, 5, 6], MAC)]);
        assert_eq!(eaddr(&mut io), Some(MAC));
        assert_eq!(&format(&MAC), b"08:00:69:0c:4c:3b");
    }

    #[test]
    fn the_crc16_is_the_reflected_0xa001_one_and_a_whole_record_leaves_its_residue() {
        assert_eq!(crc16(b"123456789"), 0xbb3d);
        let p = record_part([1, 2, 3, 4, 5, 6], MAC);
        assert_eq!(crc16(&p.mem[1..14]), RECORD_RESIDUE);
    }

    #[test]
    fn a_uniqueware_part_gives_the_address_in_record_bytes_eleven_down_to_six() {
        let mut io = Ioc3::new(vec![record_part([1, 2, 3, 4, 5, 6], MAC)]);
        assert_eq!(eaddr(&mut io), Some(MAC));
    }

    #[test]
    fn a_uniqueware_part_is_picked_out_from_parts_that_hold_no_address() {
        let serial = Part { rom: rom(0x0b, [9, 9, 9, 9, 9, 9]), mem: [0; 128], status: [0xff; 8] };
        let mut io = Ioc3::new(vec![serial, record_part([1, 2, 3, 4, 5, 6], MAC)]);
        assert_eq!(eaddr(&mut io), Some(MAC));
    }

    #[test]
    fn a_uniqueware_record_with_a_wrong_mark_or_a_bad_crc_gives_none() {
        for (at, v) in [(0, 0x00), (1, 0x0b), (7, 0x00), (13, 0x00)] {
            let mut p = record_part([1, 2, 3, 4, 5, 6], MAC);
            p.mem[at] = v;
            assert_eq!(eaddr(&mut Ioc3::new(vec![p])), None, "byte {at}");
        }
    }

    #[test]
    fn the_one_wire_pin_is_enabled_before_the_bus_is_touched() {
        let mut io = Ioc3::new(vec![mac_part([1, 2, 3, 4, 5, 6], MAC)]);
        eaddr(&mut io);
        assert_eq!(io.gpcr_writes, [0x20_0000]);
        assert_eq!(io.early, 0);
    }

    #[test]
    fn the_address_part_is_picked_out_from_other_parts_on_the_bus() {
        let serial = Part { rom: rom(0x0b, [9, 9, 9, 9, 9, 9]), mem: [0; 128], status: [0xff; 8] };
        let mut other = mac_part([7, 7, 7, 7, 7, 7], MAC);
        other.mem[0] = 0x00; // an add-only part that holds something else
        let right = mac_part([1, 2, 3, 4, 5, 6], [0x08, 0, 0x69, 0xaa, 0xbb, 0xcc]);
        let mut io = Ioc3::new(vec![serial, other, right]);
        assert_eq!(eaddr(&mut io), Some([0x08, 0, 0x69, 0xaa, 0xbb, 0xcc]));
    }

    #[test]
    fn a_part_whose_page_is_redirected_is_read_from_the_page_it_names() {
        let mut p = mac_part([1, 2, 3, 4, 5, 6], [0xff; 6]);
        p.mem[0] = 0; // the old page 0 is dead, page 2 carries its data
        p.status[1] = !2; // redirection byte of page 0
        let mut live = [0xffu8; 32];
        live[0] = 0x0a;
        for (i, m) in MAC.iter().enumerate() {
            live[10 - i] = *m;
        }
        p.mem[64..96].copy_from_slice(&live);
        assert_eq!(eaddr(&mut Ioc3::new(vec![p])), Some(MAC));
    }

    #[test]
    fn a_redirection_loop_gives_no_address() {
        let mut p = mac_part([1, 2, 3, 4, 5, 6], MAC);
        p.status[1] = !1;
        p.status[2] = !0;
        assert_eq!(eaddr(&mut Ioc3::new(vec![p])), None);
    }

    #[test]
    fn a_part_without_the_address_mark_gives_none() {
        let mut p = mac_part([1, 2, 3, 4, 5, 6], MAC);
        p.mem[0] = 0xff; // a blank part
        assert_eq!(eaddr(&mut Ioc3::new(vec![p])), None);
    }

    #[test]
    fn a_part_with_a_bad_rom_crc_is_ignored() {
        let mut p = mac_part([1, 2, 3, 4, 5, 6], MAC);
        p.rom[7] ^= 1;
        assert_eq!(eaddr(&mut Ioc3::new(vec![p])), None);
    }

    #[test]
    fn an_empty_bus_and_an_unrouted_line_give_none() {
        assert_eq!(eaddr(&mut Ioc3::new(vec![])), None);
        let mut io = Ioc3::new(vec![mac_part([1, 2, 3, 4, 5, 6], MAC)]);
        io.stuck = true;
        assert_eq!(eaddr(&mut io), None);
    }

    #[test]
    fn the_bus_is_read_once_whether_or_not_it_answered() {
        let mut found = Ioc3::new(vec![mac_part([1, 2, 3, 4, 5, 6], MAC)]);
        let mut s = Station::new();
        assert_eq!(s.get(&mut found, BAR, &mut |_| {}), Some(MAC));
        let slots = found.slots;
        assert_eq!(s.get(&mut found, BAR, &mut |_| {}), Some(MAC));
        assert_eq!(found.slots, slots);

        let mut empty = Ioc3::new(vec![]);
        let mut s = Station::new();
        assert_eq!(s.get(&mut empty, BAR, &mut |_| {}), None);
        let slots = empty.slots;
        assert_eq!(s.get(&mut empty, BAR, &mut |_| {}), None);
        assert_eq!(empty.slots, slots);
    }

    #[test]
    fn an_engine_that_never_finishes_a_slot_does_not_hang() {
        struct Dead;
        impl Io for Dead {
            fn io_read(&mut self, _: u64, _: u8) -> u64 {
                0
            }
            fn io_write(&mut self, _: u64, _: u8, _: u64) {}
            fn sync(&mut self) {}
        }
        assert_eq!(Station::new().get(&mut Dead, BAR, &mut |_| {}), None);
    }

    #[test]
    fn the_slots_use_the_pulse_and_sample_times_of_the_shipped_driver() {
        struct Log(Vec<(u32, u32)>);
        impl Io for Log {
            fn io_read(&mut self, _: u64, _: u8) -> u64 {
                2
            }
            fn io_write(&mut self, pa: u64, _: u8, v: u64) {
                if pa == BAR + 0x30 {
                    self.0.push(((v >> 10) as u32, (v >> 2) as u32 & 0xff));
                }
            }
            fn sync(&mut self) {}
        }
        let mut log = Log(vec![]);
        let mut waits = vec![];
        let mut bus = Bus { b: &mut log, bar0: BAR, delay: &mut |us| waits.push(us) };
        bus.reset();
        bus.write_bit(true);
        bus.write_bit(false);
        bus.read_bit();
        assert_eq!(log.0, [(520, 65), (6, 110), (80, 30), (6, 13)]);
        assert_eq!(waits, [500, 0, 0, 100]);
    }
}
