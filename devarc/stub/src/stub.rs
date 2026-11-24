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

#[path = "common.rs"]
mod common;
use common::*;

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

fn arcs(slot: u32) -> usize {
    unsafe { read_volatile((read_volatile((SPB + 0x20) as *const u32) + 4 * slot) as *const u32) as usize }
}

fn write(s: &[u8]) {
    let f: extern "C" fn(u32, *const u8, u32, *mut u32) -> u32 = unsafe { core::mem::transmute(arcs(27)) };
    let mut n = 0;
    f(1, s.as_ptr(), s.len() as u32, &mut n);
}

fn hex(mut v: u32) {
    let mut b = [0u8; 8];
    for d in b.iter_mut().rev() {
        *d = b"0123456789abcdef"[(v & 15) as usize];
        v >>= 4;
    }
    write(&b);
}

/// Read the whole file at `path` (NUL-terminated) to `dst`; returns its length.
fn load(path: &[u8], dst: u32) -> Option<u32> {
    let open: extern "C" fn(*const u8, u32, *mut u32) -> u32 = unsafe { core::mem::transmute(arcs(23)) };
    let read: extern "C" fn(u32, *mut u8, u32, *mut u32) -> u32 = unsafe { core::mem::transmute(arcs(25)) };
    let close: extern "C" fn(u32) -> u32 = unsafe { core::mem::transmute(arcs(24)) };
    let mut id = 0;
    if open(path.as_ptr(), 0, &mut id) != 0 {
        return None;
    }
    let mut total = 0;
    let ok = loop {
        let mut n = 0;
        if read(id, (dst + total) as *mut u8, CHUNK, &mut n) != 0 {
            break false;
        }
        if n == 0 {
            break true;
        }
        total += n;
    };
    close(id);
    ok.then_some(total)
}

/// Flip every word's bytes: the PROM's DMA left a little-endian image in the
/// order a big-endian CPU reads it, and the layer reads memory as little-endian.
fn swap_words(at: u32, len: u32) {
    for i in 0..len.div_ceil(4) {
        let p = (at + 4 * i) as *mut u32;
        unsafe { write_volatile(p, read_volatile(p).swap_bytes()) };
    }
}

/// The device part of argv[0] ("dksc(0,1,8)") plus `name`, NUL-terminated.
fn path_of(argv0: *const u8, name: &[u8], buf: &mut [u8; 64]) -> usize {
    let mut n = 0;
    if !argv0.is_null() {
        let mut i = 0;
        let mut dev = 0;
        unsafe {
            while *argv0.add(i) != 0 && i < 48 {
                if *argv0.add(i) == b')' {
                    dev = i + 1;
                }
                i += 1;
            }
            for k in 0..dev {
                buf[k] = *argv0.add(k);
            }
        }
        n = dev;
    }
    buf[n..n + name.len()].copy_from_slice(name);
    buf[n + name.len()] = 0;
    n + name.len() + 1
}

fn stage(argv0: *const u8, name: &[u8], phys: u32) -> u32 {
    let mut p = [0u8; 64];
    let n = path_of(argv0, name, &mut p);
    write(b"devarc: reading ");
    write(&p[..n - 1]);
    let Some(len) = load(&p[..n], 0xa000_0000 | BANK1_OLD | phys) else {
        write(b" failed\r\n");
        loop {}
    };
    write(b": ");
    hex(len);
    write(b" bytes\r\n");
    swap_words(0xa000_0000 | BANK1_OLD | phys, len);
    len
}

/// The environment seed: zero the page first, so the file's end is a NUL, then read `ntenv` into it.
#[cfg(feature = "ntarc")]
fn seed(argv0: *const u8) {
    let at = 0xa000_0000 | BANK1_OLD | SEED_PHYS;
    for i in 0..SEED_SIZE / 4 {
        unsafe { write_volatile((at + 4 * i) as *mut u32, 0) };
    }
    let mut p = [0u8; 64];
    let n = path_of(argv0, b"ntenv", &mut p);
    match load(&p[..n], at) {
        Some(len) if len < SEED_SIZE => {
            write(b"devarc: environment seed ");
            hex(len);
            write(b" bytes\r\n");
            swap_words(at, len);
        }
        _ => write(b"devarc: no environment seed\r\n"),
    }
}

/// The PROM's `scsihostid` variable, a decimal number; 0 when unset.
fn scsihostid() -> u32 {
    let get: extern "C" fn(*const u8) -> *const u8 = unsafe { core::mem::transmute(arcs(30)) };
    let v = get(b"scsihostid\0".as_ptr());
    let mut n = 0;
    if !v.is_null() {
        let mut i = 0;
        while unsafe { *v.add(i) }.is_ascii_digit() {
            n = n * 10 + u32::from(unsafe { *v.add(i) } - b'0');
            i += 1;
        }
    }
    n
}

#[unsafe(no_mangle)]
extern "C" fn stub_main(argc: u32, argv: *const *const u8) -> ! {
    write(b"\r\ndevarc indy stub: staging the layer and a RAM disk\r\n");
    let argv0 = if argc > 0 { unsafe { *argv } } else { core::ptr::null() };
    stage(argv0, b"layer", LAYER_PHYS);
    #[cfg(not(feature = "ntarc"))]
    stage(argv0, b"ramdisk", RAMDISK_PHYS);
    #[cfg(feature = "ntarc")]
    seed(argv0);

    // The block goes where bank 1 sits now, so the remap puts it at HANDOFF_PHYS.
    let h = (0xa000_0000 | BANK1_OLD | HANDOFF_PHYS) as *mut u32;
    let block = [HANDOFF_MAGIC, LAYER_ENTRY, 0, 0, 0, LAYER_STACK, LAYER_STATUS, 0, scsihostid()];
    for (i, w) in block.iter().enumerate() {
        unsafe { write_volatile(h.add(i), *w) };
    }
    let flush: extern "C" fn() = unsafe { core::mem::transmute(arcs(34)) };
    flush();
    write(b"devarc: MEMCFG, then the PROM's flip to little-endian\r\n");
    // A big-endian CPU reaches the MC's registers at the odd word.
    unsafe {
        write_volatile((MC + 0xc4) as *mut u32, MEMCFG0);
        write_volatile((MC + 0xcc) as *mut u32, MEMCFG1);
    }
    let flip: extern "C" fn() = unsafe { core::mem::transmute(PROM_FLIP as usize) };
    flip();
    write(b"devarc: the flip returned\r\n");
    loop {}
}

#[panic_handler]
fn panic(_: &core::panic::PanicInfo) -> ! {
    loop {}
}
