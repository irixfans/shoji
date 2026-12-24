//! The Octane PROM's flash PDS: the six load variables (`OSLoadOptions`, `SystemPartition`, `OSLoadPartition`, `OSLoader`, `OSLoadFilename`,
//! `fastfan`) live in the last 64 KiB block of the boot flash, not in the DS1687. Command sequences, the block's layout and the rules for a
//! write are those of the stock 6.5.30 PROM (the unpublished `ip30-flash` datasheet note, "Observed stock PROM software contract"; chips
//! `platforms/ip30/prom-environment.md`, "Flash PDS variables"). The fitted part is unidentified, so the identification words are the PROM's.
use mmio::Io;

/// The two places the PROM tries the boot flash, primary first, as offsets into the onboard Bridge's window (physical 0x1fc00000 and 0x1fe00000).
const OFFSETS: [u64; 2] = [0xc0_0000, 0xe0_0000];
/// The PDS is the last 64 KiB block of the 1 MiB array.
const PDS_OFF: u64 = 0xf_0000;
const PDS_LEN: u64 = 0x1_0000;
/// Bridge Control bit 31, `FLASH_WR_EN`: stores to the flash reach the part only while it is set (chips `devices/bridge`).
const WR_EN: u32 = 1 << 31;
/// What the PROM's identification read must return at byte offsets 0 and 2.
const ID: (u16, u16) = (0x00b0, 0x66a8);
/// As with HEART's doublewords, a little-endian processor is assumed to see a 16-bit flash word byte-reversed; the commands are the same in
/// both orders, so a wrong guess shows as a failed identification and the write is refused, never a corrupt block. One constant settles it.
pub const FLASH_SWAP: bool = true;
/// The PROM waits on its HEART timer (4 s to erase, 1 ms a word); the HAL bounds the number of status reads instead.
const ERASE_POLLS: u32 = 1 << 24;
const PROGRAM_POLLS: u32 = 1 << 16;

const MAGIC: [u8; 4] = *b"FPDS";
const HEADER: usize = 24;
const ENV: u8 = 0x01;
/// The data of an environment entry is at most this many bytes, NUL and padding included.
const MAX_DATA: usize = 128;

#[derive(Debug, PartialEq, Eq, Clone, Copy)]
pub enum Error {
    /// A status read never showed ready.
    Timeout,
    /// The part reported anything but ready-and-clean, or the array did not read back as written.
    Failed,
    /// The entry does not fit the format (`NAME=VALUE` and a NUL in 128 bytes).
    TooBig,
}

/// The boot flash behind the Bridge, with the 16-bit accesses of the PROM's command routine at `base`.
pub struct Flash<'a, B: Io> {
    b: &'a mut B,
    base: u64,
}

fn raw(v: u16) -> u16 {
    if FLASH_SWAP { v.swap_bytes() } else { v }
}

impl<B: Io> Flash<'_, B> {
    fn w(&mut self, at: u64, v: u16) {
        self.b.write16(at, raw(v));
    }

    fn r(&mut self, at: u64) -> u16 {
        raw(self.b.read16(at))
    }

    fn array(&mut self) {
        self.w(self.base, 0xffff);
    }

    /// Waits for status bit 7 at `at`; the part is only good when the low byte is exactly 0x80.
    fn ready(&mut self, at: u64, polls: u32) -> Result<(), Error> {
        for _ in 0..polls {
            let s = self.r(at) as u8;
            if s & 0x80 != 0 {
                return if s == 0x80 { Ok(()) } else { Err(Error::Failed) };
            }
        }
        Err(Error::Timeout)
    }

    /// Clears the status and returns to array mode, as the PROM does after a failed erase or program.
    fn fail(&mut self, e: Error) -> Error {
        self.w(self.base, 0x5050);
        self.array();
        e
    }

    fn erase(&mut self, block: u64) -> Result<(), Error> {
        for c in [0x2020, 0xd0d0, 0x7070] {
            self.w(block, c);
        }
        let r = self.ready(block, ERASE_POLLS);
        r.map_err(|e| self.fail(e))
    }

    fn program(&mut self, dest: u64, v: u16) -> Result<(), Error> {
        self.w(self.base, 0x4040);
        self.w(dest, v);
        self.w(self.base, 0x7070);
        let r = self.ready(self.base, PROGRAM_POLLS);
        r.map_err(|e| self.fail(e))
    }

    /// Programs `data` (even length) at `at`, then reads it back from the array.
    fn write(&mut self, at: u64, data: &[u8]) -> Result<(), Error> {
        for (i, c) in data.chunks(2).enumerate() {
            self.program(at + 2 * i as u64, u16::from_be_bytes([c[0], c[1]]))?;
        }
        self.array();
        for (i, c) in data.chunks(2).enumerate() {
            if self.r(at + 2 * i as u64) != u16::from_be_bytes([c[0], c[1]]) {
                return Err(Error::Failed);
            }
        }
        Ok(())
    }

    fn pds(&self) -> u64 {
        self.base + PDS_OFF
    }

    /// The block's bytes as the array holds them.
    fn read_block(&mut self, from: usize, out: &mut [u8]) {
        self.array();
        let at = self.pds() + from as u64;
        for (i, c) in out.chunks_mut(2).enumerate() {
            let v = self.r(at + 2 * i as u64).to_be_bytes();
            c.copy_from_slice(&v[..c.len()]);
        }
    }
}

/// Runs `f` against the boot flash with the Bridge's write enable set (and put back as found), or returns `None` when neither of the
/// PROM's two bases identifies as the part its command routine expects.
pub fn with_flash<B: Io, R>(b: &mut B, widget: u8, f: impl FnOnce(&mut Flash<B>) -> R) -> Option<R> {
    let saved = bridge::bridge32(b, widget, bridge::CONTROL);
    bridge::set_bridge32(b, widget, bridge::CONTROL, saved | WR_EN);
    let _ = bridge::bridge32(b, widget, bridge::CONTROL);
    let mut found = None;
    for off in OFFSETS {
        let base = bridge::bridge_base(widget) + off;
        let mut fl = Flash { b, base };
        fl.w(base, 0x9090);
        let id = (fl.r(base), fl.r(base + 2));
        fl.array();
        if id == ID {
            found = Some(base);
            break;
        }
    }
    let r = found.map(|base| f(&mut Flash { b, base }));
    bridge::set_bridge32(b, widget, bridge::CONTROL, saved);
    let _ = bridge::bridge32(b, widget, bridge::CONTROL);
    r
}

/// The Internet one's-complement sum of `bytes` as 16-bit words.
fn sum16(bytes: &[u8]) -> u16 {
    let mut s = 0u32;
    for w in bytes.chunks(2) {
        s += u16::from_be_bytes([w[0], w[1]]) as u32;
    }
    while s > 0xffff {
        s = (s & 0xffff) + (s >> 16);
    }
    s as u16
}

/// A fresh header: magic, the erase count and a zero timestamp (its seven fields are not described anywhere held), then the checksum.
fn header(erases: u32) -> [u8; HEADER] {
    let mut h = [0u8; HEADER];
    h[..4].copy_from_slice(&MAGIC);
    h[4..8].copy_from_slice(&erases.to_be_bytes());
    let c = !sum16(&h[..HEADER - 2]);
    h[HEADER - 2..].copy_from_slice(&c.to_be_bytes());
    h
}

enum Block {
    /// A valid header, with its erase count.
    Good(u32),
    /// Every byte erased.
    Blank,
    Bad,
}

/// One environment entry as the block holds it.
#[derive(Clone, Copy)]
struct Entry {
    /// Offset of its word 0.
    at: usize,
    /// Data length in bytes, as word 0 gives it.
    len: usize,
    valid: bool,
    kind: u8,
}

impl Entry {
    fn size(&self) -> usize {
        4 + self.len
    }
}

struct Pds<'a, 'b, B: Io> {
    f: &'a mut Flash<'b, B>,
}

impl<B: Io> Pds<'_, '_, B> {
    fn block(&mut self) -> Block {
        let mut h = [0u8; HEADER];
        self.f.read_block(0, &mut h);
        if h == [0xff; HEADER] {
            // a blank header is a blank block only when the rest is erased too, which the caller's walk and `blank` settle
            return Block::Blank;
        }
        if h[..4] == MAGIC && !sum16(&h) == 0 {
            Block::Good(u32::from_be_bytes([h[4], h[5], h[6], h[7]]))
        } else {
            Block::Bad
        }
    }

    /// Whether the whole block reads erased.
    fn blank(&mut self) -> bool {
        self.f.array();
        let at = self.f.pds();
        (0..PDS_LEN / 2).all(|i| self.f.r(at + 2 * i) == 0xffff)
    }

    /// The entries up to the first free word, and the offset where free space starts.
    fn walk(&mut self, mut each: impl FnMut(&mut Self, Entry)) -> usize {
        let mut at = HEADER;
        while at + 4 <= PDS_LEN as usize {
            let mut w = [0u8; 4];
            self.f.read_block(at, &mut w);
            if w[..2] == [0xff, 0xff] {
                break;
            }
            let len = 2 * (w[1] as usize);
            let e = Entry { at, len, valid: w[2..] == [0xff, 0xff], kind: w[0] };
            if at + e.size() > PDS_LEN as usize {
                break;
            }
            each(self, e);
            at += e.size();
        }
        at
    }

    /// The data of an environment entry: `NAME=VALUE`, cut at its NUL.
    fn data(&mut self, e: &Entry, out: &mut [u8; MAX_DATA]) -> usize {
        let n = e.len.min(MAX_DATA);
        self.f.read_block(e.at + 4, &mut out[..n]);
        out[..n].iter().position(|&c| c == 0).unwrap_or(n)
    }

    /// The valid entry for `name`: where it is and where its value starts in the data.
    fn find(&mut self, name: &[u8], data: &mut [u8; MAX_DATA]) -> Option<(Entry, usize, usize)> {
        let mut hit = None;
        self.walk(|p, e| {
            // the buffer keeps the entry found: later entries are not read into it
            if e.kind == ENV && e.valid && hit.is_none() {
                let n = p.data(&e, data);
                if let Some(eq) = data[..n].iter().position(|&c| c == b'=') {
                    if data[..eq].eq_ignore_ascii_case(name) {
                        hit = Some((e, eq + 1, n));
                    }
                }
            }
        });
        hit
    }
}

/// Reads PDS variable `name`: `Ok(Some(len))` with the value in `out`, `Ok(None)` when it is not set (or the block holds no good header).
pub fn get<B: Io>(f: &mut Flash<B>, name: &[u8], out: &mut [u8; MAX_DATA]) -> Option<(usize, usize)> {
    let mut p = Pds { f };
    if !matches!(p.block(), Block::Good(_)) {
        return None;
    }
    let (_, from, to) = p.find(name, out)?;
    Some((from, to))
}

/// Sets or, with an empty `value`, unsets PDS variable `name`. `nvram_erases` is the NVRAM's count of PDS erases, which a new header
/// continues from; the result is the count to write back when the block was erased.
pub fn set<B: Io>(f: &mut Flash<B>, name: &[u8], value: &[u8], nvram_erases: u32) -> Result<Option<u32>, Error> {
    let mut data = [0u8; MAX_DATA];
    let n = name.len() + 1 + value.len() + 1;
    let padded = n + (n & 1);
    if padded > MAX_DATA && !value.is_empty() {
        return Err(Error::TooBig);
    }
    let mut erased = None;
    let mut p = Pds { f };
    let count = match p.block() {
        Block::Good(c) => c,
        // nothing to unset in a block that holds no variables
        _ if value.is_empty() => return Ok(None),
        state => {
            // PROM: a bad or missing header gets the block erased when it is not blank, then a fresh header, counted from the NVRAM
            if !matches!(state, Block::Blank) || !p.blank() {
                p.f.erase(p.f.pds())?;
            }
            let c = nvram_erases.wrapping_add(1);
            erased = Some(c);
            let at = p.f.pds();
            p.f.write(at, &header(c))?;
            c
        }
    };
    if let Some((e, from, to)) = p.find(name, &mut data) {
        if &data[from..to] == value {
            return Ok(erased);
        }
        // the old entry's valid word goes to 0 first
        let at = p.f.pds() + e.at as u64 + 2;
        p.f.write(at, &[0, 0])?;
    }
    if value.is_empty() {
        return Ok(erased);
    }
    let mut entry = [0u8; MAX_DATA];
    entry[..name.len()].copy_from_slice(name);
    entry[name.len()] = b'=';
    entry[name.len() + 1..name.len() + 1 + value.len()].copy_from_slice(value);
    let end = p.walk(|_, _| {});
    if end + 4 + padded > PDS_LEN as usize {
        let c = compress(&mut p, count)?;
        erased = Some(c);
    }
    let end = p.walk(|_, _| {});
    if end + 4 + padded > PDS_LEN as usize {
        return Err(Error::TooBig);
    }
    append(&mut p, end, &entry[..padded]).map(|()| erased)
}

/// Word 0, then the data, leaving the valid word erased (valid): the PROM's two writes.
fn append<B: Io>(p: &mut Pds<'_, '_, B>, at: usize, data: &[u8]) -> Result<(), Error> {
    let base = p.f.pds() + at as u64;
    p.f.write(base, &[ENV, (data.len() / 2) as u8])?;
    p.f.write(base + 4, data)
}

/// The full block is erased and rewritten with its valid environment and data entries only; the log entries (0x10) go. The new erase count
/// is the old one plus one (inferred: the PROM's compress pass is not described beyond erase and rewrite). A block whose kept entries do not fit
/// the buffer is left as it is.
fn compress<B: Io>(p: &mut Pds<'_, '_, B>, count: u32) -> Result<u32, Error> {
    let mut kept = [0u8; 2048];
    let mut used = 0;
    let mut too_big = false;
    p.walk(|p, e| {
        if e.valid && (e.kind == ENV || e.kind >= 0x40) {
            if used + e.size() > kept.len() {
                too_big = true;
            } else {
                p.f.read_block(e.at, &mut kept[used..used + e.size()]);
                used += e.size();
            }
        }
    });
    if too_big {
        return Err(Error::TooBig);
    }
    let c = count.wrapping_add(1);
    p.f.erase(p.f.pds())?;
    let at = p.f.pds();
    p.f.write(at, &header(c))?;
    p.f.write(at + HEADER as u64, &kept[..used])?;
    Ok(c)
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use std::{vec, vec::Vec};

    const WIDGET: u8 = 15;
    const CONTROL: u64 = 0x1f00_0020;

    #[derive(Clone, Copy, PartialEq, Debug)]
    enum Mode {
        Array,
        Id,
        Status,
        EraseSetup,
        EraseConfirm,
        ProgramData,
    }

    /// The Bridge's control word and one 1 MiB flash array at a base, speaking the PROM's Intel-style commands; every access is the raw
    /// view of a little-endian processor. Writes reach the array only with `FLASH_WR_EN` set, as on the Bridge.
    pub(crate) struct Sim {
        pub control: u32,
        pub base: u64,
        pub id: (u16, u16),
        pub array: Vec<u16>,
        mode: Mode,
        status: u16,
        /// Status reads that answer busy (0) before the part is ready.
        pub busy: u32,
        busy_left: u32,
        /// Programs fail with this status low byte when set.
        pub fail_program: Option<u16>,
        /// The array ignores programs (a write-protected part).
        pub protected: bool,
        pub erases: u32,
        pub programs: u32,
        pub control_writes: Vec<u32>,
        pub log: Vec<(u64, u16)>,
        wr_seen_enabled: bool,
    }

    impl Sim {
        pub fn new(base: u64) -> Sim {
            Sim {
                control: 0x0000_0123,
                base,
                id: ID,
                array: vec![0xffff; 1 << 19],
                mode: Mode::Array,
                status: 0x80,
                busy: 0,
                busy_left: 0,
                fail_program: None,
                protected: false,
                erases: 0,
                programs: 0,
                control_writes: Vec::new(),
                log: Vec::new(),
                wr_seen_enabled: true,
            }
        }

        fn off(&self, pa: u64) -> Option<usize> {
            (pa >= self.base && pa < self.base + (1 << 20)).then(|| ((pa - self.base) >> 1) as usize)
        }

        pub fn bytes(&self, from: usize, len: usize) -> Vec<u8> {
            let at = (PDS_OFF as usize + from) / 2;
            self.array[at..at + len.div_ceil(2)].iter().flat_map(|w| w.to_be_bytes()).take(len).collect()
        }

        pub fn put(&mut self, from: usize, data: &[u8]) {
            let at = (PDS_OFF as usize + from) / 2;
            for (i, c) in data.chunks(2).enumerate() {
                self.array[at + i] = u16::from_be_bytes([c[0], *c.get(1).unwrap_or(&0xff)]);
            }
        }
    }

    impl Io for Sim {
        fn io_read(&mut self, pa: u64, bytes: u8) -> u64 {
            if pa == CONTROL {
                return self.control as u64;
            }
            assert_eq!(bytes, 2, "{pa:#x}");
            let Some(i) = self.off(pa) else { return 0xffff };
            let v = match self.mode {
                Mode::Array | Mode::ProgramData | Mode::EraseSetup | Mode::EraseConfirm => self.array[i],
                Mode::Id => match (pa - self.base) & 0xfffff {
                    0 => self.id.0,
                    2 => self.id.1,
                    _ => 0,
                },
                Mode::Status => {
                    if self.busy_left > 0 {
                        self.busy_left -= 1;
                        0
                    } else {
                        self.status
                    }
                }
            };
            raw(v) as u64
        }

        fn io_write(&mut self, pa: u64, bytes: u8, v: u64) {
            if pa == CONTROL {
                assert_eq!(bytes, 4);
                self.control = v as u32;
                self.control_writes.push(v as u32);
                return;
            }
            assert_eq!(bytes, 2);
            let Some(i) = self.off(pa) else { return };
            let v = raw(v as u16);
            self.log.push((pa, v));
            if self.control & WR_EN == 0 {
                self.wr_seen_enabled = false;
                return;
            }
            match (self.mode, v) {
                (Mode::ProgramData, _) => {
                    self.programs += 1;
                    self.mode = Mode::Status;
                    self.busy_left = self.busy;
                    if let Some(s) = self.fail_program {
                        self.status = s;
                    } else {
                        self.status = 0x80;
                        if !self.protected {
                            self.array[i] &= v;
                        }
                    }
                }
                (Mode::EraseSetup, 0xd0d0) => {
                    self.erases += 1;
                    let blk = i & !0x7fff;
                    for w in &mut self.array[blk..blk + 0x8000] {
                        *w = 0xffff;
                    }
                    self.mode = Mode::EraseConfirm;
                }
                (Mode::EraseConfirm, 0x7070) => {
                    self.mode = Mode::Status;
                    self.busy_left = self.busy;
                }
                (_, 0x9090) => self.mode = Mode::Id,
                (_, 0xffff) => self.mode = Mode::Array,
                (_, 0x2020) => self.mode = Mode::EraseSetup,
                (_, 0x4040) => self.mode = Mode::ProgramData,
                (_, 0x7070) => self.mode = Mode::Status,
                (_, 0x5050) => self.status = 0x80,
                (m, c) => panic!("command {c:#x} in {m:?}"),
            }
        }

        fn sync(&mut self) {}
    }

    const PRIMARY: u64 = 0x1fc0_0000;
    const ALT: u64 = 0x1fe0_0000;

    fn open(sim: &mut Sim) -> Option<u64> {
        with_flash(sim, WIDGET, |f| f.base)
    }

    fn setv(sim: &mut Sim, name: &str, value: &str, erases: u32) -> Result<Option<u32>, Error> {
        with_flash(sim, WIDGET, |f| set(f, name.as_bytes(), value.as_bytes(), erases)).expect("an identified part")
    }

    fn getv(sim: &mut Sim, name: &str) -> Option<Vec<u8>> {
        with_flash(sim, WIDGET, |f| {
            let mut out = [0u8; MAX_DATA];
            get(f, name.as_bytes(), &mut out).map(|(a, b)| out[a..b].to_vec())
        })
        .unwrap()
    }

    #[test]
    fn the_primary_base_is_tried_first_then_the_alternate() {
        assert_eq!(open(&mut Sim::new(PRIMARY)), Some(PRIMARY));
        assert_eq!(open(&mut Sim::new(ALT)), Some(ALT));
    }

    #[test]
    fn a_part_that_does_not_identify_as_the_proms_is_not_written() {
        let mut s = Sim::new(PRIMARY);
        s.id = (0x00b0, 0x1234);
        assert_eq!(open(&mut s), None);
        assert_eq!(s.programs + s.erases, 0);
        assert_eq!(s.mode, Mode::Array, "left in array mode");
        assert!(s.log.iter().all(|&(_, c)| c == 0x9090 || c == 0xffff));
    }

    #[test]
    fn the_bridge_write_enable_is_set_for_the_commands_and_put_back() {
        let mut s = Sim::new(PRIMARY);
        s.control = 0x1234;
        open(&mut s).unwrap();
        assert_eq!(s.control_writes, [0x1234 | WR_EN, 0x1234]);
        assert_eq!(s.control, 0x1234);
        assert!(s.wr_seen_enabled, "every command went out with the enable set");
    }

    #[test]
    fn a_blank_block_gets_a_header_then_the_entry_without_an_erase() {
        let mut s = Sim::new(PRIMARY);
        assert_eq!(setv(&mut s, "OSLoader", "scsi(0)disk(1)rdisk(0)partition(1)\\os\\winnt40\\osloader.exe", 7), Ok(Some(8)));
        assert_eq!(s.erases, 0);
        let h = s.bytes(0, HEADER);
        assert_eq!(&h[..4], b"FPDS");
        assert_eq!(&h[4..8], &8u32.to_be_bytes(), "the NVRAM count plus one");
        assert_eq!(!sum16(&h), 0, "the header validates by the PROM's rule");
        let e = s.bytes(HEADER, 4 + 128);
        let v = b"OSLoader=scsi(0)disk(1)rdisk(0)partition(1)\\os\\winnt40\\osloader.exe\0";
        let words = (v.len() + 1) / 2;
        assert_eq!(&e[..4], &[0x01, words as u8, 0xff, 0xff], "type, length in words, valid");
        assert_eq!(&e[4..4 + v.len()], v);
        assert_eq!(getv(&mut s, "osloader").as_deref(), Some(&v[9..v.len() - 1]));
    }

    #[test]
    fn the_same_value_again_writes_nothing() {
        let mut s = Sim::new(PRIMARY);
        setv(&mut s, "SystemPartition", "scsi(0)disk(1)rdisk(0)partition(1)", 0).unwrap();
        let n = s.programs;
        assert_eq!(setv(&mut s, "SystemPartition", "scsi(0)disk(1)rdisk(0)partition(1)", 0), Ok(None));
        assert_eq!(s.programs, n);
    }

    #[test]
    fn a_new_value_invalidates_the_old_entry_and_appends() {
        let mut s = Sim::new(PRIMARY);
        setv(&mut s, "OSLoadOptions", "a", 0).unwrap();
        setv(&mut s, "OSLoadOptions", "bb", 0).unwrap();
        let first = HEADER;
        assert_eq!(&s.bytes(first + 2, 2), &[0, 0], "the old valid word is 0");
        assert_eq!(getv(&mut s, "OSLoadOptions").as_deref(), Some(&b"bb"[..]));
        // 'OSLoadOptions=a' is 16 bytes with its NUL: 4 + 16 further on
        let second = first + 4 + 16;
        assert_eq!(&s.bytes(second, 2), &[0x01, 9], "OSLoadOptions=bb and a NUL is 17 bytes, 9 words");
    }

    #[test]
    fn an_empty_value_only_invalidates() {
        let mut s = Sim::new(PRIMARY);
        setv(&mut s, "fastfan", "1", 0).unwrap();
        let end = s.bytes(HEADER, 64);
        assert_eq!(setv(&mut s, "fastfan", "", 0), Ok(None));
        assert_eq!(getv(&mut s, "fastfan"), None);
        assert_eq!(&s.bytes(HEADER + 2, 2), &[0, 0]);
        assert_eq!(&s.bytes(HEADER + 4, 60), &end[4..], "nothing else changed");
        assert_eq!(setv(&mut s, "OSLoader", "", 0), Ok(None), "unsetting what is not set writes nothing");
    }

    #[test]
    fn a_bad_header_erases_the_block_and_continues_the_count() {
        let mut s = Sim::new(PRIMARY);
        s.put(0, b"junk junk junk junk junk!");
        assert_eq!(setv(&mut s, "fastfan", "1", 41), Ok(Some(42)));
        assert_eq!(s.erases, 1);
        assert_eq!(getv(&mut s, "fastfan").as_deref(), Some(&b"1"[..]));
        let h = s.bytes(0, HEADER);
        assert_eq!(&h[4..8], &42u32.to_be_bytes());
    }

    #[test]
    fn a_header_with_a_wrong_checksum_is_a_bad_header() {
        let mut s = Sim::new(PRIMARY);
        let mut h = header(3);
        h[HEADER - 1] ^= 1;
        s.put(0, &h);
        assert_eq!(getv(&mut s, "fastfan"), None);
        assert_eq!(setv(&mut s, "fastfan", "1", 9), Ok(Some(10)));
        assert_eq!(s.erases, 1);
    }

    #[test]
    fn a_full_block_is_compressed_to_its_valid_entries_and_counted() {
        let mut s = Sim::new(PRIMARY);
        setv(&mut s, "fastfan", "1", 0).unwrap();
        // 120 byte values fill the block with invalidated copies of one variable
        let mut last = 0;
        for i in 0..PDS_LEN as usize / 130 {
            let v = std::format!("{:0>110}", i);
            match setv(&mut s, "OSLoadOptions", &v, 0) {
                Ok(Some(c)) => {
                    last = c;
                    assert_eq!(s.erases, 1);
                    break;
                }
                Ok(None) => {}
                Err(e) => panic!("{e:?} at {i}"),
            }
        }
        assert_eq!(last, 2, "the header's own count (1) plus one");
        assert_eq!(getv(&mut s, "fastfan").as_deref(), Some(&b"1"[..]), "a valid entry survives");
        assert!(getv(&mut s, "OSLoadOptions").unwrap().len() >= 100, "and so does the one that was being written");
        let h = s.bytes(0, HEADER);
        assert_eq!(&h[4..8], &2u32.to_be_bytes());
        // only the two valid entries are left
        let mut kept = 0;
        let mut at = HEADER;
        loop {
            let w = s.bytes(at, 4);
            if w[..2] == [0xff, 0xff] {
                break;
            }
            assert_eq!(w[2..], [0xff, 0xff], "no invalidated entry is kept");
            kept += 1;
            at += 4 + 2 * w[1] as usize;
        }
        assert_eq!(kept, 2);
    }

    #[test]
    fn a_failed_program_is_cleaned_up_and_reported() {
        let mut s = Sim::new(PRIMARY);
        s.fail_program = Some(0x0090);
        assert_eq!(setv(&mut s, "fastfan", "1", 0), Err(Error::Failed));
        let cmds: Vec<u16> = s.log.iter().map(|l| l.1).collect();
        let tail = &cmds[cmds.len() - 2..];
        assert_eq!(tail, [0x5050, 0xffff], "clear status, array mode");
        assert_eq!(s.mode, Mode::Array);
    }

    #[test]
    fn a_ready_byte_other_than_0x80_is_a_failure_and_a_part_that_never_readies_times_out() {
        let mut s = Sim::new(PRIMARY);
        s.fail_program = Some(0x00a0);
        assert_eq!(setv(&mut s, "fastfan", "1", 0), Err(Error::Failed));
        let mut s = Sim::new(PRIMARY);
        s.busy = u32::MAX;
        assert_eq!(setv(&mut s, "fastfan", "1", 0), Err(Error::Timeout));
    }

    #[test]
    fn a_write_the_array_did_not_take_is_caught_by_the_read_back() {
        let mut s = Sim::new(PRIMARY);
        s.protected = true;
        assert_eq!(setv(&mut s, "fastfan", "1", 0), Err(Error::Failed));
    }

    #[test]
    fn a_status_that_stays_busy_a_while_is_waited_for() {
        let mut s = Sim::new(PRIMARY);
        s.busy = 500;
        assert_eq!(setv(&mut s, "fastfan", "1", 0), Ok(Some(1)));
    }

    #[test]
    fn an_entry_that_does_not_fit_the_format_is_refused_before_any_write() {
        let mut s = Sim::new(PRIMARY);
        let v = "x".repeat(120);
        assert_eq!(setv(&mut s, "OSLoadOptions", &v, 0), Err(Error::TooBig));
        assert_eq!(s.programs, 0);
        assert_eq!(setv(&mut s, "OSLoadOptions", &"x".repeat(100), 0), Ok(Some(1)));
    }

    #[test]
    fn the_entries_are_found_without_regard_to_case() {
        let mut s = Sim::new(PRIMARY);
        setv(&mut s, "OSLoadPartition", "p", 0).unwrap();
        assert_eq!(getv(&mut s, "OSLOADPARTITION").as_deref(), Some(&b"p"[..]));
        assert_eq!(getv(&mut s, "OSLoadFilename"), None);
    }
}
