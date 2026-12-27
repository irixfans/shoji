//! setjmp, longjmp and setfault of the Origin PROMs, the fault that returns from an armed buffer, and the IP27's
//! register dump. Rust cannot return twice or name its caller's registers.

use crate::Frame;
use core::arch::global_asm;

extern "C" {
    /// Saves ra, sp, fp and s0 to s7 in the 11 doublewords at `buf` and returns 0.
    #[link_name = "recomp_setjmp"]
    pub fn setjmp(buf: *mut core::ffi::c_void) -> i64;
    /// Returns again from the `setjmp` that filled `buf`, with `value`, or 1 when `value` is 0.
    #[link_name = "recomp_longjmp"]
    pub fn longjmp(buf: *mut core::ffi::c_void, value: i64) -> !;
    /// Stores the armed buffer at `old` unless it is null, arms `buf` in $f1, and `setjmp`s it unless it is null.
    #[link_name = "recomp_arm_fault_return"]
    pub fn arm_fault_return(buf: i64, old: *mut core::ffi::c_void) -> i64;
    /// Stores each general register but 0 and 4, which holds `buf`, in the doubleword at its number in `buf`.
    #[link_name = "recomp_save_gpr_context"]
    pub fn save_gpr_context(buf: i64);
}

global_asm!(
    ".pushsection .text.recomp_save_gpr_context, \"ax\", @progbits",
    ".set push",
    ".set noreorder",
    ".set noat",
    ".globl recomp_save_gpr_context",
    "recomp_save_gpr_context:",
    ".irp n,1,2,3,5,6,7,8,9,10,11,12,13,14,15,16,17,18,19,20,21,22,23,24,25,26,27,28,29,30,31",
    "sd $\\n, 8*\\n($4)",
    ".endr",
    "jr $31",
    "nop",
    ".set pop",
    ".popsection",
);

// arm_fault_return is in setjmp's section so that its branch reaches.
global_asm!(
    ".pushsection .text.recomp_setjmp, \"ax\", @progbits",
    ".set push",
    ".set noreorder",
    ".globl recomp_arm_fault_return",
    "recomp_arm_fault_return:",
    "beqz $5, 1f",
    "nop",
    "dmfc1 $12, $f1",
    "sd $12, 0($5)",
    "1:",
    "dmtc1 $4, $f1",
    "bnez $4, recomp_setjmp",
    "move $2, $0",
    "jr $31",
    "nop",
    ".globl recomp_setjmp",
    "recomp_setjmp:",
    "sd $31, 0($4)",
    "sd $29, 8($4)",
    "sd $30, 16($4)",
    ".irp n,16,17,18,19,20,21,22,23",
    "sd $\\n, 8*(\\n-13)($4)",
    ".endr",
    "jr $31",
    "move $2, $0",
    ".set pop",
    ".popsection",
    ".pushsection .text.recomp_longjmp, \"ax\", @progbits",
    ".set push",
    ".set noreorder",
    ".globl recomp_longjmp",
    "recomp_longjmp:",
    "ld $31, 0($4)",
    "ld $29, 8($4)",
    "ld $30, 16($4)",
    ".irp n,16,17,18,19,20,21,22,23",
    "ld $\\n, 8*(\\n-13)($4)",
    ".endr",
    "bnez $5, 1f",
    "move $2, $5",
    "li $2, 1",
    "1:",
    "jr $31",
    "nop",
    ".set pop",
    ".popsection",
);

/// Makes `frame` return 1 from the armed buffer's `setjmp`, if there is one. Breakpoints (our missing-routine traps
/// and the compiled checks) and cache errors stay reported.
pub unsafe fn return_from_fault(frame: &mut Frame) -> bool {
    let buf = crate::dmfc1::<1>() as *const usize;
    if buf.is_null() || frame.cause >> 2 & 31 == 9 || frame.status & 4 != 0 {
        return false;
    }
    let saved = |n| core::ptr::read_volatile(buf.add(n));
    for (n, register) in [31, 29, 30, 16, 17, 18, 19, 20, 21, 22, 23].into_iter().enumerate() {
        frame.regs[register] = saved(n);
    }
    frame.regs[2] = 1;
    frame.epc = saved(0);
    true
}
