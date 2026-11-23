//! The exception vectors: four stubs copied to the bottom of RAM that hand
//! each exception to the handler the system parameter block names. SGI's
//! stubs save one register and jump through the block's words so a loaded
//! program can take the handlers over by writing them.

use core::arch::global_asm;

use crate::cpu::cache_wb_inval;
use crate::regs::*;
use crate::hw::*;

unsafe extern "C" {
    static vector_utlb: u32;
    static vector_utlb_end: u32;
    static vector_xtlb: u32;
    static vector_xtlb_end: u32;
    static vector_cache_error: u32;
    static vector_cache_error_end: u32;
    static vector_general: u32;
    static vector_general_end: u32;
}

global_asm!(
    r#"
    .set noreorder
    .set noat
    .set mips3
    .section .rodata.vectors, "a"
    .globl vector_utlb, vector_utlb_end, vector_xtlb, vector_xtlb_end
    .globl vector_cache_error, vector_cache_error_end, vector_general, vector_general_end

    # Each stub saves $1, calls the handler the parameter block names and
    # returns from the exception.
    vector_general:
        lui     $26, %hi(exception_save)
        addiu   $26, $26, %lo(exception_save)
        sw      $1, 0($26)
        lui     $26, %hi({spb_ge})
        ori     $26, $26, %lo({spb_ge})
        lw      $26, 0($26)
        nop
        jalr    $27, $26
        nop
        eret
        nop
    vector_general_end:
    vector_utlb:
        lui     $26, %hi(exception_save)
        addiu   $26, $26, %lo(exception_save)
        sw      $1, 0($26)
        lui     $26, %hi({spb_utlb})
        ori     $26, $26, %lo({spb_utlb})
        lw      $26, 0($26)
        nop
        jalr    $27, $26
        nop
        eret
        nop
    vector_utlb_end:
    vector_xtlb:
        lui     $26, %hi(exception_save)
        addiu   $26, $26, %lo(exception_save)
        sw      $1, 0($26)
        lui     $26, %hi(exception_xtlb_miss)
        addiu   $26, $26, %lo(exception_xtlb_miss)
        jalr    $27, $26
        nop
        eret
        nop
    vector_xtlb_end:
    vector_cache_error:
        lui     $26, %hi(exception_save)
        addiu   $26, $26, %lo(exception_save)
        sw      $1, 0($26)
        lui     $26, %hi(exception_cache_error)
        lw      $26, %lo(exception_cache_error)($26)
        jalr    $27, $26
        nop
        eret
        nop
    vector_cache_error_end:
    "#,
    spb_ge = const SPB_GE_VECTOR,
    spb_utlb = const SPB_UTLB_VECTOR,
);

/// Where a stub leaves the register it borrows. It sits where SGI's does, because the stubs
/// carry its address and are compared as RAM contents.
#[unsafe(no_mangle)]
#[unsafe(link_section = ".exc_save")]
pub static exception_save: crate::rt::Global<[u32; 2]> = crate::rt::Global::new([0; 2]);

/// The handler for exceptions nothing has taken over: not rebuilt yet, so the
/// machine stops where it is visible.
#[unsafe(no_mangle)]
pub extern "C" fn exception_xtlb_miss() {
    crate::halt();
}

#[unsafe(no_mangle)]
pub extern "C" fn exception_cache_error() {
    crate::halt();
}

#[unsafe(no_mangle)]
pub extern "C" fn exception_general() {
    crate::halt();
}

#[unsafe(no_mangle)]
pub extern "C" fn exception_utlb() {
    crate::halt();
}

fn copy_stub(start: &'static u32, end: &'static u32, to: u32) {
    let mut src = start as *const u32;
    let end = end as *const u32;
    let mut dst = to;
    while src != end {
        w32(dst, unsafe { src.read() });
        src = unsafe { src.add(1) };
        dst += 4;
    }
}

/// Copy the stubs to the vectors, point the block's handler words at the
/// firmware's handlers and flush both from the data cache.
pub fn install() {
    unsafe {
        copy_stub(&vector_utlb, &vector_utlb_end, VECTOR_UTLB);
        copy_stub(&vector_xtlb, &vector_xtlb_end, VECTOR_XTLB);
        copy_stub(&vector_cache_error, &vector_cache_error_end, VECTOR_CACHE_ERROR);
        copy_stub(&vector_general, &vector_general_end, VECTOR_GENERAL);
    }
    cache_wb_inval(VECTOR_UTLB, VECTOR_FLUSH_LEN);
    w32(SPB_GE_VECTOR, exception_general as usize as u32);
    w32(SPB_UTLB_VECTOR, exception_utlb as usize as u32);
    cache_wb_inval(SPB_GE_VECTOR, SPB_VECTORS_LEN);
}
