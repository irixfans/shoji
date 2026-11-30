//! The reset subsystem (see subsystems.tsv): reset-vector slots, entry stubs and restart entries; scenarios are in
//! tools/promdiff/scenarios_ip35_reset1.py (the vector slots and entries, all `naked_asm`: they run with no stack and
//! a slot must `j`, not `jal`), scenarios_ip35_reset_r5.py (the routines in Rust) and scenarios_ip35_reset_h1.py (the restart and
//! exception entries; all `naked_asm` but 0x1540: they run with no stack and park registers in `$k0`, `$k1`, `$s0` and `$s6`) and
//! scenarios_ip35_misc_h5.py (the slave wait loop and the three entries after it).

use core::arch::{asm, naked_asm};

// Most of this file runs from the reset vector with `$sp` zero, where an out-of-line helper would need a frame for `$ra`.
use crate::hw::{rd32_in as rd32, rd64_in as rd64, sync, wr64_in as wr64};

/// `ld gp[slot]`: a pointer the PROM keeps in its global pointer table.
macro_rules! g {
    ($slot:expr) => {{
        let v: u64;
        asm!("ld {v}, {s}($gp)", v = out(reg) v, s = const $slot, options(readonly, nostack, preserves_flags));
        v
    }};
}

unsafe extern "C" {
    fn fn_01580();
    fn fn_50c34();
    fn fn_01940();
    fn fn_05608(level: u64, line: u64, text: u64);
    fn fn_6b594(nasid: u64, cpu: u64, value: u64);
    fn fn_6b934(buf: u64, saved: u64) -> u64;
    fn fn_6b99c(saved: u64);
    fn fn_680cc(fmt: u64, ...) -> u64;
    fn fn_6b5d0() -> u64;
    fn fn_6b530() -> u64;
    fn fn_50be4(byte: u64, slice: u64);
    fn fn_04438() -> u64;
    fn fn_043f0(node: u64, index: u64) -> u64;
}

/// Defines a reset-vector slot that jumps to the routine at `$target`.
macro_rules! slot {
    ($doc:literal, $sym:literal, $sec:literal, $fn:ident, $target:literal) => {
        #[doc = $doc]
        #[unsafe(export_name = $sym)]
        #[unsafe(link_section = $sec)]
        #[unsafe(naked)]
        pub unsafe extern "C" fn $fn() {
            naked_asm!(".set noreorder", ".set noat", concat!("j ", $target), "nop")
        }
    };
}

slot!("0x8: Reset-vector slot 1: jumps to 0x1398.", "rb_fn_00008", ".text.fn_00008", vector_slot_1, "fn_01398");
slot!("0x10: Reset-vector slot 2: jumps to 0x14b4.", "rb_fn_00010", ".text.fn_00010", vector_slot_2, "fn_014b4");
slot!("0x18: Reset-vector slot 3: jumps to 0x1540.", "rb_fn_00018", ".text.fn_00018", vector_slot_3, "fn_01540");
slot!("0x20: Reset-vector slot 4: jumps to 0x14e4.", "rb_fn_00020", ".text.fn_00020", vector_slot_4, "fn_014e4");
slot!("0x28: Reset-vector slot 5: jumps to 0x1fec.", "rb_fn_00028", ".text.fn_00028", vector_slot_5, "fn_01fec");
slot!("0x30: Reset-vector slot 6: jumps to 0x2594.", "rb_fn_00030", ".text.fn_00030", vector_slot_6, "fn_02594");
slot!("0x38: Reset-vector slot 7: jumps to 0x14cc.", "rb_fn_00038", ".text.fn_00038", vector_slot_7, "fn_014cc");
slot!("0x40: Reset-vector slot 8: jumps to 0x14d4.", "rb_fn_00040", ".text.fn_00040", vector_slot_8, "fn_014d4");
slot!("0x48: Reset-vector slot 9: jumps to 0x14dc.", "rb_fn_00048", ".text.fn_00048", vector_slot_9, "fn_014dc");
slot!("0x50: Reset-vector slot 10: jumps to 0x1538.", "rb_fn_00050", ".text.fn_00050", vector_slot_10, "fn_01538");

/// 0x58: Reset-vector slot 11: calls 0x24a0, so that the routine learns from its return address which slot was taken.
#[unsafe(export_name = "rb_fn_00058")]
#[unsafe(link_section = ".text.fn_00058")]
#[unsafe(naked)]
pub unsafe extern "C" fn vector_slot_11() {
    naked_asm!(".set noreorder", ".set noat", "jal fn_024a0", "nop")
}

/// 0x100: The entry stubs, eighty 8-byte slots. Four of them (0x100, 0x200, 0x280, 0x300) jump into 0x1fec and 0x2594;
/// the others call 0x24a0, which tells them apart by its return address.
#[unsafe(export_name = "rb_fn_00100")]
#[unsafe(link_section = ".text.fn_00100")]
#[unsafe(naked)]
pub unsafe extern "C" fn entry_stubs() {
    naked_asm!(
        ".set noreorder",
        ".set noat",
        "j fn_01fec + 472",
        "nop",
        ".rept 31",
        "jal fn_024a0",
        "nop",
        ".endr",
        "j fn_01fec + 716",
        "nop",
        ".rept 15",
        "jal fn_024a0",
        "nop",
        ".endr",
        "j fn_01fec + 960",
        "nop",
        ".rept 15",
        "jal fn_024a0",
        "nop",
        ".endr",
        "j fn_02594 + 256",
        "nop",
        ".rept 15",
        "jal fn_024a0",
        "nop",
        ".endr",
    )
}

/// 0x380: The general exception vector: the first slot jumps into 0x1fec, the other fifteen call 0x24a0.
#[unsafe(export_name = "rb_fn_00380")]
#[unsafe(link_section = ".text.fn_00380")]
#[unsafe(naked)]
pub unsafe extern "C" fn general_exception_vector() {
    naked_asm!(
        ".set noreorder",
        ".set noat",
        "j fn_01fec + 228",
        "nop",
        ".rept 15",
        "jal fn_024a0",
        "nop",
        ".endr",
    )
}

/// 0x1398: The restart entry of slot 1: sets up the processor (0x1580), maps the flash (0x5c54), runs the progress tests
/// (0x1940) and 0x5010, then asks 0x58c34 to load the image named "io7prom". If that returns, it writes progress code 0x82 to this
/// processor's slot, waits half a second, then writes 0 and waits half a second again, for ever. The failure report after
/// the loop (0x5608, then 0x50c34) is never reached.
#[unsafe(export_name = "rb_fn_01398")]
#[unsafe(link_section = ".text.fn_01398")]
#[unsafe(naked)]
pub unsafe extern "C" fn restart_load_io7prom() {
    naked_asm!(
        ".set noreorder",
        ".set noat",
        "jal fn_01580",
        "nop",
        "jal fn_05c54",
        "nop",
        "jal fn_01940",
        "nop",
        "jal fn_05010",
        "nop",
        "lui $a0, 0xc000",
        "daddiu $a0, $a0, 0",
        "dsll $a0, $a0, 0x10",
        "daddiu $a0, $a0, 8137",
        "dsll $a0, $a0, 0x10",
        "daddiu $a0, $a0, -26624",
        "jal fn_58c34",
        "addiu $a1, $zero, 1",
        "ori $s0, $zero, 0x82",
        "lui $k0, 0x9200",
        "dsll $k0, $k0, 0x10",
        "ori $k0, $k0, 0x100",
        "dsll $k0, $k0, 0x10",
        "ori $k0, $k0, 0x20",
        "ld $k1, 0($k0)",
        "lui $k0, 0x9000",
        "dsll $k0, $k0, 0x10",
        "ori $k0, $k0, 0x1000",
        "dsll $k0, $k0, 0x10",
        "ori $k0, $k0, 0xc0",
        "beq $zero, $zero, 1f",
        "dsll $k1, $k1, 0x3",
        "1:",
        "daddu $k0, $k0, $k1",
        "or $k1, $zero, $s0",
        "sd $k1, 0($k0)",
        "lui $a0, 0x7",
        "ori $a0, $a0, 0xa120",
        "jal fn_6b79c",
        "nop",
        "lui $k0, 0x9200",
        "dsll $k0, $k0, 0x10",
        "ori $k0, $k0, 0x100",
        "dsll $k0, $k0, 0x10",
        "ori $k0, $k0, 0x20",
        "ld $k1, 0($k0)",
        "lui $k0, 0x9000",
        "dsll $k0, $k0, 0x10",
        "ori $k0, $k0, 0x1000",
        "dsll $k0, $k0, 0x10",
        "ori $k0, $k0, 0xc0",
        "beq $zero, $zero, 2f",
        "dsll $k1, $k1, 0x3",
        "2:",
        "daddu $k0, $k0, $k1",
        "ori $k1, $zero, 0x0",
        "sd $k1, 0($k0)",
        "lui $a0, 0x7",
        "ori $a0, $a0, 0xa120",
        "jal fn_6b79c",
        "nop",
        "beq $zero, $zero, 2b",
        "nop",
        "addiu $a0, $zero, 0",
        "addiu $a1, $zero, 253",
        "lui $a2, 0xc000",
        "daddiu $a2, $a2, 0",
        "dsll $a2, $a2, 0x10",
        "daddiu $a2, $a2, 8137",
        "dsll $a2, $a2, 0x10",
        "daddiu $a2, $a2, -26616",
        "jal fn_05608",
        "nop",
        "jal fn_50c34",
        "nop",
    )
}

/// 0x14b4: The restart entry of slot 2, for a slave processor: sets up the processor (0x1580), maps the flash (0x5c54)
/// and goes on to the slave's debug-monitor entry (0x4474).
#[unsafe(export_name = "rb_fn_014b4")]
#[unsafe(link_section = ".text.fn_014b4")]
#[unsafe(naked)]
pub unsafe extern "C" fn slave_restart_entry() {
    naked_asm!(
        ".set noreorder",
        ".set noat",
        "jal fn_01580",
        "nop",
        "jal fn_05c54",
        "nop",
        "j fn_04474",
        "nop",
    )
}

/// 0x14cc: Exception trampoline 1: jumps to 0x4854, the next stage of an exception entry.
#[unsafe(export_name = "rb_fn_014cc")]
#[unsafe(link_section = ".text.fn_014cc")]
#[unsafe(naked)]
pub unsafe extern "C" fn exception_trampoline_1() {
    naked_asm!(".set noreorder", ".set noat", "j fn_04854", "nop")
}

/// 0x14d4: Exception trampoline 2: jumps to 0x48d8, the next stage of an exception entry.
#[unsafe(export_name = "rb_fn_014d4")]
#[unsafe(link_section = ".text.fn_014d4")]
#[unsafe(naked)]
pub unsafe extern "C" fn exception_trampoline_2() {
    naked_asm!(".set noreorder", ".set noat", "j fn_048d8", "nop")
}

/// 0x14dc: Exception trampoline 3: jumps to 0x491c, the next stage of an exception entry.
#[unsafe(export_name = "rb_fn_014dc")]
#[unsafe(link_section = ".text.fn_014dc")]
#[unsafe(naked)]
pub unsafe extern "C" fn exception_trampoline_3() {
    naked_asm!(".set noreorder", ".set noat", "j fn_0491c", "nop")
}

/// 0x14e4: The restart entry of slot 4: sets up the processor (0x1580), maps the flash (0x5c54), runs the progress tests
/// (0x1940), sets bits 0x108 of `$f0` and reports through 0x5608 (arguments 0, 253 and the message "Software entry into
/// POD mode from IO7 POD mode"), then 0x50c34 if that returns.
#[unsafe(export_name = "rb_fn_014e4")]
#[unsafe(link_section = ".text.fn_014e4")]
#[unsafe(naked)]
pub unsafe extern "C" fn software_pod_entry() {
    naked_asm!(
        ".set noreorder",
        ".set noat",
        "jal fn_01580",
        "nop",
        "jal fn_05c54",
        "nop",
        "jal fn_01940",
        "nop",
        "dmfc1 $t0, $f0",
        "ori $t0, $t0, 0x108",
        "dmtc1 $t0, $f0",
        "addiu $a0, $zero, 0",
        "addiu $a1, $zero, 253",
        "lui $a2, 0xc000",
        "daddiu $a2, $a2, 0",
        "dsll $a2, $a2, 0x10",
        "daddiu $a2, $a2, 8137",
        "dsll $a2, $a2, 0x10",
        "daddiu $a2, $a2, -26583",
        "jal fn_05608",
        "nop",
        "jal fn_50c34",
        "nop",
    )
}

/// 0x1538: Jumps to the formatted print routine (0x680cc), which answers to our caller. Assembly: a tail jump that
/// passes every argument register on has no Rust form.
#[unsafe(export_name = "rb_fn_01538")]
#[unsafe(link_section = ".text.fn_01538")]
#[unsafe(naked)]
pub unsafe extern "C" fn print_trampoline() {
    naked_asm!(".set noreorder", "j fn_680cc", "nop")
}

/// One assembly line per literal, newline-terminated, so a macro can hand `naked_asm!` several lines as one string.
macro_rules! lines {
    ($($l:literal),+ $(,)?) => { concat!($($l, "\n"),+) };
}

/// Builds the 64-bit address `hi:mid:lo` (three 16-bit pieces after the high word `hi`) in `$r` the way the PROM does.
macro_rules! make_addr {
    ($r:literal, $hi:literal, $mid:literal, $lo:literal) => {
        concat!(
            "lui ", $r, ", ", $hi, "\n",
            "dsll ", $r, ", ", $r, ", 0x10\n",
            "ori ", $r, ", ", $r, ", ", $mid, "\n",
            "dsll ", $r, ", ", $r, ", 0x10\n",
            "ori ", $r, ", ", $r, ", ", $lo, "\n"
        )
    };
}

/// Puts the address of the flash byte `$off` (a string in the data after the code) in `$r` through the mapped window.
macro_rules! flash_text {
    ($r:literal, $off:literal) => {
        concat!(
            "lui ", $r, ", 0xc000\n",
            "daddiu ", $r, ", ", $r, ", 0\n",
            "dsll ", $r, ", ", $r, ", 0x10\n",
            "daddiu ", $r, ", ", $r, ", (0x1fc0 + ((", $off, " + 0x8000) >> 16))\n",
            "dsll ", $r, ", ", $r, ", 0x10\n",
            "daddiu ", $r, ", ", $r, ", ((", $off, " & 0xffff) - ((", $off, " & 0x8000) << 1))\n"
        )
    };
}

/// The head of an exception entry, which runs with no stack: sets Status bits 0x24000002, logs Cause, EPC and BadVAddr to the
/// local register at `0x9200_0000_0100_0020`, hands over to a handler parked in `$f2` or `$f1` if there is one, else parks the
/// registers (0x5390), sets bit 40 of the node register at `+0x1608008` and maps the flash (0x5c54).
macro_rules! exception_entry_head {
    () => {
        concat!(
            lines!(
                "mfc0 $k0, $12",
                "lui $k1, 0x2400",
                "ori $k1, $k1, 2",
                "or $k0, $k0, $k1",
                "mtc0 $k0, $12"
            ),
            make_addr!("$k0", "0x9200", "0x100", "0x20"),
            lines!(
                "mfc0 $k1, $13",
                "sd $k1, 0($k0)",
                "dmfc0 $k1, $14",
                "sd $k1, 0($k0)",
                "dmfc0 $k1, $8",
                "sd $k1, 0($k0)",
                "dmfc1 $k0, $f2",
                "dmtc1 $zero, $f2",
                "beqz $k0, 1f",
                "nop",
                "jr $k0",
                "nop",
                "1:",
                "dmtc1 $ra, $f31",
                "dmfc1 $k0, $f1",
                "beqz $k0, 2f",
                "nop",
                "move $a0, $k0",
                "mfc0 $k0, $12",
                "ori $k0, $k0, 2",
                "xori $k0, $k0, 2",
                "mtc0 $k0, $12",
                "j fn_6b8f4",
                "addiu $a1, $zero, 1",
                "2:",
                "jal fn_05390",
                "nop"
            ),
            make_addr!("$at", "0x9200", "0x160", "0x8008"),
            lines!("ld $k1, 0($at)", "addiu $k0, $zero, 1", "dsll32 $k0, $k0, 8", "or $k1, $k1, $k0"),
            make_addr!("$at", "0x9200", "0x160", "0x8008"),
            lines!("sd $k1, 0($at)", "jal fn_05c54", "nop")
        )
    };
}

/// A whole entry: the head, then the common handler (0x1f64) with `$code` in `$a0` and the flash text at `$off` in `$a1`.
macro_rules! exception_entry {
    ($code:literal, $off:literal) => {
        concat!(
            exception_entry_head!(),
            flash_text!("$a1", $off),
            "addiu $a0, $zero, ", $code, "\n",
            lines!("j fn_01a24 + 1344", "nop")
        )
    };
}

/// 0x1540: The restart entry of slot 3: sets up the processor (0x1580), runs the progress tests (0x1940) and reports the
/// software entry into POD mode through 0x5608 (arguments 0 and 253), then 0x50c34 if that returns. No flash map, unlike 0x14e4.
/// Assembly: 0x50c34 returns but SGI's code ends after the call, and no Rust signature gives that shape without a frame.
#[unsafe(export_name = "rb_fn_01540")]
#[unsafe(link_section = ".text.fn_01540")]
#[unsafe(naked)]
pub unsafe extern "C" fn software_pod_entry_slot_3() {
    naked_asm!(
        ".set noreorder",
        "jal fn_01580",
        "nop",
        "jal fn_01940",
        "nop",
        "addiu $a0, $zero, 0",
        "addiu $a1, $zero, 253",
        "lui $a2, 0xc000",
        "daddiu $a2, $a2, 0",
        "dsll $a2, $a2, 0x10",
        "daddiu $a2, $a2, 8137",
        "dsll $a2, $a2, 0x10",
        "daddiu $a2, $a2, -26536",
        "jal fn_05608",
        "nop",
        "jal fn_50c34",
        "nop",
    )
}

/// 0x1fec: The restart entry of slot 5 and the first four exception entries. The start flashes progress code 0x8f on and off in
/// this processor's slot (half a second each, 0x6b79c) for ever; the code after the loop (reached by jump only) sets up the
/// processor, reports that POD mode was entered after flashing the LEDs and disables the processor. The entries at +228, +472,
/// +716 and +960 are the general, ECC, TLB refill and XTLB refill exceptions (codes 0xf2 to 0xf5).
#[unsafe(export_name = "rb_fn_01fec")]
#[unsafe(link_section = ".text.fn_01fec")]
#[unsafe(naked)]
pub unsafe extern "C" fn led_flash_and_exception_entries() {
    naked_asm!(
        ".set noreorder",
        ".set noat",
        "ori $s0, $zero, 0x8f",
        make_addr!("$k0", "0x9200", "0x100", "0x20"),
        "ld $k1, 0($k0)",
        make_addr!("$k0", "0x9000", "0x1000", "0xc0"),
        lines!(
            "b 1f",
            "dsll $k1, $k1, 3",
            "1:",
            "daddu $k0, $k0, $k1",
            "or $k1, $zero, $s0",
            "sd $k1, 0($k0)",
            "lui $a0, 7",
            "ori $a0, $a0, 0xa120",
            "jal fn_6b79c",
            "nop"
        ),
        make_addr!("$k0", "0x9200", "0x100", "0x20"),
        "ld $k1, 0($k0)",
        make_addr!("$k0", "0x9000", "0x1000", "0xc0"),
        lines!(
            "b 2f",
            "dsll $k1, $k1, 3",
            "2:",
            "daddu $k0, $k0, $k1",
            "ori $k1, $zero, 0",
            "sd $k1, 0($k0)",
            "lui $a0, 7",
            "ori $a0, $a0, 0xa120",
            "jal fn_6b79c",
            "nop",
            "b 2b",
            "nop",
            "jal fn_01580",
            "nop",
            "addiu $a0, $zero, 0",
            "addiu $a1, $zero, 253"
        ),
        flash_text!("$a2", 0x8994c),
        lines!("jal fn_05608", "nop", "jal fn_50c34", "nop"),
        exception_entry!(0xf2, 0x89972),
        exception_entry!(0xf3, 0x89984),
        exception_entry!(0xf4, 0x89992),
        exception_entry!(0xf5, 0x899a7),
    )
}

/// 0x24a0: The entry for an unimplemented exception (code 0xf6); every vector slot and stub with no handler of its own calls it.
#[unsafe(export_name = "rb_fn_024a0")]
#[unsafe(link_section = ".text.fn_024a0")]
#[unsafe(naked)]
pub unsafe extern "C" fn unimplemented_exception_entry() {
    naked_asm!(".set noreorder", ".set noat", exception_entry!(0xf6, 0x899bd))
}

/// 0x2594: The entry for a bevRePod exception (it reports through 0x5608 and disables the processor after the common head), and
/// at +256 the entry for the cache error and system interface error exceptions: both are code 0xf7 and differ in the message,
/// which Config bits 31 and 30 choose.
#[unsafe(export_name = "rb_fn_02594")]
#[unsafe(link_section = ".text.fn_02594")]
#[unsafe(naked)]
pub unsafe extern "C" fn bev_repod_and_error_entries() {
    naked_asm!(
        ".set noreorder",
        ".set noat",
        exception_entry_head!(),
        lines!("addiu $a0, $zero, 0", "addiu $a1, $zero, 253"),
        flash_text!("$a2", 0x899d5),
        lines!("jal fn_05608", "nop", "jal fn_50c34", "nop"),
        exception_entry_head!(),
        lines!(
            "mfc0 $a0, $27",
            "addiu $a1, $zero, 3",
            "dsll $a1, $a1, 0x1e",
            "and $a0, $a0, $a1",
            "addiu $a1, $zero, 3",
            "dsll $a1, $a1, 0x1e",
            "beq $a0, $a1, 3f",
            "nop"
        ),
        flash_text!("$a1", 0x899f2),
        lines!("addiu $a0, $zero, 0xf7", "j fn_01a24 + 1344", "nop", "3:"),
        flash_text!("$a1", 0x89a08),
        lines!("addiu $a0, $zero, 0xf7", "j fn_01a24 + 1344", "nop"),
    )
}

/// 0x518c: Maps the flash (0x5ce0), points `$sp` into the flash window at this processor's slice of the stack area (the slot
/// number from the local register at `0x9200_0000_0100_0020`, shifted left 15, plus 0x8000), hands the node and slot
/// to 0x3ac8 and 0x68f48 (the high byte of the register at `0x9200_0000_0160_0000`), clears bits 1 and 18 of `$f0`
/// and returns through `$s6`, which keeps the caller's address because `$ra` is used by the calls.
#[unsafe(export_name = "rb_fn_0518c")]
#[unsafe(link_section = ".text.fn_0518c")]
#[unsafe(naked)]
pub unsafe extern "C" fn set_boot_stack_and_clear_pod_flags() {
    naked_asm!(
        ".set noreorder",
        ".set noat",
        lines!("move $s6, $ra", "jal fn_05ce0", "nop"),
        lines!(
            "lui $at, 0x9200",
            "dsll $at, $at, 0x10",
            "ori $at, $at, 0x100",
            "lui $v0, 0xc000",
            "dsll $at, $at, 0x10",
            "ori $at, $at, 0x20",
            "dsll $v0, $v0, 0x10",
            "ld $v1, 0($at)",
            "ori $at, $zero, 0x8000",
            "ori $v0, $v0, 0x1fde",
            "dsll $v1, $v1, 0xf",
            "dsll $v0, $v0, 0x10",
            "daddu $sp, $v0, $v1",
            "jal fn_6b5d0",
            "daddu $sp, $sp, $at",
            "lui $at, 0x9000",
            "dsll $at, $at, 0x10",
            "ori $at, $at, 0x20e",
            "dsll32 $v0, $v0, 1",
            "dsll $at, $at, 0x10",
            "daddu $a0, $v0, $at"
        ),
        make_addr!("$at", "0x9200", "0x100", "0x20"),
        lines!(
            "ld $v1, 0($at)",
            "dsll $v1, $v1, 0xb",
            "jal fn_03ac8",
            "daddu $a0, $a0, $v1",
            "lui $a1, 0x9200",
            "addiu $at, $zero, 255",
            "dsll $a1, $a1, 0x10",
            "ori $a1, $a1, 0x160",
            "dsll32 $at, $at, 0",
            "dsll $a1, $a1, 0x10",
            "ld $a1, 0($a1)"
        ),
        "and $a1, $a1, $at",
        lines!("jal fn_68f48"),
        "dsrl32 $a1, $a1, 0",
        lines!(
            "dmfc1 $v0, $f0",
            "addiu $at, $zero, -3",
            "and $v0, $v0, $at",
            "lui $at, 0xfffb",
            "ori $at, $at, 0xffff",
            "and $v0, $v0, $at",
            "dmtc1 $v0, $f0",
            "jr $s6",
            "nop"
        ),
    )
}

/// 0x43f0: The address in node `node`'s window (0x9600_0000_0000_0000 plus the node number shifted left 33) of entry
/// `index` of the table whose base is at +0x2008 and entry size at +0x2028 of the window.
/// SGI's registers: frameless callers in assembly keep values in every register but `$v0`, `$v1`, `$t1` and `$t2`.
#[unsafe(export_name = "rb_fn_043f0")]
#[unsafe(link_section = ".text.fn_043f0")]
#[unsafe(naked)]
pub unsafe extern "C" fn node_table_entry(_node: u64, _index: u64) -> u64 {
    naked_asm!(
        ".set noreorder",
        ".set noat",
        "dsll32 $t1, $a0, 0x1",
        "addiu $v1, $zero, 75",
        "dsll32 $v1, $v1, 0x19",
        "or $v0, $t1, $v1",
        "addiu $v1, $zero, 8192",
        "or $v0, $v0, $v1",
        "ld $t2, 40($v0)",
        "mult $t2, $a1",
        "mflo $t2",
        "nop",
        "ld $v0, 8($v0)",
        "daddu $v0, $v0, $t2",
        "addiu $v1, $zero, 75",
        "dsll32 $v1, $v1, 0x19",
        "or $v0, $v0, $v1",
        "or $v0, $v0, $t1",
        "jr $ra",
        "nop",
    )
}

/// 0x50be4: Clears the doubleword at +80 of processor `cpu`'s register pair on node `nasid` (bit 0 of `cpu` picks the
/// doubleword of the pair, bit 1 which of two windows), then stores 134 in the processor's slot (0x6b594).
#[unsafe(export_name = "rb_fn_50be4")]
#[unsafe(link_section = ".text.fn_50be4")]
#[inline(never)]
pub unsafe extern "C" fn clear_cpu_register_and_mark_slot(nasid: u64, cpu: u64) {
    unsafe {
        let node = (nasid << 33).wrapping_add((cpu & 1) << 3);
        let window = if (cpu << 62) as i64 >= 0 { g!(-32680) } else { g!(-32536) };
        wr64(node.wrapping_add(window) + 80, 0);
        fn_6b594(nasid, cpu, 134);
    }
}

/// 0x2dbec: The address the load or store that trapped uses, from the saved registers in `ctx` (general register n at +8n, Cause
/// at +264, EPC at +272): reads the instruction at EPC (+4 when Cause bit 31 is set) under the fault catcher (0x6b934, 0x6b99c)
/// and gives register `rs` plus the sign-extended low 16 bits of it, or 0 when its opcode is below 26 or the read faults.
#[unsafe(export_name = "rb_fn_2dbec")]
#[unsafe(link_section = ".text.fn_2dbec")]
#[inline(never)]
pub unsafe extern "C" fn trap_address(ctx: u64) -> u64 {
    unsafe {
        let mut jb = core::mem::MaybeUninit::<[u64; 13]>::uninit();
        let mut saved = 0u64;
        if fn_6b934(jb.as_mut_ptr() as u64, &mut saved as *mut u64 as u64) != 0 {
            fn_6b99c(crate::hw::sgi_read(&saved));
            return 0;
        }
        let pc = if rd64(ctx + 264) & 0x8000_0000 == 0 { rd64(ctx + 272) } else { rd64(ctx + 272) + 4 };
        let w = crate::hw::rd32(pc);
        fn_6b99c(crate::hw::sgi_read(&saved));
        if (w >> 26) < 26 {
            return 0;
        }
        let rs = ((w >> 21) & 31) as u64;
        rd64(ctx + rs * 8).wrapping_add(w as u16 as i16 as i64 as u64)
    }
}

/// 0x50c34: Clears the bit for this processor's slice (0x10 shifted by the word at the register the table holds at slot -32688) in
/// the register at slot -32072, prints that the processor is permanently disabled, then hands the local byte (0x6b5d0) and slice
/// number (0x6b530) to 0x50be4.
#[unsafe(export_name = "rb_fn_50c34")]
#[unsafe(link_section = ".text.fn_50c34")]
#[inline(never)]
pub unsafe extern "C" fn disable_local_cpu_permanently() {
    unsafe {
        let reg = g!(-32072);
        let old = rd64(reg);
        let slice = rd64(g!(-32688));
        // sllv and nor, as SGI's, keep the 32-bit shift's sign extension without the compiler's extra canonicalising shifts.
        let keep: u64;
        asm!("li {k}, 16", "sllv {k}, {k}, {s}", "nor {k}, {k}, $zero", k = out(reg) keep, s = in(reg) slice, options(pure, nomem, nostack));
        let pool = g!(-28944);
        wr64(reg, old & keep);
        fn_680cc(pool + 27168);
        let byte = fn_6b5d0();
        fn_50be4(byte, fn_6b530());
    }
}

/// 0x525c: The restart after the boot stack set-up: clears bit 4 of `$f6`, maps the flash (0x5c54), clears the instruction and
/// secondary cache tags (0x2ef0, 0x2f80, 0x2ffc), enters the uncached window with the node number from the register at
/// `0x9200_0000_0160_0000` (0x5dd8), points `$sp` into the flash window at this processor's slice of the stack area (as 0x518c does),
/// hands the node and slot to 0x3ac8 and 0x68f48, clears bits 1 and 18 of `$f0` and returns through `$s6`, which keeps the
/// caller's address because the calls use `$ra`.
#[unsafe(export_name = "rb_fn_0525c")]
#[unsafe(link_section = ".text.fn_0525c")]
#[unsafe(naked)]
pub unsafe extern "C" fn restart_with_cleared_caches() {
    naked_asm!(
        ".set noreorder",
        ".set noat",
        lines!(
            "dmfc1 $v0, $f6",
            "addiu $at, $zero, -65",
            "move $s6, $ra",
            "ori $v0, $v0, 0x10",
            "and $v0, $v0, $at",
            "dmtc1 $v0, $f6",
            "jal fn_05c54",
            "nop",
            "jal fn_02ef0",
            "nop",
            "jal fn_02f80",
            "nop",
            "jal fn_02ffc",
            "nop",
            "lui $a0, 0x9200",
            "addiu $at, $zero, 255",
            "dsll $a0, $a0, 0x10",
            "ori $a0, $a0, 0x160",
            "dsll32 $at, $at, 0",
            "dsll $a0, $a0, 0x10",
            "ld $a0, 0($a0)"
        ),
        "and $a0, $a0, $at",
        lines!("jal fn_05dd8"),
        "dsrl32 $a0, $a0, 0",
        lines!(
            "lui $at, 0x9200",
            "dsll $at, $at, 0x10",
            "ori $at, $at, 0x100",
            "lui $v0, 0xc000",
            "dsll $at, $at, 0x10",
            "ori $at, $at, 0x20",
            "dsll $v0, $v0, 0x10",
            "ld $v1, 0($at)",
            "ori $at, $zero, 0x8000",
            "ori $v0, $v0, 0x1fde",
            "dsll $v1, $v1, 0xf",
            "dsll $v0, $v0, 0x10",
            "daddu $sp, $v0, $v1",
            "jal fn_6b5d0",
            "daddu $sp, $sp, $at",
            "lui $at, 0xa800",
            "dsll $at, $at, 0x10",
            "ori $at, $at, 0x20e",
            "dsll32 $v0, $v0, 1",
            "dsll $at, $at, 0x10",
            "daddu $a0, $v0, $at",
            "lui $at, 0x9200",
            "dsll $at, $at, 0x10",
            "ori $at, $at, 0x100",
            "dsll $at, $at, 0x10",
            "ori $at, $at, 0x20",
            "ld $v1, 0($at)",
            "dsll $v1, $v1, 0xb",
            "jal fn_03ac8",
            "daddu $a0, $a0, $v1",
            "lui $a1, 0x9200",
            "addiu $at, $zero, 255",
            "dsll $a1, $a1, 0x10",
            "ori $a1, $a1, 0x160",
            "dsll32 $at, $at, 0",
            "dsll $a1, $a1, 0x10",
            "ld $a1, 0($a1)"
        ),
        "and $a1, $a1, $at",
        lines!("jal fn_68f48"),
        "dsrl32 $a1, $a1, 0",
        lines!(
            "dmfc1 $v0, $f0",
            "addiu $at, $zero, -3",
            "and $v0, $v0, $at",
            "lui $at, 0xfffb",
            "ori $at, $at, 0xffff",
            "and $v0, $v0, $at",
            "dmtc1 $v0, $f0",
            "jr $s6",
            "nop"
        ),
    )
}

/// 0x5380: Sets the coprocessor 1 usable and FR bits of Status (0x24000000) and runs on into 0x5390, which loads the floating-point
/// registers from the general registers.
#[unsafe(export_name = "rb_fn_05380")]
#[unsafe(link_section = ".text.fn_05380")]
#[unsafe(naked)]
pub unsafe extern "C" fn enable_float_registers_in_status() {
    naked_asm!(
        ".set noreorder",
        ".set noat",
        lines!("mfc0 $k0, $12", "lui $k1, 0x2400", "or $k0, $k0, $k1", "mtc0 $k0, $12"),
    )
}

/// 0x5608: Reports a fatal reset: `level`, `line` and `text` are parked in `$s0` to `$s2` and the caller's address in `$s3`, with
/// no stack. It sets Status, `$gp`, marks this processor's slot of the progress table (0x9000_0000_1000_00c0 plus the slot
/// shifted left 3) with 0x23 and starts the timer (0x6b600). With level 0 it sets up the cached stack (0x5010), with 1 the boot
/// stack (0x518c), with 2 the restart (0x525c); any other level is negated. Then it reports through 0x43d70.
#[unsafe(export_name = "rb_fn_05608")]
#[unsafe(link_section = ".text.fn_05608")]
#[unsafe(naked)]
pub unsafe extern "C" fn fatal_reset_entry(_level: u64, _line: u64, _text: u64) {
    naked_asm!(
        ".set noreorder",
        ".set noat",
        lines!(
            "lui $gp, 0xc000",
            "daddiu $gp, $gp, 0",
            "dsll $gp, $gp, 0x10",
            "daddiu $gp, $gp, 8151",
            "dsll $gp, $gp, 0x10",
            "daddiu $gp, $gp, -2240",
            "mfc0 $s0, $12",
            "lui $v0, 0x2440",
            "ori $v0, $v0, 0x7c80",
            "mtc0 $v0, $12",
            "move $s0, $a0",
            "move $s1, $a1",
            "move $s2, $a2",
            "move $s3, $ra",
        ),
        make_addr!("$k0", "0x9200", "0x100", "0x20"),
        lines!("ld $k1, 0($k0)"),
        make_addr!("$k0", "0x9000", "0x1000", "0xc0"),
        lines!(
            "b 2f",
            "dsll $k1, $k1, 3",
            "2:",
            "daddu $k0, $k0, $k1",
            "addiu $k1, $zero, 0x23",
            "sd $k1, 0($k0)",
            "jal fn_6b600",
            "nop",
            "bnez $s0, 3f",
            "nop",
            "jal fn_05010",
            "nop",
            "b 6f",
            "nop",
            "3:",
            "addiu $at, $zero, 1",
            "bne $s0, $at, 4f",
            "nop",
            "jal fn_0518c",
            "nop",
            "b 6f",
            "nop",
            "4:",
            "addiu $at, $zero, 2",
            "bne $s0, $at, 5f",
            "nop",
            "jal fn_0525c",
            "nop",
            "b 6f",
            "nop",
            "5:",
            "neg $s0, $s0",
            "6:",
            "move $a0, $s0",
            "move $a1, $s1",
            "move $a2, $s2",
            "jal fn_43d70",
            "move $a3, $s3",
        ),
    )
}

/// The node's local registers; +0x20 is this processor's slot number.
const LOCAL: u64 = 0x9200_0000_0100_0000;
/// Marks a launch block that holds a request.
const LAUNCH_MAGIC: u64 = 0xADDB_EAD2_ADDB_EAD3;

/// Writes `code` to this processor's entry of the progress table (0x9000_0000_1000_00c0 plus the slot shifted left 3).
#[inline(always)]
unsafe fn progress(code: u64) {
    unsafe { wr64(0x9000_0000_1000_00C0u64.wrapping_add(rd64(LOCAL + 0x20) << 3), code) }
}

/// Bit `n` of the 128 bits at +0x98 and +0xa0 of the local registers.
#[inline(always)]
unsafe fn local_bit(n: u64) -> bool {
    unsafe { (rd64(LOCAL + if (n as i64) < 64 { 0x98 } else { 0xA0 }) >> (n & 63)) & 1 != 0 }
}

/// 0x4474: The slave processor's wait loop; it never returns. It sets up this processor's launch block (0x4438: magic, then
/// eight zero doublewords), then alternates the progress codes 0x45 and 0 between polls of its local register bit (slot number
/// plus 10) for 20000 rounds each. A set bit, or a request in the block, runs the request: the entry (+16) must equal the
/// complement at +24 and the stack (+40) and `$gp` (+48) replace the current ones when set. The entry is called with the
/// argument at +32 and the loop starts again when it returns. While waiting, when the bits for slot + 16 and slot + 14 are
/// both set and the table word of this node says 3, it sets bit 15 of `$f0` and reports (0x5608). Calls and restarts are
/// assembly that names only the registers 0x4438 and 0x43f0 use (`$2` to `$5`, `$13`, `$14`): the processor comes here with `$sp` zero,
/// so the function must keep no frame, which a value held in a saved register across a call would force.
#[unsafe(export_name = "rb_fn_04474")]
#[unsafe(link_section = ".text.fn_04474")]
#[inline(never)]
pub unsafe extern "C" fn slave_wait_and_run() -> ! {
    unsafe {
        let blk: u64;
        asm!(
            ".set push", ".set noreorder", "jal {f}", "nop", ".set pop", f = sym fn_04438, lateout("$2") blk,
            out("$3") _, out("$4") _, out("$5") _, out("$13") _, out("$14") _,
        );
        let me = (rd64(LOCAL + 0x20) & 1) + 10;
        wr64(LOCAL + 0x90, me);
        sync();
        wr64(blk, LAUNCH_MAGIC);
        let mut i = 1;
        while i < 10 {
            wr64(blk + i * 8, 0);
            i += 1;
        }
        let mut code = 0x45u64;
        loop {
            progress(code);
            let mut left = 20000;
            let mut asked = false;
            loop {
                if local_bit(me) {
                    asked = true;
                    break;
                }
                left -= 1;
                if left == 0 {
                    break;
                }
            }
            if asked || rd64(blk + 8) != 0 {
                break;
            }
            if local_bit((rd64(LOCAL + 0x20) & 1) + 16) && local_bit((rd64(LOCAL + 0x20) & 1) + 14) {
                let node = (rd64(0x9200_0000_0160_0000) >> 32) & 0xFF;
                let slot = rd64(LOCAL + 0x20);
                let word = rd32((node << 33).wrapping_add(0x9600_0000_020D_F210).wrapping_add(slot << 2)) as i32;
                wr64(LOCAL + 0x90, (slot & 1) + 14);
                if word == 3 {
                    let f0 = crate::dmfc1!("0");
                    asm!("dmtc1 {v}, $f0", v = in(reg) f0 | 0x8000, options(nomem, nostack));
                    asm!(
                        ".set push", ".set noreorder", "jal {f}", "nop", ".set pop",
                        f = sym fn_05608, in("$4") 0u64, in("$5") 0xFDu64, in("$6") 0xC000_0000_1FC8_A228u64, options(noreturn),
                    );
                }
            }
            code ^= 0x45;
        }
        progress(0x46);
        if rd64(blk) != LAUNCH_MAGIC || rd64(blk + 8) == 0 {
            restart();
        }
        let entry = rd64(blk + 16);
        let check = rd64(blk + 24);
        wr64(blk + 24, 0);
        if check.wrapping_add(entry) != u64::MAX {
            restart();
        }
        progress(0x47);
        let sp = rd64(blk + 40);
        let gp = rd64(blk + 48);
        let arg = rd64(blk + 32);
        asm!(
            ".set push",
            ".set noreorder",
            "beqz $2, 1f",
            "nop",
            "move $sp, $2",
            "1:",
            "beqz $3, 2f",
            "nop",
            "move $gp, $3",
            "2:",
            "jalr $25",
            "nop",
            // progress code 0x48, written here because nothing may be held across the call
            "dli $8, 0x9200000001000020",
            "ld $8, 0($8)",
            "dsll $8, $8, 3",
            "dli $9, 0x90000000100000c0",
            "daddu $9, $9, $8",
            "li $8, 0x48",
            "sd $8, 0($9)",
            "j {f}",
            "nop",
            ".set pop",
            f = sym slave_wait_and_run, in("$2") sp, in("$3") gp, in("$4") arg, in("$25") entry, options(noreturn),
        );
    }
}

/// Starts the wait loop again from its first instruction.
#[inline(always)]
unsafe fn restart() -> ! {
    unsafe { asm!(".set push", ".set noreorder", "j {f}", "nop", ".set pop", f = sym slave_wait_and_run, options(noreturn)) }
}

/// Calls 0x43f0 for `node` and `cpu` and gives the block and the return address of our caller, parked in `$24` across the call. Only the
/// registers 0x43f0 uses (`$2`, `$3`, `$13`, `$14`) are declared lost and `$ra` is not restored, so the entries below need no frame and leave
/// through `leave`, as SGI's do.
#[inline(always)]
unsafe fn launch_block(node: u64, cpu: u64) -> (u64, u64) {
    unsafe {
        let (blk, ra): (u64, u64);
        asm!(
            ".set push", ".set noreorder", "move $24, $31", "jal {f}", "nop", ".set pop",
            f = sym fn_043f0, inout("$4") node => _, in("$5") cpu, lateout("$2") blk, lateout("$24") ra, out("$3") _, out("$13") _,
            out("$14") _,
        );
        (blk, ra)
    }
}

/// Returns `value` to the address `ra` that `launch_block` kept.
#[inline(always)]
unsafe fn leave(ra: u64, value: u64) -> ! {
    unsafe {
        asm!(".set push", ".set noreorder", "jr {ra}", "move $2, {v}", ".set pop", ra = in(reg) ra, v = in(reg) value, options(noreturn));
    }
}

/// `leave` with a constant, set in the return's delay slot.
#[inline(always)]
unsafe fn leave_const<const V: i64>(ra: u64) -> ! {
    unsafe {
        asm!(".set push", ".set noreorder", "jr {ra}", "daddiu $2, $0, {v}", ".set pop", ra = in(reg) ra, v = const V, options(noreturn));
    }
}

/// 0x4854: Posts a request to processor `cpu` (0 to 3) of node `node`: its launch block (0x43f0) gets the entry `entry`, its
/// complement, the argument `arg`, the stack `sp` and `$gp` `gp`, then the pending word is set to 1. Then it writes
/// 0x100 plus 10 plus the low bit of `cpu` to the doubleword at +0x90 of the node's register window (0x9200_0000_0180_0000 plus
/// the node shifted left 33, and 0x200000 when bit 1 of `cpu` is set), which raises the processor's local bit. Returns the
/// word written.
#[unsafe(export_name = "rb_fn_04854")]
#[unsafe(link_section = ".text.fn_04854")]
#[inline(never)]
pub unsafe extern "C" fn launch_slave_task(node: u64, cpu: u64, entry: u64, arg: u64, sp: u64, gp: u64) -> u64 {
    unsafe {
        let (blk, ra) = launch_block(node, cpu);
        wr64(blk + 16, entry);
        wr64(blk + 24, !entry);
        wr64(blk + 32, arg);
        wr64(blk + 40, sp);
        wr64(blk + 48, gp);
        wr64(blk + 8, 1);
        let word = ((cpu & 1) + 10) | 0x100;
        let window = (node << 33).wrapping_add(if cpu & 2 != 0 { 0x20_0000 } else { 0 });
        wr64(window.wrapping_add(0x9200_0000_0180_0000) + 0x90, word);
        leave(ra, word)
    }
}

/// 0x48d8: Waits for processor `cpu` of node `node` to finish the request it was given: up to `tries` rounds of a 10000-count
/// busy loop each time its launch block's pending word (+8) is still set. Returns 0 when the word is clear and -1 when the rounds run out.
#[unsafe(export_name = "rb_fn_048d8")]
#[unsafe(link_section = ".text.fn_048d8")]
#[inline(never)]
pub unsafe extern "C" fn wait_for_slave_task(node: u64, cpu: u64, tries: u64) -> i64 {
    unsafe {
        let (blk, ra) = launch_block(node, cpu);
        let mut left = tries;
        loop {
            if rd64(blk + 8) == 0 {
                leave_const::<0>(ra);
            }
            // SGI's count loop, two instructions a round (10001 rounds): it is the delay, so its length stays.
            asm!(".set push", ".set noreorder", "2: bnez {c}, 2b", "addiu {c}, {c}, -1", ".set pop", c = inout(reg) 10000u64 => _, options(nomem, nostack));
            left = left.wrapping_sub(1);
            if left == 0 {
                leave_const::<-1>(ra);
            }
        }
    }
}

/// 0x491c: The state of processor `cpu`'s request on node `node`: 1 while the launch block's check word (+24) is set (not
/// taken yet), else 2 while the pending word (+8) is set (running), else 0.
#[unsafe(export_name = "rb_fn_0491c")]
#[unsafe(link_section = ".text.fn_0491c")]
#[inline(never)]
pub unsafe extern "C" fn slave_task_state(node: u64, cpu: u64) -> u64 {
    unsafe {
        let (blk, ra) = launch_block(node, cpu);
        let state = if rd64(blk + 24) != 0 {
            1
        } else if rd64(blk + 8) != 0 {
            2
        } else {
            0
        };
        leave(ra, state)
    }
}
