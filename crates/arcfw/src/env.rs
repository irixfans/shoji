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

    /// The value up to its first `;`: ARC keeps several alternatives in one variable, newest first, and NT's Setup writes
    /// `new;old` (`OSLOADER=...\osloader.exe;sash`), which a boot picks the first of.
    pub fn first(&self, name: &[u8]) -> Option<&[u8]> {
        self.get(name).map(|v| v.split(|&c| c == b';').next().unwrap_or(v))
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

/// A busy wait, a trait rather than a fn pointer so a firmware layer's statics stay free of initialised RAM data.
pub trait Wait {
    fn wait_us(&mut self, us: u32);
}

/// A store whose saves each start a flash program cycle that a second save must not interrupt (the O2's AT29C040A takes
/// 10 ms from the last byte): `wait` runs after every save for `FLASH_CYCLE_US`.
pub struct Paced<S, W> {
    pub inner: S,
    pub wait: W,
}

/// The AT29C040A's 10 ms write cycle plus a millisecond of margin.
pub const FLASH_CYCLE_US: u32 = 11_000;

impl<S: Store, W: Wait> Store for Paced<S, W> {
    fn load(&mut self, env: &mut Env) {
        self.inner.load(env);
    }
    fn save(&mut self, env: &Env, name: &[u8], value: &[u8]) -> bool {
        let saved = self.inner.save(env, name, value);
        self.wait.wait_us(FLASH_CYCLE_US);
        saved
    }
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
    /// The block at physical `page`, through KSEG1 as the stage uses it.
    ///
    /// # Safety
    /// `page` to `page + size` is RAM below 512 MiB that nothing else borrows.
    pub unsafe fn at(page: u32, size: u32) -> Self {
        NvBlock { page: unsafe { core::slice::from_raw_parts_mut((0xa000_0000 | page) as usize as *mut u8, size as usize) } }
    }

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
/// NT's `AUTOLOAD` is its field of that name. NT's values for [`IRIX_BOOT_ROWS`] stay in RAM, as do `COUNTDOWN`,
/// `FWSEARCHPATH`, `LASTKNOWNGOOD` and `LOADIDENTIFIER`, which have no field.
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

    /// Stores one byte and moves the checksum by the change, as the PROM's own writers do. A store that was not valid stays so.
    pub fn store_byte(&mut self, off: u32, v: u8) {
        let old = self.m.rd(off);
        self.m.wr(off, v);
        if (REV..END).contains(&off) && off != SUM && off != RESTART {
            let sum = self.m.rd(SUM) ^ rotl8(old ^ v, END - off);
            self.m.wr(SUM, sum);
        }
    }

    fn native(name: &[u8]) -> Option<&'static Row> {
        ROWS.iter().find(|r| r.name.as_bytes().eq_ignore_ascii_case(name))
    }

    /// Whether the PROM's table has a row for `name`.
    pub fn has_row(name: &[u8]) -> bool {
        Self::native(name).is_some()
    }

    /// Every row not named in `skip` that holds text into `env`. The caller has checked `valid`.
    pub fn load_rows(&mut self, env: &mut Env, skip: &[&str]) {
        for r in ROWS.iter().filter(|r| !skip.iter().any(|s| s.eq_ignore_ascii_case(r.name))) {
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
}

impl<M: ByteMem> Store for Ip27Nvram<M> {
    fn load(&mut self, env: &mut Env) {
        if !self.valid() {
            self.reinit();
        }
        self.load_rows(env, IRIX_BOOT_ROWS);
    }

    fn save(&mut self, _env: &Env, name: &[u8], value: &[u8]) -> bool {
        let Some(r) = Self::native(name).filter(|_| !irix_boots_from(name)) else { return false };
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

/// The rows IRIX and SGI's PROM boot from. NT's values would send their autoboot to NT's paths, and `derive_boot` rebuilds NT's from the disk.
pub const IRIX_BOOT_ROWS: &[&str] = &["OSLoader", "SystemPartition", "OSLoadPartition", "OSLoadFilename", "OSLoadOptions"];

fn irix_boots_from(name: &[u8]) -> bool {
    IRIX_BOOT_ROWS.iter().any(|r| r.as_bytes().eq_ignore_ascii_case(name))
}

/// The Origin 300 family's environment: the PROM's rows in the base I/O NVRAM (chips `software/firmware/ip35/prom-environment.md`) except
/// [`IRIX_BOOT_ROWS`], and a RAM page for the rest. A table the PROM has not made valid is left alone, as the PROM reinitialises it.
pub struct NvAndPage<'a, M: ByteMem> {
    pub nv: Ip27Nvram<M>,
    pub page: NvBlock<'a>,
}

impl<M: ByteMem> Store for NvAndPage<'_, M> {
    fn load(&mut self, env: &mut Env) {
        self.page.restore(env);
        if self.nv.valid() {
            self.nv.load_rows(env, IRIX_BOOT_ROWS);
        }
    }

    /// The page keeps the whole environment; a name with a row also goes to the table. False, and nothing stored, when the table is valid and
    /// the row cannot hold the value (a read would otherwise answer with the row's old text).
    fn save(&mut self, env: &Env, name: &[u8], value: &[u8]) -> bool {
        if Ip27Nvram::<M>::has_row(name) && !irix_boots_from(name) && self.nv.valid() && !self.nv.save(env, name, value) {
            return false;
        }
        self.page.write(env)
    }
}

/// The names a store of `NAME=VALUE` strings keeps NT's values for [`IRIX_BOOT_ROWS`] under, in the same order.
const NT_BOOT_NAMES: &[&str] = &["nt_OSLoader", "nt_SystemPartition", "nt_OSLoadPartition", "nt_OSLoadFilename", "nt_OSLoadOptions"];

/// The name NT's `name` is stored under on the O2, whose environment has room for NT's boot paths beside IRIX's.
pub fn stored_name(name: &[u8]) -> &[u8] {
    IRIX_BOOT_ROWS.iter().position(|r| r.as_bytes().eq_ignore_ascii_case(name)).map_or(name, |i| NT_BOOT_NAMES[i].as_bytes())
}

/// The O2's environment with NT's boot paths under [`stored_name`], so the ones IRIX boots from stay the user's.
pub struct NtApart<S>(pub S);

impl<S: Store> Store for NtApart<S> {
    fn load(&mut self, env: &mut Env) {
        self.0.load(env);
        for (sgi, nt) in IRIX_BOOT_ROWS.iter().zip(NT_BOOT_NAMES) {
            let mut v = [0u8; 224];
            let n = env.get(nt.as_bytes()).map_or(0, |s| {
                let n = s.len().min(v.len());
                v[..n].copy_from_slice(&s[..n]);
                n
            });
            env.set(sgi.as_bytes(), &v[..n]);
        }
    }
    fn save(&mut self, env: &Env, name: &[u8], value: &[u8]) -> bool {
        self.0.save(env, stored_name(name), value)
    }
}

/// The O2's boot flash, read a byte at a time and programmed a 256-byte sector at a time.
pub trait Flash {
    fn rd(&mut self, off: u32) -> u8;
    /// Erase and program the sector at `off` (a multiple of 256); false when it does not read back.
    fn program(&mut self, off: u32, sector: &[u8; 256]) -> bool;
}

/// The O2 PROM's `env` segment: header and body each sum to zero as big-endian words, in a 0x400-byte
/// slot at 0x4000; a name already stored keeps its spelling, which the PROM matches exactly.
pub struct O2Env<F: Flash> {
    pub f: F,
}

const SEG_AT: u32 = 0x4000;
const SLOT: usize = 0x400;
const SEG_LEN: usize = 0x3f0;
const HDR: usize = 0x40;
const SHDR: u32 = 0x5348_4452;
/// The PROM's defaults for a flash with no (or a damaged) segment.
const O2_DEFAULTS: &[&[u8]] = &[
    b"AutoLoad=Yes", b"console=g", b"diskless=0", b"dbaud=9600", b"volume=80", b"sgilogo=y",
    b"monitor=h", b"TimeZone=PST8PDT", b"netaddr=192.0.2.1", b"crt_option=1",
];

fn be(seg: &[u8], at: usize) -> u32 {
    u32::from_be_bytes([seg[at], seg[at + 1], seg[at + 2], seg[at + 3]])
}

fn words(seg: &[u8], from: usize, to: usize) -> u32 {
    (from..to).step_by(4).fold(0u32, |a, i| a.wrapping_add(be(seg, i)))
}

/// Recompute the two balancing words.
fn seal(seg: &mut [u8; SLOT]) {
    seg[HDR - 4..HDR].fill(0);
    let h = words(seg, 0, HDR).wrapping_neg();
    seg[HDR - 4..HDR].copy_from_slice(&h.to_be_bytes());
    seg[SEG_LEN - 4..SEG_LEN].fill(0);
    let b = words(seg, HDR, SEG_LEN).wrapping_neg();
    seg[SEG_LEN - 4..SEG_LEN].copy_from_slice(&b.to_be_bytes());
}

fn seg_valid(seg: &[u8; SLOT]) -> bool {
    be(seg, 8) == SHDR && be(seg, 12) as usize == SEG_LEN && words(seg, 0, HDR) == 0 && words(seg, HDR, SEG_LEN) == 0
}

/// The strings of the body as (start, end) offsets, the end before the NUL.
fn strings(seg: &[u8; SLOT]) -> impl Iterator<Item = (usize, usize)> + '_ {
    let mut at = HDR;
    core::iter::from_fn(move || {
        if at >= SEG_LEN - 4 || seg[at] == 0 {
            return None;
        }
        let start = at;
        while at < SEG_LEN - 4 && seg[at] != 0 {
            at += 1;
        }
        let e = (start, at);
        at += 1;
        Some(e)
    })
}

/// Rewrite the body from `parts` (each a whole `NAME=VALUE`), sealed; false when it does not fit.
fn rebuild(seg: &mut [u8; SLOT], parts: &[&[u8]]) -> bool {
    let need: usize = parts.iter().map(|p| p.len() + 1).sum::<usize>() + 1;
    if HDR + need > SEG_LEN - 4 {
        return false;
    }
    seg[HDR..SEG_LEN - 4].fill(0);
    let mut at = HDR;
    for p in parts {
        seg[at..at + p.len()].copy_from_slice(p);
        at += p.len() + 1;
    }
    seal(seg);
    true
}

impl<F: Flash> O2Env<F> {
    fn read_slot(&mut self) -> [u8; SLOT] {
        let mut seg = [0u8; SLOT];
        for (i, b) in seg.iter_mut().enumerate() {
            *b = self.f.rd(SEG_AT + i as u32);
        }
        seg
    }

    /// The slot goes back a sector at a time; the bytes after the segment stay erased.
    fn write_slot(&mut self, seg: &[u8; SLOT]) -> bool {
        let mut out = [0xffu8; SLOT];
        out[..SEG_LEN].copy_from_slice(&seg[..SEG_LEN]);
        (0..SLOT / 256).all(|i| {
            let s: &[u8; 256] = out[256 * i..256 * i + 256].try_into().expect("a sector");
            let off = SEG_AT + 256 * i as u32;
            (0..256).all(|j| self.f.rd(off + j) == s[j as usize]) || self.f.program(off, s)
        })
    }

    /// The PROM's own segment for a flash that has none.
    fn fresh() -> [u8; SLOT] {
        let mut seg = [0u8; SLOT];
        seg[8..12].copy_from_slice(&SHDR.to_be_bytes());
        seg[12..16].copy_from_slice(&(SEG_LEN as u32).to_be_bytes());
        seg[0x10] = 3;
        seg[0x11] = 4;
        seg[0x14..0x17].copy_from_slice(b"env");
        seg[0x34..0x38].copy_from_slice(b"v1.0");
        rebuild(&mut seg, O2_DEFAULTS);
        seg
    }
}

impl<F: Flash> Store for O2Env<F> {
    fn load(&mut self, env: &mut Env) {
        let mut seg = self.read_slot();
        if !seg_valid(&seg) {
            seg = Self::fresh();
            self.write_slot(&seg);
        }
        for (s, e) in strings(&seg) {
            if let Some((n, v)) = split(&seg[s..e]) {
                env.set(n, v);
            }
        }
    }

    fn save(&mut self, _env: &Env, name: &[u8], value: &[u8]) -> bool {
        let seg = self.read_slot();
        if !seg_valid(&seg) {
            return false;
        }
        let mut kept: [&[u8]; 48] = [&[]; 48];
        let mut n = 0;
        let mut spelled = [0u8; 160];
        let mut sp = 0;
        for (s, e) in strings(&seg) {
            let Some((have, _)) = split(&seg[s..e]) else { continue };
            if have.eq_ignore_ascii_case(name) {
                // keep the stored spelling
                if have.len() <= 63 && sp == 0 {
                    spelled[..have.len()].copy_from_slice(have);
                    sp = have.len();
                }
            } else if n < kept.len() {
                kept[n] = &seg[s..e];
                n += 1;
            }
        }
        let mut entry = [0u8; 224];
        let name = if sp != 0 { &spelled[..sp] } else { name };
        let len = name.len() + 1 + value.len();
        if len > entry.len() {
            return false;
        }
        entry[..name.len()].copy_from_slice(name);
        entry[name.len()] = b'=';
        entry[name.len() + 1..len].copy_from_slice(value);
        if !value.is_empty() {
            kept[n] = &entry[..len];
            n += 1;
        }
        let mut next = seg;
        if !rebuild(&mut next, &kept[..n]) {
            return false;
        }
        self.write_slot(&next)
    }
}

#[cfg(test)]
pub(crate) mod tests {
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

    /// The part's side of a save: refused while a program cycle runs (stock prints NO VALID FLASH SEGMENT), else stored.
    struct Part<'a> {
        now: &'a std::cell::Cell<u64>,
        busy_until: u64,
        stored: std::vec::Vec<std::vec::Vec<u8>>,
        refused: u32,
    }
    impl Store for Part<'_> {
        fn load(&mut self, _: &mut Env) {}
        fn save(&mut self, _: &Env, name: &[u8], _: &[u8]) -> bool {
            if self.now.get() < self.busy_until {
                self.refused += 1;
                return false;
            }
            self.busy_until = self.now.get() + 10_000;
            self.stored.push(name.to_vec());
            true
        }
    }

    struct Clock<'a>(&'a std::cell::Cell<u64>);
    impl Wait for Clock<'_> {
        fn wait_us(&mut self, us: u32) {
            self.0.set(self.0.get() + u64::from(us));
        }
    }

    #[test]
    fn back_to_back_saves_each_find_the_flash_idle() {
        let now = std::cell::Cell::new(0);
        let mut store = Paced { inner: Part { now: &now, busy_until: 0, stored: std::vec![], refused: 0 }, wait: Clock(&now) };
        let env = Env::new();
        let names: [&[u8]; 6] = [b"SYSTEMPARTITION", b"OSLOADER", b"OSLOADPARTITION", b"OSLOADFILENAME", b"OSLOADOPTIONS", b"AUTOLOAD"];
        for n in names {
            assert!(store.save(&env, n, b"v"), "{} found the part busy", core::str::from_utf8(n).unwrap());
        }
        assert_eq!(store.inner.stored.len(), names.len());
        assert_eq!(store.inner.refused, 0);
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
        assert_eq!(e.get(b"root"), Some(&b"dks0d1s0"[..]));
        assert_eq!(e.get(b"AutoLoad"), Some(&b"No"[..]));
        assert_eq!(n.m.0[0x7fcb], 0xff);
    }

    #[test]
    fn a_write_keeps_the_checksum_the_full_loop_computes() {
        let mut n = nv();
        n.reinit();
        let e = Env::new();
        assert!(n.save(&e, b"dbgname", b"bootp()host:/unix"));
        assert!(n.save(&e, b"AutoLoad", b"yes"));
        assert!(n.save(&e, b"root", b"x"));
        assert!(n.valid(), "incremental checksum disagrees with the loop");
        let mut back = Env::new();
        n.load(&mut back);
        assert_eq!(back.get(b"dbgname"), Some(&b"bootp()host:/unix"[..]));
        assert_eq!(back.get(b"autoload"), Some(&b"Yes"[..]));
    }

    #[test]
    fn a_stored_byte_moves_the_checksum_as_the_full_loop_does() {
        let mut n = nv();
        n.reinit();
        for (off, v) in [(0x3883, 2), (0x0f, 0x5a), (0x7fd0, 1), (0x7fd1, 9), (SUM, 7), (RESTART, 3)] {
            n.store_byte(off, v);
            assert_eq!(n.m.0[off as usize], v);
            if off == SUM {
                n.m.0[SUM as usize] = n.checksum();
            }
            assert!(n.valid(), "after {off:#x}");
        }
    }

    #[test]
    fn a_name_with_no_field_or_a_value_too_long_is_not_persisted() {
        let mut n = nv();
        n.reinit();
        let e = Env::new();
        assert!(!n.save(&e, b"LASTKNOWNGOOD", b"True"));
        assert!(!n.save(&e, b"dbgname", &[b'a'; 200]));
        assert!(n.valid());
    }

    #[test]
    fn a_checksum_flip_in_the_restart_block_does_not_matter() {
        let mut n = nv();
        n.reinit();
        n.m.0[0x046f] = 0x55;
        assert!(n.valid());
    }

    const PATH: &[u8] = b"scsi(0)disk(1)rdisk(0)partition(1)\\os\\winnt40\\osloader.exe";

    #[test]
    fn a_name_with_a_row_survives_a_power_cycle_and_one_without_stays_in_the_page() {
        let mut n = nv();
        n.reinit();
        let mut page = std::vec![0u8; 2048];
        let mut s = NvAndPage { nv: n, page: NvBlock { page: &mut page } };
        let mut env = Env::new();
        s.load(&mut env);
        assert!(env.set(b"TimeZone", b"EST5EDT") && env.set(b"COUNTDOWN", b"7"));
        assert!(s.save(&env, b"TimeZone", b"EST5EDT"));
        assert!(s.save(&env, b"COUNTDOWN", b"7"));
        // a power cycle keeps the table and brings the page back zeroed
        let NvAndPage { nv, .. } = s;
        let mut cold = std::vec![0u8; 2048];
        let mut s = NvAndPage { nv, page: NvBlock { page: &mut cold } };
        let mut back = Env::new();
        s.load(&mut back);
        assert_eq!(back.get(b"timezone"), Some(&b"EST5EDT"[..]));
        assert_eq!(back.get(b"COUNTDOWN"), None);
        assert!(s.nv.valid(), "the PROM's checksum still holds");
    }

    #[test]
    fn the_rows_irix_boots_from_are_left_as_the_prom_has_them() {
        let mut n = nv();
        n.reinit();
        let mut page = std::vec![0u8; 2048];
        let mut s = NvAndPage { nv: n, page: NvBlock { page: &mut page } };
        let mut env = Env::new();
        for name in IRIX_BOOT_ROWS {
            env.set(name.as_bytes(), PATH);
            assert!(s.save(&env, name.as_bytes(), PATH), "{name}");
        }
        let mut rows = Env::new();
        s.nv.load_rows(&mut rows, &[]);
        assert_eq!(rows.get(b"OSLoader"), Some(&b"sash"[..]));
        assert_eq!(rows.get(b"SystemPartition"), Some(&b"dksc(0,1,8)"[..]));
        let mut cold = std::vec![0u8; 2048];
        let NvAndPage { nv, .. } = s;
        let mut s = NvAndPage { nv, page: NvBlock { page: &mut cold } };
        let mut back = Env::new();
        back.set(b"OSLOADER", PATH);
        s.load(&mut back);
        assert_eq!(back.get(b"OSLOADER"), Some(PATH), "the PROM's sash does not replace the loader NT derived");
    }

    #[test]
    fn a_table_the_prom_has_not_made_valid_is_never_written() {
        let mut page = std::vec![0u8; 2048];
        let mut s = NvAndPage { nv: nv(), page: NvBlock { page: &mut page } };
        let mut env = Env::new();
        env.set(b"TimeZone", b"EST5EDT");
        s.load(&mut env);
        assert!(s.save(&env, b"TimeZone", b"EST5EDT"));
        assert!(s.nv.m.0.iter().all(|&b| b == 0), "no reinitialise and no row");
        let mut back = Env::new();
        s.load(&mut back);
        assert_eq!(back.get(b"TimeZone"), Some(&b"EST5EDT"[..]), "the page still has it");
    }

    #[test]
    fn a_value_longer_than_its_row_is_refused_and_nothing_is_stored() {
        let mut n = nv();
        n.reinit();
        let mut page = std::vec![0u8; 2048];
        let mut s = NvAndPage { nv: n, page: NvBlock { page: &mut page } };
        let long = [b'x'; 40];
        let mut env = Env::new();
        env.set(b"TimeZone", &long);
        assert!(!s.save(&env, b"TimeZone", &long));
        assert!(s.page.data().is_none(), "the page was not written either");
        let mut cold = Env::new();
        s.nv.load_rows(&mut cold, &[]);
        assert_eq!(cold.get(b"TimeZone"), Some(&b"PST8PDT"[..]), "the row keeps what the PROM put there");
        assert!(s.nv.valid());
    }

    pub(crate) struct Flash512(pub std::vec::Vec<u8>, pub std::vec::Vec<u32>);
    impl Flash for Flash512 {
        fn rd(&mut self, off: u32) -> u8 {
            self.0[off as usize]
        }
        fn program(&mut self, off: u32, sector: &[u8; 256]) -> bool {
            self.0[off as usize..off as usize + 256].copy_from_slice(sector);
            self.1.push(off);
            true
        }
    }

    fn o2(fill: u8) -> O2Env<Flash512> {
        O2Env { f: Flash512(std::vec![fill; 0x80000], std::vec![]) }
    }

    #[test]
    fn a_blank_flash_gets_the_proms_segment_and_the_defaults() {
        let mut n = o2(0xff);
        let mut e = Env::new();
        n.load(&mut e);
        assert_eq!(n.f.1, [0x4000, 0x4100, 0x4200, 0x4300]);
        assert_eq!(e.get(b"AutoLoad"), Some(&b"Yes"[..]));
        assert_eq!(e.get(b"netaddr"), Some(&b"192.0.2.1"[..]));
        let seg = n.read_slot();
        assert!(seg_valid(&seg));
        // the PROM's own header sum and body sum for these defaults
        assert_eq!(be(&seg, 0x3c), 0xce14_138e);
        assert_eq!(be(&seg, SEG_LEN - 4), 0xc11f_b2ba);
        assert!(n.f.0[0x43f0..0x4400].iter().all(|&b| b == 0xff));
    }

    #[test]
    fn a_valid_segment_is_read_and_not_rewritten() {
        let mut n = o2(0xff);
        n.load(&mut Env::new());
        n.f.1.clear();
        let mut e = Env::new();
        n.load(&mut e);
        assert!(n.f.1.is_empty());
        assert_eq!(e.get(b"console"), Some(&b"g"[..]));
    }

    #[test]
    fn a_damaged_segment_is_replaced() {
        let mut n = o2(0xff);
        n.load(&mut Env::new());
        n.f.0[0x4050] ^= 1;
        let mut e = Env::new();
        n.load(&mut e);
        assert!(seg_valid(&n.read_slot()));
        assert_eq!(e.get(b"AutoLoad"), Some(&b"Yes"[..]));
    }

    #[test]
    fn a_save_adds_nt_names_keeps_spelling_and_rewrites_only_what_changed() {
        let mut n = o2(0xff);
        n.load(&mut Env::new());
        n.f.1.clear();
        let e = Env::new();
        assert!(n.save(&e, b"OSLOADER", b"scsi(0)disk(1)rdisk(0)partition(1)\\os\\winnt40\\osloader.exe"));
        assert!(n.save(&e, b"AUTOLOAD", b"No"));
        assert!(n.save(&e, b"dbaud", b""));
        assert!(seg_valid(&n.read_slot()));
        let mut back = Env::new();
        n.load(&mut back);
        assert_eq!(back.get(b"osloader"), Some(&b"scsi(0)disk(1)rdisk(0)partition(1)\\os\\winnt40\\osloader.exe"[..]));
        assert_eq!(back.get(b"AutoLoad"), Some(&b"No"[..]));
        assert!(back.get(b"dbaud").is_none());
        assert!(back.iter().any(|(n, _)| n == b"AutoLoad"), "stored spelling kept");
        assert!(!back.iter().any(|(n, _)| n == b"AUTOLOAD"));
        // the sectors past the body are untouched
        assert!(n.f.1.iter().all(|&o| (0x4000..0x4400).contains(&o)));
    }

    #[test]
    fn a_body_that_does_not_fit_is_refused_and_leaves_the_flash_alone() {
        let mut n = o2(0xff);
        n.load(&mut Env::new());
        let e = Env::new();
        let mut refused = false;
        for k in 0..6 {
            let name = std::format!("V{k}");
            let before = n.f.0.clone();
            if !n.save(&e, name.as_bytes(), &[b'a'; 200]) {
                assert_eq!(n.f.0, before);
                refused = true;
                break;
            }
        }
        assert!(refused);
        assert!(seg_valid(&n.read_slot()));
    }
}
