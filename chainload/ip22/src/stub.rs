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

const MC: u32 = 0xbfa0_0000;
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

/// Reads `name` from the device `argv0` names to `dst` and flips every word's bytes: the PROM's
/// DMA left a little-endian image in the order a big-endian CPU reads it, and the layer reads
/// memory as little-endian. Returns the length.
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
    arcs::swap_words(unsafe { core::slice::from_raw_parts_mut(at as *mut u8, len as usize) });
    len
}

/// The environment seed: zero the page first, so the file's end is a NUL, then read `ntenv` into it.
#[cfg(feature = "ntarc")]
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
            arcs::swap_words(unsafe { core::slice::from_raw_parts_mut(at as *mut u8, len as usize) });
        }
        _ => arcs::print(fw, b"devarc: no environment seed\r\n"),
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
    arcs::print(fw, b"\r\ndevarc indy stub: staging the layer and a RAM disk\r\n");
    let argv0 = argv0(argc, argv);
    stage(fw, argv0, b"layer", LAYER_PHYS);
    #[cfg(not(feature = "ntarc"))]
    stage(fw, argv0, b"ramdisk", RAMDISK_PHYS);
    #[cfg(feature = "ntarc")]
    seed(fw, argv0);

    // The block goes where bank 1 sits now, so the remap puts it at HANDOFF_PHYS.
    let h = (0xa000_0000 | BANK1_OLD | HANDOFF_PHYS) as *mut u32;
    let hostid = arcs::env_number(fw, b"scsihostid\0");
    for (i, w) in handoff_block(hostid).iter().enumerate() {
        unsafe { write_volatile(h.add(i), *w) };
    }
    let flush: extern "C" fn() = unsafe { core::mem::transmute(slot(34)) };
    flush();
    arcs::print(fw, b"devarc: MEMCFG, then the PROM's flip to little-endian\r\n");
    // A big-endian CPU reaches the MC's registers at the odd word.
    unsafe {
        write_volatile((MC + 0xc4) as *mut u32, MEMCFG0);
        write_volatile((MC + 0xcc) as *mut u32, MEMCFG1);
    }
    let flip: extern "C" fn() = unsafe { core::mem::transmute(PROM_FLIP as usize) };
    flip();
    arcs::print(fw, b"devarc: the flip returned\r\n");
    loop {}
}

#[panic_handler]
fn panic(_: &core::panic::PanicInfo) -> ! {
    loop {}
}
