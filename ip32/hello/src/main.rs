#![no_std]
#![no_main]
#![feature(asm_experimental_arch)]

use core::arch::{asm, global_asm};
use core::ptr::{read_volatile, write_volatile};

const CRIME_ID: u32 = 0xb400_0000; // physical 0x1400_0000
const MACE_RING_BASE: u32 = 0xbf31_0000; // bit 0 holds the ISA bus (and UARTs) in reset
// MACE UART: registers are 256 bytes apart, one byte each, on the last byte
// lane of a doubleword.
const UART_A: u32 = 0xbf39_0000 + if cfg!(target_endian = "big") { 7 } else { 0 };
const UART_LSR: u32 = UART_A + 5 * 0x100;
const RAM: u32 = 0xa000_0000; // physical 0, uncached
const RESULT: u32 = RAM + 0x3000;

// Status.BEV set, ERL clear: exceptions land in flash at 0xbfc00380.
global_asm!(
    ".section .text.reset,\"ax\"",
    ".globl _start",
    ".set noreorder",
    "_start:",
    "  mtc0 $zero, $13",
    "  lui $8, 0x0040",
    "  mtc0 $8, $12",
    "  lui $sp, 0xa040",
    "  j fw_main",
    "  nop",
    ".section .text.exc,\"ax\"",
    "  lui $sp, 0xa040",
    "  j fw_exception",
    "  nop",
);

// The assembler is told the ISA so the 64-bit forms assemble whatever
// -C target-cpu says; the o32 ABI keeps u64 in a register pair.
unsafe fn ld64(addr: u32) -> u64 {
    let (hi, lo): (u32, u32);
    unsafe {
        asm!(
            ".set push", ".set noat", ".set mips3",
            "ld {t}, 0({a})",
            "dsra32 {hi}, {t}, 0",
            "sll {lo}, {t}, 0",
            ".set pop",
            a = in(reg) addr, t = out(reg) _, hi = out(reg) hi, lo = out(reg) lo,
            options(nostack),
        );
    }
    (u64::from(hi) << 32) | u64::from(lo)
}

unsafe fn sd64(addr: u32, v: u64) {
    let (hi, lo) = ((v >> 32) as u32, v as u32);
    unsafe {
        asm!(
            ".set push", ".set noat", ".set mips3",
            "dsll32 {t}, {hi}, 0",
            "dsll32 {u}, {lo}, 0",
            "dsrl32 {u}, {u}, 0",
            "or {t}, {t}, {u}",
            "sd {t}, 0({a})",
            ".set pop",
            a = in(reg) addr, hi = in(reg) hi, lo = in(reg) lo,
            t = out(reg) _, u = out(reg) _,
            options(nostack),
        );
    }
}

fn mfc0_config() -> u32 {
    let v: u32;
    unsafe { asm!("mfc0 {0}, $16", out(reg) v, options(nomem, nostack)) };
    v
}

fn mfc0_cause_epc() -> (u32, u32) {
    let (c, e): (u32, u32);
    unsafe { asm!("mfc0 {0}, $13", "mfc0 {1}, $14", out(reg) c, out(reg) e, options(nomem, nostack)) };
    (c, e)
}

fn put_byte(b: u8) {
    unsafe {
        while read_volatile(UART_LSR as *const u8) & 0x20 == 0 {}
        write_volatile(UART_A as *mut u8, b);
    }
}

fn put_str(s: &str) {
    s.bytes().for_each(put_byte);
}

fn put_hex(v: u32) {
    for i in (0..8).rev() {
        put_byte(b"0123456789abcdef"[(v >> (i * 4)) as usize & 0xf]);
    }
}

#[unsafe(no_mangle)]
extern "C" fn fw_main() -> ! {
    unsafe { sd64(MACE_RING_BASE, 0) };
    let id = unsafe { ld64(CRIME_ID) };
    put_str("shoji hello CRIME=");
    put_hex((id >> 32) as u32);
    put_hex(id as u32);
    put_str("\r\n");
    unsafe {
        write_volatile(RESULT as *mut u32, mfc0_config());
        sd64(RESULT + 8, id);
    }
    loop {}
}

#[unsafe(no_mangle)]
extern "C" fn fw_exception() -> ! {
    let (cause, epc) = mfc0_cause_epc();
    put_str("shoji exception cause=");
    put_hex(cause);
    put_str(" epc=");
    put_hex(epc);
    put_str("\r\n");
    loop {}
}

#[panic_handler]
fn panic(_: &core::panic::PanicInfo) -> ! {
    loop {}
}
