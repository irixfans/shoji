//! reset subsystem. Offsets of every function: subsystems.tsv.

#![allow(dead_code, unused_unsafe)]

use crate::names;
use core::arch::{asm, naked_asm};
use core::mem::MaybeUninit;
use crate::hw::{rd32, rd64};
use core::ptr::read_volatile;

/// `$r` = Hub address `win` + `off`.
macro_rules! hub {
    ($r:literal, $win:ident, $off:ident) => {
        concat!(
            "lui ", $r, ",0x9200\n dsll ", $r, ",", $r, ",16\n ori ", $r, ",", $r, ",", win!($win), "\n dsll ", $r,
            ",", $r, ",16\n ori ", $r, ",", $r, ",", off!($off), "\n"
        )
    };
}

/// Store `$val` in this processor's progress word (PI_RT_COMPARE_A or _B); k0 and k1 clobbered.
macro_rules! progress {
    ($val:literal) => {
        concat!(
            hub_base!("$k0", PI), "ld $k1,", off!(PI_CPU_NUM), "($k0)\n dsll $k1,$k1,3\n",
            hub!("$k0", PI, PI_RT_COMPARE_A), "daddu $k0,$k0,$k1\n ori $k1,$zero,", $val, "\n sd $k1,0($k0)\n"
        )
    };
}

/// Store `$val` in this processor's indicator: MD_LED0/1 on an Origin 2000, the 0x80/0xa0 pair on
/// an Origin 200. k0 and k1 clobbered.
macro_rules! led {
    ($val:literal) => {
        concat!(
            machine_type_addr!("$k1"), "lw $k1,0($k1)\n", hub!("$k0", PI, PI_CPU_NUM),
            "bnez $k1,8f\n nop\n ld $k1,0($k0)\n", hub!("$k0", MD_USER, MD_LED0), "b 9f\n dsll $k1,$k1,3\n",
            "8: ld $k1,0($k0)\n", hub!("$k0", MD_USER, MD_ORIGIN200_LED_A), "dsll $k1,$k1,5\n",
            "9: daddu $k0,$k0,$k1\n ori $k1,$zero,", $val, "\n sd $k1,0($k0)\n"
        )
    };
}

/// As `led!`, with the value taken from `$s0`; the `9:` label sits on the address sum, where SGI's loops return.
macro_rules! led_s0 {
    () => {
        concat!(
            machine_type_addr!("$k1"), "lw $k1,0($k1)\n", hub!("$k0", PI, PI_CPU_NUM),
            "bnez $k1,8f\n nop\n ld $k1,0($k0)\n", hub!("$k0", MD_USER, MD_LED0), "b 9f\n dsll $k1,$k1,3\n",
            "8: ld $k1,0($k0)\n", hub!("$k0", MD_USER, MD_ORIGIN200_LED_A), "dsll $k1,$k1,5\n",
            "9: daddu $k0,$k0,$k1\n or $k1,$zero,$s0\n sd $k1,0($k0)\n"
        )
    };
}

/// As `led_s0!`, with the value taken from `$a0`.
macro_rules! led_a0 {
    () => {
        concat!(
            machine_type_addr!("$k1"), "lw $k1,0($k1)\n", hub!("$k0", PI, PI_CPU_NUM),
            "bnez $k1,8f\n nop\n ld $k1,0($k0)\n", hub!("$k0", MD_USER, MD_LED0), "b 9f\n dsll $k1,$k1,3\n",
            "8: ld $k1,0($k0)\n", hub!("$k0", MD_USER, MD_ORIGIN200_LED_A), "dsll $k1,$k1,5\n",
            "9: daddu $k0,$k0,$k1\n or $k1,$zero,$a0\n sd $k1,0($k0)\n"
        )
    };
}

/// Report error `$code` of kind `$kind` with the flash text at 0x7_0000 + `$text`, then disable the CPU.
macro_rules! report_and_disable {
    ($kind:literal, $code:literal, $text:literal) => {
        concat!(
            "li $4,", $kind, "\n li $5,", $code, "\n", mapped!("$6", "0x1fc7", $text),
            "jal k1_fn_05340\n nop\n jal k1_fn_38fe0\n nop\n"
        )
    };
}

/// Map the boot flash and clear the FP scratch registers before an NMI report.
macro_rules! map_and_clear {
    () => {
        "jal k1_fn_05914\n nop\n jal k1_fn_01a58\n nop\n"
    };
}

/// `$r` = 0xc000_0000_1fc0_0000 + (`$hi` << 16 | `$lo`): flash text or a table in the mapped window.
macro_rules! mapped {
    ($r:literal, $hi:literal, $lo:literal) => {
        concat!(
            "lui ", $r, ",0xc000\n daddiu ", $r, ",", $r, ",0\n dsll ", $r, ",", $r, ",16\n daddiu ", $r, ",", $r, ",",
            $hi, "\n dsll ", $r, ",", $r, ",16\n daddiu ", $r, ",", $r, ",", $lo, "\n"
        )
    };
}

// Hub registers are `0x9200_0000_<window>_<offset>`: an uncached XKPHYS address on the local node,
// built with SGI's lui/dsll/ori/dsll/ori sequence.
macro_rules! win {
    (PI) => { "0x100" }; // processor interface, Hub offset 0x000000
    (MD_USER) => { "0x122" }; // memory/directory user registers, Hub offset 0x220000
    (II) => { "0x140" }; // I/O interface, Hub offset 0x400000
    (NI) => { "0x160" }; // network interface, Hub offset 0x600000
}

macro_rules! off {
    (PI_CPU_NUM) => { "0x20" };
    (PI_RT_COMPARE_A) => { "0x108" }; // PI_RT_COMPARE_B follows; the PROM keeps a progress word here
    (MD_LED0) => { "0x50" }; // MD_LED1 at +8
    (MD_ORIGIN200_LED_A) => { "0x80" }; // second indicator at +0x20
    (IIO_ILCSR) => { "0x128" };
    (NI_SCRATCH_REG1) => { "0x108" };
}

/// `$r` = the Hub window base; the offset goes in the load or store that follows.
macro_rules! hub_base {
    ($r:literal, $win:ident) => {
        concat!(
            "lui ", $r, ",0x9200\n dsll ", $r, ",", $r, ",16\n ori ", $r, ",", $r, ",", win!($win), "\n dsll ", $r,
            ",", $r, ",16\n"
        )
    };
}

/// `$r` = uncached physical 0x1000_0090, the machine-type word SGI tests to tell an Origin 200
/// (non-zero) from an Origin 2000.
macro_rules! machine_type_addr {
    ($r:literal) => {
        concat!(
            "lui ", $r, ",0x9000\n dsll ", $r, ",", $r, ",16\n ori ", $r, ",", $r, ",0x1000\n dsll ", $r, ",", $r,
            ",16\n ori ", $r, ",", $r, ",0x90\n"
        )
    };
}



// Entry 0 of the vector table: the reset vector sends the processor to the reset code.
#[unsafe(export_name = "rb_fn_00000")]
#[unsafe(link_section = ".text.k1.fn_00000")]
#[unsafe(naked)]
pub unsafe extern "C" fn reset_vector() -> ! {
    naked_asm!(".set noreorder", "j k1_fn_00800", "nop", ".set reorder")
}

// The general exception vector (BEV set): the exception code lives inside fn_0230c, which has no
// function entry of its own at 0x296c.
#[unsafe(export_name = "rb_fn_00380")]
#[unsafe(link_section = ".text.k1.fn_00380")]
#[unsafe(naked)]
pub unsafe extern "C" fn general_exception_vector() -> ! {
    naked_asm!(".set noreorder", "j k1_fn_0296c", "nop", ".set reorder")
}

/// 1 when the CPU is little-endian, and how the boot flash reaches it (0 bytes, 1 words, 2 word pairs): the reset code adapts its
/// flash and Hub accesses with these.
const LE_NO: usize = cfg!(target_endian = "little") as usize;
const LANE_NO: usize = match crate::hw::FLASH_LANE {
    crate::hw::Lane::Bytes => 0,
    crate::hw::Lane::Words => 1,
    crate::hw::Lane::WordPairs => 2,
};

// The reset code. Constants first (addresses as the 16-bit pieces the code builds them from), then the
// macros that stand for SGI's repeated sequences, then the code in flash order.
#[unsafe(export_name = "rb_fn_00800")]
#[unsafe(link_section = ".text.k1.fn_00800")]
#[unsafe(naked)]
pub unsafe extern "C" fn reset_entry() -> ! {
    naked_asm!(
        ".set noreorder",
        ".set noat",
        ".equ LE, {le}",
        ".equ LANE, {lane}",
        // Bits 63:48 of an xkphys address: uncached into the node's own I/O space and into its boot flash;
        // cached memory. Bits 31:16 pick the block inside the window.
        ".equ XK_IO, 0x9200",
        ".equ XK_FLASH, 0x9000",
        ".equ XK_RAM, 0xa800",
        ".equ HUB_PI, 0x0100",         // processor interface, at the own-node Hub window base 0x0100_0000
        ".equ HUB_MD, 0x0121",         // memory/directory block (MD_PERF_CNT0 at +0x10)
        ".equ HUB_IO22, 0x0122",       // I2C controller and LED registers (offset 0x22_0000)
        ".equ HUB_NI, 0x0160",         // network interface (offset 0x60_0000)
        ".equ FLASH_BASE, 0x1000",     // physical 0x1000_0000
        ".equ PI_CPU_NUM, 0x20",
        ".equ PI_CALIAS_SIZE, 0x28",
        ".equ PI_PROGRESS_A, 0x108",   // PI_RT_COMPARE_A; slice B's is +8
        ".equ PI_ERR_STACK_ADDR_A, 0x418",
        ".equ PI_ERR_STACK_ADDR_B, 0x420",
        ".equ NI_PORT_RESET, 0x8",
        ".equ NI_SCRATCH_REG0, 0x100",
        ".equ MD_PERF_CNT0, 0x10",
        ".equ FLASH_MACHINE_TYPE, 0x90",
        ".equ LED_TYPE0, 0x50",        // MD_LED0; slice B's is +8
        ".equ LED_TYPE1, 0x80",        // slice B's is +0x20
        // Targets inside fn_0230c that have no function entry of their own.
        ".equ SOFT_RESET_ENTRY, k1_fn_02334",
        ".equ NMI_IN_PROM_ENTRY, k1_fn_02420",
        ".equ NMI_ELSEWHERE_ENTRY, k1_fn_02510",
        // ADDR: a 64-bit address from three 16-bit pieces (63:48, 31:16, 15:0). ADDR_HI leaves the low
        // piece to the load or store that uses it.
        ".macro ADDR reg, hi, mid, lo",
        "lui \\reg, \\hi",
        "dsll \\reg, \\reg, 16",
        "ori \\reg, \\reg, \\mid",
        "dsll \\reg, \\reg, 16",
        "ori \\reg, \\reg, \\lo",
        ".endm",
        ".macro ADDR_HI reg, hi, mid",
        "lui \\reg, \\hi",
        "dsll \\reg, \\reg, 16",
        "ori \\reg, \\reg, \\mid",
        "dsll \\reg, \\reg, 16",
        ".endm",
        // A little-endian CPU sees a 64-bit Hub register byte-reversed, so a value below 256 (every code and slot number
        // here) sits in its top byte: SLOT scales a loaded one, BYTE_VAL builds one to store. FLASH_ADDR/FLASH_LW read the
        // flash word SGI means at `off` through kseg1 and the flash lane; a test against zero needs only the address.
        ".macro SLOT reg, shift",
        ".if LE",
        "dsrl \\reg, \\reg, 56 - \\shift",
        ".else",
        "dsll \\reg, \\reg, \\shift",
        ".endif",
        ".endm",
        ".macro BYTE_VAL reg, val, op=ori",
        ".if LE",
        "ori \\reg, $zero, \\val",
        ".else",
        "\\op \\reg, $zero, \\val",
        ".endif",
        ".if LE",
        "dsll32 \\reg, \\reg, 24",
        ".endif",
        ".endm",
        ".macro SWAP32 dst, src, tmp",
        "srl \\dst, \\src, 24",
        "sll \\tmp, \\src, 24",
        "or \\dst, \\dst, \\tmp",
        "srl \\tmp, \\src, 8",
        "andi \\tmp, \\tmp, 0xff00",
        "or \\dst, \\dst, \\tmp",
        "andi \\tmp, \\src, 0xff00",
        "sll \\tmp, \\tmp, 8",
        "or \\dst, \\dst, \\tmp",
        "dsll32 \\dst, \\dst, 0",
        "dsrl32 \\dst, \\dst, 0",
        ".endm",
        ".macro FLASH_ADDR reg, off",
        ".if LE",
        ".if LANE == 2",
        "lui \\reg, 0xbfc0",
        "ori \\reg, \\reg, ((\\off) ^ 4)",
        ".else",
        "lui \\reg, 0xbfc0",
        "ori \\reg, \\reg, \\off",
        ".endif",
        ".else",
        "ADDR \\reg, XK_FLASH, FLASH_BASE, \\off",
        ".endif",
        ".endm",
        ".macro MODE_WORD_ADDR reg",
        ".if LE",
        "FLASH_ADDR \\reg, 0x64",
        ".else",
        "ADDR \\reg, XK_FLASH, FLASH_BASE, 0x60",
        "daddiu \\reg, \\reg, 4",
        ".endif",
        ".endm",
        // The monitor entries these reach are rewritten for a little-endian CPU, so the link may put them past a branch's reach.
        ".macro BEQ_FAR a, b, target",
        ".if LE",
        "bne \\a, \\b, .Lfar\\@",
        "nop",
        "j \\target",
        "nop",
        ".Lfar\\@:",
        ".else",
        "beq \\a, \\b, \\target",
        "nop",
        ".endif",
        ".endm",
        ".macro BNEZ_FAR a, target",
        ".if LE",
        "beqz \\a, .Lfar\\@",
        "nop",
        "j \\target",
        "nop",
        ".Lfar\\@:",
        ".else",
        "bnez \\a, \\target",
        "nop",
        ".endif",
        ".endm",
        ".macro B_FAR target",
        ".if LE",
        "j \\target",
        ".else",
        "b \\target",
        ".endif",
        "nop",
        ".endm",
        ".macro FLASH_LW reg, areg",
        "lw \\reg, 0(\\areg)",
        ".if LE && LANE == 0",
        "srl $at, \\reg, 24",
        "sll \\areg, \\reg, 24",
        "or $at, $at, \\areg",
        "srl \\areg, \\reg, 8",
        "andi \\areg, \\areg, 0xff00",
        "or $at, $at, \\areg",
        "andi \\areg, \\reg, 0xff00",
        "sll \\areg, \\areg, 8",
        "or \\reg, $at, \\areg",
        "dsll32 \\reg, \\reg, 0",
        "dsra32 \\reg, \\reg, 0",
        ".endif",
        ".endm",
        // PROGRESS: store a code in this slice's real-time compare register (A at +0x108, B at +0x110).
        ".macro PROGRESS code",
        "ADDR_HI $k0, XK_IO, HUB_PI",
        "ld $k1, PI_CPU_NUM($k0)",
        "SLOT $k1, 3",
        "ADDR $k0, XK_IO, HUB_PI, PI_PROGRESS_A",
        "daddu $k0, $k0, $k1",
        "BYTE_VAL $k1, \\code",
        "sd $k1, 0($k0)",
        ".endm",
        // LED: store a code in this slice's indicator. The machine-type word in flash picks the register
        // pair: type 0 uses 8-byte-spaced registers at +0x50, any other type 32-byte-spaced ones at +0x80.
        ".macro LED code",
        "FLASH_ADDR $k1, FLASH_MACHINE_TYPE",
        "lw $k1, 0($k1)",
        "ADDR $k0, XK_IO, HUB_PI, PI_CPU_NUM",
        "bnez $k1, 1f",
        "nop",
        "ld $k1, 0($k0)",
        "ADDR $k0, XK_IO, HUB_IO22, LED_TYPE0",
        "b 2f",
        "SLOT $k1, 3",
        "1:",
        "ld $k1, 0($k0)",
        "ADDR $k0, XK_IO, HUB_IO22, LED_TYPE1",
        "SLOT $k1, 5",
        "2:",
        "daddu $k0, $k0, $k1",
        "BYTE_VAL $k1, \\code",
        "sd $k1, 0($k0)",
        ".endm",
        // CHECKPOINT: progress store then indicator store, as SGI's code does at each step. The little-endian build
        // calls shared copies (the code in $at, $ra clobbered), which the NMI path never uses: it keeps its registers.
        ".macro CHECKPOINT code",
        ".if LE",
        "jal .Lprogress_sub",
        "ori $at, $zero, \\code",
        "jal .Lled_sub",
        "ori $at, $zero, \\code",
        ".else",
        "PROGRESS \\code",
        "LED \\code",
        ".endif",
        ".endm",
        // SPIN_UNLESS_ZERO: k1 = 128, counted down to zero unless \reg is zero (the load is in the delay slot).
        ".macro SPIN_UNLESS_ZERO reg",
        "beqz \\reg, 1f",
        "addiu $k1, $zero, 128",
        "2:",
        "bnez $k1, 2b",
        "addi $k1, $k1, -1",
        "1:",
        ".endm",
        // PAUSE_ALL: every slice spins. PAUSE_B / PAUSE_A: only slice B (slice number nonzero) / slice A spins.
        ".macro PAUSE_ALL",
        "addiu $k0, $zero, 1",
        "SPIN_UNLESS_ZERO $k0",
        ".endm",
        ".macro PAUSE_B",
        "ADDR $k0, XK_IO, HUB_PI, PI_CPU_NUM",
        "ld $k0, 0($k0)",
        "SPIN_UNLESS_ZERO $k0",
        ".endm",
        ".macro PAUSE_A",
        "ADDR $k0, XK_IO, HUB_PI, PI_CPU_NUM",
        "ld $k0, 0($k0)",
        ".if LE",
        "dsrl $k0, $k0, 56",
        ".endif",
        "xori $k0, $k0, 1",
        "SPIN_UNLESS_ZERO $k0",
        ".endm",
        // SETTLE: the long wait between indicator steps (27746 passes).
        ".macro SETTLE",
        "addiu $k0, $zero, 27746",
        "1:",
        "bnez $k0, 1b",
        "addi $k0, $k0, -1",
        ".endm",
        // STOP: SGI's processor-stop routine; it does not return.
        ".macro STOP",
        "jal k1_fn_38fe0",
        "nop",
        ".endm",
        // I2C_INIT: the PCF8584 at Hub+0x22_0000, S1 (+8) and S0 (+0) written in its datasheet's order.
        ".macro I2C_INIT",
        "ADDR_HI $k0, XK_IO, HUB_IO22",
        "BYTE_VAL $k1, 128, addiu",
        "sd $k1, 8($k0)",
        "BYTE_VAL $k1, 127, addiu",
        "sd $k1, 0($k0)",
        "BYTE_VAL $k1, 160, addiu",
        "sd $k1, 8($k0)",
        "BYTE_VAL $k1, 28, addiu",
        "sd $k1, 0($k0)",
        "BYTE_VAL $k1, 192, addiu",
        "sd $k1, 8($k0)",
        ".endm",
        // ---- 0x800: entry. Park Status in LLAddr, set FR|CU1|BEV|KX, note progress 0x5e.
        "addiu $k0, $zero, 0",
        "addiu $k1, $zero, 0",
        "mfc0 $k0, $12",
        "lui $k1, 0x2440",
        "ori $k1, $k1, 0x80",
        "mtc0 $k1, $12",
        "mtc0 $k0, $17",
        "PROGRESS 0x5e",
        // Status.SR (bit 20) and Status.NMI (bit 19) both set: an NMI. Otherwise 0xc20.
        "mfc0 $k0, $17",
        "lui $k1, 0x18",
        "and $k0, $k0, $k1",
        "bne $k0, $k1, .Lnot_nmi",
        "nop",
        // ---- 0x868: NMI. Clear MD_PERF_CNT0, pause, bring the I2C controller up, step the indicator through
        // five patterns, then route on where ErrorEPC points.
        "ADDR $k0, XK_IO, HUB_MD, MD_PERF_CNT0",
        "sd $zero, 0($k0)",
        "PAUSE_ALL",
        "PAUSE_B",
        "I2C_INIT",
        "PAUSE_A",
        "PAUSE_ALL",
        "LED 0x3f",
        "SETTLE",
        "LED 0xcf",
        "SETTLE",
        "LED 0xf3",
        "SETTLE",
        "LED 0xfc",
        "SETTLE",
        "LED 0x31",
        // ErrorEPC inside a 2 MB window of the PROM (reset alias, mapped window, third window): 0x2420.
        "dmfc0 $k0, $30",
        "lui $k1, 0xffe0",
        "and $k0, $k0, $k1",
        "lui $k1, 0xbfc0",
        "BEQ_FAR $k0, $k1, NMI_IN_PROM_ENTRY",
        "ADDR_HI $k1, 0xc000, 0x1fc0",
        "BEQ_FAR $k0, $k1, NMI_IN_PROM_ENTRY",
        "ADDR_HI $k1, 0xc000, 0x11c0",
        "BEQ_FAR $k0, $k1, NMI_IN_PROM_ENTRY",
        "B_FAR NMI_ELSEWHERE_ENTRY",
        // ---- 0xc20: Status.SR alone is a soft reset (0x2334); neither bit is power-on or cold reset.
        ".Lnot_nmi:",
        "lui $k1, 0x10",
        "and $k0, $k0, $k1",
        "BNEZ_FAR $k0, SOFT_RESET_ENTRY",
        // ---- 0xc30: cold start. Progress 0x5f, then the mode-word check: flash word at 0x64 into Config.
        "PROGRESS 0x5f",
        "MODE_WORD_ADDR $k0",
        "FLASH_LW $k1, $k0",
        "mtc0 $k1, $16",
        "andi $k1, $k1, 0xffff",
        "mfc0 $k0, $16",
        "andi $k0, $k0, 0xffff",
        "bne $k0, $k1, .Lmode_mismatch",
        "nop",
        // Bits 24:16 of the word, read afresh, against the same bits of Config.
        "MODE_WORD_ADDR $k0",
        "FLASH_LW $k1, $k0",
        "srl $k1, $k1, 16",
        "andi $k1, $k1, 0x1ff",
        "mfc0 $k0, $16",
        "srl $k0, $k0, 16",
        "andi $k0, $k0, 0x1ff",
        "beq $k0, $k1, .Lmode_ok",
        "nop",
        ".Lmode_mismatch:",
        "CHECKPOINT 0xb4",
        "STOP",
        // ---- 0xd90: the mode agrees. Pause, bring up the I2C controller, pause again.
        ".Lmode_ok:",
        "PAUSE_ALL",
        "PAUSE_B",
        "I2C_INIT",
        "PAUSE_A",
        "PAUSE_ALL",
        "PROGRESS 0x60",
        // NI scratch register 0 := all ones. Then look for the restart marker "Rst0" in slice B's
        // error-stack address register. Absent: store it, write NI_PORT_RESET 0x81 (the Hub restarts the
        // processor, which then finds the marker) and stop if still running.
        "ADDR $v0, XK_IO, HUB_NI, NI_SCRATCH_REG0",
        "addiu $v1, $zero, -1",
        "sd $v1, 0($v0)",
        "ADDR $v0, XK_IO, HUB_PI, PI_ERR_STACK_ADDR_B",
        "ld $a0, 0($v0)",
        "lui $a1, 0x5273",
        "ori $a1, $a1, 0x7430",
        // A little-endian CPU holds the marker byte-reversed: 0x3074_7352 in the high word.
        ".if LE",
        "lui $a1, 0x3074",
        "ori $a1, $a1, 0x7352",
        "dsll32 $a1, $a1, 0",
        ".endif",
        "beq $a0, $a1, .Lrestarted",
        "nop",
        "sd $a1, 0($v0)",
        "sync",
        "ADDR $v0, XK_IO, HUB_NI, NI_PORT_RESET",
        "BYTE_VAL $v1, 129, addiu",
        "sd $v1, 0($v0)",
        "CHECKPOINT 0xa6",
        "STOP",
        // ---- 0xfa0: after the restart. CPU set-up, then the checkpoint chain into the main routine.
        ".Lrestarted:",
        "jal k1_fn_01cd8",
        "nop",
        "dmtc1 $zero, $f0",
        "dmfc0 $k0, $30",
        "dmtc1 $k0, $f31",
        "CHECKPOINT 0x5d",
        "jal k1_fn_0230c",
        "nop",
        "CHECKPOINT 0x3",
        "jal k1_fn_05914",
        "nop",
        // PI_CALIAS_SIZE := 1.
        "ADDR_HI $v0, XK_IO, HUB_PI",
        "BYTE_VAL $v1, 1, addiu",
        "sd $v1, PI_CALIAS_SIZE($v0)",
        "CHECKPOINT 0x35",
        "jal k1_fn_5ac50",
        "nop",
        "CHECKPOINT 0x36",
        // A kernel restart leaves 0x0ead in bits 27:16 and bit 8 set in PI_ERR_STACK_ADDR_A: skip the
        // routines of codes 4 and 5.
        "ADDR $v0, XK_IO, HUB_PI, PI_ERR_STACK_ADDR_A",
        "ld $v0, 0($v0)",
        "nop",
        // Little-endian: reverse the doubleword (a0, a1, a2 are free until set below).
        ".if LE",
        "dsrl32 $a0, $v0, 0",
        "SWAP32 $a1, $v0, $a2",
        "SWAP32 $v0, $a0, $a2",
        "dsll32 $a1, $a1, 0",
        "or $v0, $v0, $a1",
        ".endif",
        "lui $a0, 0xfff",
        "and $a0, $a0, $v0",
        "lui $a1, 0xead",
        "bne $a0, $a1, .Lcode_4",
        "nop",
        "andi $v0, $v0, 0x100",
        "bnez $v0, .Lcode_a",
        "nop",
        ".Lcode_4:",
        "CHECKPOINT 0x4",
        "jal k1_fn_030d4",
        "nop",
        "beqz $v0, .Lcode_5",
        "nop",
        "CHECKPOINT 0x83",
        "STOP",
        ".Lcode_5:",
        "CHECKPOINT 0x5",
        "jal k1_fn_032b0",
        "nop",
        "beqz $v0, .Lcode_a",
        "nop",
        "CHECKPOINT 0x84",
        "STOP",
        ".Lcode_a:",
        "CHECKPOINT 0xa",
        "jal k1_fn_03470",
        "nop",
        "CHECKPOINT 0xb",
        "jal k1_fn_034ec",
        "nop",
        "CHECKPOINT 0xc",
        "jal k1_fn_0356c",
        "nop",
        // Code 0x2a: tag 32 KB of cache lines at 0x100000 for the data-cache stack, mark bit 1 of $f0, and
        // put the stack pointer at 0x104000.
        "CHECKPOINT 0x2a",
        "ADDR_HI $a0, XK_RAM, 0x0010",
        "lui $a1, 0x10",
        "ori $a2, $zero, 0x8000",
        "jal k1_fn_03b10",
        "nop",
        "dmfc1 $v0, $f0",
        "ori $v0, $v0, 2",
        "dmtc1 $v0, $f0",
        "ADDR $sp, XK_RAM, 0x0010, 0x4000",
        "CHECKPOINT 0x2b",
        "jal k1_fn_58c3c",
        "nop",
        // The main routine returned: show 0x97 and stop.
        ".if LE",
        "jal .Lled_sub",
        "ori $at, $zero, 0x97",
        ".else",
        "LED 0x97",
        ".endif",
        "STOP",
        // The shared copies of PROGRESS and LED for the little-endian build; the value comes in $at.
        ".if LE",
        ".Lprogress_sub:",
        "ADDR_HI $k0, XK_IO, HUB_PI",
        "ld $k1, PI_CPU_NUM($k0)",
        "SLOT $k1, 3",
        "ADDR $k0, XK_IO, HUB_PI, PI_PROGRESS_A",
        "daddu $k0, $k0, $k1",
        "dsll32 $at, $at, 24",
        "jr $ra",
        "sd $at, 0($k0)",
        ".Lled_sub:",
        "FLASH_ADDR $k1, FLASH_MACHINE_TYPE",
        "lw $k1, 0($k1)",
        "ADDR $k0, XK_IO, HUB_PI, PI_CPU_NUM",
        "bnez $k1, 1f",
        "nop",
        "ld $k1, 0($k0)",
        "ADDR $k0, XK_IO, HUB_IO22, LED_TYPE0",
        "b 2f",
        "SLOT $k1, 3",
        "1:",
        "ld $k1, 0($k0)",
        "ADDR $k0, XK_IO, HUB_IO22, LED_TYPE1",
        "SLOT $k1, 5",
        "2:",
        "daddu $k0, $k0, $k1",
        "dsll32 $at, $at, 24",
        "jr $ra",
        "sd $at, 0($k0)",
        ".endif",
        ".set at",
        ".set reorder",
        le = const LE_NO,
        lane = const LANE_NO,
    )
}

/// 0x01cd8: first routine after the reset block. Sets Status, marks progress, clears every
/// register and CP0 state, tests the FP registers, calls the TLB set-up and returns through t5
/// with gp set for the C code.
#[unsafe(export_name = "rb_fn_01cd8")]
#[unsafe(link_section = ".text.k1.fn_01cd8")]
#[unsafe(naked)]
pub unsafe extern "C" fn reset_clear_registers() {
    naked_asm!(
        ".set push\n .set noreorder\n .set noat",
        "or $13,$31,$zero",
        "lui $2,0x2440\n ori $2,$2,0x80\n mtc0 $2,$12", // Status = CU1 | FR | BEV | KX
        progress!("1"),
        led!("1"),
        // Every GPR but t5 and every FPR; the interleaving is SGI's.
        "add $1,$zero,$zero\n mtc1 $zero,$f0",
        "add $2,$zero,$zero\n mtc1 $zero,$f1",
        "add $3,$zero,$zero\n mtc1 $zero,$f2",
        "add $4,$zero,$zero\n mtc1 $zero,$f3",
        "add $5,$zero,$zero\n mtc1 $zero,$f4",
        "add $6,$zero,$zero\n mtc1 $zero,$f5",
        "add $7,$zero,$zero\n mtc1 $zero,$f6",
        "add $8,$zero,$zero\n mtc1 $zero,$f7",
        "add $9,$zero,$zero\n mtc1 $zero,$f8",
        "add $10,$zero,$zero\n mtc1 $zero,$f9",
        "add $11,$zero,$zero\n mtc1 $zero,$f10",
        "add $12,$zero,$zero\n mtc1 $zero,$f11",
        "mtc1 $zero,$f12",
        "add $14,$zero,$zero\n mtc1 $zero,$f13",
        "add $15,$zero,$zero\n mtc1 $zero,$f14",
        "add $16,$zero,$zero\n mtc1 $zero,$f15",
        "add $17,$zero,$zero\n mtc1 $zero,$f16",
        "add $18,$zero,$zero\n mtc1 $zero,$f17",
        "add $19,$zero,$zero\n mtc1 $zero,$f18",
        "add $20,$zero,$zero\n mtc1 $zero,$f19",
        "add $21,$zero,$zero\n mtc1 $zero,$f20",
        "add $22,$zero,$zero\n mtc1 $zero,$f21",
        "add $23,$zero,$zero\n mtc1 $zero,$f22",
        "add $24,$zero,$zero\n mtc1 $zero,$f23",
        "add $25,$zero,$zero\n mtc1 $zero,$f24",
        "add $26,$zero,$zero\n mtc1 $zero,$f25",
        "add $27,$zero,$zero\n mtc1 $zero,$f26",
        "add $28,$zero,$zero\n mtc1 $zero,$f27",
        "add $29,$zero,$zero\n mtc1 $zero,$f28",
        "add $30,$zero,$zero\n mtc1 $zero,$f29",
        "add $31,$zero,$zero\n mtc1 $zero,$f30",
        "mtc1 $zero,$f31",
        "mult $1,$2", // HI/LO := 0
        "addiu $2,$zero,32",
        "1: mtc1 $zero,$f0\n addi $2,$2,-1\n bgez $2,1b\n nop", // runs 33 times
        "mtc0 $zero,$13\n mtc0 $zero,$18\n mtc0 $zero,$19\n mtc0 $zero,$6\n mtc0 $zero,$26",
        "dmtc0 $zero,$2\n dmtc0 $zero,$3\n dmtc0 $zero,$4\n dmtc0 $zero,$11\n dmtc0 $zero,$20",
        progress!("2"),
        led!("2"),
        // FP register check: a written zero must read back zero, then 0xa5a5a5a5a5a5a5a5. A
        // mismatch records 0x81 and calls the halt routine.
        "dmtc1 $zero,$f0\n dmfc1 $2,$f0\n beqz $2,4f\n nop",
        progress!("0x81"),
        led!("0x81"),
        "jal k1_fn_38fe0\n nop",
        "4: lui $2,0xa5a5\n ori $2,$2,0xa5a5\n dsll $2,$2,16\n ori $2,$2,0xa5a5\n dsll $2,$2,16\n ori $2,$2,0xa5a5",
        "dmtc1 $2,$f0\n dmfc1 $12,$f0\n beq $2,$12,5f\n nop",
        progress!("0x81"),
        led!("0x81"),
        "jal k1_fn_38fe0\n nop",
        "5: dmtc1 $zero,$f0\n dmtc1 $zero,$f1\n dmtc1 $zero,$f2\n dmtc1 $zero,$f4\n dmtc1 $zero,$f5",
        "jal k1_fn_058e0\n nop", // TLB set-up
        mapped!("$28", "0x1fce", "0x5028"), // gp = the C code's global pointer, flash 0xe5028
        "jr $13\n nop",
        ".set pop",
    );
}

/// 0x2174: stores 10, 11 and 12 in turn to a Hub register picked by a flash configuration word (0x1000_0090), each followed by a call to 0x3470, 0x34ec or 0x356c; returns through s0.
#[unsafe(naked)]
#[unsafe(export_name = "rb_fn_02174")]
#[unsafe(link_section = ".text.k1.fn_02174")]
pub unsafe extern "C" fn reset_progress_marks() {
    naked_asm!(
        ".set push",
        ".set noreorder",
        ".set noat",
        "or $16,$31,$0",
        "lui $27,0x9000",
        "dsll $27,$27,0x10",
        "ori $27,$27,0x1000",
        "dsll $27,$27,0x10",
        "ori $27,$27,0x90",
        "lw $27,0($27)",
        "lui $26,0x9200",
        "dsll $26,$26,0x10",
        "ori $26,$26,0x100",
        "dsll $26,$26,0x10",
        "ori $26,$26,0x20",
        "bne $27,$0,L02174_21cc",
        "sll $0,$0,0x0",
        "ld $27,0($26)",
        "lui $26,0x9200",
        "dsll $26,$26,0x10",
        "ori $26,$26,0x122",
        "dsll $26,$26,0x10",
        "ori $26,$26,0x50",
        "beq $0,$0,L02174_21e8",
        "dsll $27,$27,0x3",
        "L02174_21cc:",
        "ld $27,0($26)",
        "lui $26,0x9200",
        "dsll $26,$26,0x10",
        "ori $26,$26,0x122",
        "dsll $26,$26,0x10",
        "ori $26,$26,0x80",
        "dsll $27,$27,0x5",
        "L02174_21e8:",
        "daddu $26,$26,$27",
        "ori $27,$0,10",
        "sd $27,0($26)",
        "jal k1_fn_03470",
        "sll $0,$0,0x0",
        "lui $27,0x9000",
        "dsll $27,$27,0x10",
        "ori $27,$27,0x1000",
        "dsll $27,$27,0x10",
        "ori $27,$27,0x90",
        "lw $27,0($27)",
        "lui $26,0x9200",
        "dsll $26,$26,0x10",
        "ori $26,$26,0x100",
        "dsll $26,$26,0x10",
        "ori $26,$26,0x20",
        "bne $27,$0,L02174_2250",
        "sll $0,$0,0x0",
        "ld $27,0($26)",
        "lui $26,0x9200",
        "dsll $26,$26,0x10",
        "ori $26,$26,0x122",
        "dsll $26,$26,0x10",
        "ori $26,$26,0x50",
        "beq $0,$0,L02174_226c",
        "dsll $27,$27,0x3",
        "L02174_2250:",
        "ld $27,0($26)",
        "lui $26,0x9200",
        "dsll $26,$26,0x10",
        "ori $26,$26,0x122",
        "dsll $26,$26,0x10",
        "ori $26,$26,0x80",
        "dsll $27,$27,0x5",
        "L02174_226c:",
        "daddu $26,$26,$27",
        "ori $27,$0,11",
        "sd $27,0($26)",
        "jal k1_fn_034ec",
        "sll $0,$0,0x0",
        "lui $27,0x9000",
        "dsll $27,$27,0x10",
        "ori $27,$27,0x1000",
        "dsll $27,$27,0x10",
        "ori $27,$27,0x90",
        "lw $27,0($27)",
        "lui $26,0x9200",
        "dsll $26,$26,0x10",
        "ori $26,$26,0x100",
        "dsll $26,$26,0x10",
        "ori $26,$26,0x20",
        "bne $27,$0,L02174_22d4",
        "sll $0,$0,0x0",
        "ld $27,0($26)",
        "lui $26,0x9200",
        "dsll $26,$26,0x10",
        "ori $26,$26,0x122",
        "dsll $26,$26,0x10",
        "ori $26,$26,0x50",
        "beq $0,$0,L02174_22f0",
        "dsll $27,$27,0x3",
        "L02174_22d4:",
        "ld $27,0($26)",
        "lui $26,0x9200",
        "dsll $26,$26,0x10",
        "ori $26,$26,0x122",
        "dsll $26,$26,0x10",
        "ori $26,$26,0x80",
        "dsll $27,$27,0x5",
        "L02174_22f0:",
        "daddu $26,$26,$27",
        "ori $27,$0,12",
        "sd $27,0($26)",
        "jal k1_fn_0356c",
        "sll $0,$0,0x0",
        "jr $16",
        "sll $0,$0,0x0",
        ".set pop",
    )
}

/// 0x0296c: general-exception entry (the 0x380 vector jumps here). Sets Status bits 0x24000002
/// (EXL), writes Cause, EPC and BadVAddr to PI_CPU_NUM, then either jumps to a handler left in f2,
/// hands the pointer in f1 to the report routine, or sets bit 53 of NI_SCRATCH_REG1 and reports
/// error 242.
#[unsafe(export_name = "rb_fn_0296c")]
#[unsafe(link_section = ".text.k1.fn_0296c")]
#[unsafe(naked)]
pub unsafe extern "C" fn general_exception_entry() {
    naked_asm!(
        ".set push\n .set noreorder\n .set noat",
        "mfc0 $26,$12\n lui $27,0x2400\n ori $27,$27,2\n or $26,$26,$27\n mtc0 $26,$12",
        hub!("$26", PI, PI_CPU_NUM),
        "mfc0 $27,$13\n sd $27,0($26)\n dmfc0 $27,$14\n sd $27,0($26)\n dmfc0 $27,$8\n sd $27,0($26)",
        "dmfc1 $26,$f2\n dmtc1 $zero,$f2\n beqz $26,1f\n nop\n jr $26\n nop",
        "1: dmtc1 $31,$f31\n dmfc1 $26,$f1\n beqz $26,2f\n nop",
        "or $4,$26,$zero\n mfc0 $26,$12\n ori $26,$26,2\n xori $26,$26,2\n mtc0 $26,$12",
        "j k1_fn_5aea4\n addiu $5,$zero,1",
        "2: jal k1_fn_050c8\n nop",
        hub!("$1", NI, NI_SCRATCH_REG1),
        "ld $27,0($1)\n addiu $26,$zero,1\n dsll32 $26,$26,0x15\n or $27,$27,$26",
        hub!("$1", NI, NI_SCRATCH_REG1),
        "sd $27,0($1)\n jal k1_fn_05914\n nop",
        mapped!("$5", "0x1fc7", "0x495e"), // message text in flash
        "addiu $4,$zero,242\n j k1_fn_02788\n nop",
        ".set pop",
    );
}

/// 0x2a60: first of three twin exception stops: logs Cause, EPC and BadVAddr, runs the handler parked in `$f2` or `$f1`, else reports error 243 (0x2788).
#[unsafe(export_name = "rb_fn_02a60")]
#[unsafe(link_section = ".text.fn_02a60")]
#[unsafe(naked)]
pub unsafe extern "C" fn exception_stop_243() {
    naked_asm!(
        ".set push",
        ".set noreorder",
        ".set noat",
        "mfc0 $26, $12",
        "lui $27, 0x2400",
        "ori $27, $27, 0x2",
        "or $26, $26, $27",
        "mtc0 $26, $12",
        "lui $26, 0x9200",
        "dsll $26, $26, 0x10",
        "ori $26, $26, 0x100",
        "dsll $26, $26, 0x10",
        "ori $26, $26, 0x20",
        "mfc0 $27, $13",
        "sd $27, 0($26)",
        "dmfc0 $27, $14",
        "sd $27, 0($26)",
        "dmfc0 $27, $8",
        "sd $27, 0($26)",
        "dmfc1 $26, $f2",
        "dmtc1 $0, $f2",
        "beq $26, $0, 1f",
        "nop",
        "jr $26",
        "nop",
        "1:",
        "dmtc1 $31, $f31",
        "dmfc1 $26, $f1",
        "beq $26, $0, 2f",
        "nop",
        "or $4, $26, $0",
        "mfc0 $26, $12",
        "ori $26, $26, 0x2",
        "xori $26, $26, 0x2",
        "mtc0 $26, $12",
        "j fn_5aea4",
        "addiu $5, $0, 1",
        "2:",
        "jal fn_050c8",
        "nop",
        "lui $1, 0x9200",
        "dsll $1, $1, 0x10",
        "ori $1, $1, 0x160",
        "dsll $1, $1, 0x10",
        "ori $1, $1, 0x108",
        "ld $27, 0($1)",
        "addiu $26, $0, 1",
        "dsll32 $26, $26, 0x15",
        "or $27, $27, $26",
        "lui $1, 0x9200",
        "dsll $1, $1, 0x10",
        "ori $1, $1, 0x160",
        "dsll $1, $1, 0x10",
        "ori $1, $1, 0x108",
        "sd $27, 0($1)",
        "jal fn_05914",
        "nop",
        "lui $5, 0xc000",
        "daddiu $5, $5, 0",
        "dsll $5, $5, 0x10",
        "daddiu $5, $5, 8135",
        "dsll $5, $5, 0x10",
        "daddiu $5, $5, 18800",
        "addiu $4, $0, 243",
        "j fn_02788",
        "nop",
        ".set pop",
    )
}

/// 0x2b54: as 0x2a60, error 244.
#[unsafe(export_name = "rb_fn_02b54")]
#[unsafe(link_section = ".text.fn_02b54")]
#[unsafe(naked)]
pub unsafe extern "C" fn exception_stop_244() {
    naked_asm!(
        ".set push",
        ".set noreorder",
        ".set noat",
        "mfc0 $26, $12",
        "lui $27, 0x2400",
        "ori $27, $27, 0x2",
        "or $26, $26, $27",
        "mtc0 $26, $12",
        "lui $26, 0x9200",
        "dsll $26, $26, 0x10",
        "ori $26, $26, 0x100",
        "dsll $26, $26, 0x10",
        "ori $26, $26, 0x20",
        "mfc0 $27, $13",
        "sd $27, 0($26)",
        "dmfc0 $27, $14",
        "sd $27, 0($26)",
        "dmfc0 $27, $8",
        "sd $27, 0($26)",
        "dmfc1 $26, $f2",
        "dmtc1 $0, $f2",
        "beq $26, $0, 1f",
        "nop",
        "jr $26",
        "nop",
        "1:",
        "dmtc1 $31, $f31",
        "dmfc1 $26, $f1",
        "beq $26, $0, 2f",
        "nop",
        "or $4, $26, $0",
        "mfc0 $26, $12",
        "ori $26, $26, 0x2",
        "xori $26, $26, 0x2",
        "mtc0 $26, $12",
        "j fn_5aea4",
        "addiu $5, $0, 1",
        "2:",
        "jal fn_050c8",
        "nop",
        "lui $1, 0x9200",
        "dsll $1, $1, 0x10",
        "ori $1, $1, 0x160",
        "dsll $1, $1, 0x10",
        "ori $1, $1, 0x108",
        "ld $27, 0($1)",
        "addiu $26, $0, 1",
        "dsll32 $26, $26, 0x15",
        "or $27, $27, $26",
        "lui $1, 0x9200",
        "dsll $1, $1, 0x10",
        "ori $1, $1, 0x160",
        "dsll $1, $1, 0x10",
        "ori $1, $1, 0x108",
        "sd $27, 0($1)",
        "jal fn_05914",
        "nop",
        "lui $5, 0xc000",
        "daddiu $5, $5, 0",
        "dsll $5, $5, 0x10",
        "daddiu $5, $5, 8135",
        "dsll $5, $5, 0x10",
        "daddiu $5, $5, 18814",
        "addiu $4, $0, 244",
        "j fn_02788",
        "nop",
        ".set pop",
    )
}

/// 0x2c48: as 0x2a60, error 245.
#[unsafe(export_name = "rb_fn_02c48")]
#[unsafe(link_section = ".text.fn_02c48")]
#[unsafe(naked)]
pub unsafe extern "C" fn exception_stop_245() {
    naked_asm!(
        ".set push",
        ".set noreorder",
        ".set noat",
        "mfc0 $26, $12",
        "lui $27, 0x2400",
        "ori $27, $27, 0x2",
        "or $26, $26, $27",
        "mtc0 $26, $12",
        "lui $26, 0x9200",
        "dsll $26, $26, 0x10",
        "ori $26, $26, 0x100",
        "dsll $26, $26, 0x10",
        "ori $26, $26, 0x20",
        "mfc0 $27, $13",
        "sd $27, 0($26)",
        "dmfc0 $27, $14",
        "sd $27, 0($26)",
        "dmfc0 $27, $8",
        "sd $27, 0($26)",
        "dmfc1 $26, $f2",
        "dmtc1 $0, $f2",
        "beq $26, $0, 1f",
        "nop",
        "jr $26",
        "nop",
        "1:",
        "dmtc1 $31, $f31",
        "dmfc1 $26, $f1",
        "beq $26, $0, 2f",
        "nop",
        "or $4, $26, $0",
        "mfc0 $26, $12",
        "ori $26, $26, 0x2",
        "xori $26, $26, 0x2",
        "mtc0 $26, $12",
        "j fn_5aea4",
        "addiu $5, $0, 1",
        "2:",
        "jal fn_050c8",
        "nop",
        "lui $1, 0x9200",
        "dsll $1, $1, 0x10",
        "ori $1, $1, 0x160",
        "dsll $1, $1, 0x10",
        "ori $1, $1, 0x108",
        "ld $27, 0($1)",
        "addiu $26, $0, 1",
        "dsll32 $26, $26, 0x15",
        "or $27, $27, $26",
        "lui $1, 0x9200",
        "dsll $1, $1, 0x10",
        "ori $1, $1, 0x160",
        "dsll $1, $1, 0x10",
        "ori $1, $1, 0x108",
        "sd $27, 0($1)",
        "jal fn_05914",
        "nop",
        "lui $5, 0xc000",
        "daddiu $5, $5, 0",
        "dsll $5, $5, 0x10",
        "daddiu $5, $5, 8135",
        "dsll $5, $5, 0x10",
        "daddiu $5, $5, 18835",
        "addiu $4, $0, 245",
        "j fn_02788",
        "nop",
        ".set pop",
    )
}

/// What the exception stops at 0x2d3c, 0x2e30 and 0x2f30 share: set Status.EXL and log Cause, EPC and BadVAddr to PI_CPU_NUM, run a handler parked in `$f2` or `$f1`,
/// else mark bit 53 of NI_SCRATCH_REG1 and map the flash (0x5914). Its `1:` and `2:` labels sit inside each copy.
macro_rules! exception_stop_head {
    () => {
        concat!(
            "mfc0 $26,$12\n lui $27,0x2400\n ori $27,$27,2\n or $26,$26,$27\n mtc0 $26,$12\n",
            hub!("$26", PI, PI_CPU_NUM),
            "mfc0 $27,$13\n sd $27,0($26)\n dmfc0 $27,$14\n sd $27,0($26)\n dmfc0 $27,$8\n sd $27,0($26)\n",
            "dmfc1 $26,$f2\n dmtc1 $zero,$f2\n beqz $26,1f\n nop\n jr $26\n nop\n",
            "1: dmtc1 $31,$f31\n dmfc1 $26,$f1\n beqz $26,2f\n nop\n",
            "or $4,$26,$zero\n mfc0 $26,$12\n ori $26,$26,2\n xori $26,$26,2\n mtc0 $26,$12\n",
            "j k1_fn_5aea4\n addiu $5,$zero,1\n",
            "2: jal k1_fn_050c8\n nop\n",
            hub!("$1", NI, NI_SCRATCH_REG1),
            "ld $27,0($1)\n addiu $26,$zero,1\n dsll32 $26,$26,0x15\n or $27,$27,$26\n",
            hub!("$1", NI, NI_SCRATCH_REG1),
            "sd $27,0($1)\n jal k1_fn_05914\n nop\n",
        )
    };
}

/// 0x2d3c: three exception stops in one routine, each the shape of 0x2a60 (they run with no stack, so they are assembly). 0x2d3c, the target of every unused vector
/// slot, reports error 246 "Unimplemented Exception" through 0x2788. 0x2e30, entered from the vector table's slot at 0x30, reports error 253 (POD entry) through
/// `fatal_reset_entry` and disables the CPU. 0x2f30, the cache-error vector, reports error 247 through 0x2788, "System Interface Error" when CacheErr bits 31:30
/// are both set and "Cache Error Exception" otherwise.
#[unsafe(export_name = "rb_fn_02d3c")]
#[unsafe(link_section = ".text.k1.fn_02d3c")]
#[unsafe(naked)]
pub unsafe extern "C" fn unimplemented_exception_stops() -> ! {
    naked_asm!(
        ".set push\n .set noreorder\n .set noat",
        exception_stop_head!(),
        mapped!("$5", "0x1fc7", "0x49a9"), // "Unimplemented Exception"
        "addiu $4,$zero,246\n j k1_fn_02788\n nop",
        exception_stop_head!(),
        "addiu $4,$zero,0\n addiu $5,$zero,253",
        mapped!("$6", "0x1fc7", "0x49c1"),
        "jal k1_fn_05340\n nop\n jal k1_fn_38fe0\n nop",
        exception_stop_head!(),
        "mfc0 $4,$27\n addiu $5,$zero,3\n dsll $5,$5,0x1e\n and $4,$4,$5\n addiu $5,$zero,3\n dsll $5,$5,0x1e\n beq $4,$5,3f\n nop",
        mapped!("$5", "0x1fc7", "0x49de"), // "Cache Error Exception"
        "addiu $4,$zero,247\n j k1_fn_02788\n nop",
        "3:",
        mapped!("$5", "0x1fc7", "0x49f4"), // "System Interface Error"
        "addiu $4,$zero,247\n j k1_fn_02788\n nop",
        "nop\n nop", // SGI's two padding words: the function's size is 0x334
        ".set pop",
    );
}

/// 0x4cb0: SGI's instructions: a reset-path step that keeps its return address in `s6`. Calls 0x5914, writes 10, 11 and 42 to the register slot the machine word at 0x9000000010000090 selects (calling 0x3470 and 0x34ec between), calls 0x3b10 and 0x4004 on the 0xa800 window, sets bit 1 and clears bit 18 of `$f0`, and ends in 0x58438 with the node number from bits 15:8 of the doubleword at 0x9200000001600000.
#[unsafe(naked)]
#[unsafe(export_name = "rb_fn_04cb0")]
#[unsafe(link_section = ".text.fn_04cb0")]
pub unsafe extern "C" fn reset_step_a() {
    naked_asm!(
        ".set push",
        ".set noreorder",
        ".set noat",
        "or $s6, $ra, $zero",
        "jal fn_05914",
        "nop",
        "lui $k1, 0x9000",
        "dsll $k1, $k1, 0x10",
        "ori $k1, $k1, 0x1000",
        "dsll $k1, $k1, 0x10",
        "ori $k1, $k1, 0x90",
        "lw $k1, 0($k1)",
        "lui $k0, 0x9200",
        "dsll $k0, $k0, 0x10",
        "ori $k0, $k0, 0x100",
        "dsll $k0, $k0, 0x10",
        "ori $k0, $k0, 0x20",
        "bne $k1, $zero, 1f",
        "nop",
        "ld $k1, 0($k0)",
        "lui $k0, 0x9200",
        "dsll $k0, $k0, 0x10",
        "ori $k0, $k0, 0x122",
        "dsll $k0, $k0, 0x10",
        "ori $k0, $k0, 0x50",
        "beq $zero, $zero, 2f",
        "dsll $k1, $k1, 0x3",
        "1:",
        "ld $k1, 0($k0)",
        "lui $k0, 0x9200",
        "dsll $k0, $k0, 0x10",
        "ori $k0, $k0, 0x122",
        "dsll $k0, $k0, 0x10",
        "ori $k0, $k0, 0x80",
        "dsll $k1, $k1, 0x5",
        "2:",
        "daddu $k0, $k0, $k1",
        "ori $k1, $zero, 0xa",
        "sd $k1, 0($k0)",
        "jal fn_03470",
        "nop",
        "lui $k1, 0x9000",
        "dsll $k1, $k1, 0x10",
        "ori $k1, $k1, 0x1000",
        "dsll $k1, $k1, 0x10",
        "ori $k1, $k1, 0x90",
        "lw $k1, 0($k1)",
        "lui $k0, 0x9200",
        "dsll $k0, $k0, 0x10",
        "ori $k0, $k0, 0x100",
        "dsll $k0, $k0, 0x10",
        "ori $k0, $k0, 0x20",
        "bne $k1, $zero, 3f",
        "nop",
        "ld $k1, 0($k0)",
        "lui $k0, 0x9200",
        "dsll $k0, $k0, 0x10",
        "ori $k0, $k0, 0x122",
        "dsll $k0, $k0, 0x10",
        "ori $k0, $k0, 0x50",
        "beq $zero, $zero, 4f",
        "dsll $k1, $k1, 0x3",
        "3:",
        "ld $k1, 0($k0)",
        "lui $k0, 0x9200",
        "dsll $k0, $k0, 0x10",
        "ori $k0, $k0, 0x122",
        "dsll $k0, $k0, 0x10",
        "ori $k0, $k0, 0x80",
        "dsll $k1, $k1, 0x5",
        "4:",
        "daddu $k0, $k0, $k1",
        "ori $k1, $zero, 0xb",
        "sd $k1, 0($k0)",
        "jal fn_034ec",
        "nop",
        "lui $k1, 0x9000",
        "dsll $k1, $k1, 0x10",
        "ori $k1, $k1, 0x1000",
        "dsll $k1, $k1, 0x10",
        "ori $k1, $k1, 0x90",
        "lw $k1, 0($k1)",
        "lui $k0, 0x9200",
        "dsll $k0, $k0, 0x10",
        "ori $k0, $k0, 0x100",
        "dsll $k0, $k0, 0x10",
        "ori $k0, $k0, 0x20",
        "bne $k1, $zero, 5f",
        "nop",
        "ld $k1, 0($k0)",
        "lui $k0, 0x9200",
        "dsll $k0, $k0, 0x10",
        "ori $k0, $k0, 0x122",
        "dsll $k0, $k0, 0x10",
        "ori $k0, $k0, 0x50",
        "beq $zero, $zero, 6f",
        "dsll $k1, $k1, 0x3",
        "5:",
        "ld $k1, 0($k0)",
        "lui $k0, 0x9200",
        "dsll $k0, $k0, 0x10",
        "ori $k0, $k0, 0x122",
        "dsll $k0, $k0, 0x10",
        "ori $k0, $k0, 0x80",
        "dsll $k1, $k1, 0x5",
        "6:",
        "daddu $k0, $k0, $k1",
        "ori $k1, $zero, 0x2a",
        "sd $k1, 0($k0)",
        "lui $a0, 0xa800",
        "ori $a2, $zero, 0x8000",
        "dsll $a0, $a0, 0x10",
        "ori $a0, $a0, 0x10",
        "lui $a1, 0x10",
        "jal fn_03b10",
        "dsll $a0, $a0, 0x10",
        "dmfc1 $v0, $f0",
        "lui $sp, 0xa800",
        "lui $a0, 0xa800",
        "ori $v0, $v0, 0x2",
        "lui $at, 0xfffb",
        "dsll $sp, $sp, 0x10",
        "ori $at, $at, 0xffff",
        "dsll $a0, $a0, 0x10",
        "ori $sp, $sp, 0x10",
        "ori $a0, $a0, 0x10",
        "dsll $sp, $sp, 0x10",
        "and $v0, $v0, $at",
        "dsll $a0, $a0, 0x10",
        "dmtc1 $v0, $f0",
        "ori $sp, $sp, 0x4000",
        "jal fn_04004",
        "ori $a0, $a0, 0x4000",
        "lui $a1, 0x9200",
        "dsll $a1, $a1, 0x10",
        "ori $a1, $a1, 0x160",
        "lui $at, 0x1",
        "dsll $a1, $a1, 0x10",
        "ori $at, $at, 0xff00",
        "ld $a1, 0($a1)",
        "and $a1, $a1, $at",
        "jal fn_58438",
        "dsrl $a1, $a1, 0x8",
        "jr $s6",
        "nop",
        ".set pop",
    )
}

/// 0x4ed0: SGI's instructions: a reset-path step that keeps its return address in `s6`. Calls 0x59a0, builds `sp` from the node's window and 0x5ac1c, calls 0x4004 and 0x58438 (node number as for 0x4cb0), and clears bits 1 and 18 of `$f0`.
#[unsafe(naked)]
#[unsafe(export_name = "rb_fn_04ed0")]
#[unsafe(link_section = ".text.fn_04ed0")]
pub unsafe extern "C" fn reset_step_b() {
    naked_asm!(
        ".set push",
        ".set noreorder",
        ".set noat",
        "or $s6, $ra, $zero",
        "jal fn_059a0",
        "nop",
        "lui $at, 0x9200",
        "dsll $at, $at, 0x10",
        "ori $at, $at, 0x100",
        "lui $v0, 0xc000",
        "dsll $at, $at, 0x10",
        "ori $at, $at, 0x20",
        "dsll $v0, $v0, 0x10",
        "ld $v1, 0($at)",
        "ori $v0, $v0, 0x1fde",
        "lui $at, 0x1",
        "dsll $v0, $v0, 0x10",
        "dsll $v1, $v1, 0x10",
        "daddu $sp, $v0, $v1",
        "jal fn_5ac1c",
        "daddu $sp, $sp, $at",
        "lui $at, 0x9000",
        "dsll $at, $at, 0x10",
        "ori $at, $at, 0x1bd",
        "dsll32 $v0, $v0, 0x0",
        "dsll $at, $at, 0x10",
        "ori $at, $at, 0xf800",
        "daddu $a0, $v0, $at",
        "lui $at, 0x9200",
        "dsll $at, $at, 0x10",
        "ori $at, $at, 0x100",
        "dsll $at, $at, 0x10",
        "ori $at, $at, 0x20",
        "ld $v1, 0($at)",
        "dsll $v1, $v1, 0xa",
        "jal fn_04004",
        "daddu $a0, $a0, $v1",
        "lui $a1, 0x9200",
        "dsll $a1, $a1, 0x10",
        "ori $a1, $a1, 0x160",
        "lui $at, 0x1",
        "dsll $a1, $a1, 0x10",
        "ori $at, $at, 0xff00",
        "ld $a1, 0($a1)",
        "and $a1, $a1, $at",
        "jal fn_58438",
        "dsrl $a1, $a1, 0x8",
        "dmfc1 $v0, $f0",
        "addiu $at, $zero, -3",
        "and $v0, $v0, $at",
        "lui $at, 0xfffb",
        "ori $at, $at, 0xffff",
        "and $v0, $v0, $at",
        "dmtc1 $v0, $f0",
        "jr $s6",
        "nop",
        ".set pop",
    )
}

/// 0x4fa4: SGI's instructions: as 0x4ed0 after calls to 0x5914, 0x3470, 0x34ec, 0x356c and 0x5a98 (the node number as its argument).
#[unsafe(naked)]
#[unsafe(export_name = "rb_fn_04fa4")]
#[unsafe(link_section = ".text.fn_04fa4")]
pub unsafe extern "C" fn reset_step_c() {
    naked_asm!(
        ".set push",
        ".set noreorder",
        ".set noat",
        "or $s6, $ra, $zero",
        "jal fn_05914",
        "nop",
        "jal fn_03470",
        "nop",
        "jal fn_034ec",
        "nop",
        "jal fn_0356c",
        "nop",
        "lui $a0, 0x9200",
        "dsll $a0, $a0, 0x10",
        "ori $a0, $a0, 0x160",
        "lui $at, 0x1",
        "dsll $a0, $a0, 0x10",
        "ori $at, $at, 0xff00",
        "ld $a0, 0($a0)",
        "and $a0, $a0, $at",
        "jal fn_05a98",
        "dsrl $a0, $a0, 0x8",
        "lui $at, 0x9200",
        "dsll $at, $at, 0x10",
        "ori $at, $at, 0x100",
        "lui $v0, 0xc000",
        "dsll $at, $at, 0x10",
        "ori $at, $at, 0x20",
        "dsll $v0, $v0, 0x10",
        "ld $v1, 0($at)",
        "ori $v0, $v0, 0x1fde",
        "lui $at, 0x1",
        "dsll $v0, $v0, 0x10",
        "dsll $v1, $v1, 0x10",
        "daddu $sp, $v0, $v1",
        "jal fn_5ac1c",
        "daddu $sp, $sp, $at",
        "lui $at, 0xa800",
        "dsll $at, $at, 0x10",
        "ori $at, $at, 0x1bd",
        "dsll32 $v0, $v0, 0x0",
        "dsll $at, $at, 0x10",
        "ori $at, $at, 0xf800",
        "daddu $a0, $v0, $at",
        "lui $at, 0x9200",
        "dsll $at, $at, 0x10",
        "ori $at, $at, 0x100",
        "dsll $at, $at, 0x10",
        "ori $at, $at, 0x20",
        "ld $v1, 0($at)",
        "dsll $v1, $v1, 0xa",
        "jal fn_04004",
        "daddu $a0, $a0, $v1",
        "lui $a1, 0x9200",
        "dsll $a1, $a1, 0x10",
        "ori $a1, $a1, 0x160",
        "lui $at, 0x1",
        "dsll $a1, $a1, 0x10",
        "ori $at, $at, 0xff00",
        "ld $a1, 0($a1)",
        "and $a1, $a1, $at",
        "jal fn_58438",
        "dsrl $a1, $a1, 0x8",
        "dmfc1 $v0, $f0",
        "addiu $at, $zero, -3",
        "and $v0, $v0, $at",
        "lui $at, 0xfffb",
        "ori $at, $at, 0xffff",
        "and $v0, $v0, $at",
        "dmtc1 $v0, $f0",
        "jr $s6",
        "nop",
        "mfc0 $k0, $12",
        "lui $k1, 0x2400",
        "or $k0, $k0, $k1",
        "mtc0 $k0, $12",
        ".set pop",
    )
}

/// 0x28820: `(ctx)`: the address the load or store that trapped uses, from the saved registers in `ctx` (general register n at +8n, Cause at +264, EPC at +272):
/// reads the instruction at EPC (+4 when Cause bit 31 is set) under the fault catcher and gives register `rs` plus the sign-extended low 16 bits of it, or 0 when
/// the opcode is below 26 or the read faults.
#[inline(never)]
#[unsafe(export_name = "rb_fn_28820")]
#[unsafe(link_section = ".text.fn_28820")]
pub unsafe extern "C" fn trap_address(ctx: u64) -> u64 {
    unsafe {
        let mut jb = MaybeUninit::<[u64; 13]>::uninit();
        let mut saved = 0u64;
        if names::set_handler(jb.as_mut_ptr() as u64, &mut saved as *mut u64 as u64) != 0 {
            names::set_handler_plain(rd64(&raw const saved as u64));
            return 0;
        }
        let pc = if rd64(ctx + 264) & 0x8000_0000 == 0 { rd64(ctx + 272) } else { rd64(ctx + 272) + 4 };
        let w = rd32(pc);
        names::set_handler_plain(rd64(&raw const saved as u64));
        if (w >> 26) < 26 {
            return 0;
        }
        let rs = ((w >> 21) & 31) as u64;
        rd64(ctx + rs * 8).wrapping_add(w as u16 as i16 as i64 as u64)
    }
}

/// 0x2af3c: No arguments: saves `ra` and calls the code at 0xbfc00010 (flash offset 0x10), then returns.
#[unsafe(naked)]
#[unsafe(export_name = "rb_fn_2af3c")]
#[unsafe(link_section = ".text.fn_2af3c")]
pub unsafe extern "C" fn call_reset_vector_entry() {
    naked_asm!(
        ".set noreorder",
        ".set noat",
        "lui $1, 0xbfc0",
        "ori $1, $1, 0x10",
        "daddiu $29, $29, -16",
        "sd $31, 0($29)",
        "jalr $1",
        "nop",
        "ld $31, 0($29)",
        "jr $31",
        "daddiu $29, $29, 16",
    )
}

/// 0x039c: twelve exception call slots, each a `jal` into `unimplemented_exception_stops` and a delay-slot `nop`, after one `nop`; SGI's zero padding fills the rest up to 0x800.
#[unsafe(export_name = "rb_fn_0039c")]
#[unsafe(link_section = ".text.k1.fn_0039c")]
#[unsafe(naked)]
pub unsafe extern "C" fn exception_call_slots() {
    naked_asm!(
        ".set push\n .set noreorder",
        "nop",
        ".rept 12\n jal k1_fn_02d3c\n nop\n .endr",
        ".set pop",
    );
}

/// 0x01a58: the restart entries the vector table's slots jump into (0x1a78, 0x1c0c, 0x1c24 to 0x1c98), so one assembly function: it starts with a routine that
/// zeroes `$f0` to `$f4`. 0x1a78 runs the reset steps, loads the IO6 PROM and if that returns flashes the indicator (0x82, 0) for ever; the others report
/// error 253 ("Software entry into POD mode" and similar) through `fatal_reset_entry` and disable the CPU, or jump on to the launch wait (0x4884).
#[unsafe(export_name = "rb_fn_01a58")]
#[unsafe(link_section = ".text.k1.fn_01a58")]
#[unsafe(naked)]
pub unsafe extern "C" fn restart_entries() {
    naked_asm!(
        ".set push\n .set noreorder\n .set noat",
        "move $16,$31\n dmtc1 $zero,$f0\n dmtc1 $zero,$f1\n dmtc1 $zero,$f2\n dmtc1 $zero,$f3\n dmtc1 $zero,$f4\n jr $16\n nop",
        "jal k1_fn_01cd8\n nop\n jal k1_fn_05914\n nop\n jal k1_fn_02174\n nop\n jal k1_fn_04cb0\n nop",
        mapped!("$4", "0x1fc7", "0x4800"),
        "jal k1_fn_47c9c\n li $5,1\n ori $16,$zero,0x82",
        led_s0!(),
        "lui $4,7\n ori $4,$4,0xa120\n jal k1_fn_5ad88\n nop",
        led!("0"),
        "lui $4,7\n ori $4,$4,0xa120\n jal k1_fn_5ad88\n nop\n b 9b\n nop",
        "li $4,0\n li $5,253",
        mapped!("$6", "0x1fc7", "0x4808"),
        "jal k1_fn_05340\n nop\n jal k1_fn_38fe0\n nop",
        "jal k1_fn_01cd8\n nop\n jal k1_fn_05914\n nop\n j k1_fn_04884\n nop",
        "j k1_fn_04884 + 0x34c\n nop\n j k1_fn_04884 + 0x3b0\n nop\n j k1_fn_04884 + 0x3f4\n nop",
        "jal k1_fn_01cd8\n nop\n jal k1_fn_05914\n nop\n jal k1_fn_02174\n nop",
        "dmfc1 $12,$f0\n ori $12,$12,0x108\n dmtc1 $12,$f0\n li $4,0\n li $5,253",
        mapped!("$6", "0x1fc7", "0x4829"),
        "jal k1_fn_05340\n nop\n jal k1_fn_38fe0\n nop\n j k1_fn_57844\n nop",
        "jal k1_fn_01cd8\n nop\n jal k1_fn_02174\n nop\n li $4,0\n li $5,253",
        mapped!("$6", "0x1fc7", "0x4858"),
        "jal k1_fn_05340\n nop\n jal k1_fn_38fe0\n nop",
        ".set pop",
    );
}

/// 0x02788: `(code, text)`: reports error `code` with `text` through `fatal_reset_entry` (kind 1 first when the exception PC is outside the boot flash windows),
/// disables the CPU, and if that returns shows 0x8f on this processor's indicator, then flashes it 0 for ever. In assembly because it runs with no stack: a Rust
/// frame would store through `sp` first.
#[unsafe(export_name = "rb_fn_02788")]
#[unsafe(link_section = ".text.k1.fn_02788")]
#[unsafe(naked)]
pub unsafe extern "C" fn report_exception() -> ! {
    naked_asm!(
        ".set push\n .set noreorder\n .set noat",
        "move $17,$4\n move $18,$5\n dmfc0 $26,$14\n lui $27,0xffe0\n and $26,$26,$27\n lui $27,0xbfc0\n beq $26,$27,5f\n nop",
        "lui $27,0xc000\n dsll $27,$27,16\n ori $27,$27,0x1fc0\n dsll $27,$27,16\n beq $26,$27,5f\n nop",
        "lui $27,0xc000\n dsll $27,$27,16\n ori $27,$27,0x11c0\n dsll $27,$27,16\n beq $26,$27,5f\n nop",
        "li $4,1\n move $5,$17\n move $6,$18\n jal k1_fn_05340\n nop\n jal k1_fn_38fe0\n nop",
        "5: li $4,0\n move $5,$17\n move $6,$18\n jal k1_fn_05340\n nop\n jal k1_fn_38fe0\n nop",
        "ori $16,$zero,0x8f",
        led_s0!(),
        "lui $4,7\n ori $4,$4,0xa120\n jal k1_fn_5ad88\n nop",
        led!("0"),
        "lui $4,7\n ori $4,$4,0xa120\n jal k1_fn_5ad88\n nop\n b 9b\n nop",
        ".set pop",
    );
}

/// 0x02934: clears the registers (0x1cd8), reports error 253 "Entering POD mode after flashing LEDs" through `fatal_reset_entry` and disables the CPU. In
/// assembly for the same reason as `report_exception`: it runs with no stack, and a Rust frame would store through `sp` before 0x1cd8.
#[unsafe(export_name = "rb_fn_02934")]
#[unsafe(link_section = ".text.k1.fn_02934")]
#[unsafe(naked)]
pub unsafe extern "C" fn report_pod_entry_after_led_flash() -> ! {
    naked_asm!(
        ".set push\n .set noreorder\n .set noat",
        "jal k1_fn_01cd8\n nop\n li $4,0\n li $5,253",
        mapped!("$6", "0x1fc7", "0x4938"),
        "jal k1_fn_05340\n nop\n jal k1_fn_38fe0\n nop",
        ".set pop",
    );
}

/// 0x05340: `(kind, code, text)`: the fatal-reset entry. Sets gp to the flash table and Status to 0x24407c80, shows 0x23 on the indicator, starts the real-time
/// counter, runs reset step a, b or c for kind 0, 1 or 2 (any other kind is negated), then reports through 0x3866c with its own return address. In assembly: it
/// sets gp and Status and keeps its arguments in `$s0` to `$s3`.
#[unsafe(export_name = "rb_fn_05340")]
#[unsafe(link_section = ".text.k1.fn_05340")]
#[unsafe(naked)]
pub unsafe extern "C" fn fatal_reset_entry() -> ! {
    naked_asm!(
        ".set push\n .set noreorder\n .set noat",
        mapped!("$28", "0x1fce", "0x5028"),
        "mfc0 $16,$12\n lui $2,0x2440\n ori $2,$2,0x7c80\n mtc0 $2,$12\n move $16,$4\n move $17,$5\n move $18,$6\n move $19,$31",
        led!("0x23"),
        "jal k1_fn_5ac50\n nop\n bnez $16,1f\n nop\n jal k1_fn_04cb0\n nop\n b 4f\n nop",
        "1: li $1,1\n bne $16,$1,2f\n nop\n jal k1_fn_04ed0\n nop\n b 4f\n nop",
        "2: li $1,2\n bne $16,$1,3f\n nop\n jal k1_fn_04fa4\n nop\n b 4f\n nop",
        "3: sub $16,$zero,$16",
        "4: move $4,$16\n move $5,$17\n move $6,$18\n jal k1_fn_3866c\n move $7,$19",
        ".set pop",
    );
}

/// 0x023f0: reports kind 2, error 0 ("Taking over POD mode") and disables the CPU. Assembly: the next entry follows at 0x2420.
#[unsafe(export_name = "rb_fn_023f0")]
#[unsafe(link_section = ".text.k1.fn_023f0")]
#[unsafe(naked)]
pub unsafe extern "C" fn report_pod_takeover() {
    naked_asm!(
        ".set push\n .set noreorder\n .set noat",
        report_and_disable!("2", "0", "0x4875"),
        ".set pop",
    );
}

/// 0x02420: the NMI entry for an NMI inside the PROM. Saves Status in the processor's indicator word, parks the registers, maps the boot flash and reports error 249.
/// Assembly: it runs with no stack.
#[unsafe(export_name = "rb_fn_02420")]
#[unsafe(link_section = ".text.k1.fn_02420")]
#[unsafe(naked)]
pub unsafe extern "C" fn nmi_in_prom_entry() {
    naked_asm!(
        ".set push\n .set noreorder\n .set noat",
        "dmfc0 $4,$12",
        led_a0!(),
        "lui $k0,0x2440\n ori $k0,$k0,0x80\n dmtc0 $k0,$12\n nop\n nop\n dmtc1 $31,$f31",
        "jal k1_fn_050c8\n nop\n dmfc1 $4,$f0\n andi $4,$4,2\n bnez $4,1f\n nop\n jal k1_fn_03aac\n nop",
        "1: jal k1_fn_05914\n nop",
        report_and_disable!("0", "249", "0x488a"),
        ".set pop",
    );
}

/// 0x02510: the NMI entry for an NMI outside the PROM. With a valid node record (tag, pointer, its complement) it dumps the parked registers and jumps to the pointer;
/// a bad tag, a zero pointer or a bad complement goes to the report at 0x26c0, 0x2700 or 0x2740.
#[unsafe(export_name = "rb_fn_02510")]
#[unsafe(link_section = ".text.k1.fn_02510")]
#[unsafe(naked)]
pub unsafe extern "C" fn nmi_in_kernel_entry() {
    naked_asm!(
        ".set push\n .set noreorder\n .set noat",
        "lui $k0,0x2440\n ori $k0,$k0,0x80\n mtc0 $k0,$12\n dmtc1 $31,$f31\n jal k1_fn_050c8\n nop\n dmtc1 $zero,$f1",
        mapped!("$k0", "0x1fc0", "0x2680"),
        "lui $k1,0xa000\n or $k0,$k0,$k1\n dmtc1 $k0,$f2",
        hub_base!("$k0", NI),
        "ld $k0,0($k0)\n dsrl $k0,$k0,8\n andi $k0,$k0,0x1ff\n dsll32 $k0,$k0,0",
        "lui $k1,0x9600\n dsll32 $k1,$k1,0\n ori $k1,$k1,0x3000\n or $k0,$k0,$k1",
        hub!("$k1", PI, PI_CPU_NUM),
        "ld $k1,0($k1)\n beqz $k1,1f\n nop\n li $k1,64\n 1: daddu $k0,$k0,$k1\n ld $k1,0($k0)",
        "lui $1,0x48\n ori $1,$1,0x414d\n dsll $1,$1,16\n ori $1,$1,0x4d45\n dsll $1,$1,16\n ori $1,$1,0x5201",
        "xor $k1,$k1,$1\n dmtc1 $zero,$f2\n bnez $k1,k1_fn_026c0\n nop",
        "ld $k1,16($k0)\n ld $1,24($k0)\n xor $1,$1,$k1\n daddiu $1,$1,1\n bnez $1,k1_fn_02740\n nop\n beqz $k1,2f\n nop",
        hub_base!("$4", NI),
        "ld $4,0($4)\n dsrl $4,$4,8\n andi $4,$4,0x1ff\n dsll32 $4,$4,0",
        "lui $5,0x9600\n dsll $5,$5,16\n ori $5,$5,1\n dsll $5,$5,16\n ori $5,$5,0x1400\n or $4,$4,$5",
        hub!("$5", PI, PI_CPU_NUM),
        "ld $5,0($5)\n beqz $5,3f\n nop\n daddiu $4,$4,512",
        "3: jal k1_fn_054d8\n nop\n jal k1_fn_0513c\n nop\n dmfc1 $31,$f31\n sd $zero,24($k0)\n jr $k1\n nop",
        "2: jal k1_fn_0513c\n nop\n b k1_fn_02700\n nop",
        ".set pop",
    );
}

/// 0x02680: maps the boot flash, clears the FP scratch registers and reports error 250 (memory inaccessible); 0x2510 parks this address in `$f2` as the exception handler.
#[unsafe(export_name = "rb_fn_02680")]
#[unsafe(link_section = ".text.k1.fn_02680")]
#[unsafe(naked)]
pub unsafe extern "C" fn report_nmi_memory_inaccessible() {
    naked_asm!(
        ".set push\n .set noreorder\n .set noat",
        map_and_clear!(),
        report_and_disable!("0", "250", "0x489c"),
        ".set pop",
    );
}

/// 0x026c0: as 0x2680, error 251 (NMI vectors corrupt).
#[unsafe(export_name = "rb_fn_026c0")]
#[unsafe(link_section = ".text.k1.fn_026c0")]
#[unsafe(naked)]
pub unsafe extern "C" fn report_nmi_vectors_corrupt() {
    naked_asm!(
        ".set push\n .set noreorder\n .set noat",
        map_and_clear!(),
        report_and_disable!("0", "251", "0x48c8"),
        ".set pop",
    );
}

/// 0x02700: as 0x2680, error 248 (no NMI vector installed).
#[unsafe(export_name = "rb_fn_02700")]
#[unsafe(link_section = ".text.k1.fn_02700")]
#[unsafe(naked)]
pub unsafe extern "C" fn report_nmi_no_vector() {
    naked_asm!(
        ".set push\n .set noreorder\n .set noat",
        map_and_clear!(),
        report_and_disable!("0", "248", "0x48f4"),
        ".set pop",
    );
}

/// 0x02740: as 0x2680 after invalidating the secondary cache, error 252 (second NMI).
#[unsafe(export_name = "rb_fn_02740")]
#[unsafe(link_section = ".text.k1.fn_02740")]
#[unsafe(naked)]
pub unsafe extern "C" fn report_second_nmi() {
    naked_asm!(
        ".set push\n .set noreorder\n .set noat",
        map_and_clear!(),
        "jal k1_fn_03aac\n nop",
        report_and_disable!("0", "252", "0x4924"),
        ".set pop",
    );
}

/// 0x28624: `(args, parse)`: prints the call chain of a stopped program: walks back from the PC, `parse` nonzero takes sp and PC from two numbers in `args` and zero
/// from the saved registers `args` points to; at each frame finds the `daddiu sp,sp,-n` before the PC and the `sd ra` after it, and prints the frame and the call site.
#[inline(never)]
#[unsafe(export_name = "rb_fn_28624")]
#[unsafe(link_section = ".text.fn_28624")]
pub unsafe extern "C" fn print_exception_trace(args: u64, parse: u64) {
    unsafe {
        let (mut sp, mut pc);
        if parse != 0 {
            sp = names::pop_word(args);
            pc = names::pop_word(args);
        } else {
            let ctx = rd64(args);
            pc = rd64(ctx + 272);
            sp = rd64(ctx + 232);
        }
        let mut jb = MaybeUninit::<[u64; 13]>::uninit();
        let mut saved = 0u64;
        if names::set_handler(jb.as_mut_ptr() as u64, &mut saved as *mut u64 as u64) != 0 {
            names::console_printf(pool() + 11904);
            return;
        }
        names::console_printf(pool() + 11936, pool() + 11960);
        let mut i = 0;
        while i < 32 {
            let limit = pc - 40000;
            let mut p = pc;
            let w = loop {
                let w = rd32(p);
                if w >> 16 == 0x67bd && (w & 0xffff) > 0x8000 {
                    break w;
                }
                p -= 4;
                if p == limit {
                    names::console_printf(pool() + 11976);
                    return;
                }
            };
            let mut q = p;
            let mut k = 0;
            let off = loop {
                q += 4;
                let x = rd32(q);
                if x >> 16 == 0xffbf {
                    break x & 0xffff;
                }
                k += 1;
                if k == 32 {
                    names::console_printf(pool() + 12008);
                    return;
                }
            };
            let call = rd64(sp + off as u64).wrapping_sub(8);
            names::console_printf(pool() + 12040, p, call);
            i += 1;
            pc = call;
            sp += 0x10000 - (w & 0xffff) as u64;
        }
        names::set_handler_plain(rd64(&raw const saved as u64));
    }
}

/// The base of the PROM's text block, from SGI's global-pointer table.
#[inline(always)]
unsafe fn pool() -> u64 {
    let v: u64;
    unsafe { asm!("ld {0}, -32552($gp)", out(reg) v, options(nostack, readonly, pure)) };
    v
}
