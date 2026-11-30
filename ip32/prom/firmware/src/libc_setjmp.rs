//! setjmp and longjmp with SGI's buffer layout. The 13-word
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

// Written from the buffer layout above. Assembly because the call returns twice and the
// registers it keeps are the machine's, not the compiler's; the stores go in word order.
#[cfg(target_arch = "mips")]
global_asm!(
    r#"
    .set noreorder
    .set noat
    .section .text.libc_setjmp, "ax"
    .globl fw_setjmp
    .globl fw_longjmp
fw_setjmp:
    sw      $31, 0($4)
    sw      $29, 4($4)
    sw      $30, 8($4)
    sw      $16, 12($4)
    sw      $17, 16($4)
    sw      $18, 20($4)
    sw      $19, 24($4)
    sw      $20, 28($4)
    sw      $21, 32($4)
    sw      $22, 36($4)
    sw      $23, 40($4)
    sw      $30, 44($4)
    sw      $25, 48($4)
    jr      $31
    move    $2, $0

fw_longjmp:
    lw      $31, 0($4)
    lw      $30, 8($4)
    move    $2, $5
    lw      $29, 4($4)
    lw      $16, 12($4)
    lw      $17, 16($4)
    lw      $18, 20($4)
    lw      $19, 24($4)
    lw      $20, 28($4)
    lw      $21, 32($4)
    lw      $22, 36($4)
    lw      $23, 40($4)
    lw      $30, 44($4)
    bnez    $2, 1f
    lw      $25, 48($4)
    li      $2, 1
1:  jr      $31
    nop
    "#
);
