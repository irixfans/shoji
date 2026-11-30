//! Milestone 3: find the kernel, the HAL and what the kernel imports on the boot disk, map them as PE images in KSEG0,
//! relocate them, snap their imports against each other and print what came out. It does not start the kernel.
use core::fmt::Write;

use crate::arc;
use crate::file::{crc_of, Crc, FatFs};
use crate::log::Log;
use crate::pe;
use crate::place::{self, Placer, KSEG0, PAGE};

pub const MAX_MODULES: usize = 40;
const HEAD: usize = 4096;

/// A module name as the importing images spell it (case does not matter).
#[derive(Clone, Copy)]
pub struct Name {
    b: [u8; 24],
    n: usize,
}

impl Name {
    pub fn new(s: &[u8]) -> Option<Name> {
        let mut b = [0; 24];
        b.get_mut(..s.len())?.copy_from_slice(s);
        Some(Name { b, n: s.len() })
    }

    pub fn bytes(&self) -> &[u8] {
        &self.b[..self.n]
    }

    pub fn text(&self) -> &str {
        core::str::from_utf8(self.bytes()).unwrap_or("?")
    }
}

/// A mapped image: where it is and what its headers said. `path` is where it was read from on its partition (an NT path), and
/// `kind` the memory descriptor type its pages carry.
#[derive(Clone, Copy)]
pub struct Module {
    pub name: Name,
    pub base: u32,
    pub info: pe::Info,
    pub path: Path,
    pub kind: u32,
}

impl Module {
    pub fn image(&self) -> &'static [u8] {
        unsafe { core::slice::from_raw_parts(self.base as *const u8, self.info.size_of_image as usize) }
    }

    pub fn image_mut(&self) -> &'static mut [u8] {
        unsafe { core::slice::from_raw_parts_mut(self.base as *mut u8, self.info.size_of_image as usize) }
    }
}

/// A NUL-terminated path under construction.
#[derive(Clone, Copy)]
pub struct Path {
    b: [u8; 160],
    n: usize,
}

impl Path {
    pub fn new(parts: &[&str]) -> Path {
        let mut p = Path { b: [0; 160], n: 0 };
        for s in parts {
            let s = s.as_bytes();
            let n = s.len().min(159 - p.n);
            p.b[p.n..p.n + n].copy_from_slice(&s[..n]);
            p.n += n;
        }
        p
    }

    pub fn text(&self) -> &str {
        core::str::from_utf8(&self.b[..self.n]).unwrap_or("?")
    }

    /// With the NUL the ARC calls want.
    pub fn nul(&self) -> &[u8] {
        &self.b[..=self.n]
    }
}

/// An environment variable's first value (the PROM keeps the `;` that separates several).
pub fn env(name: &[u8]) -> Option<&'static str> {
    arc::getenv(name).and_then(|v| v.split(';').next())
}

/// `NAME=value` among the space-separated load options, as `/KERNEL=ntkrnlmp.exe`.
pub fn option(opts: &'static str, name: &str) -> Option<&'static str> {
    opts.split([' ', ';']).find_map(|t| {
        let t = t.strip_prefix('/')?;
        let (k, v) = t.split_once('=')?;
        k.eq_ignore_ascii_case(name).then_some(v)
    })
}

/// True if the load options hold the switch `/NAME`.
pub fn has_switch(opts: &str, name: &str) -> bool {
    opts.split([' ', ';']).any(|t| t.strip_prefix('/').is_some_and(|k| k.eq_ignore_ascii_case(name)))
}

/// Read, place, map and relocate the PE image at `path` on `fs`; `name` is what other images call it.
pub fn load(out: &mut Log, placer: &mut Placer, fs: &mut FatFs, path: &Path, arc_path: &Path, name: &[u8], kind: u32, tag: &str) -> Result<Module, u32> {
    // a missing file is the caller's to report: the HAL is looked for in two places
    let mut f = fs.open(&path.b[..path.n])?;
    let mut head = [0u8; HEAD];
    let want = HEAD.min(f.size as usize);
    let got = fs.read_at(&mut f, 0, &mut head[..want])?;
    let fail = |out: &mut Log, e: pe::Error| {
        let _ = write!(out, "{tag} {}: {}\r\n", path.text(), e.as_str());
        match e {
            pe::Error::Read(s) => s,
            pe::Error::NoRelocs | pe::Error::Section => arc::ENOMEM,
            _ => arc::ENOEXEC,
        }
    };
    let info = pe::parse(&head[..got]).map_err(|e| fail(out, e))?;
    let pages = info.size_of_image.div_ceil(PAGE);
    // the address it asks for, in KSEG0: an image linked below 2 GB goes at 0x80000000 plus its base
    let wanted = if info.image_base >= KSEG0 { info.image_base } else { KSEG0 | info.image_base };
    let page = placer.alloc((wanted & !KSEG0) / PAGE, pages, kind).ok_or(arc::ENOMEM)?;
    if !place::alias_mapped(page, pages) {
        let _ = write!(out, "{tag} {}: the PROM does not map pages {:x}+{:x} at KSEG0\r\n", path.text(), page, pages);
        return Err(arc::ENOMEM);
    }
    let base = KSEG0 + page * PAGE;
    let image = unsafe { core::slice::from_raw_parts_mut(base as *mut u8, (pages * PAGE) as usize) };
    pe::map(&info, &head[..got], image, |o, b| fs.read_at(&mut f, o, b)).map_err(|e| fail(out, e))?;
    let relocs = pe::relocate(&info, image, base.wrapping_sub(info.image_base)).map_err(|e| fail(out, e))?;
    let crc = crc_of(f.size, |o, b| fs.read_at(&mut f, o, b))?;
    let name = Name::new(name).ok_or(arc::ENOEXEC)?;
    let _ = write!(out, "{tag} file {} {} {crc:08x} {}\r\n", name.text(), f.size, arc_path.text());
    let _ = write!(out, "{tag} {} base {base:08x} link {:08x} size {:x} entry {:x}\r\n", name.text(), info.image_base, info.size_of_image, info.entry);
    let _ = write!(out, "{tag} {} reloc {relocs}\r\n", name.text());
    Ok(Module { name, base, info, path: *path, kind })
}

pub fn find<'a>(mods: &'a [Option<Module>], dll: &[u8]) -> Option<&'a Module> {
    mods.iter().flatten().find(|m| m.name.bytes().eq_ignore_ascii_case(dll))
}

/// The address of `sym` in the module called `dll`, following a forwarder into another loaded module.
pub fn resolve(mods: &[Option<Module>], dll: &[u8], sym: pe::Sym, depth: u32) -> Option<u32> {
    let m = find(mods, dll)?;
    let ex = pe::exports(&m.info, m.image()).ok()??;
    let target = match sym {
        pe::Sym::Name(n) => ex.by_name(n),
        pe::Sym::Ordinal(o) => ex.by_ordinal(o),
    }
    .ok()??;
    match target {
        pe::Export::Rva(r) => Some(m.base + r),
        // "DLL.Name" or "DLL.#ordinal": the DLL is loaded under the name plus ".dll"
        pe::Export::Forward(f) if depth < 4 => {
            let dot = f.iter().position(|&c| c == b'.')?;
            let (d, rest) = (&f[..dot], &f[dot + 1..]);
            let mut name = [0u8; 24];
            name.get_mut(..d.len())?.copy_from_slice(d);
            name.get_mut(d.len()..d.len() + 4)?.copy_from_slice(b".dll");
            let sym = match rest.strip_prefix(b"#") {
                Some(digits) => pe::Sym::Ordinal(digits.iter().try_fold(0u32, |a, &c| c.is_ascii_digit().then(|| a * 10 + u32::from(c - b'0')))?),
                None => pe::Sym::Name(rest),
            };
            resolve(mods, &name[..d.len() + 4], sym, depth + 1)
        }
        pe::Export::Forward(_) => None,
    }
}

/// The images loaded so far, and what is needed to load more: both partitions, the placer and the directory the Windows
/// system files are in.
pub struct Ctx {
    pub placer: Placer,
    pub rootfs: FatFs,
    pub sysfs: FatFs,
    pub mods: [Option<Module>; MAX_MODULES],
    pub n: usize,
    tried: [Option<Name>; MAX_MODULES],
    pub root_dev: &'static str,
    pub win: &'static str,
    /// The directory of the system files under `win`, with its separators: `\system32\` (the spelling milestone 3 printed) or `\System32\`.
    pub sysdir: &'static str,
    /// The line prefix, `m3` or `m4`.
    pub tag: &'static str,
}

impl Ctx {
    pub fn new(placer: Placer, rootfs: FatFs, sysfs: FatFs, root_dev: &'static str, win: &'static str, sysdir: &'static str, tag: &'static str) -> Self {
        Ctx { placer, rootfs, sysfs, mods: [None; MAX_MODULES], n: 0, tried: [None; MAX_MODULES], root_dev, win, sysdir, tag }
    }

    fn arc_of(&self, p: &Path) -> Path {
        Path::new(&[self.root_dev, p.text()])
    }

    /// Load `file` from the Windows partition at `path`, with the descriptor type `kind`, as the module `name`.
    pub fn load_root(&mut self, out: &mut Log, path: &Path, name: &[u8], kind: u32) -> Result<usize, u32> {
        let arc_path = self.arc_of(path);
        let m = load(out, &mut self.placer, &mut self.rootfs, path, &arc_path, name, kind, self.tag)?;
        self.push(m)
    }

    pub fn push(&mut self, m: Module) -> Result<usize, u32> {
        let slot = self.mods.get_mut(self.n).ok_or(arc::ENOMEM)?;
        *slot = Some(m);
        self.n += 1;
        Ok(self.n - 1)
    }

    /// Load what the images from `from` on import, and what those import. Looked for in the importer's directory (under the Windows
    /// directory), then the system directory, then its `Drivers`. Returns the last failure's status after trying the rest.
    pub fn load_imports(&mut self, out: &mut Log, from: usize) -> u32 {
        let mut status = arc::ESUCCESS;
        let mut i = from;
        while i < self.n {
            let Some(m) = self.mods[i] else { break };
            let mut wanted = [None::<Name>; 16];
            let walk = pe::for_each_import(&m.info, m.image(), |dll, _, _| {
                if find(&self.mods, dll).is_some() || self.tried.iter().flatten().any(|t| t.bytes().eq_ignore_ascii_case(dll)) {
                    return Ok(());
                }
                let Some(name) = Name::new(dll) else { return Ok(()) };
                if let Some(slot) = self.tried.iter_mut().find(|t| t.is_none()) {
                    *slot = Some(name);
                }
                if let Some(slot) = wanted.iter_mut().find(|t| t.is_none()) {
                    *slot = Some(name);
                }
                Ok(())
            });
            if walk.is_err() {
                let _ = write!(out, "{} {}: bad import table\r\n", self.tag, m.name.text());
                status = arc::ENOEXEC;
            }
            let dir = m.path.text().rfind('\\').map(|d| &m.path.text()[..=d]).filter(|d| d.starts_with(self.win));
            let dirs = [Path::new(&[dir.unwrap_or("")]), Path::new(&[self.win, self.sysdir]), Path::new(&[self.win, self.sysdir, "Drivers\\"])];
            for name in wanted.iter().flatten() {
                let mut last = arc::ENOENT;
                for d in dirs.iter().filter(|d| !d.text().is_empty()) {
                    match self.load_root(out, &Path::new(&[d.text(), name.text()]), name.bytes(), 10) {
                        Err(arc::ENOENT) => {}
                        r => {
                            last = r.err().unwrap_or(arc::ESUCCESS);
                            break;
                        }
                    }
                }
                if last != arc::ESUCCESS {
                    let _ = write!(out, "{} cannot load {}, status {last}\r\n", self.tag, self.arc_of(&Path::new(&[self.win, self.sysdir, name.text()])).text());
                    status = last;
                }
            }
            i += 1;
        }
        status
    }

    /// Snap every image's imports against the others. Prints each unresolved import and returns how many there were, or the
    /// ARC status of a malformed table. `summary` adds a line of export and import counts and the image's CRC-32 per module.
    pub fn snap_all(&mut self, out: &mut Log, summary: bool) -> Result<u32, u32> {
        let mut unresolved = 0;
        let mut status = Ok(());
        for m in self.mods.iter().flatten() {
            let (mut ok, mut bad) = (0u32, 0u32);
            let snapped = pe::snap(&m.info, m.image_mut(), |dll, sym| {
                // a module's own image is held mutably here, so it cannot also be read as a provider
                let r = if dll.eq_ignore_ascii_case(m.name.bytes()) { None } else { resolve(&self.mods, dll, sym, 0) };
                if r.is_some() {
                    ok += 1;
                } else {
                    bad += 1;
                    let dll = core::str::from_utf8(dll).unwrap_or("?");
                    match sym {
                        pe::Sym::Name(s) => drop(write!(out, "{} unresolved {} {dll}!{}\r\n", self.tag, m.name.text(), core::str::from_utf8(s).unwrap_or("?"))),
                        pe::Sym::Ordinal(o) => drop(write!(out, "{} unresolved {} {dll}!#{o}\r\n", self.tag, m.name.text())),
                    }
                }
                r
            });
            if snapped.is_err() {
                let _ = write!(out, "{} {}: bad import table\r\n", self.tag, m.name.text());
                status = Err(arc::ENOEXEC);
            }
            unresolved += bad;
            if summary {
                let (funcs, names, fwd) = match pe::exports(&m.info, m.image()) {
                    Ok(Some(e)) => (e.functions, e.names, e.forwarders().unwrap_or(0)),
                    _ => (0, 0, 0),
                };
                let mut crc = Crc::new();
                crc.update(m.image());
                let _ = write!(out, "{} {} exp {funcs}/{names} fwd {fwd} imp {ok}/{bad} crc {:08x}\r\n", self.tag, m.name.text(), crc.finish());
            }
        }
        status.map(|()| unresolved)
    }
}

/// Mount the loader's partition (the device part of `loader`) and the Windows partition.
pub fn mount_both(out: &mut Log, tag: &str, loader: &str, root_dev: &str) -> Result<(FatFs, FatFs), u32> {
    let dev_end = loader.find('\\').ok_or(arc::ENOENT)?;
    match (FatFs::mount(Path::new(&[&loader[..dev_end]]).nul()), FatFs::mount(Path::new(&[root_dev]).nul())) {
        (Ok(s), Ok(r)) => Ok((s, r)),
        (s, r) => {
            let _ = write!(out, "{tag} mount failed: loader partition {}, windows partition {}\r\n", s.err().unwrap_or(0), r.err().unwrap_or(0));
            Err(arc::ENODEV)
        }
    }
}

/// Load the kernel and then the HAL (beside the loader on the system partition, else in the system directory).
pub fn load_kernel_and_hal(out: &mut Log, c: &mut Ctx, loader: &str, kernel_file: &str, hal_file: &str) -> u32 {
    let Some(dir_end) = loader.rfind('\\') else { return arc::ENOENT };
    let kernel = Path::new(&[c.win, c.sysdir, kernel_file]);
    if let Err(e) = c.load_root(out, &kernel, b"ntoskrnl.exe", 9) {
        let _ = write!(out, "{} cannot load {}, status {e}\r\n", c.tag, c.arc_of(&kernel).text());
        return e;
    }
    let dev_end = loader.find('\\').unwrap_or(0);
    let beside = Path::new(&[&loader[dev_end..=dir_end], hal_file]);
    let hal = match load(out, &mut c.placer, &mut c.sysfs, &beside, &Path::new(&[loader.get(..=dir_end).unwrap_or(""), hal_file]), b"hal.dll", 10, c.tag) {
        Err(arc::ENOENT) => {
            let p = Path::new(&[c.win, c.sysdir, hal_file]);
            let arc_path = c.arc_of(&p);
            load(out, &mut c.placer, &mut c.rootfs, &p, &arc_path, b"hal.dll", 10, c.tag)
        }
        r => r,
    };
    match hal.and_then(|m| c.push(m)) {
        Ok(_) => arc::ESUCCESS,
        Err(e) => {
            let _ = write!(out, "{} {hal_file} not found beside the loader or in the system directory, status {e}\r\n", c.tag);
            e
        }
    }
}

/// Print the PROM's memory list on COM2 only: a long dump the console's rows cannot hold.
pub fn print_memory(out: &mut Log, tag: &str, placer: &Placer) {
    out.console = false;
    for d in arc::memory_descriptors() {
        let _ = write!(out, "{tag} mdl {} {:x} {:x}\r\n", d.kind, d.base_page, d.pages);
    }
    out.console = true;
    let free: u32 = placer.runs().iter().map(|r| r.1 - r.0).sum();
    let _ = write!(out, "{tag} free {free} pages below 32 MB in {} runs\r\n", placer.runs().len());
}

/// Run milestone 3 for the loader started as `loader` (argv[0]); returns the ARC status the loader should return.
pub fn run(out: &mut Log, loader: &str) -> u32 {
    let opts = arc::getenv(b"OSLoadOptions\0").unwrap_or("");
    let kernel_file = option(opts, "KERNEL").unwrap_or("ntoskrnl.exe");
    let hal_file = option(opts, "HAL").unwrap_or("hal.dll");
    let (Some(root_dev), Some(win)) = (env(b"OSLoadPartition\0"), env(b"OSLoadFilename\0")) else {
        let _ = write!(out, "m3 OSLoadPartition or OSLoadFilename is missing\r\n");
        return arc::ENOENT;
    };
    let _ = write!(out, "m3 windows {root_dev}{win}, kernel {kernel_file}, hal {hal_file}\r\n");
    let placer = Placer::new();
    print_memory(out, "m3", &placer);
    let (sysfs, rootfs) = match mount_both(out, "m3", loader, root_dev) {
        Ok(f) => f,
        Err(e) => return e,
    };
    let mut c = Ctx::new(placer, rootfs, sysfs, root_dev, win, "\\system32\\", "m3");
    let mut status = load_kernel_and_hal(out, &mut c, loader, kernel_file, hal_file);
    if c.n == 0 {
        return status;
    }
    // everything else the loaded images import (the boot video, the debugger transport) comes from system32
    let e = c.load_imports(out, 0);
    if status == arc::ESUCCESS {
        status = e;
    }
    let unresolved = match c.snap_all(out, true) {
        Ok(u) => u,
        Err(e) => {
            status = e;
            0
        }
    };
    if status == arc::ESUCCESS && unresolved != 0 {
        status = arc::ENOEXEC;
    }
    let _ = write!(out, "m3 done {} images, {unresolved} unresolved\r\n", c.n);
    status
}
