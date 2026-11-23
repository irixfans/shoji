//! CPU access the compiler cannot express: 64-bit loads and stores (o32 keeps
//! u64 in a register pair), coprocessor 0, and entry into a loaded program.
use core::arch::{asm, global_asm};
use core::cell::UnsafeCell;

/// A zero-initialised mutable static; the firmware is single-threaded.
pub struct Global<T>(UnsafeCell<T>);
unsafe impl<T> Sync for Global<T> {}
impl<T> Global<T> {
    pub const fn new(v: T) -> Self {
        Self(UnsafeCell::new(v))
    }
    pub fn get(&self) -> *mut T {
        self.0.get()
    }
    /// The single-threaded firmware's access to its own state.
    pub fn m(&'static self) -> &'static mut T {
        unsafe { &mut *self.0.get() }
    }
}

pub const fn kseg1(phys: u32) -> u32 {
    0xa000_0000 | phys
}

pub unsafe fn ld64(addr: u32) -> u64 {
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

pub unsafe fn sd64(addr: u32, v: u64) {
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

pub fn prid() -> u32 {
    let v: u32;
    unsafe { asm!(".set push", ".set noat", "mfc0 {0}, $15", ".set pop", out(reg) v, options(nomem, nostack)) };
    v
}

pub fn count() -> u32 {
    let v: u32;
    unsafe { asm!(".set push", ".set noat", "mfc0 {0}, $9", ".set pop", out(reg) v, options(nomem, nostack)) };
    v
}

/// Write Compare half a Count wrap away, which also clears a pending IP7.
pub fn park_compare() {
    let v = count() ^ 0x8000_0000;
    unsafe { asm!(".set push", ".set noat", "mtc0 {0}, $11", ".set pop", in(reg) v, options(nomem, nostack)) };
}

pub fn cause_epc() -> (u32, u32) {
    let (c, e): (u32, u32);
    unsafe { asm!(".set push", ".set noat", "mfc0 {0}, $13", "mfc0 {1}, $14", ".set pop", out(reg) c, out(reg) e, options(nomem, nostack)) };
    (c, e)
}

pub fn sync() {
    unsafe { asm!("sync", options(nostack)) };
}

// ARC Invoke: call `entry(argc, argv, envp)` on a new stack, and come back if
// it returns, with its return value. a0 entry, a1 stack, a2 argc, a3 argv,
// envp is the fifth argument on the caller's stack.
global_asm!(
    ".text",
    ".set push",
    ".set noreorder",
    ".set noat",
    ".globl arc_invoke",
    "arc_invoke:",
    "  lw $8, 16($29)",
    "  addiu $29, $29, -48",
    "  sw $31, 44($29)",
    "  sw $30, 40($29)",
    "  sw $16, 36($29)",
    "  sw $17, 32($29)",
    "  sw $18, 28($29)",
    "  sw $19, 24($29)",
    "  sw $20, 20($29)",
    "  sw $21, 16($29)",
    "  sw $22, 12($29)",
    "  sw $23, 8($29)",
    "  move $16, $29",
    "  move $25, $4",
    "  addiu $29, $5, -16",
    "  move $4, $6",
    "  move $5, $7",
    "  move $6, $8",
    "  jalr $25",
    "  move $7, $5",
    "  move $29, $16",
    "  lw $23, 8($29)",
    "  lw $22, 12($29)",
    "  lw $21, 16($29)",
    "  lw $20, 20($29)",
    "  lw $19, 24($29)",
    "  lw $18, 28($29)",
    "  lw $17, 32($29)",
    "  lw $16, 36($29)",
    "  lw $30, 40($29)",
    "  lw $31, 44($29)",
    "  jr $31",
    "  addiu $29, $29, 48",
    ".set pop",
);

unsafe extern "C" {
    fn arc_invoke(entry: u32, stack: u32, argc: u32, argv: u32, envp: u32) -> u32;
}

pub unsafe fn invoke(entry: u32, stack: u32, argc: u32, argv: u32, envp: u32) -> u32 {
    unsafe { arc_invoke(entry, stack, argc, argv, envp) }
}
