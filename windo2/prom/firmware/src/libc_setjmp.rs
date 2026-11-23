//! SGI's setjmp and longjmp, kept instruction for instruction. The 13-word
//! buffer holds the return address, stack pointer, frame pointer, $16 to $23,
//! the frame pointer again and $25. The compiler does not know `setjmp`
//! returns twice, so callers must not rely on locals changed in between.

#[cfg(target_arch = "mips")]
use core::arch::global_asm;

/// Words in the jump buffer.
pub const JMP_BUF_WORDS: usize = 13;

#[cfg(target_arch = "mips")]
unsafe extern "C" {
    /// Saves the registers in `buf` and returns 0.
    #[link_name = "fw_setjmp"]
    pub safe fn setjmp(buf: *mut u32) -> i32;
    /// Returns to the matching `setjmp` with `val`, or 1 when `val` is 0.
    #[link_name = "fw_longjmp"]
    pub safe fn longjmp(buf: *const u32, val: i32) -> !;
}

#[cfg(target_arch = "mips")]
global_asm!(
    r#"
    .set noreorder
    .set noat
    .set mips3
    .section .text.libc_setjmp, "ax"
    .globl fw_setjmp
    .globl fw_longjmp
fw_setjmp:
        sw       $31,0($4)                 # 810464c0
        sw       $29,4($4)                 # 810464c4
        sw       $30,8($4)                 # 810464c8
        sw       $16,12($4)                # 810464cc
        sw       $17,16($4)                # 810464d0
        sw       $18,20($4)                # 810464d4
        sw       $19,24($4)                # 810464d8
        sw       $20,28($4)                # 810464dc
        sw       $21,32($4)                # 810464e0
        sw       $22,36($4)                # 810464e4
        sw       $23,40($4)                # 810464e8
        sw       $30,44($4)                # 810464ec
        sw       $25,48($4)                # 810464f0
        jr       $31                       # 810464f4
        move     $2,$0                     # 810464f8

fw_longjmp:
        lw       $31,0($4)                 # 810464fc
        lw       $30,8($4)                 # 81046500
        move     $2,$5                     # 81046504
        lw       $29,4($4)                 # 81046508
        lw       $16,12($4)                # 8104650c
        lw       $17,16($4)                # 81046510
        lw       $18,20($4)                # 81046514
        lw       $19,24($4)                # 81046518
        lw       $20,28($4)                # 8104651c
        lw       $21,32($4)                # 81046520
        lw       $22,36($4)                # 81046524
        lw       $23,40($4)                # 81046528
        lw       $30,44($4)                # 8104652c
        bnez     $2,lj_8104653c            # 81046530
        lw       $25,48($4)                # 81046534
        li       $2,1                      # 81046538
    lj_8104653c:
        jr       $31                       # 8104653c
        nop                                # 81046540

    "#
);
