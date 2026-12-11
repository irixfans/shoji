//! The big-endian stub the stock IP24 PROM loads from a volume header
//! (`boot -f dksc(0,1,8)stub`). It reads the layer and a RAM-disk image from the
//! same header through the PROM's ARCS, stages them in bank 1 so that the MEMCFG
//! write that moves the bank to physical 0 puts them at their final addresses,
//! then calls the PROM's own flip routine, which restarts the CPU little-endian.
#![feature(asm_experimental_arch)]
#![no_std]
#![no_main]

use core::arch::global_asm;
use core::ptr::{read_volatile, write_volatile};

use chainload::arcs::{self, Arcs};
use chainload::ip22::*;
#[path = "../../../crates/ip22hw/src/lanes.rs"]
mod lanes;

const KSEG1: u32 = 0xa000_0000;
const SPB: u32 = 0x8000_1000;
const CHUNK: u32 = 0x1_0000; // the PROM's SCSI path takes no more than this safely

// The stub runs in bank 0, above the PROM's own data, which the remap leaves alone.
global_asm!(
    ".set noreorder",
    ".section .text._start,\"ax\"",
    ".globl _start",
    "_start:",
    "  mfc0 $8, $12",
    "  li $9, -2",
    "  and $8, $8, $9",
    "  mtc0 $8, $12",
    "  lui $29, 0x8820",
    "  j stub_main",
    "  nop",
);

/// The PROM's 32-bit ARCS firmware vector: slot numbers are the ARCS ones.
struct Arcs32;

fn slot(n: u32) -> usize {
    unsafe { read_volatile((read_volatile((SPB + 0x20) as *const u32) + 4 * n) as *const u32) as usize }
}

impl Arcs32 {
    fn open_mode(&mut self, path: &[u8], mode: u32) -> Result<u32, u32> {
        let f: extern "C" fn(*const u8, u32, *mut u32) -> u32 = unsafe { core::mem::transmute(slot(23)) };
        let mut id = 0;
        match f(path.as_ptr(), mode, &mut id) {
            0 => Ok(id),
            e => Err(e),
        }
    }
}

impl Arcs for Arcs32 {
    fn write(&mut self, file: u32, s: &[u8]) {
        let f: extern "C" fn(u32, *const u8, u32, *mut u32) -> u32 = unsafe { core::mem::transmute(slot(27)) };
        let mut n = 0;
        f(file, s.as_ptr(), s.len() as u32, &mut n);
    }
    fn open(&mut self, path: &[u8]) -> Result<u32, u32> {
        self.open_mode(path, 0)
    }
    fn open_rw(&mut self, path: &[u8]) -> Result<u32, u32> {
        self.open_mode(path, 2)
    }
    fn read(&mut self, file: u32, dst: *mut u8, n: u32) -> Result<u32, u32> {
        let f: extern "C" fn(u32, *mut u8, u32, *mut u32) -> u32 = unsafe { core::mem::transmute(slot(25)) };
        let mut got = 0;
        match f(file, dst, n, &mut got) {
            0 => Ok(got),
            e => Err(e),
        }
    }
    fn close(&mut self, file: u32) {
        let f: extern "C" fn(u32) -> u32 = unsafe { core::mem::transmute(slot(24)) };
        f(file);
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

fn le_image(at: u32, len: u32) {
    for i in 0..len.div_ceil(8) {
        let p = (at + 8 * i) as *mut u32;
        unsafe {
            let (lo, hi) = lanes::le_image_pair(read_volatile(p), read_volatile(p.add(1)));
            write_volatile(p, lo);
            write_volatile(p.add(1), hi);
        }
    }
}

/// Reads `name` from the device `argv0` names to `dst` and turns it into a little-endian image:
/// the layer reads memory as doubleword-invariant, so each doubleword's words trade places as
/// well as their bytes. Returns the length.
fn stage(fw: &mut Arcs32, argv0: &[u8], name: &[u8], phys: u32) -> u32 {
    let mut p = [0u8; 64];
    let n = arcs::sibling_path(argv0, name, &mut p);
    arcs::print(fw, b"devarc: reading ");
    arcs::print(fw, &p[..n - 1]);
    let at = 0xa000_0000 | BANK1_OLD | phys;
    let Some(len) = (unsafe { arcs::load(fw, &p[..n], at as *mut u8, CHUNK) }) else {
        arcs::print(fw, b" failed\r\n");
        loop {}
    };
    arcs::print(fw, b": ");
    arcs::print_hex(fw, len);
    arcs::print(fw, b" bytes\r\n");
    le_image(at, len);
    len
}

/// The environment seed: zero the page first, so the file's end is a NUL, then read `ntenv` into it.
#[cfg(not(feature = "ramdisk"))]
fn seed(fw: &mut Arcs32, argv0: &[u8]) {
    let at = 0xa000_0000 | BANK1_OLD | SEED_PHYS;
    unsafe { core::slice::from_raw_parts_mut(at as *mut u8, SEED_SIZE as usize) }.fill(0);
    let mut p = [0u8; 64];
    let n = arcs::sibling_path(argv0, b"ntenv", &mut p);
    match unsafe { arcs::load(fw, &p[..n], at as *mut u8, CHUNK) } {
        Some(len) if len < SEED_SIZE => {
            arcs::print(fw, b"devarc: environment seed ");
            arcs::print_hex(fw, len);
            arcs::print(fw, b" bytes\r\n");
            le_image(at, len);
        }
        _ => arcs::print(fw, b"devarc: no environment seed\r\n"),
    }
}

/// The Express board's files, when the volume-header disk has them: the area is zeroed, so an absent file reads as length 0,
/// and the descriptor page records each staged file's length.
#[cfg(not(feature = "ramdisk"))]
fn express(fw: &mut Arcs32, argv0: &[u8]) {
    let area = 0xa000_0000 | BANK1_OLD | EXPRESS_PHYS;
    unsafe { core::slice::from_raw_parts_mut(area as *mut u8, (EXPRESS_PAGES * 0x1000) as usize) }.fill(0);
    let mut lens = [0u32; 4];
    for (i, &(name, phys, size)) in EXPRESS_FILES.iter().enumerate() {
        let mut p = [0u8; 64];
        let n = arcs::sibling_path(argv0, name, &mut p);
        let at = 0xa000_0000 | BANK1_OLD | phys;
        let Some(len) = (unsafe { arcs::load(fw, &p[..n], at as *mut u8, CHUNK) }) else { continue };
        arcs::print(fw, &p[..n - 1]);
        if len > size {
            arcs::print(fw, b" is too big, ignored\r\n");
            continue;
        }
        arcs::print(fw, b": ");
        arcs::print_hex(fw, len);
        arcs::print(fw, b" bytes\r\n");
        le_image(at, len);
        lens[i] = len;
    }
    if lens != [0; 4] {
        let d = area as *mut u32;
        for (i, w) in express_block(lens).iter().enumerate() {
            unsafe { write_volatile(d.add(lanes::le_word_slot(i)), *w) };
        }
    }
}

/// argv[0] as bytes (empty with no arguments).
fn argv0(argc: u32, argv: *const *const u8) -> &'static [u8] {
    if argc == 0 || argv.is_null() {
        return b"\0";
    }
    let p = unsafe { *argv };
    let mut n = 0;
    while unsafe { *p.add(n) } != 0 {
        n += 1;
    }
    unsafe { core::slice::from_raw_parts(p, n + 1) }
}

#[unsafe(no_mangle)]
extern "C" fn stub_main(argc: u32, argv: *const *const u8) -> ! {
    let fw = &mut Arcs32;
    arcs::print(fw, b"\r\ndevarc indy stub: staging the layer\r\n");
    let argv0 = argv0(argc, argv);
    stage(fw, argv0, b"layer", LAYER_PHYS);
    #[cfg(feature = "ramdisk")]
    stage(fw, argv0, b"ramdisk", RAMDISK_PHYS);
    #[cfg(not(feature = "ramdisk"))]
    {
        seed(fw, argv0);
        express(fw, argv0);
    }

    // The block goes where bank 1 sits now, so the remap puts it at HANDOFF_PHYS. The hook reads
    // it little-endian, so each word goes to the slot that read lands on.
    let h = (0xa000_0000 | BANK1_OLD | HANDOFF_PHYS) as *mut u32;
    let hostid = arcs::env_number(fw, b"scsihostid\0");
    for (i, w) in handoff_block(hostid).iter().enumerate() {
        unsafe { write_volatile(h.add(lanes::le_word_slot(i)), *w) };
    }
    let flush: extern "C" fn() = unsafe { core::mem::transmute(slot(34)) };
    flush();
    arcs::print(fw, b"devarc: MEMCFG, then the PROM's flip to little-endian\r\n");
    // A big-endian CPU reaches the MC's registers at the odd word.
    unsafe {
        write_volatile((KSEG1 | lanes::mc_big_endian_word(0xc0)) as *mut u32, MEMCFG0);
        write_volatile((KSEG1 | lanes::mc_big_endian_word(0xc8)) as *mut u32, MEMCFG1);
    }
    let flip: extern "C" fn() = unsafe { core::mem::transmute(PROM_FLIP as usize) };
    flip();
    // The routine's WR_ST store is at the little-endian view of CPUCTRL0, a wrong-view access for
    // this big-endian CPU. If it returned, restart through the right view. No print here: the
    // remap has replaced the RAM the PROM's ARCS vector lives in.
    let ctrl = (KSEG1 | lanes::mc_big_endian_word(0)) as *mut u32;
    unsafe { write_volatile(ctrl, lanes::restart_little(read_volatile(ctrl))) };
    loop {}
}

#[panic_handler]
fn panic(_: &core::panic::PanicInfo) -> ! {
    loop {}
}
