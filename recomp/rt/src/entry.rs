//! The exception entry, `exception_entry`: saves the machine into one [`Frame`], calls the generated crate's
//! `recomp_exception(&mut Frame)` on its own stack and returns with `eret`. One level only: a fault inside the handler loses the frame.

use core::arch::global_asm;

/// What an exception interrupted. `regs` is indexed by register number; the kernel registers 26 and 27 are not saved.
#[repr(C)]
pub struct Frame {
    pub regs: [usize; 32],
    pub hi: usize,
    pub lo: usize,
    pub epc: usize,
    pub status: usize,
    pub cause: usize,
    pub bad_vaddr: usize,
    /// Non-zero when the handler wants the registers back and a jump here instead of `eret` (a debugger's hook).
    pub resume: usize,
}

/// Where the vectors jump to.
pub fn exception_entry_address() -> usize {
    extern "C" {
        fn exception_entry();
    }
    exception_entry as *const () as usize
}

const STACK: usize = 8192;

#[repr(C, align(16))]
struct Stack([u8; STACK]);

// the CPU PROMs link these into the cache-as-RAM, since their .bss is in the flash window
#[cfg_attr(target_pointer_width = "64", link_section = ".bss.exception")]
static mut FRAME: Frame = Frame { regs: [0; 32], hi: 0, lo: 0, epc: 0, status: 0, cause: 0, bad_vaddr: 0, resume: 0 };
#[cfg_attr(target_pointer_width = "64", link_section = ".bss.exception")]
static mut EXCEPTION_STACK: Stack = Stack([0; STACK]);

// `address` must use only the register it loads: the other registers are still the interrupted code's.
macro_rules! entry {
    ($load:literal, $store:literal, $cp0_from:literal, $cp0_to:literal, $word:literal, $address:literal) => {
        global_asm!(
            ".macro address reg, sym",
            $address,
            ".endm",
            ".pushsection .text.exception_entry, \"ax\", @progbits",
            ".set push",
            ".set noat",
            ".set noreorder",
            ".globl exception_entry",
            "exception_entry:",
            "address $k0, {frame}",
            ".irp n,1,2,3,4,5,6,7,8,9,10,11,12,13,14,15,16,17,18,19,20,21,22,23,24,25,28,29,30,31",
            concat!($store, " $\\n, \\n*", $word, "($k0)"),
            ".endr",
            "mfhi $k1",
            concat!($store, " $k1, 32*", $word, "($k0)"),
            "mflo $k1",
            concat!($store, " $k1, 33*", $word, "($k0)"),
            concat!($cp0_from, " $k1, $14"),
            concat!($store, " $k1, 34*", $word, "($k0)"),
            "mfc0 $k1, $12",
            concat!($store, " $k1, 35*", $word, "($k0)"),
            "mfc0 $k1, $13",
            concat!($store, " $k1, 36*", $word, "($k0)"),
            concat!($cp0_from, " $k1, $8"),
            concat!($store, " $k1, 37*", $word, "($k0)"),
            concat!($store, " $0, 38*", $word, "($k0)"),
            "address $sp, {stack}+{top}",
            "jal recomp_exception",
            "move $a0, $k0",
            "address $k0, {frame}",
            concat!($load, " $k1, 32*", $word, "($k0)"),
            "mthi $k1",
            concat!($load, " $k1, 33*", $word, "($k0)"),
            "mtlo $k1",
            // CP0 first: the register loads that follow space these writes from the eret
            concat!($load, " $k1, 34*", $word, "($k0)"),
            concat!($cp0_to, " $k1, $14"),
            concat!($load, " $k1, 35*", $word, "($k0)"),
            "mtc0 $k1, $12",
            ".irp n,1,2,3,4,5,6,7,8,9,10,11,12,13,14,15,16,17,18,19,20,21,22,23,24,25,28,29,30,31",
            concat!($load, " $\\n, \\n*", $word, "($k0)"),
            ".endr",
            concat!($load, " $k1, 38*", $word, "($k0)"),
            "bnez $k1, 1f",
            "nop",
            "eret",
            "1:",
            "jr $k1",
            "nop",
            ".set pop",
            ".popsection",
            ".purgem address",
            frame = sym FRAME,
            stack = sym EXCEPTION_STACK,
            top = const STACK - 32,
        );
    };
}

#[cfg(target_pointer_width = "32")]
entry!("lw", "sw", "mfc0", "mtc0", "4", "lui \\reg, %hi(\\sym)\n addiu \\reg, \\reg, %lo(\\sym)");

#[cfg(target_pointer_width = "64")]
entry!(
    "ld", "sd", "dmfc0", "dmtc0", "8",
    "lui \\reg, %highest(\\sym)\n daddiu \\reg, \\reg, %higher(\\sym)\n dsll \\reg, \\reg, 16\n daddiu \\reg, \\reg, %hi(\\sym)\n dsll \\reg, \\reg, 16\n daddiu \\reg, \\reg, %lo(\\sym)"
);
