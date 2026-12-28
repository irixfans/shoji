//! The code a RAM program carries after its data, copied to where it is linked, above `.bss`, before anything calls it.

use core::arch::global_asm;

/// Leaves in `$12` how far we run from our linked address; takes `$13`-`$15`, `$24` and `$31`, which hold no argument.
macro_rules! copy_spill {
    () => {
        concat!(
            "bal 3f\n nop\n 3:\n",
            "dla $12, 3b\n dsubu $12, $31, $12\n",
            "dla $13, recomp_spill_load\n daddu $13, $13, $12\n",
            "dla $14, recomp_spill_start\n daddu $14, $14, $12\n",
            "dla $15, recomp_spill_end\n daddu $15, $15, $12\n",
            // the linker starts the spill with a non-zero word; zero means a second entry, after .bss clearing took the source
            "lw $24, 0($13)\n beqz $24, 5f\n nop\n",
            "4:\n sltu $24, $14, $15\n beqz $24, 5f\n nop\n",
            "lw $24, 0($13)\n sw $24, 0($14)\n",
            // out of the data cache, and no stale instructions
            "cache 0x15, 0($14)\n cache 0x10, 0($14)\n",
            "daddiu $13, $13, 4\n b 4b\n daddiu $14, $14, 4\n",
            "5:\n sync",
        )
    };
}
#[cfg(feature = "monitor-entry")]
pub(crate) use copy_spill;

// the entry of a RAM program that has none written by hand: every argument register and $31 reach SGI's routine as they came
global_asm!(
    ".pushsection .text.spill_entry, \"ax\", @progbits",
    ".set push",
    ".set noreorder",
    ".globl recomp_spill_entry",
    // weak: an image that never reaches this entry need not define them
    ".weak recomp_spill_load\n .weak recomp_spill_start\n .weak recomp_spill_end\n .weak recomp_spill_then",
    "recomp_spill_entry:",
    "move $25, $31",
    copy_spill!(),
    "move $31, $25",
    // where we run, not where we are linked: a program may be entered before its own mapping exists
    "dla $25, recomp_spill_then",
    "daddu $25, $25, $12",
    "jr $25",
    "nop",
    ".set pop",
    ".popsection",
);
