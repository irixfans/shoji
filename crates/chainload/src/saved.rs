//! What the shim saves for the little-endian side. Bytes with big-endian fields and a byte sum of
//! zero, so either order reads it with byte loads and a damaged record is refused. Layout: header
//! (magic "NTCL", counts, entry, stack, layer), registers, memory ranges, `NAME=VALUE` text, balance.

pub const MAGIC: &[u8; 4] = b"NTCL";
pub const VERSION: u8 = 1;
/// Largest record: it must fit the page the shim and the stub agree on.
pub const MAX: usize = 4096;
const HEADER: usize = 28;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Board {
    Ip22 = 22,
    Ip27 = 27,
    Ip30 = 30,
    Ip35 = 35,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Header {
    pub entry: u32,
    pub stack: u32,
    pub layer_at: u32,
    pub layer_len: u32,
    pub layer_sum: u32,
}

/// One memory range the PROM reported: an ARC memory type and 4 KiB pages.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Range {
    pub kind: u8,
    pub first_page: u32,
    pub pages: u32,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Error {
    Full,
    Short,
    Magic,
    Version,
    Sum,
    Malformed,
}

/// The byte sum of `data` as a word (a layer's integrity check; the record's own is a byte sum).
pub fn sum32(data: &[u8]) -> u32 {
    data.iter().fold(0u32, |s, b| s.wrapping_add(u32::from(*b)))
}

fn put32(b: &mut [u8], at: usize, v: u32) {
    b[at..at + 4].copy_from_slice(&v.to_be_bytes());
}

fn get32(b: &[u8], at: usize) -> u32 {
    u32::from_be_bytes([b[at], b[at + 1], b[at + 2], b[at + 3]])
}

pub struct Writer<'a> {
    buf: &'a mut [u8],
    len: usize,
    regs: u8,
    ranges: u8,
    section: u8,
}

impl<'a> Writer<'a> {
    pub fn new(buf: &'a mut [u8], board: Board, h: Header) -> Self {
        assert!(buf.len() >= HEADER && buf.len() <= MAX);
        buf.fill(0);
        buf[..4].copy_from_slice(MAGIC);
        buf[4] = VERSION;
        buf[5] = board as u8;
        for (i, v) in [h.entry, h.stack, h.layer_at, h.layer_len, h.layer_sum].iter().enumerate() {
            put32(buf, 8 + 4 * i, *v);
        }
        Self { buf, len: HEADER, regs: 0, ranges: 0, section: 0 }
    }

    fn room(&self, n: usize) -> Result<(), Error> {
        // one byte for the balance, one for the environment's terminator
        if self.len + n + 2 > self.buf.len() { Err(Error::Full) } else { Ok(()) }
    }

    /// Registers come first, then memory, then the environment.
    pub fn reg(&mut self, addr: u64, value: u64) -> Result<(), Error> {
        assert_eq!(self.section, 0);
        self.room(16)?;
        self.buf[self.len..self.len + 8].copy_from_slice(&addr.to_be_bytes());
        self.buf[self.len + 8..self.len + 16].copy_from_slice(&value.to_be_bytes());
        self.len += 16;
        self.regs += 1;
        Ok(())
    }

    pub fn range(&mut self, r: Range) -> Result<(), Error> {
        assert!(self.section <= 1);
        self.section = 1;
        self.room(12)?;
        self.buf[self.len] = r.kind;
        put32(self.buf, self.len + 4, r.first_page);
        put32(self.buf, self.len + 8, r.pages);
        self.len += 12;
        self.ranges += 1;
        Ok(())
    }

    pub fn env(&mut self, name: &[u8], value: &[u8]) -> Result<(), Error> {
        self.section = 2;
        self.room(name.len() + value.len() + 2)?;
        self.buf[self.len..self.len + name.len()].copy_from_slice(name);
        self.buf[self.len + name.len()] = b'=';
        self.buf[self.len + name.len() + 1..self.len + name.len() + 1 + value.len()].copy_from_slice(value);
        self.len += name.len() + value.len() + 2;
        Ok(())
    }

    /// Ends the environment, sets the counts and the balance byte; returns the record's length.
    pub fn finish(mut self) -> usize {
        self.buf[6] = self.regs;
        self.buf[7] = self.ranges;
        self.buf[self.len] = 0;
        self.len += 1;
        let end = self.len;
        self.buf[end] = 0;
        let sum = self.buf[..end + 1].iter().fold(0u8, |s, b| s.wrapping_add(*b));
        self.buf[end] = 0u8.wrapping_sub(sum);
        end + 1
    }
}

/// A validated record, read through byte accessors (the caller may be little-endian reading a
/// record a big-endian CPU wrote).
pub struct Record<'a> {
    b: &'a [u8],
    pub board: u8,
    pub header: Header,
    regs: usize,
    ranges: usize,
}

impl<'a> Record<'a> {
    /// `b` is the memory the record sits in; the record's own length is found from its contents.
    pub fn parse(b: &'a [u8]) -> Result<Self, Error> {
        if b.len() < HEADER {
            return Err(Error::Short);
        }
        if &b[..4] != MAGIC {
            return Err(Error::Magic);
        }
        if b[4] != VERSION {
            return Err(Error::Version);
        }
        let (regs, ranges) = (b[6] as usize, b[7] as usize);
        let mut at = HEADER + 16 * regs + 12 * ranges;
        if at + 2 > b.len() {
            return Err(Error::Short);
        }
        // the environment ends at an empty string
        loop {
            match b[at..].iter().position(|c| *c == 0) {
                None => return Err(Error::Short),
                Some(0) => break,
                Some(n) => at += n + 1,
            }
        }
        let end = at + 2;
        if end > b.len() {
            return Err(Error::Short);
        }
        if b[..end].iter().fold(0u8, |s, x| s.wrapping_add(*x)) != 0 {
            return Err(Error::Sum);
        }
        let header = Header { entry: get32(b, 8), stack: get32(b, 12), layer_at: get32(b, 16), layer_len: get32(b, 20), layer_sum: get32(b, 24) };
        Ok(Self { b: &b[..end], board: b[5], header, regs, ranges })
    }

    pub fn len(&self) -> usize {
        self.b.len()
    }

    pub fn regs(&self) -> impl Iterator<Item = (u64, u64)> + '_ {
        (0..self.regs).map(move |i| {
            let at = HEADER + 16 * i;
            (u64::from_be_bytes(self.b[at..at + 8].try_into().unwrap()), u64::from_be_bytes(self.b[at + 8..at + 16].try_into().unwrap()))
        })
    }

    pub fn ranges(&self) -> impl Iterator<Item = Range> + '_ {
        let base = HEADER + 16 * self.regs;
        (0..self.ranges).map(move |i| {
            let at = base + 12 * i;
            Range { kind: self.b[at], first_page: get32(self.b, at + 4), pages: get32(self.b, at + 8) }
        })
    }

    /// `NAME=VALUE` entries.
    pub fn env(&self) -> impl Iterator<Item = (&'a [u8], &'a [u8])> + '_ {
        let start = HEADER + 16 * self.regs + 12 * self.ranges;
        self.b[start..].split(|c| *c == 0).take_while(|s| !s.is_empty()).filter_map(|s| {
            let eq = s.iter().position(|c| *c == b'=')?;
            Some((&s[..eq], &s[eq + 1..]))
        })
    }

    pub fn getenv(&self, name: &[u8]) -> Option<&'a [u8]> {
        self.env().find(|(n, _)| *n == name).map(|(_, v)| v)
    }

    /// The `(first page, pages)` of the usable ranges a gap separates from that RAM, for banks further up.
    pub fn ram_past_gap<'s>(&'s self, usable: impl Fn(u8) -> bool + Copy + 's) -> impl Iterator<Item = (u32, u32)> + 's {
        let top = self.ram_from_zero(usable) >> 12;
        self.ranges().filter(move |r| usable(r.kind) && u64::from(r.first_page) > top).map(|r| (r.first_page, r.pages))
    }

    /// The size of RAM from the node's contiguous ranges that start at page 0, in bytes.
    pub fn ram_from_zero(&self, usable: impl Fn(u8) -> bool) -> u64 {
        let mut top = 0u64;
        loop {
            let next = self.ranges().find(|r| usable(r.kind) && u64::from(r.first_page) <= top && u64::from(r.first_page) + u64::from(r.pages) > top);
            match next {
                Some(r) => top = u64::from(r.first_page) + u64::from(r.pages),
                None => return top << 12,
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> ([u8; MAX], usize) {
        let mut buf = [0u8; MAX];
        let h = Header { entry: 0xa010_0000, stack: 0xa006_0000, layer_at: 0x0010_0000, layer_len: 0x1234, layer_sum: 0xdead_beef };
        let mut w = Writer::new(&mut buf, Board::Ip27, h);
        w.reg(0x9200_0000_0120_0018, 0x001e_7fbc_3fff_ffff).unwrap();
        w.reg(0x9200_0000_0100_0028, 1).unwrap();
        w.range(Range { kind: 2, first_page: 0, pages: 0x100 }).unwrap();
        w.range(Range { kind: 7, first_page: 0x100, pages: 0x7f00 }).unwrap();
        w.env(b"console", b"d").unwrap();
        w.env(b"OSLOADER", b"scsi(0)disk(1)rdisk(0)partition(1)\\os\\winnt40\\osloader.exe").unwrap();
        let n = w.finish();
        (buf, n)
    }

    #[test]
    fn a_record_round_trips() {
        let (buf, n) = sample();
        let r = Record::parse(&buf).unwrap();
        assert_eq!(r.len(), n);
        assert_eq!(r.board, 27);
        assert_eq!(r.header.entry, 0xa010_0000);
        assert_eq!(r.header.layer_sum, 0xdead_beef);
        assert_eq!(r.regs().collect::<std::vec::Vec<_>>(), [(0x9200_0000_0120_0018, 0x001e_7fbc_3fff_ffff), (0x9200_0000_0100_0028, 1)]);
        assert_eq!(r.ranges().count(), 2);
        assert_eq!(r.getenv(b"console"), Some(&b"d"[..]));
        assert_eq!(r.getenv(b"nothing"), None);
        assert_eq!(r.env().count(), 2);
        assert_eq!(buf[..n].iter().fold(0u8, |s, b| s.wrapping_add(*b)), 0);
    }

    #[test]
    fn every_flipped_byte_is_refused() {
        let (buf, n) = sample();
        for i in 0..n {
            let mut bad = buf;
            bad[i] ^= 0x10;
            assert!(Record::parse(&bad).is_err(), "byte {i} flipped was accepted");
        }
    }

    #[test]
    fn a_record_that_is_cut_short_is_refused() {
        let (buf, n) = sample();
        for len in [0, 3, HEADER - 1, HEADER + 5, n - 1] {
            assert!(Record::parse(&buf[..len]).is_err(), "{len}");
        }
    }

    #[test]
    fn ram_is_the_contiguous_usable_ranges_from_page_zero() {
        let (buf, _) = sample();
        let r = Record::parse(&buf).unwrap();
        // kinds 2 and 7 together cover pages 0 to 0x8000: 128 MiB
        assert_eq!(r.ram_from_zero(|k| k == 2 || k == 7), 128 << 20);
        assert_eq!(r.ram_from_zero(|k| k == 2), 0x100 << 12);
        assert_eq!(r.ram_from_zero(|_| false), 0);
    }

    #[test]
    fn a_bank_past_a_gap_is_listed_apart_from_the_ram_at_zero() {
        let mut buf = [0u8; MAX];
        let mut w = Writer::new(&mut buf, Board::Ip35, Header::default());
        // the Origin 300's two 256 MiB banks, a gigabyte apart
        w.range(Range { kind: 2, first_page: 0, pages: 0x1_0000 }).unwrap();
        w.range(Range { kind: 2, first_page: 0x4_0000, pages: 0x1_0000 }).unwrap();
        let n = w.finish();
        let r = Record::parse(&buf[..n]).unwrap();
        assert_eq!(r.ram_past_gap(|k| k == 2).collect::<std::vec::Vec<_>>(), [(0x4_0000, 0x1_0000)]);
        assert_eq!(r.ram_past_gap(|_| false).count(), 0);
    }

    #[test]
    fn a_full_record_reports_it() {
        let mut buf = [0u8; 56];
        let mut w = Writer::new(&mut buf, Board::Ip35, Header::default());
        assert_eq!(w.reg(1, 2), Ok(()));
        assert_eq!(w.reg(1, 2), Err(Error::Full));
    }

    #[test]
    fn a_wrong_version_or_magic_is_named() {
        let (mut buf, _) = sample();
        buf[4] = 9;
        assert_eq!(Record::parse(&buf).err(), Some(Error::Version));
        buf[0] = b'X';
        assert_eq!(Record::parse(&buf).err(), Some(Error::Magic));
    }
}
