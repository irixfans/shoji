//! The Origin 300, Fuel and Tezro shim, booted by the stock PROM as an ELF64. First argument is the mode:
//! `status` (read only), `install` (boot block, stub and stock copy, still big-endian), `commit` (layer into the flash
//! tail, clear bit 15, reset), `roundtrip` (commit, then switch back to IRIX from the copy in the tail, reset) or
//! `restore` (put `stock0` back); `reflash`, `flashcommit`, `reflashcommit` (both, one reset) and `flashrestore` do the same for a whole code-area image.
//! Booted as `nt` with no mode it commits. README.md and docs/designs/chain-load.md say more.
#![feature(asm_experimental_arch)]
#![no_std]
#![no_main]

extern crate alloc;

use alloc::vec;
use alloc::vec::Vec;
use core::alloc::{GlobalAlloc, Layout};
use core::arch::{asm, global_asm};
use core::cell::UnsafeCell;
use core::ptr::{read_volatile, write_volatile};

use chainload::arcs::{self, Arcs};
use chainload::ip35 as board;
use chainload::ip35::{park_others, Park, Stuck, PROM_LAUNCH};
use chainload::saved;
use nodeflash::bootblock::{ip35_stub_words, Ip35Stub};
use nodeflash::driver::Bus;
use nodeflash::{image, install};

/// xkphys windows onto physical memory, as the PROM's loader hands out to a 64-bit program: cached
/// and uncached.
const XCACHED: u64 = 0xa800_0000_0000_0000;
const XUNCACHED: u64 = 0x9000_0000_0000_0000;
/// The node's boot flash through the Bedrock's node-local boot space, uncached, and a Bedrock register block.
const FLASH: u64 = 0x9000_0000_1800_0000;
const IO: u64 = 0x9200_0000_0000_0000;
/// A node's memory, uncached, by node number: the window the PROM's launch blocks are read through.
const NODE_MEMORY: u64 = 0x9600_0000_0000_0000;
const SPB: u64 = XCACHED + 0x1000;
const CHUNK: u32 = 0x1_0000;

global_asm!(
    ".set noreorder",
    ".section .text._start,\"ax\"",
    ".globl _start",
    "_start:",
    "  dla $29, __stack_top",
    "  j shim_main",
    "  nop",
);

// ---- allocator: sector buffers for nodeflash, never freed

struct Bump(UnsafeCell<usize>);
unsafe impl Sync for Bump {}

unsafe extern "C" {
    static __arena_start: u8;
    static __arena_end: u8;
}

#[global_allocator]
static HEAP: Bump = Bump(UnsafeCell::new(0));

unsafe impl GlobalAlloc for Bump {
    unsafe fn alloc(&self, l: Layout) -> *mut u8 {
        let cur = self.0.get();
        let start = &raw const __arena_start as usize;
        let end = &raw const __arena_end as usize;
        let at = (if unsafe { *cur } == 0 { start } else { unsafe { *cur } }).next_multiple_of(l.align());
        if at + l.size() > end {
            return core::ptr::null_mut();
        }
        unsafe { *cur = at + l.size() };
        at as *mut u8
    }
    unsafe fn dealloc(&self, _: *mut u8, _: Layout) {}
}

// ---- the PROM's 64-bit ARCS: SPB at 0x1000, the firmware vector 8-byte pointers (observed on 6.156 and 6.210)

struct Arcs64;

fn slot(n: u64) -> u64 {
    unsafe { read_volatile((read_volatile((SPB + 0x40) as *const u64) + 8 * n) as *const u64) }
}

// ARCS64's ULONG and LONG are 64 bits: counts and file ids are stored through pointers as doublewords
// (a word on an odd word boundary is an address error in the PROM).
impl Arcs64 {
    fn open_mode(&mut self, path: &[u8], mode: u32) -> Result<u32, u32> {
        let f: extern "C" fn(*const u8, u64, *mut u64) -> i64 = unsafe { core::mem::transmute(slot(23)) };
        let mut id = 0u64;
        match f(path.as_ptr(), u64::from(mode), &mut id) {
            0 => Ok(id as u32),
            e => Err(e as u32),
        }
    }
    fn write_file(&mut self, file: u32, s: &[u8]) -> Option<u64> {
        let f: extern "C" fn(u64, *const u8, u64, *mut u64) -> i64 = unsafe { core::mem::transmute(slot(27)) };
        let mut n = 0u64;
        (f(u64::from(file), s.as_ptr(), s.len() as u64, &mut n) == 0).then_some(n)
    }
    /// All of `s`, in `CHUNK`-byte writes: the PROM's SCSI path takes no more at once, and a longer write times out.
    fn write_all(&mut self, file: u32, s: &[u8]) -> bool {
        s.chunks(CHUNK as usize).all(|c| self.write_file(file, c) == Some(c.len() as u64))
    }
}

impl Arcs for Arcs64 {
    fn write(&mut self, file: u32, s: &[u8]) {
        self.write_file(file, s);
    }
    fn open(&mut self, path: &[u8]) -> Result<u32, u32> {
        self.open_mode(path, 0)
    }
    fn open_rw(&mut self, path: &[u8]) -> Result<u32, u32> {
        self.open_mode(path, 2)
    }
    fn read(&mut self, file: u32, dst: *mut u8, n: u32) -> Result<u32, u32> {
        let f: extern "C" fn(u64, *mut u8, u64, *mut u64) -> i64 = unsafe { core::mem::transmute(slot(25)) };
        let mut got = 0u64;
        match f(u64::from(file), dst, u64::from(n), &mut got) {
            0 => Ok(got as u32),
            e => Err(e as u32),
        }
    }
    fn close(&mut self, file: u32) {
        let f: extern "C" fn(u64) -> i64 = unsafe { core::mem::transmute(slot(24)) };
        f(u64::from(file));
    }
    fn getenv(&mut self, name: &[u8]) -> Option<&'static [u8]> {
        let f: extern "C" fn(*const u8) -> *const u8 = unsafe { core::mem::transmute(slot(30)) };
        let v = f(name.as_ptr());
        if v.is_null() {
            return None;
        }
        let mut n = 0;
        while unsafe { *v.add(n) } != 0 {
            n += 1;
        }
        Some(unsafe { core::slice::from_raw_parts(v, n + 1) })
    }
}

fn flush_caches() {
    let f: extern "C" fn() = unsafe { core::mem::transmute(slot(34)) };
    f();
}

// ---- the node flash through the Bedrock's boot space

fn count() -> u32 {
    let v: u32;
    unsafe { asm!(".set push", ".set noat", "mfc0 {0}, $9", ".set pop", out(reg) v, options(nomem, nostack)) };
    v
}

struct NodeFlash;

impl Bus for NodeFlash {
    /// A write is a 16-bit word in a doubleword store at eight times the unit address, as the PROM's own writer does.
    fn write(&mut self, unit: u32, v: u16) {
        unsafe { write_volatile((FLASH + 8 * u64::from(unit)) as *mut u64, u64::from(v)) };
    }
    /// A read is the 16-bit unit at twice its address.
    fn read(&mut self, unit: u32) -> u16 {
        unsafe { read_volatile((FLASH + 2 * u64::from(unit)) as *const u16) }
    }
    /// Count runs at half the CPU clock; 50 ticks a microsecond is under that for any clock over 100 MHz.
    fn delay_us(&mut self, us: u32) {
        let t0 = count();
        while count().wrapping_sub(t0) < us * 50 {}
    }
}

fn hub_read(pa: u32) -> u64 {
    unsafe { read_volatile((IO + u64::from(pa)) as *const u64) }
}

/// Resets the node and never returns: the stock PROM's own restart stores (reset enable 1, then a local and a port
/// reset). Caches are flushed first so what the stub reads is in the flash and RAM.
fn reset_node(fw: &mut Arcs64) -> ! {
    arcs::print(fw, b"shim: cold reset of the node\r\n");
    flush_caches();
    unsafe {
        write_volatile((IO + u64::from(board::NI_RESET_ENABLE)) as *mut u64, board::RESET_ENABLE);
        write_volatile((IO + u64::from(board::NI_PORT_RESET)) as *mut u64, board::PORT_RESET_LOCAL);
    }
    loop {}
}

/// Where a parked processor says it has arrived: one doubleword each, in cached memory the processors share.
struct Flags(UnsafeCell<[u64; 4]>);
unsafe impl Sync for Flags {}
static PARKED: Flags = Flags(UnsafeCell::new([0; 4]));

// The entry the PROM's launch routine hands a waiting processor (`a0` is its flag); it never returns to the PROM's loop in the flash.
global_asm!(
    ".set noreorder",
    ".globl park_spin",
    "park_spin:",
    "  daddiu $2, $0, 1",
    "  sd $2, 0($4)",
    "1: b 1b",
    "  nop",
);

unsafe extern "C" {
    fn park_spin();
}

struct Others;

impl Park for Others {
    fn hub(&mut self, pa: u32) -> u64 {
        hub_read(pa)
    }
    fn node_word(&mut self, nasid: u64, offset: u32) -> u64 {
        unsafe { read_volatile((NODE_MEMORY | nasid << 33 | u64::from(offset)) as *const u64) }
    }
    fn launch(&mut self, nasid: u64, slice: u32) {
        let flag = unsafe { (PARKED.0.get() as *mut u64).add(slice as usize) };
        unsafe { write_volatile(flag, 0) };
        let f: extern "C" fn(u64, u64, u64, u64, u64, u64) = unsafe { core::mem::transmute(PROM_LAUNCH) };
        f(nasid, u64::from(slice), park_spin as usize as u64, flag as u64, 0, 0);
    }
    fn parked(&mut self, slice: u32) -> bool {
        unsafe { read_volatile((PARKED.0.get() as *const u64).add(slice as usize)) != 0 }
    }
    /// Count runs at half the CPU clock, 300 ticks a microsecond at the fastest R14000 or R16000: a wait is at least `us`, and
    /// 250 MHz under QEMU's 500 MHz Origin 300 makes it about a fifth longer.
    fn delay_us(&mut self, us: u32) {
        let t0 = count();
        while count().wrapping_sub(t0) < us * 300 {}
    }
}

fn say(fw: &mut Arcs64, s: &[u8]) {
    arcs::print(fw, s);
}

fn say_hex(fw: &mut Arcs64, label: &[u8], v: u32) {
    arcs::print(fw, label);
    arcs::print_hex(fw, v);
    arcs::print(fw, b"\r\n");
}

fn fail(fw: &mut Arcs64, what: &[u8]) -> ! {
    arcs::print(fw, b"shim: ");
    arcs::print(fw, what);
    arcs::print(fw, b"; nothing was reset\r\n");
    loop {}
}

fn layout() -> install::Layout {
    install::IP35
}

fn stub_params() -> Ip35Stub {
    Ip35Stub {
        blob_flash: board::BLOB_FLASH,
        magic_read: layout().lane.le_fetch(b"NTCL", 0),
        md_pa: board::MD_MEMORY_CONFIG,
        ram_phys: board::RECORD_PHYS,
        words: board::BLOB_BYTES / 4,
        entry: board::LAYER_ENTRY,
    }
}

fn stub() -> Vec<u8> {
    install::stub_bytes(&layout(), &ip35_stub_words(stub_params()))
}

// ---- the recovery copy of the stock sector 0 on the boot disk

/// `stock0` is a 64 KiB file in the volume header that the stock PROM can rewrite in place.
fn stock0_path(argv0: &[u8], buf: &mut [u8; 64]) -> usize {
    arcs::sibling_path(argv0, b"stock0", buf)
}

fn read_stock0(fw: &mut Arcs64, argv0: &[u8]) -> Option<Vec<u8>> {
    let mut p = [0u8; 64];
    let n = stock0_path(argv0, &mut p);
    let mut v = vec![0u8; 0x1_0000];
    let len = unsafe { arcs::load(fw, &p[..n], v.as_mut_ptr(), CHUNK)? };
    (len as usize == v.len()).then_some(v)
}

/// Writes the stock sector 0 to `stock0` unless it already holds one, and reads it back.
fn keep_stock0(fw: &mut Arcs64, argv0: &[u8], stock: &[u8]) -> bool {
    if let Some(old) = read_stock0(fw, argv0) {
        if image::has_record(&old) && image::is_big_endian(&old) {
            say(fw, b"shim: stock0 already holds a stock sector 0; kept\r\n");
            return true;
        }
    }
    let mut p = [0u8; 64];
    let n = stock0_path(argv0, &mut p);
    let Ok(id) = fw.open_rw(&p[..n]) else { return false };
    let wrote = fw.write_file(id, stock);
    fw.close(id);
    if wrote != Some(stock.len() as u64) {
        return false;
    }
    matches!(read_stock0(fw, argv0), Some(back) if back == stock)
}

// ---- the whole code area: the image and the saved stock area on the boot disk

fn area_len() -> usize {
    (layout().code_sectors * layout().part.sector_bytes) as usize
}

/// The image file `flash`, whole: `None` when it is missing, empty or longer than the code area.
fn read_image(fw: &mut Arcs64, argv0: &[u8]) -> Option<Vec<u8>> {
    let mut p = [0u8; 64];
    let n = arcs::sibling_path(argv0, b"flash", &mut p);
    let mut v = vec![0u8; area_len()];
    let len = arcs::load_into(fw, &p[..n], &mut v, CHUNK)?;
    v.truncate(len as usize);
    (len > 0).then_some(v)
}

/// `prev0` is the stock code area the reflash saved, made at the area's size (the volume header rewrites a file in place).
fn read_prev(fw: &mut Arcs64, argv0: &[u8]) -> Option<Vec<u8>> {
    let mut p = [0u8; 64];
    let n = arcs::sibling_path(argv0, b"prev0", &mut p);
    let mut v = vec![0u8; area_len()];
    let len = arcs::load_into(fw, &p[..n], &mut v, CHUNK)?;
    (len as usize == v.len()).then_some(v)
}

/// Writes the code area to `prev0` and reads it back, unless the file already holds it.
fn keep_prev(fw: &mut Arcs64, argv0: &[u8], area: &[u8]) -> bool {
    if matches!(read_prev(fw, argv0), Some(old) if old == area) {
        say(fw, b"shim: the saved code area already matches the flash; kept\r\n");
        return true;
    }
    let mut p = [0u8; 64];
    let n = arcs::sibling_path(argv0, b"prev0", &mut p);
    let Ok(id) = fw.open_rw(&p[..n]) else { return false };
    let wrote = fw.write_all(id, area);
    fw.close(id);
    wrote && matches!(read_prev(fw, argv0), Some(back) if back == area)
}

// ---- staging in the flash tail

/// Reads the layer, builds the record and returns the blob the flash tail holds: the record page, then the layer.
fn build_blob(fw: &mut Arcs64, argv0: &[u8]) -> Option<Vec<u8>> {
    let mut p = [0u8; 64];
    let n = arcs::sibling_path(argv0, b"layer", &mut p);
    say(fw, b"shim: reading ");
    say(fw, &p[..n - 1]);
    // the layer is read into the staging area's own place in RAM, where the stub will copy it back to
    let at = XUNCACHED + u64::from(board::LAYER_PHYS);
    let len = unsafe { arcs::load(fw, &p[..n], at as *mut u8, CHUNK)? };
    if len == 0 || len > chainload::ip27::LAYER_MAX {
        return None;
    }
    say_hex(fw, b": ", len);
    let layer = unsafe { core::slice::from_raw_parts(at as *const u8, len as usize) };
    let h = saved::Header {
        entry: board::LAYER_ENTRY,
        stack: 0xa006_0000,
        layer_at: board::LAYER_PHYS,
        layer_len: len,
        layer_sum: saved::sum32(layer),
    };
    let mut rec = vec![0u8; saved::MAX];
    let mut w = saved::Writer::new(&mut rec, saved::Board::Ip35, h);
    let config = hub_read(board::MD_MEMORY_CONFIG);
    // the first register is the memory configuration: the stub restores it from this offset before any RAM answers
    w.reg(u64::from(board::MD_MEMORY_CONFIG), config).ok()?;
    for (first_page, pages) in board::banks(config) {
        w.range(saved::Range { kind: board::MEMORY_FREE_KIND, first_page, pages }).ok()?;
    }
    w.finish();
    say_hex(fw, b"shim: memory configuration, high word ", (config >> 32) as u32);
    say_hex(fw, b"shim: memory configuration, low word ", config as u32);
    let mut blob = rec;
    blob.resize(chainload::ip27::RECORD_MAX as usize, 0);
    blob.extend_from_slice(layer);
    Some(blob)
}

/// The PROM's restart parameter block is stale after the reset; a second processor must not trust it.
fn clear_spb() {
    unsafe { write_volatile((XUNCACHED + u64::from(board::SPB_PHYS)) as *mut u32, 0) };
}

// ---- modes

fn status(fw: &mut Arcs64) {
    let l = layout();
    let mut f = NodeFlash;
    say(fw, if nodeflash::driver::cfi_is_amd(&mut f) { b"shim: flash answers the CFI query, AMD command set\r\n" } else { b"shim: flash does NOT answer the AMD CFI query\r\n" });
    let mut s0 = vec![0u8; 0x1_0000];
    let _ = nodeflash::driver::read(&mut f, &l.part, 0, &mut s0);
    say_hex(fw, b"shim: mode word ", if image::has_record(&s0) { image::mode_word(&s0) } else { 0 });
    say(fw, if image::is_big_endian(&s0) { b"shim: big-endian\r\n" } else { b"shim: little-endian\r\n" });
    say(fw, if install::is_installed(&mut f, &l).unwrap_or(false) { b"shim: boot block installed\r\n" } else { b"shim: boot block not installed\r\n" });
    match install::payload_sum(&mut f, &l) {
        Ok(0) => say(fw, b"shim: payload byte sum 0\r\n"),
        _ => say(fw, b"shim: payload byte sum NOT zero\r\n"),
    }
    match install::stock_copy(&mut f, &l) {
        Ok(install::StockCopy::Valid) => say(fw, b"shim: stock copy in the flash tail verifies\r\n"),
        Ok(install::StockCopy::Missing) => say(fw, b"shim: no stock copy in the flash tail\r\n"),
        Ok(install::StockCopy::Unused) => {}
        _ => say(fw, b"shim: stock copy in the flash tail does NOT verify\r\n"),
    }
}

/// The IRIX to NT switch: the layer and record into the tail, then bit 15 cleared. Leaves the flash little-endian.
fn commit_flash(fw: &mut Arcs64, f: &mut NodeFlash, argv0: &[u8]) {
    let l = layout();
    let Some(blob) = build_blob(fw, argv0) else { fail(fw, b"the layer or the record could not be built") };
    if let Err(e) = install::stage(f, &l, &[], &blob) {
        say_hex(fw, b"shim: stage failed, error ", e_code(&e));
        fail(fw, b"the record and layer were not written to the flash tail");
    }
    say(fw, b"shim: record and layer written to the flash tail\r\n");
    match install::commit(f, &l, &stub()) {
        Ok(()) => say(fw, b"shim: mode word bit 15 cleared\r\n"),
        Err(e) => {
            say_hex(fw, b"shim: commit failed, error ", e_code(&e));
            fail(fw, b"the mode word was not changed");
        }
    }
}

#[unsafe(no_mangle)]
extern "C" fn shim_main(argc: u64, argv: *const *const u8) -> ! {
    let fw = &mut Arcs64;
    say(fw, b"\r\nchainload shim for the IP35 PROM\r\n");
    let arg = |i: u64| -> &'static [u8] {
        if i >= argc || argv.is_null() {
            return b"\0";
        }
        let p = unsafe { *argv.add(i as usize) };
        let mut n = 0;
        while unsafe { *p.add(n) } != 0 {
            n += 1;
        }
        unsafe { core::slice::from_raw_parts(p, n + 1) }
    };
    let argv0 = arg(0);
    // `boot -f dksc(0,2,8)nt` is the IRIX to NT switch: the same program under another name always commits. The PROM
    // fills argv[1..] with its environment when the line gives no argument, so the mode is not read then.
    let base = argv0.iter().rposition(|c| *c == b')').map_or(0, |i| i + 1);
    let mode = if &argv0[base..] == b"nt\0" { b"commit\0" } else { arg(1) };
    let l = layout();
    let mut f = NodeFlash;
    let mode = &mode[..mode.len() - 1];
    // the other processors idle in the stock PROM's loop, in the flash that is about to be erased and programmed
    if matches!(mode, b"install" | b"commit" | b"roundtrip" | b"restore" | b"reflash" | b"flashcommit" | b"reflashcommit" | b"flashrestore") {
        match park_others(&mut Others) {
            Ok(mask) => say_hex(fw, b"shim: processors parked in RAM, slice mask ", mask),
            Err(Stuck::NotWaiting(slice)) => {
                say_hex(fw, b"shim: processor never reached the PROM's wait loop: ", slice);
                fail(fw, b"another processor is still in the PROM's boot");
            }
            Err(Stuck::NoArrival(slice)) => {
                say_hex(fw, b"shim: no arrival from processor ", slice);
                fail(fw, b"another processor would not leave the PROM's loop");
            }
        }
    }
    match mode {
        b"install" => {
            let mut keep = |stock: &[u8]| keep_stock0(fw, argv0, stock);
            match install::install_with_stub(&mut f, &l, &stub(), &mut keep) {
                Ok(_) => say(fw, b"shim: sector 0 rewritten with the dual-order block and the stub; the mode word is still big-endian\r\n"),
                Err(e) => {
                    say_hex(fw, b"shim: install failed, error ", e_code(&e));
                    fail(fw, b"sector 0 was not rewritten or the recovery copy could not be saved");
                }
            }
            status(fw);
            reset_node(fw)
        }
        b"commit" => {
            commit_flash(fw, &mut f, argv0);
            status(fw);
            clear_spb();
            reset_node(fw)
        }
        b"roundtrip" => {
            // NT to IRIX is the little-endian PROM's job; this runs the same rewrite from the big-endian side
            // while the CPU is still big-endian, so the model can show the stock PROM coming back.
            commit_flash(fw, &mut f, argv0);
            say(fw, b"shim: switching back to IRIX from the stock copy in the flash tail\r\n");
            flush_caches();
            if let Err(e) = install::switch_to_irix(&mut f, &l, &stub()) {
                say_hex(fw, b"shim: switch back failed, error ", e_code(&e));
                fail(fw, b"sector 0 was left as it was or the part is mid-rewrite");
            }
            say(fw, b"shim: sector 0 rewritten from the stock copy: big-endian, block kept\r\n");
            status(fw);
            clear_spb();
            reset_node(fw)
        }
        b"restore" => {
            let Some(stock) = read_stock0(fw, argv0) else { fail(fw, b"no stock0 file to restore from") };
            match install::restore(&mut f, &l, &stock) {
                Ok(()) => say(fw, b"shim: stock sector 0 restored\r\n"),
                Err(e) => {
                    say_hex(fw, b"shim: restore failed, error ", e_code(&e));
                    fail(fw, b"restore failed");
                }
            }
            status(fw);
            reset_node(fw)
        }
        b"reflash" => {
            let Some(image) = read_image(fw, argv0) else { fail(fw, b"no image in the flash file, or it is longer than the code area") };
            let mut keep = |area: &[u8]| keep_prev(fw, argv0, area);
            match install::reflash(&mut f, &l, &image, &mut keep) {
                Ok(r) => {
                    say_hex(fw, b"shim: sectors rewritten ", r.programmed.len() as u32);
                    say_hex(fw, b"shim: sectors erased ", r.erased.len() as u32);
                    say(fw, b"shim: code area rewritten with the full image; the mode word is still big-endian\r\n");
                }
                Err(e) => {
                    say_hex(fw, b"shim: reflash failed, error ", e_code(&e));
                    fail(fw, b"the code area was not rewritten or the saved copy could not be made");
                }
            }
            status(fw);
            reset_node(fw)
        }
        b"flashcommit" => {
            let Some(image) = read_image(fw, argv0) else { fail(fw, b"no image in the flash file, or it is longer than the code area") };
            match install::commit_image(&mut f, &l, &image) {
                Ok(()) => say(fw, b"shim: mode word bit 15 cleared\r\n"),
                Err(e) => {
                    say_hex(fw, b"shim: commit failed, error ", e_code(&e));
                    fail(fw, b"the mode word was not changed");
                }
            }
            status(fw);
            clear_spb();
            reset_node(fw)
        }
        b"reflashcommit" => {
            // an image with no big-endian half cannot be reset into between the two steps
            let Some(image) = read_image(fw, argv0) else { fail(fw, b"no image in the flash file, or it is longer than the code area") };
            let mut keep = |area: &[u8]| keep_prev(fw, argv0, area);
            match install::reflash_commit(&mut f, &l, &image, &mut keep) {
                Ok(r) => {
                    say_hex(fw, b"shim: sectors rewritten ", r.programmed.len() as u32);
                    say_hex(fw, b"shim: sectors erased ", r.erased.len() as u32);
                    say(fw, b"shim: code area rewritten with the full image; mode word bit 15 cleared\r\n");
                }
                Err(e) => {
                    say_hex(fw, b"shim: reflash and commit failed, error ", e_code(&e));
                    fail(fw, b"the code area was not rewritten, or the mode word was not changed");
                }
            }
            status(fw);
            clear_spb();
            reset_node(fw)
        }
        b"flashrestore" => {
            let Some(prev) = read_prev(fw, argv0) else { fail(fw, b"no saved code area to restore from") };
            match install::restore_all(&mut f, &l, &prev) {
                Ok(_) => say(fw, b"shim: stock code area restored\r\n"),
                Err(e) => {
                    say_hex(fw, b"shim: restore failed, error ", e_code(&e));
                    fail(fw, b"restore failed");
                }
            }
            status(fw);
            reset_node(fw)
        }
        _ => {
            status(fw);
            say(fw, b"shim: modes are status, install, commit, roundtrip, restore, reflash, flashcommit, reflashcommit and flashrestore\r\n");
            loop {}
        }
    }
}

/// A small number for each refusal, for the console: the reader has the source.
fn e_code(e: &install::Error) -> u32 {
    use install::Error::*;
    match e {
        Flash(_) => 1,
        Template(_) => 2,
        UnknownPart(a, b) => 0x100_0000 | u32::from(*a) << 8 | u32::from(*b) & 0xff,
        NotAStockImage => 4,
        AlreadyLittleEndian => 5,
        TailNotErased(_) => 6,
        NoRoom { .. } => 7,
        NotInstalled => 8,
        StubMismatch => 9,
        BadRestoreImage => 10,
        StubSlotsInUse(_) => 11,
        NoStockCopy => 12,
        BadStockCopy => 13,
        AlreadyBigEndian => 14,
        BadImage => 15,
    }
}

#[panic_handler]
fn panic(_: &core::panic::PanicInfo) -> ! {
    let fw = &mut Arcs64;
    arcs::print(fw, b"shim: panic\r\n");
    loop {}
}
