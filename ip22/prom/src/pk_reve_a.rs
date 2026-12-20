//! Rev E work package a: the 18 functions of `pk_a.rs` that the IP22 5.3 Rev E image has too, at their Rev E offsets (ip22/prom/reve-map.txt).
//! Written by tools/reveport.py from the IP24 module and checked against the Rev E image by tools/promdiff/scenarios_ip22.py.

use core::arch::naked_asm;

use crate::hw::{rd8, rd32, wr32};

unsafe extern "C" {
    fn fn_0f080(status: u32) -> u32;
}

/// Returns zero.
#[unsafe(export_name = "rb_fn_0c320")]
#[unsafe(link_section = ".text.fn_0c320")]
#[inline(never)]
pub unsafe extern "C" fn zero() -> u32 {
    0
}

/// Returns its caller's return address (`ra` as the call arrived). SGI's instructions: a frameless move that Rust cannot say.
#[unsafe(export_name = "rb_fn_464b0")]
#[unsafe(link_section = ".text.fn_464b0")]
#[unsafe(naked)]
pub unsafe extern "C" fn caller_ra() -> u32 {
    naked_asm!(".set noreorder", "jr $ra", "move $v0, $ra")
}

/// Returns the stack pointer as the call arrived.
#[unsafe(export_name = "rb_fn_464b8")]
#[unsafe(link_section = ".text.fn_464b8")]
#[unsafe(naked)]
pub unsafe extern "C" fn stack_pointer() -> u32 {
    naked_asm!(".set noreorder", "jr $ra", "move $v0, $sp")
}

/// Does nothing.
#[unsafe(export_name = "rb_fn_50e40")]
#[unsafe(link_section = ".text.fn_50e40")]
#[inline(never)]
pub unsafe extern "C" fn nothing() {}

/// Returns coprocessor 0's Count register.
#[unsafe(export_name = "rb_fn_3a780")]
#[unsafe(link_section = ".text.fn_3a780")]
#[unsafe(naked)]
pub unsafe extern "C" fn read_count() -> u32 {
    naked_asm!(".set noreorder", "mfc0 $v0, $9", "jr $ra", "nop")
}

/// Returns coprocessor 0's Config register. SGI's instructions: the `nop` after `mfc0` is the CPU's hazard slot.
#[unsafe(export_name = "rb_fn_3a7a4")]
#[unsafe(link_section = ".text.fn_3a7a4")]
#[unsafe(naked)]
pub unsafe extern "C" fn read_config() -> u32 {
    naked_asm!(".set noreorder", "mfc0 $v0, $16", "nop", "jr $ra", "nop")
}

/// Returns coprocessor 0's PRId register.
#[unsafe(export_name = "rb_fn_46514")]
#[unsafe(link_section = ".text.fn_46514")]
#[unsafe(naked)]
pub unsafe extern "C" fn read_prid() -> u32 {
    naked_asm!(".set noreorder", "mfc0 $v0, $15", "nop", "jr $ra", "nop")
}

/// Writes Status and returns what it held. SGI's instructions: the hazard slots around `mtc0` are part of the routine.
#[unsafe(export_name = "rb_fn_464d0")]
#[unsafe(link_section = ".text.fn_464d0")]
#[unsafe(naked)]
pub unsafe extern "C" fn swap_status(_new: u32) -> u32 {
    naked_asm!(".set noreorder", "mfc0 $v0, $12", "nop", "mtc0 $a0, $12", "nop", "jr $ra", "nop")
}

/// Writes Status (in the delay slot, so the return runs under the new value) and returns what it held.
#[unsafe(export_name = "rb_fn_0f080")]
#[unsafe(link_section = ".text.fn_0f080")]
#[unsafe(naked)]
pub unsafe extern "C" fn swap_status_fast(_new: u32) -> u32 {
    naked_asm!(".set noreorder", "mfc0 $v0, $12", "jr $ra", "mtc0 $a0, $12")
}

/// Stores `value` at the uncached alias of physical address `addr`.
#[unsafe(export_name = "rb_fn_0f08c")]
#[unsafe(link_section = ".text.fn_0f08c")]
#[inline(never)]
pub unsafe extern "C" fn store_uncached(addr: u32, value: u32) {
    unsafe { wr32(addr | 0xa000_0000, value) }
}

/// Reads the memory controller's CPUCTRL0 and drops the value: the read after a write that makes the write land.
/// SGI's instructions: Rust's address build for the read is a word longer than the function.
#[unsafe(export_name = "rb_fn_0f070")]
#[unsafe(link_section = ".text.fn_0f070")]
#[unsafe(naked)]
pub unsafe extern "C" fn flush_mc() {
    naked_asm!(".set noreorder", ".set noat", "lui $at, 0xbfa0", "ori $at, $at, 4", "jr $ra", "lw $at, 0($at)")
}

/// Bits 4:1 of the register at `0xbfbd9858`.
#[unsafe(export_name = "rb_fn_0b6dc")]
#[unsafe(link_section = ".text.fn_0b6dc")]
#[inline(never)]
pub unsafe extern "C" fn pbus_field() -> u32 {
    unsafe { (rd32(0xbfbd_9858) & 0x1e) >> 1 }
}

/// Bit 0 of the register at `0xbfbd9858`.
#[unsafe(export_name = "rb_fn_0b6f4")]
#[unsafe(link_section = ".text.fn_0b6f4")]
#[inline(never)]
pub unsafe extern "C" fn pbus_bit() -> u32 {
    unsafe { rd32(0xbfbd_9858) & 1 }
}

/// The length of the NUL-terminated string at `s`.
#[unsafe(export_name = "rb_fn_4c460")]
#[unsafe(link_section = ".text.fn_4c460")]
#[inline(never)]
pub unsafe extern "C" fn strlen(s: u32) -> u32 {
    let mut n = 0;
    while unsafe { rd8(s + n) } != 0 {
        n += 1;
    }
    n
}

/// Copies the NUL-terminated string at `src` to `dst` and returns `dst`.
#[unsafe(export_name = "rb_fn_4c42c")]
#[unsafe(link_section = ".text.fn_4c42c")]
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

/// Initialises a list head: `[a + 0x300] = a + 0x80`, `[a + 0x304] = 0`, `[a] = 0`, in that order.
#[unsafe(export_name = "rb_fn_4b680")]
#[unsafe(link_section = ".text.fn_4b680")]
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
#[unsafe(export_name = "rb_fn_018d4")]
#[unsafe(link_section = ".text.fn_018d4")]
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

wrapper!("rb_fn_42320", ".text.fn_42320", call_swap_status_4001, "fn_0f080", "li $a0, 16385");

const _: unsafe extern "C" fn(u32) -> u32 = fn_0f080;
