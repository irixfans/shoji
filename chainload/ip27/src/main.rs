//! The Origin 200 and 2000 shim, booted by the stock PROM as an ELF64. First argument is the mode:
//! `status` (read only), `install` (boot block, still big-endian), `commit` (clear bit 15, reset)
//! or `restore` (put `stock0` back); `reflash`, `flashcommit` and `flashrestore` do the same for a whole code-area
//! image. A second argument, the node count, reaches the flash of node 1 as well.
//! README.md and docs/designs/chain-load.md say what each does.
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
use chainload::ip27 as board;
use chainload::saved;
use nodeflash::bootblock::{stub_words, StubParams};
use nodeflash::driver::Bus;
use nodeflash::{image, install};

/// xkphys windows onto physical memory, as the PROM's loader hands out to a 64-bit program: cached
/// and uncached.
const XCACHED: u64 = 0xa800_0000_0000_0000;
const XUNCACHED: u64 = 0x9000_0000_0000_0000;
/// The node's own boot flash through the Hub window, uncached, and another node's (the named node's boot flash
/// window, the node number in the address above the 4 GiB node stride); and a Hub register block.
const FLASH: u64 = 0x9000_0000_1000_0000;
const REMOTE_FLASH: u64 = 0x9000_0000_3000_0000;
const NODE_STRIDE: u64 = 1 << 32;
const IO: u64 = 0x9200_0000_0000_0000;
const SPB: u64 = XCACHED + board::SPB_PHYS as u64;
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

// ---- the PROM's 64-bit ARCS: SPB at 0x1000, the firmware vector 8-byte pointers (observed on 6.156)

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

// ---- the node flash through the Hub's boot window

fn count() -> u32 {
    let v: u32;
    unsafe { asm!(".set push", ".set noat", "mfc0 {0}, $9", ".set pop", out(reg) v, options(nomem, nostack)) };
    v
}

/// The flash of node `.0` (the PROM's node number); node 0 is the shim's own.
struct NodeFlash(u64);

impl NodeFlash {
    fn base(&self) -> u64 {
        if self.0 == 0 { FLASH } else { REMOTE_FLASH + self.0 * NODE_STRIDE }
    }
}

impl Bus for NodeFlash {
    /// A write is a doubleword at eight times the unit address, as the PROM's own writer does.
    fn write(&mut self, unit: u32, v: u16) {
        unsafe { write_volatile((self.base() + 8 * u64::from(unit)) as *mut u64, u64::from(v)) };
    }
    /// A read is a word at the aligned address, the byte taken as the PROM takes it.
    fn read(&mut self, unit: u32) -> u16 {
        let w = unsafe { read_volatile((self.base() + u64::from(unit & !3)) as *const u32) };
        (w >> (24 - 8 * (unit & 3))) as u8 as u16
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

/// Cold-resets the node and never returns: caches are flushed first so what the layer reads is in RAM.
fn reset_node(fw: &mut Arcs64) -> ! {
    arcs::print(fw, b"shim: cold reset of the node\r\n");
    flush_caches();
    unsafe { write_volatile((IO + u64::from(board::NI_PORT_RESET)) as *mut u64, board::PORT_RESET_WHOLE_HUB) };
    loop {}
}

/// The stock PROM's parameter block outlives the reset and its signature passes the stage's test, so a processor released
/// before the stage builds its own would follow it. Written cached: `reset_node` flushes the line.
fn clear_spb() {
    unsafe { write_volatile(SPB as *mut u32, 0) };
}

/// Halts the other processors of the nodes whose flash changes: they idle in the stock PROM's loops in that flash,
/// where a fetch during an erase or program returns status, not code. The reset at the end restarts them.
fn halt_other_processors(nodes: u64) {
    let me = hub_read(board::PI_CPU_NUM) & 1;
    for node in 0..nodes {
        for slice in (0..2).filter(|s| node != 0 || *s != me) {
            let at = IO + node * NODE_STRIDE + u64::from(board::PI_CPU_ENABLE_A) + 8 * slice;
            unsafe { write_volatile(at as *mut u64, 0) };
        }
    }
    NodeFlash(0).delay_us(1000);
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
    install::IP27
}

fn stub_params() -> StubParams {
    StubParams { saved_phys: board::RECORD_PHYS, magic: u32::from_be_bytes(*b"NTCL"), entry_off: 8 }
}

fn stub() -> Vec<u8> {
    install::stub_bytes(&layout(), &stub_words(stub_params()))
}

// ---- the recovery copy of the stock sector 0 on the boot disk

/// `stock0` is a 64 KiB file in the volume header that the stock PROM can rewrite in place; `stock1` is node 1's.
fn stock0_path(argv0: &[u8], node: u64, buf: &mut [u8; 64]) -> usize {
    arcs::sibling_path(argv0, if node == 0 { b"stock0" } else { b"stock1" }, buf)
}

fn read_stock0(fw: &mut Arcs64, argv0: &[u8], node: u64) -> Option<Vec<u8>> {
    let mut p = [0u8; 64];
    let n = stock0_path(argv0, node, &mut p);
    let mut v = vec![0u8; 0x1_0000];
    let len = unsafe { arcs::load(fw, &p[..n], v.as_mut_ptr(), CHUNK)? };
    (len as usize == v.len()).then_some(v)
}

/// Writes the stock sector 0 to `stock0` unless it already holds one, and reads it back.
fn keep_stock0(fw: &mut Arcs64, argv0: &[u8], node: u64, stock: &[u8]) -> bool {
    if let Some(old) = read_stock0(fw, argv0, node) {
        if image::has_record(&old) && image::is_big_endian(&old) {
            say(fw, b"shim: stock0 already holds a stock sector 0; kept\r\n");
            return true;
        }
    }
    let mut p = [0u8; 64];
    let n = stock0_path(argv0, node, &mut p);
    let Ok(id) = fw.open_rw(&p[..n]) else { return false };
    let wrote = fw.write_file(id, stock);
    fw.close(id);
    if wrote != Some(stock.len() as u64) {
        return false;
    }
    matches!(read_stock0(fw, argv0, node), Some(back) if back == stock)
}

// ---- the whole code area: the image and the saved stock area on the boot disk

/// `flash` is the image, `prev0` and `prev1` the stock code areas the reflash saved (the volume header rewrites a file
/// in place, so each is made at the area's size).
fn prev_name(node: u64) -> &'static [u8] {
    if node == 0 { b"prev0" } else { b"prev1" }
}

fn area_len() -> usize {
    (layout().code_sectors * layout().part.sector_bytes) as usize
}

/// The image file, whole: `None` when it is missing, empty or longer than the code area.
fn read_image(fw: &mut Arcs64, argv0: &[u8]) -> Option<Vec<u8>> {
    let mut p = [0u8; 64];
    let n = arcs::sibling_path(argv0, b"flash", &mut p);
    let mut v = vec![0u8; area_len()];
    let len = arcs::load_into(fw, &p[..n], &mut v, CHUNK)?;
    v.truncate(len as usize);
    (len > 0).then_some(v)
}

fn read_prev(fw: &mut Arcs64, argv0: &[u8], node: u64) -> Option<Vec<u8>> {
    let mut p = [0u8; 64];
    let n = arcs::sibling_path(argv0, prev_name(node), &mut p);
    let mut v = vec![0u8; area_len()];
    let len = arcs::load_into(fw, &p[..n], &mut v, CHUNK)?;
    (len as usize == v.len()).then_some(v)
}

/// Writes the code area to `prevN` and reads it back, unless the file already holds it.
fn keep_prev(fw: &mut Arcs64, argv0: &[u8], node: u64, area: &[u8]) -> bool {
    if matches!(read_prev(fw, argv0, node), Some(old) if old == area) {
        say(fw, b"shim: the saved code area already matches the flash; kept\r\n");
        return true;
    }
    let mut p = [0u8; 64];
    let n = arcs::sibling_path(argv0, prev_name(node), &mut p);
    let Ok(id) = fw.open_rw(&p[..n]) else { return false };
    let wrote = fw.write_all(id, area);
    fw.close(id);
    wrote && matches!(read_prev(fw, argv0, node), Some(back) if back == area)
}

// ---- staging in RAM

/// Reads the layer into the staging area, builds the record and writes it. Returns the layer length.
fn stage_ram(fw: &mut Arcs64, argv0: &[u8]) -> Option<u32> {
    let mut p = [0u8; 64];
    let n = arcs::sibling_path(argv0, b"layer", &mut p);
    say(fw, b"shim: reading ");
    say(fw, &p[..n - 1]);
    let at = XUNCACHED + u64::from(board::LAYER_PHYS);
    let len = unsafe { arcs::load(fw, &p[..n], at as *mut u8, CHUNK)? };
    if len == 0 || len > board::LAYER_MAX {
        return None;
    }
    say_hex(fw, b": ", len);
    let layer = unsafe { core::slice::from_raw_parts(at as *const u8, len as usize) };
    let h = saved::Header {
        entry: 0xa000_0000 | board::LAYER_PHYS,
        stack: 0xa006_0000,
        layer_at: board::LAYER_PHYS,
        layer_len: len,
        layer_sum: saved::sum32(layer),
    };
    let mut buf = vec![0u8; saved::MAX];
    let mut w = saved::Writer::new(&mut buf, saved::Board::Ip27, h);
    for pa in board::RESTORE {
        w.reg(u64::from(pa), hub_read(pa)).ok()?;
    }
    let config = hub_read(board::MD_MEMORY_CONFIG);
    for (first_page, pages) in board::banks(config) {
        w.range(saved::Range { kind: board::MEMORY_FREE, first_page, pages }).ok()?;
    }
    let total = w.finish();
    say_hex(fw, b"shim: Hub memory configuration, low word ", config as u32);
    let rec = (XUNCACHED + u64::from(board::RECORD_PHYS)) as *mut u8;
    for (i, b) in buf[..total].iter().enumerate() {
        unsafe { write_volatile(rec.add(i), *b) };
    }
    Some(len)
}

/// Copies the record and the layer into another node's RAM at the same offsets: that node's processor reads its own RAM
/// when its stub looks for the record.
fn copy_to_node(node: u64, layer_len: u32) {
    let n = (board::LAYER_PHYS - board::RECORD_PHYS + layer_len) as usize;
    let (from, to) = (XUNCACHED + u64::from(board::RECORD_PHYS), XUNCACHED + node * NODE_STRIDE + u64::from(board::RECORD_PHYS));
    for i in 0..n {
        unsafe { write_volatile((to as *mut u8).add(i), read_volatile((from as *const u8).add(i))) };
    }
}

// ---- modes

fn status(fw: &mut Arcs64, node: u64) {
    let l = layout();
    let mut f = NodeFlash(node);
    if node != 0 {
        say_hex(fw, b"shim: node ", node as u32);
    }
    let id = nodeflash::driver::autoselect(&mut f, &l.part);
    say_hex(fw, b"shim: flash id ", u32::from(id.0) << 16 | u32::from(id.1));
    let mut s0 = vec![0u8; 0x1_0000];
    let _ = nodeflash::driver::read(&mut f, &l.part, 0, &mut s0);
    say_hex(fw, b"shim: mode word ", if image::has_record(&s0) { image::mode_word(&s0) } else { 0 });
    say(fw, if image::is_big_endian(&s0) { b"shim: big-endian\r\n" } else { b"shim: little-endian\r\n" });
    say(fw, if install::is_installed(&mut f, &l).unwrap_or(false) { b"shim: boot block installed\r\n" } else { b"shim: boot block not installed\r\n" });
    match install::payload_sum(&mut f, &l) {
        Ok(0) => say(fw, b"shim: payload byte sum 0\r\n"),
        _ => say(fw, b"shim: payload byte sum NOT zero\r\n"),
    }
}

#[unsafe(no_mangle)]
extern "C" fn shim_main(argc: u64, argv: *const *const u8) -> ! {
    let fw = &mut Arcs64;
    say(fw, b"\r\nchainload shim for the Origin PROM\r\n");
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
    let mode = arg(1);
    let l = layout();
    // the node count: a second node's flash is written only when the caller says the machine has one
    let nodes = match &arg(2)[..] {
        b"2\0" => 2,
        _ => 1,
    };
    let mode = &mode[..mode.len() - 1];
    if matches!(mode, b"install" | b"commit" | b"restore" | b"reflash" | b"flashcommit" | b"flashrestore") {
        halt_other_processors(nodes);
    }
    match mode {
        b"install" => {
            for node in 0..nodes {
                let mut f = NodeFlash(node);
                let tail: Vec<u8> = Vec::new();
                if let Err(e) = install::stage(&mut f, &l, &stub(), &tail) {
                    say_hex(fw, b"shim: stage failed, error ", e_code(&e));
                    fail(fw, b"the stub was not staged");
                }
                say(fw, b"shim: stub staged in the flash tail\r\n");
                let mut keep = |stock: &[u8]| keep_stock0(fw, argv0, node, stock);
                match install::install(&mut f, &l, &mut keep) {
                    Ok(_) => say(fw, b"shim: sector 0 rewritten with the dual-order block; the mode word is still big-endian\r\n"),
                    Err(e) => {
                        say_hex(fw, b"shim: install failed, error ", e_code(&e));
                        fail(fw, b"sector 0 was not rewritten or the recovery copy could not be saved");
                    }
                }
            }
            (0..nodes).for_each(|n| status(fw, n));
            reset_node(fw)
        }
        b"commit" => {
            let Some(len) = stage_ram(fw, argv0) else { fail(fw, b"the layer or the record could not be staged") };
            // node 1 first: a refusal there leaves node 0 big-endian, and nothing was reset
            for node in (0..nodes).rev() {
                if node != 0 {
                    copy_to_node(node, len);
                }
                match install::commit(&mut NodeFlash(node), &l, &stub()) {
                    Ok(()) => say(fw, b"shim: mode word bit 15 cleared\r\n"),
                    Err(e) => {
                        say_hex(fw, b"shim: commit failed, error ", e_code(&e));
                        fail(fw, b"the mode word was not changed");
                    }
                }
            }
            (0..nodes).for_each(|n| status(fw, n));
            clear_spb();
            reset_node(fw)
        }
        b"restore" => {
            for node in 0..nodes {
                let Some(stock) = read_stock0(fw, argv0, node) else { fail(fw, b"no stock file to restore from") };
                match install::restore(&mut NodeFlash(node), &l, &stock) {
                    Ok(()) => say(fw, b"shim: stock sector 0 restored\r\n"),
                    Err(e) => {
                        say_hex(fw, b"shim: restore failed, error ", e_code(&e));
                        fail(fw, b"restore failed");
                    }
                }
            }
            (0..nodes).for_each(|n| status(fw, n));
            reset_node(fw)
        }
        b"reflash" => {
            let Some(image) = read_image(fw, argv0) else { fail(fw, b"no image in the flash file, or it is longer than the code area") };
            for node in 0..nodes {
                let mut keep = |area: &[u8]| keep_prev(fw, argv0, node, area);
                match install::reflash(&mut NodeFlash(node), &l, &image, &mut keep) {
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
            }
            (0..nodes).for_each(|n| status(fw, n));
            reset_node(fw)
        }
        b"flashcommit" => {
            let Some(image) = read_image(fw, argv0) else { fail(fw, b"no image in the flash file, or it is longer than the code area") };
            // node 1 first, as `commit` does
            for node in (0..nodes).rev() {
                match install::commit_image(&mut NodeFlash(node), &l, &image) {
                    Ok(()) => say(fw, b"shim: mode word bit 15 cleared\r\n"),
                    Err(e) => {
                        say_hex(fw, b"shim: commit failed, error ", e_code(&e));
                        fail(fw, b"the mode word was not changed");
                    }
                }
            }
            (0..nodes).for_each(|n| status(fw, n));
            clear_spb();
            reset_node(fw)
        }
        b"flashrestore" => {
            for node in 0..nodes {
                let Some(prev) = read_prev(fw, argv0, node) else { fail(fw, b"no saved code area to restore from") };
                match install::restore_all(&mut NodeFlash(node), &l, &prev) {
                    Ok(_) => say(fw, b"shim: stock code area restored\r\n"),
                    Err(e) => {
                        say_hex(fw, b"shim: restore failed, error ", e_code(&e));
                        fail(fw, b"restore failed");
                    }
                }
            }
            (0..nodes).for_each(|n| status(fw, n));
            reset_node(fw)
        }
        _ => {
            (0..nodes).for_each(|n| status(fw, n));
            say(fw, b"shim: modes are status, install, commit, restore, reflash, flashcommit and flashrestore, each with an optional node count\r\n");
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
