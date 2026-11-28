//! Work package a: leaf routines and thin wrappers the first slice (reset to the first console line) runs.
//!
//! Coprocessor-0 and register accessors, the memory controller's bank-register halves, a word-fetch-and-add, two
//! string helpers, a character-class table lookup and wrappers that call one routine with SGI's frame. Specified in
//! docs/research/specs/spec-ip24prom-a.md.

use core::arch::naked_asm;

use crate::hw::{rd8, rd32, wr32};

unsafe extern "C" {
    fn fn_110b0(index: u32, count: u32, dst: u32);
    fn fn_1111c(index: u32, count: u32) -> u32;
    fn fn_115f0() -> u32;
    fn fn_11684(a0: u32, a1: u32) -> u32;
    fn fn_116e8() -> u32;
    fn fn_33f70(a: u32, b: u32, c: u32) -> u32;
    fn fn_0eaa0(status: u32) -> u32;
}

/// Returns zero.
#[unsafe(export_name = "rb_fn_0bcf8")]
#[unsafe(link_section = ".text.fn_0bcf8")]
#[inline(never)]
pub unsafe extern "C" fn zero() -> u32 {
    0
}

/// Returns its caller's return address (`ra` as the call arrived). SGI's instructions: a frameless move that Rust cannot say.
#[unsafe(export_name = "rb_fn_3e230")]
#[unsafe(link_section = ".text.fn_3e230")]
#[unsafe(naked)]
pub unsafe extern "C" fn caller_ra() -> u32 {
    naked_asm!(".set noreorder", "jr $ra", "move $v0, $ra")
}

/// Returns the stack pointer as the call arrived.
#[unsafe(export_name = "rb_fn_3e238")]
#[unsafe(link_section = ".text.fn_3e238")]
#[unsafe(naked)]
pub unsafe extern "C" fn stack_pointer() -> u32 {
    naked_asm!(".set noreorder", "jr $ra", "move $v0, $sp")
}

/// Does nothing.
#[unsafe(export_name = "rb_fn_48b20")]
#[unsafe(link_section = ".text.fn_48b20")]
#[inline(never)]
pub unsafe extern "C" fn nothing() {}

/// Returns the address of a constant in the PROM's data (cached alias, offset `0x4ca78`).
#[unsafe(export_name = "rb_fn_0bdec")]
#[unsafe(link_section = ".text.fn_0bdec")]
#[inline(never)]
pub unsafe extern "C" fn table_ca78() -> u32 {
    0x9fc4_ca78
}

/// Returns the address of a constant in the PROM's data (cached alias, offset `0x4ca80`).
#[unsafe(export_name = "rb_fn_0bdf8")]
#[unsafe(link_section = ".text.fn_0bdf8")]
#[inline(never)]
pub unsafe extern "C" fn table_ca80() -> u32 {
    0x9fc4_ca80
}

/// Returns coprocessor 0's Count register.
#[unsafe(export_name = "rb_fn_34a40")]
#[unsafe(link_section = ".text.fn_34a40")]
#[unsafe(naked)]
pub unsafe extern "C" fn read_count() -> u32 {
    naked_asm!(".set noreorder", "mfc0 $v0, $9", "jr $ra", "nop")
}

/// Returns coprocessor 0's Config register. SGI's instructions: the `nop` after `mfc0` is the CPU's hazard slot.
#[unsafe(export_name = "rb_fn_34a64")]
#[unsafe(link_section = ".text.fn_34a64")]
#[unsafe(naked)]
pub unsafe extern "C" fn read_config() -> u32 {
    naked_asm!(".set noreorder", "mfc0 $v0, $16", "nop", "jr $ra", "nop")
}

/// Returns coprocessor 0's PRId register.
#[unsafe(export_name = "rb_fn_3e294")]
#[unsafe(link_section = ".text.fn_3e294")]
#[unsafe(naked)]
pub unsafe extern "C" fn read_prid() -> u32 {
    naked_asm!(".set noreorder", "mfc0 $v0, $15", "nop", "jr $ra", "nop")
}

/// Writes Status and returns what it held. SGI's instructions: the hazard slots around `mtc0` are part of the routine.
#[unsafe(export_name = "rb_fn_3e250")]
#[unsafe(link_section = ".text.fn_3e250")]
#[unsafe(naked)]
pub unsafe extern "C" fn swap_status(_new: u32) -> u32 {
    naked_asm!(".set noreorder", "mfc0 $v0, $12", "nop", "mtc0 $a0, $12", "nop", "jr $ra", "nop")
}

/// Writes Status (in the delay slot, so the return runs under the new value) and returns what it held.
#[unsafe(export_name = "rb_fn_0eaa0")]
#[unsafe(link_section = ".text.fn_0eaa0")]
#[unsafe(naked)]
pub unsafe extern "C" fn swap_status_fast(_new: u32) -> u32 {
    naked_asm!(".set noreorder", "mfc0 $v0, $12", "jr $ra", "mtc0 $a0, $12")
}

/// Stores `value` at the uncached alias of physical address `addr`.
#[unsafe(export_name = "rb_fn_0eaac")]
#[unsafe(link_section = ".text.fn_0eaac")]
#[inline(never)]
pub unsafe extern "C" fn store_uncached(addr: u32, value: u32) {
    unsafe { wr32(addr | 0xa000_0000, value) }
}

/// Reads the memory controller's CPUCTRL0 and drops the value: the read after a write that makes the write land.
/// SGI's instructions: Rust's address build for the read is a word longer than the function.
#[unsafe(export_name = "rb_fn_0ea90")]
#[unsafe(link_section = ".text.fn_0ea90")]
#[unsafe(naked)]
pub unsafe extern "C" fn flush_mc() {
    naked_asm!(".set noreorder", ".set noat", "lui $at, 0xbfa0", "ori $at, $at, 4", "jr $ra", "lw $at, 0($at)")
}

/// Bits 4:1 of the register at `0xbfbd9858`.
#[unsafe(export_name = "rb_fn_0afcc")]
#[unsafe(link_section = ".text.fn_0afcc")]
#[inline(never)]
pub unsafe extern "C" fn pbus_field() -> u32 {
    unsafe { (rd32(0xbfbd_9858) & 0x1e) >> 1 }
}

/// Bit 0 of the register at `0xbfbd9858`.
#[unsafe(export_name = "rb_fn_0afe4")]
#[unsafe(link_section = ".text.fn_0afe4")]
#[inline(never)]
pub unsafe extern "C" fn pbus_bit() -> u32 {
    unsafe { rd32(0xbfbd_9858) & 1 }
}

/// Adds `n` to the word at `0xa8740008` and returns the old value.
#[unsafe(export_name = "rb_fn_0355c")]
#[unsafe(link_section = ".text.fn_0355c")]
#[inline(never)]
pub unsafe extern "C" fn fetch_add(n: u32) -> u32 {
    unsafe {
        let old = rd32(0xa874_0008);
        wr32(0xa874_0008, old.wrapping_add(n));
        old
    }
}

/// The length of the NUL-terminated string at `s`.
#[unsafe(export_name = "rb_fn_441d0")]
#[unsafe(link_section = ".text.fn_441d0")]
#[inline(never)]
pub unsafe extern "C" fn strlen(s: u32) -> u32 {
    let mut n = 0;
    while unsafe { rd8(s + n) } != 0 {
        n += 1;
    }
    n
}

/// Copies the NUL-terminated string at `src` to `dst` and returns `dst`.
#[unsafe(export_name = "rb_fn_4419c")]
#[unsafe(link_section = ".text.fn_4419c")]
#[inline(never)]
pub unsafe extern "C" fn strcpy(dst: u32, src: u32) -> u32 {
    let mut i = 0;
    loop {
        let c = unsafe { rd8(src + i) };
        unsafe { core::ptr::write_volatile((dst + i) as *mut u8, c) };
        if c == 0 {
            return dst;
        }
        i += 1;
    }
}

/// `c` mapped through the PROM's character table at `0x9fc7eef0`: the byte at `+0x102` when the entry's bit 0 is set, else `c`.
#[unsafe(export_name = "rb_fn_44770")]
#[unsafe(link_section = ".text.fn_44770")]
#[inline(never)]
pub unsafe extern "C" fn map_char(c: u32) -> u32 {
    let entry = 0x9fc7_eef0u32.wrapping_add(c);
    unsafe {
        if rd8(entry + 1) & 1 != 0 { rd8(entry + 0x102) as u32 } else { c }
    }
}

/// Initialises a list head: `[a + 0x300] = a + 0x80`, `[a + 0x304] = 0`, `[a] = 0`, in that order.
#[unsafe(export_name = "rb_fn_433f0")]
#[unsafe(link_section = ".text.fn_433f0")]
#[inline(never)]
pub unsafe extern "C" fn init_head(a: u32) {
    unsafe {
        wr32(a + 0x300, a + 0x80);
        wr32(a + 0x304, 0);
        wr32(a, 0);
    }
}

/// One half of a bank register: banks 0 and 1 are in `0xbfa000c4`, 2 and 3 in `0xbfa000cc`; an even bank is the high half.
/// SGI's instructions: the compiled select-and-shift is nine words longer than the function.
#[unsafe(export_name = "rb_fn_019d4")]
#[unsafe(link_section = ".text.fn_019d4")]
#[unsafe(naked)]
pub unsafe extern "C" fn bank_half(_bank: i32) -> u32 {
    naked_asm!(
        ".set noreorder",
        ".set noat",
        "lui $t0, 0xbfa0",
        "slti $at, $a0, 2",
        "bnez $at, 1f",
        "ori $t0, $t0, 0xc4",
        "addiu $t0, $t0, 8",
        "1:",
        "andi $t1, $a0, 1",
        "bnez $t1, 2f",
        "lw $v0, 0($t0)",
        "srl $v0, $v0, 16",
        "2:",
        "jr $ra",
        "andi $v0, $v0, 0xffff",
    )
}

/// Wrappers: call one routine in SGI's frame and return what it returns. Written as SGI's instructions because a
/// compiled tail call drops the saved return address and the stack store the trace records; SGI leaves the return's
/// delay slot empty and restores the stack pointer before it.
macro_rules! wrapper {
    ($export:literal, $section:literal, $name:ident, $target:literal, $setup:literal) => {
        #[unsafe(export_name = $export)]
        #[unsafe(link_section = $section)]
        #[unsafe(naked)]
        pub unsafe extern "C" fn $name() -> u32 {
            naked_asm!(
                ".set noreorder",
                "addiu $sp, $sp, -24",
                "sw $ra, 20($sp)",
                concat!("jal ", $target),
                $setup,
                "lw $ra, 20($sp)",
                "addiu $sp, $sp, 24",
                "jr $ra",
                "nop",
            )
        }
    };
}
wrapper!("rb_fn_028c4", ".text.fn_028c4", call_1111c, "fn_1111c", "nop");
wrapper!("rb_fn_028e4", ".text.fn_028e4", call_110b0, "fn_110b0", "nop");
wrapper!("rb_fn_02924", ".text.fn_02924", call_11684, "fn_11684", "nop");
wrapper!("rb_fn_02944", ".text.fn_02944", call_116e8, "fn_116e8", "nop");
wrapper!("rb_fn_029e4", ".text.fn_029e4", call_115f0, "fn_115f0", "nop");
wrapper!("rb_fn_3a0a0", ".text.fn_3a0a0", call_swap_status_4001, "fn_0eaa0", "li $a0, 16385");
wrapper!("rb_fn_3e3e0", ".text.fn_3e3e0", call_33f70_1, "fn_33f70", "li $a2, 1");

// Keep the extern declarations used so a missing symbol fails the link, not a later build.
const _: unsafe extern "C" fn(u32, u32, u32) = fn_110b0;
const _: unsafe extern "C" fn(u32, u32) -> u32 = fn_1111c;
const _: unsafe extern "C" fn() -> u32 = fn_115f0;
const _: unsafe extern "C" fn(u32, u32) -> u32 = fn_11684;
const _: unsafe extern "C" fn() -> u32 = fn_116e8;
const _: unsafe extern "C" fn(u32, u32, u32) -> u32 = fn_33f70;
const _: unsafe extern "C" fn(u32) -> u32 = fn_0eaa0;
