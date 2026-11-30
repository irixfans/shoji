//! hub subsystem. Offsets of every function: subsystems.tsv.

#![allow(dead_code, unused_unsafe)]

use crate::names;
use core::arch::{asm, naked_asm};
use core::mem::MaybeUninit;
use crate::hw::{rd16, rd32, rd64, rd8, wr32, wr64};

/// `$r` = Hub address `win` + `off`.
macro_rules! hub {
    ($r:literal, $win:ident, $off:ident) => {
        concat!(
            "lui ", $r, ",0x9200\n dsll ", $r, ",", $r, ",16\n ori ", $r, ",", $r, ",", win!($win), "\n dsll ", $r,
            ",", $r, ",16\n ori ", $r, ",", $r, ",", off!($off), "\n"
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

/// Reserve `$n` doublewords of frame so a callee's stack slots land where they do under SGI's code.
macro_rules! pad_frame {
    ($n:expr) => {
        let mut pad = MaybeUninit::<[u64; $n]>::uninit();
        unsafe { asm!("/* {0} */", in(reg) pad.as_mut_ptr(), options(nostack)) };
    };
}

/// A constant loaded where it is used, so the compiler holds no callee-saved register for it across a call.
macro_rules! k {
    ($v:expr) => {{
        let r: u64;
        unsafe { asm!("dli {r}, {v}", r = out(reg) r, v = const (($v) as u64 as i64), options(nostack, preserves_flags)) };
        r
    }};
}

/// The 64-bit entry at `$off` in SGI's gp-relative flash table (no side effect). SGI loads every
/// register address and string base this way; so do we, to stay near its sizes.
macro_rules! slot {
    ($off:expr) => {{
        let v: u64;
        unsafe { asm!("ld {v}, {o}($gp)", v = out(reg) v, o = const $off, options(pure, readonly, nostack)) };
        v
    }};
}

/// `ld` from SGI's global-pointer table, which holds every register address and string base.
macro_rules! got {
    ($slot:expr) => {{
        let v: u64;
        unsafe {
            asm!("ld {v}, {s}($gp)", v = out(reg) v, s = const $slot,
                 options(readonly, nostack, preserves_flags))
        };
        v
    }};
}

/// A call with one instruction in its delay slot, as SGI writes it: a fault there reports Cause.BD and
/// the call as EPC. `$r12` and `$r13` are the delay instruction's registers. Returns `$v0`.
macro_rules! jal_delay {
    ($target:literal, $delay:literal, $a0:expr, $a1:expr, $r12:expr, $r13:expr) => {{
        let v0: u64;
        asm!(concat!(".set push\n.set noreorder\njal ", $target, "\n", $delay, "\n.set pop"),
            inout("$4") $a0 => _, inout("$5") $a1 => _, inout("$12") $r12 => _, inout("$13") $r13 => _,
            lateout("$2") v0, out("$3") _, out("$6") _, out("$7") _, out("$8") _, out("$9") _, out("$10") _,
            out("$11") _, out("$14") _, out("$15") _, out("$24") _, out("$25") _,
            options(nostack));
        v0
    }};
}

/// `ld` from SGI's global-pointer table: slot offsets from `$gp`, each commented with the value the
/// image holds there.
macro_rules! got_m {
    ($slot:expr) => {{
        let v: u64;
        unsafe {
            asm!("ld {v}, {s}($gp)", v = out(reg) v, s = const $slot,
                 options(readonly, nostack, preserves_flags))
        };
        v
    }};
}

/// Lower the stack pointer so it sits where SGI's frame of that function put it: callees then see the
/// same stack addresses SGI's did, and the uninitialised stack words they read hold what they held for
/// SGI. The compiler's own frame (saved registers) stays above; what the body keeps in memory lives at
/// `fb!()` (the lowered stack pointer) plus an offset. Every exit must run `sgi_frame_end!` with the
/// same size.
macro_rules! sgi_frame {
    ($pad:literal) => {
        asm!(concat!("daddiu $sp, $sp, -", $pad))
    };
}

macro_rules! sgi_frame_end {
    ($pad:literal) => {
        asm!(concat!("daddiu $sp, $sp, ", $pad))
    };
}

/// The stack pointer, read where it is used so no register holds it across calls.
macro_rules! fb {
    () => {{
        let r: u64;
        asm!("move {r}, $sp", r = out(reg) r, options(nomem, nostack, preserves_flags));
        r
    }};
}

// Hub registers are `0x9200_0000_<window>_<offset>`: an uncached XKPHYS address on the local node,
// built with SGI's lui/dsll/ori/dsll/ori sequence; `<window>` is 0x100 plus the Hub offset >> 16.
macro_rules! win_n {
    (PI) => { "0x100" }; // processor interface, Hub offset 0x000000
    (MD_USER) => { "0x122" }; // memory/directory user registers, Hub offset 0x220000
}

macro_rules! off_n {
    (PI_CPU_NUM) => { "0x20" };
    (MD_LED0) => { "0x50" }; // the Origin 2000 indicator, 8 bytes per processor
    (MD_ORIGIN200_LED_A) => { "0x80" }; // the Origin 200 indicator, 0x20 bytes per processor
}

const PI_BASE: u32 = 0x0180_0000; // processor interface registers (PI)

const II_IBLS_0: u32 = 0x01c1_0000; // II block at +0x410000

const II_IBLS_1: u32 = 0x01c2_0000; // II block at +0x420000

const II_BLOCK_3: u32 = 0x01c3_0000; // II block at +0x430000, not named in chips

// II registers (offset in the II block; chips lists them at 0x400000 plus this).
const IIO_WCR: u64 = 0x20;

const IIO_ILAPR: u64 = 0x100;

const IIO_IOWA: u64 = 0x110;

const IIO_IIWA: u64 = 0x118;

const IIO_ILCSR: u64 = 0x128;

const IIO_ILLR: u64 = 0x130;

const IIO_IGFX_0: u64 = 0x140;

const IIO_IGFX_1: u64 = 0x148;

const IIO_TTE_0: u64 = 0x160; // translation table entries 0 to 6, 8 bytes apart

const IIO_IOPRB_0: u64 = 0x198; // then ioprb 8 to f, 8 bytes apart

const IIO_PRTE_0: u64 = 0x308; // 8 entries

// PI registers.
const PI_IO_PROTECT: u64 = 0x10;

// Part numbers in the widget id register (bits 27:12).
const PART_BRIDGE: i64 = 0xc002;

const PART_XBRIDGE: u64 = 0xd002;

// Message text stays in SGI's image: flash addresses of its strings, read by printf.
const MSG: u64 = 0xc000_0000_1fc6_dfe8;

/// `!x`, opaque to the optimiser, as the `nor` SGI's code uses.
#[inline(always)]
fn opaque_not(x: u64) -> u64 {
    let mut v = x;
    unsafe { asm!("nor {0}, {0}, $zero", inout(reg) v, options(pure, nomem, nostack, preserves_flags)) };
    v
}

/// Uncached I/O address of a register window on node `nasid`.
#[inline(always)]
fn node_window(nasid: u64, window: u32) -> u64 {
    (nasid << 32) + (opaque(0x9200_0000u32 as i32 as i64 as u64) << 32 | opaque(window as u64))
}

#[inline(always)]
fn ii(nasid: u64) -> u64 {
    node_window(nasid, II_BASE)
}

// Hub register windows. A node's registers are reached at `nasid << 32` added to these bases.
const II_BASE: u32 = 0x01c0_0000; // I/O interface registers (II), the node-indexed alias

/// `x`, opaque to the optimiser, so SGI's two-short-constants way of building an address survives.
#[inline(always)]
fn opaque(x: u64) -> u64 {
    let mut v = x;
    unsafe { asm!("/* {0} */", inout(reg) v, options(pure, nomem, nostack, preserves_flags)) };
    v
}

// Pointer-table entries holding register addresses (checked against the 6.156 image).
const GOT_I2C: i64 = -30784; // 0x9200_0000_01a2_0000: the PCF8584 through the Hub window alias; MD_SLOTID_USTAT is +0x48

/// One entry of the PROM's pointer table, addressed from SGI's global pointer: a register address
/// or the start of a text block. Read in place, as SGI's code does.
#[inline(always)]
unsafe fn got<const OFF: i64>() -> u64 {
    let v: u64;
    unsafe { asm!("ld {v}, {off}($gp)", v = out(reg) v, off = const OFF, options(nostack, readonly, pure)) };
    v
}

/// The interrupt-mask doubleword and bit for `bit` on the running processor (pairs at +0xa8/+0xb0
/// and +0xb8/+0xc0; the second of each from bit 64).
fn mask_register(bit: u64) -> (u64, u64) {
    let cpu = unsafe { names::cpu_number() };
    match (cpu == 0, (bit as i64) < 64) {
        (true, true) => (INT_MASK_A0, bit),
        (true, false) => (INT_MASK_A1, bit - 64),
        (false, true) => (INT_MASK_B0, bit),
        (false, false) => (INT_MASK_B1, bit - 64),
    }
}

/// Local Hub window: the interrupt-mask registers of the two processors.
const INT_MASK_A0: u64 = 0x9200_0000_0100_00a8;

const INT_MASK_A1: u64 = 0x9200_0000_0100_00b0;

const INT_MASK_B0: u64 = 0x9200_0000_0100_00b8;

const INT_MASK_B1: u64 = 0x9200_0000_0100_00c0;

const MSG_STATUS_MISMATCH: u64 = 0xc000_0000_1fc6_dfe8 + 8728;

/// The address of a Hub I/O register block from its parts, as 0x40264 and 0x402e8 form it: `x` carries the
/// node in bits 63:48, the widget in 47:40 and the block in 39:32.
#[inline(always)]
fn io_block(x: u64) -> u64 {
    let xi = x as i64;
    let slot = (((xi >> 32) as u64) & 0xff) << 12;
    let high = (((xi >> 39) as u64) & 1) << 8;
    let widget = (((xi >> 40) as u64) & 0xff) << 24;
    let node = (((xi >> 48) << 48) >> 48) as u64;
    let off = (slot as u32).wrapping_add(high as u32).wrapping_add(0x2_0000) as i32 as i64 as u64;
    ((node << 32).wrapping_add(widget).wrapping_add(HUB_IO)) | off
}

/// Reads the word at `addr` in the delay slot of the 100 microsecond wait, as SGI's code does.
#[inline(always)]
unsafe fn fn_5ad88_with_read(addr: u64) {
    unsafe {
        asm!(".set push\n.set noreorder\njal fn_5ad88\nlw $25, 0({a})\n.set pop",
            a = in(reg) addr, inout("$4") 100u64 => _, out("$2") _, out("$3") _, out("$5") _, out("$6") _, out("$7") _,
            out("$8") _, out("$9") _, out("$10") _, out("$11") _, out("$12") _, out("$13") _, out("$14") _, out("$15") _,
            out("$24") _, out("$25") _, options(nostack));
    }
}

/// The Hub's I/O window (uncached XKPHYS, node bits at 47:32 through the sign-extended field below).
const HUB_IO: u64 = 0x9200_0000_0000_0000;

const S_POOL_B: i64 = -31000; // flash 0x65fe8, base of the strings fn_57a7c and fn_5714c print

const S_PI_490: i64 = -30896; // LOCAL + 0x490

const S_HUB_BASE: i64 = -30576; // LOCAL

const S_NI_STATUS: i64 = -30624; // LOCAL + 0x600000 NI_STATUS_REV_ID

const S_NI_PORT_ERROR: i64 = -30632; // LOCAL + 0x608008

const S_NI_PORT_ERROR_CLR: i64 = -30336; // LOCAL + 0x608088, read to clear

const S_NI_PORT_PARMS: i64 = -30176; // LOCAL + 0x608000

const S_NI_PROTECTION: i64 = -29688; // LOCAL + 0x600010

const S_NI_REG_18: i64 = -29672; // LOCAL + 0x600018

const S_NI_REG_18_VALUE: i64 = -29680; // 0x03ff_ffe0_00f0_0f0 style constant stored to NI_REG_18

const S_NI_DIAG_PARMS: i64 = -30328; // LOCAL + 0x600110

const S_NI_VECTOR: i64 = -30560; // LOCAL + 0x600208

const S_NI_VECTOR_DATA: i64 = -30536; // LOCAL + 0x600210

const S_NI_VECTOR_STATUS: i64 = -30520; // LOCAL + 0x600300

const S_NI_RETURN_VECTOR: i64 = -30552; // LOCAL + 0x600308

const S_NI_VECTOR_READ_DATA: i64 = -30544; // LOCAL + 0x600310

const S_NI_IO_PROTECT: i64 = -29664; // LOCAL + 0x600400

const S_NI_AGE0: i64 = -29656; // LOCAL + 0x600500, then +8 each to 0x600538

const S_NI_AGE1: i64 = -29648;

const S_NI_AGE2: i64 = -29640;

const S_NI_AGE3: i64 = -29632;

const S_NI_AGE4: i64 = -29624;

const S_NI_AGE5: i64 = -29616;

const S_NI_AGE6: i64 = -29608;

const S_NI_AGE7: i64 = -29600;

const S_PI_CPU_PRESENT_A: i64 = -30032; // LOCAL + 0x40

const S_PI_CPU_PRESENT_B: i64 = -30016; // LOCAL + 0x48

const S_PI_ERR_INT_PEND: i64 = -29880; // LOCAL + 0x400

const S_PI_408: i64 = -29568; // LOCAL + 0x408

const S_PI_410: i64 = -29560; // LOCAL + 0x410

const S_PI_ERR_STATUS1_A_RCLR: i64 = -29552; // LOCAL + 0x448

const S_PI_ERR_STATUS1_B_RCLR: i64 = -29544; // LOCAL + 0x468

const S_PI_4A8: i64 = -29584; // LOCAL + 0x4a8

const S_PI_4B0: i64 = -29576; // LOCAL + 0x4b0

const S_PI_4B8: i64 = -29592; // LOCAL + 0x4b8

const S_MD_DIR_ERROR_CLR: i64 = -29536; // LOCAL + 0x200058

const S_MD_MEM_ERROR_CLR: i64 = -29528; // LOCAL + 0x200078

const S_MD_MISC_ERROR_CLR: i64 = -29520; // LOCAL + 0x200088

const S_MD_PROTOCOL_ERROR_CLR: i64 = -29512; // LOCAL + 0x200068

const S_IIO_IECLR: i64 = -29504; // LOCAL + 0x4001f8

const S_MD_PERF_CNT0: i64 = -29824; // LOCAL + 0x210010

const S_RAM_104400: i64 = -29800; // 0xa800_0000_0010_4400, PROM statics in RAM

const S_RAM_104408: i64 = -29496;

const S_RAM_104458: i64 = -29488;

const S_RAM_1044A8: i64 = -29480;

const S_RAM_104568: i64 = -29472;

const S_RAM_104588: i64 = -29464;

const GOT_PI_CPU_NUM: i32 = -30912; // LOCAL + 0x20, which processor reads it

const GOT_PI_ERR_INT_PEND: i32 = -29880; // LOCAL + 0x400

const GOT_PI_ERR_STATUS_A: i32 = -29720; // LOCAL + 0x430

const GOT_PI_ERR_STATUS_B: i32 = -29728; // LOCAL + 0x450

const GOT_PI_ERR_CLR_A: i32 = -29704; // LOCAL + 0x438

const GOT_PI_ERR_CLR_B: i32 = -29712; // LOCAL + 0x458

const GOT_IIO_ERR_PROBE: i32 = -29696; // 0x9200_0000_0240_0208

const GOT_IIO_SCRATCH0: i32 = -30920; // 0x9200000001400150

const GOT_PI_WAIT_STATE: i32 = -30864; // 0x9200000001000090

const GOT_PI_INT_PEND1: i32 = -30056; // 0x92000000010000a0

const GOT_HUB_1A2_0000: i32 = -30784; // 0x9200000001a20000

/// Bits of the hub's IIO scratch register that the PROM keeps per CPU (inferred from their use; the
/// chips pages do not name the register's fields).
const SCR_CPU_B_OFF: u64 = 0x80_0000;

const SCR_CPU_A_OFF: u64 = 0x40_0000;



/// 0x0230c: sets IIO_ILCSR bit 8 (the link warm reset) and returns.
#[unsafe(export_name = "rb_fn_0230c")]
#[unsafe(link_section = ".text.k1.fn_0230c")]
#[unsafe(naked)]
pub unsafe extern "C" fn hub_link_warm_reset() {
    naked_asm!(
        ".set push\n .set noreorder\n .set noat",
        hub!("$2", II, IIO_ILCSR),
        "ld $3,0($2)\n ori $3,$3,0x100\n sd $3,0($2)\n jr $31\n nop",
        ".set pop",
    );
}

/// 0x47a8: the doubleword at 0x9200000001200020 shifted right 12 and kept to 12 bits, or-ed with CP0 Random's low 6 bits shifted left 12,
/// xor-ed with the doubleword at 0x9200000001030100.
#[inline(never)]
#[unsafe(export_name = "rb_fn_047a8")]
#[unsafe(link_section = ".text.fn_047a8")]
pub unsafe extern "C" fn hub_random() -> u64 {
    unsafe {
        let r: u64;
        let a = rd64(0x9200_0000_0120_0020);
        asm!("mfc0 {r}, $1", r = out(reg) r, options(nomem, nostack, preserves_flags));
        (((a >> 12) & 0xfff) | ((r & 0x3f) << 12)) ^ rd64(0x9200_0000_0103_0100)
    }
}

/// 0x4800: `(nasid, flag)`: in the block at 0x9600000000002000 of that node, the doubleword at +8, plus the one at +40 when `flag`, with the node's block bits or-ed back in; the result is an address.
#[unsafe(naked)]
#[unsafe(export_name = "rb_fn_04800")]
#[unsafe(link_section = ".text.fn_04800")]
pub unsafe extern "C" fn node_block_addr() {
    naked_asm!(
        ".set push",
        ".set noreorder",
        ".set noat",
        "dsll32 $t5, $a0, 0x0",
        "addiu $v1, $zero, 75",
        "dsll32 $v1, $v1, 0x19",
        "or $v0, $t5, $v1",
        "addiu $v1, $zero, 8192",
        "or $v0, $v0, $v1",
        "or $t6, $zero, $zero",
        "beq $a1, $zero, 1f",
        "nop",
        "ld $t6, 40($v0)",
        "1:",
        "ld $v0, 8($v0)",
        "daddu $v0, $v0, $t6",
        "addiu $v1, $zero, 75",
        "dsll32 $v1, $v1, 0x19",
        "or $v0, $v0, $v1",
        "or $v0, $v0, $t5",
        "jr $ra",
        "nop",
        ".set pop",
    )
}

/// 0x4848: 0x4800 for the node number in bits 15:8 of the doubleword at 0x9200000001600000, with the doubleword at 0x9200000001000020 as the flag. Ends in a branch to 0x4800.
#[unsafe(naked)]
#[unsafe(export_name = "rb_fn_04848")]
#[unsafe(link_section = ".text.fn_04848")]
pub unsafe extern "C" fn local_block_addr() {
    naked_asm!(
        ".set push",
        ".set noreorder",
        ".set noat",
        "lui $a0, 0x9200",
        "dsll $a0, $a0, 0x10",
        "ori $a0, $a0, 0x160",
        "dsll $a0, $a0, 0x10",
        "ld $a0, 0($a0)",
        "dsrl $a0, $a0, 0x8",
        "andi $a0, $a0, 0xff",
        "lui $a1, 0x9200",
        "dsll $a1, $a1, 0x10",
        "ori $a1, $a1, 0x100",
        "dsll $a1, $a1, 0x10",
        "ori $a1, $a1, 0x20",
        "ld $a1, 0($a1)",
        // A branch reaches 128 KiB; a free link may put this function farther from fn_04800 than that.
        #[cfg(free_link)]
        "j fn_04800",
        #[cfg(not(free_link))]
        "beq $zero, $zero, fn_04800",
        "nop",
        ".set pop",
    )
}

/// 0x05ef8: lower pending level 115 when the slice number (`fn_5aa80`) is nonzero, else level 116.
/// Hand assembly: later code reads this frame's stale slots, so the return address stays at 0(sp).
#[unsafe(naked)]
#[unsafe(export_name = "rb_fn_05ef8")]
#[unsafe(link_section = ".text.fn_05ef8")]
pub unsafe extern "C" fn clear_slice_pend_level() {
    naked_asm!(
        ".set push",
        ".set noreorder",
        ".set noat",
        "daddiu $29, $29, -16",
        "sd $31, 0($29)",
        "jal fn_5aa80", // slice number
        "nop",
        "lui $6, 0x9200",
        "lui $7, 0x100",
        "ori $7, $7, 0x90", // PI_INT_PEND_MOD
        "dsll32 $6, $6, 0",
        "ld $31, 0($29)",
        "beqz $2, 1f",
        "or $6, $6, $7",
        "li $7, 0x73", // slice != 0: clear level 115
        "sd $7, 0($6)",
        "2:",
        "jr $31",
        "daddiu $29, $29, 16",
        "1:",
        "li $8, 0x74", // slice 0: clear level 116
        "b 2b",
        "sd $8, 0($6)",
        ".set pop",
    )
}

/// 0x9800: the low 16 bits of the doubleword at 0x9200000001000020, sign-extended.
#[inline(never)]
#[unsafe(export_name = "rb_fn_09800")]
#[unsafe(link_section = ".text.fn_09800")]
pub unsafe extern "C" fn hub_node_id() -> i64 {
    unsafe { rd64(0x9200_0000_0100_0020) as i16 as i64 }
}

/// 0x14c2c: `(d0, node, hi, lo, d1)`: a write command to the Hub block at 0x1e00000 of `node`, polled up to eight times. Returns 0 or -1 to -7.
#[unsafe(naked)]
#[unsafe(export_name = "rb_fn_14c2c")]
#[unsafe(link_section = ".text.fn_14c2c")]
pub unsafe extern "C" fn hub_block_write() {
    naked_asm!(
        ".set push",
        ".set noreorder",
        ".set noat",
        "daddiu $sp, $sp, -144",
        "sd $s4, 56($sp)",
        "sd $a1, 16($sp)",
        "sd $a2, 64($sp)",
        "sd $a3, 24($sp)",
        "sd $s7, 104($sp)",
        "sd $s0, 112($sp)",
        "sd $s1, 120($sp)",
        "sd $ra, 40($sp)",
        "sd $s5, 48($sp)",
        "or $s5, $a0, $zero",
        "sd $s6, 32($sp)",
        "or $s6, $8, $zero",
        "jal fn_5aa80",
        "sd $fp, 128($sp)",
        "or $s4, $zero, $zero",
        "or $12, $zero, $zero",
        "addiu $s0, $zero, -1",
        "dsll32 $s0, $s0, 0x1f",
        "lui $t9, 0x180",
        "lui $s1, 0x1e0",
        "lui $t8, 0x9200",
        "dsll32 $t8, $t8, 0x0",
        "ld $ra, 16($sp)",
        "lui $s7, 0x60",
        "or $s1, $t8, $s1",
        "ori $v1, $s7, 0x500",
        "ori $s7, $s7, 0x510",
        "dsll32 $ra, $ra, 0x0",
        "ld $11, 0($sp)",
        "daddu $s1, $ra, $s1",
        "movz $s7, $v1, $v0",
        "ld $fp, 24($sp)",
        "lui $at, 0xf",
        "daddu $s7, $s7, $ra",
        "sd $s2, 88($sp)",
        "addiu $ra, $zero, 123",
        "ori $at, $at, 0xfff8",
        "and $fp, $fp, $at",
        "ld $at, 64($sp)",
        "or $t8, $t8, $t9",
        "dsll32 $ra, $ra, 0x8",
        "daddu $s7, $s7, $t8",
        "sd $s7, 72($sp)",
        "ori $ra, $ra, 0x1",
        "dsll32 $at, $at, 0x0",
        "ld $s7, 0($s7)",
        "sd $fp, 8($sp)",
        "or $fp, $fp, $at",
        "addiu $at, $zero, -3073",
        "sd $s3, 96($sp)",
        "or $fp, $fp, $ra",
        "and $at, $s7, $at",
        "ori $at, $at, 0x400",
        "beq $zero, $zero, 18f",
        "sd $at, 80($sp)",
        "1:",
        "lui $a2, 0x1fcd",
        "daddiu $a2, $a2, -13112",
        "dadd $a1, $a1, $a2",
        "lw $a1, 20732($a1)",
        "addiu $s2, $s2, 1",
        "slt $t8, $s2, $a1",
        "beq $t8, $zero, 3f",
        "nop",
        "2:",
        "jal fn_5ad88",
        "addiu $a0, $zero, 100",
        "ld $11, 768($s1)",
        "and $a2, $s0, $11",
        "lui $a1, 0xc000",
        "daddiu $a1, $a1, 0",
        "beq $a2, $zero, 1b",
        "dsll32 $a1, $a1, 0x0",
        "lui $a1, 0xc000",
        "lui $a2, 0x1fcd",
        "daddiu $a1, $a1, 0",
        "daddiu $a2, $a2, -13112",
        "dsll32 $a1, $a1, 0x0",
        "dadd $a1, $a1, $a2",
        "lw $a1, 20732($a1)",
        "3:",
        "beq $s2, $a1, 5f",
        "addiu $a2, $zero, 1",
        "4:",
        "dsll32 $a2, $a2, 0x1e",
        "and $a2, $a2, $11",
        "beq $a2, $zero, 12f",
        "andi $v0, $11, 0x7",
        "addiu $s4, $zero, -2",
        "5:",
        "addiu $a3, $zero, 8",
        "6:",
        "addiu $12, $s3, 1",
        "lui $a1, 0xc000",
        "beq $12, $a3, 11f",
        "lui $a2, 0x1fcd",
        "daddiu $a1, $a1, 0",
        "7:",
        "ld $9, 896($s1)",
        "ld $8, 768($s1)",
        "and $8, $s0, $8",
        "bne $8, $zero, 8f",
        "or $s3, $12, $zero",
        "or $s2, $zero, $zero",
        "sd $s6, 528($s1)",
        "sd $s5, 520($s1)",
        "ld $12, 80($sp)",
        "daddiu $a2, $a2, -13112",
        "dsll32 $a1, $a1, 0x0",
        "ld $10, 72($sp)",
        "dadd $a1, $a1, $a2",
        "lw $a1, 20732($a1)",
        "sd $12, 0($10)",
        "sd $fp, 512($s1)",
        "bgtz $a1, 2b",
        "sd $s7, 0($10)",
        "bne $a1, $zero, 4b",
        "addiu $a2, $zero, 1",
        "beq $zero, $zero, 6b",
        "addiu $a3, $zero, 8",
        "8:",
        "addiu $s4, $zero, -1",
        "9:",
        "ld $s2, 88($sp)",
        "ld $s3, 96($sp)",
        "ld $s6, 32($sp)",
        "ld $s7, 104($sp)",
        "ld $s0, 112($sp)",
        "ld $s1, 120($sp)",
        "ld $ra, 40($sp)",
        "ld $s5, 48($sp)",
        "ld $fp, 128($sp)",
        "or $v0, $s4, $zero",
        "ld $s4, 56($sp)",
        "jr $ra",
        "daddiu $sp, $sp, 144",
        "10:",
        "dsrl32 $a3, $11, 0x0",
        "andi $a3, $a3, 0xff",
        "bne $a2, $a3, 14f",
        "ori $9, $zero, 0xffff",
        "dsll $9, $9, 0x10",
        "ld $8, 8($sp)",
        "ori $9, $9, 0xfff8",
        "and $9, $11, $9",
        "bne $8, $9, 14f",
        "addiu $10, $zero, 8",
        "bne $s3, $10, 9b",
        "nop",
        "11:",
        "beq $zero, $zero, 9b",
        "addiu $s4, $zero, -7",
        "12:",
        "addiu $12, $zero, 4",
        "beq $v0, $12, 15f",
        "addiu $13, $zero, 5",
        "beq $v0, $13, 16f",
        "addiu $14, $zero, 6",
        "beq $v0, $14, 17f",
        "addiu $15, $zero, 1",
        "beq $v0, $15, 13f",
        "dsrl32 $t8, $11, 0x8",
        "beq $zero, $zero, 9b",
        "addiu $s4, $zero, -3",
        "13:",
        "andi $t8, $t8, 0x3ff",
        "addiu $t9, $zero, 123",
        "beq $t8, $t9, 10b",
        "ld $a2, 64($sp)",
        "14:",
        "beq $zero, $zero, 9b",
        "addiu $s4, $zero, -3",
        "15:",
        "beq $zero, $zero, 9b",
        "addiu $s4, $zero, -4",
        "16:",
        "beq $zero, $zero, 9b",
        "addiu $s4, $zero, -5",
        "17:",
        "beq $zero, $zero, 9b",
        "addiu $s4, $zero, -6",
        "18:",
        "lui $a2, 0x1fcd",
        "lui $a1, 0xc000",
        "beq $zero, $zero, 7b",
        "daddiu $a1, $a1, 0",
        ".set pop",
    )
}

/// 0x14ed0: `(d0, node, hi, lo, out)`: the read command of the same block: stores the data word to `out`. Returns 0 or -1 to -7.
#[unsafe(naked)]
#[unsafe(export_name = "rb_fn_14ed0")]
#[unsafe(link_section = ".text.fn_14ed0")]
pub unsafe extern "C" fn hub_block_read() {
    naked_asm!(
        ".set push",
        ".set noreorder",
        ".set noat",
        "daddiu $sp, $sp, -128",
        "sd $a2, 56($sp)",
        "sd $8, 8($sp)",
        "sd $fp, 72($sp)",
        "sd $s4, 80($sp)",
        "sd $s0, 88($sp)",
        "sd $s1, 96($sp)",
        "sd $s6, 104($sp)",
        "sd $ra, 40($sp)",
        "sd $s3, 32($sp)",
        "sd $s5, 48($sp)",
        "or $s5, $a0, $zero",
        "or $s3, $a1, $zero",
        "sd $s2, 24($sp)",
        "or $s2, $a3, $zero",
        "jal fn_5aa80",
        "sd $s7, 112($sp)",
        "addiu $s1, $zero, -1",
        "or $12, $zero, $zero",
        "dsll32 $s1, $s1, 0x1f",
        "addiu $at, $zero, -3073",
        "lui $fp, 0xf",
        "ori $fp, $fp, 0xfff8",
        "lui $t8, 0x9200",
        "lui $s7, 0x1e0",
        "dsll32 $t8, $t8, 0x0",
        "dsll32 $s0, $s3, 0x0",
        "or $s7, $t8, $s7",
        "ori $s6, $zero, 0xdead",
        "lui $s4, 0xdead",
        "ori $s4, $s4, 0xbeef",
        "dsll $s6, $s6, 0x10",
        "ori $s6, $s6, 0xbeef",
        "dsll32 $s4, $s4, 0x0",
        "or $s4, $s4, $s6",
        "lui $s6, 0x60",
        "ori $t9, $s6, 0x500",
        "ori $s6, $s6, 0x510",
        "ld $ra, 56($sp)",
        "movz $s6, $t9, $v0",
        "lui $t9, 0x180",
        "or $t8, $t8, $t9",
        "daddu $s6, $s6, $s0",
        "dsll32 $ra, $ra, 0x0",
        "daddu $s6, $s6, $t8",
        "and $fp, $s2, $fp",
        "daddu $s0, $s0, $s7",
        "ld $s7, 0($s6)",
        "sd $fp, 16($sp)",
        "or $fp, $fp, $ra",
        "addiu $ra, $zero, 57",
        "ld $11, 0($sp)",
        "dsll32 $ra, $ra, 0xb",
        "and $at, $s7, $at",
        "or $fp, $fp, $ra",
        "ori $at, $at, 0x400",
        "sd $at, 64($sp)",
        "lui $v0, 0xc000",
        "daddiu $v0, $v0, 0",
        "1:",
        "ld $t9, 896($s0)",
        "ld $t8, 768($s0)",
        "and $t8, $s1, $t8",
        "or $s3, $12, $zero",
        "bne $t8, $zero, 9f",
        "lui $v1, 0x1fcd",
        "or $s2, $zero, $zero",
        "sd $s4, 784($s0)",
        "sd $s5, 520($s0)",
        "daddiu $v1, $v1, -13112",
        "dsll32 $v0, $v0, 0x0",
        "ld $ra, 64($sp)",
        "dadd $v0, $v0, $v1",
        "lw $v0, 20728($v0)",
        "sd $ra, 0($s6)",
        "sd $fp, 512($s0)",
        "bgtz $v0, 3f",
        "sd $s7, 0($s6)",
        "beq $zero, $zero, 7f",
        "nop",
        "2:",
        "lui $v1, 0x1fcd",
        "daddiu $v1, $v1, -13112",
        "dadd $v0, $v0, $v1",
        "lw $v0, 20728($v0)",
        "addiu $s2, $s2, 1",
        "slt $v1, $s2, $v0",
        "beq $v1, $zero, 4f",
        "nop",
        "3:",
        "jal fn_5ad88",
        "addiu $a0, $zero, 100",
        "ld $11, 768($s0)",
        "and $v1, $s1, $11",
        "lui $v0, 0xc000",
        "daddiu $v0, $v0, 0",
        "beq $v1, $zero, 2b",
        "dsll32 $v0, $v0, 0x0",
        "lui $v0, 0xc000",
        "lui $v1, 0x1fcd",
        "daddiu $v0, $v0, 0",
        "daddiu $v1, $v1, -13112",
        "dsll32 $v0, $v0, 0x0",
        "dadd $v0, $v0, $v1",
        "lw $v0, 20728($v0)",
        "4:",
        "bne $s2, $v0, 8f",
        "addiu $v1, $zero, 8",
        "5:",
        "addiu $12, $s3, 1",
        "lui $v0, 0xc000",
        "bne $12, $v1, 1b",
        "daddiu $v0, $v0, 0",
        "6:",
        "beq $zero, $zero, 10f",
        "addiu $v0, $zero, -7",
        "7:",
        "beq $v0, $zero, 5b",
        "addiu $v1, $zero, 8",
        "8:",
        "addiu $a0, $zero, 1",
        "dsll32 $a0, $a0, 0x1e",
        "and $a0, $11, $a0",
        "beq $a0, $zero, 11f",
        "andi $v0, $11, 0x7",
        "beq $zero, $zero, 10f",
        "addiu $v0, $zero, -2",
        "9:",
        "addiu $v0, $zero, -1",
        "10:",
        "ld $s2, 24($sp)",
        "ld $fp, 72($sp)",
        "ld $s3, 32($sp)",
        "ld $s4, 80($sp)",
        "ld $s0, 88($sp)",
        "ld $s1, 96($sp)",
        "ld $ra, 40($sp)",
        "ld $s5, 48($sp)",
        "ld $s6, 104($sp)",
        "ld $s7, 112($sp)",
        "jr $ra",
        "daddiu $sp, $sp, 128",
        "11:",
        "addiu $a1, $zero, 4",
        "beq $v0, $a1, 14f",
        "addiu $a2, $zero, 5",
        "beq $v0, $a2, 15f",
        "addiu $a3, $zero, 6",
        "beq $v0, $a3, 16f",
        "nop",
        "beq $v0, $zero, 12f",
        "dsrl32 $8, $11, 0x8",
        "beq $zero, $zero, 10b",
        "addiu $v0, $zero, -3",
        "12:",
        "andi $8, $8, 0x3ff",
        "addiu $9, $zero, 456",
        "beq $8, $9, 17f",
        "ld $9, 56($sp)",
        "13:",
        "beq $zero, $zero, 10b",
        "addiu $v0, $zero, -3",
        "14:",
        "beq $zero, $zero, 10b",
        "addiu $v0, $zero, -4",
        "15:",
        "beq $zero, $zero, 10b",
        "addiu $v0, $zero, -5",
        "16:",
        "beq $zero, $zero, 10b",
        "addiu $v0, $zero, -6",
        "17:",
        "dsrl32 $10, $11, 0x0",
        "andi $10, $10, 0xff",
        "bne $9, $10, 13b",
        "ori $13, $zero, 0xffff",
        "dsll $13, $13, 0x10",
        "ld $12, 16($sp)",
        "ori $13, $13, 0xfff8",
        "and $13, $11, $13",
        "bne $12, $13, 13b",
        "ld $15, 8($sp)",
        "addiu $t8, $zero, 8",
        "ld $14, 784($s0)",
        "beq $s3, $t8, 6b",
        "sd $14, 0($15)",
        "beq $zero, $zero, 10b",
        "or $v0, $zero, $zero",
        ".set pop",
    )
}

/// 0x157d4: `(node)`: stores 0xffffffff as a doubleword at 0x1c001f8 of the node's 0x9200 window (Rust is 48 bytes against SGI's 40).
#[unsafe(naked)]
#[unsafe(export_name = "rb_fn_157d4")]
#[unsafe(link_section = ".text.fn_157d4")]
pub unsafe extern "C" fn set_node_word_ones() {
    naked_asm!(
        ".set push",
        ".set noreorder",
        ".set noat",
        "addiu $at, $zero, -1",
        "lui $v1, 0x9200",
        "lui $a1, 0x1c0",
        "dsll32 $v1, $v1, 0x0",
        "dsll32 $v0, $a0, 0x0",
        "or $v1, $v1, $a1",
        "dsrl32 $at, $at, 0x0",
        "daddu $v0, $v0, $v1",
        "jr $ra",
        "sd $at, 504($v0)",
        ".set pop",
    )
}

/// 0x3e4c0: the address in a node's window of the 1 MB-aligned part of `addr`: its low 20 bits OR 0x1a00000.
#[inline(never)]
#[unsafe(export_name = "rb_fn_3e4c0")]
#[unsafe(link_section = ".text.fn_3e4c0")]
pub unsafe extern "C" fn window_offset(addr: u64) -> u64 {
    (addr & 0xf_ffff) | 0x1a0_0000
}

/// 0x3e6c8: sets up a node's Hub request block at `rec` from 0x3e4c0 of `addr` and the Hub register at +0x20 of the node's I/O
/// window, plus constants at +204, +184, +232, +212 and +28.
#[inline(never)]
#[unsafe(export_name = "rb_fn_3e6c8")]
#[unsafe(link_section = ".text.ovf.fn_3e6c8")]
pub unsafe extern "C" fn setup_request_block(rec: u64, addr: u64) {
    unsafe {
        let a = names::window_offset(addr);
        let node = (rec >> 32) & 0xff;
        wr32(rec + 180, a as u32);
        let reg = rd64((node << 32).wrapping_add(0x9200_0000_01c0_0000).wrapping_add(32));
        wr32(rec + 176, (((reg & 0xf) << 28) | ((a >> 32) & 0xff)) as u32);
        wr32(rec + 204, 4095);
        wr32(rec + 184, 0x1012_01ff);
        wr32(rec + 232, 4095);
        wr32(rec + 212, 0x1012_0014);
        wr32(rec + 28, !0);
    }
}

/// 0x3f7cc: waits for the Hub's pending-request flags of `nasid` to clear: reads the doubleword at +936 of the
/// node's block, and for each of its 15 bits 51:37 that is set reads the word the address in the matching
/// doubleword (+1024, 32 bytes apart) names (as an offset in uncached memory), 100 microseconds apart. Prints a line
/// when bits 7:4 and 19:16 still differ afterwards.
#[inline(never)]
#[unsafe(export_name = "rb_fn_3f7cc")]
#[unsafe(link_section = ".text.ovf.fn_3f7cc")]
pub unsafe extern "C" fn drain_hub_requests(nasid: u64) {
    unsafe {
        let block = (nasid << 32).wrapping_add(0x9200_0000_01c0_0000);
        let status = rd64(block + 936);
        if (status >> 4) & 0xf == (status >> 16) & 0xf {
            return;
        }
        let pending = (status >> 36) & 0x7fff;
        let mut entry = block;
        for bit in 0..15u32 {
            if (pending >> bit) & 1 != 0 {
                let target = rd64(entry + 1024);
                let addr = ((target >> 2) & (u64::MAX >> 26)) << 3 | 0xa800_0000_0000_0000;
                fn_5ad88_with_read(addr);
            }
            entry += 32;
        }
        let status = rd64(block + 936);
        if (status >> 4) & 0xf != (status >> 16) & 0xf {
            names::console_printf(MSG_STATUS_MISMATCH);
        }
    }
}

/// 0x40264: bit 7 of byte 2 of the word at +12 of the register block `(a0's node, widget a2, block a1)`.
#[inline(never)]
#[unsafe(export_name = "rb_fn_40264")]
#[unsafe(link_section = ".text.ovf.fn_40264")]
pub unsafe extern "C" fn read_block_flag(nodeword: u64, block: u64, widget: u64) -> i32 {
    unsafe {
        let x = (block << 32) | (widget << 40) | (((nodeword >> 32) & 0xff) << 48);
        let w = rd32(io_block(x) + 12);
        (((w >> 16) & 0xff) as i32) >> 7
    }
}

/// 0x402e8: the word at +8 of the register block `(a0's node, widget a3, block a1, and a2 shifted left 39)`.
#[inline(never)]
#[unsafe(export_name = "rb_fn_402e8")]
#[unsafe(link_section = ".text.ovf.fn_402e8")]
pub unsafe extern "C" fn read_block_word(nodeword: u64, block: u64, high: u64, widget: u64) -> i32 {
    unsafe {
        let x = (block << 32) | (high << 39) | (widget << 40) | (((nodeword >> 32) & 0xff) << 48);
        rd32(io_block(x) + 8) as i32
    }
}

/// 0x44c94: `(nasid)`: the low nibble of the node's interface register at `0x9200000001c00020`.
#[inline(never)]
#[unsafe(export_name = "rb_fn_44c94")]
#[unsafe(link_section = ".text.fn_44c94")]
pub unsafe extern "C" fn interface_nibble(nasid: u64) -> u64 {
    unsafe { rd64(k!(0x9200_0000_01c0_0000) + (nasid << 32) + 32) & 0xf }
}

/// 0x44cb8: let every widget in (inbound widget access = 0xff01).
#[unsafe(export_name = "rb_fn_44cb8")]
#[unsafe(link_section = ".text.fn_44cb8")]
#[inline(never)]
pub unsafe extern "C" fn ii_open_inbound_widgets(nasid: u64) {
    unsafe { wr64(ii(nasid) + IIO_IIWA, 0xff01) }
}

/// 0x44cdc: set link control bit 8, written twice with a delay after each.
#[unsafe(export_name = "rb_fn_44cdc")]
#[unsafe(link_section = ".text.fn_44cdc")]
#[inline(never)]
pub unsafe extern "C" fn ii_link_set_bit8(nasid: u64) {
    unsafe {
        let a = ii(nasid) + IIO_ILCSR;
        let v = rd64(a) | 0x100;
        wr64(a, v);
        names::spin_delay(10000);
        wr64(a, v);
        names::spin_delay(10000);
    }
}

/// 0x44d38: widget control bits 15:13 = `v`, then wait.
#[unsafe(export_name = "rb_fn_44d38")]
#[unsafe(link_section = ".text.fn_44d38")]
#[inline(never)]
pub unsafe extern "C" fn ii_wcr_set_field(nasid: u64, v: u64) {
    unsafe {
        let a = ii(nasid) + IIO_WCR;
        wr64(a, (rd64(a) & !0xe000) | ((v & 7) << 13));
        names::spin_delay(10000);
    }
}

/// 0x451ec: set a node's II up for the widget id found in its first widget slot.
#[unsafe(export_name = "rb_fn_451ec")]
#[unsafe(link_section = ".text.fn_451ec")]
#[inline(never)]
pub unsafe extern "C" fn ii_widget_setup(nasid: u64, id: u64) -> i64 {
    pad_frame!(4);
    unsafe {
        let part = ((id as i32) >> 12) as u64 & 0xffff;
        let mut ret: i64 = 1;
        if part == 0 {
            ret = names::select_xbow_master_link(nasid);
            let rev = id as u32 >> 28;
            if rev >= 2 {
                names::ii_wcr_set_bit4(nasid);
            }
            ii_wcr_set_field(nasid, if rev >= 3 { 4 } else { 3 });
            if ret < 0 {
                return ret;
            }
        } else if part == PART_BRIDGE as u64 || part == PART_XBRIDGE {
            ii_link_set_bit8(nasid);
            ii_wcr_set_bit17(nasid, 1);
            ii_wcr_set_field(nasid, 3);
            ii_link_set_bit10(nasid);
        } else if part == 0xc003 || part == 0xc102 {
            ii_link_set_bit8(nasid);
            ii_wcr_set_bit17(nasid, 1);
            ii_wcr_set_field(nasid, 4);
            ii_link_set_bit10(nasid);
        }
        ii_open_inbound_widgets(nasid);
        ret
    }
}

/// 0x45334: 0x157fc with its third argument 1.
#[unsafe(export_name = "rb_fn_45334")]
#[unsafe(link_section = ".text.fn_45334")]
#[inline(never)]
pub unsafe extern "C" fn read_widget_id_flag1(a0: u64, a1: u64) -> u64 {
    unsafe { names::read_widget_id(a0, a1, 1) }
}

/// 0x45390: set link control bit 10, then wait.
#[unsafe(export_name = "rb_fn_45390")]
#[unsafe(link_section = ".text.fn_45390")]
#[inline(never)]
pub unsafe extern "C" fn ii_link_set_bit10(nasid: u64) {
    unsafe {
        let a = ii(nasid) + IIO_ILCSR;
        wr64(a, rd64(a) | 0x400);
        names::spin_delay(10000);
    }
}

/// 0x453d0: widget control low nibble = `v`, bit 4 cleared, then wait.
#[unsafe(export_name = "rb_fn_453d0")]
#[unsafe(link_section = ".text.fn_453d0")]
#[inline(never)]
pub unsafe extern "C" fn ii_wcr_set_nibble(nasid: u64, v: u64) {
    unsafe {
        let a = ii(nasid) + IIO_WCR;
        wr64(a, ((v & 0xf) | (rd64(a) & !0xf)) & !0x10);
        names::spin_delay(10000);
    }
}

/// 0x45424: the slot table byte of `node`, through a wrapper SGI keeps separate.
#[unsafe(export_name = "rb_fn_45424")]
#[unsafe(link_section = ".text.fn_45424")]
#[inline(never)]
pub unsafe extern "C" fn local_slot_table_byte_wrapper(node: u64) -> u64 {
    unsafe { crate::klconfig::local_slot_table_byte(node) }
}

/// 0x45440: widget control bit 17 = `v`, then wait.
#[unsafe(export_name = "rb_fn_45440")]
#[unsafe(link_section = ".text.fn_45440")]
#[inline(never)]
pub unsafe extern "C" fn ii_wcr_set_bit17(nasid: u64, v: u64) {
    unsafe {
        let a = ii(nasid) + IIO_WCR;
        wr64(a, (rd64(a) & opaque_not(0x20000)) | ((v & 1) << 17));
        names::spin_delay(10000);
    }
}

/// 0x45494: whether link control reports the link up; warns and returns 0 if not.
#[unsafe(export_name = "rb_fn_45494")]
#[unsafe(link_section = ".text.fn_45494")]
#[inline(never)]
pub unsafe extern "C" fn ii_link_is_up(nasid: u64) -> u64 {
    unsafe {
        if (rd64(ii(nasid) + IIO_ILCSR) >> 12) & 2 != 0 {
            return 1;
        }
        names::console_printf(MSG + 8664);
        0
    }
}

/// 0x454fc: open the protection and widget access masks wide.
#[unsafe(export_name = "rb_fn_454fc")]
#[unsafe(link_section = ".text.fn_454fc")]
#[inline(never)]
pub unsafe extern "C" fn ii_open_access(nasid: u64) {
    unsafe {
        let i = ii(nasid);
        wr64(i + IIO_ILAPR, u64::MAX);
        wr64(node_window(nasid, PI_BASE) + PI_IO_PROTECT, u64::MAX);
        wr64(i + IIO_IOWA, 0xff01);
        wr64(i + IIO_IIWA, 0xff01);
    }
}

/// 0x4553c: put a node's II registers back to their cleared state.
#[unsafe(export_name = "rb_fn_4553c")]
#[unsafe(link_section = ".text.fn_4553c")]
#[inline(never)]
pub unsafe extern "C" fn ii_reset_registers(nasid: u64) {
    unsafe {
        let i = ii(nasid);
        let mut a = i;
        loop {
            a += 8;
            let _ = rd64(a + IIO_PRTE_0 - 8);
            wr64(a + IIO_PRTE_0 - 8, 0);
            if a == i + 0x40 {
                break;
            }
        }
        let blk3 = node_window(nasid, II_BLOCK_3);
        let _ = rd64(blk3 + 8);
        wr64(blk3, 0);
        wr64(i + 8, 0);
        wr64(i + IIO_IGFX_0, 0);
        wr64(i + IIO_IGFX_1, 0);
        let mut a = i;
        loop {
            a += 8;
            wr64(a + IIO_TTE_0 - 8, 0);
            if a == i + 0x38 {
                break;
            }
        }
        let b0 = node_window(nasid, II_IBLS_0);
        let b1 = node_window(nasid, II_IBLS_1);
        let _ = rd64(b0 + 0x18);
        let _ = rd64(b1 + 0x18);
        let _ = rd64(b0);
        let _ = rd64(b1);
        wr64(b0, 0);
        wr64(b0 + 8, 0);
        wr64(b0 + 0x10, 0);
        wr64(b0 + 0x20, 0);
        wr64(b0 + 0x28, 0);
        wr64(b1, 0);
        wr64(b1 + 8, 0);
        wr64(b1 + 0x10, 0);
        wr64(b1 + 0x20, 0);
        wr64(b1 + 0x28, 0);
        wr64(i + IIO_ILLR, 0);
        names::clear_io_request_buffers(nasid);
        let mut k = 0;
        loop {
            let a = i + IIO_IOPRB_0 + 8 * k;
            wr64(a, rd64(a) | 1 << 42);
            k += 1;
            if k == 9 {
                break;
            }
        }
    }
}

/// 0x4899c: "Entering ust_change" and "Error in ust_change": the Hub's USTAT change. SGI's instructions: the rebuild assembles to SGI's bytes.
#[unsafe(naked)]
#[unsafe(export_name = "rb_fn_4899c")]
#[unsafe(link_section = ".text.fn_4899c")]
pub unsafe extern "C" fn report_hub_status_change(blk: u64) {
    naked_asm!(
        ".set push",
        ".set noreorder",
        ".set noat",
        "daddiu $29,$29,-48",
        "sd $16,16($29)",
        "lui $16,0xc000",
        "lui $24,0x1fc6",
        "daddiu $16,$16,0",
        "daddiu $24,$24,-8216",
        "dsll32 $16,$16,0x0",
        "sd $17,24($29)",
        "or $17,$4,$0",
        "dadd $16,$16,$24",
        "sd $31,32($29)",
        "jal fn_569cc",
        "daddiu $4,$16,9672",
        "lui $24,0x9000",
        "lui $25,0x1000",
        "ori $25,$25,0x90",
        "dsll32 $24,$24,0x0",
        "or $24,$24,$25",
        "lw $24,0($24)",
        "bne $24,$0,L4899c_489f8",
        "addiu $31,$0,2",
        "lw $25,8($17)",
        "beq $25,$31,L4899c_48a0c",
        "L4899c_489f8:",
        "ld $31,32($29)",
        "L4899c_489fc:",
        "ld $16,16($29)",
        "ld $17,24($29)",
        "jr $31",
        "daddiu $29,$29,48",
        "L4899c_48a0c:",
        "jal fn_5ac1c",
        "sll $0,$0,0x0",
        "lh $1,34($17)",
        "bne $1,$2,L4899c_489fc",
        "ld $31,32($29)",
        "lbu $3,544($17)",
        "addiu $2,$0,1",
        "bne $2,$3,L4899c_489fc",
        "ld $31,32($29)",
        "jal fn_04010",
        "sll $0,$0,0x0",
        "or $4,$2,$0",
        "jal fn_39c14",
        "daddiu $5,$29,0",
        "or $4,$2,$0",
        "bltz $2,L4899c_48aec",
        "sd $2,8($29)",
        "L4899c_48a50:",
        "lbu $7,43($17)",
        "addiu $5,$0,1",
        "beq $5,$7,L4899c_48a9c",
        "addiu $6,$0,3",
        "beq $7,$6,L4899c_48a9c",
        "L4899c_48a64:",
        "addiu $8,$0,2",
        "beq $8,$7,L4899c_48ac8",
        "addiu $9,$0,4",
        "beq $7,$9,L4899c_48ac8",
        "sll $0,$0,0x0",
        "L4899c_48a78:",
        "bgez $4,L4899c_489f8",
        "sd $4,8($29)",
        "jal fn_3ab30",
        "ld $4,8($29)",
        "or $5,$2,$0",
        "jal fn_57844",
        "daddiu $4,$16,9696",
        "beq $0,$0,L4899c_489fc",
        "ld $31,32($29)",
        "L4899c_48a9c:",
        "jal fn_04010",
        "sll $0,$0,0x0",
        "lbu $5,0($29)",
        "ori $5,$5,0x40",
        "or $4,$2,$0",
        "andi $5,$5,0x7f",
        "jal fn_39bac",
        "andi $5,$5,0xff",
        "or $4,$2,$0",
        "beq $0,$0,L4899c_48a64",
        "lbu $7,43($17)",
        "L4899c_48ac8:",
        "jal fn_04010",
        "sll $0,$0,0x0",
        "lbu $5,0($29)",
        "or $4,$2,$0",
        "andi $5,$5,0x3f",
        "jal fn_39bac",
        "andi $5,$5,0xff",
        "beq $0,$0,L4899c_48a78",
        "or $4,$2,$0",
        "L4899c_48aec:",
        "jal fn_3ab30",
        "or $4,$2,$0",
        "or $5,$2,$0",
        "jal fn_57844",
        "daddiu $4,$16,9696",
        "beq $0,$0,L4899c_48a50",
        "ld $4,8($29)",
        ".set pop",
    )
}

/// 0x53698: clears interrupt-mask bit `bit` (0 to 127) of the running processor.
#[inline(never)]
#[unsafe(export_name = "rb_fn_53698")]
#[unsafe(link_section = ".text.fn_53698")]
pub unsafe extern "C" fn interrupt_mask_clear(bit: u64) {
    let (reg, n) = mask_register(bit);
    unsafe { wr64(reg, rd64(reg) & !(1u64 << (n & 63))) }
}

/// 0x537e4: waits up to 64 reads of Hub register 13 for `value & mask == want`; 0 when bits 13:10
/// also equal `want`, else -1.
#[inline(never)]
#[unsafe(export_name = "rb_fn_537e4")]
#[unsafe(link_section = ".text.fn_537e4")]
pub unsafe extern "C" fn wait_register_13(mask: u64, want: u64) -> i64 {
    unsafe {
        for _ in 0..64 {
            let v = names::read_cp0_register(13);
            if v & mask == want {
                return if v & 0x3c00 == want { 0 } else { -1 };
            }
        }
        -1
    }
}

/// 0x53870: sets interrupt-mask bit `bit` (0 to 127) of the running processor.
#[inline(never)]
#[unsafe(export_name = "rb_fn_53870")]
#[unsafe(link_section = ".text.fn_53870")]
pub unsafe extern "C" fn interrupt_mask_set(bit: u64) {
    let (reg, n) = mask_register(bit);
    unsafe { wr64(reg, rd64(reg) | (1u64 << (n & 63))) }
}

/// 0x5485c: read node `nasid`'s MD_SLOTID_USTAT through the I2C window alias and hand its low byte
/// to the slot-identity decoder.
#[unsafe(export_name = "rb_fn_5485c")]
#[unsafe(link_section = ".text.fn_5485c")]
#[inline(never)]
pub unsafe extern "C" fn node_slot_id(nasid: u64) -> u64 {
    unsafe { names::local_slot_byte(rd64((nasid << 32).wrapping_add(got::<GOT_I2C>()) + 0x48) & 0xff) }
}

/// 0x556d8: clears bit `n` of MD_PERF_CNT0, between the PROM's interrupt-mask enter and leave calls.
#[unsafe(export_name = "rb_fn_556d8")]
#[unsafe(link_section = ".text.fn_556d8")]
#[inline(never)]
pub unsafe extern "C" fn clear_perf_cnt0_bit(n: u64) {
    unsafe {
        names::slice_pair_wait(n);
        let reg = slot!(S_MD_PERF_CNT0);
        let keep: u64;
        asm!("li {m}, 1", "dsllv {m}, {m}, {n}", "nor {m}, {m}, $zero", m = out(reg) keep, n = in(reg) n, options(pure, nomem, nostack));
        wr64(reg, rd64(reg) & keep);
        names::clear_slice_pend_level();
    }
}

/// 0x5571c: takes lock `bit` with no time limit. Hand-written so the saved return address sits where SGI's does.
#[unsafe(export_name = "rb_fn_5571c")]
#[unsafe(link_section = ".text.fn_5571c")]
#[unsafe(naked)]
pub unsafe extern "C" fn lock_bit(_bit: u64) -> u64 {
    core::arch::naked_asm!(
        ".set push",
        ".set noreorder",
        "daddiu $sp, $sp, -16",
        "sd $ra, 0($sp)",
        "jal fn_546b0",
        "move $a1, $zero",
        "ld $ra, 0($sp)",
        "jr $ra",
        "daddiu $sp, $sp, 16",
        ".set pop",
    )
}

/// 0x56548: acknowledges the processor's PI error status; returns 1 on every path.
#[unsafe(export_name = "rb_fn_56548")]
#[unsafe(link_section = ".text.ovf.fn_56548")]
#[inline(never)]
pub unsafe extern "C" fn pi_error_ack() -> u64 {
    unsafe {
        let mut jmp = MaybeUninit::<[u64; 15]>::uninit();
        let b = jmp.as_mut_ptr() as u64;
        let cpu = rd64(got!(GOT_PI_CPU_NUM)) as i32 as i64 as u64;
        wr64(b + 112, cpu);
        let status = if cpu == 0 { rd64(got!(GOT_PI_ERR_STATUS_A)) } else { rd64(got!(GOT_PI_ERR_STATUS_B)) };
        if (status >> 25) & (u64::MAX >> 27) == 0x48_0041 && status >> 63 != 0 {
            return 1;
        }
        if names::set_handler(b, b + 104) != 0 {
            names::set_handler_plain(rd64(b + 104));
            wr64(got!(GOT_PI_ERR_INT_PEND), 0x30_0000);
            return 1;
        }
        if rd64(b + 112) == 0 {
            wr64(got!(GOT_PI_ERR_CLR_A), 0);
        } else {
            wr64(got!(GOT_PI_ERR_CLR_B), 0);
        }
        // The probe sits in the delay slot of the call that disarms the catcher, so its bus error is caught.
        jal_delay!("fn_5af4c", "ld $12, 0($12)", rd64(b + 104), 0u64, got!(GOT_IIO_ERR_PROBE), 0u64);
        1
    }
}

/// 0x5706c: resets the node's network-interface registers (protection, vector, age and I/O
/// protect registers) and sets the port parameters for the chip revision NI_STATUS reports.
#[unsafe(export_name = "rb_fn_5706c")]
#[unsafe(link_section = ".text.fn_5706c")]
#[inline(never)]
pub unsafe extern "C" fn ni_reset_state() {
    unsafe {
        let status = slot!(S_NI_STATUS);
        wr64(status, 0x2_0000);
        wr64(slot!(S_NI_PROTECTION), 1);
        wr64(slot!(S_NI_REG_18), slot!(S_NI_REG_18_VALUE));
        wr64(slot!(S_NI_DIAG_PARMS), 0);
        wr64(slot!(S_NI_VECTOR), 0);
        wr64(slot!(S_NI_VECTOR_DATA), 0);
        wr64(slot!(S_NI_VECTOR_STATUS), 0);
        wr64(slot!(S_NI_RETURN_VECTOR), 0);
        wr64(slot!(S_NI_VECTOR_READ_DATA), 0);
        wr64(slot!(S_NI_IO_PROTECT), !0);
        wr64(slot!(S_NI_AGE0), 0);
        wr64(slot!(S_NI_AGE1), 0);
        wr64(slot!(S_NI_AGE2), 0);
        wr64(slot!(S_NI_AGE3), 0);
        wr64(slot!(S_NI_AGE4), 0);
        wr64(slot!(S_NI_AGE5), 0);
        wr64(slot!(S_NI_AGE6), 0);
        wr64(slot!(S_NI_AGE7), 0);
        let rev = (rd64(status) >> 4) & 0xf;
        wr64(slot!(S_NI_PORT_PARMS), if rev == 2 { 2032 } else { 7152 });
        wr64(slot!(S_NI_PORT_ERROR), 0);
        let _ = rd64(slot!(S_NI_PORT_ERROR_CLR));
    }
}

/// 0x5714c: programs the PI error and arbitration registers (0x490, 0x4b8, NACK counters, and with
/// `a1` the spool compare words). Does nothing when `a2` is zero.
#[unsafe(export_name = "rb_fn_5714c")]
#[unsafe(link_section = ".text.ovf.fn_5714c")]
#[inline(never)]
pub unsafe extern "C" fn pi_error_setup(a0: u64, a1: u64, a2: u64) {
    unsafe {
        if a2 == 0 {
            return;
        }
        let ctl = slot!(S_PI_490);
        wr64(ctl, a0 & !0x10);
        if a0 & 0x10 != 0
            && rd64(slot!(S_PI_CPU_PRESENT_A)) != 0
            && rd64(slot!(S_PI_CPU_PRESENT_B)) != 0
        {
            wr64(ctl, rd64(ctl) | 0x10);
        }
        wr64(slot!(S_PI_4B8), 0xf_ffff);
        let rev = (rd64(slot!(S_NI_STATUS)) >> 4) & 0xf;
        if rev == 2 {
            crate::console::console_printf((slot!(S_POOL_B) + 18768) as *const u8);
            wr64(slot!(S_PI_4A8), 0);
            wr64(slot!(S_PI_4B0), 0);
        } else {
            if rd64(slot!(S_PI_CPU_PRESENT_A)) != 0 {
                wr64(slot!(S_PI_4A8), 0x10_0000);
            }
            if rd64(slot!(S_PI_CPU_PRESENT_B)) != 0 {
                wr64(slot!(S_PI_4B0), 0x10_0000);
            }
        }
        if a1 != 0 {
            if rd64(slot!(S_PI_CPU_PRESENT_B)) == 0 {
                wr64(slot!(S_PI_408), 0x1aa_aaaa);
            } else if rd64(slot!(S_PI_CPU_PRESENT_A)) == 0 {
                wr64(slot!(S_PI_410), 0x155_5555);
            } else {
                wr64(slot!(S_PI_408), 0x165_55aa);
                wr64(slot!(S_PI_410), 0x9a_aa55);
            }
        }
    }
}

/// 0x57288: sets PI_ERR_INT_PEND, reads (and so clears) the PI, MD and NI error-clear registers,
/// then sets IIO_IECLR.
#[unsafe(export_name = "rb_fn_57288")]
#[unsafe(link_section = ".text.ovf.fn_57288")]
#[inline(never)]
pub unsafe extern "C" fn hub_clear_errors() -> u64 {
    unsafe {
        wr64(slot!(S_PI_ERR_INT_PEND), !0);
        let _ = rd64(slot!(S_PI_ERR_STATUS1_A_RCLR));
        let _ = rd64(slot!(S_PI_ERR_STATUS1_B_RCLR));
        let _ = rd64(slot!(S_MD_DIR_ERROR_CLR));
        let _ = rd64(slot!(S_MD_MEM_ERROR_CLR));
        let _ = rd64(slot!(S_MD_MISC_ERROR_CLR));
        let _ = rd64(slot!(S_MD_PROTOCOL_ERROR_CLR));
        wr64(slot!(S_IIO_IECLR), !0);
        rd64(slot!(S_NI_PORT_ERROR_CLR))
    }
}

/// 0x572d8: node-level Hub init: error-pending and IECLR set-up, then the five table set-up
/// routines.
#[unsafe(export_name = "rb_fn_572d8")]
#[unsafe(link_section = ".text.ovf.fn_572d8")]
#[inline(never)]
pub unsafe extern "C" fn hub_node_init() {
    unsafe {
        let v = names::hub_error_count_ok();
        wr64(slot!(S_RAM_104400), v);
        wr64(slot!(S_PI_ERR_INT_PEND), 12);
        if rd64(slot!(S_NI_PORT_ERROR)) & (16127 << 24) == 1 << 37 {
            let _ = rd64(slot!(S_NI_PORT_ERROR_CLR));
        }
        let hub = slot!(S_HUB_BASE);
        wr64(slot!(S_IIO_IECLR), 0x1_0000);
        names::read_hub_pi_errors(hub, slot!(S_RAM_104408));
        names::read_hub_md_errors(hub, slot!(S_RAM_104458));
        names::read_hub_io_state(hub, slot!(S_RAM_1044A8));
        names::read_hub_ni_status(hub, slot!(S_RAM_104568));
        names::read_hub_io_requests(hub, slot!(S_RAM_104588));
    }
}

/// 0x5847c: wait up to `ticks` of the real-time counter for the low byte of node `nasid`'s register at
/// local address 0x01a2_0000 to change. Returns 1 when it changed, 0 on timeout.
#[inline(never)]
#[unsafe(export_name = "rb_fn_5847c")]
#[unsafe(link_section = ".text.fn_5847c")]
pub unsafe extern "C" fn wait_remote_byte_change(nasid: u64, ticks: u64) -> u64 {
    unsafe {
        let start = names::usec_now();
        let reg = (nasid << 32).wrapping_add(got_m!(GOT_HUB_1A2_0000));
        let first = rd64(reg) & 0xff;
        let deadline = start.wrapping_add(ticks);
        if names::usec_now() >= deadline {
            return 0;
        }
        loop {
            if first != rd64(reg) & 0xff {
                return 1;
            }
            if names::usec_now() >= deadline {
                return 0;
            }
        }
    }
}

/// 0x58520: bring up the register pair at local address 0x01a2_0000 / 0x01a2_0008 of node `nasid`: write
/// a fixed sequence, check that the first reads back 0x7f in its low byte, then store a value derived
/// from fn_5485c. Returns 0, or -1 when the read-back is wrong.
#[inline(never)]
#[unsafe(export_name = "rb_fn_58520")]
#[unsafe(link_section = ".text.fn_58520")]
pub unsafe extern "C" fn init_remote_register_pair(nasid: u64) -> u64 {
    unsafe {
        let reg = (nasid << 32).wrapping_add(got_m!(GOT_HUB_1A2_0000));
        wr64(reg + 8, 128);
        wr64(reg, 127);
        wr64(reg + 8, 160);
        wr64(reg, 28);
        wr64(reg + 8, 128);
        if rd64(reg) & 0xff != 127 {
            return u64::MAX;
        }
        wr64(reg + 8, 128);
        let v = names::node_slot_id(nasid);
        wr64(reg, (v & 0xf) + 8);
        wr64(reg + 8, 192);
        0
    }
}

/// 0x5862c: let the hub's interrupt-pending bit settle. Writes 0x170 (0x171 when the second read of
/// the CPU number is 0) to the PI wait-state register around two loops that keep calling the heartbeat
/// helper while pend1's bit 49 (48) and this CPU's scratch bit hold, and ends with 0x70 (0x71).
#[inline(never)]
#[unsafe(export_name = "rb_fn_5862c")]
#[unsafe(link_section = ".text.ovf.fn_5862c")]
pub unsafe extern "C" fn wait_for_pi_handshake() {
    const DEADLINE: u64 = 0;
    const STATE: u64 = 8;
    const MASK: u64 = 16;
    const FIRST: u64 = 24;
    unsafe {
        sgi_frame!(32);
        wr64(fb!() + STATE, 0x55);
        wr64(fb!() + DEADLINE, 0);
        let cpu = names::cpu_number();
        wr64(fb!() + FIRST, names::cpu_number());
        wr64(fb!() + MASK, if cpu ^ 1 != 0 { SCR_CPU_A_OFF } else { SCR_CPU_B_OFF });
        if rd64(fb!() + FIRST) == 0 {
            wr64(got_m!(GOT_PI_WAIT_STATE), 0x171);
        }
        while (rd64(got_m!(GOT_PI_INT_PEND1)) << if rd64(fb!() + FIRST) != 0 { 14 } else { 15 }) as i64 >= 0
            && rd64(got_m!(GOT_IIO_SCRATCH0)) & rd64(fb!() + MASK) != 0
        {
            names::blink_led_step(fb!() + STATE, fb!() + DEADLINE);
        }
        wr64(got_m!(GOT_PI_WAIT_STATE), if rd64(fb!() + FIRST) != 0 { 0x170 } else { 0x71 });
        while ((rd64(got_m!(GOT_PI_INT_PEND1)) << if rd64(fb!() + FIRST) != 0 { 14 } else { 15 }) as i64) < 0
            && rd64(got_m!(GOT_IIO_SCRATCH0)) & rd64(fb!() + MASK) != 0
        {
            names::blink_led_step(fb!() + STATE, fb!() + DEADLINE);
        }
        if rd64(fb!() + FIRST) != 0 {
            wr64(got_m!(GOT_PI_WAIT_STATE), 0x70);
        }
        sgi_frame_end!(32);
    }
}

/// Writes `value` to this processor's progress indicator: `MD_LED0` plus 8 per processor on an
/// Origin 2000, the Origin 200 pair plus 0x20 per processor otherwise. Touches only k0 and k1.
#[unsafe(export_name = "rb_fn_5ab14")]
#[unsafe(link_section = ".text.fn_5ab14")]
#[unsafe(naked)]
pub unsafe extern "C" fn set_led(_value: u64) {
    naked_asm!(
        ".set push\n .set noreorder",
        "lui $27,0x9000\n dsll $27,$27,16\n ori $27,$27,0x1000\n dsll $27,$27,16\n ori $27,$27,0x90",
        "lw $27,0($27)",
        hub!("$26", PI, PI_CPU_NUM),
        "bnez $27,1f\n nop",
        "ld $27,0($26)",
        hub!("$26", MD_USER, MD_LED0),
        "b 2f\n dsll $27,$27,3",
        "1: ld $27,0($26)",
        hub!("$26", MD_USER, MD_ORIGIN200_LED_A),
        "dsll $27,$27,5",
        "2: daddu $26,$26,$27\n or $27,$zero,$4\n sd $27,0($26)",
        "jr $31\n nop",
        ".set pop",
    )
}

/// This node's number: bits 15:8 of `NI_STATUS_REV_ID`. Clobbers only v0 and at.
#[unsafe(export_name = "rb_fn_5ac1c")]
#[unsafe(link_section = ".text.fn_5ac1c")]
#[unsafe(naked)]
pub unsafe extern "C" fn node_number() -> u64 {
    naked_asm!(
        ".set push\n .set noreorder\n .set noat",
        "lui $2,0x9200\n dsll $2,$2,16\n ori $2,$2,0x160\n lui $1,1\n dsll $2,$2,16\n ori $1,$1,0xff00",
        "ld $2,0($2)\n and $2,$2,$1",
        "jr $31",
        "dsrl $2,$2,8",
        ".set pop",
    )
}

/// 0x44d8c: widget control bit 4 set, then wait.
#[unsafe(export_name = "rb_fn_44d8c")]
#[unsafe(link_section = ".text.fn_44d8c")]
#[inline(never)]
pub unsafe extern "C" fn ii_wcr_set_bit4(nasid: u64) {
    unsafe {
        let a = ii(nasid) + IIO_WCR;
        wr64(a, rd64(a) | 0x10);
        names::spin_delay(10000);
    }
}

/// 0x45350: waits `us` microseconds unless the PROM's flag word at flash 0xd1cf8 is set.
#[unsafe(export_name = "rb_fn_45350")]
#[unsafe(link_section = ".text.fn_45350")]
#[inline(never)]
pub unsafe extern "C" fn delay_unless_flagged(us: u64) {
    unsafe {
        let mut slot = us;
        core::ptr::write_volatile(&mut slot, us);
        if rd32(0xc000_0000_1fc0_0000 + 0xd1cf8) == 0 {
            names::delay_usec(us);
        }
    }
}



/// 0x39098: one blink step: after 1 ms, once the deadline word has passed, it moves on 100 ms, shows `*state` and flips its low byte.
#[inline(never)]
#[unsafe(export_name = "rb_fn_39098")]
#[unsafe(link_section = ".text.fn_39098")]
pub unsafe extern "C" fn blink_led_step(state: *mut u64, deadline: *mut u64) {
    unsafe {
        names::delay_usec(1000);
        if rd64(deadline as u64) == 0 {
            wr64(deadline as u64, names::usec_now());
        }
        let now = names::usec_now();
        let due = rd64(deadline as u64);
        if due < now {
            wr64(deadline as u64, due + 100_000);
            names::set_led(rd64(state as u64));
            wr64(state as u64, rd64(state as u64) ^ 0xff);
        }
    }
}



/// The per-node register whose low ten bits 0x39c8c sets: 32 KB below the table at gp-30192.
#[inline(always)]
unsafe fn freq_reg(node: i64) -> u64 {
    unsafe { got!(-30192) + ((node as u64) << 32) - 0x8000 }
}

#[inline(always)]
unsafe fn freq_reg_set(node: i64, low: u64) {
    unsafe {
        let r = freq_reg(node);
        wr64(r, (rd64(r) & !0x3ff) | low)
    }
}

/// 0x39c8c: resets the frequency registers of the two nodes a pair record names, warns when their Hub figures are 4 MHz
/// or more apart, and sets a PROM variable on both when their processor clocks differ.
#[inline(never)]
#[unsafe(export_name = "rb_fn_39c8c")]
#[unsafe(link_section = ".text.fn_39c8c")]
pub unsafe extern "C" fn reconcile_hub_frequencies(rec: u64) {
    unsafe {
        let na = rd16(rec + 34) as i16 as i64;
        let nb = rd16(rec + 546) as i16 as i64;
        let mem = got!(-30824);
        let hub_a = (rd64(mem + ((na as u64) << 32) + 0x78) / 1_000_000) as i32;
        let hub_b = (rd64(mem + ((nb as u64) << 32) + 0x78) / 1_000_000) as i32;
        let cpu_a = (rd64(mem + ((na as u64) << 32) + 0x70) / 1_000_000) as i32;
        let cpu_b = (rd64(mem + ((nb as u64) << 32) + 0x70) / 1_000_000) as i32;
        let known = |c: i32| c == 180 || c == 195;
        let clocks_known = known(cpu_a) && known(cpu_b);
        if clocks_known || hub_a == hub_b {
            freq_reg_set(na, 0x3f0);
            freq_reg_set(nb, 0x3f0);
            if clocks_known {
                return;
            }
        }
        if hub_a != hub_b {
            let (slow, diff) = if hub_b < hub_a { (nb, hub_a.wrapping_sub(hub_b)) } else { (na, hub_b.wrapping_sub(hub_a)) };
            if diff >= 4 {
                let t = got!(-31216) + 24376;
                names::console_printf(t);
                names::report_with_local_node(2, t);
            }
            freq_reg_set(slow, 0x3f0);
            if hub_a < hub_b && rd32(rec + 548) & 0x1_0000 != 0 {
                freq_reg_set(nb, 0x12);
            }
        }
        if cpu_a != cpu_b {
            let pool = got!(-31216);
            let v = rd32(pool + 24448);
            names::set_variable((na as u64), pool + 23576, (&raw const v as u64), 0);
            names::set_variable((nb as u64), pool + 23576, (&raw const v as u64), 0);
        }
    }
}



/// 0x44dcc: `(nasid)`: marks the node's own crossbow link up, waits up to 15 s for its usual neighbour's, then keeps the master link among ports 8 to 15
/// (NUMAlink flag first, master flag overriding) and clears the others' flag words. Gives 1.
#[unsafe(export_name = "rb_fn_44dcc")]
#[unsafe(link_section = ".text.fn_44dcc")]
#[inline(never)]
pub unsafe extern "C" fn select_xbow_master_link(nasid: u64) -> i64 {
    pad_frame!(2);
    unsafe {
        let base = k!(0x9200_0000_0000_0000) + (nasid << 32);
        let link = |p: u64| base + ((p & 7) << 6) + 284;
        let _ = rd32(base + 4);
        let me = interface_nibble(nasid);
        let mine = link(me);
        let ctl = rd64(base + 0x1e0_0000);
        wr32(mine, rd32(mine) | 1);
        if ((ctl << 34) as i64) < 0 {
            wr32(mine, rd32(mine) | 2);
        }
        delay_unless_flagged(500_000);
        let port = if me == 9 { 10 } else { 9 };
        if rd32(link(port)) & 1 == 0 && names::xbow_port_usable(base, port) != 0 {
            let start = names::usec_now();
            names::debug_printf(slot!(-31184) + 21168, 15u64);
            while rd32(link(port)) & 1 == 0 && names::usec_now() < start + 15_000_000 {}
        }
        let mut master = 0u64;
        let mut numa = 0u64;
        for p in 8..16u64 {
            if rd32(link(p)) & 1 == 0 {
                continue;
            }
            if master == 0 {
                master = p;
            }
            if rd32(link(p)) & 2 != 0 && numa == 0 {
                numa = p;
            }
            if rd32(link(p)) & 4 != 0 {
                numa = p;
                master = p;
            }
        }
        if numa == 0 {
            names::debug_printf(slot!(-31184) + 21272, master);
            for i in 0..8u64 {
                if i != master.wrapping_sub(8) as i32 as i64 as u64 {
                    wr32(link(8 + i), 0);
                }
            }
        } else {
            master = numa;
            for p in 8..16u64 {
                if rd32(link(p)) & 1 != 0 && rd32(link(p)) & 2 == 0 {
                    names::console_printf(slot!(-31184) + 21208, p);
                    wr32(link(p), 0);
                }
            }
        }
        if me == master {
            wr32(mine, rd32(mine) | 5);
        }
        1
    }
}

/// 0x4793c: `(table)`: for each type 1 record (512 bytes each, count at +8), stores LLAddr at +0x418 of the record's node's Hub window at 0x1800000.
#[unsafe(export_name = "rb_fn_4793c")]
#[unsafe(link_section = ".text.fn_4793c")]
#[inline(never)]
pub unsafe extern "C" fn store_lladdr_per_cpu_record(table: u64) {
    unsafe {
        let mut i = 0i32;
        let mut rec = table;
        while i < rd32(table + 8) as i32 {
            if rd8(rec + 32) == 1 {
                let node = rd16(rec + 34) as i16 as i64 as u64;
                wr64(k!(0x9200_0000_0180_0000) + (node << 32) + 0x418, names::read_lladdr());
            }
            i += 1;
            rec += 512;
        }
    }
}

/// 0x5ab98: `(node, index, value)`: stores `value` at `index` of one of two register banks in `node`'s window: 8 bytes apart when
/// the node's machine-type word (at +0x90 of its PROM words) is 0, else 32 bytes apart from another base.
#[inline(never)]
#[unsafe(export_name = "rb_fn_5ab98")]
#[unsafe(link_section = ".text.fn_5ab98")]
pub unsafe extern "C" fn write_node_indexed_register(node: u64, index: u64, value: u64) {
    unsafe {
        let window = node << 32;
        let addr = if rd32(0x9000_0000_3000_0090u64.wrapping_add(window)) == 0 {
            0x9200_0000_01a2_0050u64.wrapping_add(window).wrapping_add(index << 3)
        } else {
            0x9200_0000_01a2_00a0u64.wrapping_add(window).wrapping_add(index << 5)
        };
        wr64(addr, value);
    }
}



/// Prints the range failure and warns, as every out-of-range clock ratio does.
#[inline(always)]
unsafe fn clock_ratio_failed(pool: u64) -> i64 {
    unsafe {
        names::console_printf(pool + 23392);
        names::report_with_local_node(2, pool + 23392);
        -1
    }
}

/// 0x4f770: `(select, var, node)`: compares the processor count register across a 100 us wait with the count in the top 16 bits of a
/// Hub block word, against the range for this machine's Hub and processor clocks; sets the port parameter register's low ten bits
/// and PROM variable `var` to a pass or fail text. Gives -1 after a failed block access or a ratio outside every range.
#[inline(never)]
#[unsafe(export_name = "rb_fn_4f770")]
#[unsafe(link_section = ".text.fn_4f770")]
pub unsafe extern "C" fn check_hub_clock_ratio(select: u64, var: i64, node: u64) -> i64 {
    unsafe {
        pad_frame!(2);
        let pool = got!(-31104);
        let mut readback = 0u64;
        let mut word = 0u64;
        let mut text = MaybeUninit::<[u64; 2]>::uninit();
        names::debug_printf(pool + 23184, select);
        names::debug_printf(pool + 23200, node);
        let hub = (rd64(got!(-30712)) / 1_000_000) as i32;
        let cpu = (rd64(got!(-30720)) / 1_000_000) as i32;
        names::debug_printf(pool + 23216, hub as i64);
        if cpu == 180 || cpu == 195 {
            return 0;
        }
        let mut port_saved = 0u64;
        if hub == 100 || hub == 97 {
            port_saved = (rd64(got!(-30176)) & !0x3ff) | 4;
            wr64(got!(-30176), port_saved);
        }
        let win = ((select as u32) << 16) as i32 as i64 as u64;
        if names::hub_block_read_local(node, 0, win, (&raw mut word as u64)) < 0 {
            names::console_printf(pool + 23232);
            return -1;
        }
        word = rd64(&raw mut word as u64);
        word = (word & 0x3ffff) | 0x40000;
        if hub == 90 {
            word = (word & !0x3ff) | 4;
        }
        if names::hub_block_write_local(node, 0, win, word) < 0 {
            names::console_printf(pool + 23256);
            return -1;
        }
        let start = names::read_cp0_register(9);
        let win_b = win | 0x10;
        if names::hub_block_write_local(node, 0, win_b, readback) < 0 {
            names::console_printf(pool + 23256);
            return -1;
        }
        names::delay_usec(100);
        let end = names::read_cp0_register(9);
        if names::hub_block_read_local(node, 0, win_b, (&raw mut readback as u64)) < 0 {
            names::console_printf(pool + 23232);
            return -1;
        }
        readback = rd64(&raw mut readback as u64);
        names::debug_printf(pool + 23280, start);
        names::debug_printf(pool + 23304, end);
        names::debug_printf(pool + 23320, readback);
        let elapsed = end.wrapping_sub(start);
        names::debug_printf(pool + 23344, elapsed);
        names::debug_printf(pool + 23368, readback >> 48);
        let count = readback >> 48;
        if count == 0 {
            return clock_ratio_failed(pool);
        }
        let rem = elapsed % 0xffff_ffff;
        let mut passed = false;
        if hub == 90 {
            let ratio = rem * 26 / count;
            if cpu == 225 {
                names::debug_printf(pool + 23440, ratio);
                if (63..69).contains(&ratio) {
                    passed = true;
                    word = (word & !0x3ff) | 0x3f0;
                    if names::hub_block_write_local(node, 0, win, word) < 0 {
                        names::console_printf(pool + 23256);
                        return -1;
                    }
                } else if !(57..63).contains(&ratio) {
                    return clock_ratio_failed(pool);
                }
            }
        }
        if hub == 100 || hub == 97 {
            let ratio = rem * 1170 / count;
            if cpu == 250 {
                names::debug_printf(pool + 23440, ratio);
                if (3126..3500).contains(&ratio) {
                    passed = true;
                } else if !(2701..3125).contains(&ratio) {
                    return clock_ratio_failed(pool);
                }
            } else if cpu == 300 {
                names::debug_printf(pool + 23440, ratio);
                if (3751..4500).contains(&ratio) {
                    passed = true;
                } else if !(3101..3750).contains(&ratio) {
                    return clock_ratio_failed(pool);
                }
            }
            if !passed {
                wr64(got!(-30176), (port_saved & !0x3ff) | if hub == 97 { 0x3f0 } else { 0x12 });
            } else if hub == 100 {
                names::console_printf(pool + 23456);
                names::report_with_local_node(2, pool + 23456);
                wr64(got!(-30176), (port_saved & !0x3ff) | 0x12);
            }
        }
        let buf = text.as_mut_ptr() as *mut u8;
        if passed {
            names::console_printf(pool + 23536);
            names::format_string((buf as u64), pool + 23568);
        } else {
            names::console_printf(pool + 23592);
            names::format_string((buf as u64), pool + 23624);
        }
        names::set_variable((var as u64), pool + 23576, (buf as *const u32 as u64), 0);
        0
    }
}
