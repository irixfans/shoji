//! Milestones 4 and 5: build the loader parameter block for a Windows 2000 or XP kernel (public layouts: the 0x68-byte block, its
//! extension, the module, driver, memory and tree nodes) and start the kernel. `boot-check --m4` and `--m5` diff it against SGI's.
use core::fmt::Write;

use crate::bootreg::{self, Driver, Text, MAX_DRIVERS};
use crate::file::{FatFile, FatFs};
use crate::heap::{get32, put16, put32, Heap};
use crate::hive::{self, Hive};
use crate::log::Log;
use crate::modules::{self, Ctx, Path, MAX_MODULES};
use crate::place::{self, Placer, KSEG0, PAGE};
use crate::{arc, enter, pe, tree, xp};

const HEAP_PAGES: u32 = 32;
const STACK_PAGES: u32 = 8;
// the memory descriptor types the kernel knows (the loader's numbering, which the PROM reports already)
const TYPE_HEAP: u32 = 7;
const TYPE_STACK: u32 = 8;
const TYPE_DRIVER: u32 = 11;
const TYPE_REGISTRY: u32 = 19;
const TYPE_PCR: u32 = 17;
const TYPE_TSS: u32 = 20;
const TYPE_NLS: u32 = 21;
/// LDRP_ENTRY_PROCESSED, and LDRP_DRIVER_DEPENDENT_DLL for an image a boot driver imports.
const LDR_PROCESSED: u32 = 0x4000;
const LDR_DEPENDENT: u32 = 0x0400_0000;
const READ_PIECE: usize = 256 * 1024;

/// What differs between kernel releases in the block: the size of the loader parameter extension, and the fields of it
/// past the profile and version words (given the address of the extension and the pages the loader's memory spans).
pub struct Layout {
    pub ext_size: u32,
    pub fill: fn(ext: u32, pages_spanned: u32),
}

const W2K: Layout = Layout { ext_size: 0x28, fill: |_, _| {} };

/// The layout for a kernel by the operating system version in its image.
fn layout_for(os_version: (u32, u32)) -> &'static Layout {
    match os_version {
        (5, 1) => &xp::LAYOUT,
        _ => &W2K,
    }
}

/// The value of the `NAME=value` argument (`argv[1..]`), case-insensitive, without the `;` the environment form keeps.
fn arg(argc: u32, argv: *const *const u8, name: &str) -> Option<&'static str> {
    (1..argc as usize).find_map(|i| {
        let s = unsafe { arc::cstr(*argv.add(i)) };
        let (k, v) = s.split_once('=')?;
        k.eq_ignore_ascii_case(name).then_some(v)
    })
}

fn read_into(fs: &mut FatFs, f: &mut FatFile, dst: u32) -> Result<(), u32> {
    let size = f.size as usize;
    let buf = unsafe { core::slice::from_raw_parts_mut(dst as *mut u8, size) };
    let mut off = 0;
    while off < size {
        let n = READ_PIECE.min(size - off);
        if fs.read_at(f, off as u64, &mut buf[off..off + n])? != n {
            return Err(arc::EIO);
        }
        off += n;
    }
    Ok(())
}

/// Take `pages` pages of type `kind` (at `preferred` if free), check the PROM maps their KSEG0 alias, and return the alias address.
fn take(placer: &mut Placer, preferred: u32, pages: u32, kind: u32) -> Result<u32, u32> {
    let page = placer.alloc(preferred, pages, kind).ok_or(arc::ENOMEM)?;
    if !place::alias_mapped(page, pages) {
        return Err(arc::ENOMEM);
    }
    Ok(KSEG0 + page * PAGE)
}

/// The SYSTEM hive, read whole into memory; the address and the file's size.
fn load_hive(out: &mut Log, c: &mut Ctx) -> Result<(u32, u32), u32> {
    let p = Path::new(&[c.win, "\\system32\\config\\system"]);
    let mut f = c.rootfs.open(p.text().as_bytes())?;
    // at 1 MB if it fits there, else right after the kernel image, as SGI's loader does
    let pages = (f.size as u32).div_ceil(PAGE);
    let kernel_end = c.mods[0].map_or(0x400, |k| (k.base - KSEG0 + k.info.size_of_image).div_ceil(PAGE));
    let at = if c.placer.fits(0x100, pages) { 0x100 } else { kernel_end };
    let va = take(&mut c.placer, at, pages, TYPE_REGISTRY)?;
    unsafe { core::ptr::write_bytes(va as *mut u8, 0, (f.size as usize).div_ceil(PAGE as usize) * PAGE as usize) };
    read_into(&mut c.rootfs, &mut f, va)?;
    let fixed = hive::clear_volatile(unsafe { core::slice::from_raw_parts_mut(va as *mut u8, f.size as usize) }).map_err(|_| arc::ENOEXEC)?;
    let _ = write!(out, "m4 hive {} bytes at {va:08x}, {fixed} key nodes lost their volatile subkeys\r\n", f.size);
    Ok((va, f.size as u32))
}

/// The NT path of a driver's file under the Windows directory, from its ImagePath or the default `System32\Drivers\NAME.sys`.
fn driver_path(win: &str, d: &Driver) -> Option<Path> {
    let mut buf = [0u8; 120];
    let mut n = 0;
    let (key, dflt) = (d.key.bytes(), b"System32\\Drivers\\");
    match d.image_path {
        Some(raw) => {
            for c in raw.chunks_exact(2).take_while(|c| *c != [0, 0]) {
                *buf.get_mut(n)? = c[0];
                n += 1;
            }
        }
        None => {
            for &b in dflt.iter().chain(key).chain(b".sys") {
                *buf.get_mut(n)? = b;
                n += 1;
            }
        }
    }
    Some(Path::new(&[win, "\\", core::str::from_utf8(&buf[..n]).ok()?]))
}

/// How many images import each image, and whether a boot driver does (the kernel's module list records both).
fn importers(c: &Ctx, counts: &mut [(u16, bool); MAX_MODULES]) {
    for m in c.mods.iter().flatten() {
        let mut seen = [None::<modules::Name>; 24];
        let _ = pe::for_each_import(&m.info, m.image(), |dll, _, _| {
            if seen.iter().flatten().any(|s| s.bytes().eq_ignore_ascii_case(dll)) {
                return Ok(());
            }
            if let (Some(slot), Some(name)) = (seen.iter_mut().find(|s| s.is_none()), modules::Name::new(dll)) {
                *slot = Some(name);
            }
            if let Some(k) = c.mods.iter().position(|o| o.is_some_and(|o| o.name.bytes().eq_ignore_ascii_case(dll))) {
                counts[k].0 += 1;
                counts[k].1 |= m.kind == TYPE_DRIVER;
            }
            Ok(())
        });
    }
}

/// The font resource inside a 16-bit NE font file (`.fon`): where the first RT_FONT resource starts.
fn font_resource(file: &[u8]) -> Option<usize> {
    let le16 = |o: usize| file.get(o..o + 2).map(|b| usize::from(u16::from_le_bytes([b[0], b[1]])));
    let ne = file.get(0x3c..0x40).map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]) as usize)?;
    if file.get(ne..ne + 2) != Some(b"NE") {
        return None;
    }
    let table = ne + le16(ne + 0x24)?;
    let shift = le16(table)?;
    let mut o = table + 2;
    loop {
        let (kind, count) = (le16(o)?, le16(o + 2)?);
        if kind == 0 {
            return None;
        }
        if kind == 0x8008 && count > 0 {
            return Some(le16(o + 8)? << shift);
        }
        o += 8 + 12 * count;
    }
}

fn list_init(head: u32) {
    put32(head, head);
    put32(head + 4, head);
}

fn list_tail(head: u32, entry: u32) {
    let tail = get32(head + 4);
    put32(entry, head);
    put32(entry + 4, tail);
    put32(tail, entry);
    put32(head + 4, entry);
}

/// The memory list the kernel gets: every PROM descriptor passes on unchanged (the PROM's free-contiguous type 7 becomes free and
/// its special-memory type 8 the loader's `0x16`), except that free memory is split around what the loader took.
fn memory_list(heap: &mut Heap, placer: &Placer, head: u32) -> Option<u32> {
    let mut taken = [(0u32, 0u32, 0u32); 64];
    let mut nt = 0;
    for a in placer.allocations() {
        taken[nt] = a;
        nt += 1;
    }
    taken[..nt].sort_unstable();
    let mut count = 0;
    let mut emit = |kind: u32, base: u32, pages: u32| -> Option<()> {
        let d = heap.alloc(0x14, 4)?;
        put32(d + 8, kind);
        put32(d + 12, base);
        put32(d + 16, pages);
        list_tail(head, d);
        count += 1;
        Some(())
    };
    for p in arc::memory_descriptors() {
        let end = p.base_page + p.pages;
        match p.kind {
            2 | 7 => {
                let mut at = p.base_page;
                for &(s, n, kind) in taken[..nt].iter().filter(|t| t.0 < end && p.base_page < t.0 + t.1) {
                    let (s, e) = (s.max(at), (s + n).min(end));
                    if s > at {
                        emit(2, at, s - at)?;
                    }
                    emit(kind, s, e - s)?;
                    at = e;
                }
                if at < end {
                    emit(2, at, end - at)?;
                }
            }
            8 => emit(0x16, p.base_page, p.pages)?,
            k => emit(k, p.base_page, p.pages)?,
        }
    }
    Some(count)
}

struct Built {
    block: u32,
    mdl: u32,
}

/// The loader block and everything it points at, in the heap.
#[allow(clippy::too_many_arguments)]
fn build(
    out: &mut Log,
    heap: &mut Heap,
    c: &Ctx,
    drivers: &[Option<Driver>],
    drv_mod: &[usize],
    counts: &[(u16, bool); MAX_MODULES],
    hive: (u32, u32),
    nls: [u32; 3],
    font: u32,
    opts: &str,
    hal_dev: &str,
    boot_name: &str,
    layout: &Layout,
) -> Option<Built> {
    let block = heap.alloc(0x68, 8)?;
    let ext = heap.alloc(layout.ext_size, 8)?;
    put32(block + 0x58, ext);
    for h in [block, block + 8, block + 0x10] {
        list_init(h);
    }
    // the profile block as the shipped loader leaves it when the machine has no docking data; the version is the kernel's own
    let kernel = c.mods[0]?;
    put32(ext, layout.ext_size);
    put32(ext + 4, 2);
    put32(ext + 8, 3);
    put32(ext + 0x14, kernel.info.os_version.0);
    put32(ext + 0x18, kernel.info.os_version.1);
    // the memory the loader took, from page 0 to the end of the highest allocation
    (layout.fill)(ext, c.placer.allocations().map(|(first, pages, _)| first + pages).max().unwrap_or(0));
    put32(block + 0x28, hive.1);
    put32(block + 0x2c, hive.0);
    let mut disks = [None::<Text<32>>; tree::MAX_DISKS];
    put32(block + 0x30, tree::copy(heap, &mut disks)?);
    put32(block + 0x34, heap.cstr(boot_name.as_bytes())?);
    put32(block + 0x38, heap.cstr(hal_dev.as_bytes())?);
    let mut boot_path = [0u8; 100];
    let (w, n) = (c.win.as_bytes(), c.win.len());
    boot_path.get_mut(..n)?.copy_from_slice(w);
    *boot_path.get_mut(n)? = b'\\';
    put32(block + 0x3c, heap.cstr(&boot_path[..=n])?);
    put32(block + 0x40, heap.cstr(b"\\")?);
    if !opts.is_empty() {
        put32(block + 0x44, heap.cstr(opts.as_bytes())?);
    }
    let nlsb = heap.alloc(0xc, 4)?;
    for (i, a) in nls.iter().enumerate() {
        put32(nlsb + 4 * i as u32, *a);
    }
    put32(block + 0x48, nlsb);
    put32(
        block + 0x4c,
        tree::disk_list(heap, &disks, |name, sector| {
            let mut p = [0u8; 64];
            let l = name.len();
            if l + 14 > p.len() {
                return false;
            }
            p[..l].copy_from_slice(name);
            p[l..l + 13].copy_from_slice(b"partition(0)\0");
            let Ok(fid) = arc::open(&p[..l + 13], 0) else { return false };
            let ok = arc::seek(fid, 0) == arc::ESUCCESS && arc::read(fid, sector) == (arc::ESUCCESS, 512);
            arc::close(fid);
            ok
        })?,
    );
    put32(block + 0x50, font);

    // the loaded images, in load order
    let mut ldr = [0u32; MAX_MODULES];
    for (i, m) in c.mods.iter().enumerate() {
        let Some(m) = m else { break };
        let e = heap.alloc(0x48, 8)?;
        put32(e + 0x18, m.base);
        put32(e + 0x1c, m.base + m.info.entry);
        put32(e + 0x20, m.info.size_of_image);
        // a boot driver is listed by its file name alone; every other image by the path it was read from
        let full = if m.kind == TYPE_DRIVER { m.name.text() } else { m.path.text() };
        heap.unicode_at(e + 0x2c, m.name.bytes())?;
        heap.unicode_at(e + 0x24, full.as_bytes())?;
        put32(e + 0x34, LDR_PROCESSED | if counts[i].1 { LDR_DEPENDENT } else { 0 });
        // a count starts at 1 for an image the loader names itself (the kernel, the HAL and the boot drivers) and grows by one per importer
        put16(e + 0x38, counts[i].0 + u16::from(i == 1 || m.kind == TYPE_DRIVER || i == 0));
        put32(e + 0x40, m.info.checksum);
        list_tail(block, e);
        ldr[i] = e;
    }
    // the boot drivers, in load order
    for (d, &mi) in drivers.iter().flatten().zip(drv_mod) {
        let n = heap.alloc(0x38, 8)?;
        let mut reg = [0u8; 100];
        let prefix = b"\\Registry\\Machine\\System\\CurrentControlSet\\Services\\";
        reg.get_mut(..prefix.len())?.copy_from_slice(prefix);
        reg.get_mut(prefix.len()..prefix.len() + d.key.bytes().len())?.copy_from_slice(d.key.bytes());
        match d.image_path {
            Some(raw) => heap.unicode_raw_at(n + 8, raw)?,
            None => {
                let p = driver_path(c.win, d)?;
                heap.unicode_at(n + 8, p.text().strip_prefix(c.win)?.trim_start_matches('\\').as_bytes())?;
            }
        }
        heap.unicode_at(n + 0x10, &reg[..prefix.len() + d.key.bytes().len()])?;
        put32(n + 0x18, ldr[mi]);
        heap.unicode_at(n + 0x1c, d.group.bytes())?;
        heap.unicode_at(n + 0x24, d.key.bytes())?;
        put32(n + 0x2c, d.tag);
        put32(n + 0x30, d.error_control);
        list_tail(block + 0x10, n);
    }
    let _ = write!(out, "m4 heap used {:x} of {:x}\r\n", heap.used(), HEAP_PAGES * PAGE);
    Some(Built { block, mdl: block + 8 })
}

/// Run milestone 4 for the loader started as `loader` (argv[0]): returns an ARC status, and does not return at all when the
/// kernel starts.
pub fn run(out: &mut Log, argc: u32, argv: *const *const u8) -> u32 {
    let a = |n: &str| arg(argc, argv, n);
    let loader = unsafe { arc::cstr(*argv) };
    let opts = a("OSLoadOptions").unwrap_or("");
    let kernel_file = modules::option(opts, "KERNEL").unwrap_or("ntoskrnl.exe");
    let hal_file = modules::option(opts, "HAL").unwrap_or("hal.dll");
    let (Some(root_dev), Some(win)) = (a("OSLoadPartition"), a("OSLoadFilename")) else {
        let _ = write!(out, "m4 OSLoadPartition or OSLoadFilename is missing\r\n");
        return arc::ENOENT;
    };
    let hal_dev = a("X86SystemPartition").or(a("SystemPartition")).unwrap_or("");
    let boot_name = modules::option(opts, "BOOTDEVICE").unwrap_or(root_dev);
    let _ = write!(out, "m4 windows {root_dev}{win}, kernel {kernel_file}, hal {hal_file}\r\n");

    let placer = Placer::new();
    modules::print_memory(out, "m4", &placer);
    let (sysfs, rootfs) = match modules::mount_both(out, "m4", loader, root_dev) {
        Ok(f) => f,
        Err(e) => return e,
    };
    let mut c = Ctx::new(placer, rootfs, sysfs, root_dev, win, "\\System32\\", "m4");
    out.console = false;

    // the kernel goes first so nothing else takes its base: XP does not start from a relocated kernel
    let mut status = modules::load_kernel_and_hal(out, &mut c, loader, kernel_file, hal_file);
    if status == arc::ESUCCESS {
        status = c.load_imports(out, 0);
    }
    if status != arc::ESUCCESS {
        return status;
    }
    if let Some(k) = c.mods[0] {
        let ib = k.info.image_base;
        let want = if ib >= KSEG0 { ib } else { KSEG0 | ib };
        if k.base != want {
            let _ = write!(out, "m4 the kernel is at {:08x}, not its link base {want:08x}\r\n", k.base);
        }
    }
    let (hive_va, hive_len) = match load_hive(out, &mut c) {
        Ok(h) => h,
        Err(e) => {
            let _ = write!(out, "m4 cannot read the SYSTEM hive, status {e}\r\n");
            return e;
        }
    };
    let hive = match Hive::open(unsafe { core::slice::from_raw_parts(hive_va as *const u8, hive_len as usize) }) {
        Ok(h) => h,
        Err(_) => {
            let _ = write!(out, "m4 the SYSTEM hive is not a clean regf file\r\n");
            return arc::ENOEXEC;
        }
    };
    let mut drivers: [Option<Driver>; MAX_DRIVERS] = [None; MAX_DRIVERS];
    let (Ok(ndrv), Ok(nls)) = (bootreg::boot_drivers(&hive, &mut drivers, b"Fastfat"), bootreg::nls_names(&hive)) else {
        let _ = write!(out, "m4 the SYSTEM hive lacks the control set, services or NLS keys\r\n");
        return arc::ENOEXEC;
    };
    let _ = write!(out, "m4 {ndrv} boot drivers; nls {} {} {}, font {}\r\n", Show(nls.ansi.bytes()), Show(nls.oem.bytes()), Show(nls.case.bytes()), Show(nls.font.bytes()));

    let mut drv_mod = [0usize; MAX_DRIVERS];
    for (k, d) in drivers.iter().flatten().enumerate() {
        if status != arc::ESUCCESS {
            break;
        }
        let Some(p) = driver_path(win, d) else { return arc::ENOEXEC };
        let file = p.text().rsplit('\\').next().unwrap_or("");
        let from = c.n;
        match c.load_root(out, &p, file.as_bytes(), TYPE_DRIVER) {
            Ok(i) => drv_mod[k] = i,
            Err(e) => {
                let _ = write!(out, "m4 cannot load boot driver {}, status {e}\r\n", p.text());
                return e;
            }
        }
        status = c.load_imports(out, from);
    }
    if status != arc::ESUCCESS {
        return status;
    }
    match c.snap_all(out, false) {
        Ok(0) => {}
        Ok(_) => return arc::ENOEXEC,
        Err(e) => return e,
    }
    let mut counts = [(0u16, false); MAX_MODULES];
    importers(&c, &mut counts);
    for (m, k) in c.mods.iter().flatten().zip(&counts) {
        let _ = write!(out, "m4 image {} {:08x} {:x} entry {:x} type {} imported by {}{}\r\n", m.name.text(), m.base, m.info.size_of_image, m.info.entry, m.kind, k.0, if k.1 { " (driver)" } else { "" });
    }

    // the NLS tables, one run of pages in the order ANSI, OEM, case; and the font, whole file in the heap
    let mut files = [const { None::<FatFile> }; 3];
    let mut pages = 0;
    for (f, name) in files.iter_mut().zip([nls.ansi, nls.oem, nls.case]) {
        let ff = match c.rootfs.open(Path::new(&[win, "\\system32\\", Show(name.bytes()).as_str()]).text().as_bytes()) {
            Ok(ff) => ff,
            Err(e) => {
                let _ = write!(out, "m4 cannot open NLS table {}, status {e}\r\n", Show(name.bytes()));
                return e;
            }
        };
        pages += (ff.size as u32).div_ceil(PAGE);
        *f = Some(ff);
    }
    let nls_va = match take(&mut c.placer, 0x300, pages, TYPE_NLS) {
        Ok(v) => v,
        Err(e) => return e,
    };
    let mut at = nls_va;
    let mut nls_addr = [0u32; 3];
    for (i, f) in files.iter_mut().enumerate() {
        let f = f.as_mut().unwrap();
        unsafe { core::ptr::write_bytes(at as *mut u8, 0, (f.size as u32).div_ceil(PAGE) as usize * PAGE as usize) };
        if let Err(e) = read_into(&mut c.rootfs, f, at) {
            return e;
        }
        nls_addr[i] = at;
        at += (f.size as u32).div_ceil(PAGE) * PAGE;
    }

    let heap_va = match take(&mut c.placer, 0x62, HEAP_PAGES, TYPE_HEAP) {
        Ok(v) => v,
        Err(e) => return e,
    };
    let mut heap = Heap::new(heap_va, HEAP_PAGES * PAGE);
    let font_path = Path::new(&[win, "\\Fonts\\", Show(nls.font.bytes()).as_str()]);
    let font = match c.rootfs.open(font_path.text().as_bytes()) {
        Ok(mut ff) => {
            let Some(va) = heap.alloc(ff.size as u32, 4) else { return arc::ENOMEM };
            if let Err(e) = read_into(&mut c.rootfs, &mut ff, va) {
                return e;
            }
            let file = unsafe { core::slice::from_raw_parts(va as *const u8, ff.size as usize) };
            match font_resource(file) {
                Some(off) => va + off as u32,
                None => {
                    let _ = write!(out, "m4 {} has no font resource\r\n", font_path.text());
                    return arc::ENOEXEC;
                }
            }
        }
        Err(e) => {
            let _ = write!(out, "m4 cannot open the OEM font {}, status {e}\r\n", font_path.text());
            return e;
        }
    };
    let (stack, pcr, tss) = (
        take(&mut c.placer, 0x82, STACK_PAGES, TYPE_STACK),
        take(&mut c.placer, 0x3fa, 2, TYPE_PCR),
        take(&mut c.placer, 0x3fc, 3, TYPE_TSS),
    );
    let (Ok(_), Ok(pcr), Ok(tss)) = (stack, pcr, tss) else { return arc::ENOMEM };
    unsafe { core::ptr::write_bytes(pcr as *mut u8, 0, 5 * PAGE as usize) };

    let layout = layout_for(c.mods[0].unwrap().info.os_version);
    let Some(b) = build(out, &mut heap, &c, &drivers[..ndrv], &drv_mod[..ndrv], &counts, (hive_va, hive_len), nls_addr, font, opts, hal_dev, boot_name, layout) else {
        let _ = write!(out, "m4 the loader heap is too small\r\n");
        return arc::ENOMEM;
    };
    let Some(ndesc) = memory_list(&mut heap, &c.placer, b.mdl) else {
        let _ = write!(out, "m4 the loader heap is too small for the memory list\r\n");
        return arc::ENOMEM;
    };
    let kernel = c.mods[0].unwrap();
    let entry = kernel.base + kernel.info.entry;
    let _ = write!(out, "m4 block {:08x}, {ndesc} descriptors, kernel entry {entry:08x}\r\n", b.block);
    if modules::has_switch(opts, "NOJUMP") {
        return arc::ESUCCESS;
    }
    if !enter::map_pages((pcr - KSEG0) / PAGE, b.mdl) {
        let _ = write!(out, "m4 no page table behind directory entry 0x3ff\r\n");
        return arc::ENOMEM;
    }
    enter::load_tables(tss);
    let _ = write!(out, "m4 jumping\r\n");
    enter::call_kernel(entry, b.block);
    4
}

/// A name for printing and path building.
struct Show<'a>(&'a [u8]);

impl Show<'_> {
    fn as_str(&self) -> &str {
        core::str::from_utf8(self.0).unwrap_or("?")
    }
}

impl core::fmt::Display for Show<'_> {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.write_str(self.as_str())
    }
}
