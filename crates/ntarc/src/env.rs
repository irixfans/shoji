//! The environment: NAME=VALUE strings in RAM (what `GetEnvironmentVariable` points into), and the
//! persistent stores behind them. Each machine has one store; the stage and the HAL read and write
//! it through this code. Names are case-insensitive, as ARC's are.

const POOL: usize = 2048;

pub struct Env {
    pool: [u8; POOL],
    /// Guest address of `pool`, set by `link`.
    base: u32,
}

fn split(e: &[u8]) -> Option<(&[u8], &[u8])> {
    let eq = e.iter().position(|&c| c == b'=')?;
    Some((&e[..eq], &e[eq + 1..]))
}

impl Env {
    pub const fn new() -> Env {
        Env { pool: [0; POOL], base: 0 }
    }

    /// Fix the guest address of this structure; `get`'s pointers are addresses from then on.
    pub fn link(&mut self, self_addr: u32) {
        self.base = self_addr + core::mem::offset_of!(Env, pool) as u32;
    }

    pub fn clear(&mut self) {
        self.pool.fill(0);
    }

    /// The (offset, length) of each entry, excluding the NUL.
    fn entries(&self) -> impl Iterator<Item = (usize, usize)> + '_ {
        let mut off = 0;
        core::iter::from_fn(move || {
            if off >= POOL || self.pool[off] == 0 {
                return None;
            }
            let len = self.pool[off..].iter().position(|&c| c == 0)?;
            let e = (off, len);
            off += len + 1;
            Some(e)
        })
    }

    pub fn iter(&self) -> impl Iterator<Item = (&[u8], &[u8])> + '_ {
        self.entries().filter_map(|(o, l)| split(&self.pool[o..o + l]))
    }

    pub fn get(&self, name: &[u8]) -> Option<&[u8]> {
        self.iter().find(|(n, _)| n.eq_ignore_ascii_case(name)).map(|(_, v)| v)
    }

    /// The guest address of the value's first byte, which is NUL-terminated.
    pub fn ptr(&self, name: &[u8]) -> Option<u32> {
        self.entries().find_map(|(o, l)| {
            let (n, _) = split(&self.pool[o..o + l])?;
            n.eq_ignore_ascii_case(name).then(|| self.base + (o + n.len() + 1) as u32)
        })
    }

    /// The guest address of each entry, for `envp`.
    pub fn entry_addrs(&self, mut f: impl FnMut(u32)) {
        for (o, _) in self.entries() {
            f(self.base + o as u32);
        }
    }

    /// False when the pool is full.
    pub fn set(&mut self, name: &[u8], value: &[u8]) -> bool {
        let old = self.entries().find(|&(o, l)| split(&self.pool[o..o + l]).is_some_and(|(n, _)| n.eq_ignore_ascii_case(name)));
        if let Some((o, l)) = old {
            self.pool.copy_within(o + l + 1.., o);
        }
        let end = self.entries().last().map_or(0, |(o, l)| o + l + 1);
        let need = name.len() + 1 + value.len() + 2;
        if end + need > POOL {
            return false;
        }
        let mut at = end;
        for part in [name, b"=", value] {
            self.pool[at..at + part.len()].copy_from_slice(part);
            at += part.len();
        }
        self.pool[at] = 0;
        self.pool[at + 1] = 0;
        true
    }

    /// Lines of `NAME=VALUE` (the seed file a builder leaves on a disk); blank lines and `#` comments skipped.
    pub fn seed_text(&mut self, text: &[u8]) {
        for line in text.split(|&c| c == b'\n') {
            let line = line.strip_suffix(b"\r").unwrap_or(line);
            if line.first().is_none_or(|&c| c == b'#') {
                continue;
            }
            if let Some((n, v)) = split(line) {
                self.set(n, v);
            }
        }
    }

    /// All entries as NUL-terminated strings ended by a second NUL.
    pub fn bytes(&self) -> &[u8] {
        let n = self.entries().last().map_or(0, |(o, l)| o + l + 1) + 1;
        &self.pool[..n]
    }
}

impl Default for Env {
    fn default() -> Self {
        Env::new()
    }
}

/// A machine's persistent store.
pub trait Store {
    /// Put every variable the store holds into `env`.
    fn load(&mut self, env: &mut Env);
    /// Persist one variable `env` now holds (or, with `None`, one the stage removed); false when
    /// the store keeps no field for the name.
    fn save(&mut self, env: &Env, name: &[u8], value: &[u8]) -> bool;
}

/// A store that keeps nothing, for a machine whose variables live in RAM only.
pub struct Volatile;
impl Store for Volatile {
    fn load(&mut self, _env: &mut Env) {}
    fn save(&mut self, _env: &Env, _name: &[u8], _value: &[u8]) -> bool {
        false
    }
}

/// The Indy's NT block: a page in firmware-permanent RAM that survives a `WR_ST` restart and is
/// seeded from a file on the volume-header disk, so a power cycle returns to the seed. Layout:
/// magic `NTEV`, data length, checksum (the wrapping sum of the data bytes, negated), then
/// the `Env` bytes. The PROM's own NVRAM block is never written.
pub struct NvBlock<'a> {
    pub page: &'a mut [u8],
}

const MAGIC: [u8; 4] = *b"NTEV";

fn sum(b: &[u8]) -> u32 {
    b.iter().fold(0u32, |s, &c| s.wrapping_add(u32::from(c))).wrapping_neg()
}

impl NvBlock<'_> {
    /// The data when the block is intact.
    pub fn data(&self) -> Option<&[u8]> {
        let p = &*self.page;
        if p.len() < 12 || p[..4] != MAGIC {
            return None;
        }
        let len = u32::from_le_bytes(p[4..8].try_into().ok()?) as usize;
        let data = p.get(12..12 + len)?;
        (sum(data) == u32::from_le_bytes(p[8..12].try_into().ok()?)).then_some(data)
    }

    pub fn write(&mut self, env: &Env) -> bool {
        let data = env.bytes();
        if 12 + data.len() > self.page.len() {
            return false;
        }
        self.page[12..12 + data.len()].copy_from_slice(data);
        self.page[4..8].copy_from_slice(&(data.len() as u32).to_le_bytes());
        self.page[8..12].copy_from_slice(&sum(data).to_le_bytes());
        self.page[..4].copy_from_slice(&MAGIC);
        true
    }

    /// Load from the block when it is intact; false (nothing loaded) otherwise.
    pub fn restore(&self, env: &mut Env) -> bool {
        let Some(data) = self.data() else { return false };
        for e in data.split(|&c| c == 0).filter(|e| !e.is_empty()) {
            if let Some((n, v)) = split(e) {
                env.set(n, v);
            }
        }
        true
    }
}

impl Store for NvBlock<'_> {
    fn load(&mut self, env: &mut Env) {
        self.restore(env);
    }
    fn save(&mut self, env: &Env, _name: &[u8], _value: &[u8]) -> bool {
        self.write(env)
    }
}

/// Byte access to the Origin's Timekeeper NVRAM (offsets into its 32 KiB).
pub trait ByteMem {
    fn rd(&mut self, off: u32) -> u8;
    fn wr(&mut self, off: u32, v: u8);
}

struct Row {
    name: &'static str,
    off: u32,
    len: u32,
    default: &'static [u8],
}

const fn row(name: &'static str, off: u32, len: u32, default: &'static [u8]) -> Row {
    Row { name, off, len, default }
}

const REV: u32 = 0x000e;
const SUM: u32 = 0x04bc;
const RESTART: u32 = 0x046f;
const END: u32 = 0x7fd1;
const STORED_PARTITION: u32 = 0x7fcb;
const NETADDR: u32 = 0x0428;

/// The IO6 PROM's variable table, layout revision 4 (chips `platforms/ip27/prom-environment.md`).
/// Defaults are the table's; `netaddr` holds four raw bytes.
const ROWS: &[Row] = &[
    row("console", 0x000f, 2, b"d"),
    row("ConsolePath", 0x0011, 128, b"default"),
    row("SystemPartition", 0x0091, 128, b"dksc(0,1,8)"),
    row("OSLoader", 0x0111, 128, b"sash"),
    row("OSLoadFilename", 0x0191, 128, b"unix"),
    row("OSLoadOptions", 0x0211, 128, b""),
    row("pagecolor", 0x0291, 6, b""),
    row("dbaud", 0x0297, 5, b"9600"),
    row("dbgtty", 0x029c, 128, b"/dev/tty/ioc30"),
    row("diskless", 0x031c, 1, b"0"),
    row("TimeZone", 0x031d, 8, b"PST8PDT"),
    row("OSLoadPartition", 0x0325, 128, b"dksc(0,1,0)"),
    row("AutoLoad", 0x03a5, 1, b"N"),
    row("root", 0x03a6, 128, b"dks0d1s0"),
    row("diagmode", 0x0426, 2, b""),
    row("nogfxkbd", 0x042c, 1, b""),
    row("keybd", 0x042d, 5, b""),
    row("lang", 0x0432, 6, b""),
    row("passwd_key", 0x0438, 17, b""),
    row("netpasswd_key", 0x0449, 17, b""),
    row("scsiretries", 0x045a, 1, b""),
    row("volume", 0x045b, 3, b"80"),
    row("ef0mode", 0x045e, 6, b""),
    row("scsihostid", 0x0464, 2, b"00"),
    row("sgilogo", 0x0466, 1, b"y"),
    row("nogui", 0x0467, 1, b""),
    row("nonstop", 0x0468, 1, b"0"),
    row("fastmem", 0x0469, 1, b""),
    row("rbaud", 0x046a, 5, b"19200"),
    row("AltOSPath", 0x0477, 50, b""),
    row("rebound", 0x04bb, 1, b""),
    row("gConsoleIn", 0x34c0, 128, b"default"),
    row("gConsoleOut", 0x3540, 128, b"default"),
    row("ProbeAllScsi", 0x35c1, 1, b"n"),
    row("ProbeWhichScsi", 0x35c2, 128, b""),
    row("oldConsolePath", 0x3643, 128, b""),
    row("dbgname", 0x36f9, 128, b""),
    row("swap", 0x377c, 128, b""),
    row("RestorePartEnv", 0x37fc, 1, b"y"),
    row("dumpdev", 0x3885, 128, b""),
    row("tg0mode", 0x3905, 32, b""),
];

/// The Origin 200/2000 store: the M48T35's PROM environment behind its rotating-XOR checksum.
/// NT's `OSLOADER`, `OSLOADPARTITION`, `OSLOADFILENAME`, `OSLOADOPTIONS`, `SYSTEMPARTITION` and
/// `AUTOLOAD` are its fields of those names; `COUNTDOWN`, `FWSEARCHPATH`, `LASTKNOWNGOOD` and
/// `LOADIDENTIFIER` have none and stay in RAM.
pub struct Ip27Nvram<M: ByteMem> {
    pub m: M,
}

fn rotl8(v: u8, n: u32) -> u8 {
    v.rotate_left(n % 8)
}

impl<M: ByteMem> Ip27Nvram<M> {
    pub fn checksum(&mut self) -> u8 {
        let mut c = 0xa5u8;
        for p in REV..END {
            if p != SUM && p != RESTART {
                c ^= self.m.rd(p);
            }
            c = c.rotate_left(1);
        }
        c
    }

    /// Valid means revision 4 and a matching checksum (the PROM recomputes before it calls it bad).
    pub fn valid(&mut self) -> bool {
        self.m.rd(REV) == 4 && self.checksum() == self.m.rd(SUM)
    }

    fn field(&mut self, r: &Row, value: &[u8]) {
        for i in 0..r.len {
            self.m.wr(r.off + i, value.get(i as usize).copied().unwrap_or(0));
        }
    }

    /// The PROM's reinitialise: every row to its default, revision 4, `0xff` at `0x7fcb`.
    pub fn reinit(&mut self) {
        for r in ROWS {
            self.field(r, r.default);
        }
        for (i, b) in [192u8, 0, 2, 1].iter().enumerate() {
            self.m.wr(NETADDR + i as u32, *b);
        }
        self.m.wr(STORED_PARTITION, 0xff);
        self.m.wr(REV, 4);
        let c = self.checksum();
        self.m.wr(SUM, c);
    }

    fn native(name: &[u8]) -> Option<&'static Row> {
        ROWS.iter().find(|r| r.name.as_bytes().eq_ignore_ascii_case(name))
    }
}

impl<M: ByteMem> Store for Ip27Nvram<M> {
    fn load(&mut self, env: &mut Env) {
        if !self.valid() {
            self.reinit();
        }
        for r in ROWS {
            let mut v = [0u8; 128];
            let mut n = 0;
            while n < r.len as usize {
                let b = self.m.rd(r.off + n as u32);
                if b == 0 {
                    break;
                }
                v[n] = b;
                n += 1;
            }
            if n == 0 || !v[0].is_ascii() {
                continue;
            }
            if r.name == "AutoLoad" {
                env.set(r.name.as_bytes(), if v[0] == b'Y' || v[0] == b'y' { b"Yes" } else { b"No" });
            } else {
                env.set(r.name.as_bytes(), &v[..n]);
            }
        }
    }

    fn save(&mut self, _env: &Env, name: &[u8], value: &[u8]) -> bool {
        let Some(r) = Self::native(name) else { return false };
        let value = if r.name == "AutoLoad" { &value[..value.len().min(1)] } else { value };
        // a field holds its text and a NUL, except the one-byte flags
        if value.len() as u32 > if r.len == 1 { 1 } else { r.len - 1 } {
            return false;
        }
        let mut sum = self.m.rd(SUM);
        for i in 0..r.len {
            let new = match value.get(i as usize) {
                Some(&b) if r.name == "AutoLoad" => b.to_ascii_uppercase(),
                Some(&b) => b,
                None => 0,
            };
            let old = self.m.rd(r.off + i);
            if old != new {
                self.m.wr(r.off + i, new);
                sum ^= rotl8(old ^ new, END - (r.off + i));
            }
        }
        self.m.wr(SUM, sum);
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Mem(std::vec::Vec<u8>);
    impl ByteMem for Mem {
        fn rd(&mut self, off: u32) -> u8 {
            self.0[off as usize]
        }
        fn wr(&mut self, off: u32, v: u8) {
            self.0[off as usize] = v;
        }
    }

    fn nv() -> Ip27Nvram<Mem> {
        Ip27Nvram { m: Mem(std::vec![0; 0x8000]) }
    }

    #[test]
    fn names_are_case_insensitive_and_a_set_replaces() {
        let mut e = Env::new();
        assert!(e.set(b"OSLOADER", b"a"));
        assert!(e.set(b"Other", b"b"));
        assert!(e.set(b"osloader", b"ccc"));
        assert_eq!(e.get(b"OsLoader"), Some(&b"ccc"[..]));
        assert_eq!(e.iter().count(), 2);
        e.link(0x1000);
        assert_eq!(e.bytes(), b"Other=b\0osloader=ccc\0\0");
        assert_eq!(e.ptr(b"other"), Some(e.base + 6));
    }

    #[test]
    fn the_pool_refuses_what_does_not_fit() {
        let mut e = Env::new();
        assert!(!e.set(b"X", &[b'a'; 3000]));
        assert!(e.get(b"X").is_none());
    }

    #[test]
    fn seed_text_skips_blanks_and_comments() {
        let mut e = Env::new();
        e.seed_text(b"# nt\r\nA=1\r\n\nB=two=2\n");
        assert_eq!(e.get(b"a"), Some(&b"1"[..]));
        assert_eq!(e.get(b"b"), Some(&b"two=2"[..]));
    }

    #[test]
    fn the_nt_block_round_trips_and_a_flipped_bit_voids_it() {
        let mut e = Env::new();
        e.set(b"SYSTEMPARTITION", b"scsi(0)disk(1)rdisk(0)partition(1)");
        let mut page = std::vec![0u8; 256];
        let mut b = NvBlock { page: &mut page };
        assert!(b.data().is_none());
        assert!(b.write(&e));
        let mut back = Env::new();
        assert!(b.restore(&mut back));
        assert_eq!(back.get(b"systempartition"), e.get(b"SYSTEMPARTITION"));
        b.page[20] ^= 1;
        assert!(b.data().is_none());
    }

    #[test]
    fn a_blank_nvram_is_reinitialised_to_the_proms_defaults() {
        let mut n = nv();
        assert!(!n.valid());
        let mut e = Env::new();
        n.load(&mut e);
        assert!(n.valid());
        assert_eq!(e.get(b"OSLoader"), Some(&b"sash"[..]));
        assert_eq!(e.get(b"AutoLoad"), Some(&b"No"[..]));
        assert_eq!(n.m.0[0x7fcb], 0xff);
    }

    #[test]
    fn a_write_keeps_the_checksum_the_full_loop_computes() {
        let mut n = nv();
        n.reinit();
        let e = Env::new();
        assert!(n.save(&e, b"osloader", b"scsi(0)disk(1)rdisk(0)partition(1)\\os\\winnt40\\osloader.exe"));
        assert!(n.save(&e, b"AutoLoad", b"yes"));
        assert!(n.save(&e, b"SystemPartition", b"x"));
        assert!(n.valid(), "incremental checksum disagrees with the loop");
        let mut back = Env::new();
        n.load(&mut back);
        assert_eq!(back.get(b"OSLOADER"), Some(&b"scsi(0)disk(1)rdisk(0)partition(1)\\os\\winnt40\\osloader.exe"[..]));
        assert_eq!(back.get(b"autoload"), Some(&b"Yes"[..]));
    }

    #[test]
    fn a_name_with_no_field_or_a_value_too_long_is_not_persisted() {
        let mut n = nv();
        n.reinit();
        let e = Env::new();
        assert!(!n.save(&e, b"LASTKNOWNGOOD", b"True"));
        assert!(!n.save(&e, b"OSLoadFilename", &[b'a'; 200]));
        assert!(n.valid());
    }

    #[test]
    fn a_checksum_flip_in_the_restart_block_does_not_matter() {
        let mut n = nv();
        n.reinit();
        n.m.0[0x046f] = 0x55;
        assert!(n.valid());
    }
}
