//! The O2 firmware's stack switches, jumps and stack pointer read. Rust cannot name the stack pointer, move it or
//! return twice.

use core::arch::{asm, global_asm};

// as each PROM's translated callers type `setjmp`'s buffer
#[cfg(feature = "ip24-reset")]
type JmpBuf = core::ffi::c_void;
#[cfg(not(feature = "ip24-reset"))]
type JmpBuf = u32;

extern "C" {
    /// Saves the caller's preserved registers at `buf` and returns 0: 11 words on the Indy, 13 on the O2.
    #[link_name = "recomp_setjmp"]
    pub fn setjmp(buf: *mut JmpBuf) -> i32;
    /// Returns again from the `setjmp` that filled the buffer at `buf`, with `value`, or 1 when `value` is 0.
    #[link_name = "recomp_longjmp"]
    pub fn longjmp(buf: *mut core::ffi::c_void, value: i32) -> !;
    /// Calls `function(x, y, z, function)` with the stack 32 bytes under `top`, or under the current one when `top`
    /// is 0, and returns what it returns.
    #[link_name = "recomp_call_on_stack"]
    pub fn call_on_stack(x: i32, y: i32, z: i32, function: i32, top: u32) -> i32;
    /// The caller's stack pointer.
    #[link_name = "recomp_read_sp"]
    pub fn read_sp() -> u32;
}

// assembled outside any Rust function, so that no prologue or inlining changes what it reads
global_asm!(
    ".pushsection .text.recomp_read_sp, \"ax\", @progbits",
    ".set push",
    ".set noreorder",
    ".globl recomp_read_sp",
    "recomp_read_sp:",
    "jr $31",
    "move $2, $29",
    ".set pop",
    ".popsection",
);

// Buffer words: ra, sp, fp, s0 to s7; the O2's adds fp again and t9.
global_asm!(
    ".pushsection .text.recomp_setjmp, \"ax\", @progbits",
    ".set push",
    ".set noreorder",
    ".globl recomp_setjmp",
    "recomp_setjmp:",
    "sw $31, 0($4)",
    "sw $29, 4($4)",
    "sw $30, 8($4)",
    ".irp n,16,17,18,19,20,21,22,23",
    "sw $\\n, 4*(\\n-13)($4)",
    ".endr",
    #[cfg(not(feature = "ip24-reset"))]
    "sw $30, 44($4)",
    #[cfg(not(feature = "ip24-reset"))]
    "sw $25, 48($4)",
    "jr $31",
    "move $2, $0",
    ".set pop",
    ".popsection",
    ".pushsection .text.recomp_longjmp, \"ax\", @progbits",
    ".set push",
    ".set noreorder",
    ".globl recomp_longjmp",
    "recomp_longjmp:",
    "lw $31, 0($4)",
    "lw $29, 4($4)",
    "lw $30, 8($4)",
    ".irp n,16,17,18,19,20,21,22,23",
    "lw $\\n, 4*(\\n-13)($4)",
    ".endr",
    #[cfg(not(feature = "ip24-reset"))]
    "lw $30, 44($4)",
    #[cfg(not(feature = "ip24-reset"))]
    "lw $25, 48($4)",
    "bnez $5, 1f",
    "move $2, $5",
    "li $2, 1",
    "1:",
    "jr $31",
    "nop",
    ".set pop",
    ".popsection",
);

// The function is the fourth argument and stays in its register; `top` is on the caller's stack.
global_asm!(
    ".pushsection .text.recomp_call_on_stack, \"ax\", @progbits",
    ".set push",
    ".set noreorder",
    ".globl recomp_call_on_stack",
    "recomp_call_on_stack:",
    "addiu $29, $29, -32",
    "sw $31, 28($29)",
    "sw $16, 24($29)",
    "lw $8, 48($29)",
    "move $16, $29",
    "bnez $8, 1f",
    "move $25, $7",
    "move $8, $29",
    "1:",
    "addiu $8, $8, -32",
    "jalr $25",
    "move $29, $8",
    "move $29, $16",
    "lw $16, 24($29)",
    "lw $31, 28($29)",
    "jr $31",
    "addiu $29, $29, 32",
    ".set pop",
    ".popsection",
);

/// Makes `top` the stack and calls `run(first, second)` for ever.
#[inline(always)]
pub unsafe fn run_on_stack(top: u32, run: unsafe extern "C" fn(i32, i32), first: i32, second: i32) -> ! {
    asm!(
        ".set push",
        ".set noreorder",
        "move $29, $8",
        "1:",
        "move $4, $16",
        "move $25, $18",
        "jalr $25",
        "move $5, $17",
        "b 1b",
        "nop",
        ".set pop",
        in("$8") top,
        in("$16") first,
        in("$17") second,
        in("$18") run,
        options(noreturn),
    )
}

/// The 32 floating-point registers, then control registers 30 and 31. Status.CU1 must be set.
pub unsafe fn save_fp(to: *mut u32, control: *mut u32) {
    asm!(
        ".set push",
        ".set hardfloat",
        ".irp n,0,1,2,3,4,5,6,7,8,9,10,11,12,13,14,15,16,17,18,19,20,21,22,23,24,25,26,27,28,29,30,31",
        "swc1 $f\\n, 4*\\n($4)",
        ".endr",
        "cfc1 $8, $30",
        "sw $8, 0($5)",
        "cfc1 $8, $31",
        "sw $8, 4($5)",
        ".set pop",
        in("$4") to,
        in("$5") control,
        out("$8") _,
        options(nostack),
    );
}

/// Loads what `save_fp` stored. Status.CU1 must be set.
pub unsafe fn restore_fp(from: *const u32, control: *const u32) {
    asm!(
        ".set push",
        ".set hardfloat",
        ".irp n,0,1,2,3,4,5,6,7,8,9,10,11,12,13,14,15,16,17,18,19,20,21,22,23,24,25,26,27,28,29,30,31",
        "lwc1 $f\\n, 4*\\n($4)",
        ".endr",
        "lw $8, 0($5)",
        "ctc1 $8, $30",
        "lw $8, 4($5)",
        "ctc1 $8, $31",
        ".set pop",
        in("$4") from,
        in("$5") control,
        out("$8") _,
        options(nostack),
    );
}
