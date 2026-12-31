//! klconfig subsystem. Offsets of every function: subsystems.tsv.

#![allow(clippy::missing_safety_doc, dead_code, unused_assignments, unused_unsafe)]

use crate::names;
use core::arch::{asm, naked_asm};
use core::mem::MaybeUninit;
use core::ptr::addr_of_mut;
use crate::hw::{rd16, rd32, rd64, rd8, wr16, wr32, wr64, wr8};

/// `ld` from SGI's global-pointer table, which holds every register address and tag the PROM uses.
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

/// The address `$off` bytes above the stack pointer: the frame slot SGI's routine uses.
macro_rules! sp_at {
    ($off:expr) => {{
        let r: u64;
        asm!("daddiu {r}, $sp, {o}", r = out(reg) r, o = const ($off) as i64, options(nomem, nostack, preserves_flags));
        r
    }};
}

/// Reserve a frame of `$n` doublewords, as SGI's routine has.
macro_rules! frame {
    ($f:ident, $n:expr) => {
        let mut $f = MaybeUninit::<[u64; $n]>::uninit();
        unsafe { asm!("/* {0} */", in(reg) $f.as_mut_ptr(), options(nostack)) };
    };
}

/// `ld` from SGI's global-pointer table, which holds the addresses and strings the PROM uses.
macro_rules! got_x {
    ($slot:expr) => {{
        let v: u64;
        unsafe {
            asm!("ld {v}, {s}($gp)", v = out(reg) v, s = const $slot,
                 options(readonly, nostack, preserves_flags))
        };
        v
    }};
}

/// A doubleword of SGI's global-pointer table.
macro_rules! g {
    ($slot:expr) => {{
        let v: u64;
        unsafe { asm!("ld {v}, {s}($gp)", v = out(reg) v, s = const $slot, options(readonly, nostack, preserves_flags)) };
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

/// 32-bit `sll`: the result is sign-extended to 64 bits, as the register holds it.
#[inline(always)]
fn sll(v: u64, n: u32) -> u64 {
    ((v as u32) << n) as i32 as i64 as u64
}

const FLASH_HUB_MACHINE_TYPE: u64 = 0x9000_0000_1000_0090; // nonzero on an Origin 200

const FLASH_HUB_CONFIG_FLAGS: u64 = 0x9000_0000_1000_00a8; // bit 0 clear on a deskside

// Per-slot tables of 32-bit words in SGI's image, read in place.
const SLOT_TABLE: u64 = 0xc000_0000_1fcd_4cc8;

const GOT_SLOTID_USTAT: i64 = -29808; // MD_SLOTID_USTAT (0x22_0048)

/// One entry of the PROM's pointer table, addressed from SGI's global pointer: a register address
/// or the start of a text block. Read in place, as SGI's code does.
#[inline(always)]
unsafe fn got<const OFF: i64>() -> u64 {
    let v: u64;
    unsafe { asm!("ld {v}, {off}($gp)", v = out(reg) v, off = const OFF, options(nostack, readonly, pure)) };
    v
}

/// SGI's code reaches its flash through the mapped window; strings are read in place from there.
const FLASH: u64 = 0xc000_0000_1fc0_0000;

const STR_BANK_TAG_FMT: u64 = STR_POOL_B + 0x6d00;

// Messages in flash, by flash offset.
const STR_POOL_B: u64 = 0x65fe8;

const GOT_MACHINE_WORD: i32 = -30880; // the boot flash word at 0x90, through the uncached window

const GOT_KLCONFIG_TAG: i32 = -30040; // the tag stored in each board entry

/// The window of a node's RAM through the cached XKPHYS alias: node number in bits 39:32.
const NODE_RAM: u64 = 0x9600_0000_0000_0000;

const MASK40: u64 = u64::MAX >> 24;

const MSG_NO_ENTRY: u64 = POOL_B + 23480;

const MSG_NO_HEAP: u64 = POOL_B + 23536;

const MSG_NO_BOARD: u64 = POOL_B + 26768;

/// String bases in flash (the gp table's first entries) and the texts of the node-heap errors, from them.
const POOL_B: u64 = 0xc000_0000_1fc6_5fe8;

const MSG_NO_ENTRY_A: u64 = POOL_B_t + 22632;

const MSG_NO_HEAP_A: u64 = POOL_B_t + 22688;

const MSG_NO_ENTRY_B: u64 = POOL_B_t + 22440;

const MSG_NO_HEAP_B: u64 = POOL_B_t + 22584;

const MSG_MATCH: u64 = POOL_B_t + 22488;

const MSG_NO_MATCH: u64 = POOL_B_t + 22536;

const NODE_RAM_t: u64 = 0x9600_0000_0000_0000;

/// The Hub I/O window's id register (+0x20008) in the block that `widget` shifted left 12 names.
const IO_ID: u64 = 0x2_0008;

const MSG_NO_RECORD: u64 = POOL_B_t + 24840;

const MSG_NOT_A_BOARD: u64 = POOL_B_t + 24800;

const MSG_NO_SERIAL: u64 = POOL_B_t + 24728;

const MSG_NO_BOARD_t: u64 = POOL_B_t + 22032;

/// The machine word in the boot flash (offset 0x90, through the uncached window) and the option flags word at 0xa8.
const MACHINE_WORD: u64 = 0x9000_0000_1000_0090;

const OPTION_FLAGS: u64 = 0x9000_0000_1000_00a8;

/// String base in flash (the gp table's first entry) for the lines the board-record builders print.
const POOL_B_t: u64 = 0xc000_0000_1fc6_5fe8;

const NODE_RAM_v: u64 = 0x9600_0000_0000_0000;

const POOL_A: u64 = FL + 0x6dfe8;

const POOL_B_w: u64 = FL + 0x65fe8;

/// The PROM's variable names (DisableA, Premium...) and one format.
const POOL_C: u64 = FL + 0x5dfe8;

/// A node's boot-flash header window: the PROM keeps its CPU clock, the CPU's mode word and a serial number there.
const NODE_FLASH: u64 = 0x9000_0000_3000_0000;

/// The node's Hub processor-interface block (uncached); the node number goes in bits 39:32.
const PI_BASE: u64 = 0x9200_0000_0180_0000;

/// The node's Hub memory-and-directory block.
const MD_BASE: u64 = 0x9200_0000_01a0_0000;

/// A word the PROM stores in a component record, taken from a 32-bit result as SGI's `sw` does.
#[inline(always)]
fn lo32(v: i64) -> u32 {
    v as u32
}

/// A string in a node's RAM copy is addressed by its offset in that node's window.
#[inline(always)]
fn node_ram(nasid: u64, off: u64) -> u64 {
    NODE_RAM_w | (off.wrapping_add(nasid << 32) & MASK40)
}

/// The module ID text of the node's board: the serial number text (copied up to ten characters, to a ';') goes to `new`'s name,
/// the part number after "Laser:" into the record. Does nothing when the node has no such text.
#[inline(always)]
unsafe fn parse_module_text(nasid: u64, node: u64, rec: u64, new: u64, buf: u64) {
    unsafe {
        let t = names::next_board_entry(node, 0, 2);
        if t == 0 {
            return;
        }
        let off = rd32(t + 80) as i32 as i64 as u64;
        if off == 0 {
            return;
        }
        let text = NODE_RAM_w | (off.wrapping_add((rd16(node + 32) as i16 as i64 as u64) << 32) & MASK40);
        let m = names::find_text(text, POOL_C + 9376);
        if m == 0 {
            return;
        }
        let m2 = names::find_text(m, POOL_C + 9392);
        let lim = buf + 10;
        let mut p = m2;
        if rd8(p + 7) == b';' {
            wr8(buf, 0);
        } else {
            let mut d = buf + 1;
            let mut nxt = p + 1;
            let mut more = d < lim;
            let mut n = 1u64;
            let c = rd8(p + 7);
            p = nxt;
            wr8(d - 1, c);
            if more {
                loop {
                    let c = rd8(nxt + 7);
                    nxt = p + 1;
                    d += 1;
                    more = d < lim;
                    if c == b';' {
                        break;
                    }
                    n += 1;
                    let c = rd8(p + 7);
                    p = nxt;
                    wr8(d - 1, c);
                    if !more {
                        break;
                    }
                }
            }
            if n < 10 {
                wr8(buf + n, 0);
            }
        }
        names::encode_serial_text(buf, new + 56);
        let mut r = m2;
        if r != 0 {
            r = names::find_text(r, POOL_C + 9400);
        }
        if r != 0 {
            let l = names::find_text(r, POOL_B_w + 21176);
            if l != 0 {
                wr64(rec + 24, names::strtoul(l + 6, 0, 16));
            }
        }
        let _ = nasid;
    }
}

/// The PROM global word at +20528 of its data page: zero until the board has been described.
#[inline(always)]
fn got_word() -> u64 {
    FL + 0xd1cf8
}

const FL: u64 = 0xc000_0000_1fc0_0000;

const NODE_RAM_w: u64 = 0x9600_0000_0000_0000;

const POOL_B_x: u64 = FL + 0x65fe8;

const NODE_RAM_x: u64 = 0x9600_0000_0000_0000;

const UNCACHED: u64 = 0x9600_0000_0000_0000;

const M40: u64 = 0xFF_FFFF_FFFF;

#[inline(always)]
fn sx32(v: u32) -> u64 {
    v as i32 as i64 as u64
}

#[inline(always)]
fn sx16(v: u16) -> u64 {
    v as i16 as i64 as u64
}

/// The text `n` past the first string pool.
#[inline(always)]
unsafe fn s1(n: u64) -> u64 {
    g!(-32744) + n
}



/// 0x6d70: `(code)`: the address of the PROM's data entry for the class `code & 0xf0`.
#[unsafe(export_name = "rb_fn_06d70")]
#[unsafe(link_section = ".text.fn_06d70")]
#[unsafe(naked)]
pub unsafe extern "C" fn class_entry() {
    naked_asm!(
        ".set push",
        ".set noreorder",
        ".set noat",
        "andi $2, $4, 0xf0",
        "addiu $4, $0, 32",
        "beq $2, $0, 1f",
        "addiu $5, $0, 240",
        "addiu $1, $0, 80",
        "beq $2, $1, 1f",
        "addiu $3, $0, 16",
        "beq $2, $3, 3f",
        "lui $3, 0x1fc6",
        "beq $2, $4, 4f",
        "daddiu $3, $3, 24552",
        "beq $2, $5, 2f",
        "lui $2, 0xc000",
        "lui $2, 0xc000",
        "daddiu $2, $2, 0",
        "dsll32 $2, $2, 0x0",
        "dadd $2, $2, $3",
        "daddiu $2, $2, 27872",
        "jr $31",
        "nop",
        "1:",
        "lui $2, 0xc000",
        "lui $3, 0x1fc6",
        "daddiu $2, $2, 0",
        "daddiu $3, $3, -8216",
        "dsll32 $2, $2, 0x0",
        "dadd $2, $2, $3",
        "jr $31",
        "daddiu $2, $2, 11952",
        "2:",
        "lui $3, 0x1fc6",
        "daddiu $2, $2, 0",
        "daddiu $3, $3, 24552",
        "dsll32 $2, $2, 0x0",
        "dadd $2, $2, $3",
        "jr $31",
        "daddiu $2, $2, 27864",
        "3:",
        "lui $2, 0xc000",
        "lui $3, 0x1fc6",
        "daddiu $2, $2, 0",
        "daddiu $3, $3, 24552",
        "dsll32 $2, $2, 0x0",
        "dadd $2, $2, $3",
        "jr $31",
        "daddiu $2, $2, 27856",
        "4:",
        "lui $2, 0xc000",
        "lui $3, 0x1fc6",
        "daddiu $2, $2, 0",
        "daddiu $3, $3, 24552",
        "dsll32 $2, $2, 0x0",
        "dadd $2, $2, $3",
        "jr $31",
        "daddiu $2, $2, 27096",
        ".set pop",
    )
}

/// 0x9124: `(nasid, kind)`: byte 6 of the board record of `kind` when it belongs to `nasid`, else 2.
#[unsafe(export_name = "rb_fn_09124")]
#[unsafe(link_section = ".text.fn_09124")]
#[unsafe(naked)]
pub unsafe extern "C" fn board_class() {
    naked_asm!(
        ".set push",
        ".set noreorder",
        ".set noat",
        "dsll32 $9, $4, 0x0",
        "addiu $11, $0, -53",
        "dsll32 $11, $11, 0x19",
        "daddu $8, $11, $9",
        "ori $12, $8, 0x2000",
        "addiu $10, $0, -1",
        "ld $12, 72($12)",
        "dsrl $10, $10, 0x18",
        "and $12, $12, $10",
        "or $8, $8, $12",
        "lw $8, 20($8)",
        "daddiu $29, $29, -16",
        "or $2, $5, $0",
        "sd $4, 0($29)",
        "or $4, $0, $0",
        "beq $8, $0, 1f",
        "sd $31, 8($29)",
        "daddu $4, $8, $9",
        "and $4, $10, $4",
        "or $4, $11, $4",
        "1:",
        "jal fn_45884",
        "andi $5, $2, 0xff",
        "addiu $4, $0, 2",
        "beq $2, $0, 2f",
        "ld $31, 8($29)",
        "ld $6, 0($29)",
        "lh $5, 32($2)",
        "bne $5, $6, 2f",
        "nop",
        "lbu $4, 6($2)",
        "2:",
        "or $2, $4, $0",
        "jr $31",
        "daddiu $29, $29, 16",
        ".set pop",
    )
}

/// 0x18e78: `(base, n)`: bit 5 of the word at +316 of record `n & 7` (64 bytes each) of `base`, as 0 or 1.
#[inline(never)]
#[unsafe(export_name = "rb_fn_18e78")]
#[unsafe(link_section = ".text.fn_18e78")]
pub unsafe extern "C" fn port_bit5(base: u64, n: u64) -> u64 {
    unsafe { ((rd32(base + ((n & 7) << 6) + 316) >> 5) & 1) as u64 }
}

/// 0x18eb4: `(node, key)`: for each valid slot whose id byte equals `key`, clears it and issues a flush command, waiting for it to finish.
#[unsafe(naked)]
#[unsafe(export_name = "rb_fn_18eb4")]
#[unsafe(link_section = ".text.fn_18eb4")]
pub unsafe extern "C" fn flush_slot() {
    naked_asm!(
        ".set push",
        ".set noreorder",
        ".set noat",
        "or $8, $0, $0",
        "addiu $10, $0, 8",
        "ld $12, -30888($28)",
        "addiu $11, $0, -1",
        "dsll32 $9, $4, 0x0",
        "dsrl $11, $11, 0x1a",
        "daddu $9, $9, $12",
        "beq $0, $0, .Lbc_18ef4",
        "or $7, $9, $0",
        ".Lbc_18ed8:",
        "ld $12, 904($9)",
        "andi $12, $12, 0x10",
        "bne $12, $0, .Lbc_18ed8",
        "nop",
        ".Lbc_18ee8:",
        "addiu $8, $8, 1",
        ".Lbc_18eec:",
        "beq $8, $10, .Lbc_18f3c",
        "daddiu $7, $7, 8",
        ".Lbc_18ef4:",
        "ld $6, 776($7)",
        "dsll $13, $6, 0x7",
        "bgez $13, .Lbc_18ee8",
        "dsrl $14, $6, 0x3",
        "and $14, $11, $14",
        "dsll $14, $14, 0x3",
        "dsrl $14, $14, 0x18",
        "andi $14, $14, 0xff",
        "bne $5, $14, .Lbc_18ee8",
        "ori $24, $8, 0x10",
        "sd $0, 776($7)",
        "sd $24, 904($9)",
        "ld $15, 904($9)",
        "andi $15, $15, 0x10",
        "bne $15, $0, .Lbc_18ed8",
        "nop",
        "beq $0, $0, .Lbc_18eec",
        "addiu $8, $8, 1",
        ".Lbc_18f3c:",
        "jr $31",
        "nop",
        ".set pop",
    )
}

/// 0x18f44: `(rec)`: 1 when byte 5 of `rec` is '1' and one of its links 1, 2, 3 or 6 leads to a record whose byte 5 is 17.
#[unsafe(naked)]
#[unsafe(export_name = "rb_fn_18f44")]
#[unsafe(link_section = ".text.fn_18f44")]
pub unsafe extern "C" fn has_peer() {
    naked_asm!(
        ".set push",
        ".set noreorder",
        ".set noat",
        "lbu $1, 5($4)",
        "addiu $2, $0, 49",
        "daddiu $29, $29, -16",
        "beq $1, $2, .Lbc_18f64",
        "sd $31, 0($29)",
        "or $2, $0, $0",
        ".Lbc_18f5c:",
        "jr $31",
        "daddiu $29, $29, 16",
        ".Lbc_18f64:",
        "jal fn_50320",
        "addiu $5, $0, 9",
        "addiu $13, $0, 17",
        "beq $2, $0, .Lbc_18fec",
        "ld $31, 0($29)",
        "addiu $12, $0, -1",
        "addiu $11, $0, 7",
        "or $8, $12, $0",
        "addiu $9, $0, -53",
        "addiu $10, $0, 1",
        "dsll32 $9, $9, 0x19",
        "or $4, $10, $0",
        "beq $0, $0, .Lbc_18fa4",
        "dsrl $8, $8, 0x18",
        ".Lbc_18f9c:",
        "beq $4, $11, .Lbc_18fe4",
        "daddiu $2, $2, 8",
        ".Lbc_18fa4:",
        "sllv $14, $10, $4",
        "andi $14, $14, 0x4e",
        "beq $14, $0, .Lbc_18f9c",
        "addiu $4, $4, 1",
        "lh $7, 80($2)",
        "beq $7, $12, .Lbc_18f9c",
        "dsll32 $24, $7, 0x0",
        "lw $15, 84($2)",
        "daddu $15, $15, $24",
        "and $15, $8, $15",
        "or $15, $9, $15",
        "lbu $15, 5($15)",
        "bne $13, $15, .Lbc_18f9c",
        "nop",
        "beq $0, $0, .Lbc_18f5c",
        "addiu $2, $0, 1",
        ".Lbc_18fe4:",
        "beq $0, $0, .Lbc_18f5c",
        "or $2, $0, $0",
        ".Lbc_18fec:",
        "beq $0, $0, .Lbc_18f5c",
        "or $2, $0, $0",
        ".set pop",
    )
}

/// 0x18ff4: `(rec, out, mask)`: stores the address of each link in `mask` that leads to a record whose byte 5 is 17 and returns how many; -1 when `rec` has no link table.
#[unsafe(naked)]
#[unsafe(export_name = "rb_fn_18ff4")]
#[unsafe(link_section = ".text.fn_18ff4")]
pub unsafe extern "C" fn collect_peers() {
    naked_asm!(
        ".set push",
        ".set noreorder",
        ".set noat",
        "daddiu $29, $29, -32",
        "sd $16, 16($29)",
        "or $16, $6, $0",
        "sd $17, 8($29)",
        "or $17, $5, $0",
        "sd $31, 0($29)",
        "jal fn_50320",
        "addiu $5, $0, 9",
        "ld $31, 0($29)",
        "beq $2, $0, .Lbc_190ac",
        "addiu $15, $0, 17",
        "addiu $14, $0, -1",
        "or $11, $0, $0",
        "addiu $13, $0, 7",
        "or $9, $14, $0",
        "addiu $6, $0, -53",
        "addiu $12, $0, 1",
        "dsll32 $6, $6, 0x19",
        "or $7, $12, $0",
        "beq $0, $0, .Lbc_19050",
        "dsrl $9, $9, 0x18",
        ".Lbc_19048:",
        "beq $7, $13, .Lbc_19098",
        "daddiu $2, $2, 8",
        ".Lbc_19050:",
        "sllv $8, $12, $7",
        "and $8, $16, $8",
        "beq $8, $0, .Lbc_19048",
        "addiu $7, $7, 1",
        "lh $8, 80($2)",
        "beq $8, $14, .Lbc_19048",
        "dsll32 $24, $8, 0x0",
        "lw $10, 84($2)",
        "daddu $10, $10, $24",
        "and $10, $9, $10",
        "or $10, $6, $10",
        "lbu $24, 5($10)",
        "bne $15, $24, .Lbc_19048",
        "nop",
        "daddiu $17, $17, 8",
        "addiu $11, $11, 1",
        "beq $0, $0, .Lbc_19048",
        "sd $10, -8($17)",
        ".Lbc_19098:",
        "or $2, $11, $0",
        ".Lbc_1909c:",
        "ld $16, 16($29)",
        "ld $17, 8($29)",
        "jr $31",
        "daddiu $29, $29, 32",
        ".Lbc_190ac:",
        "addiu $11, $0, -1",
        "beq $0, $0, .Lbc_1909c",
        "or $2, $11, $0",
        ".set pop",
    )
}

/// 0x190b8: `(nasid, out, n)`: clears `n` doublewords at `out`, finds the node's hub record and the board it names, and leaves up to two records in `out`;
/// -1 with a console line when the node has none.
#[inline(never)]
#[unsafe(export_name = "rb_fn_190b8")]
#[unsafe(link_section = ".text.ovf.fn_190b8")]
pub unsafe extern "C" fn chain_boards(nasid: u64, out: u64, n: u64) -> i64 {
    unsafe {
        names::bzero(out, n << 3);
        let a1 = nasid << 32;
        let base = UNCACHED.wrapping_add(a1);
        let v1 = rd64((base | 0x2000) + 72) & M40;
        let w = sx32(rd32((base | v1) + 20));
        let a0 = if w == 0 { 0 } else { UNCACHED | (M40 & w.wrapping_add(a1)) };
        let hub = names::find_in_list(a0, 17);
        if hub == 0 {
            names::console_printf(s1(27128), nasid);
            return -1;
        }
        if rd32(g!(-30880)) != 0 {
            wr64(out, hub);
            return 0;
        }
        let t = names::first_entry(hub, 2);
        if t == 0 {
            names::console_printf(s1(27176), nasid);
            wr64(out, hub);
            return -1;
        }
        let h = rd16(t + 60);
        if h as i16 == -1 {
            if names::probe_widget0(sx16(rd16(hub + 32))) == 0 {
                wr64(out, hub);
                return 0;
            }
            return link_warning(s1(27232), hub);
        }
        let s2 = UNCACHED | (M40 & sx32(rd32(t + 64)).wrapping_add(sx16(h) << 32));
        let k = rd8(s2 + 5);
        if k != 49 {
            if k == 17 {
                wr64(out + 8, s2);
                wr64(out, hub);
                return 0;
            }
            names::console_printf(s1(27344), sx16(rd16(hub + 32)));
            return -1;
        }
        chain_boards_piece(s2, out)
    }
}

/// Prints a link-down warning for the board record `rec` (its number and slot) and the numbering warning; gives -1. Its own piece to keep 0x190b8 in free flash.
#[inline(never)]
#[unsafe(export_name = "rb_fn_190b8_warn")]
#[unsafe(link_section = ".text.ovf.fn_190b8.warn")]
unsafe extern "C" fn link_warning(fmt: u64, rec: u64) -> i64 {
    unsafe {
        names::console_printf(fmt, sx16(rd16(rec + 32)), (rd8(rec + 10) & 15) as u64);
        names::console_printf(s1(27296));
    }
    -1
}

/// The rest of 0x190b8 for a board of kind 49: collects its chain of records into `out` (0x18ff4), through the router when the board names one. Its own piece: the
/// whole function does not fit one hole of free flash.
#[inline(never)]
#[unsafe(export_name = "rb_fn_190b8_chain")]
#[unsafe(link_section = ".text.ovf.fn_190b8.chain")]
pub(crate) unsafe extern "C" fn chain_boards_piece(s2: u64, out: u64) -> i64 {
    unsafe {
        let c = names::collect_peers(s2, out, 48);
        if c < 0 {
            return -1;
        }
        if names::has_peer(s2) != 0 {
            return if names::collect_peers(s2, out + ((c as u64) << 3), 78) < 0 { -1 } else { 0 };
        }
        let q = names::first_entry(s2, 9);
        if q == 0 {
            return -1;
        }
        let h = rd16(q + 120);
        if h as i16 != -1 {
            let a0 = UNCACHED | (M40 & sx32(rd32(q + 124)).wrapping_add(sx16(h) << 32));
            if rd8(a0 + 5) != 49 {
                return -1;
            }
            return if names::collect_peers(a0, out + ((c as u64) << 3), 48) < 0 { -1 } else { 0 };
        }
        if c <= 0 {
            return 0;
        }
        let end = out + ((c as u64) << 3);
        let mut p = out;
        loop {
            let e = rd64(p);
            p += 8;
            if rd8(e + 5) == 17 && names::probe_widget0(sx16(rd16(s2 + 32))) != 0 {
                return link_warning(s1(27408), s2);
            }
            if p == end {
                return 0;
            }
        }
    }
}

/// 0x3952c: `(rec)`: -1 for a null record or when 0x50320 finds no board for it (kind 2). Otherwise byte +24 of that board, or the halfword at +32 of `rec`
/// when bit 0 of the board's byte +2 is set.
#[inline(never)]
#[unsafe(export_name = "rb_fn_3952c")]
#[unsafe(link_section = ".text.fn_3952c")]
pub unsafe extern "C" fn board_unit(rec: u64) -> i64 {
    unsafe {
        if rec == 0 {
            return -1;
        }
        let h = rd16(rec + 32) as i16 as i64;
        let b = names::first_entry(rec, 2);
        if b == 0 {
            return -1;
        }
        if rd8(b + 2) & 1 == 0 { rd8(b + 24) as i64 } else { h }
    }
}

/// 0x3a2d0: `(nasid, out1, out2)`: looks up the node's board of kind 65 in the list its range's table names (0x45884), then that board's own record
/// (0x474a8, kind 4). Stores the first at `*out1` and the second at `*out2` when the pointer is not null. Gives 0, or -1 when either is missing.
#[inline(never)]
#[unsafe(export_name = "rb_fn_3a2d0")]
#[unsafe(link_section = ".text.fn_3a2d0")]
pub unsafe extern "C" fn find_board(nasid: u64, out1: u64, out2: u64) -> i64 {
    unsafe {
        let node = nasid << 32;
        let base = 0x9600_0000_0000_0000u64.wrapping_add(node);
        let tbl = rd64((base | 0x2000) + 72) & 0xff_ffff_ffff;
        let w = rd32((base | tbl) + 20) as i32 as i64 as u64;
        let list = if w != 0 { 0x9600_0000_0000_0000 | (w.wrapping_add(node) & 0xff_ffff_ffff) } else { 0 };
        let board = names::find_in_list(list, 65);
        if board == 0 {
            return -1;
        }
        let rec = names::next_board_entry(board, 0, 4);
        if rec == 0 {
            return -1;
        }
        if out1 != 0 {
            wr64(out1, board);
        }
        if out2 != 0 {
            wr64(out2, rec);
        }
        0
    }
}

/// 0x3a3a4: walks the module's eight board slots and prints the warnings about boards whose frequency does not match the backplane's (360 MHz); gives 0,
/// or -1 when the module's board is missing. SGI's instructions: the rebuild assembles to SGI's bytes.
#[unsafe(naked)]
#[unsafe(export_name = "rb_fn_3a3a4")]
#[unsafe(link_section = ".text.fn_3a3a4")]
pub unsafe extern "C" fn check_backplane_frequency(nasid: u64, flag: u64) -> i64 {
    naked_asm!(
        ".set push",
        ".set noreorder",
        ".set noat",
        "daddiu $29,$29,-128",
        "sd $31,88($29)",
        "sd $16,96($29)",
        "or $16,$4,$0",
        "sd $17,104($29)",
        "or $17,$5,$0",
        "jal fn_44c94",
        "sd $19,112($29)",
        "or $19,$2,$0",
        "beq $17,$0,L3a3a4_3a54c",
        "sd $18,120($29)",
        "or $4,$16,$0",
        "L3a3a4_3a3d4:",
        "daddiu $6,$29,8",
        "jal fn_3a2d0",
        "daddiu $5,$29,0",
        "beq $2,$0,L3a3a4_3a404",
        "or $2,$0,$0",
        "L3a3a4_3a3e8:",
        "ld $19,112($29)",
        "ld $31,88($29)",
        "ld $16,96($29)",
        "ld $18,120($29)",
        "ld $17,104($29)",
        "jr $31",
        "daddiu $29,$29,128",
        "L3a3a4_3a404:",
        "ld $4,8($29)",
        "lw $17,184($4)",
        "dsll32 $1,$16,0x0",
        "addiu $2,$0,-55",
        "dsll32 $2,$2,0x19",
        "daddu $1,$1,$2",
        "beq $19,$17,L3a3a4_3a464",
        "sd $1,72($29)",
        "or $4,$1,$0",
        "jal fn_42758",
        "or $5,$17,$0",
        "dsll32 $18,$2,0x10",
        "addiu $3,$0,-1",
        "dsra32 $18,$18,0x10",
        "beq $18,$3,L3a3a4_3a56c",
        "ld $4,-31200($28)",
        "or $4,$18,$0",
        "daddiu $6,$29,24",
        "jal fn_3a2d0",
        "daddiu $5,$29,16",
        "beq $2,$0,L3a3a4_3a57c",
        "ld $4,-31200($28)",
        "beq $0,$0,L3a3a4_3a3e8",
        "addiu $2,$0,-1",
        "L3a3a4_3a464:",
        "jal fn_3a21c",
        "or $5,$16,$0",
        "ld $24,-31200($28)",
        "or $17,$0,$0",
        "addiu $1,$19,-8",
        "sd $1,80($29)",
        "addiu $16,$0,8",
        "daddiu $31,$24,23744",
        "sd $31,64($29)",
        "or $18,$0,$0",
        "daddiu $25,$24,23832",
        "sd $25,48($29)",
        "daddiu $24,$24,23792",
        "beq $0,$0,L3a3a4_3a4bc",
        "sd $24,56($29)",
        "L3a3a4_3a4a0:",
        "jal fn_57844",
        "ld $4,64($29)",
        "L3a3a4_3a4a8:",
        "addiu $2,$0,8",
        "L3a3a4_3a4ac:",
        "addiu $17,$17,1",
        "daddiu $18,$18,8",
        "beq $17,$2,L3a3a4_3a534",
        "addiu $16,$16,1",
        "L3a3a4_3a4bc:",
        "ld $3,80($29)",
        "ld $4,8($29)",
        "beq $17,$3,L3a3a4_3a4a8",
        "daddu $4,$4,$18",
        "lbu $4,58($4)",
        "andi $4,$4,0x2",
        "beq $4,$0,L3a3a4_3a4ac",
        "addiu $2,$0,8",
        "ld $4,72($29)",
        "jal fn_42758",
        "or $5,$16,$0",
        "dsll32 $19,$2,0x10",
        "addiu $5,$0,-1",
        "dsra32 $19,$19,0x10",
        "beq $19,$5,L3a3a4_3a53c",
        "or $4,$19,$0",
        "daddiu $6,$29,40",
        "jal fn_3a2d0",
        "daddiu $5,$29,32",
        "bne $2,$0,L3a3a4_3a4a0",
        "or $5,$19,$0",
        "ld $4,48($29)",
        "jal fn_569cc",
        "or $6,$16,$0",
        "or $5,$16,$0",
        "ld $4,8($29)",
        "jal fn_3a20c",
        "or $6,$19,$0",
        "beq $0,$0,L3a3a4_3a4ac",
        "addiu $2,$0,8",
        "L3a3a4_3a534:",
        "beq $0,$0,L3a3a4_3a3e8",
        "or $2,$0,$0",
        "L3a3a4_3a53c:",
        "jal fn_57844",
        "ld $4,56($29)",
        "beq $0,$0,L3a3a4_3a4ac",
        "addiu $2,$0,8",
        "L3a3a4_3a54c:",
        "dsll32 $4,$16,0x0",
        "addiu $5,$0,-55",
        "dsll32 $5,$5,0x19",
        "daddu $4,$4,$5",
        "jal fn_3d124",
        "or $5,$2,$0",
        "beq $0,$0,L3a3a4_3a3d4",
        "or $4,$16,$0",
        "L3a3a4_3a56c:",
        "jal fn_57844",
        "daddiu $4,$4,23640",
        "beq $0,$0,L3a3a4_3a3e8",
        "addiu $2,$0,-1",
        "L3a3a4_3a57c:",
        "ld $6,24($29)",
        "ld $5,8($29)",
        "jal fn_569cc",
        "daddiu $4,$4,23688",
        "ld $6,24($29)",
        "or $5,$16,$0",
        "or $7,$18,$0",
        "ld $4,8($29)",
        "jal fn_3a238",
        "or $8,$17,$0",
        "beq $0,$0,L3a3a4_3a3e8",
        "or $2,$0,$0",
        ".set pop",
    )
}

/// 0x3a5ac: `(rec, v)`: stores `v` as a halfword at +32 and, for each of the record's `rd8(rec + 23)` words (from +36), at +34 of the address in the node's range
/// the word forms (as in 0x3bb8c).
#[inline(never)]
#[unsafe(export_name = "rb_fn_3a5ac")]
#[unsafe(link_section = ".text.ovf.fn_3a5ac")]
pub unsafe extern "C" fn set_unit_halfwords(rec: u64, v: u64) {
    unsafe {
        let mut n = rd8(rec + 23) as i64;
        wr16(rec + 32, v as u16);
        if n <= 0 {
            return;
        }
        let node = ((rec >> 32) & 0xff) << 32;
        let mut i = 0i64;
        let mut p = rec;
        loop {
            let a = (((rd32(p + 36) as i32 as i64 as u64).wrapping_add(node)) & 0xff_ffff_ffff) | 0x9600_0000_0000_0000;
            wr16(a + 34, v as u16);
            n = rd8(rec + 23) as i64;
            i += 1;
            p += 4;
            if i >= n {
                return;
            }
        }
    }
}

/// 0x3a60c: `(rec, v)`: stores `v` as a halfword at +32 and puts it in bits 63:32 of each of the three doublewords at +16, +8 and +0, keeping their low
/// bits under the mask at gp-30304.
#[inline(never)]
#[unsafe(export_name = "rb_fn_3a60c")]
#[unsafe(link_section = ".text.fn_3a60c")]
pub unsafe extern "C" fn set_halfword_fields(rec: u64, v: u64) {
    unsafe {
        wr16(rec + 32, v as u16);
        let w16 = rd64(rec + 16);
        let mask = g!(-30304);
        let w8 = rd64(rec + 8);
        let w0 = rd64(rec);
        let hi = v << 32;
        wr64(rec + 16, hi | (mask & w16));
        wr64(rec + 8, hi | (mask & w8));
        wr64(rec, hi | (mask & w0));
    }
}

/// 0x3a7dc: writes a text line describing a board (node, IO, baseio, router, midplane, graphics or unknown, by the high nibble of its byte +5) to the
/// log. SGI's instructions: the rebuild assembles to SGI's bytes.
#[unsafe(naked)]
#[unsafe(export_name = "rb_fn_3a7dc")]
#[unsafe(link_section = ".text.fn_3a7dc")]
pub unsafe extern "C" fn board_description(board: u64) {
    naked_asm!(
        ".set push",
        ".set noreorder",
        ".set noat",
        "lbu $7,5($4)",
        "daddiu $29,$29,-528",
        "addiu $1,$0,16",
        "andi $2,$7,0xf0",
        "sd $16,512($29)",
        "or $16,$4,$0",
        "beq $2,$1,L3a7dc_3a8f0",
        "sd $31,520($29)",
        "addiu $8,$0,33",
        "addiu $3,$0,32",
        "beq $2,$3,L3a7dc_3a8d0",
        "addiu $4,$0,48",
        "beq $2,$4,L3a7dc_3a910",
        "addiu $7,$0,240",
        "addiu $5,$0,64",
        "beq $2,$5,L3a7dc_3a928",
        "addiu $6,$0,80",
        "beq $2,$6,L3a7dc_3a940",
        "ld $5,-31216($28)",
        "beq $2,$7,L3a7dc_3a954",
        "ld $5,-31216($28)",
        "ld $5,-31216($28)",
        "L3a7dc_3a834:",
        "lbu $7,7($16)",
        "daddiu $4,$29,256",
        "ld $6,24($16)",
        "jal fn_581b4",
        "daddiu $5,$5,9648",
        "daddiu $5,$29,256",
        "jal fn_3aaf0",
        "daddiu $4,$29,0",
        "jal fn_54e20",
        "daddiu $4,$29,0",
        "ld $6,-31208($28)",
        "lw $6,21380($6)",
        "daddu $6,$6,$2",
        "sltiu $6,$6,1792",
        "bne $6,$0,L3a7dc_3a898",
        "ld $16,512($29)",
        "L3a7dc_3a874:",
        "jal fn_54e20",
        "daddiu $4,$29,0",
        "ld $8,-31208($28)",
        "ld $31,520($29)",
        "lw $7,21380($8)",
        "daddiu $29,$29,528",
        "daddu $7,$7,$2",
        "jr $31",
        "sw $7,21380($8)",
        "L3a7dc_3a898:",
        "jal fn_04010",
        "sll $0,$0,0x0",
        "or $16,$2,$0",
        "jal fn_54e20",
        "daddiu $4,$29,0",
        "daddiu $7,$2,1",
        "ld $5,-31208($28)",
        "or $4,$16,$0",
        "sll $7,$7,0x0",
        "daddiu $6,$29,0",
        "jal fn_3a64c",
        "lw $5,21380($5)",
        "beq $0,$0,L3a7dc_3a874",
        "ld $16,512($29)",
        "L3a7dc_3a8d0:",
        "beq $7,$8,L3a7dc_3a968",
        "ld $5,-31216($28)",
        "ld $5,-31216($28)",
        "daddiu $4,$29,0",
        "jal fn_581b4",
        "daddiu $5,$5,9568",
        "beq $0,$0,L3a7dc_3a834",
        "ld $5,-31216($28)",
        "L3a7dc_3a8f0:",
        "ld $5,-31216($28)",
        "lbu $7,8($4)",
        "daddiu $4,$29,0",
        "lh $6,32($16)",
        "jal fn_581b4",
        "daddiu $5,$5,9496",
        "beq $0,$0,L3a7dc_3a834",
        "ld $5,-31216($28)",
        "L3a7dc_3a910:",
        "ld $5,-31216($28)",
        "daddiu $4,$29,0",
        "jal fn_581b4",
        "daddiu $5,$5,9584",
        "beq $0,$0,L3a7dc_3a834",
        "ld $5,-31216($28)",
        "L3a7dc_3a928:",
        "ld $5,-31216($28)",
        "daddiu $4,$29,0",
        "jal fn_581b4",
        "daddiu $5,$5,9600",
        "beq $0,$0,L3a7dc_3a834",
        "ld $5,-31216($28)",
        "L3a7dc_3a940:",
        "daddiu $4,$29,0",
        "jal fn_581b4",
        "daddiu $5,$5,9616",
        "beq $0,$0,L3a7dc_3a834",
        "ld $5,-31216($28)",
        "L3a7dc_3a954:",
        "daddiu $4,$29,0",
        "jal fn_581b4",
        "daddiu $5,$5,9632",
        "beq $0,$0,L3a7dc_3a834",
        "ld $5,-31216($28)",
        "L3a7dc_3a968:",
        "daddiu $4,$29,0",
        "lbu $6,8($16)",
        "jal fn_581b4",
        "daddiu $5,$5,9536",
        "beq $0,$0,L3a7dc_3a834",
        "ld $5,-31216($28)",
        ".set pop",
    )
}

/// 0x3bb24: `(rec)`: stores at +14 the number the variable named by the PROM's text at +392 (+376 when the word at gp-30880 is set) holds for the node
/// the record's address names (default "0"). Gives that number.
#[inline(never)]
#[unsafe(export_name = "rb_fn_3bb24")]
#[unsafe(link_section = ".text.ovf.fn_3bb24")]
pub unsafe extern "C" fn set_unit_number(rec: u64) -> u64 {
    unsafe {
        let mut text = MaybeUninit::<[u64; 1]>::uninit();
        asm!("/* {0} */", in(reg) text.as_mut_ptr(), options(nostack));
        let buf = text.as_mut_ptr() as u64;
        let name = if rd32(g!(-30880)) == 0 { 392 } else { 376 };
        names::env_lookup((rec >> 32) & 0xff, g!(-31216) + name, buf, g!(-31216) + 1320, 0);
        let v = (names::parse_decimal(buf) as u64);
        wr16(rec + 14, v as u16);
        (v as u64)
    }
}

/// 0x3bb8c: `(rec, v)`: stores `v` at +24, then for each of the record's `rd8(rec + 23)` words (from +36) forms an address in the node's range
/// (0x96000000_00000000 plus the word and the node's bits, 40 bits) and, where the byte there is 2, stores `v` at +16 of it.
#[inline(never)]
#[unsafe(export_name = "rb_fn_3bb8c")]
#[unsafe(link_section = ".text.ovf.fn_3bb8c")]
pub unsafe extern "C" fn set_units(rec: u64, v: u64) {
    unsafe {
        let mut n = rd8(rec + 23) as i64;
        wr64(rec + 24, v);
        if n <= 0 {
            return;
        }
        let node = ((rec >> 32) & 0xff) << 32;
        let mut i = 0i64;
        let mut p = rec;
        loop {
            let a = (((rd32(p + 36) as i32 as i64 as u64).wrapping_add(node)) & 0xff_ffff_ffff) | 0x9600_0000_0000_0000;
            i += 1;
            p += 4;
            if rd8(a) == 2 {
                wr64(a + 16, v);
                n = rd8(rec + 23) as i64;
            }
            if i >= n {
                return;
            }
        }
    }
}

/// 0x3d124: `(rec, i)`: clears the word at +284 of the 64-byte slot `i & 7`.
#[inline(never)]
#[unsafe(export_name = "rb_fn_3d124")]
#[unsafe(link_section = ".text.fn_3d124")]
pub unsafe extern "C" fn clear_slot(rec: u64, i: u64) {
    unsafe { wr32(rec + ((i & 7) << 6) + 284, 0) }
}

/// 0x3ed94: a new entry of type `ty` in board record `rec` (0x41d20; none prints a line and gives 0): kind 49, slot, node, the
/// ID byte of the block `base + slot * 4096`, words cleared, and a 32-byte allocation from heap 2 at +48.
#[inline(never)]
#[unsafe(export_name = "rb_fn_3ed94")]
#[unsafe(link_section = ".text.ovf.fn_3ed94")]
pub unsafe extern "C" fn new_board_entry(base: u64, rec: u64, slot: u64, ty: u64) -> u64 {
    unsafe {
        let node = core::ptr::read_volatile((rec + 32) as *const i16) as i64 as u64;
        let e = names::add_board_entry(node, rec);
        if e == 0 {
            names::console_printf(MSG_NO_ENTRY_A, node);
            return 0;
        }
        wr8(e + 2, 49);
        wr8(e, ty as u8);
        wr64(e + 16, !0);
        crate::hw::wr16(e + 34, node as u16);
        wr8(e + 24, slot as u8);
        wr8(e + 32, (base >> 24) as u8);
        let id = rd32(base.wrapping_add(((slot as u32) << 12) as i32 as i64 as u64).wrapping_add(IO_ID));
        wr8(e + 64, 0);
        wr64(e + 40, 0);
        wr8(e + 3, id as u8);
        let mut p = e + 4;
        loop {
            wr32(p + 64, 0);
            if p == e + 64 {
                break;
            }
            p += 4;
        }
        let h = names::heap_alloc(node, 2, 32);
        wr32(e + 48, h as u32);
        if h as i32 == -1 {
            names::console_printf(MSG_NO_HEAP_A, node);
        }
        e
    }
}

/// 0x3f1a8: a pair of new entries (types 6 and 18) for board record `rec`, with the fields 0x3ed94 sets and a line, and bit 4 of
/// `rec`[9], when the node's table already holds a live node of this widget. Gives the entry or 0.
#[inline(never)]
#[unsafe(export_name = "rb_fn_3f1a8")]
#[unsafe(link_section = ".text.ovf.fn_3f1a8")]
pub unsafe extern "C" fn new_board_entry_pair(base: u64, rec: u64, slot: u64) -> u64 {
    unsafe {
        let node = core::ptr::read_volatile((rec + 32) as *const i16) as i64 as u64;
        let e = names::add_board_entry(node, rec);
        if e == 0 {
            names::console_printf(MSG_NO_ENTRY_B, node);
            return 0;
        }
        let r1 = names::node_number_5ac1c();
        let r2 = names::node_number_5ac1c();
        let r3 = names::node_number_5ac1c();
        let r4 = names::node_number_5ac1c();
        let page = |n: u64| NODE_RAM_t.wrapping_add(n << 32) | 0x2000;
        let root = (rd64(page(r1) + 72) & MASK40) | NODE_RAM_t.wrapping_add(r2 << 32);
        let area = (rd64(page(r3) + 72) & MASK40) | NODE_RAM_t.wrapping_add(r4 << 32);
        let p = (rd32(root + 16) as i32 as i64 as u64).wrapping_add(area);
        let hi = base >> 24;
        if rd64(p) != 0 && core::ptr::read_volatile((p + 34) as *const u8) as u64 == hi & 0xff {
            names::debug_printf(MSG_MATCH, hi & 0xff);
            let b = core::ptr::read_volatile((rec + 9) as *const u8);
            wr8(rec + 9, b | 0x10);
        } else {
            names::debug_printf(MSG_NO_MATCH, hi & 0xff);
        }
        wr64(e + 16, !0);
        wr8(e + 2, 17);
        wr8(e, 6);
        wr8(e + 24, slot as u8);
        let id = rd32(base.wrapping_add(((slot as u32) << 12) as i32 as i64 as u64).wrapping_add(IO_ID));
        wr8(e + 3, id as u8);
        let n = |at: u64| core::ptr::read_volatile((rec + at) as *const i16) as u16;
        crate::hw::wr16(e + 76, 0);
        wr32(e + 100, !0);
        wr8(e + 96, 0);
        wr64(e + 88, !0);
        wr8(e + 74, 17);
        wr8(e + 72, 19);
        wr8(e + 32, hi as u8);
        crate::hw::wr16(e + 34, n(32));
        crate::hw::wr16(e + 132, 0);
        wr32(e + 156, !0);
        wr8(e + 152, 0);
        wr64(e + 144, !0);
        wr8(e + 130, 17);
        wr8(e + 128, 18);
        wr8(e + 75, 255);
        wr8(e + 104, hi as u8);
        crate::hw::wr16(e + 106, n(32));
        wr8(e + 131, id as u8);
        wr8(e + 160, hi as u8);
        crate::hw::wr16(e + 162, n(32));
        let h = names::heap_alloc(node, 2, 32);
        wr32(e + 176, h as u32);
        if h as i32 == -1 {
            names::console_printf(MSG_NO_HEAP_B, node);
        }
        e
    }
}

/// 0x3f4e4: with the machine word set, reads the identity chip of widget `x`'s block `sel` and files its serial through 0x3e34c
/// into the node's first 'A' board entry, which must be of kind 26; a failed read files 0 and prints.
#[inline(never)]
#[unsafe(export_name = "rb_fn_3f4e4")]
#[unsafe(link_section = ".text.ovf.fn_3f4e4")]
pub unsafe extern "C" fn file_identity(x: u64, sel: u64) {
    unsafe {
        if rd32(MACHINE_WORD) == 0 {
            return;
        }
        let off: i64 = if (sel as i64) < 2 {
            ((sel as u32) << 21).wrapping_add(0x20_0000) as i32 as i64
        } else {
            ((sel as u32) << 20).wrapping_add(0x40_0000) as i32 as i64
        };
        let t = (off as u64).wrapping_add(x);
        let mut serial = [0u8; 8];
        let read = names::read_node_identity(t + 48, t + 52, serial.as_mut_ptr() as u64);
        let n32 = (((x >> 32) & 0xff) as u16 as i16 as i64 as u64) << 32;
        let node = NODE_RAM_t.wrapping_add(n32);
        let root = node | (rd64(node | 0x2000 | 72) & MASK40);
        let w = rd32(root + 20);
        let a0 = if w != 0 { NODE_RAM_t | ((w as i32 as i64 as u64).wrapping_add(n32) & MASK40) } else { 0 };
        let rec = names::find_in_list(a0, 65);
        if rec == 0 || rd32(rec + 36) == 0 {
            names::console_printf(MSG_NO_RECORD);
            return;
        }
        let first = rd32(rec + 36 + 4 * core::ptr::read_volatile((rec + 23) as *const u8) as u64) as i32 as i64 as u64;
        let q = NODE_RAM_t | (first.wrapping_add(((rec >> 32) & 0xff) << 32) & MASK40);
        if core::ptr::read_volatile(q as *const u8) != 26 {
            names::console_printf(MSG_NOT_A_BOARD);
            return;
        }
        let mut v: u64 = 0;
        if read != 0 {
            names::console_printf(MSG_NO_SERIAL);
        } else {
            for b in &serial[..6] {
                v = (v << 8) | core::ptr::read_volatile(b) as u64;
            }
        }
        names::scramble_serial(v, q + 56);
    }
}

/// 0x40594: builds the Bridge component record of the widget at `bridge` (its ID word gives the part and revision); gives the
/// record, or 0 when none could be allocated.
#[inline(never)]
#[unsafe(export_name = "rb_fn_40594")]
#[unsafe(link_section = ".text.fn_40594")]
pub unsafe extern "C" fn bridge_component(bridge: u64, node: u64, slot: u64) -> u64 {
    unsafe {
        let nasid = rd16(node + 32) as i16 as i64 as u64;
        let rec = names::add_board_entry(nasid);
        if rec == 0 {
            names::console_printf(POOL_B_w + 22232, nasid);
            return 0;
        }
        wr8(rec + 2, 1);
        wr8(rec + 1, 2);
        wr8(rec, 5);
        wr64(rec + 16, rd64(node + 24));
        wr8(rec + 24, slot as u8);
        wr32(rec + 28, u32::MAX);
        wr16(rec + 34, rd16(node + 32));
        wr8(rec + 32, (bridge >> 24) as u8);
        let id = rd32(bridge + 4);
        wr8(rec + 57, 7);
        wr8(rec + 56, 255);
        wr16(rec + 10, (id >> 12) as u16);
        wr8(rec + 3, (id >> 28) as u8);
        let r = names::heap_alloc(nasid, 2, 104);
        wr32(rec + 48, lo32(r));
        if r as i32 == -1 {
            names::console_printf(POOL_B_w + 22288, nasid);
        }
        rec
    }
}

/// 0x40e84: describes the widget at `bridge`: parses the board text's Laser part number into `node`, builds its Bridge record
/// (0x40594) and copies the text to the node's RAM. Gives 1 when status bit 5 (+12) is set.
#[inline(never)]
#[unsafe(export_name = "rb_fn_40e84")]
#[unsafe(link_section = ".text.fn_40e84")]
pub unsafe extern "C" fn describe_widget(node: u64, bridge: u64, flags: u64, name: u64, text: u64, out: u64) -> u64 {
    unsafe {
        if bridge == 0 {
            names::console_printf(POOL_A + 18960);
            return 0;
        }
        if node == 0 {
            names::console_printf(POOL_A + 19008);
            return 0;
        }
        let idw = rd32(bridge + 4) as u64;
        if name != 0 {
            let p = names::find_text(name, POOL_B_w + 21176);
            if p != 0 {
                wr64(node + 24, names::strtoul(p + 6, 0, 16));
            }
        }
        names::copy_cstr(node + 153, text);
        let part = (idw >> 12) & 0xffff;
        let mut slot = (bridge >> 24) & 0xff;
        if part == 0xd112 && (idw >> 1) & 0x7ff == 36 {
            slot += 16;
        }
        let rec = names::bridge_component(bridge, node, slot);
        if rec == 0 {
            names::console_printf(POOL_A + 19056);
            return 0;
        }
        let len = names::string_length(name);
        let nasid = rd16(node + 32) as i16 as i64 as u64;
        let p = names::node_alloc_checked(nasid, len as i32 as i64 as u64);
        wr32(rec + 136, p as u32);
        if p != 0 {
            let nasid = rd16(node + 32) as i16 as i64 as u64;
            names::copy_cstr(node_ram(nasid, p), name);
        }
        let status = rd32(bridge + 12);
        wr64(out, rec);
        if status & 0x20 != 0 {
            return 1;
        }
        if flags & 1 != 0 {
            names::console_printf(POOL_A + 19096);
        }
        0
    }
}

/// 0x41410: a new board record for the node of `x` (0x4629c; none prints and gives 0) with its board number from 0x5485c or
/// 0x419cc, then 0x458ec's answer for it.
#[inline(never)]
#[unsafe(export_name = "rb_fn_41410")]
#[unsafe(link_section = ".text.ovf.fn_41410")]
pub unsafe extern "C" fn new_board_record_for_widget(x: u64) -> i64 {
    unsafe {
        let node = (((x >> 32) & 0xff) as u16 as i16) as i64 as u64;
        let rec = names::new_board_record(node);
        if rec == 0 {
            names::console_printf(MSG_NO_BOARD_t);
            return 0;
        }
        wr8(rec + 5, 33);
        let number: u8;
        if rd32(MACHINE_WORD) != 0 && names::widget_is_plain_if_enabled(node) == 0 {
            number = names::node_slot_id(node) as u8;
        } else if rd32(OPTION_FLAGS) & 1 != 0 {
            number = ((names::node_slot_id(node) & 0xf) | 0x20) as u8;
        } else {
            let a = names::crossbow_number_of_node(node);
            number = names::crossbow_widget_to_slot(a, ((x >> 24) & 0xff) as u32 as i32 as i64 as u64) as u8;
        }
        wr8(rec + 10, number);
        (names::append_to_list(node, rec) as i64)
    }
}

/// 0x41d20: adds a 192-byte entry for the node to the board record `rec`: heap 1 gives the room, the
/// room's offset goes in the record's table of entries (+36, indexed by the count at +23, which is bumped)
/// and the entry starts with fixed fields. Returns the entry's address, 0 when the heap is full.
#[inline(never)]
#[unsafe(export_name = "rb_fn_41d20")]
#[unsafe(link_section = ".text.ovf.fn_41d20")]
pub unsafe extern "C" fn add_board_entry(nasid: u64, rec: u64) -> u64 {
    unsafe {
        let off = names::heap_alloc(nasid, 1, 192);
        if off == -1 {
            return 0;
        }
        let count = core::ptr::read_volatile((rec + 23) as *const u8) as u64;
        wr32(rec + 36 + 4 * count, off as u32);
        let entry = NODE_RAM | ((nasid << 32).wrapping_add(off as u64) & MASK40);
        let count = core::ptr::read_volatile((rec + 23) as *const u8);
        core::ptr::write_volatile((rec + 23) as *mut u8, count.wrapping_add(1));
        wr32(entry + 28, !0);
        core::ptr::write_volatile((entry + 24) as *mut u8, 255);
        wr64(entry + 16, !0);
        core::ptr::write_volatile((entry + 8) as *mut u8, 0);
        crate::hw::wr16(entry + 6, 0);
        crate::hw::wr16(entry + 4, 0);
        core::ptr::write_volatile((entry + 3) as *mut u8, 255);
        core::ptr::write_volatile((entry + 2) as *mut u8, 1);
        core::ptr::write_volatile((entry + 1) as *mut u8, 1);
        core::ptr::write_volatile(entry as *mut u8, 255);
        let field = (crate::hw::rd16(rec + 10) as u32 >> 6) & 3;
        let w = crate::hw::rd16(entry + 36) as u32 & 0xffff_cfff;
        crate::hw::wr16(entry + 36, (w | (field << 12)) as u16);
        entry
    }
}

/// 0x41efc: makes the entry of a board at `base` in slot `slot` for the node in the record `rec` (the
/// halfword at +32): `kind` goes in byte 0, and when `probe` is set the byte at slot's register 0x20008 in
/// byte 3. A second heap block, 32 bytes, goes at +48. Returns the entry, 0 when no entry could be made;
/// a failed second block only prints.
#[inline(never)]
#[unsafe(export_name = "rb_fn_41efc")]
#[unsafe(link_section = ".text.ovf.fn_41efc")]
pub unsafe extern "C" fn make_board_entry(base: u64, rec: u64, slot: u64, kind: u64, probe: u64) -> u64 {
    unsafe {
        let node = crate::hw::rd16(rec + 32) as i16 as i64 as u64;
        let entry = names::add_board_entry(node, rec);
        if entry == 0 {
            names::console_printf(MSG_NO_ENTRY, node);
            return 0;
        }
        crate::hw::wr16(entry + 34, node as u16);
        core::ptr::write_volatile((entry + 32) as *mut u8, (base >> 24) as u8);
        wr32(entry + 28, (node as u32) << 4);
        core::ptr::write_volatile((entry + 24) as *mut u8, slot as u8);
        wr64(entry + 16, !0);
        core::ptr::write_volatile((entry + 2) as *mut u8, 49);
        core::ptr::write_volatile(entry as *mut u8, kind as u8);
        if probe != 0 {
            let reg = base.wrapping_add(slot << 12).wrapping_add(0x2_0008);
            core::ptr::write_volatile((entry + 3) as *mut u8, rd32(reg) as u8);
        }
        let second = names::heap_alloc(node, 2, 32);
        wr32(entry + 48, second as u32);
        if second as i32 == -1 {
            names::console_printf(MSG_NO_HEAP, node);
        }
        entry
    }
}

/// 0x43274: builds the record of the Bridge-family widget at `bridge` by the board kind its NIC text names, describes it
/// (0x40e84) and probes its PCI devices (0x406bc); the XBridge and PIC also get the second half at +0x800000.
#[inline(never)]
#[unsafe(export_name = "rb_fn_43274")]
#[unsafe(link_section = ".text.ovf.fn_43274")]
pub unsafe extern "C" fn bridge_widget(bridge: u64, flags: u64) -> u64 {
    unsafe {
        let mut f = MaybeUninit::<[u64; 135]>::uninit();
        let fr = f.as_mut_ptr() as u64;
        let (b0, name, aux, out1, out2) = (fr, fr + 8, fr + 1032, fr + 1064, fr + 1072);
        wr8(b0, 0);
        let idw = rd32(bridge + 4) as u64;
        wr8(name, 0);
        names::read_nic_text(bridge + 180, (name as *mut u8));
        let kind = names::nic_part_kind(name, b0, aux);
        let verbose = flags & 1 != 0;
        if verbose {
            names::console_printf(POOL_A + 19192, (bridge >> 24) & 0xff, name);
        }
        let rec = match kind {
            0x21 => {
                let r = names::new_board_record_for_widget(bridge);
                wr8(r + 9, rd8(r + 9) | rd8(b0));
                r
            }
            0x22 => names::new_four_channel_scsi_board_record(bridge),
            0x23 => names::new_multi_ethernet_board_record(bridge),
            _ => {
                if verbose {
                    names::console_printf(POOL_A + 19216, name);
                }
                names::new_generic_board_record(bridge, kind)
            }
        };
        if names::describe_widget(rec, bridge, flags, name, aux, out1) == 0 {
            return 0;
        }
        let part = (idw >> 12) & 0xffff;
        let wide = part | 0x10 == 0xd112 && (idw >> 1) & 0x7ff == 36;
        if wide && names::describe_widget(0, bridge + 0x80_0000, flags, name, aux, out2) == 0 {
            return 0;
        }
        if kind != 0x74 {
            names::probe_bridge_devices(bridge, rec, flags, rd64(out1) + 72);
            if wide {
                names::probe_bridge_devices(bridge + 0x80_0000, 0, flags, rd64(out2) + 72);
            }
        }
        rec
    }
}

/// 0x450f4: byte from the per-slot table for a slot code, 0xff when the slot is out of range.
#[unsafe(export_name = "rb_fn_450f4")]
#[unsafe(link_section = ".text.fn_450f4")]
#[inline(never)]
pub unsafe extern "C" fn slot_table_byte(code: u64) -> u64 {
    unsafe {
        let n = code & 0xf;
        if n >= 8 {
            return 0xff;
        }
        let t = SLOT_TABLE + n * 4;
        if code & 0xf0 == 0x50 {
            return rd32(t - 11812) as u64 & 0xff;
        }
        if rd32(FLASH_HUB_MACHINE_TYPE) == 0 {
            rd32(t - 11836) as u64 & 0xff
        } else {
            rd32(t - 11820) as u64 & 0xff
        }
    }
}

/// 0x45184: the slot table byte for the slot code of `node`.
#[unsafe(export_name = "rb_fn_45184")]
#[unsafe(link_section = ".text.fn_45184")]
#[inline(never)]
pub unsafe extern "C" fn local_slot_table_byte(node: u64) -> u64 {
    unsafe { slot_table_byte(names::node_slot_id(node) & 0xff) & 0xff }
}

/// 0x456c4: fills the CPU's clock and cache fields of component record `rec` from the mode word in the node's boot-flash header.
/// Bit 15 of the halfword at +58 is the stale stack value SGI's routine leaves there.
#[inline(never)]
#[unsafe(export_name = "rb_fn_456c4")]
#[unsafe(link_section = ".text.fn_456c4")]
pub unsafe extern "C" fn cpu_clock_fields(nasid: u64, rec: u64) {
    unsafe {
        frame!(f, 3);
        let _ = f.as_mut_ptr();
        let stale = rd16(sp_at!(0)) as u64;
        let base = NODE_FLASH.wrapping_add(nasid << 32);
        let clock = rd64(base + 112);
        let word = rd32(base + 100) as u64;
        let mhz: u64;
        asm!("ddivu $zero, {c}, {d}", "mflo {m}", c = in(reg) clock, d = in(reg) 1_000_000u64, m = out(reg) mhz, options(nomem, nostack));
        wr16(rec + 60, mhz as u16);
        let n = (word >> 19) & 7;
        let shift = (((word >> 16) & 7) as u32).wrapping_sub(1) & 31;
        let h = (stale & 0x8000)
            | (((word >> 22) & 1) << 14)
            | (((word >> 9) & 0xf) << 10)
            | (((word >> 14) & 1) << 9)
            | (n << 5)
            | (((word >> 25) & 0xf) << 1)
            | ((word >> 23) & 1);
        wr64(sp_at!(8), n);
        wr16(rec + 62, (1u32 << shift) as u16);
        wr64(sp_at!(16), h);
        wr16(rec + 58, h as u16);
        wr16(rec + 64, (((mhz as u16 as u32) * 2) / (n as u32 + 1)) as u16);
        let here = names::node_number_5ac1c();
        if nasid == here {
            let rev = names::read_prid();
            let n = rd64(sp_at!(8));
            wr16(rec + 56, rev as u16);
            if (rev as u16) >> 8 == 15 && rd64(sp_at!(16)) & 1 != 0 && n > 0 && n < 5 {
                wr16(rec + 64, rd16(rec + 60) / 2);
            }
        } else {
            wr16(rec + 56, if rd16(rec + 60) < 251 { 0x0900 } else { 0x0e00 });
        }
        wr8(rec + 1, 2);
    }
}

/// The entry of a board record list whose byte 5 is `kind`: the first node of the list is `head` (0: none); the next
/// node's offset is the word at +0 of each, taken in the window of the node the current one is in.
#[inline(never)]
#[unsafe(export_name = "rb_fn_45884")]
#[unsafe(link_section = ".text.ovf.fn_45884")]
pub unsafe extern "C" fn find_in_list(head: u64, kind: u64) -> u64 {
    unsafe {
        if head == 0 {
            return 0;
        }
        let mut cur = head;
        loop {
            if core::ptr::read_volatile((cur + 5) as *const u8) as u64 == kind {
                return cur;
            }
            let next = rd32(cur) as i32 as i64 as u64;
            if next == 0 {
                return 0;
            }
            cur = NODE_RAM_v | (next.wrapping_add(((cur >> 32) & 0xff) << 32) & MASK40);
            if cur == 0 {
                return 0;
            }
        }
    }
}

/// 0x458ec: appends the record `rec` (its low 32 bits) to the list in the node's table (the word at +20 of the node's
/// root, a chain of words at +0), in the node's window; a record of kind 2 names its own node at +150. Gives `rec`.
#[inline(never)]
#[unsafe(export_name = "rb_fn_458ec")]
#[unsafe(link_section = ".text.ovf.fn_458ec")]
pub unsafe extern "C" fn append_to_list(nasid: u64, rec: u64) -> u64 {
    unsafe {
        let nasid = if core::ptr::read_volatile((rec + 4) as *const u8) == 2 {
            core::ptr::read_volatile((rec + 150) as *const i16) as i64 as u64
        } else {
            nasid
        };
        let node = nasid << 32;
        let window = NODE_RAM_v.wrapping_add(node);
        let root = window | (rd64(window | 0x2000 | 72) & MASK40);
        let low = rec as u32;
        let head = rd32(root + 20);
        if head == 0 {
            wr32(root + 20, low);
            return rec;
        }
        let mut cur = NODE_RAM_v | ((head as i32 as i64 as u64).wrapping_add(node) & MASK40);
        loop {
            let next = rd32(cur);
            if next == 0 {
                break;
            }
            let q = NODE_RAM_v | ((next as i32 as i64 as u64).wrapping_add(((cur >> 32) & 0xff) << 32) & MASK40);
            if q == 0 {
                break;
            }
            cur = q;
        }
        wr32(cur, low);
        rec
    }
}

/// 0x459ec: whether the node's board is the IP31 kind: reads its identity text (`name`, or the Hub's NIC register when 0) and
/// looks for "IP31". Gives -1 for another board or when the node's memory register nibble is 15; else 0, with the nibble stored at `out`.
#[inline(never)]
#[unsafe(export_name = "rb_fn_459ec")]
#[unsafe(link_section = ".text.fn_459ec")]
pub unsafe extern "C" fn board_is_ip31(nasid: u64, out: u64, name: u64) -> i64 {
    unsafe {
        let mut buf = MaybeUninit::<[u64; 128]>::uninit();
        let b = buf.as_mut_ptr() as u64;
        if name != 0 {
            names::copy_cstr(b, name);
        } else {
            names::read_identity_with_table((nasid << 32).wrapping_add(MD_BASE | 0xa8), b);
        }
        if names::find_text(b, POOL_B_w + 21168) == 0 {
            return -1;
        }
        let reg = (nasid << 32).wrapping_add(MD_BASE | 0x2_0000) + 72;
        if (rd64(reg) >> 4) & 0xf == 15 {
            return -1;
        }
        if out != 0 {
            wr8(out, ((rd64(reg) >> 4) & 0xf) as u8);
        }
        0
    }
}

/// 0x45ad8: builds the memory-bank component record of a node (eight bank sizes decoded from the memory
/// configuration register); errors print and give up.
#[inline(never)]
#[unsafe(export_name = "rb_fn_45ad8")]
#[unsafe(link_section = ".text.fn_45ad8")]
pub unsafe extern "C" fn memory_component(base: u64, node: u64, slot: u64) {
    unsafe {
        let nasid = rd16(node + 32) as i16 as i64 as u64;
        let rec = names::add_board_entry(nasid);
        if rec == 0 {
            names::console_printf(POOL_B_w + 21920, nasid);
            return;
        }
        wr32(rec + 28, u32::MAX);
        wr8(rec + 24, slot as u8);
        wr8(rec + 2, 1);
        let id = (base >> 32) & 0xff;
        wr8(rec, 3);
        wr8(rec + 1, 2);
        wr16(rec + 34, id as u16);
        let found = names::env_lookup(id, POOL_C + 1472, 0, 0, 0);
        wr16(rec + 4, if found < 0 { 0 } else { 0xfe });
        wr16(rec + 76, 0);
        wr16(rec + 56, 0);
        let cfg = names::swap_size_fields(rd64(base + 0x20_0018));
        wr16(rec + 58, ((cfg >> 32) & 3) as u16);
        let mut shift = 0u32;
        let mut p = rec + 60;
        while shift != 24 {
            let field = ((cfg >> shift) & 7) as u32;
            let size = if field != 0 { 4u32 << field } else { 0 } as u16;
            wr16(p, size);
            let total = rd16(rec + 56).wrapping_add(size);
            p += 2;
            shift += 3;
            wr16(rec + 56, total);
        }
        let mut text = MaybeUninit::<[u64; 2]>::uninit();
        let t = text.as_mut_ptr() as u64;
        if (cfg >> 28) & 1 != 0 {
            wr16(rec + 76, rd16(rec + 76) | 0x100);
        }
        names::env_lookup(id, POOL_C + 1464, t, POOL_B_w + 21976, 0);
        let n = names::strtoul(t, 0, 16);
        wr16(rec + 76, rd16(rec + 76) | n as u16);
        let blk = names::heap_alloc(nasid, 2, 32);
        wr32(rec + 48, lo32(blk));
        if blk as i32 == -1 {
            names::console_printf(POOL_B_w + 21984, nasid);
        }
    }
}

/// 0x45d04: builds the hub component record of a node: its board text, the allocation for it and the two blocks
/// its record points at. Errors print and give up.
#[inline(never)]
#[unsafe(export_name = "rb_fn_45d04")]
#[unsafe(link_section = ".text.fn_45d04")]
pub unsafe extern "C" fn hub_component(base: u64, node: u64) {
    unsafe {
        let mut buf = MaybeUninit::<[u64; 128]>::uninit();
        let b = buf.as_mut_ptr() as u64;
        wr8(b, 0);
        let nasid = rd16(node + 32) as i16 as i64 as u64;
        let rec = names::add_board_entry(nasid);
        if rec == 0 {
            names::console_printf(POOL_B_w + 21808, nasid);
            return;
        }
        let hi = base >> 32;
        let id = hi & 0xff;
        wr8(rec, 2);
        wr8(rec + 2, (nasid == id) as u8);
        wr32(rec + 28, u32::MAX);
        wr16(rec + 34, nasid as u16);
        wr16(rec + 60, 0xffff);
        wr8(rec + 24, hi as u8);
        let word = rd64(base.wrapping_add(0x60_0000));
        wr8(rec + 3, ((word >> 4) & 0xf) as u8);
        names::read_identity_with_table((id << 32).wrapping_add(MD_BASE | 0xa8), b);
        let len = names::string_length(b);
        let p = names::node_alloc_checked(nasid, len as i32 as i64 as u64);
        wr32(rec + 80, p as u32);
        if p != 0 {
            names::copy_cstr(node_ram(nasid, p), b);
        }
        let hdr = rd64(NODE_FLASH.wrapping_add(nasid << 32) + 120);
        wr64(rec + 88, hdr);
        let first = names::heap_alloc(nasid, 2, 792);
        wr32(rec + 48, lo32(first));
        if first as i32 == -1 {
            names::console_printf(POOL_B_w + 21864, nasid);
            return;
        }
        let second = names::heap_alloc(nasid, 2, 192);
        let blk = node_ram(0, (rd32(rec + 48) as i32 as i64 as u64).wrapping_add(((node >> 32) & 0xff) << 32));
        wr32(blk + 788, second as u32);
        if second as i32 == -1 {
            names::console_printf(POOL_B_w + 21864, nasid);
        }
    }
}

/// 0x45f18: builds the CPU component record of one of a node's two processors (`b` selects the second); `fill` also
/// decodes the CPU's clock and cache fields (0x456c4). Absent CPUs get the hardware-graph name or the revision text.
#[inline(never)]
#[unsafe(export_name = "rb_fn_45f18")]
#[unsafe(link_section = ".text.fn_45f18")]
pub unsafe extern "C" fn cpu_component(base: u64, node: u64, b: u64, fill: u64) {
    unsafe {
        frame!(f, 20);
        let _ = f.as_mut_ptr();
        let nasid = rd16(node + 32) as i16 as i64 as u64;
        let rec = names::add_board_entry(nasid);
        if rec == 0 {
            names::console_printf(POOL_B_w + 21696, nasid);
            return;
        }
        let id = (base >> 32) & 0xff;
        let sel = if b == 0 { 0x50 } else { 0x58 };
        wr8(rec, 1);
        let present = rd64((id << 32).wrapping_add(PI_BASE + sel)) != 0;
        wr8(rec + 2, present as u8);
        if !present {
            let name = if b == 0 { POOL_C + 1568 } else { POOL_C + 1584 };
            let id16 = (id as u16) as i16 as i64 as u64;
            let mut text = MaybeUninit::<[u64; 8]>::uninit();
            let t = text.as_mut_ptr() as u64;
            let mut line = MaybeUninit::<[u64; 8]>::uninit();
            let m = line.as_mut_ptr() as u64;
            if names::env_lookup(id16, name, t, 0, 0) >= 0 {
                wr8(rec + 2, 2);
                let colon = names::find_char(t, 58);
                if colon != 0 {
                    wr8(colon, 0);
                    let v = (names::parse_decimal(t) as u64);
                    wr16(rec + 4, v as u16);
                } else {
                    wr16(rec + 4, 253);
                }
            } else {
                let off = if b == 0 { 0x108 } else { 0x110 };
                let ident = rd64((id << 32).wrapping_add(PI_BASE + off)) & 0xff;
                let rev = names::lookup_word_by_byte_key(ident);
                let rev16 = rev & 0xffff;
                let k = names::error_code_text(rev16);
                names::format_string(m, POOL_C + 1552, rev16, ident, k);
                let known = names::cpu_identity_known(ident);
                if known == 0 {
                    names::change_disable_setting(id16, name, m, m, (ident == 180) as u64, 0);
                }
                wr16(rec + 4, rev as u16);
            }
        }
        wr32(rec + 28, u32::MAX);
        wr8(rec + 24, b as u8);
        if fill != 0 {
            names::cpu_clock_fields((id as u16) as i16 as i64 as u64, rec);
        } else {
            wr16(rec + 60, 0xffff);
            wr16(rec + 56, 0xffff);
        }
        let r = names::heap_alloc(nasid, 2, 64);
        wr32(rec + 48, lo32(r));
        if r as i32 == -1 {
            names::console_printf(POOL_B_w + 21752, nasid);
        }
    }
}

/// 0x461fc: byte from the per-slot table for a local slot value.
#[unsafe(export_name = "rb_fn_461fc")]
#[unsafe(link_section = ".text.fn_461fc")]
#[inline(never)]
pub unsafe extern "C" fn local_slot_byte(v: u64) -> u64 {
    unsafe {
        if rd32(FLASH_HUB_MACHINE_TYPE) != 0 {
            return (2 - ((v >> 7) & 1)) & 0xff;
        }
        let t = SLOT_TABLE + (v & 7) * 4;
        if rd32(FLASH_HUB_CONFIG_FLAGS) & 1 == 0 {
            rd32(t - 11896) as u64 & 0xff
        } else {
            rd32(t - 11864) as u64 & 0xff
        }
    }
}

/// 0x4629c: a 192-byte board record for the node from heap 0, set to its defaults. Returns its address, or 0
/// when the heap is full.
#[inline(never)]
#[unsafe(export_name = "rb_fn_4629c")]
#[unsafe(link_section = ".text.ovf.fn_4629c")]
pub unsafe extern "C" fn new_board_record(nasid: u64) -> u64 {
    unsafe {
        let off = names::heap_alloc(nasid, 0, 192);
        if off == -1 {
            return 0;
        }
        let rec = NODE_RAM | ((nasid << 32).wrapping_add(off as u64) & MASK40);
        let b = |o: u64, v: u8| core::ptr::write_volatile((rec + o) as *mut u8, v);
        wr32(rec + 144, !0);
        wr64(rec + 136, 0);
        b(22, 0);
        crate::hw::wr16(rec + 20, 0);
        crate::hw::wr16(rec + 18, 0);
        wr64(rec + 24, !0);
        b(16, 1);
        crate::hw::wr16(rec + 14, 0xfffe);
        b(5, 255);
        wr32(rec, 0);
        b(23, 0);
        b(9, 1);
        b(8, 1);
        b(7, 0);
        b(6, 2);
        crate::hw::wr16(rec + 32, nasid as u16);
        b(4, 1);
        let mut p = rec;
        loop {
            p += 4;
            wr32(p + 32, 0);
            if p == rec + 96 {
                break;
            }
        }
        rec
    }
}

/// 0x463d0: starts the node's table: the magic at the root, the table's offset (80) and the offset of the
/// heap 3 descriptor (24), and that descriptor's start (the end of the node's memory less 3065, rounded down
/// to 8, plus 32) and its first doubleword cleared.
#[inline(never)]
#[unsafe(export_name = "rb_fn_463d0")]
#[unsafe(link_section = ".text.ovf.fn_463d0")]
pub unsafe extern "C" fn start_node_table(nasid: u64) {
    unsafe {
        let nodebits = nasid << 32;
        let window = NODE_RAM.wrapping_add(nodebits);
        let page = window | 0x2000;
        let root = window | (rd64(page + 72) & MASK40);
        wr64(root, 0xbeed_babe);
        wr32((window | (rd64(page + 72) & MASK40)) + 16, 24);
        wr32((window | (rd64(page + 72) & MASK40)) + 12, 80);
        let a3 = rd64(page + 72).wrapping_add(rd64(page + 88)).wrapping_sub(3065) & !7;
        let p = NODE_RAM | (nodebits.wrapping_add(a3).wrapping_add(16) & MASK40);
        wr32(p, (a3 as u32).wrapping_add(32));
        let a0 = rd64(page + 72).wrapping_add(rd64(page + 88)).wrapping_sub(3065) & !7;
        let q = NODE_RAM | (nodebits.wrapping_add(a0).wrapping_add(16) & MASK40);
        wr64(q + 8, 0);
    }
}

/// 0x474a8: the next entry of type `kind` (the byte at its +0) after the entry at `from` in the board record
/// `rec`, whose entry table is at +36 (the count is the byte at +23). `from` zero starts at the first entry.
/// Returns 0 when there is none; an unknown `from` prints it and returns 0.
#[inline(never)]
#[unsafe(export_name = "rb_fn_474a8")]
#[unsafe(link_section = ".text.ovf.fn_474a8")]
pub unsafe extern "C" fn next_board_entry(rec: u64, from: u64, kind: u64) -> u64 {
    unsafe {
        let count = core::ptr::read_volatile((rec + 23) as *const u8) as u64;
        let nodebits = ((rec >> 32) & 0xff) << 32;
        let entry = |i: u64| NODE_RAM | ((rd32(rec + 36 + 4 * i) as i32 as i64 as u64).wrapping_add(nodebits) & MASK40);
        let first = if from == 0 {
            if count == 0 {
                return 0;
            }
            0
        } else {
            let mut found = count;
            for i in 0..count {
                if entry(i) == from {
                    found = i;
                    break;
                }
            }
            if found == count {
                names::console_printf(MSG_NO_BOARD, from);
                return 0;
            }
            found + 1
        };
        for i in first..count {
            let e = entry(i);
            if core::ptr::read_volatile(e as *const u8) as u64 == kind {
                return e;
            }
        }
        0
    }
}

/// 0x482f0: if bit 35 of the register at 0x9200_0000_0140_0150 is set, records the board of kind 17 of the local node and of each hub with bit 16 set and
/// bits 28 and 31 clear (0x45884, 0x393cc). SGI's instructions: the rebuild assembles to SGI's bytes.
#[unsafe(naked)]
#[unsafe(export_name = "rb_fn_482f0")]
#[unsafe(link_section = ".text.fn_482f0")]
pub unsafe extern "C" fn note_hub_boards() {
    naked_asm!(
        ".set push",
        ".set noreorder",
        ".set noat",
        "daddiu $29,$29,-64",
        "sd $16,24($29)",
        "sd $17,16($29)",
        "sd $18,56($29)",
        "sd $19,48($29)",
        "sd $20,40($29)",
        "sd $31,32($29)",
        "jal fn_5ac1c",
        "sd $21,8($29)",
        "addiu $19,$0,-53",
        "dsll32 $19,$19,0x19",
        "dsll32 $17,$2,0x10",
        "dsra32 $17,$17,0x10",
        "dsll32 $16,$17,0x0",
        "daddu $5,$19,$16",
        "ori $6,$5,0x2000",
        "addiu $20,$0,-1",
        "ld $6,72($6)",
        "dsrl $20,$20,0x18",
        "and $6,$6,$20",
        "or $5,$5,$6",
        "lw $5,20($5)",
        "beq $5,$0,L482f0_484b0",
        "or $4,$0,$0",
        "daddu $4,$5,$16",
        "and $4,$20,$4",
        "or $4,$19,$4",
        "L482f0_4835c:",
        "jal fn_45884",
        "addiu $5,$0,17",
        "or $5,$2,$0",
        "jal fn_393cc",
        "or $4,$17,$0",
        "jal fn_585a8",
        "sll $0,$0,0x0",
        "beq $2,$0,L482f0_4848c",
        "lui $21,0xa800",
        "lui $6,0x140",
        "lui $5,0x9200",
        "ori $6,$6,0x150",
        "dsll32 $5,$5,0x0",
        "or $5,$5,$6",
        "addiu $6,$0,1",
        "ld $5,0($5)",
        "dsll32 $6,$6,0x3",
        "and $5,$5,$6",
        "beq $5,$0,L482f0_4848c",
        "dsll32 $21,$21,0x0",
        "lui $24,0x1b0",
        "or $21,$21,$24",
        "or $21,$16,$21",
        "lw $2,8($21)",
        "or $17,$0,$0",
        "lui $5,0x1000",
        "blez $2,L482f0_4848c",
        "or $16,$21,$0",
        "addiu $18,$0,1",
        "lui $8,0x1",
        "beq $0,$0,L482f0_483ec",
        "lui $9,0x8000",
        "L482f0_483dc:",
        "addiu $17,$17,1",
        "slt $24,$17,$2",
        "beq $24,$0,L482f0_4848c",
        "daddiu $16,$16,512",
        "L482f0_483ec:",
        "lbu $25,32($16)",
        "bne $18,$25,L482f0_483dc",
        "sll $0,$0,0x0",
        "lw $4,36($16)",
        "and $31,$5,$4",
        "and $3,$9,$4",
        "bne $31,$0,L482f0_483dc",
        "and $1,$8,$4",
        "beq $1,$0,L482f0_483dc",
        "sll $0,$0,0x0",
        "bne $3,$0,L482f0_483dc",
        "sll $0,$0,0x0",
        "lh $5,34($16)",
        "dsll32 $5,$5,0x0",
        "daddu $2,$19,$5",
        "ori $3,$2,0x2000",
        "ld $3,72($3)",
        "and $3,$3,$20",
        "or $2,$2,$3",
        "lw $2,20($2)",
        "daddu $4,$2,$5",
        "beq $2,$0,L482f0_484b8",
        "and $4,$20,$4",
        "or $4,$19,$4",
        "L482f0_4844c:",
        "jal fn_45884",
        "addiu $5,$0,17",
        "or $4,$2,$0",
        "jal fn_3952c",
        "sd $2,0($29)",
        "or $4,$2,$0",
        "jal fn_393cc",
        "ld $5,0($29)",
        "lw $2,8($21)",
        "addiu $17,$17,1",
        "lui $5,0x1000",
        "slt $6,$17,$2",
        "lui $8,0x1",
        "lui $9,0x8000",
        "bne $6,$0,L482f0_483ec",
        "daddiu $16,$16,512",
        "L482f0_4848c:",
        "ld $16,24($29)",
        "ld $17,16($29)",
        "ld $18,56($29)",
        "ld $31,32($29)",
        "ld $19,48($29)",
        "ld $20,40($29)",
        "ld $21,8($29)",
        "jr $31",
        "daddiu $29,$29,64",
        "L482f0_484b0:",
        "beq $0,$0,L482f0_4835c",
        "sll $0,$0,0x0",
        "L482f0_484b8:",
        "beq $0,$0,L482f0_4844c",
        "or $4,$0,$0",
        ".set pop",
    )
}

/// 0x4966c: prints a progress line and each module's board descriptions (0x3a7dc). SGI's instructions: the rebuild assembles to SGI's bytes.
#[unsafe(naked)]
#[unsafe(export_name = "rb_fn_4966c")]
#[unsafe(link_section = ".text.fn_4966c")]
pub unsafe extern "C" fn describe_modules(blk: u64) {
    naked_asm!(
        ".set push",
        ".set noreorder",
        ".set noat",
        "daddiu $29,$29,-112",
        "sd $4,24($29)",
        "sd $31,16($29)",
        "jal fn_5ac1c",
        "sd $17,88($29)",
        "jal fn_04010",
        "or $17,$2,$0",
        "or $4,$2,$0",
        "jal fn_46dc0",
        "sd $16,72($29)",
        "sd $18,32($29)",
        "sd $19,40($29)",
        "sd $22,48($29)",
        "sd $30,56($29)",
        "sd $20,64($29)",
        "sd $21,80($29)",
        "or $16,$2,$0",
        "bltz $2,L4966c_499e0",
        "sd $23,96($29)",
        "lui $8,0xa800",
        "L4966c_496bc:",
        "dsll32 $8,$8,0x0",
        "lui $9,0x1b0",
        "dsll32 $7,$17,0x0",
        "or $8,$8,$9",
        "or $7,$7,$8",
        "or $8,$0,$0",
        "lui $19,0xc000",
        "lw $9,8($7)",
        "daddiu $19,$19,0",
        "lui $24,0x1fc6",
        "dsll32 $19,$19,0x0",
        "daddiu $24,$24,-8216",
        "blez $9,L4966c_499bc",
        "dadd $19,$19,$24",
        "lui $24,0x1",
        "lui $11,0x8000",
        "addiu $10,$0,1",
        "or $13,$0,$0",
        "addiu $2,$0,5000",
        "addiu $14,$0,-1",
        "beq $0,$0,L4966c_4971c",
        "daddiu $23,$29,0",
        "L4966c_49714:",
        "beq $8,$9,L4966c_49780",
        "daddiu $7,$7,512",
        "L4966c_4971c:",
        "lbu $12,32($7)",
        "bne $10,$12,L4966c_49714",
        "addiu $8,$8,1",
        "lbu $15,44($7)",
        "bne $16,$15,L4966c_49714",
        "sll $0,$0,0x0",
        "lw $12,36($7)",
        "and $25,$11,$12",
        "bne $25,$0,L4966c_49714",
        "sll $0,$0,0x0",
        "lbu $1,43($7)",
        "lh $15,34($7)",
        "daddiu $23,$23,4",
        "xor $1,$10,$1",
        "slt $31,$15,$2",
        "sltiu $1,$1,1",
        "and $3,$24,$12",
        "movn $14,$13,$1",
        "sw $15,-4($23)",
        "beq $31,$0,L4966c_49714",
        "addiu $13,$13,1",
        "bne $3,$0,L4966c_49714",
        "sll $0,$0,0x0",
        "beq $0,$0,L4966c_49714",
        "or $2,$15,$0",
        "L4966c_49780:",
        "bne $17,$2,L4966c_49990",
        "ld $18,32($29)",
        "bltz $14,L4966c_499c8",
        "dsll $16,$14,0x2",
        "daddu $16,$29,$16",
        "addiu $17,$0,-53",
        "lw $16,0($16)",
        "dsll32 $17,$17,0x19",
        "dsll32 $16,$16,0x0",
        "daddu $2,$17,$16",
        "ori $3,$2,0x2000",
        "addiu $18,$0,-1",
        "ld $3,72($3)",
        "dsrl $18,$18,0x18",
        "and $3,$3,$18",
        "or $2,$2,$3",
        "lw $2,20($2)",
        "beq $2,$0,L4966c_49858",
        "or $30,$0,$0",
        "daddu $4,$2,$16",
        "and $4,$18,$4",
        "or $4,$17,$4",
        "beq $4,$0,L4966c_49854",
        "sd $13,104($29)",
        "or $5,$0,$0",
        "jal fn_474a8",
        "addiu $6,$0,2",
        "beq $2,$0,L4966c_49854",
        "ld $13,104($29)",
        "lw $8,80($2)",
        "beq $8,$0,L4966c_499d0",
        "daddu $4,$8,$16",
        "daddiu $5,$19,9400",
        "and $4,$18,$4",
        "jal fn_41e5c",
        "or $4,$17,$4",
        "ld $13,104($29)",
        "beq $2,$0,L4966c_499d8",
        "or $7,$2,$0",
        "lbu $5,0($2)",
        "addiu $2,$0,59",
        "beq $2,$5,L4966c_49838",
        "sll $0,$0,0x0",
        "L4966c_4982c:",
        "lbu $6,-1($7)",
        "bne $2,$6,L4966c_4982c",
        "daddiu $7,$7,-1",
        "L4966c_49838:",
        "jal fn_3a9d8",
        "daddiu $4,$7,-3",
        "or $30,$2,$0",
        "ld $13,104($29)",
        "sltiu $7,$2,9",
        "beq $0,$0,L4966c_49858",
        "movn $30,$0,$7",
        "L4966c_49854:",
        "or $30,$0,$0",
        "L4966c_49858:",
        "blez $13,L4966c_4998c",
        "daddiu $19,$29,0",
        "lui $24,0x1c0",
        "dsll $23,$13,0x2",
        "addiu $20,$0,3",
        "addiu $22,$0,-1",
        "dsll32 $20,$20,0x3",
        "addiu $18,$0,-1",
        "dsrl32 $22,$22,0x0",
        "addiu $17,$0,-53",
        "dsrl $18,$18,0x18",
        "dsll32 $17,$17,0x19",
        "lui $21,0x9200",
        "daddu $23,$23,$29",
        "dsll32 $21,$21,0x0",
        "beq $0,$0,L4966c_49a14",
        "or $21,$21,$24",
        "L4966c_4989c:",
        "ld $24,296($25)",
        "and $24,$22,$24",
        "or $24,$20,$24",
        "sd $24,296($25)",
        "L4966c_498ac:",
        "bne $16,$0,L4966c_4992c",
        "sll $0,$0,0x0",
        "L4966c_498b4:",
        "daddiu $19,$19,4",
        "L4966c_498b8:",
        "beq $19,$23,L4966c_4998c",
        "or $16,$0,$0",
        "lw $2,0($19)",
        "L4966c_498c4:",
        "dsll32 $2,$2,0x0",
        "daddu $7,$17,$2",
        "ori $8,$7,0x2000",
        "ld $8,72($8)",
        "and $8,$8,$18",
        "or $7,$7,$8",
        "lw $7,20($7)",
        "beq $7,$0,L4966c_498f4",
        "daddu $25,$21,$2",
        "daddu $16,$7,$2",
        "and $16,$18,$16",
        "or $16,$17,$16",
        "L4966c_498f4:",
        "bne $30,$0,L4966c_4989c",
        "ld $24,24($29)",
        "bne $24,$0,L4966c_4989c",
        "sll $0,$0,0x0",
        "beq $0,$0,L4966c_498ac",
        "sll $0,$0,0x0",
        "L4966c_4990c:",
        "dsrl32 $2,$16,0x0",
        "andi $2,$2,0xff",
        "dsll32 $2,$2,0x0",
        "daddu $2,$7,$2",
        "and $2,$18,$2",
        "or $2,$17,$2",
        "L4966c_49924:",
        "beq $2,$0,L4966c_498b4",
        "or $16,$2,$0",
        "L4966c_4992c:",
        "lbu $3,9($16)",
        "andi $3,$3,0x4",
        "beq $3,$0,L4966c_49950",
        "sll $0,$0,0x0",
        "lw $7,0($16)",
        "bne $7,$0,L4966c_4990c",
        "or $2,$0,$0",
        "beq $0,$0,L4966c_49924",
        "sll $0,$0,0x0",
        "L4966c_49950:",
        "jal fn_3a7dc",
        "or $4,$16,$0",
        "lw $7,0($16)",
        "beq $7,$0,L4966c_4997c",
        "or $2,$0,$0",
        "dsrl32 $2,$16,0x0",
        "andi $2,$2,0xff",
        "dsll32 $2,$2,0x0",
        "daddu $2,$7,$2",
        "and $2,$18,$2",
        "or $2,$17,$2",
        "L4966c_4997c:",
        "bne $2,$0,L4966c_4992c",
        "or $16,$2,$0",
        "beq $0,$0,L4966c_498b8",
        "daddiu $19,$19,4",
        "L4966c_4998c:",
        "ld $18,32($29)",
        "L4966c_49990:",
        "ld $19,40($29)",
        "ld $22,48($29)",
        "ld $30,56($29)",
        "ld $20,64($29)",
        "ld $16,72($29)",
        "ld $31,16($29)",
        "ld $21,80($29)",
        "ld $17,88($29)",
        "ld $23,96($29)",
        "jr $31",
        "daddiu $29,$29,112",
        "L4966c_499bc:",
        "addiu $3,$0,5000",
        "bne $17,$3,L4966c_4998c",
        "or $13,$0,$0",
        "L4966c_499c8:",
        "beq $0,$0,L4966c_49858",
        "or $30,$0,$0",
        "L4966c_499d0:",
        "beq $0,$0,L4966c_49858",
        "or $30,$0,$0",
        "L4966c_499d8:",
        "beq $0,$0,L4966c_49858",
        "or $30,$0,$0",
        "L4966c_499e0:",
        "jal fn_3ab30",
        "or $4,$2,$0",
        "lui $4,0xc000",
        "lui $6,0x1fc6",
        "daddiu $4,$4,0",
        "daddiu $6,$6,-8216",
        "dsll32 $4,$4,0x0",
        "or $5,$2,$0",
        "dadd $4,$4,$6",
        "jal fn_57844",
        "daddiu $4,$4,9488",
        "beq $0,$0,L4966c_496bc",
        "lui $8,0xa800",
        "L4966c_49a14:",
        "or $16,$0,$0",
        "beq $0,$0,L4966c_498c4",
        "lw $2,0($19)",
        ".set pop",
    )
}

/// 0x4a82c: for each hub with bit 28 of its flags clear, reads two bytes of its state with 0x55fd8 and, when both are zero, sets bit 31 of its flags.
/// SGI's instructions: the rebuild assembles to SGI's bytes.
#[unsafe(naked)]
#[unsafe(export_name = "rb_fn_4a82c")]
#[unsafe(link_section = ".text.fn_4a82c")]
pub unsafe extern "C" fn mark_headless(blk: u64) {
    naked_asm!(
        ".set push",
        ".set noreorder",
        ".set noat",
        "daddiu $29,$29,-64",
        "sd $31,32($29)",
        "sd $16,24($29)",
        "lw $7,8($4)",
        "sd $19,48($29)",
        "or $19,$4,$0",
        "sd $17,40($29)",
        "or $17,$0,$0",
        "blez $7,L4a82c_4a8d4",
        "sd $18,16($29)",
        "or $16,$4,$0",
        "lui $4,0x1000",
        "addiu $18,$0,1",
        "dsll $6,$7,0x9",
        "daddu $6,$19,$6",
        "L4a82c_4a868:",
        "beq $0,$0,L4a82c_4a884",
        "lbu $8,32($16)",
        "L4a82c_4a870:",
        "daddiu $16,$16,512",
        "L4a82c_4a874:",
        "sltu $7,$16,$6",
        "beq $7,$0,L4a82c_4a8d4",
        "addiu $17,$17,1",
        "lbu $8,32($16)",
        "L4a82c_4a884:",
        "bne $18,$8,L4a82c_4a870",
        "sll $0,$0,0x0",
        "lw $9,36($16)",
        "and $9,$4,$9",
        "bnel $9,$0,L4a82c_4a874",
        "daddiu $16,$16,512",
        "daddiu $5,$29,0",
        "jal fn_55fd8",
        "lh $4,34($16)",
        "lbu $10,0($29)",
        "beq $10,$0,L4a82c_4a8f0",
        "lbu $12,1($29)",
        "L4a82c_4a8b4:",
        "lw $7,8($19)",
        "addiu $17,$17,1",
        "lui $4,0x1000",
        "slt $11,$17,$7",
        "daddiu $16,$16,512",
        "dsll $6,$7,0x9",
        "bne $11,$0,L4a82c_4a868",
        "daddu $6,$19,$6",
        "L4a82c_4a8d4:",
        "ld $16,24($29)",
        "ld $31,32($29)",
        "ld $17,40($29)",
        "ld $18,16($29)",
        "ld $19,48($29)",
        "jr $31",
        "daddiu $29,$29,64",
        "L4a82c_4a8f0:",
        "bne $12,$0,L4a82c_4a8b4",
        "sll $0,$0,0x0",
        "lw $14,36($16)",
        "lui $13,0x8000",
        "or $13,$13,$14",
        "beq $0,$0,L4a82c_4a8b4",
        "sw $13,36($16)",
        ".set pop",
    )
}

/// 0x4a90c: runs the backplane frequency check 0x3a3a4 and the unit setters 0x3a5ac and 0x3a60c. SGI's instructions: the rebuild assembles to SGI's
/// bytes.
#[unsafe(naked)]
#[unsafe(export_name = "rb_fn_4a90c")]
#[unsafe(link_section = ".text.fn_4a90c")]
pub unsafe extern "C" fn update_modules(blk: u64, a1: u64) {
    naked_asm!(
        ".set push",
        ".set noreorder",
        ".set noat",
        "daddiu $29,$29,-80",
        "sd $20,24($29)",
        "dsll32 $20,$4,0x0",
        "sd $18,16($29)",
        "addiu $18,$0,-53",
        "dsll32 $18,$18,0x19",
        "sd $17,40($29)",
        "daddu $7,$18,$20",
        "ori $8,$7,0x2000",
        "sd $8,8($29)",
        "addiu $17,$0,-1",
        "ld $8,72($8)",
        "dsrl $17,$17,0x18",
        "and $8,$8,$17",
        "sd $7,0($29)",
        "or $7,$7,$8",
        "lw $8,16($7)",
        "daddu $8,$8,$7",
        "ld $1,0($8)",
        "sd $19,32($29)",
        "or $19,$4,$0",
        "sd $21,48($29)",
        "or $21,$5,$0",
        "beq $1,$0,L4a90c_4a990",
        "sd $31,56($29)",
        "or $4,$8,$0",
        "jal fn_3a60c",
        "or $5,$19,$0",
        "ld $8,8($29)",
        "ld $8,72($8)",
        "ld $7,0($29)",
        "and $8,$8,$17",
        "or $7,$7,$8",
        "L4a90c_4a990:",
        "lw $4,20($7)",
        "beq $4,$0,L4a90c_4aa68",
        "sd $16,64($29)",
        "daddu $16,$4,$20",
        "and $16,$17,$16",
        "or $16,$18,$16",
        "L4a90c_4a9a8:",
        "bnel $16,$0,L4a90c_4aa00",
        "lbu $8,4($16)",
        "beq $0,$0,L4a90c_4aa38",
        "sll $0,$0,0x0",
        "L4a90c_4a9b8:",
        "jal fn_3a5ac",
        "or $5,$19,$0",
        "ld $7,136($16)",
        "beq $7,$0,L4a90c_4a9d0",
        "or $24,$20,$7",
        "sd $24,136($16)",
        "L4a90c_4a9d0:",
        "lw $8,0($16)",
        "beq $8,$0,L4a90c_4a9f4",
        "or $7,$0,$0",
        "dsrl32 $7,$16,0x0",
        "andi $7,$7,0xff",
        "dsll32 $7,$7,0x0",
        "daddu $7,$8,$7",
        "and $7,$17,$7",
        "or $7,$18,$7",
        "L4a90c_4a9f4:",
        "beq $7,$0,L4a90c_4aa38",
        "or $16,$7,$0",
        "L4a90c_4a9fc:",
        "lbu $8,4($16)",
        "L4a90c_4aa00:",
        "andi $8,$8,0x1",
        "bne $8,$0,L4a90c_4a9b8",
        "or $4,$16,$0",
        "lw $8,0($16)",
        "beq $8,$0,L4a90c_4aa30",
        "or $7,$0,$0",
        "dsrl32 $7,$16,0x0",
        "andi $7,$7,0xff",
        "dsll32 $7,$7,0x0",
        "daddu $7,$8,$7",
        "and $7,$17,$7",
        "or $7,$18,$7",
        "L4a90c_4aa30:",
        "bne $7,$0,L4a90c_4a9fc",
        "or $16,$7,$0",
        "L4a90c_4aa38:",
        "or $4,$19,$0",
        "jal fn_3a3a4",
        "or $5,$21,$0",
        "ld $18,16($29)",
        "ld $20,24($29)",
        "ld $19,32($29)",
        "ld $31,56($29)",
        "ld $16,64($29)",
        "ld $17,40($29)",
        "ld $21,48($29)",
        "jr $31",
        "daddiu $29,$29,80",
        "L4a90c_4aa68:",
        "beq $0,$0,L4a90c_4a9a8",
        "or $16,$0,$0",
        ".set pop",
    )
}

/// 0x4bccc: builds a node's configuration: LastModule, Origin200Module, PartitionID, DisableA and DisableB, the bank swap on a headless node, and the
/// node's component builders. SGI's instructions: the rebuild assembles to SGI's bytes.
#[unsafe(naked)]
#[unsafe(export_name = "rb_fn_4bccc")]
#[unsafe(link_section = ".text.fn_4bccc")]
pub unsafe extern "C" fn build_node_config(a0: u64, a1: u64) {
    naked_asm!(
        ".set push",
        ".set noreorder",
        ".set noat",
        "daddiu $29,$29,-992",
        "sd $17,968($29)",
        "sd $19,960($29)",
        "sd $20,944($29)",
        "sd $21,952($29)",
        "sd $23,928($29)",
        "sd $16,936($29)",
        "or $16,$4,$0",
        "sd $30,912($29)",
        "sd $31,920($29)",
        "jal fn_03f80",
        "or $30,$5,$0",
        "or $17,$0,$0",
        "lui $24,0xa800",
        "lui $25,0x1b0",
        "dsll32 $24,$24,0x0",
        "dsll32 $20,$16,0x0",
        "or $24,$24,$25",
        "lui $23,0x8000",
        "sd $22,976($29)",
        "or $20,$20,$24",
        "addiu $19,$0,1",
        "lui $22,0x9200",
        "lw $10,8($20)",
        "lui $21,0x1000",
        "dsll32 $22,$22,0x0",
        "sd $18,984($29)",
        "lui $24,0x180",
        "daddiu $18,$20,64",
        "blez $10,L4bccc_4c2cc",
        "or $16,$20,$0",
        "lui $14,0x1fc6",
        "or $22,$22,$24",
        "daddiu $14,$14,-8216",
        "addiu $11,$0,16",
        "lui $13,0xc000",
        "dsll $15,$2,0xd",
        "daddiu $13,$13,0",
        "slti $15,$15,0",
        "dsll32 $13,$13,0x0",
        "movz $11,$0,$15",
        "dadd $13,$13,$14",
        "or $11,$11,$30",
        "daddiu $24,$13,1584",
        "daddiu $25,$13,1568",
        "daddiu $3,$13,392",
        "sd $3,888($29)",
        "daddiu $7,$13,1320",
        "daddiu $6,$13,1408",
        "sd $6,880($29)",
        "daddiu $6,$13,376",
        "daddiu $5,$13,1552",
        "sd $5,896($29)",
        "daddiu $5,$13,1304",
        "daddiu $4,$13,1600",
        "sd $4,864($29)",
        "daddiu $4,$13,368",
        "daddiu $1,$13,1640",
        "sd $1,840($29)",
        "daddiu $12,$13,1472",
        "daddiu $14,$13,1488",
        "sd $14,872($29)",
        "daddiu $14,$13,1464",
        "daddiu $15,$13,1736",
        "sd $15,856($29)",
        "daddiu $15,$13,1456",
        "daddiu $31,$13,1680",
        "sd $31,848($29)",
        "beq $0,$0,L4bccc_4c058",
        "daddiu $13,$13,1368",
        "L4bccc_4bde4:",
        "beq $24,$0,L4bccc_4c264",
        "addiu $5,$0,49",
        "L4bccc_4bdec:",
        "jal fn_03f80",
        "sll $0,$0,0x0",
        "dsll $25,$2,0x7",
        "bltz $25,L4bccc_4be08",
        "daddiu $5,$29,24",
        "jal fn_54d88",
        "lh $4,34($16)",
        "L4bccc_4be08:",
        "jal fn_4c980",
        "lh $4,34($16)",
        "jal fn_4b778",
        "lh $4,34($16)",
        "lw $2,36($16)",
        "lui $31,0x4000",
        "and $31,$31,$2",
        "beq $31,$0,L4bccc_4bea4",
        "and $3,$23,$2",
        "lh $1,34($16)",
        "dsll32 $1,$1,0x0",
        "daddu $1,$22,$1",
        "ld $1,264($1)",
        "addiu $4,$0,33",
        "andi $1,$1,0xff",
        "jal fn_58ac4",
        "sd $1,832($29)",
        "or $8,$2,$0",
        "addiu $6,$0,33",
        "ld $5,896($29)",
        "daddiu $4,$29,40",
        "jal fn_581b4",
        "ld $7,832($29)",
        "or $8,$0,$0",
        "ld $5,824($29)",
        "or $9,$0,$0",
        "daddiu $6,$29,40",
        "lh $4,34($16)",
        "jal fn_55220",
        "or $7,$6,$0",
        "or $8,$0,$0",
        "ld $5,816($29)",
        "or $9,$0,$0",
        "daddiu $6,$29,40",
        "lh $4,34($16)",
        "jal fn_55220",
        "or $7,$6,$0",
        "lw $2,36($16)",
        "and $3,$23,$2",
        "L4bccc_4bea4:",
        "beq $3,$0,L4bccc_4c430",
        "L4bccc_4bea8:",
        "lui $4,0x9000",
        "L4bccc_4beac:",
        "lui $5,0x1000",
        "ori $5,$5,0x90",
        "dsll32 $4,$4,0x0",
        "or $4,$4,$5",
        "lw $4,0($4)",
        "beq $4,$0,L4bccc_4c3ac",
        "lh $11,34($16)",
        "or $4,$11,$0",
        "ld $5,760($29)",
        "daddiu $6,$29,104",
        "ld $7,768($29)",
        "jal fn_58b60",
        "or $8,$0,$0",
        "daddiu $4,$29,104",
        "or $5,$0,$0",
        "jal fn_57afc",
        "or $6,$0,$0",
        "lh $4,34($16)",
        "ld $5,752($29)",
        "daddiu $6,$29,104",
        "sb $2,44($16)",
        "ld $7,768($29)",
        "jal fn_58b60",
        "or $8,$0,$0",
        "daddiu $4,$29,104",
        "or $5,$0,$0",
        "jal fn_57afc",
        "or $6,$0,$0",
        "sb $2,40($16)",
        "L4bccc_4bf20:",
        "ld $5,744($29)",
        "L4bccc_4bf24:",
        "lbu $6,44($16)",
        "jal fn_581b4",
        "daddiu $4,$29,8",
        "lui $6,0x9000",
        "lui $7,0x1000",
        "ori $7,$7,0x90",
        "dsll32 $6,$6,0x0",
        "or $6,$6,$7",
        "lw $6,0($6)",
        "beq $6,$0,L4bccc_4c418",
        "ld $5,760($29)",
        "L4bccc_4bf50:",
        "daddiu $6,$29,8",
        "lh $4,34($16)",
        "jal fn_55104",
        "or $7,$0,$0",
        "ld $5,744($29)",
        "lbu $6,40($16)",
        "jal fn_581b4",
        "daddiu $4,$29,8",
        "daddiu $6,$29,8",
        "ld $5,752($29)",
        "lh $4,34($16)",
        "jal fn_55104",
        "or $7,$0,$0",
        "lh $10,34($16)",
        "lui $9,0x9200",
        "lui $11,0x1e0",
        "dsll32 $9,$9,0x0",
        "dsll32 $10,$10,0x0",
        "or $9,$9,$11",
        "addiu $8,$0,255",
        "daddu $9,$9,$10",
        "lbu $10,40($16)",
        "dsll32 $8,$8,0x10",
        "ld $11,256($9)",
        "nor $8,$8,$0",
        "dsll32 $10,$10,0x10",
        "and $8,$8,$11",
        "or $8,$8,$10",
        "sd $8,256($9)",
        "jal fn_5485c",
        "lh $4,34($16)",
        "lh $11,34($16)",
        "lui $12,0x9000",
        "lui $15,0x3000",
        "dsll32 $12,$12,0x0",
        "lw $13,36($16)",
        "dsll32 $14,$11,0x0",
        "or $12,$12,$15",
        "daddu $12,$12,$14",
        "andi $14,$2,0xf",
        "sb $14,43($16)",
        "lw $14,160($12)",
        "and $13,$23,$13",
        "sb $14,41($16)",
        "lw $12,164($12)",
        "beq $13,$0,L4bccc_4c504",
        "sb $12,42($16)",
        "L4bccc_4c00c:",
        "jal fn_4c61c",
        "or $4,$11,$0",
        "ld $4,744($29)",
        "ld $5,752($29)",
        "ld $6,760($29)",
        "ld $7,768($29)",
        "ld $11,776($29)",
        "ld $12,784($29)",
        "ld $13,792($29)",
        "ld $14,800($29)",
        "ld $15,808($29)",
        "ld $24,816($29)",
        "ld $25,824($29)",
        "lw $10,8($20)",
        "L4bccc_4c044:",
        "addiu $17,$17,1",
        "slt $31,$17,$10",
        "daddiu $18,$18,512",
        "beq $31,$0,L4bccc_4c2cc",
        "daddiu $16,$16,512",
        "L4bccc_4c058:",
        "lbu $1,32($16)",
        "bne $19,$1,L4bccc_4c044",
        "sll $0,$0,0x0",
        "lw $2,36($16)",
        "and $3,$21,$2",
        "bne $3,$0,L4bccc_4c044",
        "sll $0,$0,0x0",
        "sd $25,824($29)",
        "sd $24,816($29)",
        "sd $15,808($29)",
        "sd $14,800($29)",
        "sd $13,792($29)",
        "sd $12,784($29)",
        "sd $11,776($29)",
        "sd $7,768($29)",
        "lui $8,0x1",
        "sd $6,760($29)",
        "and $8,$8,$2",
        "sd $5,752($29)",
        "beq $8,$0,L4bccc_4c044",
        "sd $4,744($29)",
        "or $4,$13,$0",
        "jal fn_57844",
        "lh $5,34($16)",
        "lh $9,34($16)",
        "dsll32 $9,$9,0x0",
        "daddu $9,$22,$9",
        "sd $0,80($9)",
        "lh $8,34($16)",
        "lui $6,0x9000",
        "lui $7,0x1000",
        "ori $7,$7,0x9c",
        "dsll32 $8,$8,0x0",
        "dsll32 $6,$6,0x0",
        "daddu $8,$22,$8",
        "or $6,$6,$7",
        "sd $0,88($8)",
        "lui $4,0x9000",
        "lw $6,0($6)",
        "dsll32 $4,$4,0x0",
        "dli $9,0xdfff",
        "dsll $9,$9,0x10",
        "addiu $2,$0,5",
        "beq $6,$0,L4bccc_4c3a4",
        "lh $11,34($16)",
        "L4bccc_4c10c:",
        "dsll32 $2,$2,0x3",
        "dsll32 $11,$11,0x0",
        "lui $10,0x9200",
        "lui $12,0x1a0",
        "dsll32 $10,$10,0x0",
        "lui $5,0x9000",
        "lui $7,0x1000",
        "ori $7,$7,0x8c",
        "dsll32 $5,$5,0x0",
        "or $5,$5,$7",
        "lui $7,0x1000",
        "or $10,$10,$12",
        "ori $7,$7,0x88",
        "or $4,$4,$7",
        "lui $7,0xffc0",
        "lwu $5,0($5)",
        "daddu $10,$10,$11",
        "ori $7,$7,0xf83",
        "ori $9,$9,0xffff",
        "ld $8,24($10)",
        "dsll32 $7,$7,0x0",
        "dsll32 $3,$6,0xc",
        "lw $4,0($4)",
        "or $7,$7,$9",
        "dsll32 $5,$5,0x11",
        "and $7,$7,$8",
        "or $3,$3,$5",
        "or $2,$2,$7",
        "beq $4,$0,L4bccc_4c398",
        "or $2,$2,$3",
        "L4bccc_4c184:",
        "or $5,$0,$0",
        "sd $2,24($10)",
        "lh $4,34($16)",
        "jal fn_562cc",
        "or $6,$18,$0",
        "bltz $2,L4bccc_4c420",
        "ld $4,880($29)",
        "lh $9,34($16)",
        "L4bccc_4c1a4:",
        "dsll32 $9,$9,0x0",
        "daddu $9,$22,$9",
        "addiu $8,$0,8192",
        "sd $8,56($9)",
        "lh $7,34($16)",
        "lui $5,0x9000",
        "lui $6,0x1000",
        "ori $6,$6,0x78",
        "dsll32 $7,$7,0x0",
        "dsll32 $5,$5,0x0",
        "daddu $7,$22,$7",
        "or $5,$5,$6",
        "sd $0,40($7)",
        "ld $5,0($5)",
        "jal fn_568ec",
        "lh $4,34($16)",
        "daddiu $5,$29,0",
        "jal fn_566c8",
        "lh $4,34($16)",
        "ld $5,808($29)",
        "lhu $6,0($29)",
        "jal fn_581b4",
        "daddiu $4,$29,8",
        "daddiu $6,$29,8",
        "ld $5,800($29)",
        "lh $4,34($16)",
        "jal fn_55104",
        "or $7,$0,$0",
        "daddiu $5,$29,16",
        "jal fn_55fd8",
        "lh $4,34($16)",
        "daddiu $6,$29,24",
        "ld $5,784($29)",
        "or $7,$0,$0",
        "lh $4,34($16)",
        "jal fn_58b60",
        "or $8,$0,$0",
        "daddiu $6,$29,24",
        "or $5,$0,$0",
        "lh $4,34($16)",
        "jal fn_4caec",
        "or $7,$30,$0",
        "addiu $5,$0,48",
        "jal fn_5566c",
        "daddiu $4,$29,24",
        "beq $2,$0,L4bccc_4bde4",
        "lbu $24,16($29)",
        "addiu $5,$0,49",
        "L4bccc_4c264:",
        "jal fn_5566c",
        "daddiu $4,$29,24",
        "bne $2,$0,L4bccc_4c388",
        "lbu $10,17($29)",
        "beq $10,$0,L4bccc_4c388",
        "sll $0,$0,0x0",
        "lh $11,34($16)",
        "lui $12,0x9200",
        "lui $14,0x1a0",
        "dsll32 $12,$12,0x0",
        "dsll32 $13,$11,0x0",
        "or $12,$12,$14",
        "daddu $12,$12,$13",
        "ld $12,24($12)",
        "dsrl32 $12,$12,0x0",
        "andi $12,$12,0x3",
        "sltiu $12,$12,2",
        "beq $12,$0,L4bccc_4bdec",
        "ld $4,872($29)",
        "jal fn_57844",
        "or $5,$11,$0",
        "addiu $5,$0,2",
        "jal fn_559cc",
        "lh $4,34($16)",
        "beq $0,$0,L4bccc_4bdec",
        "sll $0,$0,0x0",
        "L4bccc_4c2cc:",
        "blez $10,L4bccc_4c354",
        "or $17,$0,$0",
        "addiu $19,$0,1",
        "lui $21,0x1000",
        "lui $18,0x1",
        "lui $23,0x8000",
        "lui $22,0x4",
        "beq $0,$0,L4bccc_4c300",
        "or $16,$20,$0",
        "L4bccc_4c2f0:",
        "addiu $17,$17,1",
        "slt $15,$17,$10",
        "beq $15,$0,L4bccc_4c354",
        "daddiu $16,$16,512",
        "L4bccc_4c300:",
        "lbu $24,32($16)",
        "bne $19,$24,L4bccc_4c2f0",
        "sll $0,$0,0x0",
        "lw $2,36($16)",
        "and $25,$21,$2",
        "bne $25,$0,L4bccc_4c2f0",
        "and $31,$18,$2",
        "and $3,$22,$2",
        "beq $31,$0,L4bccc_4c2f0",
        "and $1,$23,$2",
        "bne $1,$0,L4bccc_4c2f0",
        "sll $0,$0,0x0",
        "beq $3,$0,L4bccc_4c2f0",
        "sll $0,$0,0x0",
        "jal fn_46b04",
        "lh $4,34($16)",
        "lw $10,8($20)",
        "addiu $17,$17,1",
        "slt $4,$17,$10",
        "bne $4,$0,L4bccc_4c300",
        "daddiu $16,$16,512",
        "L4bccc_4c354:",
        "ld $22,976($29)",
        "ld $30,912($29)",
        "ld $18,984($29)",
        "ld $16,936($29)",
        "ld $17,968($29)",
        "ld $19,960($29)",
        "ld $31,920($29)",
        "ld $20,944($29)",
        "or $2,$0,$0",
        "ld $21,952($29)",
        "ld $23,928($29)",
        "jr $31",
        "daddiu $29,$29,992",
        "L4bccc_4c388:",
        "lw $5,36($16)",
        "or $5,$23,$5",
        "beq $0,$0,L4bccc_4bdec",
        "sw $5,36($16)",
        "L4bccc_4c398:",
        "lui $6,0x2000",
        "beq $0,$0,L4bccc_4c184",
        "or $2,$6,$2",
        "L4bccc_4c3a4:",
        "beq $0,$0,L4bccc_4c10c",
        "addiu $6,$0,1",
        "L4bccc_4c3ac:",
        "daddiu $4,$29,112",
        "jal fn_58438",
        "or $5,$11,$0",
        "jal fn_46dc0",
        "daddiu $4,$29,112",
        "daddiu $4,$29,112",
        "jal fn_4f0d0",
        "sb $2,44($16)",
        "lb $7,44($16)",
        "or $6,$2,$0",
        "bltz $7,L4bccc_4c5b0",
        "sb $2,40($16)",
        "L4bccc_4c3dc:",
        "dsll32 $8,$6,0x18",
        "dsra32 $8,$8,0x18",
        "bgez $8,L4bccc_4bf20",
        "or $4,$20,$0",
        "jal fn_4ee80",
        "or $5,$17,$0",
        "ld $4,856($29)",
        "andi $5,$2,0xff",
        "jal fn_57844",
        "sb $2,40($16)",
        "lb $9,40($16)",
        "bgez $9,L4bccc_4bf24",
        "ld $5,744($29)",
        "beq $0,$0,L4bccc_4bf20",
        "sb $0,40($16)",
        "L4bccc_4c418:",
        "beq $0,$0,L4bccc_4bf50",
        "ld $5,888($29)",
        "L4bccc_4c420:",
        "jal fn_57844",
        "lh $5,34($16)",
        "beq $0,$0,L4bccc_4c1a4",
        "lh $9,34($16)",
        "L4bccc_4c430:",
        "jal fn_512d8",
        "lh $4,34($16)",
        "jal fn_51228",
        "lh $4,34($16)",
        "lh $4,34($16)",
        "or $5,$0,$0",
        "dsll32 $4,$4,0x0",
        "jal fn_50ff8",
        "daddu $4,$22,$4",
        "sd $2,904($29)",
        "bne $2,$0,L4bccc_4c518",
        "lh $11,34($16)",
        "ld $4,864($29)",
        "jal fn_57844",
        "or $5,$11,$0",
        "L4bccc_4c46c:",
        "lui $6,0x9000",
        "L4bccc_4c470:",
        "lui $7,0x1000",
        "ori $7,$7,0x90",
        "dsll32 $6,$6,0x0",
        "or $6,$6,$7",
        "lw $6,0($6)",
        "bne $6,$0,L4bccc_4c4ac",
        "lui $8,0x9000",
        "lui $9,0x1000",
        "ori $9,$9,0xa8",
        "dsll32 $8,$8,0x0",
        "or $8,$8,$9",
        "lw $8,0($8)",
        "andi $8,$8,0x1",
        "beq $8,$0,L4bccc_4c4bc",
        "sll $0,$0,0x0",
        "L4bccc_4c4ac:",
        "jal fn_50fc0",
        "lh $4,34($16)",
        "beq $2,$0,L4bccc_4c5e4",
        "addiu $4,$0,-55",
        "L4bccc_4c4bc:",
        "lh $4,34($16)",
        "L4bccc_4c4c0:",
        "dsll32 $4,$4,0x0",
        "jal fn_56d68",
        "daddu $4,$22,$4",
        "blez $2,L4bccc_4c590",
        "ld $5,776($29)",
        "lw $8,36($16)",
        "addiu $6,$0,1",
        "lh $4,34($16)",
        "lui $7,0x4",
        "or $7,$7,$8",
        "jal fn_56b9c",
        "sw $7,36($16)",
        "ld $4,904($29)",
        "jal fn_50ad4",
        "ld $5,776($29)",
        "beq $0,$0,L4bccc_4beac",
        "lui $4,0x9000",
        "L4bccc_4c504:",
        "or $4,$11,$0",
        "jal fn_4a90c",
        "addiu $5,$0,1",
        "beq $0,$0,L4bccc_4c00c",
        "lh $11,34($16)",
        "L4bccc_4c518:",
        "lui $5,0x9200",
        "lui $6,0x100",
        "ori $6,$6,0x20",
        "dsll32 $5,$5,0x0",
        "or $5,$5,$6",
        "ld $5,0($5)",
        "or $4,$11,$0",
        "dsubu $5,$19,$5",
        "jal fn_507f4",
        "sll $5,$5,0x0",
        "lw $8,36($16)",
        "lui $7,0x4000",
        "and $7,$7,$8",
        "beq $7,$0,L4bccc_4c470",
        "lui $6,0x9000",
        "ld $4,904($29)",
        "jal fn_50320",
        "addiu $5,$0,1",
        "beq $2,$0,L4bccc_4c570",
        "or $5,$2,$0",
        "addiu $9,$0,33",
        "sh $9,4($2)",
        "L4bccc_4c570:",
        "ld $4,904($29)",
        "jal fn_474a8",
        "addiu $6,$0,1",
        "beq $2,$0,L4bccc_4c470",
        "lui $6,0x9000",
        "addiu $10,$0,33",
        "beq $0,$0,L4bccc_4c46c",
        "sh $10,4($2)",
        "L4bccc_4c590:",
        "jal fn_50a28",
        "lh $4,34($16)",
        "lw $12,36($16)",
        "lui $11,0xfffb",
        "ori $11,$11,0xffff",
        "and $11,$11,$12",
        "beq $0,$0,L4bccc_4bea8",
        "sw $11,36($16)",
        "L4bccc_4c5b0:",
        "or $4,$20,$0",
        "jal fn_4ed34",
        "or $5,$17,$0",
        "andi $7,$2,0xff",
        "dsll32 $12,$7,0x18",
        "dsra32 $12,$12,0x18",
        "bltz $12,L4bccc_4c604",
        "sb $2,44($16)",
        "ld $4,848($29)",
        "jal fn_569cc",
        "or $5,$7,$0",
        "L4bccc_4c5dc:",
        "beq $0,$0,L4bccc_4c3dc",
        "lbu $6,40($16)",
        "L4bccc_4c5e4:",
        "lh $5,34($16)",
        "dsll32 $4,$4,0x19",
        "dsll32 $5,$5,0x0",
        "daddu $4,$4,$5",
        "jal fn_50d6c",
        "ld $5,904($29)",
        "beq $0,$0,L4bccc_4c4c0",
        "lh $4,34($16)",
        "L4bccc_4c604:",
        "ld $4,840($29)",
        "lh $6,34($16)",
        "jal fn_57844",
        "lbu $5,43($16)",
        "beq $0,$0,L4bccc_4c5dc",
        "sb $0,44($16)",
        ".set pop",
    )
}

/// 0x50320: the next entry of kind `kind` from the start of a record's table (0x474a8 with no starting entry).
#[inline(never)]
#[unsafe(export_name = "rb_fn_50320")]
#[unsafe(link_section = ".text.fn_50320")]
pub unsafe extern "C" fn first_entry(rec: u64, kind: u64) -> u64 {
    unsafe { names::next_board_entry(rec, 0, kind) }
}

/// 0x507f4: fills the clock fields (0x456c4) of the node's CPU record in slot `kind` (`nasid` -1 is this node). Gives 0, or -1
/// with a line for a missing board or CPU.
#[inline(never)]
#[unsafe(export_name = "rb_fn_507f4")]
#[unsafe(link_section = ".text.ovf.fn_507f4")]
pub unsafe extern "C" fn fill_cpu_clock(nasid: u64, kind: u64) -> i64 {
    unsafe {
        let nasid = if nasid == u64::MAX { (names::node_number_5ac1c() as u16) as i16 as i64 as u64 } else { nasid };
        let hi = nasid << 32;
        let base = NODE_RAM_x.wrapping_add(hi);
        let root = base | (rd64(base | 0x2000 | 72) & MASK40);
        let head = rd32(root + 20) as i32 as i64 as u64;
        let list = if head != 0 { NODE_RAM_x | (head.wrapping_add(hi) & MASK40) } else { 0 };
        let board = names::find_in_list(list, 17);
        if board == 0 {
            names::console_printf(POOL_B_x + 21528, nasid);
            return -1;
        }
        let mut cpu = names::first_entry(board, 1);
        if cpu == 0 {
            names::console_printf(POOL_B_x + 21584);
            return -1;
        }
        loop {
            if rd8(cpu + 24) as u64 == kind {
                names::cpu_clock_fields(nasid, cpu);
                return 0;
            }
            cpu = names::next_board_entry(board, cpu, 1);
            if cpu == 0 {
                names::console_printf(POOL_B_x + 21640);
                return -1;
            }
        }
    }
}

/// 0x50910: copies the local node's configuration blocks (at 0x1bd0000 of its RAM) into the target node's: a flag word
/// saying whether the source starts with zero, then the 80, 80, 192, 32 and 192-byte pieces at +8, +88, +168, +360 and +392.
#[inline(never)]
#[unsafe(export_name = "rb_fn_50910")]
#[unsafe(link_section = ".text.ovf.fn_50910")]
pub unsafe extern "C" fn copy_config_blocks(node: u64) {
    unsafe {
        let src = (names::node_number_5ac1c() << 32) | got_x!(-30048);
        let empty = (rd64(src) == 0) as u64;
        let t = names::next_board_entry(node, 0, 2);
        if t == 0 {
            names::console_printf(POOL_B_x + 18632);
            return;
        }
        let hi = ((node >> 32) & 0xff) << 32;
        let dst = NODE_RAM_x | ((rd32(t + 48) as i32 as i64 as u64).wrapping_add(hi) & MASK40);
        wr32(dst, empty as u32);
        names::move_bytes(dst + 8, src + 8, 80);
        names::move_bytes(dst + 88, src + 88, 80);
        names::move_bytes(dst + 168, src + 168, 192);
        names::move_bytes(dst + 360, src + 360, 32);
        let far = NODE_RAM_x | ((rd32(dst + 788) as i32 as i64 as u64).wrapping_add(hi) & MASK40);
        names::move_bytes(far, src + 392, 192);
    }
}

/// 0x50d6c: builds the midplane board record of a node from its module ID text (the module and serial strings, the Laser
/// part number) and files it in the node's board list. Gives the filed record, or 0 when none could be allocated.
#[inline(never)]
#[unsafe(export_name = "rb_fn_50d6c")]
#[unsafe(link_section = ".text.ovf.fn_50d6c")]
pub unsafe extern "C" fn midplane_board(base: u64, node: u64) -> u64 {
    unsafe {
        let mut buf = MaybeUninit::<[u64; 2]>::uninit();
        let b = buf.as_mut_ptr() as u64;
        let nasid = ((base >> 32) & 0xff) as u16 as i16 as i64 as u64;
        let rec = names::new_board_record(nasid);
        if rec == 0 {
            names::console_printf(POOL_B_w + 22832);
            return 0;
        }
        wr8(rec + 5, 65);
        wr8(rec + 10, 48);
        let w90 = rd32(0x9000_0000_1000_0090);
        let wa8 = rd32(0x9000_0000_1000_00a8);
        if w90 != 0 || wa8 & 1 != 0 {
            if names::widget_is_plain_if_enabled(nasid) != 0 {
                names::add_crossbow_entry(base, rec);
            }
        } else {
            names::add_crossbow_entry(base, rec);
        }
        let new = names::make_board_entry(base, rec, 0, 26, 0);
        wr8(new + 2, 0);
        wr8(rec + 23, rd8(rec + 23).wrapping_sub(1));
        if rd32(0x9000_0000_1000_0090) == 0 {
            parse_module_text(nasid, node, rec, new, b);
        }
        names::append_to_list(nasid, rec)
    }
}

/// 0x50fc0: whether the widget's part is plain, when the machine word of the boot flash (0x90) is set;
/// 0 when it is clear.
#[inline(never)]
#[unsafe(export_name = "rb_fn_50fc0")]
#[unsafe(link_section = ".text.fn_50fc0")]
pub unsafe extern "C" fn widget_is_plain_if_enabled(widget: u64) -> u64 {
    unsafe { if rd32(got!(GOT_MACHINE_WORD)) != 0 { names::widget_part_is_plain(widget) } else { 0 } }
}

/// 0x50ff8: builds the node board record (the IP27 or IP31 board) and files it: the CPU, hub and memory components,
/// the board's text copied from the node's identity text or the IP31 default.
#[inline(never)]
#[unsafe(export_name = "rb_fn_50ff8")]
#[unsafe(link_section = ".text.ovf.fn_50ff8")]
pub unsafe extern "C" fn node_board(base: u64) -> u64 {
    unsafe {
        let nasid = ((base >> 32) & 0xff) as u16 as i16 as i64 as u64;
        let rec = names::new_board_record(nasid);
        if rec == 0 {
            names::console_printf(POOL_B_w + 21480);
            return 0;
        }
        let flag = rd32(0x9000_0000_1000_00a8) & 1;
        let word = rd32(got_word());
        if flag != 0 {
            wr16(rec + 14, 1);
        }
        wr8(rec + 5, 17);
        if rd8(rec + 6) < 3 {
            wr8(rec + 6, 3);
        }
        let v = rd64(base + 0x60_0000);
        wr8(rec + 7, ((v >> 4) & 0xf) as u8);
        if word == 0 {
            let w = rd64(base + 0x22_0048) & 0xff;
            wr8(rec + 10, names::local_slot_byte(w) as u8);
        }
        let which = rd64(base + 32) as u16 as i16 as i64 as u64;
        if rd64(base + 64) != 0 {
            names::cpu_component(base, rec, 0, (which == 0) as u64);
        }
        if rd64(base + 72) != 0 {
            names::cpu_component(base, rec, 1, ((which ^ 1) == 0) as u64);
        }
        names::hub_component(base, rec);
        names::memory_component(base, rec, 3);
        let t = names::next_board_entry(rec, 0, 2);
        let name = if t != 0 {
            let off = rd32(t + 80) as i32 as i64 as u64;
            if off == 0 { 0 } else { node_ram(nasid, off) }
        } else {
            0
        };
        let kind = if names::board_is_ip31(nasid, 0, name) != 0 { POOL_B_w + 21160 } else { POOL_B_w + 21168 };
        names::copy_cstr(rec + 153, kind);
        names::append_to_list(nasid, rec)
    }
}



/// 0x39ff0: builds the IP31 node board record for the hub at `base` on `nasid` and files it: the CPU, hub and
/// memory components, the slot and unit numbers, and the board text (IP31 when the node's board is one).
#[inline(never)]
#[unsafe(export_name = "rb_fn_39ff0")]
#[unsafe(link_section = ".text.ovf.fn_39ff0")]
pub unsafe extern "C" fn build_node_board(base: u64, _unused: u64, nasid: u64) -> u64 {
    unsafe {
        let rec = names::new_board_record(nasid);
        if rec == 0 {
            names::console_printf(got!(-31200) + 21480);
            return 0;
        }
        if rd32(got!(-30688)) & 1 != 0 {
            wr16(rec + 14, 1);
        }
        wr8(rec + 5, 17);
        names::clear_record_flag_bit(rec);
        let word = rd32(got!(-31192) + 0x5030);
        wr8(rec + 7, ((rd64(base + 0x60_0000) >> 4) & 0xf) as u8);
        if word == 0 {
            wr8(rec + 10, names::local_slot_byte(rd64(base + 0x22_0048) & 0xff) as u8);
        }
        let node = ((base >> 32) & 0xff) as u16 as i16 as i64 as u64;
        wr8(rec + 10, names::node_slot_id(node) as u8);
        let pool = got!(-31216);
        let name = pool + if rd32(got!(-30880)) != 0 { 376 } else { 392 };
        let mut buf = MaybeUninit::<u64>::uninit();
        names::env_lookup(node, name, buf.as_mut_ptr() as u64, pool + 1320, 0);
        wr16(rec + 14, (names::parse_decimal(buf.as_mut_ptr() as u64) as u64) as u16);
        names::cpu_component(base, rec, 0, 1);
        names::cpu_component(base, rec, 1, 1);
        names::hub_component(base, rec, 2);
        names::memory_component(base, rec, 3);
        let t = names::next_board_entry(rec, 0, 2);
        let off = if t != 0 { rd32(t + 80) as i32 as i64 as u64 } else { 0 };
        let mut ram = node_ram(nasid, off);
        asm!("movz {r}, $zero, {c}", r = inout(reg) ram, c = in(reg) off, options(nomem, nostack));
        let text = if names::board_is_ip31(node, 0, ram) != 0 { 21160 } else { 21168 };
        names::copy_cstr(rec + 153, got!(-31200) + text);
        names::append_to_list(nasid, rec)
    }
}

/// 0x511d4: clears an entry of the node's table: the entry sits `index * stride` past the table's start, where
/// the node's window at +0x20a8 gives the stride and +0x2088 the start. It gets the tag, a zero, all ones
/// and a zero.
#[inline(never)]
#[unsafe(export_name = "rb_fn_511d4")]
#[unsafe(link_section = ".text.ovf.fn_511d4")]
pub unsafe extern "C" fn init_table_entry(nasid: u64, index: u64) {
    unsafe {
        let window = NODE_RAM.wrapping_add(nasid << 32);
        let page = window | 0x2000;
        let stride = rd64(page + 168);
        let start = rd64(page + 136);
        let entry = window | (start.wrapping_add(index.wrapping_mul(stride)) & MASK40);
        let tag = got!(GOT_KLCONFIG_TAG);
        wr64(entry + 32, 0);
        wr64(entry + 24, !0);
        wr64(entry + 16, 0);
        wr64(entry, tag);
    }
}

/// 0x548b0: when the low nibble of `flags` is 3, prints the first 14 characters of `name`.
#[inline(never)]
#[unsafe(export_name = "rb_fn_548b0")]
#[unsafe(link_section = ".text.ovf.fn_548b0")]
pub unsafe extern "C" fn print_name_tag(name: u64, flags: u64) {
    if flags & 0xf == 3 {
        unsafe {
            let mut text = [0u8; 16];
            names::copy_string_by_words((text.as_mut_ptr() as u64), name, 14);
            core::ptr::write_volatile(text.as_mut_ptr().add(14), 0);
            names::console_printf(FLASH + STR_BANK_TAG_FMT, text.as_ptr());
        }
    }
}

/// 0x549b8: the same for the local node, through MD_SLOTID_USTAT's own address.
#[unsafe(export_name = "rb_fn_549b8")]
#[unsafe(link_section = ".text.fn_549b8")]
#[inline(never)]
pub unsafe extern "C" fn local_slot_id() -> u64 {
    unsafe { names::local_slot_byte(rd64(got::<GOT_SLOTID_USTAT>()) & 0xff) }
}

/// 0x569a8: low nibble of fn_549b8's result.
#[unsafe(export_name = "rb_fn_569a8")]
#[unsafe(link_section = ".text.fn_569a8")]
#[inline(never)]
#[inline(never)]
pub unsafe extern "C" fn slot_nibble() -> u64 {
    unsafe { names::local_slot_id() & 0xf }
}

/// 0x583b8: remember a callback and its argument in the context (+416, +424), then call it with every
/// 96-byte entry the context yields, until the entry source fails. Returns 0.
#[inline(never)]
#[unsafe(export_name = "rb_fn_583b8")]
#[unsafe(link_section = ".text.ovf.fn_583b8")]
pub unsafe extern "C" fn for_each_node_entry(ctx: u64, cb: u64, arg: u64) -> u64 {
    unsafe {
        sgi_frame!(96);
        wr64(ctx + 424, arg);
        wr64(ctx + 416, cb);
        if cb != 0 && names::ring_take_string(ctx, fb!(), 96) >= 0 {
            let cb: unsafe extern "C" fn(u64, u64) = core::mem::transmute(cb);
            loop {
                cb(arg, fb!());
                if names::ring_take_string(ctx, fb!(), 96) < 0 {
                    break;
                }
            }
        }
        sgi_frame_end!(96);
        0
    }
}



/// `x` with only its low 40 bits: two shifts as SGI's code has, where Rust builds the mask in three instructions.
#[inline(always)]
fn low40(x: u64) -> u64 {
    let r: u64;
    unsafe { asm!("dsll {r}, {x}, 24", "dsrl {r}, {r}, 24", r = out(reg) r, x = in(reg) x, options(pure, nomem, nostack)) };
    r
}

/// `v << 8` as the 32-bit `sll`, sign-extended; the compiler adds two redundant `sll`s around it.
#[inline(always)]
fn sll8(v: u64) -> u64 {
    let r: u64;
    unsafe { asm!("sll {r}, {v}, 8", r = out(reg) r, v = in(reg) v, options(pure, nomem, nostack)) };
    r
}

/// 0x3a1e8: `(node, v, i)`: stores `(v << 8) | 0x1000` in entry `i` of the Hub window's table of doublewords
/// at +352 on `node` (the window at the global pointer's -30888 entry).
#[inline(never)]
#[unsafe(export_name = "rb_fn_3a1e8")]
#[unsafe(link_section = ".text.fn_3a1e8")]
pub unsafe extern "C" fn set_hub_table_entry(node: u64, v: u64, i: u64) {
    unsafe {
        let w = sll8(v) | 0x1000;
        wr64((i << 3).wrapping_add(node << 32).wrapping_add(g!(-30888)) + 352, w);
    }
}

/// 0x3a20c: `(base, n, v)`: stores the halfword `v` in port `n` (8 to 15) of the 8-entry table at `base` + 56.
#[inline(never)]
#[unsafe(export_name = "rb_fn_3a20c")]
#[unsafe(link_section = ".text.fn_3a20c")]
pub unsafe extern "C" fn set_port_entry(base: u64, n: u64, v: u64) {
    unsafe { wr16((n << 3).wrapping_add(base).wrapping_sub(8), v as u16) }
}

/// 0x3a21c: `(base, v)`: stores the halfword `v` in all eight entries of the port table at `base` + 56.
/// Overflow: 8 bytes over SGI's size.
#[inline(never)]
#[unsafe(export_name = "rb_fn_3a21c")]
#[unsafe(link_section = ".text.ovf.fn_3a21c")]
pub unsafe extern "C" fn fill_port_entries(base: u64, v: u16) {
    unsafe {
        let mut p = base + 56;
        loop {
            wr16(p, v);
            p += 8;
            if p == base + 120 {
                break;
            }
        }
    }
}

/// 0x3a238: `(dst, node, src, other)`: fills the port table at `dst` + 56 from `src`'s: the entry of the port the
/// node's interface register names gets `node`, the others get `other` and `src`'s byte at +58 and word at +60.
#[inline(never)]
#[unsafe(export_name = "rb_fn_3a238")]
#[unsafe(link_section = ".text.fn_3a238")]
pub unsafe extern "C" fn copy_port_entries(dst: u64, node: u64, src: u64, other: u64) {
    unsafe {
        let hit = (names::interface_nibble(node).wrapping_sub(8) as i64) << 3;
        let mut off = 0i64;
        while off != 64 {
            let (e, f) = ((dst as i64 + off) as u64, (src as i64 + off) as u64);
            if off == hit {
                wr16(e + 56, node as u16);
            } else {
                wr16(e + 56, other as u16);
                wr8(e + 58, rd8(f + 58));
                wr32(e + 60, rd32(f + 60));
            }
            off += 8;
        }
    }
}

/// 0x3a9d8: `(s)`: the value of the hex digits at `s`, after an optional `0x` or `0X`; stops at the first other byte.
#[inline(never)]
#[unsafe(export_name = "rb_fn_3a9d8")]
#[unsafe(link_section = ".text.fn_3a9d8")]
pub unsafe extern "C" fn parse_hex(s: u64) -> u64 {
    unsafe {
        let mut p = s;
        let mut c = rd8(p);
        if c == b'0' && matches!(rd8(p + 1), b'x' | b'X') {
            p += 2;
            c = rd8(p);
        }
        let mut v = 0u64;
        loop {
            let d = match c {
                b'0'..=b'9' => c - b'0',
                b'a'..=b'f' => c - b'a' + 10,
                b'A'..=b'F' => c - b'A' + 10,
                _ => return v,
            };
            v = (v << 4) + d as u64;
            p += 1;
            c = rd8(p);
        }
    }
}

/// 0x3bd20: `(router, rec, v, b)`: adds a router component (type 9) to board record `rec` with the router's id,
/// `v` at +28, `b` at +24 and a 64-byte heap block holding six of its words. A missing entry or heap prints a line.
/// Overflow: 8 bytes over SGI's size.
#[inline(never)]
#[unsafe(export_name = "rb_fn_3bd20")]
#[unsafe(link_section = ".text.ovf.fn_3bd20")]
pub unsafe extern "C" fn build_router_component(router: u64, rec: u64, v: u64, b: u64) {
    unsafe {
        let node = sx16(rd16(rec + 32));
        let e = names::add_board_entry(node, rec);
        if e == 0 {
            names::console_printf(g!(-31200) + 22336, node);
            return;
        }
        wr8(e + 2, 1);
        wr8(e + 1, 2);
        wr8(e, 9);
        let id = rd64(router + 8);
        wr8(e + 24, b as u8);
        wr32(e + 28, v as u32);
        wr64(e + 16, id);
        wr32(e + 56, rd16(router + 6) as u32);
        let mut p = e;
        while p != e + 48 {
            p += 8;
            wr16(p + 72, 0xffff);
        }
        wr32(e + 128, 0);
        let h = names::heap_alloc(node, 2, 64) as u32;
        wr32(e + 48, h);
        if h as i32 == -1 {
            names::console_printf(g!(-31200) + 22392, node);
            return;
        }
        let mut d = low40((h as i32 as i64 as u64).wrapping_add(((rec >> 32) & 0xff) << 32)) | NODE_RAM;
        let mut s = router;
        while s != router + 96 {
            s += 16;
            d += 8;
            wr64(d + 8, rd64(s + 24));
        }
    }
}

/// 0x3c2c8: `(rec, slot, kind)`: for each used link of `slot` and each record 0x3c174 finds for it with `kind` and
/// bit 31 of +36 clear, makes a record (0x3c074; a failure prints a line). Marks all but the first with bit 2 of +9
/// and gives the first. Overflow: 8 bytes over SGI's size.
#[inline(never)]
#[unsafe(export_name = "rb_fn_3c2c8")]
#[unsafe(link_section = ".text.ovf.fn_3c2c8")]
pub unsafe extern "C" fn add_meta_router_board(rec: u64, slot: u64, kind: u64) -> u64 {
    unsafe {
        let first = (slot << 9) + rec;
        let mut result = 0u64;
        let mut at = first;
        let mut n = 1u32;
        while at != first + 96 {
            if sx16(rd16(at + 64)) != !0 {
                let mut cursor: u32 = !0;
                let mut v = names::next_hub_behind_port(rec, slot, n as i32 as i64 as u64, &mut cursor);
                while v != -1 {
                    let e = rec + ((v as u64) << 9);
                    if kind == rd8(e + 40) as u64 && rd32(e + 36) & 0x8000_0000 == 0 {
                        let r = names::new_router_board(rec, sx16(rd16(e + 34)), first + 32, 51);
                        if r == 0 {
                            names::debug_printf(g!(-31200) + 23888, sx16(rd16(e + 34)));
                        } else {
                            wr8(r + 16, kind as u8);
                            if result != 0 {
                                wr8(r + 9, rd8(r + 9) | 4);
                            } else {
                                result = r;
                            }
                        }
                    }
                    v = names::next_hub_behind_port(rec, slot, n as i32 as i64 as u64, &mut cursor);
                }
            }
            at += 16;
            n += 1;
        }
        result
    }
}

/// 0x3c740: `(rec)`: whether the node's text block (tagged 'Z' at 14466, `rec`'s byte at +8 at 14337) holds the label
/// made from `rec`'s byte at +12. Overflow: 4 bytes over SGI's size.
#[inline(never)]
#[unsafe(export_name = "rb_fn_3c740")]
#[unsafe(link_section = ".text.ovf.fn_3c740")]
pub unsafe extern "C" fn node_block_names_board(rec: u64) -> u32 {
    unsafe {
        let r1 = names::node_number_5ac1c();
        let r2 = names::node_number_5ac1c();
        let r3 = names::node_number_5ac1c();
        let r4 = names::node_number_5ac1c();
        let page = |n: u64| NODE_RAM.wrapping_add(n << 32) | 0x2000;
        let root = low40(rd64(page(r1) + 72)) | NODE_RAM.wrapping_add(r2 << 32);
        let area = low40(rd64(page(r3) + 72)) | NODE_RAM.wrapping_add(r4 << 32);
        let p = (rd32(root + 16) as i32 as i64 as u64).wrapping_add(area);
        if p == 0 {
            return 0;
        }
        let blk = (rd64(p).wrapping_add(0x5_fe88)) | (names::node_number_5ac1c() << 32);
        let want = rd8(rec + 8) as i8;
        if names::byte_at(blk, 14466) & 0xff != 90 {
            return 0;
        }
        if want != names::byte_at(blk, 14337) as i8 {
            return 0;
        }
        let mut text = MaybeUninit::<[u64; 16]>::uninit();
        let mut label = MaybeUninit::<[u64; 2]>::uninit();
        let (t, l) = (text.as_mut_ptr() as *mut u8, label.as_mut_ptr() as *mut u8);
        names::copy_substring(blk, 14338, 128, t);
        names::format_string((l as u64), g!(-31184) + 17448, rd8(rec + 12) as u64);
        (names::find_text(t as u64, l as u64) != 0) as u32
    }
}

/// 0x3d504: `(a)`: a graphics component (type 10, kind 80) in a new board record of the node in bits 39:32 of `a`
/// (the byte in bits 31:24 is its number), appended to the node's list. A missing record or entry prints a line.
#[inline(never)]
#[unsafe(export_name = "rb_fn_3d504")]
#[unsafe(link_section = ".text.fn_3d504")]
pub unsafe extern "C" fn build_graphics_component(a: u64) -> u64 {
    unsafe {
        let node8 = (a >> 32) & 0xff;
        let node = sx16(node8 as u16);
        let rec = names::new_board_record(node);
        if rec == 0 {
            names::console_printf(g!(-31200) + 23224);
            return 0;
        }
        wr8(rec + 5, 80);
        let num = (a >> 24) & 0xff;
        let b = names::crossbow_widget_to_slot(names::crossbow_number_of_node(node), num);
        wr8(rec + 10, b as u8);
        let e = names::add_board_entry(node, rec);
        if e == 0 {
            names::console_printf(g!(-31200) + 23280, node);
            return 0;
        }
        wr64(e + 80, 0);
        wr64(e + 72, 0);
        wr32(e + 68, 0);
        wr32(e + 92, 0);
        wr32(e + 56, 0);
        wr32(e + 60, 0);
        wr32(e + 28, sll(node, 4) as u32);
        wr8(e + 24, 0);
        wr64(e + 16, !0);
        wr8(e + 2, 21);
        wr8(e, 10);
        wr16(e + 34, node8 as u16);
        wr8(e + 32, num as u8);
        wr32(e + 64, 0x0c0d_e000);
        names::append_to_list(node, rec) as u64
    }
}

/// 0x3d628: `(a)`: as 0x3d504 for an XTHD component (type 31, record kind 105), which has no extra words.
#[inline(never)]
#[unsafe(export_name = "rb_fn_3d628")]
#[unsafe(link_section = ".text.fn_3d628")]
pub unsafe extern "C" fn build_xthd_component(a: u64) -> u64 {
    unsafe {
        let node8 = (a >> 32) & 0xff;
        let node = sx16(node8 as u16);
        let rec = names::new_board_record(node);
        if rec == 0 {
            names::console_printf(g!(-31200) + 23336);
            return 0;
        }
        wr8(rec + 5, 105);
        let num = (a >> 24) & 0xff;
        let b = names::crossbow_widget_to_slot(names::crossbow_number_of_node(node), num);
        wr8(rec + 10, b as u8);
        let e = names::add_board_entry(node, rec);
        if e == 0 {
            names::console_printf(g!(-31200) + 23384, node);
            return 0;
        }
        wr32(e + 28, sll(node, 4) as u32);
        wr8(e + 24, 0);
        wr64(e + 16, !0);
        wr8(e + 2, 21);
        wr8(e, 31);
        wr16(e + 34, node8 as u16);
        wr8(e + 32, num as u8);
        names::append_to_list(node, rec) as u64
    }
}

/// 0x3d728: `(reg, rec, kind, verbose)`: reads the NIC text at `reg + 88`; a bad status prints it, an empty text stops.
/// Stores its first field as a number at +24 of `rec`, its second as the name at +153 and the whole text in a heap
/// block of the entry of `kind`. Overflow: 20 bytes over SGI's size.
#[inline(never)]
#[unsafe(export_name = "rb_fn_3d728")]
#[unsafe(link_section = ".text.ovf.fn_3d728")]
pub unsafe extern "C" fn read_gsn_nic(reg: u64, rec: u64, kind: u64, verbose: u64) {
    unsafe {
        let mut text = MaybeUninit::<[u64; 128]>::uninit();
        let mut num = MaybeUninit::<[u64; 2]>::uninit();
        let mut name = MaybeUninit::<[u64; 4]>::uninit();
        let (t, n, m) = (text.as_mut_ptr() as *mut u8, num.as_mut_ptr() as *mut u8, name.as_mut_ptr() as *mut u8);
        wr8(t as u64, 0);
        let st = names::read_nic_text(reg + 88, t);
        if st != 1 {
            names::console_printf(g!(-31184) + 20600, st, st, t as u64);
            return;
        }
        if rd8(t as u64) == 0 {
            return;
        }
        if verbose & 1 != 0 {
            names::console_printf(g!(-31184) + 20656, (reg >> 24) & 0xff, t as u64);
        }
        names::find_keyed_field((t as u64), g!(-31184) + 19672, n);
        let v = names::strtoul((n as u64), 0, 16);
        wr64(rec + 24, v);
        names::find_keyed_field((t as u64), g!(-31184) + 20328, m);
        names::copy_string_by_words(rec + 153, (m as u64), 31);
        let e = names::next_board_entry(rec, 0, kind & 0xff);
        if e == 0 {
            return;
        }
        let len = names::string_length((t as u64));
        let h = names::node_alloc_checked(sx16(rd16(rec + 32)), sll(len, 0));
        wr32(e + 56, h as u32);
        if h == 0 {
            return;
        }
        let dst = low40(h.wrapping_add(sx16(rd16(rec + 32)) << 32)) | NODE_RAM;
        names::copy_string_by_words(dst, (t as u64), 1024);
    }
}

/// 0x3da00: `(a)`: sets the low nibble of the word at `a` + 36 to the widget number (bits 27:24) of the address `a`.
#[inline(never)]
#[unsafe(export_name = "rb_fn_3da00")]
#[unsafe(link_section = ".text.fn_3da00")]
pub unsafe extern "C" fn set_widget_nibble(a: u64) {
    unsafe {
        let w = rd32(a + 36) & !0xf;
        wr32(a + 36, w | ((a >> 24) & 0xf) as u32);
    }
}



/// The board number a new record gets: the slot id, its low nibble with 0x20, or the widget's crossbow slot, by the words
/// at `machine` and `option` (SGI's code reads them by constant or through its pointer table).
#[inline(always)]
unsafe fn new_record_board_number(node: u64, x: u64, machine: u64, option: u64) -> u8 {
    unsafe {
        if rd32(machine) != 0 && names::widget_is_plain_if_enabled(node) == 0 {
            names::node_slot_id(node) as u8
        } else if rd32(option) & 1 != 0 {
            ((names::node_slot_id(node) & 0xf) | 0x20) as u8
        } else {
            names::crossbow_widget_to_slot(names::crossbow_number_of_node(node), (x >> 24) & 0xff) as u8
        }
    }
}

/// Hides `x` from the optimiser so the loop bound stays a compare, as SGI's code has it.
#[inline(always)]
fn opaque(x: u64) -> u64 {
    let r: u64;
    unsafe { asm!("/* {0} */", inout(reg) x => r, options(pure, nomem, nostack)) };
    r
}

/// A new board record of `kind` for the node of `x` with its board number; none made prints `msg` and gives 0.
#[inline(always)]
unsafe fn new_record_of_kind(x: u64, kind: u8, msg: u64) -> u64 {
    unsafe {
        let node = (x >> 32) & 0xff;
        let rec = names::new_board_record(node);
        if rec == 0 {
            names::console_printf(msg);
            return 0;
        }
        wr8(rec + 5, kind);
        wr8(rec + 10, new_record_board_number(node, x, MACHINE_WORD, OPTION_FLAGS));
        names::append_to_list(node, rec) as u64
    }
}

/// 0x3d880: `(x, kind)`: a GSN component in a new board record (kind 131, or 132 when `kind` is 0x1d) of the node of the widget
/// at `x`. A missing record or entry prints a line.
#[inline(never)]
#[unsafe(export_name = "rb_fn_3d880")]
#[unsafe(link_section = ".text.fn_3d880")]
pub unsafe extern "C" fn build_gsn_component(x: u64, kind: u64) -> u64 {
    unsafe {
        let node = (x >> 32) & 0xff;
        let rec = names::new_board_record(node);
        if rec == 0 {
            names::console_printf(g!(-31200) + 23032);
            return 0;
        }
        wr8(rec + 5, if kind == 0x1d { 131 } else { 132 });
        wr8(rec + 10, new_record_board_number(node, x, g!(-30880), g!(-30688)));
        let e = names::add_board_entry(node, rec);
        if e == 0 {
            names::console_printf(g!(-31200) + 23080, node);
            return 0;
        }
        wr64(e + 16, !0);
        wr8(e + 2, 1);
        wr8(e, kind as u8);
        wr8(e + 24, rd8(rec + 10));
        let id = rd32(x + 4);
        wr16(e + 34, node as u16);
        wr8(e + 32, (x >> 24) as u8);
        wr32(e + 28, !0);
        wr8(e + 3, ((id as i32 >> 28) & 0xf) as u8);
        names::append_to_list(node, rec) as u64
    }
}

/// 0x3db94: `(x)`: a TPU component (type 28) in a new board record of kind 130 for the widget at `x`, as 0x3d880 does for a GSN.
#[inline(never)]
#[unsafe(export_name = "rb_fn_3db94")]
#[unsafe(link_section = ".text.fn_3db94")]
pub unsafe extern "C" fn build_tpu_record(x: u64) -> u64 {
    unsafe {
        let node8 = (x >> 32) & 0xff;
        let node = sx16(node8 as u16);
        let rec = names::new_board_record(node);
        if rec == 0 {
            names::console_printf(g!(-31200) + 22936);
            return 0;
        }
        wr8(rec + 5, 130);
        wr8(rec + 10, new_record_board_number(node, x, MACHINE_WORD, OPTION_FLAGS));
        let e = names::add_board_entry(node, rec);
        if e == 0 {
            names::console_printf(g!(-31200) + 22984, node);
            return 0;
        }
        wr64(e + 16, !0);
        wr8(e + 2, 1);
        wr8(e, 28);
        wr8(e + 24, rd8(rec + 10));
        let id = rd32(x + 4);
        wr16(e + 34, node8 as u16);
        wr8(e + 32, (x >> 24) as u8);
        wr32(e + 28, !0);
        wr8(e + 3, ((id as i32 >> 28) & 0xf) as u8);
        names::append_to_list(node, rec) as u64
    }
}

/// 0x41990: `(reg, out)`: reads the NIC text of the widget register `reg` into `out` through 0x3a980 over SGI's access table at
/// flash 0x5bc8, and gives its status. The frame keeps SGI's 16 bytes so 0x3a980 runs at the same stack depth.
#[inline(never)]
#[unsafe(export_name = "rb_fn_41990")]
#[unsafe(link_section = ".text.fn_41990")]
pub unsafe extern "C" fn read_nic_text(reg: u64, out: u64) -> u64 {
    unsafe {
        frame!(f, 1);
        names::read_board_identity(crate::code_at!(0x5bc8, names::nic_transfer) as u64, reg, out)
    }
}

/// 0x3da24: `(dst, src, n)`: copies up to `n` bytes of the string at `src` to `dst`, each read through its aligned word,
/// and stops after the terminating zero. Gives `dst`.
#[inline(never)]
#[unsafe(export_name = "rb_fn_3da24")]
#[unsafe(link_section = ".text.fn_3da24")]
pub unsafe extern "C" fn copy_string_by_words(dst: u64, src: u64, n: u64) -> u64 {
    unsafe {
        if n != 0 {
            let end = opaque(src + n);
            let (mut s, mut d) = (src, dst);
            loop {
                let b = (rd32(s & !3) << ((s & 3) << 3)) >> 24;
                s += 1;
                wr8(d, b as u8);
                if b == 0 {
                    break;
                }
                d += 1;
                if s == end {
                    break;
                }
            }
        }
        dst
    }
}

/// 0x41094: `(x, kind)`: a new board record of `kind` for the node of `x`, as 0x41410 makes one of kind 33.
#[inline(never)]
#[unsafe(export_name = "rb_fn_41094")]
#[unsafe(link_section = ".text.fn_41094")]
pub unsafe extern "C" fn new_generic_board_record(x: u64, kind: u64) -> u64 {
    unsafe { new_record_of_kind(x, kind as u8, POOL_B_w + 23432) }
}

/// 0x411c0: `(x)`: a new board record of kind 35 (the multi-Ethernet board) for the node of `x`.
#[inline(never)]
#[unsafe(export_name = "rb_fn_411c0")]
#[unsafe(link_section = ".text.fn_411c0")]
pub unsafe extern "C" fn new_multi_ethernet_board_record(x: u64) -> u64 {
    unsafe { new_record_of_kind(x, 35, POOL_B_w + 23592) }
}

/// 0x412e8: `(x)`: a new board record of kind 34 (the four-channel SCSI board) for the node of `x`.
#[inline(never)]
#[unsafe(export_name = "rb_fn_412e8")]
#[unsafe(link_section = ".text.fn_412e8")]
pub unsafe extern "C" fn new_four_channel_scsi_board_record(x: u64) -> u64 {
    unsafe { new_record_of_kind(x, 34, POOL_B_w + 22880) }
}

/// 0x419cc: `(xb, w)`: the slot number of widget `w` (8 to 15) on crossbow `xb`, from one of four flash tables; 0xf0 when `w` is out
/// of range or `xb` has no table (a nonzero `xb` on a 0x5x slot id also prints a line).
#[inline(never)]
#[unsafe(export_name = "rb_fn_419cc")]
#[unsafe(link_section = ".text.fn_419cc")]
pub unsafe extern "C" fn crossbow_widget_to_slot(xb: u64, w: u64) -> u64 {
    unsafe {
        if (w as i64) < 8 || (w as i64) >= 16 {
            return 0xf0;
        }
        let part = names::local_slot_id() & 0xf0;
        let table = if part == 0x50 {
            if xb != 0 {
                names::console_printf(POOL_B_w + 27792, xb);
                return 0xf0;
            }
            0
        } else if rd32(MACHINE_WORD) != 0 {
            0x60
        } else if xb == 0 {
            0x20
        } else if xb == 1 {
            0x40
        } else {
            return 0xf0;
        };
        rd32(FL + 0xd1db0 + table + (w << 2)) as u8 as u64
    }
}

/// 0x41b68: `(nasid)`: 0x2702c of the node's slot id, the crossbow number 0x419cc takes.
#[inline(never)]
#[unsafe(export_name = "rb_fn_41b68")]
#[unsafe(link_section = ".text.fn_41b68")]
pub unsafe extern "C" fn crossbow_number_of_node(nasid: u64) -> u64 {
    unsafe { names::even_unless_5x(names::node_slot_id(nasid)) }
}

/// 0x41df4: `(text, dst)`: ten bytes at `dst` from `text` indexes 5, 4, 6, 3, 7, 2, 8, 1, 9, 0, each plus 110.
#[inline(never)]
#[unsafe(export_name = "rb_fn_41df4")]
#[unsafe(link_section = ".text.fn_41df4")]
pub unsafe extern "C" fn encode_serial_text(text: u64, dst: u64) {
    unsafe {
        let mut i = 0u64;
        while i != 10 {
            let k = (i >> 1) as i64;
            let at = if i & 1 != 0 { -k - 1 } else { k };
            wr8(dst + i, rd8((text as i64 + at) as u64 + 5).wrapping_add(110));
            i += 1;
        }
    }
}

/// 0x42024: `(base, rec)`: a crossbow entry (type 4) in the board record `rec`: byte 3 is the id nibble of the node's Hub window,
/// +184 the answer of 0x43e00 on `base`, and +48 the offset of a 184-byte heap block. A failure prints a line.
#[inline(never)]
#[unsafe(export_name = "rb_fn_42024")]
#[unsafe(link_section = ".text.fn_42024")]
pub unsafe extern "C" fn add_crossbow_entry(base: u64, rec: u64) {
    unsafe {
        let node = sx16(rd16(rec + 32));
        let e = names::add_board_entry(node, rec);
        if e == 0 {
            names::console_printf(POOL_B_w + 22736, node);
            return;
        }
        let id = rd32((node << 32).wrapping_add(0x9200_0000_0000_0000) + 4);
        wr32(e + 28, 0);
        wr8(e, 4);
        wr64(e + 16, !0);
        wr8(e + 3, (id >> 28) as u8);
        wr32(e + 184, names::find_master_link(base) as u32);
        let h = names::heap_alloc(node, 2, 184) as u32;
        wr32(e + 48, h);
        if h as i32 == -1 {
            names::console_printf(POOL_B_w + 22784, node);
        }
    }
}

/// 0x423d8: `(reg, verbose)`: a TPU component's board record (0x3db94) with the NIC text at `reg` + 92: its first field as a number
/// at +24, its second as the name at +153 and the whole text in a heap block of the entry of kind 28. Gives the record.
#[inline(never)]
#[unsafe(export_name = "rb_fn_423d8")]
#[unsafe(link_section = ".text.fn_423d8")]
pub unsafe extern "C" fn build_tpu_component(reg: u64, verbose: u64) -> u64 {
    unsafe {
        let mut text = MaybeUninit::<[u64; 128]>::uninit();
        let mut num = MaybeUninit::<[u64; 4]>::uninit();
        let mut name = MaybeUninit::<[u64; 4]>::uninit();
        let (t, n, m) = (text.as_mut_ptr() as *mut u8, num.as_mut_ptr() as *mut u8, name.as_mut_ptr() as *mut u8);
        names::set_low_nibble_from_address(reg);
        let rec = names::build_tpu_record(reg);
        if rec == 0 {
            return 0;
        }
        wr8(t as u64, 0);
        let st = names::read_nic_text(reg + 92, t);
        if st != 1 {
            names::console_printf(POOL_A + 20336, st, st, t as u64);
        }
        if rd8(t as u64) == 0 {
            return rec;
        }
        if verbose & 1 != 0 {
            names::console_printf(POOL_A + 20384, (reg >> 24) & 0xff, t as u64);
        }
        names::find_keyed_field((t as u64), POOL_A + 19672, n);
        let v = names::strtoul((n as u64), 0, 16);
        wr64(rec + 24, v);
        names::find_keyed_field((t as u64), POOL_A + 20328, m);
        names::copy_string_by_words(rec + 153, (m as u64), 31);
        let e = names::next_board_entry(rec, 0, 28);
        if e == 0 {
            return rec;
        }
        let len = names::string_length((t as u64));
        let node = sx16(rd16(rec + 32));
        let h = names::node_alloc_checked(node, sll(len, 0));
        wr32(e + 56, h as u32);
        if h == 0 {
            return rec;
        }
        names::copy_string_by_words(low40(h.wrapping_add(sx16(rd16(rec + 32)) << 32)) | NODE_RAM, (t as u64), 1024);
        rec
    }
}

/// 0x42588: `(base, n)`: bit 1 of the word at +284 of port block `n & 7` (64 bytes each) of `base`. Overflow: 4 bytes over SGI's size.
#[inline(never)]
#[unsafe(export_name = "rb_fn_42588")]
#[unsafe(link_section = ".text.ovf.fn_42588")]
pub unsafe extern "C" fn port_bit1(base: u64, n: u64) -> u64 {
    unsafe { (rd32(base + ((n & 7) << 6) + 284) & 2) as u64 }
}

/// 0x42744: `(base, n)`: reads the word at +300 of port block `n & 7` (64 bytes each) of `base` and gives nothing (SGI's code leaves it in `$at`). Overflow: 4 bytes over SGI's size.
#[inline(never)]
#[unsafe(export_name = "rb_fn_42744")]
#[unsafe(link_section = ".text.ovf.fn_42744")]
pub unsafe extern "C" fn read_port_word(base: u64, n: u64) {
    unsafe { rd32(base + ((n & 7) << 6) + 300); }
}

/// 0x437e0: `(base, n)`: bit 0 of the word at +284 of port block `n & 7` (64 bytes each) of `base`. Overflow: 4 bytes over SGI's size.
#[inline(never)]
#[unsafe(export_name = "rb_fn_437e0")]
#[unsafe(link_section = ".text.ovf.fn_437e0")]
pub unsafe extern "C" fn port_bit0(base: u64, n: u64) -> u64 {
    unsafe { (rd32(base + ((n & 7) << 6) + 284) & 1) as u64 }
}



/// 0x4211c: `(reg, kind, flags)`: a GSN board's component and its NIC read (0x3d728) under the turn lock the two GSN boards share
/// (flags at +2592 for kind 0xc104 and +2600 for the other, turn at +2608). Waits up to 100 s, drops its flag even when it
/// gave up, and gives the component.
#[inline(never)]
#[unsafe(export_name = "rb_fn_4211c")]
#[unsafe(link_section = ".text.fn_4211c")]
pub unsafe extern "C" fn build_gsn_board_locked(reg: u64, kind: u64, flags: u64) -> u64 {
    unsafe {
        frame!(f, 3);
        names::set_widget_nibble(reg);
        let sub = if kind == 0xc104 { 29 } else { 30 };
        let rec = names::build_gsn_component(reg, sub);
        if rec == 0 {
            return 0;
        }
        let (flag_a, flag_b, turn) = (reg + 2592, reg + 2600, reg + 2608);
        let a = kind == 0xc104;
        if a {
            wr32(flag_a, 1);
            wr32(turn, 1);
        } else {
            wr32(flag_b, 1);
            wr32(turn, 0);
        }
        names::spin_delay(100000);
        let verbose = flags & 1;
        let mut left: i64 = 99;
        let mut tries = 0i32;
        loop {
            let busy = if a { rd32(flag_b) != 0 && rd32(turn) != 0 } else { rd32(flag_a) != 0 && rd32(turn) == 0 };
            if !busy {
                break;
            }
            names::spin_delay(1_000_000);
            if verbose != 0 {
                names::console_printf(POOL_A + 0x4fb8, left);
            }
            tries += 1;
            left -= 1;
            if tries == 100 {
                left = 99 - tries as i64;
                break;
            }
        }
        if left <= 0 {
            names::console_printf(POOL_A + 0x5010);
        } else {
            if verbose != 0 {
                names::console_printf(POOL_A + if a { 0x4fd8 } else { 0x5040 });
            }
            names::read_gsn_nic(reg, rec, sub, flags);
        }
        wr32(if a { flag_a } else { flag_b }, 0);
        rec
    }
}



/// 0x425a0: `(base)`: for each port 8 to 15 of the crossbow at `base` with a widget (bit 5 of +316) but no live link (bit 31 of
/// +276 clear), warns and files a type 32 board record with the node's slot number. Stops with a line when no record can be made.
#[inline(never)]
#[unsafe(export_name = "rb_fn_425a0")]
#[unsafe(link_section = ".text.fn_425a0")]
pub unsafe extern "C" fn record_dead_link_widgets(base: u64) {
    unsafe {
        let node = (base >> 32) & 0xff;
        for n in 8..16u64 {
            let p = base + ((n & 7) << 6);
            if rd32(p + 316) & 0x20 == 0 || (rd32(p + 276) as i32) < 0 {
                continue;
            }
            names::console_printf(POOL_A + 20840, base, n);
            let rec = names::new_board_record(node);
            if rec == 0 {
                names::console_printf(POOL_A + 20912);
                return;
            }
            wr8(rec + 5, 32);
            wr8(rec + 9, (rd8(rec + 9) | 2) & !1);
            if rd32(MACHINE_WORD) != 0 {
                wr8(rec + 10, names::node_slot_id(node) as u8);
            } else {
                wr8(rec + 10, names::crossbow_widget_to_slot(names::crossbow_number_of_node(node), n) as u8);
            }
            names::append_to_list(node, rec);
        }
    }
}

/// 0x42758: `(x, v)`: stores `v` in entry 0 of the Hub table of node `x >> 32` (0x3a1e8), then reads the doubleword at +0x21600000
/// of its Hub window with the fault catcher armed. Gives bits 16:8, or -1 after a fault.
#[inline(never)]
#[unsafe(export_name = "rb_fn_42758")]
#[unsafe(link_section = ".text.fn_42758")]
pub unsafe extern "C" fn read_peer_hub_nasid(x: u64, v: u64) -> u64 {
    unsafe {
        let mut jmp = MaybeUninit::<[u64; 15]>::uninit();
        let b = jmp.as_mut_ptr() as u64;
        let node = (x >> 32) & 0xff;
        names::write_hub_table_word(node, v, 0);
        let reg = (node << 32).wrapping_add(0x9200_0000_2160_0000);
        names::debug_printf(POOL_A + 21976, node, reg);
        if names::set_handler(b, b + 104) != 0 {
            names::set_handler_plain(rd64(b + 104));
            return !0;
        }
        let w = rd64(reg);
        names::set_handler_plain(rd64(b + 104));
        (w >> 8) & 0x1ff
    }
}

/// 0x42810: `(rec, port, kind, v)`: fills port `port`'s 8-byte slot in the crossbow entry of `rec`: a halfword, a flag byte (5; 6 for
/// kind 0xc101) and the word `v`. Kind 0xc101 takes the word from the node's type 17 list entry and the halfword from `v` >> 32.
/// Overflow: 4 bytes over SGI's size.
#[inline(never)]
#[unsafe(export_name = "rb_fn_42810")]
#[unsafe(link_section = ".text.ovf.fn_42810")]
pub unsafe extern "C" fn set_crossbow_port_peer(rec: u64, port: u64, kind: u64, v: u64) {
    unsafe {
        let word = if kind == 0xc101 {
            let nasid = (rec >> 32) & 0xff;
            let page = NODE_RAM_w + (nasid << 32);
            let root = page | (rd64((page | 0x2000) + 72) & MASK40);
            let off = rd32(root + 20) as i32 as i64 as u64;
            names::find_in_list(if off == 0 { 0 } else { node_ram(nasid, off) }, 17)
        } else {
            v
        };
        let e = names::next_board_entry(rec, 0, 4);
        let at = e + (port << 3);
        wr32(at - 4, word as u32);
        if kind == 0xc101 {
            wr16(at - 8, ((v >> 32) & 0xff) as u16);
            wr8(at - 6, 2);
            wr8(at - 6, 6);
        } else {
            wr16(at - 8, 0);
            wr8(at - 6, 1);
            wr8(at - 6, 5);
        }
    }
}

/// The widget word at +36 the graphics builders set: bits 11:4 and 31:16 kept, the widget number in bits 3:0, and 0x3000.
#[inline(always)]
unsafe fn set_gfx_widget_word(reg: u64) {
    unsafe { wr32(reg + 36, (rd32(reg + 36) & 0xffff_0ff0) | ((reg >> 24) & 0xf) as u32 | 0x3000) }
}

/// 0x4291c: `(reg, sub)`: a graphics component (0x3d504) for widget `reg` of subsystem id `sub`, with a type letter and name by id
/// (kona 'Q' when bits 2:0 of +100 are clear, mgras 'S', odsy 'T', else unknown 'P' with a warning) and its NIC text in a heap
/// block of the type 10 entry. Gives the record or 0.
#[inline(never)]
#[unsafe(export_name = "rb_fn_4291c")]
#[unsafe(link_section = ".text.fn_4291c")]
pub unsafe extern "C" fn build_graphics_board(reg: u64, sub: u64) -> u64 {
    unsafe {
        let mut text = MaybeUninit::<[u64; 130]>::uninit();
        let t = text.as_mut_ptr() as *mut u8;
        set_gfx_widget_word(reg);
        let (code, name, src) = match sub {
            0xc102 => {
                if rd32(reg + 100) & 7 != 0 {
                    return 0;
                }
                (81u8, POOL_A + 20184, reg + 152)
            }
            0xc003 => (83, POOL_A + 20192, reg + 0x11098),
            0xc013 => (84, POOL_A + 20200, reg + 0x10d8),
            _ => (80, POOL_A + 20208, 0),
        };
        wr8(t as u64, 0);
        if src != 0 {
            names::read_nic_text(src, t);
        }
        let rec = names::build_graphics_component(reg);
        if rec == 0 {
            return 0;
        }
        names::copy_cstr(rec + 153, name);
        wr8(rec + 5, code);
        let e = names::next_board_entry(rec, 0, 10);
        if e != 0 {
            let len = names::string_length((t as u64));
            let h = names::node_alloc_checked(sx16(rd16(rec + 32)), sll(len, 0));
            wr32(e + 92, h as u32);
            if h != 0 {
                names::copy_cstr(low40(h.wrapping_add(sx16(rd16(rec + 32)) << 32)) | NODE_RAM_w, t as u64);
            }
        }
        if code == 80 {
            names::console_printf(POOL_A + 20224, sub, sx16(rd16(rec + 14)), rd8(rec + 10) as u64);
        }
        rec
    }
}

/// 0x42b64: `(reg, sub)`: by bits 2:0 of the word at +100, 0 goes to 0x4291c, 1 builds an XTHD component (0x3d628) with serial
/// number and name from its NIC text, which also fills the type 31 entry's heap block; any other prints a line and gives 0.
#[inline(never)]
#[unsafe(export_name = "rb_fn_42b64")]
#[unsafe(link_section = ".text.fn_42b64")]
pub unsafe extern "C" fn build_gfx_widget(reg: u64, sub: u64) -> u64 {
    unsafe {
        let mut text = MaybeUninit::<[u64; 130]>::uninit();
        let mut num = MaybeUninit::<[u64; 4]>::uninit();
        let (t, n) = (text.as_mut_ptr() as *mut u8, num.as_mut_ptr() as *mut u8);
        set_gfx_widget_word(reg);
        let v = rd32(reg + 100) & 7;
        if v == 0 {
            return names::build_graphics_board(reg, sub);
        }
        if v != 1 {
            names::console_printf(POOL_A + 20280);
            return 0;
        }
        wr8(t as u64, 0);
        if opaque(reg + 152) != 0 {
            names::read_nic_text(reg + 152, t);
        }
        let rec = names::build_xthd_component(reg);
        if rec == 0 {
            return 0;
        }
        if rd8(t as u64) != 0 {
            names::find_keyed_field((t as u64), POOL_A + 19672, n);
            let ser = names::strtoul((n as u64), 0, 16);
            wr64(rec + 24, ser);
            names::find_keyed_field((t as u64), POOL_A + 20328, n);
            names::copy_string_by_words(rec + 153, (n as u64), 31);
            wr8(rec + 5, 105);
        }
        let e = names::next_board_entry(rec, 0, 31);
        if e == 0 {
            return rec;
        }
        let len = names::string_length((t as u64));
        let h = names::node_alloc_checked(sx16(rd16(rec + 32)), sll(len, 0));
        wr32(e + 56, h as u32);
        if h != 0 {
            names::copy_cstr(low40(h.wrapping_add(sx16(rd16(rec + 32)) << 32)) | NODE_RAM_w, t as u64);
        }
        rec
    }
}

/// 0x437f8: `(base, start)`: the first port from `start` (at least 8) up to 15 for which 0x44bbc of `base` is nonzero, else -1.
/// Overflow: 4 bytes over SGI's size.
#[inline(never)]
#[unsafe(export_name = "rb_fn_437f8")]
#[unsafe(link_section = ".text.ovf.fn_437f8")]
pub unsafe extern "C" fn find_port_from(base: u64, start: u64) -> u64 {
    unsafe {
        let mut n = (start as i64).max(8);
        while (opaque(n as u64) as i64) < 16 {
            if names::xbow_port_usable(base, n as u64) != 0 {
                return n as u64;
            }
            n += 1;
        }
        !0
    }
}

/// 0x43e00: `(base)`: the first port 8 to 15 of `base` (64 bytes each) whose word at +284 has bit 2 set, after printing it, else 0.
#[inline(never)]
#[unsafe(export_name = "rb_fn_43e00")]
#[unsafe(link_section = ".text.fn_43e00")]
pub unsafe extern "C" fn find_master_link(base: u64) -> u64 {
    unsafe {
        for n in 8..16u64 {
            if rd32(base + ((n & 7) << 6) + 284) & 4 != 0 {
                names::debug_printf(POOL_A + 21128, n);
                return n;
            }
        }
        0
    }
}



/// 0x54924: `(code, out)`: writes a slot code's label to `out`: "MotherBoard" when this is an Origin 200 and the code is 1 or 2,
/// else the class name (0x6d70) and the low nibble through a format.
#[inline(never)]
#[unsafe(export_name = "rb_fn_54924")]
#[unsafe(link_section = ".text.fn_54924")]
pub unsafe extern "C" fn format_board_label(code: u64, out: u64) {
    unsafe {
        let n = code & 0xf;
        if rd32(got::<-30880>()) != 0 && code & 0xf0 == 0 && (n == 1 || n == 2) {
            names::copy_cstr(out, got::<-31104>() + 31736);
        } else {
            let class = names::class_entry(code);
            names::format_string(out, got::<-31088>() + 27880, class, n);
        }
    }
}

/// 0x50a28: `(nasid)`: sets the halfword at +4 of the type 2 entry of the node's type 17 board to 0x9b, or 0 when bits 13:12 of
/// its flash header word at +296 are 2 or 3.
#[inline(never)]
#[unsafe(export_name = "rb_fn_50a28")]
#[unsafe(link_section = ".text.fn_50a28")]
pub unsafe extern "C" fn set_hub_entry_halfword(nasid: u64) {
    unsafe {
        let hi = nasid << 32;
        let page = NODE_RAM_w.wrapping_add(hi);
        let root = page | (rd64((page | 0x2000) + 72) & MASK40);
        let mode = (rd64(got::<-30888>().wrapping_add(hi) + 296) >> 12) & 3;
        let off = rd32(root + 20) as i32 as i64 as u64;
        let list = if off != 0 { NODE_RAM_w | (off.wrapping_add(hi) & MASK40) } else { 0 };
        let e = names::first_entry(names::find_in_list(list, 0x11), 2);
        wr16(e + 4, if mode < 2 { 0x9b } else { 0 });
    }
}



/// The Hub I/O window's address for widget `port` of node `nasid`.
#[inline(always)]
fn widget_window(nasid: u64, port: u64) -> u64 {
    0x9200_0000_0000_0000 + (nasid << 32) + (port << 24)
}

/// 0x42d2c: `(base, flags, node, part)`: files the ports of the crossbow at `base` in the node's midplane board and builds a component
/// per widget. Off the master link it files only the peer entry. Gives the board, or 0 for a `part` that is not 0, 0xd000 or 0xd100.
#[inline(never)]
#[unsafe(export_name = "rb_fn_42d2c")]
#[unsafe(link_section = ".text.fn_42d2c")]
pub unsafe extern "C" fn build_crossbow_components(base: u64, flags: u64, node: u64, part: u64) -> u64 {
    unsafe {
        let nasid = (base >> 32) & 0xff;
        let iface = names::interface_nibble(nasid);
        let rec_kind = match part {
            0 => 0x41,
            0xd000 | 0xd100 => 0x42,
            _ => {
                names::console_printf(POOL_A + 18880, part);
                return 0;
            }
        };
        let board = names::midplane_board(base, node);
        let is_master = iface == names::find_master_link(base);
        if is_master {
            names::record_dead_link_widgets(base);
        } else {
            names::set_crossbow_port_peer(board, iface, 0xc101, 0);
            wr8(board + 9, rd8(board + 9) | 4);
            if nasid != names::node_number_5ac1c() {
                let master = names::find_master_link(base);
                let peer = names::read_peer_hub_nasid(base, master) as i16;
                if peer == -1 {
                    return 0;
                }
                let list = node_board_list(peer as u64);
                let other = names::find_in_list(list, rec_kind);
                if other == 0 {
                    return 0;
                }
                names::set_crossbow_port_peer(other, iface, 0xc101, node);
            }
        }
        let mut port = names::find_port_from(base, 0);
        while port >= 0 {
            let p = port as u64;
            let mut id = 0;
            let mut kind = 0xc101;
            if names::port_bit0(base, p) == 0 {
                id = names::read_widget_id_flag1(nasid, p);
                if id == !0 {
                    names::read_port_word(base, p);
                    port = names::find_port_from(base, ((p + (1 as i64 as u64)) as i64));
                    continue;
                }
                kind = (id >> 12) & 0xffff;
            }
            if is_master {
                let mut comp = 0;
                if kind != 0xc101 {
                    comp = names::build_widget_component(widget_window(nasid, p), kind, flags, id);
                } else if iface != p && names::port_bit1(base, p) == 0 {
                    names::console_printf(POOL_A + 18920, p);
                    port = names::find_port_from(base, ((p + (1 as i64 as u64)) as i64));
                    continue;
                }
                names::set_crossbow_port_peer(board, p, kind, comp);
                if comp != 0 {
                    wr64(comp + 136, board);
                }
            } else if kind == 0xc003 {
                names::ii_wcr_set_field(nasid, 3);
            }
            port = names::find_port_from(base, ((p + (1 as i64 as u64)) as i64));
        }
        board
    }
}

/// The node's board list head: the pointer at +20 of its table root, as a RAM address, or 0 when it has none.
#[inline(always)]
unsafe fn node_board_list(nasid: u64) -> u64 {
    unsafe {
        let page = NODE_RAM_w.wrapping_add(nasid << 32);
        let root = page | (rd64((page | 0x2000) + 72) & MASK40);
        let off = rd32(root + 20) as i32 as i64 as u64;
        if off == 0 { 0 } else { node_ram(nasid, off) }
    }
}

/// 0x43078: `(reg, kind, flags, id)`: the component for the widget at `reg` by part number `kind` (Bridge family, graphics, GSN, TPU);
/// another part prints `id` when bit 0 of `flags` is set. Gives the component or 0. SGI's bytes are 0x42d2c's out-of-line half.
#[inline(never)]
#[unsafe(export_name = "rb_fn_43078")]
#[unsafe(link_section = ".text.fn_43078")]
pub unsafe extern "C" fn build_widget_component(reg: u64, kind: u64, flags: u64, id: u64) -> u64 {
    unsafe {
        match kind {
            0xc002 | 0xd002 | 0xd102 => names::bridge_widget(reg, flags),
            0xc003 => {
                let comp = names::build_graphics_board(reg, kind);
                names::ii_wcr_set_field((reg >> 32) & 0xff, 3);
                comp
            }
            0xc013 => names::build_graphics_board(reg, kind),
            0xc102 => names::build_gfx_widget(reg, kind),
            0xc104 | 0xc105 => names::build_gsn_board_locked(reg, kind, flags),
            0xc202 => names::build_tpu_component(reg, flags),
            _ => {
                if flags & 1 != 0 {
                    names::console_printf(POOL_A + 18840, id);
                }
                0
            }
        }
    }
}

/// 0x3ac70: the record on the chain from `rec` whose doubleword at +24 is `id`, or 0; each next-offset is in the record's own node.
#[inline(never)]
#[unsafe(export_name = "rb_fn_3ac70")]
#[unsafe(link_section = ".text.fn_3ac70")]
pub unsafe extern "C" fn find_board_by_id(rec: u64, id: u64) -> u64 {
    unsafe {
        let mut rec = rec;
        while rec != 0 {
            if rd64(rec + 24) == id {
                return rec;
            }
            let next = rd32(rec) as i32 as i64 as u64;
            rec = if next == 0 {
                0
            } else {
                (next.wrapping_add(((rec >> 32) & 0xff) << 32) & 0xff_ffff_ffff) | 0x9600_0000_0000_0000
            };
        }
        0
    }
}



/// A halfword read sign-extended, as SGI's `lh` does.
#[inline(always)]
unsafe fn rd16s(addr: u64) -> u64 {
    unsafe { core::ptr::read_volatile(addr as *const i16) as i64 as u64 }
}

/// 0x41e5c: `(hay, needle)`: the first address from `hay` where `needle` occurs, or 0.
#[inline(never)]
#[unsafe(export_name = "rb_fn_41e5c")]
#[unsafe(link_section = ".text.ovf.fn_41e5c")]
pub unsafe extern "C" fn find_text(hay: u64, needle: u64) -> u64 {
    unsafe {
        let len = names::string_length(needle) as i32 as i64 as u64;
        let last = hay.wrapping_add(names::string_length(hay)).wrapping_sub(len);
        let mut p = hay;
        if last >= p {
            let end = opaque(last + 1);
            loop {
                if (names::strncmp_words(p, needle, len) as u64) == 0 {
                    return p;
                }
                p += 1;
                if p == end {
                    break;
                }
            }
        }
        0
    }
}

/// 0x46e08: `(base, i, out)`: fills `out` with record `i` of the node's 512-byte record table and the records its link at +0x30 leads to
/// (only record `i` when the word at 0x10000090 is not zero); `out[0]` is set at least.
#[inline(never)]
#[unsafe(export_name = "rb_fn_46e08")]
#[unsafe(link_section = ".text.ovf.fn_46e08")]
pub unsafe extern "C" fn collect_linked_records(base: u64, i: u64, out: *mut i32) {
    unsafe {
        use core::ptr::{read_volatile, write_volatile};
        let mut slot = [base.wrapping_add(i << 9), 0u64];
        let slot = &mut slot as *mut [u64; 2];
        let link_of = |r: u64| rd16s(r + 0x30);
        if rd32(0x9000_0000_1000_0090) == 0 {
            let link = link_of(read_volatile(addr_of_mut!((*slot)[0])));
            if link != u64::MAX {
                if rd8(base.wrapping_add(link << 9) + 0x20) == 1 {
                    write_volatile(out.add(1), link as i32);
                    write_volatile(out, i as i32);
                    return;
                }
                let n = names::list_router_node_links(base, link, 0x30, out as u64);
                write_volatile(addr_of_mut!((*slot)[1]), n as u64);
                if n < 0 {
                    return;
                }
                let link = link_of(read_volatile(addr_of_mut!((*slot)[0])));
                let n = read_volatile(addr_of_mut!((*slot)[1])) as i64;
                if names::router_links_node_on_marked_port(base, base.wrapping_add(link << 9) + 0x20) != 0 {
                    let link = link_of(read_volatile(addr_of_mut!((*slot)[0])));
                    let n = read_volatile(addr_of_mut!((*slot)[1])) as i64;
                    names::list_router_node_links(base, link, 0x4e, out.offset(n as isize) as u64);
                    return;
                }
                let link = link_of(read_volatile(addr_of_mut!((*slot)[0])));
                let next = rd16s(base.wrapping_add(link << 9) + 0x90);
                if next != u64::MAX {
                    names::list_router_node_links(base, next, 0x30, out.offset(n as isize) as u64);
                }
                return;
            }
        }
        *out = i as i32;
    }
}

/// 0x4ecb0: `(base, i, v)`: sets the byte at +0x2c of record `i` and of each record 0x46e08 lists for it to `v`.
#[inline(never)]
#[unsafe(export_name = "rb_fn_4ecb0")]
#[unsafe(link_section = ".text.ovf.fn_4ecb0")]
pub unsafe extern "C" fn set_linked_records_byte(base: u64, i: u64, v: u64) {
    unsafe {
        use core::ptr::{read_volatile, write_volatile};
        let mut list = MaybeUninit::<[i32; 6]>::uninit();
        let list = &mut *list.as_mut_ptr();
        for k in 0..6 {
            write_volatile(&mut list[k], -1);
        }
        names::collect_linked_records(base, i, (list.as_mut_ptr() as u64));
        for k in 0..6 {
            let rec = read_volatile(&list[k]) as i64 as u64;
            if rec != u64::MAX {
                wr8(base.wrapping_add(rec << 9) + 0x2c, v as u8);
            }
        }
    }
}
