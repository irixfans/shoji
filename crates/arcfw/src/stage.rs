//! The stage's state and the ARC calls over it, as safe Rust on slices. The firmware vector's
//! `extern "C"` shims (in the front-ends) turn guest pointers into slices and call these.
use core::fmt::{self, Write};
use core::mem::offset_of;

use crate::coff::{self, Image, LoadError};
use crate::devsvc::RamMap;
use crate::disk::{self, Disk, Extent, MAX_SECTOR};
use crate::env::{Env, Store};
use crate::fat;
use crate::iso;
use crate::memdesc::MemMap;
use crate::status::*;
use crate::tree::{self, Tree};

/// What a machine gives the stage: a console, a clock, its disks and RAM.
pub trait Platform {
    /// A byte to the console, as is.
    fn put(&mut self, b: u8);
    /// A console byte if one is waiting.
    fn get(&mut self) -> Option<u8>;
    /// Milliseconds since the stage started; must not wrap during a boot.
    fn millis(&mut self) -> u64;
    fn ndisks(&self) -> usize;
    fn disk(&mut self, i: usize) -> &mut dyn Disk;
    /// The RAM the machine has, for the memory list.
    fn ram_map(&mut self) -> RamMap;
    /// Writable RAM at a physical address for a program load; `None` outside RAM.
    fn ram(&mut self, phys: u32, len: u32) -> Option<&'static mut [u8]>;
    fn flush_caches(&mut self) {}
    /// The calendar time, if the machine has a clock.
    fn rtc(&mut self) -> Option<Time> {
        None
    }
    /// Leave the stage for the reason ARC's `Halt`, `PowerDown`, `Restart` or `Reboot` names.
    /// What each means is the machine's; the default stops.
    fn exit(&mut self, _why: Exit) -> ! {
        loop {}
    }
    /// A byte to an ARC console: 8-bit CSI (0x9b) becomes `ESC [`, which a serial terminal wants.
    /// A graphics console overrides this.
    fn put_arc(&mut self, b: u8) {
        if b == 0x9b {
            self.put(0x1b);
            self.put(b'[');
        } else {
            self.put(b);
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Time {
    pub year: u16,
    pub month: u16,
    pub day: u16,
    pub hour: u16,
    pub minute: u16,
    pub second: u16,
}

/// A `fmt::Write` onto the console, with `\n` as CR LF.
pub struct Out<'a>(pub &'a mut dyn Platform);
impl fmt::Write for Out<'_> {
    fn write_str(&mut self, s: &str) -> fmt::Result {
        for b in s.bytes() {
            if b == b'\n' {
                self.0.put(b'\r');
            }
            self.0.put(b);
        }
        Ok(())
    }
}

/// A fixed-size `fmt::Write` buffer.
pub struct Buf<const N: usize> {
    b: [u8; N],
    n: usize,
}
impl<const N: usize> Buf<N> {
    pub const fn new() -> Self {
        Buf { b: [0; N], n: 0 }
    }
    pub fn as_bytes(&self) -> &[u8] {
        &self.b[..self.n]
    }
}
impl<const N: usize> Default for Buf<N> {
    fn default() -> Self {
        Self::new()
    }
}
impl<const N: usize> fmt::Write for Buf<N> {
    fn write_str(&mut self, s: &str) -> fmt::Result {
        if self.n + s.len() > N {
            return Err(fmt::Error);
        }
        self.b[self.n..self.n + s.len()].copy_from_slice(s.as_bytes());
        self.n += s.len();
        Ok(())
    }
}

/// repr(u32) keeps Free's tag zero, so a zeroed file table starts all free.
#[derive(Clone, Copy)]
#[repr(u32)]
enum Kind {
    Free,
    ConsoleIn,
    ConsoleOut,
    Raw { disk: u8, ext: Extent, typ: u8 },
    Fat { vol: u8, typ: u8, ent: fat::Ent },
    Iso { ent: iso::Ent },
}

#[derive(Clone, Copy)]
struct File {
    kind: Kind,
    pos: u64,
}

const MAX_FILES: usize = 16;
const MAX_VOLS: usize = 4;
const FREE: File = File { kind: Kind::Free, pos: 0 };

/// All-zero is an unused slot, so the stage stays out of the initialised data.
struct FatSlot {
    used: bool,
    disk: usize,
    vol: fat::Vol,
}
const NO_FAT: FatSlot = FatSlot { used: false, disk: 0, vol: fat::Vol::EMPTY };

/// What `GetFileInformation` reports.
pub struct Info {
    pub start: u64,
    pub end: u64,
    pub cur: u64,
    /// ARC peripheral type of the device the file is on.
    pub typ: u32,
}

/// Why the stage is being left.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Exit {
    Halt,
    PowerDown,
    Restart,
    Reboot,
    Interactive,
}

/// What the Indigo2 and Indy PROM's Restart shows before it restarts (chips platforms/ip22/restart-halt-and-power-off.md).
pub const OKAY_TO_POWER_OFF: &[u8] = b"\r\nOkay to power off the system now. Press any key to restart.\r\n";

/// The PROM's Restart dialog: the line, then a wait for a key. That it waits is inferred, not read.
pub fn restart_dialog(mut put: impl FnMut(u8), mut get: impl FnMut() -> Option<u8>) {
    OKAY_TO_POWER_OFF.iter().for_each(|&b| put(b));
    while get().is_none() {}
}

/// Where the stage's firmware regions are, for the memory list.
pub struct Layout {
    pub ram_pages: u32,
    /// RAM past this page is not offered: `memdesc::RAM_CAP_PAGES`, or `KSEG0_CAP_PAGES` for a machine that describes more. Every
    /// machine sets it; EMPTY holds zero so the static stays in .bss.
    pub ram_cap_pages: u32,
    /// `(first page, end page, type)`, sorted: the exception and parameter pages, the stage's own
    /// code, data and stack, and what must outlive the boot.
    pub fixed: [(u32, u32, u32); 8],
    pub nfixed: usize,
    /// `(first page, pages)` of free RAM beyond the first block, on another node: `(0, 0)` for none.
    pub extra: (u32, u32),
}

impl Layout {
    pub const EMPTY: Layout = Layout { ram_pages: 0, ram_cap_pages: 0, fixed: [(0, 0, 0); 8], nfixed: 0, extra: (0, 0) };

    /// Adds `(first page, end page, type)` to `fixed` in its sorted place. False, with the layout unchanged, when the list is full,
    /// the region is empty or past the RAM, or it overlaps one already there.
    pub fn keep(&mut self, region: (u32, u32, u32)) -> bool {
        let (lo, hi, _) = region;
        let at = self.fixed[..self.nfixed].partition_point(|r| r.0 < lo);
        let clear = (at == 0 || self.fixed[at - 1].1 <= lo) && (at == self.nfixed || hi <= self.fixed[at].0);
        if self.nfixed == self.fixed.len() || lo >= hi || hi > self.ram_pages || !clear {
            return false;
        }
        self.fixed.copy_within(at..self.nfixed, at + 1);
        self.fixed[at] = region;
        self.nfixed += 1;
        true
    }
}

const SETUPLDR: &[u8] = b"\\mips\\setupldr";
const ARCINST: &[u8] = b"\\mips\\arcinst.exe";
const ARG_BYTES: usize = 1024;
const ARGS: usize = 16;
const ENVP: usize = 48;

pub struct Stage {
    pub tree: Tree,
    pub env: Env,
    pub mem: MemMap,
    pub layout: Layout,
    /// `(first page, pages)` of free RAM on up to two nodes past the one `layout.extra` names: `(0, 0)` for none.
    pub more_ram: [(u32, u32); 2],
    files: [File; MAX_FILES],
    pending: Option<u8>,
    scratch: [u8; MAX_SECTOR],
    fats: [FatSlot; MAX_VOLS],
    pub(crate) next_fat: usize,
    iso_disk: usize,
    iso_mounted: bool,
    iso: iso::Iso,
    loaded: Option<(u32, u32)>,
    arg_strs: [u8; ARG_BYTES],
    argv: [u32; ARGS],
    envp: [u32; ENVP],
    time: [u16; 8],
    /// Guest address of this structure.
    base: u32,
}

impl Stage {
    pub const fn new(layout: Layout) -> Stage {
        Stage {
            tree: Tree::new(),
            env: Env::new(),
            mem: MemMap::new(),
            layout,
            more_ram: [(0, 0); 2],
            files: [FREE; MAX_FILES],
            pending: None,
            scratch: [0; MAX_SECTOR],
            fats: [const { NO_FAT }; MAX_VOLS],
            next_fat: 0,
            iso_disk: 0,
            iso_mounted: false,
            iso: iso::Iso::EMPTY,
            loaded: None,
            arg_strs: [0; ARG_BYTES],
            argv: [0; ARGS],
            envp: [0; ENVP],
            time: [0; 8],
            base: 0,
        }
    }

    /// Fix this structure's guest address (it must not move afterwards), after the tree is built.
    /// ARC gives programs console FileIDs 0 and 1 open, and NT's loaders use them as literals.
    pub fn link(&mut self, base: u32) {
        self.base = base;
        self.tree.link(base + offset_of!(Stage, tree) as u32);
        self.env.link(base + offset_of!(Stage, env) as u32);
        self.mem.link(base + offset_of!(Stage, mem) as u32);
        self.rebuild_memory();
        self.files[0].kind = Kind::ConsoleIn;
        self.files[1].kind = Kind::ConsoleOut;
    }

    fn rebuild_memory(&mut self) {
        let l = &self.layout;
        self.mem.rebuild(l.ram_pages, l.ram_cap_pages, &l.fixed[..l.nfixed], self.loaded, l.extra);
        for &more in &self.more_ram {
            self.mem.add_extra(more);
        }
        self.mem.fill_last_dump_view();
    }

    // ---- files

    fn slot(&mut self) -> Result<usize, u32> {
        self.files.iter().skip(2).position(|f| matches!(f.kind, Kind::Free)).map(|i| i + 2).ok_or(EMFILE)
    }

    fn get(&mut self, id: u32) -> Result<&mut File, u32> {
        match self.files.get_mut(id as usize) {
            Some(f) if !matches!(f.kind, Kind::Free) => Ok(f),
            _ => Err(EBADF),
        }
    }

    fn fat_slot(&mut self, p: &mut dyn Platform, d: usize, base: u64) -> Result<usize, u32> {
        if let Some(i) = self.fats.iter().position(|s| s.used && s.disk == d && s.vol.base() == base) {
            return Ok(i);
        }
        let vol = fat::Vol::mount(p.disk(d), &mut self.scratch, base)?;
        let i = self.next_fat;
        // A wild store reaches this counter before anything else checks it; name the address so the writer can be found.
        assert!(i < MAX_VOLS, "stage data overwritten: next_fat at {:#x} holds {:#x}, stage at {:#x}, base {:#x}", &self.next_fat as *const usize as usize, i, self as *const Stage as usize, self.base);
        self.next_fat = (i + 1) % MAX_VOLS;
        self.fats[i] = FatSlot { used: true, disk: d, vol };
        Ok(i)
    }

    /// ARC `Open`: the console, a disk or partition (raw), or a file on a FAT or ISO 9660 volume.
    pub fn open(&mut self, p: &mut dyn Platform, path: &[u8], mode: u32) -> Result<u32, u32> {
        let has = |h: &[u8], n: &[u8]| h.windows(n.len()).any(|w| w.eq_ignore_ascii_case(n));
        if has(path, b"console") || path.len() >= 6 && path[..6].eq_ignore_ascii_case(b"serial") {
            // programs run with ids 0 (in) and 1 (out) open; opening again hands those back
            return Ok(if has(path, b"key") || mode == 0 { 0 } else { 1 });
        }
        let (node, used) = self.tree.resolve(path);
        let d = node.and_then(|n| self.tree.disk_of(n)).ok_or(ENOENT)?;
        let typ = self.tree.component(node.unwrap_or(0)).typ as u8;
        let mut rest = &path[used..];
        let mut part = None;
        if rest.len() >= 10 && rest[..10].eq_ignore_ascii_case(b"partition(") {
            let close = rest.iter().position(|&c| c == b')').ok_or(EINVAL)?;
            part = Some(tree::parse_dec(&rest[10..close]).ok_or(EINVAL)?);
            rest = &rest[close + 1..];
        }
        let whole = Extent { start: 0, len: disk::bytes(p.disk(d)) };
        let ext = match part {
            None | Some(0) => whole,
            Some(n) => {
                let parts = disk::mbr_partitions(p.disk(d), &mut self.scratch)?;
                parts.get(n as usize - 1).copied().flatten().ok_or(ENOENT)?
            }
        };
        let kind = if rest.is_empty() {
            Kind::Raw { disk: d as u8, ext, typ }
        } else if p.disk(d).sector_size() == 2048 {
            if !self.iso_mounted || self.iso_disk != d {
                self.iso = iso::Iso::mount(p.disk(d), &mut self.scratch)?;
                self.iso_disk = d;
                self.iso_mounted = true;
            }
            Kind::Iso { ent: self.iso.lookup(p.disk(d), &mut self.scratch, rest)? }
        } else {
            let v = self.fat_slot(p, d, ext.start)?;
            let ent = self.fats[v].vol.lookup(p.disk(d), &mut self.scratch, rest)?;
            Kind::Fat { vol: v as u8, typ, ent }
        };
        if !matches!(kind, Kind::Raw { .. }) && mode != 0 {
            return Err(EROFS);
        }
        let i = self.slot()?;
        self.files[i] = File { kind, pos: 0 };
        Ok(i as u32)
    }

    pub fn close(&mut self, id: u32) -> u32 {
        if id < 2 {
            return ESUCCESS; // the console stays open
        }
        match self.get(id) {
            Ok(f) => {
                f.kind = Kind::Free;
                ESUCCESS
            }
            Err(e) => e,
        }
    }

    /// One console byte, `ESC [` seen as the 8-bit CSI ARC programs expect.
    fn key(&mut self, p: &mut dyn Platform) -> Option<u8> {
        let b = self.pending.take().or_else(|| p.get())?;
        if b != 0x1b {
            return Some(b);
        }
        let t0 = p.millis();
        loop {
            if let Some(n) = p.get() {
                return match n {
                    b'[' => Some(0x9b),
                    b'O' => {
                        self.pending = Some(b'O');
                        Some(0x9b)
                    }
                    _ => {
                        self.pending = Some(n);
                        Some(0x1b)
                    }
                };
            }
            if p.millis().wrapping_sub(t0) > 20 {
                return Some(0x1b);
            }
        }
    }

    pub fn read_status(&mut self, p: &mut dyn Platform, id: u32) -> u32 {
        let kind = match self.get(id) {
            Ok(f) => f.kind,
            Err(e) => return e,
        };
        if let Kind::ConsoleIn = kind {
            if self.pending.is_none() {
                self.pending = p.get();
            }
            return if self.pending.is_some() { ESUCCESS } else { EAGAIN };
        }
        ESUCCESS
    }

    /// Read up to `buf.len()` bytes at the current position; returns the count. A console read
    /// waits for one byte and takes what else is waiting.
    pub fn read(&mut self, p: &mut dyn Platform, id: u32, buf: &mut [u8]) -> Result<usize, u32> {
        let f = *self.get(id)?;
        let n = match f.kind {
            Kind::ConsoleIn => {
                if buf.is_empty() {
                    return Ok(0);
                }
                buf[0] = loop {
                    if let Some(b) = self.key(p) {
                        break b;
                    }
                };
                let mut n = 1;
                while n < buf.len() {
                    match self.key(p) {
                        Some(b) => buf[n] = b,
                        None => break,
                    }
                    n += 1;
                }
                return Ok(n);
            }
            Kind::Raw { disk: d, ext, .. } => {
                let n = buf.len().min(ext.len.saturating_sub(f.pos).min(usize::MAX as u64) as usize);
                disk::read_bytes(p.disk(d as usize), ext.start + f.pos, &mut buf[..n], &mut self.scratch)?
            }
            Kind::Fat { vol, typ, mut ent } => {
                let s = &mut self.fats[vol as usize];
                if !s.used {
                    return Err(EBADF);
                }
                let n = s.vol.read(p.disk(s.disk), &mut self.scratch, &mut ent, f.pos, buf)?;
                self.files[id as usize].kind = Kind::Fat { vol, typ, ent };
                n
            }
            Kind::Iso { ent } => {
                self.iso.read(p.disk(self.iso_disk), &mut self.scratch, &ent, f.pos, buf)?
            }
            _ => return Err(EBADF),
        };
        self.files[id as usize].pos += n as u64;
        Ok(n)
    }

    /// A read at an absolute offset that leaves the position alone (for `Load`).
    fn read_at(&mut self, p: &mut dyn Platform, id: u32, off: u64, buf: &mut [u8]) -> Result<usize, u32> {
        let save = self.get(id)?.pos;
        self.files[id as usize].pos = off;
        let r = self.read(p, id, buf);
        self.files[id as usize].pos = save;
        r
    }

    pub fn write(&mut self, p: &mut dyn Platform, id: u32, buf: &[u8]) -> Result<usize, u32> {
        let f = *self.get(id)?;
        match f.kind {
            Kind::ConsoleOut | Kind::ConsoleIn => {
                buf.iter().for_each(|&b| p.put_arc(b));
                Ok(buf.len())
            }
            Kind::Raw { disk: d, ext, .. } => {
                let n = buf.len().min(ext.len.saturating_sub(f.pos).min(usize::MAX as u64) as usize);
                let n = disk::write_bytes(p.disk(d as usize), ext.start + f.pos, &buf[..n], &mut self.scratch)?;
                self.files[id as usize].pos += n as u64;
                Ok(n)
            }
            _ => Err(EROFS),
        }
    }

    /// ARC `Seek`: byte granular, absolute (0) or relative (1), within the file.
    pub fn seek(&mut self, id: u32, offset: i64, mode: u32) -> u32 {
        let f = match self.get(id) {
            Ok(f) => f,
            Err(e) => return e,
        };
        let pos = match mode {
            0 => offset,
            1 => f.pos as i64 + offset,
            _ => return EINVAL,
        };
        let limit = match f.kind {
            Kind::Raw { ext, .. } => ext.len as i64,
            Kind::Fat { ent, .. } => i64::from(ent_size(&ent)),
            Kind::Iso { ent } => i64::from(ent.size),
            _ => return EINVAL,
        };
        if pos < 0 || pos > limit {
            return EINVAL;
        }
        f.pos = pos as u64;
        ESUCCESS
    }

    pub fn info(&mut self, id: u32) -> Result<Info, u32> {
        let f = *self.get(id)?;
        let (start, end, typ) = match f.kind {
            Kind::Raw { ext, typ, .. } => (ext.start, ext.start + ext.len, u32::from(typ)),
            Kind::Fat { ent, typ, .. } => (0, u64::from(ent_size(&ent)), u32::from(typ)),
            Kind::Iso { ent } => (0, u64::from(ent.size), tree::FLOPPY_PERIPHERAL),
            _ => return Err(EINVAL),
        };
        Ok(Info { start, end, cur: f.pos, typ })
    }

    // ---- programs

    /// ARC `Load`: put the program at its link address and make its pages the loaded program.
    pub fn load(&mut self, p: &mut dyn Platform, path: &[u8]) -> Result<Image, u32> {
        let id = self.open(p, path, 0)?;
        let r = coff::load(&mut Loader { st: self, p, id });
        self.close(id);
        match r {
            Ok(img) => {
                self.loaded = Some(((img.low & 0x1fff_ffff) >> 12, ((img.high & 0x1fff_ffff) + 0xfff) >> 12));
                self.rebuild_memory();
                Ok(img)
            }
            Err(LoadError::OppositeEndian) => Err(ENOEXEC),
            Err(e) => Err(e.status()),
        }
    }

    /// Whether pages `lo..hi` lie in free memory, or in the program loaded last (which a new
    /// load replaces).
    fn pages_free(&self, lo: u32, hi: u32) -> bool {
        use crate::memdesc::{FREE_MEMORY, LOADED_PROGRAM};
        let mut at = lo;
        for d in self.mem.list() {
            let (a, b) = (d.base, d.base + d.pages);
            if b <= at {
                continue;
            }
            if a > at || !(d.typ == FREE_MEMORY || d.typ == LOADED_PROGRAM) {
                return false;
            }
            at = b;
            if at >= hi {
                return true;
            }
        }
        false
    }

    // ---- environment, time

    pub fn env_set(&mut self, store: &mut dyn Store, name: &[u8], value: &[u8]) -> bool {
        if !self.env.set(name, value) {
            return false;
        }
        // a variable the store keeps no field for stays in RAM, which is not an error
        store.save(&self.env, name, value);
        true
    }

    /// TIME_FIELDS for `GetTime`: year, month, day, hour, minute, second, milliseconds, weekday.
    pub fn time_fields(&mut self, p: &mut dyn Platform) -> &[u16; 8] {
        let ms = p.millis();
        let t = p.rtc().unwrap_or(Time { year: 1996, month: 1, day: 1, hour: 0, minute: 0, second: 0 });
        self.time = [t.year, t.month, t.day, t.hour, t.minute, t.second, (ms % 1000) as u16, 0];
        &self.time
    }

    pub fn time_addr(&self) -> u32 {
        self.base + offset_of!(Stage, time) as u32
    }

    pub fn relative_time(&self, p: &mut dyn Platform) -> u32 {
        (p.millis() / 1000) as u32
    }

    /// argv as the Jazz firmware builds it: the program path, then NAME=VALUE for the boot
    /// variables; envp lists the whole environment. Returns `(argc, argv, envp)` as guest addresses.
    pub fn build_args(&mut self, path: &[u8]) -> (u32, u32, u32) {
        let strs = self.base + offset_of!(Stage, arg_strs) as u32;
        let (mut at, mut n) = (0usize, 0usize);
        let mut push = |s: &mut [u8; ARG_BYTES], argv: &mut [u32; ARGS], parts: &[&[u8]]| {
            argv[n] = strs + at as u32;
            n += 1;
            for part in parts {
                s[at..at + part.len()].copy_from_slice(part);
                at += part.len();
            }
            s[at] = 0;
            at += 1;
        };
        push(&mut self.arg_strs, &mut self.argv, &[path]);
        for name in ["OSLOADER", "SYSTEMPARTITION", "OSLOADFILENAME", "OSLOADPARTITION", "OSLOADOPTIONS", "CONSOLEIN", "CONSOLEOUT"] {
            let val = self.env.first(name.as_bytes()).unwrap_or(b"");
            push(&mut self.arg_strs, &mut self.argv, &[name.as_bytes(), b"=", val]);
        }
        self.argv[n] = 0;
        let mut m = 0;
        let envp = &mut self.envp;
        self.env.entry_addrs(|a| {
            if m < ENVP - 1 {
                envp[m] = a;
                m += 1;
            }
        });
        self.envp[m] = 0;
        (n as u32, self.base + offset_of!(Stage, argv) as u32, self.base + offset_of!(Stage, envp) as u32)
    }

    // ---- boot variables

    /// When `OSLOADER` is not an ARC path (the PROM's `sash`), find the NT system and OS partitions on
    /// the disks and keep the variables in the store. Returns whether they were set.
    /// NT's route boots by itself: its `AutoLoad` stays in RAM, so the one the PROM stores is the user's.
    pub fn derive_boot(&mut self, p: &mut dyn Platform, store: &mut dyn Store) -> bool {
        if self.env.get(b"OSLOADER").is_some_and(|v| v.contains(&b'(')) && self.env.get(b"SYSTEMPARTITION").is_some_and(|v| v.contains(&b'(')) {
            self.env.set(b"AutoLoad", b"Yes");
            return false;
        }
        let Some((sys_disk, sys_part)) = self.find_file(p, b"\\os\\winnt40\\osloader.exe", None) else { return false };
        let on_fat = self.find_file(p, b"\\WINNT\\system32\\ntoskrnl.exe", Some(sys_disk));
        let Some((os_disk, os_part)) = on_fat.or_else(|| self.find_ntfs(p, sys_disk)) else { return false };
        let (mut sys, mut os) = (Buf::<96>::new(), Buf::<96>::new());
        if !self.tree.disk_path(sys_disk, &mut sys) || !self.tree.disk_path(os_disk, &mut os) {
            return false;
        }
        let _ = write!(sys, "partition({sys_part})");
        let _ = write!(os, "partition({os_part})");
        let mut loader = Buf::<160>::new();
        let _ = write!(loader, "{}\\os\\winnt40\\osloader.exe", core::str::from_utf8(sys.as_bytes()).unwrap_or(""));
        for (n, v) in [
            (&b"SYSTEMPARTITION"[..], sys.as_bytes()),
            (b"OSLOADER", loader.as_bytes()),
            (b"OSLOADPARTITION", os.as_bytes()),
            (b"OSLOADFILENAME", b"\\WINNT"),
            (b"OSLOADOPTIONS", b""),
        ] {
            self.env_set(store, n, v);
        }
        self.env.set(b"AutoLoad", b"Yes");
        true
    }

    /// Whether `OSMODE` asks for IRIX at the next restart (`setenv osmode irix`); `nt` or anything else stays on NT.
    pub fn wants_irix(&self) -> bool {
        self.env.get(b"OSMODE").is_some_and(|v| v.eq_ignore_ascii_case(b"irix"))
    }

    /// With no NT system to boot, start NT's Setup loader from the CD when one holds `\mips\setupldr`, as
    /// the firmware's "run a program" menu would. The system partition defaults to the first hard disk's first
    /// partition, where `arcinst` puts it, and is kept in the store as `arcinst` would, since Setup reads it from there;
    /// the loader and `AutoLoad` are RAM only, Setup writes the boot variables it wants.
    pub fn derive_setup(&mut self, p: &mut dyn Platform, store: &mut dyn Store) -> bool {
        // a loader the firmware was seeded with counts only while some disk still holds it; Setup's `new;old` boots `new`
        let mut seeded = Buf::<160>::new();
        if self.env.first(b"OSLOADER").is_some_and(|v| v.contains(&b'(') && seeded.write_str(core::str::from_utf8(v).unwrap_or("")).is_ok()) {
            if let Ok(id) = self.open(p, seeded.as_bytes(), 0) {
                self.close(id);
                return false;
            }
        }
        let mut path = Buf::<160>::new();
        let cd = self.cd_holding(p, SETUPLDR);
        if !cd.is_some_and(|d| self.tree.disk_path(d, &mut path)) {
            return false;
        }
        let _ = path.write_str(core::str::from_utf8(SETUPLDR).unwrap_or(""));
        self.env.set(b"OSLOADER", path.as_bytes());
        self.env.set(b"AutoLoad", b"Yes");
        // the PROM's own default, IRIX's `dksc(0,1,8)`, is not an ARC partition path
        if !self.env.get(b"SYSTEMPARTITION").is_some_and(|v| v.windows(10).any(|w| w.eq_ignore_ascii_case(b"partition("))) {
            let first = (0..p.ndisks()).find(|&d| p.disk(d).sector_size() == 512 && disk::mbr_partitions(p.disk(d), &mut self.scratch).is_ok_and(|ps| ps[0].is_some()));
            let mut sys = Buf::<96>::new();
            if first.is_some_and(|d| self.tree.disk_path(d, &mut sys)) {
                let _ = sys.write_str("partition(1)");
                self.env_set(store, b"SYSTEMPARTITION", sys.as_bytes());
            }
        }
        true
    }

    /// The first 2048-byte-sector disk whose ISO 9660 volume holds `file`.
    fn cd_holding(&mut self, p: &mut dyn Platform, file: &[u8]) -> Option<usize> {
        (0..p.ndisks()).find(|&d| p.disk(d).sector_size() == 2048 && iso::Iso::mount(p.disk(d), &mut self.scratch).is_ok_and(|i| i.lookup(p.disk(d), &mut self.scratch, file).is_ok()))
    }

    /// The ARC path of the Setup CD's ARCINST when every hard disk has no partition: Setup finds no system partition there and tells
    /// the user to run ARCINST from the firmware's "run a program" menu, which this stage does in its place.
    pub fn arcinst_for_blank_disk(&mut self, p: &mut dyn Platform, path: &mut Buf<160>) -> bool {
        let (mut blank, mut used) = (false, false);
        for d in 0..p.ndisks() {
            if p.disk(d).sector_size() != 512 {
                continue;
            }
            match disk::mbr_partitions(p.disk(d), &mut self.scratch) {
                Ok(parts) if parts.iter().any(Option::is_some) => used = true,
                _ => blank = true,
            }
        }
        if !blank || used || self.cd_holding(p, SETUPLDR).is_none() {
            return false;
        }
        let Some(cd) = self.cd_holding(p, ARCINST) else { return false };
        self.tree.disk_path(cd, path) && path.write_str(core::str::from_utf8(ARCINST).unwrap_or("")).is_ok()
    }

    #[cfg(test)]
    pub(crate) fn fat_mounted(&self) -> bool {
        self.fats.iter().any(|s| s.used)
    }

    /// Forget the mounted FAT volumes, after a program such as ARCINST has laid new ones out.
    pub fn forget_volumes(&mut self) {
        self.fats = [const { NO_FAT }; MAX_VOLS];
        self.next_fat = 0;
    }

    /// The first NTFS partition, trying `prefer`'s disk first. No NTFS reader here, so whether it holds NT is for osloader to find out.
    fn find_ntfs(&mut self, p: &mut dyn Platform, prefer: usize) -> Option<(usize, u32)> {
        for d in core::iter::once(prefer).chain((0..p.ndisks()).filter(|&d| d != prefer)) {
            if p.disk(d).sector_size() != 512 {
                continue;
            }
            let Ok(parts) = disk::mbr_partitions(p.disk(d), &mut self.scratch) else { continue };
            for (i, ext) in parts.iter().enumerate() {
                let Some(ext) = ext else { continue };
                let mut oem = [0u8; 8];
                if disk::read_bytes(p.disk(d), ext.start + 3, &mut oem, &mut self.scratch) == Ok(8) && &oem == b"NTFS    " {
                    return Some((d, i as u32 + 1));
                }
            }
        }
        None
    }

    /// The first (disk, partition) holding `path`, trying `prefer`'s disk first.
    fn find_file(&mut self, p: &mut dyn Platform, path: &[u8], prefer: Option<usize>) -> Option<(usize, u32)> {
        let n = p.ndisks();
        let order = prefer.into_iter().chain((0..n).filter(|&d| Some(d) != prefer));
        for d in order {
            if p.disk(d).sector_size() != 512 {
                continue;
            }
            let Ok(parts) = disk::mbr_partitions(p.disk(d), &mut self.scratch) else { continue };
            for (i, ext) in parts.iter().enumerate() {
                let Some(ext) = ext else { continue };
                let Ok(v) = self.fat_slot(p, d, ext.start) else { continue };
                if self.fats[v].vol.lookup(p.disk(d), &mut self.scratch, path).is_ok() {
                    return Some((d, i as u32 + 1));
                }
            }
        }
        None
    }

    /// The variables the loaders and Setup expect and no store keeps.
    pub fn runtime_defaults(&mut self, console_in: &str, console_out: &str) {
        self.env.set(b"CONSOLEIN", console_in.as_bytes());
        self.env.set(b"CONSOLEOUT", console_out.as_bytes());
        self.env.set(b"LASTKNOWNGOOD", b"False");
        self.env.set(b"LOADIDENTIFIER", b"Windows NT Workstation Version 4.00");
        if self.env.get(b"FWSEARCHPATH").is_none_or(<[u8]>::is_empty) {
            let mut sys = Buf::<160>::new();
            let _ = sys.write_str(core::str::from_utf8(self.env.first(b"SYSTEMPARTITION").unwrap_or(b"")).unwrap_or(""));
            self.env.set(b"FWSEARCHPATH", sys.as_bytes());
        }
    }
}

fn ent_size(e: &fat::Ent) -> u32 {
    e.size
}

/// `Load`'s view of the stage: the file as the source, free RAM as the destination.
struct Loader<'a> {
    st: &'a mut Stage,
    p: &'a mut dyn Platform,
    id: u32,
}

impl coff::Source for Loader<'_> {
    fn read(&mut self, off: u32, buf: &mut [u8]) -> Result<usize, u32> {
        self.st.read_at(self.p, self.id, u64::from(off), buf)
    }
    fn window(&mut self, phys: u32, len: u32) -> Option<&'static mut [u8]> {
        let (lo, hi) = (phys >> 12, (phys + len).div_ceil(4096));
        // the program must not run over the stage; an earlier program's pages are reusable
        if self.st.pages_free(lo, hi) { self.p.ram(phys, len) } else { None }
    }
}
