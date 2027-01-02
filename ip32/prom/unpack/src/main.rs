//! Stage two of the dual-order O2 firmware segment. post1 copies the segment's chunk to RAM and jumps to its thunk, which
//! reaches this build for the CPU's byte order. One SHJP v1 or LZMA1 stream holds the big-endian firmware image and, after
//! it, the little-endian image with its code words swapped. The big-endian build stops after the first image; the
//! little-endian build decodes both into scratch RAM, so the first is its dictionary, then swaps the code back and moves
//! its image home. A dot goes to UART A for every 64 KiB decoded so the decode is never silent for 100 ms.
#![no_std]
#![no_main]
#![no_builtins]
#![feature(asm_experimental_arch)]

use core::arch::{asm, global_asm};
use prom_unpack::{DecodeArgs, RC_OK, mips_asm::shjp_decode_mips};

const LE: bool = cfg!(target_endian = "little");
const STAGE: u32 = 0x8108_0000;
const DESC: u32 = STAGE + 0x60;
const MAGIC: u32 = u32::from_be_bytes(*b"DUAL");
const PROBS: u32 = STAGE + 0x4_0000;
const STACK_TOP: u32 = STAGE + 0x5_0000;
const SCRATCH: u32 = STAGE + 0x5_0000;
const LINE: u32 = 32;
// MACE UART A: registers 0x100 apart, at byte lane 7 for a big-endian CPU and 0 for a little-endian one.
const UART_A: u32 = 0xbf39_0000 + if LE { 0 } else { 7 };
const UART_LSR: u32 = 5 * 0x100;
// 1.8432 MHz / (16 * 9600).
const DIVISOR_9600: u8 = 12;
const DOT_EVERY: usize = 1 << 16;

#[panic_handler]
fn panic(_: &core::panic::PanicInfo) -> ! {
    loop {}
}

global_asm!(
    r#"
    .set noreorder
    .set noat
    .section .text.start, "ax"
    .globl _start
    _start:
        lui     $sp, {stack_hi}
        ori     $sp, $sp, {stack_lo}
        j       unpack_main
        nop
    "#,
    stack_hi = const STACK_TOP >> 16,
    stack_lo = const STACK_TOP & 0xffff,
);

// The firmware's UART set-up (console_serial.rs) less its scratch write: 8N1, FIFOs on, interrupts off, DTR/RTS.
#[inline(never)]
unsafe fn uart_init() {
    let put = |reg: u32, v: u8| unsafe { core::ptr::write_volatile((UART_A + reg * 0x100) as *mut u8, v) };
    put(3, 0x80);
    put(0, DIVISOR_9600);
    put(1, 0);
    put(3, 0x03);
    put(4, 0x03);
    put(2, 0x07);
}

unsafe extern "C" fn uart_tick(next_ptr: usize, pos: usize) {
    let next = next_ptr as *mut usize;
    unsafe {
        if pos >= *next {
            *next += DOT_EVERY;
            while core::ptr::read_volatile((UART_A + UART_LSR) as *const u8) & 0x20 == 0 {}
            core::ptr::write_volatile(UART_A as *mut u8, b'.');
        }
    }
}

unsafe fn word(a: u32) -> u32 {
    u32::from_be(unsafe { core::ptr::read(a as *const u32) })
}

// Write the data cache back and invalidate the instruction cache over [a, a + n).
unsafe fn flush(a: u32, n: u32) {
    let mut p = a & !(LINE - 1);
    while p < a + n {
        unsafe { asm!("cache 0x15, 0({p})", "cache 0x10, 0({p})", p = in(reg) p, options(nostack)) };
        p += LINE;
    }
    unsafe { asm!("sync", options(nostack)) };
}

/// Entered with the start reason and battery counter post1 gave the firmware, which the firmware gets in turn.
#[unsafe(no_mangle)]
unsafe extern "C" fn unpack_main(reason: u32, battery: u32) -> ! {
    unsafe {
        if word(DESC) != MAGIC {
            loop {}
        }
        uart_init();
        let (be_len, le_len, text_len, stream_off, entry) = (
            word(DESC + 4),
            word(DESC + 8),
            word(DESC + 12),
            word(DESC + 16),
            word(DESC + 20),
        );
        let out = if LE { SCRATCH } else { entry };
        let limit = if LE { be_len + le_len } else { be_len };
        let mut next_dot = DOT_EVERY;
        let args = DecodeArgs {
            in_ptr: (STAGE + stream_off) as usize,
            in_end: PROBS as usize,
            out_ptr: out as usize,
            limit: limit as usize,
            probs: PROBS as usize,
            preset: 0,
            ring_mask: usize::MAX,
            lane_xor: 0,
            tables_buf: 0,
            tick_fn: uart_tick as *const () as usize,
            tick_ctx: (&raw mut next_dot) as usize,
        };
        if shjp_decode_mips(&args) != RC_OK {
            loop {}
        }
        if LE {
            let (src, dst) = ((SCRATCH + be_len) as *const u32, entry as *mut u32);
            let total_words = (le_len / 4) as usize;
            let text_words = (text_len / 4).min(le_len / 4) as usize;
            let mut i = 0;
            while i < text_words {
                core::ptr::write(dst.add(i), core::ptr::read(src.add(i)).swap_bytes());
                i += 1;
            }
            while i < total_words {
                core::ptr::write(dst.add(i), core::ptr::read(src.add(i)));
                i += 1;
            }
        }
        flush(entry, if LE { le_len } else { be_len });
        asm!("jr {e}", "nop", e = in(reg) entry, in("$4") reason, in("$5") battery, options(noreturn));
    }
}
