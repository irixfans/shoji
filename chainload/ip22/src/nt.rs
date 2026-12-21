//! The program `OSLoader=nt` names: SGI's PROM autoboots it from the volume header as it autoboots `sash`, and it flips the CPU
//! to little-endian through the PROM's own routine. The one-image flash's little-endian half starts at the restart
//! (`ip22/prom`); nothing here stages anything.
#![feature(asm_experimental_arch)]
#![no_std]
#![no_main]

use core::arch::global_asm;
use core::ptr::{read_volatile, write_volatile};

use chainload::arcs;
use chainload::ip22::PROM_FLIP;
#[path = "../../../crates/ip22hw/src/lanes.rs"]
#[allow(dead_code)]
mod lanes;
mod prom;
use prom::{Arcs32, KSEG1};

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
    "  j nt_main",
    "  nop",
);

#[unsafe(no_mangle)]
extern "C" fn nt_main() -> ! {
    arcs::print(&mut Arcs32, b"os_type is \"nt\" and this machine started in IRIX mode.\r\nSwitching to Windows NT mode and restarting...\r\n");
    let flip: extern "C" fn() = unsafe { core::mem::transmute(PROM_FLIP as usize) };
    flip();
    // The routine's WR_ST store is at the little-endian view of CPUCTRL0, which a big-endian CPU reaches at the odd word: if it returned, restart through that.
    let ctrl = (KSEG1 | lanes::mc_big_endian_word(0)) as *mut u32;
    unsafe { write_volatile(ctrl, lanes::restart_little(read_volatile(ctrl))) };
    loop {}
}
