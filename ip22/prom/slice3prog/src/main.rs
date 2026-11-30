//! Slice 3's test program: the stock PROM loads it from a volume header, it writes one line to the
//! console through the PROM's ARCS Write and spins. Own code; no SGI source.
#![feature(asm_experimental_arch)]
#![no_std]
#![no_main]

use core::arch::global_asm;
use core::ptr::read_volatile;

const SPB: u32 = 0x8000_1000;
const LINE: &[u8] = b"slice3: program running\r\n";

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
    "  j main",
    "  nop",
);

#[unsafe(no_mangle)]
extern "C" fn main() -> ! {
    // ARCS firmware vector (SPB + 0x20), slot 27 is Write(fd, buf, len, &count); fd 1 is the console.
    let f: extern "C" fn(u32, *const u8, u32, *mut u32) -> u32 = unsafe {
        let vec = read_volatile((SPB + 0x20) as *const u32);
        core::mem::transmute(read_volatile((vec + 4 * 27) as *const u32) as usize)
    };
    let mut n = 0;
    f(1, LINE.as_ptr(), LINE.len() as u32, &mut n);
    loop {}
}

#[panic_handler]
fn panic(_: &core::panic::PanicInfo) -> ! {
    loop {}
}
