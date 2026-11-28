//! Stage two of the dual-order O2 firmware segment. post1 copies the segment's chunk to RAM and jumps to its thunk, which
//! reaches this build for the CPU's byte order. One LZMA stream holds the big-endian firmware image and, after it, the
//! little-endian image with its code words swapped. The big-endian build stops after the first image; the little-endian
//! build decodes both into scratch RAM, so the first is its dictionary, then swaps the code back and moves its image home.
//! A dot goes to UART A for every 64 KiB decoded, so the decode is never silent for 100 ms. post1 leaves the port in loopback, so
//! stage two sets it up first, at 9600 baud (dbaud's default).
#![no_std]
#![no_main]
#![no_builtins]
#![feature(asm_experimental_arch)]

#[path = "../../../../ip27/prom/unpack/src/lzma.rs"]
mod lzma;

use core::arch::{asm, global_asm};

const LE: bool = cfg!(target_endian = "little");
const STAGE: u32 = 0x8108_0000;
const DESC: u32 = STAGE + 0x60;
const MAGIC: u32 = u32::from_be_bytes(*b"DUAL");
const PROBS: u32 = STAGE + 0x4_0000;
const STACK_TOP: u32 = STAGE + 0x5_0000;
const SCRATCH: u32 = STAGE + 0x5_0000;
const LINE: u32 = 32;
/// MACE UART A: registers 0x100 apart, at byte lane 7 for a big-endian CPU and 0 for a little-endian one.
const UART_A: u32 = 0xbf39_0000 + if LE { 0 } else { 7 };
const UART_LSR: u32 = 5 * 0x100;
/// 1.8432 MHz / (16 * 9600).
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

struct Ram(*const u8, usize);

/// The firmware's set-up of the port (console_serial.rs `serial_hw_init`) less its scratch write: 8N1, FIFOs on, interrupts off, DTR and RTS.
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

/// One dot on UART A, waiting for the transmitter.
#[inline(always)]
unsafe fn dot() {
    unsafe {
        while core::ptr::read_volatile((UART_A + UART_LSR) as *const u8) & 0x20 == 0 {}
        core::ptr::write_volatile(UART_A as *mut u8, b'.');
    }
}

impl lzma::Input for Ram {
    #[inline(always)]
    unsafe fn byte(&mut self) -> u32 {
        unsafe {
            let b = *self.0 as u32;
            self.0 = self.0.add(1);
            b
        }
    }

    #[inline(always)]
    unsafe fn tick(&mut self, pos: usize) {
        if pos >= self.1 {
            self.1 += DOT_EVERY;
            unsafe { dot() };
        }
    }
}

unsafe fn word(a: u32) -> u32 {
    u32::from_be(unsafe { core::ptr::read(a as *const u32) })
}

/// Writes the data cache back and drops the instruction cache over `[a, a + n)`: the firmware runs from there next.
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
        let (be_len, le_len, text_len, stream_off, entry) = (word(DESC + 4), word(DESC + 8), word(DESC + 12), word(DESC + 16), word(DESC + 20));
        let out = if LE { SCRATCH } else { entry };
        let limit = if LE { be_len + le_len } else { be_len };
        if !lzma::decode::<_, 1, 2, 2>(Ram((STAGE + stream_off) as *const u8, DOT_EVERY), out as *mut u8, limit as usize, PROBS as *mut u16) {
            loop {}
        }
        if LE {
            let (src, dst) = ((SCRATCH + be_len) as *mut u32, entry as *mut u32);
            let mut i = 0;
            while i < le_len / 4 {
                let w = core::ptr::read(src.add(i as usize));
                core::ptr::write(dst.add(i as usize), if i < text_len / 4 { w.swap_bytes() } else { w });
                i += 1;
            }
        }
        flush(entry, be_len);
        asm!("jr {e}", "nop", e = in(reg) entry, in("$4") reason, in("$5") battery, options(noreturn));
    }
}
