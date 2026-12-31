//! Router and network discovery. Work package ai moved here: the routing tables' distribution (flash 0x4d8a8). Spec: docs/research/specs/spec-ip27prom-ai.md. Offsets of every function: subsystems.tsv.

#![allow(dead_code, unused_unsafe)]

use crate::names;
use core::arch::{asm, naked_asm};
use core::mem::MaybeUninit;
use core::ptr::addr_of_mut;
use crate::hw::{rd16, rd32, rd64, rd8, wr16, wr32, wr64, wr8};

/// A constant loaded where it is used, so the compiler holds no callee-saved register for it across a call.
macro_rules! k {
    ($v:expr) => {{
        let r: u64;
        unsafe { asm!("dli {r}, {v}", r = out(reg) r, v = const (($v) as u64 as i64), options(nostack, preserves_flags)) };
        r
    }};
}

/// The pool's address plus an offset, formed where it is used so the compiler keeps no spill slot for it.
macro_rules! at {
    ($base:expr, $off:expr) => {{
        let r: u64;
        unsafe { asm!("daddiu {r}, {b}, {o}", r = out(reg) r, b = in(reg) $base, o = const $off, options(nostack, preserves_flags)) };
        r
    }};
}

/// `ld` from SGI's global-pointer table, which holds the addresses and strings the PROM uses.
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

/// A doubleword of SGI's global-pointer table.
macro_rules! g {
    ($slot:expr) => {{
        let v: u64;
        unsafe { asm!("ld {v}, {s}($gp)", v = out(reg) v, s = const $slot, options(readonly, nostack, preserves_flags)) };
        v
    }};
}

/// A constant loaded where it is used: the compiler would otherwise keep it in a callee-saved register across the calls of a
/// loop, and the routine's frame would come out larger than SGI's.
macro_rules! k_z {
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

/// A value the compiler knows nothing about, so it does not turn shifts on it into masks held across calls.
#[inline(always)]
fn opaque(mut v: u64) -> u64 {
    unsafe { asm!("/* {0} */", inout(reg) v, options(nomem, nostack, preserves_flags)) };
    v
}

#[inline(always)]
unsafe fn lw(a: u64) -> i64 {
    unsafe { rd32(a) as i32 as i64 }
}

#[inline(always)]
unsafe fn lh(a: u64) -> i64 {
    unsafe { rd16(a) as i16 as i64 }
}

/// SGI's code reaches its flash through the mapped window; strings are read in place from there.
const FLASH: u64 = 0xc000_0000_1fc0_0000;

const STR_TIMER_LINK: u64 = STR_POOL_A + 0x7bc0;

const STR_POOL_A: u64 = 0x5dfe8;

const FL: u64 = 0xc000_0000_1fc0_0000;

const POOL_C: u64 = FL + 0x5dfe8;

const NI_LINK: u64 = 0x9200_0000_0160_0100;

const NI_PORT: u64 = 0x9200_0000_0160_0108;

#[derive(Clone, Copy)]
enum Step {
    Top,
    Disc,
    Wait,
    Scan1,
    After,
    Timeout,
    End,
}

type Printer = unsafe extern "C" fn(fmt: u64, ...) -> u64;

const S_IO_C00000: i64 = -30888; // 0x9200_0000_01c0_0000: Hub window base, nasid in bits 39:32

const S_MACHINE_TYPE: i64 = -30880; // 0x9000_0000_1000_0090: non-zero on an Origin 200

const B3: u64 = 0xC000_0000_1FC6_DFE8;

#[inline(always)]
unsafe fn router_body(h: u64) -> Result<u64, i64> {
    unsafe {
        let st = read_reg(h, 0)?;
        if st & 0xF != 1 {
            return Ok(names::console_printf(B3 + 25720));
        }
        names::console_printf(B3 + 25752, (st >> 24) & 0xF);
        names::console_printf(B3 + 25784);
        let mut ret = 0;
        let mut shift = 28u64;
        for port in 1u64..7 {
            let w0 = read_reg(h, (port << 16) | 0x88)?;
            let w1 = read_reg(h, (port << 16) | 0x10)?;
            names::console_printf(
                B3 + 25864,
                port,
                (st & (7u64 << shift)) >> shift,
                (w0 >> 33) & 1,
                (w0 >> 32) & 1,
                (w0 >> 28) & 0xF,
                (w0 >> 24) & 0xF,
                (w0 >> 16) & 0xFF,
                (w0 >> 8) & 0xFF,
                w0 & 0xFF,
                w1 >> 48,
                (w1 >> 32) & 0xFFFF,
                (w1 >> 16) & 0xFFFF,
                w1 & 0xFFFF,
            );
            let r = names::hub_block_write_local(h, 0, (port << 16) | 0x10, 0);
            ret = r as u64;
            if r < 0 {
                return Err(r);
            }
            shift += 3;
        }
        Ok(ret)
    }
}

#[inline(always)]
unsafe fn read_reg(h: u64, reg: u64) -> Result<u64, i64> {
    unsafe {
        let (r, v) = read_code(h, reg);
        if r < 0 { Err(r) } else { Ok(v) }
    }
}

#[inline(always)]
unsafe fn read_code(h: u64, reg: u64) -> (i64, u64) {
    unsafe {
        let mut v = 0u64;
        let r = names::hub_block_read_local(h, 0, reg, &mut v as *mut u64 as u64);
        (r, rd64(&raw mut v as u64))
    }
}



/// 0x1517c: `(args)`: the router port counters. Reads the router's status through 0x53954 (the handle `args` names); a destination that is not a router
/// (low nibble not 1) is refused. Otherwise prints the status nibble and a table of ports 1 to 6: the port's fields from its two registers (0x88 and 0x10 of the port),
/// then clears the second through 0x5390c. A failed access prints the text 0x24008 gives for its code.
#[inline(never)]
#[unsafe(export_name = "rb_fn_1517c")]
#[unsafe(link_section = ".text.fn_1517c")]
pub unsafe extern "C" fn router_ports(h: u64) -> u64 {
    unsafe {
        match router_body(h) {
            Ok(r) => r,
            Err(e) => names::console_printf(B3 + 25688, names::vector_error_text(e as u64)),
        }
    }
}

/// 0x153a0: `(args)`: pops a handle and runs 0x1517c on it.
#[inline(never)]
#[unsafe(export_name = "rb_fn_153a0")]
#[unsafe(link_section = ".text.fn_153a0")]
pub unsafe extern "C" fn router_ports_cmd(args: u64) -> u64 {
    unsafe { names::router_ports(names::pop_word(args)) }
}

/// 0x1c7c4: `(a, p)`: the low byte of 0x2a840(a, 80) minus the low byte of 0x2a840(p, 80), modulo 256, stored at +52 of `p`. Each call reads a counter-like value; the pairing is not settled by this reading.
#[unsafe(naked)]
#[unsafe(export_name = "rb_fn_1c7c4")]
#[unsafe(link_section = ".text.fn_1c7c4")]
pub unsafe extern "C" fn record_checksum_delta() {
    naked_asm!(
        ".set push",
        ".set noreorder",
        ".set noat",
        "daddiu $29,$29,-32",
        "sd $31,0($29)",
        "sd $16,8($29)",
        "or $16,$5,$0",
        "addiu $5,$0,80",
        "jal fn_2a840",
        "sd $30,16($29)",
        "or $30,$2,$0",
        "or $4,$16,$0",
        "jal fn_2a840",
        "addiu $5,$0,80",
        "andi $4,$30,0xff",
        "andi $5,$2,0xff",
        "sltu $6,$5,$4",
        "ld $31,0($29)",
        "ld $30,16($29)",
        "beq $6,$0,L1c7c4_1c818",
        "dsubu $4,$4,$5",
        "sll $2,$4,0x0",
        "beq $0,$0,L1c7c4_1c824",
        "sw $2,52($16)",
        "L1c7c4_1c818:",
        "daddiu $2,$4,256",
        "sll $2,$2,0x0",
        "sw $2,52($16)",
        "L1c7c4_1c824:",
        "andi $3,$2,0xff",
        "sw $3,52($16)",
        "ld $16,8($29)",
        "jr $31",
        "daddiu $29,$29,32",
        ".set pop",
    )
}

/// 0x1c838: `(nasid, rec)`: takes bits 7:4 of the doubleword at +72 of the node's block, indexes a 16-byte table in the PROM's data with it, and when the entry's first word is nonzero fills the 64-byte record at `rec` (type 11, the entry's words and bytes, two globals) and returns 0, else returns -1.
#[unsafe(naked)]
#[unsafe(export_name = "rb_fn_1c838")]
#[unsafe(link_section = ".text.fn_1c838")]
pub unsafe extern "C" fn node_record_nibble() {
    naked_asm!(
        ".set push",
        ".set noreorder",
        ".set noat",
        "ld $11,-30784($28)",
        "dsll32 $10,$4,0x0",
        "daddu $10,$10,$11",
        "ld $10,72($10)",
        "dsrl $10,$10,0x4",
        "ld $9,-32704($28)",
        "andi $10,$10,0xf",
        "dsll $10,$10,0x4",
        "daddu $9,$9,$10",
        "lui $10,0x6",
        "daddu $9,$9,$10",
        "lw $8,-11536($9)",
        "addiu $3,$0,1",
        "ld $12,-30776($28)",
        "beq $8,$0,L1c838_1c8c8",
        "addiu $2,$0,-1",
        "lui $15,0x13",
        "sw $0,52($5)",
        "sw $3,40($5)",
        "sw $8,4($5)",
        "sd $12,8($5)",
        "ori $15,$15,0x12d0",
        "sd $15,32($5)",
        "addiu $2,$0,11",
        "sw $2,0($5)",
        "lwu $13,-11532($9)",
        "lwu $14,-11528($9)",
        "lbu $24,-11524($9)",
        "lbu $25,-11523($9)",
        "lbu $1,-11522($9)",
        "sw $1,60($5)",
        "sw $25,48($5)",
        "sw $24,44($5)",
        "sd $14,24($5)",
        "or $2,$0,$0",
        "sd $13,16($5)",
        "L1c838_1c8c8:",
        "jr $31",
        "sll $0,$0,0x0",
        ".set pop",
    )
}

/// 0x1dbe8: `(base, a, b, c, out)`: one request through a node's request registers (+0x200 to +0x310 of the block 0x5ac1c names): loads address, data and command, polls the doubleword at +0x300 for bit 63 clear up to the PROM's poll limit, up to four tries, and returns 0 with the reply stored at `out` or a small negative code taken from the status bits. Read in outline only.
#[unsafe(naked)]
#[unsafe(export_name = "rb_fn_1dbe8")]
#[unsafe(link_section = ".text.fn_1dbe8")]
pub unsafe extern "C" fn send_node_request() {
    naked_asm!(
        ".set push",
        ".set noreorder",
        ".set noat",
        "daddiu $29,$29,-64",
        "sd $5,16($29)",
        "sd $7,8($29)",
        "sd $17,48($29)",
        "sd $18,24($29)",
        "or $18,$4,$0",
        "or $17,$6,$0",
        "sd $16,32($29)",
        "sd $31,40($29)",
        "jal fn_5aa80",
        "or $16,$8,$0",
        "ld $12,16($29)",
        "lui $6,0x60",
        "addiu $31,$0,4",
        "ori $13,$6,0x500",
        "ld $25,-30648($28)",
        "ori $6,$6,0x510",
        "dsll32 $12,$12,0x0",
        "or $15,$0,$0",
        "ld $7,-30856($28)",
        "movz $6,$13,$2",
        "addiu $11,$0,-1",
        "ld $5,-30656($28)",
        "daddu $6,$6,$12",
        "lui $8,0xf",
        "daddu $6,$6,$7",
        "ld $7,8($29)",
        "dsll32 $11,$11,0x1f",
        "ld $14,-30664($28)",
        "ori $8,$8,0xfff8",
        "addiu $24,$0,-3073",
        "and $7,$7,$8",
        "ld $8,0($6)",
        "dsll32 $4,$17,0x0",
        "daddu $12,$12,$14",
        "ld $13,-32640($28)",
        "ld $14,0($29)",
        "or $4,$7,$4",
        "and $24,$8,$24",
        "lw $13,20736($13)",
        "or $4,$4,$5",
        "ori $24,$24,0x400",
        "L1dbe8_1dc90:",
        "ld $2,896($12)",
        "ld $1,768($12)",
        "and $1,$11,$1",
        "or $2,$0,$0",
        "bne $1,$0,L1dbe8_1dcf8",
        "or $5,$15,$0",
        "sd $25,784($12)",
        "ld $3,0($16)",
        "sd $3,528($12)",
        "sd $18,520($12)",
        "sd $24,0($6)",
        "sd $4,512($12)",
        "addiu $15,$5,1",
        "blez $13,L1dbe8_1dd34",
        "sd $8,0($6)",
        "L1dbe8_1dccc:",
        "ld $14,768($12)",
        "and $9,$11,$14",
        "bne $9,$0,L1dbe8_1dd14",
        "sll $0,$0,0x0",
        "addiu $2,$2,1",
        "bne $2,$13,L1dbe8_1dccc",
        "sll $0,$0,0x0",
        "L1dbe8_1dce8:",
        "bne $15,$31,L1dbe8_1dc90",
        "sll $0,$0,0x0",
        "L1dbe8_1dcf0:",
        "beq $0,$0,L1dbe8_1dcfc",
        "addiu $2,$0,-7",
        "L1dbe8_1dcf8:",
        "addiu $2,$0,-1",
        "L1dbe8_1dcfc:",
        "ld $31,40($29)",
        "ld $18,24($29)",
        "ld $16,32($29)",
        "ld $17,48($29)",
        "jr $31",
        "daddiu $29,$29,64",
        "L1dbe8_1dd14:",
        "beq $2,$13,L1dbe8_1dce8",
        "addiu $10,$0,1",
        "L1dbe8_1dd1c:",
        "dsll32 $10,$10,0x1e",
        "and $10,$14,$10",
        "beq $10,$0,L1dbe8_1dd44",
        "andi $2,$14,0x7",
        "beq $0,$0,L1dbe8_1dcfc",
        "addiu $2,$0,-2",
        "L1dbe8_1dd34:",
        "beq $13,$0,L1dbe8_1dce8",
        "sll $0,$0,0x0",
        "beq $0,$0,L1dbe8_1dd1c",
        "addiu $10,$0,1",
        "L1dbe8_1dd44:",
        "beq $31,$2,L1dbe8_1dd84",
        "addiu $11,$0,5",
        "beq $2,$11,L1dbe8_1dd8c",
        "addiu $13,$0,6",
        "beq $2,$13,L1dbe8_1dd94",
        "addiu $15,$0,3",
        "beq $2,$15,L1dbe8_1dd6c",
        "dsrl32 $24,$14,0x8",
        "beq $0,$0,L1dbe8_1dcfc",
        "addiu $2,$0,-3",
        "L1dbe8_1dd6c:",
        "andi $24,$24,0x3ff",
        "addiu $25,$0,789",
        "beq $24,$25,L1dbe8_1dd9c",
        "dsrl32 $25,$14,0x0",
        "L1dbe8_1dd7c:",
        "beq $0,$0,L1dbe8_1dcfc",
        "addiu $2,$0,-3",
        "L1dbe8_1dd84:",
        "beq $0,$0,L1dbe8_1dcfc",
        "addiu $2,$0,-4",
        "L1dbe8_1dd8c:",
        "beq $0,$0,L1dbe8_1dcfc",
        "addiu $2,$0,-5",
        "L1dbe8_1dd94:",
        "beq $0,$0,L1dbe8_1dcfc",
        "addiu $2,$0,-6",
        "L1dbe8_1dd9c:",
        "andi $25,$25,0xff",
        "bne $17,$25,L1dbe8_1dd7c",
        "ld $1,-30640($28)",
        "and $1,$14,$1",
        "bne $7,$1,L1dbe8_1dd7c",
        "sll $0,$0,0x0",
        "ld $2,784($12)",
        "beq $5,$31,L1dbe8_1dcf0",
        "sd $2,0($16)",
        "beq $0,$0,L1dbe8_1dcfc",
        "or $2,$0,$0",
        ".set pop",
    )
}

/// 0x1dffc: `(topo, node, link, depth)`: a recursive step that walks the links of 512-byte topology records, each with sixteen-byte entries from +96 down, marking visited ports in the byte at +8 and calling itself (also through 0x569cc for a trace line when the PROM's debug word is set). Read in outline only.
#[unsafe(naked)]
#[unsafe(export_name = "rb_fn_1dffc")]
#[unsafe(link_section = ".text.fn_1dffc")]
pub unsafe extern "C" fn walk_topology_links() {
    naked_asm!(
        ".set push",
        ".set noreorder",
        ".set noat",
        "daddiu $29,$29,-144",
        "sd $4,16($29)",
        "sd $17,120($29)",
        "sd $20,72($29)",
        "sd $23,56($29)",
        "ld $23,-32632($28)",
        "sd $22,88($29)",
        "lw $1,0($23)",
        "or $22,$5,$0",
        "or $20,$6,$0",
        "sd $30,80($29)",
        "or $30,$7,$0",
        "sd $16,64($29)",
        "dsll $16,$5,0x9",
        "sd $31,112($29)",
        "beq $1,$0,L1dffc_1e068",
        "daddu $16,$4,$16",
        "sll $5,$7,0x2",
        "or $7,$22,$0",
        "ld $4,-32720($28)",
        "or $9,$20,$0",
        "or $10,$30,$0",
        "subu $5,$5,$30",
        "daddiu $6,$4,11648",
        "lh $8,34($16)",
        "jal fn_569cc",
        "daddiu $4,$4,31304",
        "L1dffc_1e068:",
        "ld $5,-32720($28)",
        "sd $21,128($29)",
        "dsll $21,$22,0x3",
        "ld $6,28680($23)",
        "sd $18,104($29)",
        "addiu $24,$0,-1",
        "dsll $17,$20,0x4",
        "sd $19,96($29)",
        "dsubu $21,$21,$22",
        "daddu $17,$16,$17",
        "daddiu $2,$17,48",
        "beq $6,$0,L1dffc_1e204",
        "lh $17,48($17)",
        "beq $2,$6,L1dffc_1e20c",
        "L1dffc_1e0a0:",
        "lw $25,0($23)",
        "beq $17,$24,L1dffc_1e21c",
        "or $2,$0,$0",
        "daddu $21,$20,$21",
        "daddu $21,$23,$21",
        "lbu $16,8($21)",
        "sra $16,$16,0x2",
        "beq $25,$0,L1dffc_1e0d4",
        "andi $16,$16,0x3f",
        "ld $18,-32720($28)",
        "or $5,$16,$0",
        "jal fn_569cc",
        "daddiu $4,$18,31392",
        "L1dffc_1e0d4:",
        "addiu $18,$0,2",
        "ld $2,-32720($28)",
        "dsll $24,$22,0x2",
        "addiu $25,$30,1",
        "beq $16,$0,L1dffc_1e1fc",
        "sd $17,0($29)",
        "daddiu $1,$2,11648",
        "addiu $17,$0,1",
        "daddiu $3,$2,31456",
        "sd $25,8($29)",
        "sll $25,$30,0x2",
        "dsll $19,$20,0x3",
        "dsubu $24,$24,$22",
        "sd $3,40($29)",
        "daddiu $31,$2,31416",
        "dsll $24,$24,0x4",
        "sd $1,48($29)",
        "dsubu $19,$19,$20",
        "daddu $24,$24,$22",
        "sd $31,24($29)",
        "subu $25,$25,$30",
        "daddu $19,$19,$24",
        "sd $25,32($29)",
        "beq $0,$0,L1dffc_1e14c",
        "daddu $19,$23,$19",
        "L1dffc_1e138:",
        "daddiu $19,$19,1",
        "srl $16,$16,0x1",
        "addiu $17,$17,1",
        "beq $16,$0,L1dffc_1e1fc",
        "addiu $18,$18,1",
        "L1dffc_1e14c:",
        "andi $4,$16,0x1",
        "beq $4,$0,L1dffc_1e1e8",
        "lw $6,0($23)",
        "addiu $7,$0,1",
        "lbu $5,8($21)",
        "sllv $7,$7,$18",
        "nor $7,$7,$0",
        "and $5,$5,$7",
        "beq $6,$0,L1dffc_1e19c",
        "sb $5,8($21)",
        "ld $4,24($29)",
        "ld $5,32($29)",
        "ld $6,48($29)",
        "jal fn_569cc",
        "lbu $7,3593($19)",
        "lbu $6,8($21)",
        "ld $4,40($29)",
        "or $5,$17,$0",
        "jal fn_569cc",
        "sra $6,$6,0x2",
        "L1dffc_1e19c:",
        "ld $4,16($29)",
        "ld $5,0($29)",
        "or $6,$17,$0",
        "jal fn_1dffc",
        "ld $7,8($29)",
        "beq $2,$0,L1dffc_1e138",
        "addiu $2,$0,-1",
        "L1dffc_1e1b8:",
        "ld $21,128($29)",
        "L1dffc_1e1bc:",
        "ld $17,120($29)",
        "ld $18,104($29)",
        "ld $19,96($29)",
        "ld $16,64($29)",
        "ld $20,72($29)",
        "ld $31,112($29)",
        "ld $22,88($29)",
        "ld $23,56($29)",
        "ld $30,80($29)",
        "jr $31",
        "daddiu $29,$29,144",
        "L1dffc_1e1e8:",
        "srl $16,$16,0x1",
        "addiu $18,$18,1",
        "addiu $17,$17,1",
        "bne $16,$0,L1dffc_1e14c",
        "daddiu $19,$19,1",
        "L1dffc_1e1fc:",
        "beq $0,$0,L1dffc_1e1b8",
        "or $2,$0,$0",
        "L1dffc_1e204:",
        "beq $0,$0,L1dffc_1e0a0",
        "sd $2,28680($23)",
        "L1dffc_1e20c:",
        "jal fn_57844",
        "daddiu $4,$5,31360",
        "beq $0,$0,L1dffc_1e1b8",
        "addiu $2,$0,-1",
        "L1dffc_1e21c:",
        "beq $0,$0,L1dffc_1e1bc",
        "ld $21,128($29)",
        ".set pop",
    )
}

/// 0x1f00c: `(topo, flag, mode, mat, mat2)`: builds adjacency matrices over the record list's `n` records (word at +8) from the 512-byte records' link entries (byte +32 equal to 2, bit 0 of the half at +38 equal to `flag`), then relaxes them over shortest-path lengths, tracing through 0x569cc. Read in outline only.
#[unsafe(naked)]
#[unsafe(export_name = "rb_fn_1f00c")]
#[unsafe(link_section = ".text.fn_1f00c")]
pub unsafe extern "C" fn build_adjacency_matrices() {
    naked_asm!(
        ".set push",
        ".set noreorder",
        ".set noat",
        "lw $10,8($4)",
        "daddiu $29,$29,-2336",
        "sd $16,2144($29)",
        "sd $17,2136($29)",
        "sd $18,2184($29)",
        "sd $19,2168($29)",
        "sd $20,2152($29)",
        "sd $21,2128($29)",
        "sd $22,2192($29)",
        "sd $23,2120($29)",
        "or $15,$4,$0",
        "sd $30,2176($29)",
        "or $24,$5,$0",
        "beq $6,$0,L1f00c_1f0b4",
        "sd $31,2160($29)",
        "blez $10,L1f00c_1f0b4",
        "or $5,$0,$0",
        "or $12,$0,$0",
        "or $13,$8,$0",
        "beq $0,$0,L1f00c_1f074",
        "addiu $14,$0,-1",
        "L1f00c_1f060:",
        "addiu $5,$5,1",
        "slt $1,$5,$10",
        "daddiu $13,$13,2048",
        "beq $1,$0,L1f00c_1f0b4",
        "daddiu $12,$12,512",
        "L1f00c_1f074:",
        "blez $10,L1f00c_1f060",
        "or $11,$0,$0",
        "daddu $4,$5,$12",
        "or $6,$13,$0",
        "dsll $4,$4,0x2",
        "beq $0,$0,L1f00c_1f0a4",
        "daddu $4,$4,$8",
        "L1f00c_1f090:",
        "sw $5,0($6)",
        "L1f00c_1f094:",
        "addiu $11,$11,1",
        "slt $9,$11,$10",
        "beq $9,$0,L1f00c_1f060",
        "daddiu $6,$6,4",
        "L1f00c_1f0a4:",
        "beq $6,$4,L1f00c_1f090",
        "sll $0,$0,0x0",
        "beq $0,$0,L1f00c_1f094",
        "sw $14,0($6)",
        "L1f00c_1f0b4:",
        "blez $10,L1f00c_1f164",
        "or $25,$0,$0",
        "or $14,$0,$0",
        "or $5,$15,$0",
        "addiu $31,$0,1",
        "beq $0,$0,L1f00c_1f0e4",
        "addiu $23,$0,2",
        "L1f00c_1f0d0:",
        "addiu $25,$25,1",
        "slt $11,$25,$10",
        "daddiu $5,$5,512",
        "beq $11,$0,L1f00c_1f164",
        "daddiu $14,$14,512",
        "L1f00c_1f0e4:",
        "blez $10,L1f00c_1f0d0",
        "or $11,$0,$0",
        "dsll $12,$14,0x2",
        "or $6,$15,$0",
        "daddu $13,$12,$8",
        "lbu $4,32($5)",
        "beq $0,$0,L1f00c_1f11c",
        "daddu $12,$12,$7",
        "L1f00c_1f104:",
        "addiu $11,$11,1",
        "slt $1,$11,$10",
        "daddiu $6,$6,512",
        "daddiu $12,$12,4",
        "beq $1,$0,L1f00c_1f0d0",
        "daddiu $13,$13,4",
        "L1f00c_1f11c:",
        "bne $23,$4,L1f00c_1f104",
        "sll $0,$0,0x0",
        "lhu $2,38($5)",
        "andi $2,$2,0x1",
        "bne $24,$2,L1f00c_1f104",
        "sll $0,$0,0x0",
        "lbu $3,32($6)",
        "bne $23,$3,L1f00c_1f104",
        "sll $0,$0,0x0",
        "lhu $9,38($6)",
        "andi $9,$9,0x1",
        "bne $24,$9,L1f00c_1f104",
        "sll $0,$0,0x0",
        "lw $1,0($12)",
        "bne $1,$31,L1f00c_1f104",
        "sll $0,$0,0x0",
        "beq $0,$0,L1f00c_1f104",
        "sw $11,0($13)",
        "L1f00c_1f164:",
        "blez $10,L1f00c_1f240",
        "or $25,$0,$0",
        "or $4,$15,$0",
        "or $5,$0,$0",
        "or $6,$7,$0",
        "addiu $17,$0,1",
        "addiu $23,$0,2",
        "beq $0,$0,L1f00c_1f1a0",
        "lw $21,0($29)",
        "L1f00c_1f188:",
        "addiu $25,$25,1",
        "slt $2,$25,$10",
        "daddiu $4,$4,512",
        "daddiu $6,$31,2048",
        "beq $2,$0,L1f00c_1f240",
        "daddiu $5,$16,2048",
        "L1f00c_1f1a0:",
        "or $31,$6,$0",
        "or $16,$5,$0",
        "blez $10,L1f00c_1f188",
        "or $14,$0,$0",
        "or $11,$15,$0",
        "daddu $12,$5,$8",
        "beq $0,$0,L1f00c_1f1e0",
        "or $13,$7,$0",
        "L1f00c_1f1c0:",
        "sw $21,0($12)",
        "L1f00c_1f1c4:",
        "addiu $14,$14,1",
        "daddiu $11,$11,512",
        "slt $3,$14,$10",
        "daddiu $6,$6,4",
        "daddiu $12,$12,4",
        "beq $3,$0,L1f00c_1f188",
        "daddiu $13,$13,4",
        "L1f00c_1f1e0:",
        "lw $5,0($6)",
        "bne $5,$23,L1f00c_1f1c4",
        "sll $0,$0,0x0",
        "lbu $9,32($4)",
        "bne $23,$9,L1f00c_1f1c4",
        "sll $0,$0,0x0",
        "lhu $1,38($4)",
        "andi $1,$1,0x1",
        "bne $24,$1,L1f00c_1f1c4",
        "sll $0,$0,0x0",
        "lbu $2,32($11)",
        "bne $23,$2,L1f00c_1f1c4",
        "sll $0,$0,0x0",
        "lhu $3,38($11)",
        "andi $3,$3,0x1",
        "bne $24,$3,L1f00c_1f1c4",
        "sll $0,$0,0x0",
        "blez $10,L1f00c_1f1c0",
        "or $20,$0,$0",
        "or $19,$15,$0",
        "or $5,$31,$0",
        "or $18,$13,$0",
        "beq $0,$0,L1f00c_1f578",
        "addiu $22,$0,4095",
        "L1f00c_1f240:",
        "slti $4,$10,4",
        "bne $4,$0,L1f00c_1f528",
        "ld $16,2144($29)",
        "addiu $31,$0,1",
        "addiu $23,$0,2",
        "ld $5,-32624($28)",
        "addiu $21,$0,3",
        "or $6,$23,$0",
        "sd $6,2248($29)",
        "daddiu $5,$5,30472",
        "beq $0,$0,L1f00c_1f288",
        "sd $5,2104($29)",
        "L1f00c_1f270:",
        "addiu $21,$21,1",
        "ld $11,2248($29)",
        "slt $9,$21,$10",
        "addiu $11,$11,1",
        "beq $9,$0,L1f00c_1f524",
        "sd $11,2248($29)",
        "L1f00c_1f288:",
        "blez $10,L1f00c_1f270",
        "or $5,$0,$0",
        "or $4,$0,$0",
        "or $22,$15,$0",
        "or $16,$7,$0",
        "beq $0,$0,L1f00c_1f2c0",
        "or $30,$8,$0",
        "L1f00c_1f2a4:",
        "addiu $5,$5,1",
        "daddiu $22,$22,512",
        "slt $12,$5,$10",
        "daddiu $30,$30,2048",
        "daddiu $4,$4,512",
        "beq $12,$0,L1f00c_1f270",
        "daddiu $16,$6,2048",
        "L1f00c_1f2c0:",
        "or $6,$16,$0",
        "blez $10,L1f00c_1f2a4",
        "or $18,$0,$0",
        "or $17,$15,$0",
        "or $20,$30,$0",
        "beq $0,$0,L1f00c_1f2f8",
        "or $19,$7,$0",
        "L1f00c_1f2dc:",
        "addiu $18,$18,1",
        "daddiu $17,$17,512",
        "slt $13,$18,$10",
        "daddiu $16,$16,4",
        "daddiu $20,$20,4",
        "beq $13,$0,L1f00c_1f2a4",
        "daddiu $19,$19,4",
        "L1f00c_1f2f8:",
        "lw $14,0($16)",
        "bne $14,$21,L1f00c_1f2dc",
        "sll $0,$0,0x0",
        "lbu $25,32($22)",
        "bne $23,$25,L1f00c_1f2dc",
        "sll $0,$0,0x0",
        "lhu $1,38($22)",
        "andi $1,$1,0x1",
        "bne $24,$1,L1f00c_1f2dc",
        "sll $0,$0,0x0",
        "lbu $2,32($17)",
        "bne $23,$2,L1f00c_1f2dc",
        "sll $0,$0,0x0",
        "lhu $3,38($17)",
        "andi $3,$3,0x1",
        "bne $24,$3,L1f00c_1f2dc",
        "sll $0,$0,0x0",
        "blez $10,L1f00c_1f2dc",
        "or $13,$0,$0",
        "or $25,$15,$0",
        "or $11,$6,$0",
        "or $12,$19,$0",
        "beq $0,$0,L1f00c_1f380",
        "sd $0,2200($29)",
        "L1f00c_1f358:",
        "ld $9,2112($29)",
        "L1f00c_1f35c:",
        "sw $9,0($20)",
        "addiu $14,$0,1",
        "L1f00c_1f364:",
        "sd $14,2200($29)",
        "L1f00c_1f368:",
        "addiu $13,$13,1",
        "slt $1,$13,$10",
        "daddiu $12,$12,2048",
        "daddiu $25,$25,512",
        "beq $1,$0,L1f00c_1f2dc",
        "daddiu $11,$11,4",
        "L1f00c_1f380:",
        "lw $2,0($11)",
        "bne $2,$31,L1f00c_1f368",
        "ld $9,2248($29)",
        "lw $3,0($12)",
        "or $14,$13,$0",
        "bne $3,$9,L1f00c_1f368",
        "daddiu $1,$29,8",
        "sd $13,2112($29)",
        "beq $18,$13,L1f00c_1f3e0",
        "sd $0,2240($29)",
        "sd $1,2216($29)",
        "L1f00c_1f3ac:",
        "dsll $9,$14,0x9",
        "ld $3,2216($29)",
        "daddu $9,$18,$9",
        "dsll $9,$9,0x2",
        "sw $14,0($3)",
        "daddu $9,$8,$9",
        "lw $14,0($9)",
        "ld $2,2240($29)",
        "daddiu $3,$3,4",
        "sd $3,2216($29)",
        "addiu $2,$2,1",
        "bne $18,$14,L1f00c_1f3ac",
        "sd $2,2240($29)",
        "L1f00c_1f3e0:",
        "ld $3,2240($29)",
        "daddiu $2,$29,8",
        "dsll $3,$3,0x2",
        "daddu $2,$2,$3",
        "lw $14,-4($2)",
        "sd $14,2208($29)",
        "daddu $14,$14,$4",
        "addiu $1,$0,-100",
        "sw $1,0($2)",
        "dsll $14,$14,0x2",
        "lw $1,8($29)",
        "daddu $14,$8,$14",
        "lw $14,0($14)",
        "sd $0,2232($29)",
        "daddiu $9,$29,8",
        "bne $1,$14,L1f00c_1f554",
        "ld $3,2240($29)",
        "sd $9,2224($29)",
        "L1f00c_1f428:",
        "dsll $1,$14,0x9",
        "ld $14,2208($29)",
        "ld $3,2224($29)",
        "daddu $14,$14,$1",
        "dsll $14,$14,0x2",
        "lw $1,4($3)",
        "daddu $14,$8,$14",
        "lw $14,0($14)",
        "ld $2,2232($29)",
        "daddiu $3,$3,4",
        "sd $3,2224($29)",
        "addiu $2,$2,1",
        "beq $1,$14,L1f00c_1f428",
        "sd $2,2232($29)",
        "ld $3,2232($29)",
        "ld $2,2240($29)",
        "bne $2,$3,L1f00c_1f368",
        "ld $9,2200($29)",
        "L1f00c_1f470:",
        "ld $14,-32616($28)",
        "beq $9,$0,L1f00c_1f358",
        "lw $14,0($14)",
        "sd $25,2256($29)",
        "sd $13,2264($29)",
        "sd $12,2272($29)",
        "sd $11,2280($29)",
        "sd $8,2288($29)",
        "sd $24,2296($29)",
        "sd $7,2304($29)",
        "sd $15,2312($29)",
        "sd $6,2320($29)",
        "sd $5,2096($29)",
        "beq $14,$0,L1f00c_1f4f0",
        "sd $4,2328($29)",
        "ld $4,2104($29)",
        "ld $5,2096($29)",
        "jal fn_569cc",
        "or $6,$18,$0",
        "ld $4,2328($29)",
        "ld $5,2096($29)",
        "ld $6,2320($29)",
        "ld $7,2304($29)",
        "ld $24,2296($29)",
        "ld $8,2288($29)",
        "ld $11,2280($29)",
        "ld $12,2272($29)",
        "ld $13,2264($29)",
        "ld $15,2312($29)",
        "ld $25,2256($29)",
        "addiu $31,$0,1",
        "lw $10,8($15)",
        "L1f00c_1f4f0:",
        "lw $2,0($20)",
        "lh $3,34($17)",
        "dsll $2,$2,0x9",
        "lh $1,34($25)",
        "daddu $2,$15,$2",
        "lh $2,34($2)",
        "xor $1,$1,$3",
        "xor $2,$2,$3",
        "slt $1,$1,$2",
        "beq $1,$0,L1f00c_1f364",
        "addiu $14,$0,1",
        "beq $0,$0,L1f00c_1f35c",
        "ld $9,2112($29)",
        "L1f00c_1f524:",
        "ld $16,2144($29)",
        "L1f00c_1f528:",
        "ld $17,2136($29)",
        "ld $18,2184($29)",
        "ld $19,2168($29)",
        "ld $20,2152($29)",
        "ld $21,2128($29)",
        "ld $31,2160($29)",
        "ld $22,2192($29)",
        "ld $23,2120($29)",
        "ld $30,2176($29)",
        "jr $31",
        "daddiu $29,$29,2336",
        "L1f00c_1f554:",
        "bne $3,$0,L1f00c_1f368",
        "sll $0,$0,0x0",
        "beq $0,$0,L1f00c_1f470",
        "ld $9,2200($29)",
        "L1f00c_1f564:",
        "addiu $20,$20,1",
        "daddiu $18,$18,2048",
        "daddiu $19,$19,512",
        "beq $20,$10,L1f00c_1f1c0",
        "daddiu $5,$5,4",
        "L1f00c_1f578:",
        "lw $9,0($5)",
        "bne $9,$17,L1f00c_1f564",
        "sll $0,$0,0x0",
        "lw $1,0($18)",
        "bne $1,$17,L1f00c_1f564",
        "sll $0,$0,0x0",
        "lh $30,34($11)",
        "lh $1,34($19)",
        "xor $30,$30,$1",
        "slt $2,$30,$22",
        "beq $2,$0,L1f00c_1f564",
        "sll $0,$0,0x0",
        "or $22,$30,$0",
        "beq $0,$0,L1f00c_1f564",
        "or $21,$20,$0",
        ".set pop",
    )
}

/// 0x1f5b4: `(topo, flag, mode, mat, mat2)`: a smaller sibling of 0x1f00c: fills the matrix with -1 or 0, then adds the entries' lengths between records of type 2 whose bit 0 of the half at +38 equals `flag`. Read in outline only.
#[unsafe(naked)]
#[unsafe(export_name = "rb_fn_1f5b4")]
#[unsafe(link_section = ".text.fn_1f5b4")]
pub unsafe extern "C" fn build_adjacency_matrices_small() {
    naked_asm!(
        ".set push",
        ".set noreorder",
        ".set noat",
        "lw $10,8($4)",
        "daddiu $29,$29,-32",
        "sd $31,24($29)",
        "sd $16,16($29)",
        "beq $6,$0,L1f5b4_1f630",
        "sd $18,0($29)",
        "blez $10,L1f5b4_1f630",
        "or $13,$0,$0",
        "or $15,$0,$0",
        "or $14,$7,$0",
        "addiu $24,$0,-1",
        "L1f5b4_1f5e0:",
        "blez $10,L1f5b4_1f61c",
        "or $9,$0,$0",
        "daddu $12,$13,$15",
        "dsll $12,$12,0x2",
        "or $11,$14,$0",
        "daddu $12,$12,$7",
        "L1f5b4_1f5f8:",
        "xor $1,$11,$12",
        "or $31,$0,$0",
        "movn $31,$24,$1",
        "sw $31,0($11)",
        "lw $10,8($4)",
        "addiu $9,$9,1",
        "slt $25,$9,$10",
        "bne $25,$0,L1f5b4_1f5f8",
        "daddiu $11,$11,4",
        "L1f5b4_1f61c:",
        "addiu $13,$13,1",
        "slt $2,$13,$10",
        "daddiu $14,$14,2048",
        "bne $2,$0,L1f5b4_1f5e0",
        "daddiu $15,$15,512",
        "L1f5b4_1f630:",
        "blez $10,L1f5b4_1f69c",
        "or $14,$0,$0",
        "or $13,$0,$0",
        "or $9,$4,$0",
        "or $12,$8,$0",
        "addiu $16,$0,7",
        "addiu $25,$0,2",
        "addiu $24,$0,-1",
        "beq $0,$0,L1f5b4_1f678",
        "daddiu $11,$4,96",
        "L1f5b4_1f658:",
        "lw $10,8($4)",
        "L1f5b4_1f65c:",
        "addiu $14,$14,1",
        "daddiu $11,$11,512",
        "slt $3,$14,$10",
        "daddiu $9,$9,512",
        "daddiu $13,$13,512",
        "beq $3,$0,L1f5b4_1f69c",
        "daddiu $12,$12,4",
        "L1f5b4_1f678:",
        "lbu $6,32($9)",
        "bne $25,$6,L1f5b4_1f65c",
        "sll $0,$0,0x0",
        "lhu $15,38($9)",
        "andi $15,$15,0x1",
        "bne $5,$15,L1f5b4_1f65c",
        "sll $0,$0,0x0",
        "beq $0,$0,L1f5b4_1f790",
        "or $10,$9,$0",
        "L1f5b4_1f69c:",
        "or $18,$0,$0",
        "blez $10,L1f5b4_1f758",
        "sd $17,8($29)",
        "or $17,$7,$0",
        "or $16,$7,$0",
        "beq $0,$0,L1f5b4_1f6cc",
        "addiu $24,$0,-1",
        "L1f5b4_1f6b8:",
        "addiu $18,$18,1",
        "slt $25,$18,$10",
        "daddiu $16,$16,2048",
        "beq $25,$0,L1f5b4_1f758",
        "daddiu $17,$17,4",
        "L1f5b4_1f6cc:",
        "blez $10,L1f5b4_1f6b8",
        "or $31,$0,$0",
        "or $15,$17,$0",
        "beq $0,$0,L1f5b4_1f6f0",
        "or $25,$7,$0",
        "L1f5b4_1f6e0:",
        "slt $1,$31,$10",
        "daddiu $15,$15,2048",
        "beq $1,$0,L1f5b4_1f6b8",
        "daddiu $25,$25,2048",
        "L1f5b4_1f6f0:",
        "addiu $31,$31,1",
        "blez $10,L1f5b4_1f6e0",
        "or $9,$0,$0",
        "or $8,$16,$0",
        "or $5,$25,$0",
        "beq $0,$0,L1f5b4_1f728",
        "lw $11,0($15)",
        "L1f5b4_1f70c:",
        "sw $12,0($5)",
        "L1f5b4_1f710:",
        "lw $10,8($4)",
        "L1f5b4_1f714:",
        "slt $2,$9,$10",
        "L1f5b4_1f718:",
        "daddiu $5,$5,4",
        "beq $2,$0,L1f5b4_1f6e0",
        "daddiu $8,$8,4",
        "lw $11,0($15)",
        "L1f5b4_1f728:",
        "blez $11,L1f5b4_1f714",
        "addiu $9,$9,1",
        "lw $13,0($8)",
        "blez $13,L1f5b4_1f714",
        "addu $12,$11,$13",
        "lw $14,0($5)",
        "beq $14,$24,L1f5b4_1f70c",
        "slt $3,$12,$14",
        "beq $3,$0,L1f5b4_1f718",
        "slt $2,$9,$10",
        "beq $0,$0,L1f5b4_1f710",
        "sw $12,0($5)",
        "L1f5b4_1f758:",
        "ld $31,24($29)",
        "ld $16,16($29)",
        "ld $17,8($29)",
        "ld $18,0($29)",
        "jr $31",
        "daddiu $29,$29,32",
        "L1f5b4_1f770:",
        "daddu $31,$15,$13",
        "L1f5b4_1f774:",
        "dsll $31,$31,0x2",
        "daddu $31,$7,$31",
        "addiu $6,$0,1",
        "sw $6,0($31)",
        "L1f5b4_1f784:",
        "daddiu $10,$10,16",
        "beq $10,$11,L1f5b4_1f658",
        "sll $0,$0,0x0",
        "L1f5b4_1f790:",
        "lh $15,64($10)",
        "dsll $31,$15,0x9",
        "beq $15,$24,L1f5b4_1f784",
        "daddu $31,$4,$31",
        "lbu $1,66($10)",
        "beq $16,$1,L1f5b4_1f784",
        "sll $0,$0,0x0",
        "lbu $2,32($31)",
        "bne $25,$2,L1f5b4_1f784",
        "sll $0,$0,0x0",
        "lhu $1,38($31)",
        "andi $1,$1,0x1",
        "bne $5,$1,L1f5b4_1f784",
        "sll $0,$0,0x0",
        "beq $5,$0,L1f5b4_1f804",
        "dsll $2,$15,0x2",
        "L1f5b4_1f7d0:",
        "or $18,$0,$0",
        "L1f5b4_1f7d4:",
        "bne $18,$0,L1f5b4_1f784",
        "addiu $2,$0,1",
        "bne $5,$2,L1f5b4_1f770",
        "sll $0,$0,0x0",
        "lbu $3,36($9)",
        "bne $3,$0,L1f5b4_1f784",
        "sll $0,$0,0x0",
        "lbu $6,36($31)",
        "bne $6,$0,L1f5b4_1f784",
        "sll $0,$0,0x0",
        "beq $0,$0,L1f5b4_1f774",
        "daddu $31,$15,$13",
        "L1f5b4_1f804:",
        "lw $1,0($12)",
        "daddu $2,$8,$2",
        "lw $2,0($2)",
        "beq $1,$2,L1f5b4_1f7d0",
        "addiu $18,$0,1",
        "beq $0,$0,L1f5b4_1f7d4",
        "sll $0,$0,0x0",
        ".set pop",
    )
}

/// 0x1f820: `(topo, out)`: for each of the `n` records (word at +8), stores the half at +34 shifted right 4 at `out[i]` when the record is type 2 with bit 0 of the half at +38 clear, else -1.
#[unsafe(naked)]
#[unsafe(export_name = "rb_fn_1f820")]
#[unsafe(link_section = ".text.fn_1f820")]
pub unsafe extern "C" fn store_link_counts() {
    naked_asm!(
        ".set push",
        ".set noreorder",
        ".set noat",
        "lw $8,8($4)",
        "addiu $10,$0,-1",
        "blez $8,L1f820_1f87c",
        "or $7,$0,$0",
        "addiu $9,$0,2",
        "beq $0,$0,L1f820_1f850",
        "lbu $2,32($4)",
        "L1f820_1f83c:",
        "sw $10,0($5)",
        "L1f820_1f840:",
        "daddiu $4,$4,512",
        "beq $1,$0,L1f820_1f87c",
        "daddiu $5,$5,4",
        "lbu $2,32($4)",
        "L1f820_1f850:",
        "addiu $7,$7,1",
        "bne $9,$2,L1f820_1f83c",
        "slt $1,$7,$8",
        "lhu $3,38($4)",
        "andi $3,$3,0x1",
        "bne $3,$0,L1f820_1f83c",
        "sll $0,$0,0x0",
        "lh $6,34($4)",
        "sra $6,$6,0x4",
        "beq $0,$0,L1f820_1f840",
        "sw $6,0($5)",
        "L1f820_1f87c:",
        "jr $31",
        "sll $0,$0,0x0",
        ".set pop",
    )
}

/// 0x1fe10: `(topo)`: for each type-2 record, compares the half at +34 shifted right 4 with that of each linked neighbour of type 2 whose half at +38 bit 0 is clear and, when they differ, optionally prints and sets byte +36 of the record. Returns 0.
#[unsafe(naked)]
#[unsafe(export_name = "rb_fn_1fe10")]
#[unsafe(link_section = ".text.fn_1fe10")]
pub unsafe extern "C" fn check_router_halfwords() {
    naked_asm!(
        ".set push",
        ".set noreorder",
        ".set noat",
        "daddiu $29,$29,-80",
        "sd $31,24($29)",
        "sd $16,32($29)",
        "sd $17,40($29)",
        "sd $19,48($29)",
        "sd $22,56($29)",
        "lw $9,8($4)",
        "sd $20,8($29)",
        "or $20,$4,$0",
        "sd $18,16($29)",
        "or $18,$0,$0",
        "blez $9,L1fe10_1ff14",
        "sd $21,64($29)",
        "addiu $22,$0,7",
        "addiu $21,$0,-1",
        "addiu $19,$0,2",
        "ld $4,-32624($28)",
        "daddiu $16,$20,96",
        "or $17,$20,$0",
        "ld $10,-32616($28)",
        "beq $0,$0,L1fe10_1ff00",
        "daddiu $4,$4,30992",
        "L1fe10_1fe68:",
        "daddiu $7,$7,16",
        "L1fe10_1fe6c:",
        "beq $7,$16,L1fe10_1feec",
        "sll $0,$0,0x0",
        "lh $8,64($7)",
        "L1fe10_1fe78:",
        "beq $8,$21,L1fe10_1fe68",
        "sll $0,$0,0x0",
        "lbu $5,66($7)",
        "beq $22,$5,L1fe10_1fe68",
        "dsll $5,$8,0x9",
        "daddu $5,$20,$5",
        "lbu $6,32($5)",
        "bne $19,$6,L1fe10_1fe68",
        "sll $0,$0,0x0",
        "lhu $6,38($5)",
        "andi $6,$6,0x1",
        "bne $6,$0,L1fe10_1fe68",
        "sll $0,$0,0x0",
        "lh $11,34($5)",
        "lh $8,34($17)",
        "sra $11,$11,0x4",
        "sra $8,$8,0x4",
        "beq $8,$11,L1fe10_1fe6c",
        "daddiu $7,$7,16",
        "lw $9,0($10)",
        "beq $9,$0,L1fe10_1fed8",
        "sd $4,0($29)",
        "jal fn_569cc",
        "or $5,$18,$0",
        "L1fe10_1fed8:",
        "ld $4,0($29)",
        "ld $10,-32616($28)",
        "addiu $11,$0,1",
        "sb $11,36($17)",
        "lw $9,8($20)",
        "L1fe10_1feec:",
        "addiu $18,$18,1",
        "slt $12,$18,$9",
        "daddiu $16,$16,512",
        "beq $12,$0,L1fe10_1ff14",
        "daddiu $17,$17,512",
        "L1fe10_1ff00:",
        "lbu $13,32($17)",
        "bne $19,$13,L1fe10_1feec",
        "or $7,$17,$0",
        "beq $0,$0,L1fe10_1fe78",
        "lh $8,64($7)",
        "L1fe10_1ff14:",
        "ld $21,64($29)",
        "ld $22,56($29)",
        "ld $20,8($29)",
        "ld $19,48($29)",
        "ld $31,24($29)",
        "ld $18,16($29)",
        "or $2,$0,$0",
        "ld $17,40($29)",
        "ld $16,32($29)",
        "jr $31",
        "daddiu $29,$29,80",
        ".set pop",
    )
}

/// 0x1ffcc: `(topo, rec)`: a bit mask of the sixteen-byte link entries of record `rec` (up to eight, from +112 down) that lead to a type-2 record with a different word at +8, an entry bit 4 clear and the same nibble in bits 11:8 of the half at +6.
#[unsafe(naked)]
#[unsafe(export_name = "rb_fn_1ffcc")]
#[unsafe(link_section = ".text.fn_1ffcc")]
pub unsafe extern "C" fn link_mask() {
    naked_asm!(
        ".set push",
        ".set noreorder",
        ".set noat",
        "addiu $15,$0,1",
        "addiu $13,$0,2",
        "addiu $12,$0,-1",
        "dsll $14,$5,0x9",
        "or $2,$0,$0",
        "daddu $14,$14,$4",
        "addiu $9,$0,5",
        "daddiu $10,$14,-96",
        "beq $0,$0,L1ffcc_20000",
        "or $8,$14,$0",
        "L1ffcc_1fff4:",
        "daddiu $8,$8,-16",
        "beq $8,$10,L1ffcc_20068",
        "addiu $9,$9,-1",
        "L1ffcc_20000:",
        "lh $7,112($8)",
        "dsll $11,$7,0x9",
        "beq $7,$12,L1ffcc_1fff4",
        "daddu $11,$4,$11",
        "lbu $24,0($11)",
        "bne $13,$24,L1ffcc_1fff4",
        "sll $0,$0,0x0",
        "ld $25,8($11)",
        "ld $24,8($14)",
        "beq $24,$25,L1ffcc_1fff4",
        "sll $0,$0,0x0",
        "lbu $1,115($8)",
        "sll $1,$1,0x1b",
        "bltz $1,L1ffcc_1fff4",
        "sll $0,$0,0x0",
        "lhu $3,6($14)",
        "lhu $5,6($11)",
        "sra $3,$3,0x8",
        "sra $5,$5,0x8",
        "andi $5,$5,0xf",
        "andi $3,$3,0xf",
        "bne $3,$5,L1ffcc_1fff4",
        "sllv $3,$15,$9",
        "or $2,$2,$3",
        "beq $0,$0,L1ffcc_1fff4",
        "andi $2,$2,0xff",
        "L1ffcc_20068:",
        "jr $31",
        "sll $0,$0,0x0",
        ".set pop",
    )
}

/// 0x2026c: `(topo, a, b, c)`: links record `a` to record `b` and back: stores `b` in the half at +16 of entry `c` (16 bytes at +16 apiece) of record `a`, `c` at +18, and bit 5 set in +19, then the same with `a` for entry `c` of record `b`.
#[unsafe(naked)]
#[unsafe(export_name = "rb_fn_2026c")]
#[unsafe(link_section = ".text.fn_2026c")]
pub unsafe extern "C" fn link_records() {
    naked_asm!(
        ".set push",
        ".set noreorder",
        ".set noat",
        "dsll $8,$5,0x9",
        "dsll $2,$7,0x4",
        "daddu $8,$8,$4",
        "daddu $8,$2,$8",
        "lbu $3,19($8)",
        "sh $6,16($8)",
        "dsll $6,$6,0x9",
        "sb $7,18($8)",
        "daddu $4,$4,$6",
        "ori $3,$3,0x20",
        "sb $3,19($8)",
        "daddu $2,$2,$4",
        "sb $7,18($2)",
        "lbu $1,19($2)",
        "sh $5,16($2)",
        "ori $1,$1,0x20",
        "jr $31",
        "sb $1,19($2)",
        ".set pop",
    )
}

/// 0x202b4: `(topo, rec)`: finds a type-2 record other than `rec` with the same byte at +37 as the record's link partner (the half at +144), returning its position or -1, with a trace line through 0x569cc when the PROM's debug word is set. Read in outline only.
#[unsafe(naked)]
#[unsafe(export_name = "rb_fn_202b4")]
#[unsafe(link_section = ".text.fn_202b4")]
pub unsafe extern "C" fn find_matching_router() {
    naked_asm!(
        ".set push",
        ".set noreorder",
        ".set noat",
        "dsll $10,$5,0x9",
        "daddu $10,$4,$10",
        "lh $2,144($10)",
        "addiu $1,$0,-1",
        "daddiu $29,$29,-16",
        "addiu $9,$0,2",
        "beq $2,$1,L202b4_202ec",
        "sd $16,0($29)",
        "addiu $12,$0,2",
        "dsll $11,$2,0x9",
        "daddu $11,$4,$11",
        "lbu $11,32($11)",
        "beq $11,$12,L202b4_203d0",
        "sll $0,$0,0x0",
        "L202b4_202ec:",
        "lw $12,20($4)",
        "slti $12,$12,3",
        "or $2,$4,$0",
        "or $16,$0,$0",
        "bne $12,$0,L202b4_20314",
        "lw $11,8($4)",
        "blez $11,L202b4_20390",
        "dsll $6,$11,0x9",
        "beq $0,$0,L202b4_203b0",
        "daddu $6,$6,$4",
        "L202b4_20314:",
        "blez $11,L202b4_20390",
        "addiu $9,$0,2",
        "L202b4_2031c:",
        "dsll $6,$11,0x9",
        "lbu $2,37($10)",
        "beq $0,$0,L202b4_2033c",
        "daddu $6,$6,$4",
        "L202b4_2032c:",
        "daddiu $4,$4,512",
        "L202b4_20330:",
        "sltu $7,$4,$6",
        "beq $7,$0,L202b4_20390",
        "addiu $16,$16,1",
        "L202b4_2033c:",
        "lbu $8,32($4)",
        "bne $9,$8,L202b4_2032c",
        "sll $0,$0,0x0",
        "lbu $11,37($4)",
        "bne $11,$2,L202b4_2032c",
        "sll $0,$0,0x0",
        "beq $4,$10,L202b4_20330",
        "daddiu $4,$4,512",
        "ld $12,-32608($28)",
        "lw $12,28736($12)",
        "beq $12,$0,L202b4_2037c",
        "sd $31,8($29)",
        "ld $4,-32624($28)",
        "or $6,$16,$0",
        "jal fn_569cc",
        "daddiu $4,$4,29096",
        "L202b4_2037c:",
        "ld $31,8($29)",
        "beq $0,$0,L202b4_20394",
        "or $2,$16,$0",
        "L202b4_20388:",
        "bgtz $11,L202b4_2031c",
        "addiu $9,$0,2",
        "L202b4_20390:",
        "addiu $2,$0,-1",
        "L202b4_20394:",
        "ld $16,0($29)",
        "L202b4_20398:",
        "jr $31",
        "daddiu $29,$29,16",
        "L202b4_203a0:",
        "daddiu $2,$2,512",
        "L202b4_203a4:",
        "sltu $7,$2,$6",
        "beq $7,$0,L202b4_20388",
        "sll $0,$0,0x0",
        "L202b4_203b0:",
        "lbu $8,32($2)",
        "bne $9,$8,L202b4_203a0",
        "sll $0,$0,0x0",
        "lbu $12,37($2)",
        "bne $12,$0,L202b4_203a4",
        "daddiu $2,$2,512",
        "beq $0,$0,L202b4_20394",
        "addiu $2,$0,-1",
        "L202b4_203d0:",
        "beq $0,$0,L202b4_20398",
        "ld $16,0($29)",
        ".set pop",
    )
}

/// 0x203d8: `(a, b)`: compares the low nibble of the half at +2 of two records, scans the bits of the half at +2 when the records agree and returns the index of the single set bit, -1 when the count of set bits is not one, 4 or 0 on the paths that print through 0x569cc. Read in outline only.
#[unsafe(naked)]
#[unsafe(export_name = "rb_fn_203d8")]
#[unsafe(link_section = ".text.fn_203d8")]
pub unsafe extern "C" fn compare_link_nibbles() {
    naked_asm!(
        ".set push",
        ".set noreorder",
        ".set noat",
        "lhu $9,6($4)",
        "lh $2,2($5)",
        "andi $9,$9,0x1",
        "daddiu $29,$29,-16",
        "or $7,$0,$0",
        "lh $8,2($4)",
        "beq $9,$0,L203d8_2048c",
        "andi $11,$2,0xf",
        "andi $10,$8,0xf",
        "L203d8_203fc:",
        "bne $10,$11,L203d8_20484",
        "sll $0,$0,0x0",
        "lhu $12,6($5)",
        "andi $12,$12,0x1",
        "beq $12,$0,L203d8_204cc",
        "sll $0,$0,0x0",
        "beq $9,$0,L203d8_204a4",
        "xor $8,$8,$2",
        "L203d8_2041c:",
        "dsll32 $8,$8,0x10",
        "dsra32 $8,$8,0x10",
        "addiu $2,$0,-1",
        "beq $8,$0,L203d8_20478",
        "or $5,$0,$0",
        "L203d8_20430:",
        "sra $10,$8,0x1f",
        "xor $9,$8,$10",
        "subu $9,$9,$10",
        "andi $9,$9,0x1",
        "andi $8,$8,0xffff",
        "xor $9,$9,$10",
        "sra $8,$8,0x1",
        "subu $9,$9,$10",
        "dsll32 $8,$8,0x10",
        "beq $9,$0,L203d8_20464",
        "dsra32 $8,$8,0x10",
        "addiu $7,$7,1",
        "or $2,$5,$0",
        "L203d8_20464:",
        "bne $8,$0,L203d8_20430",
        "addiu $5,$5,1",
        "addiu $9,$0,1",
        "beq $7,$9,L203d8_2047c",
        "sll $0,$0,0x0",
        "L203d8_20478:",
        "addiu $2,$0,-1",
        "L203d8_2047c:",
        "jr $31",
        "daddiu $29,$29,16",
        "L203d8_20484:",
        "beq $0,$0,L203d8_2047c",
        "addiu $2,$0,-1",
        "L203d8_2048c:",
        "lhu $10,6($5)",
        "andi $10,$10,0x1",
        "bne $10,$0,L203d8_203fc",
        "andi $10,$8,0xf",
        "beq $0,$0,L203d8_2041c",
        "xor $8,$8,$2",
        "L203d8_204a4:",
        "ld $11,-32608($28)",
        "lw $11,28736($11)",
        "beq $11,$0,L203d8_204c4",
        "sd $31,0($29)",
        "ld $4,-32624($28)",
        "jal fn_569cc",
        "daddiu $4,$4,28376",
        "ld $31,0($29)",
        "L203d8_204c4:",
        "beq $0,$0,L203d8_2047c",
        "addiu $2,$0,4",
        "L203d8_204cc:",
        "beq $0,$0,L203d8_2047c",
        "or $2,$0,$0",
        ".set pop",
    )
}

/// 0x20b84: `(code, port)`: decodes the top two bits (0x40 or 0x80) and the low nibbles of a status byte and prints a description of them through 0x4cf50, 0x3aaf0 and 0x581b4 with the strings of the PROM's data.
#[unsafe(naked)]
#[unsafe(export_name = "rb_fn_20b84")]
#[unsafe(link_section = ".text.fn_20b84")]
pub unsafe extern "C" fn decode_port_code() {
    naked_asm!(
        ".set push",
        ".set noreorder",
        ".set noat",
        "daddiu $29,$29,-32",
        "sd $17,8($29)",
        "addiu $1,$0,64",
        "andi $6,$4,0xc0",
        "or $17,$4,$0",
        "sd $16,0($29)",
        "or $16,$5,$0",
        "beq $6,$1,L20b84_20c44",
        "sd $31,16($29)",
        "addiu $2,$0,128",
        "beq $6,$2,L20b84_20bd8",
        "or $4,$5,$0",
        "ld $5,-32624($28)",
        "or $6,$17,$0",
        "jal fn_581b4",
        "daddiu $5,$5,28568",
        "ld $31,16($29)",
        "L20b84_20bc8:",
        "ld $16,0($29)",
        "ld $17,8($29)",
        "jr $31",
        "daddiu $29,$29,32",
        "L20b84_20bd8:",
        "ld $5,-32624($28)",
        "or $4,$16,$0",
        "jal fn_4cf50",
        "daddiu $5,$5,28560",
        "sra $4,$17,0x4",
        "L20b84_20bec:",
        "addiu $5,$0,1",
        "andi $4,$4,0x3",
        "beq $5,$4,L20b84_20c5c",
        "addiu $6,$0,2",
        "beq $4,$6,L20b84_20c74",
        "andi $4,$17,0xf",
        "L20b84_20c04:",
        "addiu $7,$0,1",
        "beq $7,$4,L20b84_20c8c",
        "addiu $8,$0,2",
        "beq $4,$8,L20b84_20c30",
        "ld $5,-32624($28)",
        "ld $5,-32624($28)",
        "or $4,$16,$0",
        "jal fn_3aaf0",
        "daddiu $5,$5,28616",
        "beq $0,$0,L20b84_20bc8",
        "ld $31,16($29)",
        "L20b84_20c30:",
        "or $4,$16,$0",
        "jal fn_3aaf0",
        "daddiu $5,$5,28612",
        "beq $0,$0,L20b84_20bc8",
        "ld $31,16($29)",
        "L20b84_20c44:",
        "ld $5,-32624($28)",
        "or $4,$16,$0",
        "jal fn_4cf50",
        "daddiu $5,$5,28552",
        "beq $0,$0,L20b84_20bec",
        "sra $4,$17,0x4",
        "L20b84_20c5c:",
        "ld $5,-32624($28)",
        "or $4,$16,$0",
        "jal fn_3aaf0",
        "daddiu $5,$5,28584",
        "beq $0,$0,L20b84_20c04",
        "andi $4,$17,0xf",
        "L20b84_20c74:",
        "ld $5,-32624($28)",
        "or $4,$16,$0",
        "jal fn_3aaf0",
        "daddiu $5,$5,28600",
        "beq $0,$0,L20b84_20c04",
        "andi $4,$17,0xf",
        "L20b84_20c8c:",
        "ld $5,-32624($28)",
        "or $4,$16,$0",
        "jal fn_3aaf0",
        "daddiu $5,$5,28608",
        "beq $0,$0,L20b84_20bc8",
        "ld $31,16($29)",
        ".set pop",
    )
}

/// 0x21dac: `(i)`: the low byte of word `i` (below 16) of a table at 0x5d1f0 in the PROM's data, 240 when `i` is 16 or more.
#[unsafe(naked)]
#[unsafe(export_name = "rb_fn_21dac")]
#[unsafe(link_section = ".text.fn_21dac")]
pub unsafe extern "C" fn table_byte_a() {
    naked_asm!(
        ".set push",
        ".set noreorder",
        ".set noat",
        "slti $1,$4,16",
        "dsll $5,$4,0x2",
        "ld $3,-32584($28)",
        "beq $1,$0,L21dac_21dd8",
        "addiu $2,$0,240",
        "daddu $3,$3,$5",
        "lui $2,0x5",
        "ori $2,$2,0xd1f0",
        "daddu $2,$2,$3",
        "lw $2,0($2)",
        "andi $2,$2,0xff",
        "L21dac_21dd8:",
        "jr $31",
        "sll $0,$0,0x0",
        ".set pop",
    )
}

/// 0x21de0: `(i)`: as 0x21dac for the table at 0x5d230.
#[unsafe(naked)]
#[unsafe(export_name = "rb_fn_21de0")]
#[unsafe(link_section = ".text.fn_21de0")]
pub unsafe extern "C" fn table_byte_b() {
    naked_asm!(
        ".set push",
        ".set noreorder",
        ".set noat",
        "slti $1,$4,16",
        "dsll $5,$4,0x2",
        "ld $3,-32584($28)",
        "beq $1,$0,L21de0_21e0c",
        "addiu $2,$0,240",
        "daddu $3,$3,$5",
        "lui $2,0x5",
        "ori $2,$2,0xd230",
        "daddu $2,$2,$3",
        "lw $2,0($2)",
        "andi $2,$2,0xff",
        "L21de0_21e0c:",
        "jr $31",
        "sll $0,$0,0x0",
        ".set pop",
    )
}

/// 0x21e14: `(topo, v)`: appends a record to the list: when the counts at +4 and +8 differ, clears a 328-byte record, sets its byte +0 to 2, half +2 to -1, doubleword +8 to `v`, fills its sixteen-byte entries and mask words, and steps the counts at +8 and +20; else returns -1.
#[unsafe(naked)]
#[unsafe(export_name = "rb_fn_21e14")]
#[unsafe(link_section = ".text.fn_21e14")]
pub unsafe extern "C" fn append_record() {
    naked_asm!(
        ".set push",
        ".set noreorder",
        ".set noat",
        "daddiu $29,$29,-32",
        "sd $5,0($29)",
        "lw $2,8($4)",
        "lw $1,4($4)",
        "sd $31,16($29)",
        "sd $17,8($29)",
        "or $17,$4,$0",
        "bne $1,$2,L21e14_21e40",
        "sd $16,24($29)",
        "beq $0,$0,L21e14_21ee0",
        "addiu $2,$0,-1",
        "L21e14_21e40:",
        "dsll $16,$2,0x9",
        "addiu $6,$0,328",
        "daddu $16,$4,$16",
        "or $5,$0,$0",
        "daddiu $16,$16,32",
        "jal fn_47364",
        "or $4,$16,$0",
        "addiu $9,$0,-1",
        "sh $9,2($16)",
        "addiu $24,$0,2",
        "sb $24,0($16)",
        "addiu $4,$0,255",
        "ld $25,0($29)",
        "daddiu $8,$16,96",
        "or $2,$16,$0",
        "sd $25,8($16)",
        "L21e14_21e80:",
        "daddiu $2,$2,16",
        "sb $4,18($2)",
        "bne $2,$8,L21e14_21e80",
        "sh $9,16($2)",
        "or $5,$16,$0",
        "lui $2,0xff",
        "daddiu $8,$16,64",
        "ld $31,16($29)",
        "ori $2,$2,0xffff",
        "L21e14_21ea4:",
        "daddiu $5,$5,4",
        "bne $5,$8,L21e14_21ea4",
        "sw $2,128($5)",
        "or $4,$16,$0",
        "daddiu $5,$16,128",
        "ld $16,24($29)",
        "L21e14_21ebc:",
        "daddiu $4,$4,4",
        "bne $4,$5,L21e14_21ebc",
        "sw $2,192($4)",
        "lw $2,8($17)",
        "lw $3,20($17)",
        "addiu $4,$2,1",
        "sw $4,8($17)",
        "addiu $3,$3,1",
        "sw $3,20($17)",
        "L21e14_21ee0:",
        "ld $17,8($29)",
        "jr $31",
        "daddiu $29,$29,32",
        ".set pop",
    )
}

/// 0x21eec: `(topo, v)`: the index of the first type-2 record whose doubleword at +40 equals `v`, or -1.
#[unsafe(naked)]
#[unsafe(export_name = "rb_fn_21eec")]
#[unsafe(link_section = ".text.fn_21eec")]
pub unsafe extern "C" fn find_router_index() {
    naked_asm!(
        ".set push",
        ".set noreorder",
        ".set noat",
        "lw $10,8($4)",
        "addiu $9,$0,2",
        "blez $10,L21eec_21f38",
        "or $2,$0,$0",
        "dsll $8,$10,0x9",
        "beq $0,$0,L21eec_21f18",
        "daddu $8,$8,$4",
        "L21eec_21f08:",
        "daddiu $4,$4,512",
        "L21eec_21f0c:",
        "sltu $10,$4,$8",
        "beq $10,$0,L21eec_21f38",
        "addiu $2,$2,1",
        "L21eec_21f18:",
        "lbu $11,32($4)",
        "bne $9,$11,L21eec_21f08",
        "sll $0,$0,0x0",
        "ld $12,40($4)",
        "bne $12,$5,L21eec_21f0c",
        "daddiu $4,$4,512",
        "beq $0,$0,L21eec_21f3c",
        "sll $0,$0,0x0",
        "L21eec_21f38:",
        "addiu $2,$0,-1",
        "L21eec_21f3c:",
        "jr $31",
        "sll $0,$0,0x0",
        ".set pop",
    )
}

/// 0x228f0: `(log, p)`: stores a 24-byte entry (a word and two doublewords from `p`) at the log's next slot and steps the slot byte; when it reaches the byte at +1 it prints through 0x57844.
#[unsafe(naked)]
#[unsafe(export_name = "rb_fn_228f0")]
#[unsafe(link_section = ".text.fn_228f0")]
pub unsafe extern "C" fn store_log_entry() {
    naked_asm!(
        ".set push",
        ".set noreorder",
        ".set noat",
        "lbu $13,0($4)",
        "dsll $12,$13,0x2",
        "dsubu $12,$12,$13",
        "dsll $12,$12,0x3",
        "lw $11,0($5)",
        "daddu $12,$4,$12",
        "sw $11,8($12)",
        "lbu $10,0($4)",
        "dsll $9,$10,0x2",
        "dsubu $9,$9,$10",
        "dsll $9,$9,0x3",
        "ld $8,8($5)",
        "daddu $9,$4,$9",
        "sd $8,16($9)",
        "lbu $6,0($4)",
        "dsll $7,$6,0x2",
        "dsubu $7,$7,$6",
        "ld $3,16($5)",
        "dsll $5,$7,0x3",
        "addiu $6,$6,1",
        "sb $6,0($4)",
        "daddu $5,$4,$5",
        "sd $3,24($5)",
        "lbu $2,0($4)",
        "lbu $1,1($4)",
        "daddiu $29,$29,-16",
        "sd $31,0($29)",
        "beq $1,$2,L228f0_2296c",
        "sb $2,0($4)",
        "L228f0_22964:",
        "jr $31",
        "daddiu $29,$29,16",
        "L228f0_2296c:",
        "ld $4,-32624($28)",
        "addiu $5,$0,256",
        "jal fn_57844",
        "daddiu $4,$4,24456",
        "beq $0,$0,L228f0_22964",
        "ld $31,0($29)",
        ".set pop",
    )
}

/// 0x23504: decodes the 64-bit status word `w` of a link into the record: bytes at +9 to +12, and the flag bits of the word at +4
/// (bits 16, 18, 19, 21, 23, 48, 51, 52 and, when the part is not a router, 53).
#[inline(never)]
#[unsafe(export_name = "rb_fn_23504")]
#[unsafe(link_section = ".text.ovf.fn_23504")]
pub unsafe extern "C" fn decode_link_status(rec: u64, w: u64) {
    unsafe {
        wr8(rec + 12, (w >> 56) as u8);
        wr8(rec + 10, (w >> 32) as u8);
        wr8(rec + 9, (w >> 24) as u8);
        wr8(rec + 11, ((w >> 40) & 0xf) as u8);
        let or = |bit: u64, add: u32| {
            if w & (1 << bit) != 0 {
                wr32(rec + 4, rd32(rec + 4) | add);
            }
        };
        or(16, 0x10_0000);
        or(21, 0x20_0000);
        or(18, 0x80_0000);
        or(19, 0x100_0000);
        or(23, 0x40_0000);
        or(48, 0x800_0000);
        or(51, 0x1000_0000);
        or(52, 0x2000_0000);
        if w & (1 << 53) != 0 {
            let v = names::get_f0();
            if (v << 7) as i64 >= 0 {
                wr32(rec + 4, 0x4001_0000 | rd32(rec + 4));
            }
        }
    }
}

/// 0x23664: appends a 512-byte entry holding `v` to the table (count at +8, capacity at +4, entries from +32). Gives its index,
/// or -1 when the table is full.
#[inline(never)]
#[unsafe(export_name = "rb_fn_23664")]
#[unsafe(link_section = ".text.ovf.fn_23664")]
pub unsafe extern "C" fn add_table_entry(tbl: u64, v: u64) -> i64 {
    unsafe {
        let count = rd32(tbl + 8) as i32 as i64;
        if rd32(tbl + 4) as i32 as i64 == count {
            return -1;
        }
        let e = tbl.wrapping_add((count as u64) << 9).wrapping_add(32);
        names::memset(e, 0, 232);
        wr16(e + 2, 0xffff);
        wr16(e + 16, 0xffff);
        wr8(e, 1);
        wr8(e + 18, 255);
        wr64(e + 32, v);
        if v == 0 {
            wr32(e + 4, rd32(e + 4) | 0x1_0000);
        }
        let mut p = e;
        loop {
            p += 4;
            wr32(p + 36, 15);
            if p == e + 64 {
                break;
            }
        }
        let mut p = e;
        loop {
            p += 4;
            wr32(p + 100, 15);
            if p == e + 128 {
                break;
            }
        }
        let old = rd32(tbl + 8) as i32;
        wr32(tbl + 8, old.wrapping_add(1) as u32);
        let c = rd32(tbl + 16) as i32;
        wr32(tbl + 16, c.wrapping_add(1) as u32);
        old as i64
    }
}

/// 0x23740: starts a link-discovery record (entry, chip ID, port status) and, with the link up and discovery on, discovers the
/// neighbours (0x23388, 0x2326c). Gives their result, or -1 / 0 when it could not start.
#[inline(never)]
#[unsafe(export_name = "rb_fn_23740")]
#[unsafe(link_section = ".text.ovf.fn_23740")]
pub unsafe extern "C" fn start_discovery(rec: u64, v: u64, flags: u64) -> i64 {
    unsafe {
        let mut work = MaybeUninit::<[u64; 768]>::uninit();
        let w = work.as_mut_ptr() as u64;
        if rd32(FL + 0xdddd0) != 0 {
            names::debug_printf(POOL_C + 26776, flags);
        }
        wr32(rec + 8, 0);
        names::memset(rec + 12, 0, 12);
        if names::add_table_entry(rec, v) < 0 {
            return -1;
        }
        let a = rd64(got!(-30624));
        let b = rd64(got!(-30616));
        wr8(rec + 40, (b >> 48) as u8);
        wr8(rec + 33, ((a >> 4) & 0xf) as u8);
        names::decode_link_status(rec + 32, rd64(got!(-30608)));
        if names::link_is_up() == 0 {
            names::console_printf(POOL_C + 26800);
            return 0;
        }
        if ((names::get_f0() << 1) as i64) < 0 {
            names::console_printf(POOL_C + 26832);
            return 0;
        }
        names::ring_clear(w);
        let r = names::identify_neighbour(rec, 0, 0, 0, w, flags);
        if r < 0 {
            wr32(rec + 8, 1);
            return r;
        }
        let r = names::discover_neighbour_chain(rec, w, flags);
        if r < 0 {
            wr32(rec + 8, 1);
        }
        r
    }
}

/// 0x24008: `(i)`: for `i` from -10 to 0 jumps to the routine the table at the PROM's gp-32576 holds for `i`+10, with the object at gp-32592+27592 in `v0`;
/// otherwise gives the object at gp-32592+27768.
#[unsafe(naked)]
#[unsafe(export_name = "rb_fn_24008")]
#[unsafe(link_section = ".text.fn_24008")]
pub unsafe extern "C" fn vector_error_text() {
    naked_asm!(
        ".set push",
        ".set noreorder",
        ".set noat",
        "addiu $3,$4,10",
        "ld $2,-32576($28)",
        "sltiu $4,$3,11",
        "dsll $3,$3,0x3",
        "beq $4,$0,2f",
        "daddu $2,$2,$3",
        "ld $4,0($2)",
        "ld $2,-32592($28)",
        "jr $4",
        "daddiu $2,$2,27592",
        "2:",
        "ld $2,-32592($28)",
        "daddiu $2,$2,27768",
        ".global rb_fn_24008_at_30",
        "rb_fn_24008_at_30:",
        "jr $31",
        "sll $0,$0,0x0",
        ".set pop",
    )
}

/// 0x24040: gives the address of the text `No error` (the doubleword at gp-32624 plus 32336).
#[inline(never)]
#[unsafe(export_name = "rb_fn_24040")]
#[unsafe(link_section = ".text.fn_24040")]
pub unsafe extern "C" fn vector_text_none() -> u64 {
    g!(-32624) + 32336
}

/// 0x2404c: gives the address of the text `Hardware error` (the doubleword at gp-32592 plus 27520).
#[inline(never)]
#[unsafe(export_name = "rb_fn_2404c")]
#[unsafe(link_section = ".text.fn_2404c")]
pub unsafe extern "C" fn vector_text_hardware_error() -> u64 {
    g!(-32592) + 27520
}

/// 0x24058: gives the address of the text `Extra response(s)` (the same doubleword plus 27536).
#[inline(never)]
#[unsafe(export_name = "rb_fn_24058")]
#[unsafe(link_section = ".text.fn_24058")]
pub unsafe extern "C" fn vector_text_extra_responses() -> u64 {
    g!(-32592) + 27536
}

/// 0x24064: gives the address of the text `Reply parameters mismatch` (the doubleword at gp-32592 plus 27560).
#[inline(never)]
#[unsafe(export_name = "rb_fn_24064")]
#[unsafe(link_section = ".text.fn_24064")]
pub unsafe extern "C" fn vector_text_reply_mismatch() -> u64 {
    g!(-32592) + 27560
}

/// 0x24070: gives the address of the text `Command error response` (the doubleword at gp-32592 plus 27616).
#[inline(never)]
#[unsafe(export_name = "rb_fn_24070")]
#[unsafe(link_section = ".text.fn_24070")]
pub unsafe extern "C" fn vector_text_command_error() -> u64 {
    g!(-32592) + 27616
}

/// 0x2407c: gives the address of the text `Protection error response` (the doubleword at gp-32592 plus 27640).
#[inline(never)]
#[unsafe(export_name = "rb_fn_2407c")]
#[unsafe(link_section = ".text.fn_2407c")]
pub unsafe extern "C" fn vector_text_protection_error() -> u64 {
    g!(-32592) + 27640
}

/// 0x24088: gives the address of the text `Vector response timeout` (the doubleword at gp-32592 plus 27672).
#[inline(never)]
#[unsafe(export_name = "rb_fn_24088")]
#[unsafe(link_section = ".text.fn_24088")]
pub unsafe extern "C" fn vector_text_response_timeout() -> u64 {
    g!(-32592) + 27672
}

/// 0x24094: gives the address of the text `Invalid vector` (the doubleword at gp-32592 plus 27696).
#[inline(never)]
#[unsafe(export_name = "rb_fn_24094")]
#[unsafe(link_section = ".text.fn_24094")]
pub unsafe extern "C" fn vector_text_invalid_vector() -> u64 {
    g!(-32592) + 27696
}

/// 0x240a0: gives the address of the text `Timed out locking router` (the doubleword at gp-32592 plus 27712).
#[inline(never)]
#[unsafe(export_name = "rb_fn_240a0")]
#[unsafe(link_section = ".text.fn_240a0")]
pub unsafe extern "C" fn vector_text_lock_timeout() -> u64 {
    g!(-32592) + 27712
}

/// 0x240ac: gives the address of the text `Invalid vector request` (the doubleword at gp-32592 plus 27744).
#[inline(never)]
#[unsafe(export_name = "rb_fn_240ac")]
#[unsafe(link_section = ".text.fn_240ac")]
pub unsafe extern "C" fn vector_text_invalid_request() -> u64 {
    g!(-32592) + 27744
}

/// 0x25b38: `(blk, link, buf)`: writes into `buf` the name of the entry the halfword at `link` (+2: the port) points to: `Not connected`
/// for a negative index, `Entry %d Hub %lx` for a hub entry, `Entry %d Router %lx port %d` for the others. Gives `buf`.
#[inline(never)]
#[unsafe(export_name = "rb_fn_25b38")]
#[unsafe(link_section = ".text.fn_25b38")]
pub unsafe extern "C" fn link_name(blk: u64, link: u64, buf: u64) -> u64 {
    unsafe {
        let pool = g!(-32544);
        let idx = rd16(link) as i16 as i64;
        if idx < 0 {
            names::format_string(buf, pool + 25888);
            return buf;
        }
        let e = blk + ((idx as u64) << 9);
        if rd8(e + 32) == 1 {
            names::format_string(buf, pool + 25904, idx as u64, rd64(e + 64));
        } else {
            let port = rd8(link + 2) as u64;
            names::format_string(buf, pool + 25928, idx as u64, rd64(e + 40), port);
        }
        buf
    }
}

/// 0x25bd0: `(node, flags)`: prints the topology heading for a node and dumps its table (0x4e888, through the PROM's own print routine).
/// Bit 1 of `flags` asks for the summary when the variable 0x32560 reads holds a `v`; bit 0 names the node by 0x32cbc, else it is the
/// local one.
#[inline(never)]
#[unsafe(export_name = "rb_fn_25bd0")]
#[unsafe(link_section = ".text.ovf.fn_25bd0")]
pub unsafe extern "C" fn dump_topology(node: u64, flags: u64) {
    unsafe {
        let mut frame = MaybeUninit::<[u64; 6]>::uninit();
        asm!("/* {0} */", in(reg) frame.as_mut_ptr(), options(nostack));
        let sp = frame.as_mut_ptr() as u64;
        let mut summary = 0u64;
        if flags & 2 != 0 {
            names::pop_bytes_to_buffer(node, sp);
            summary = (names::find_char(sp, 118) != 0) as u64;
        }
        let n = if flags & 1 != 0 { names::pop_word(node) } else { names::node_number_5ac1c() };
        let id = n as i16 as i64 as u64;
        names::console_printf(g!(-32552) + 12616, id);
        names::dump_table_4e888((id << 32) | g!(-30584), g!(-32560), summary);
    }
}

/// 0x2df18: bit 29 of the Hub's network-interface status, the local link's up bit. The wait loops poll it, so
/// its instruction count is SGI's.
#[unsafe(naked)]
#[unsafe(export_name = "rb_fn_2df18")]
#[unsafe(link_section = ".text.fn_2df18")]
pub unsafe extern "C" fn link_is_up() -> u64 {
    naked_asm!(
        ".set push\n .set noreorder",
        "ld $2, -30624($gp)",
        "ld $2, 0($2)",
        "dsra $2, $2, 29",
        "jr $31",
        "andi $2, $2, 1",
        ".set pop",
    )
}

/// 0x3b844: `(blk, key)`: walks the table's entries. A hub (kind 1) whose byte +40 equals `key`, with bit 31 of its flag word clear, a neighbour (+48) and
/// bit 1 of byte +51 clear, goes to 0x3b6d0 with its own base and the neighbour's. A router (kind 2) whose byte +161 equals `key` goes through its six
/// port records (16 bytes apart from its own base, a neighbour halfword at +64 and flags at +67): a neighbour that is a hub with bit 31 clear goes to 0x3b564
/// and one that is a router to 0x3b094, with the port's number, and one of another kind prints a line. Gives 0.
#[inline(never)]
#[unsafe(export_name = "rb_fn_3b844")]
#[unsafe(link_section = ".text.ovf.fn_3b844")]
pub unsafe extern "C" fn walk_links(blk: u64, key: u64) -> i64 {
    unsafe {
        let mut i = 0i64;
        let mut count = rd32(blk + 8) as i32 as i64;
        let mut e = blk;
        while i < count {
            let kind = rd8(e + 32);
            if kind == 1 {
                let b = rd8(e + 40) as u64;
                let nb = rd16(e + 48) as i16 as i64;
                if key == b && rd32(e + 36) & 0x8000_0000 == 0 && nb != -1 && rd8(e + 51) & 2 == 0 {
                    names::connect_hub_port(e + 32, blk + ((nb as u64) << 9) + 32);
                }
            } else if kind == 2 && key == rd8(e + 161) as u64 {
                let mut port = 1u64;
                let mut p = e;
                while p != e + 96 {
                    let nb = rd16(p + 64) as i16 as i64;
                    if nb != -1 && rd8(p + 67) & 2 == 0 {
                        let n = blk + ((nb as u64) << 9);
                        match rd8(n + 32) {
                            1 => {
                                if rd32(n + 36) & 0x8000_0000 == 0 {
                                    names::connect_router_ports_to_hub(blk, e + 32, n + 32, port);
                                }
                            }
                            2 => names::connect_router_port_to_router(blk, e + 32, n + 32, port),
                            _ => {
                                names::console_printf(g!(-31200) + 24024);
                            }
                        }
                    }
                    p += 16;
                    port += 1;
                }
            }
            count = rd32(blk + 8) as i32 as i64;
            i += 1;
            e += 512;
        }
        0
    }
}

/// 0x3cdb4: `(blk, idx)`: sets bit 1 of byte +51 of the entry when byte +40 of the entry that its halfword +48 names differs from its own.
#[inline(never)]
#[unsafe(export_name = "rb_fn_3cdb4")]
#[unsafe(link_section = ".text.fn_3cdb4")]
pub unsafe extern "C" fn mark_mismatch(blk: u64, idx: u64) {
    unsafe {
        let e = blk + (idx << 9);
        let m = blk + (((rd16(e + 48) as i16 as i64) << 9) as u64);
        if rd8(e + 40) != rd8(m + 40) {
            wr8(e + 51, rd8(e + 51) | 2);
        }
    }
}

/// 0x46b84: `(blk, from, to, flag)`: the routing lookup (0x1dad4), with the answers for `from` zero and `flag` zero kept in a
/// table of 1024 doublewords (all ones means not yet known) that the first call creates in the node's RAM.
#[inline(never)]
#[unsafe(export_name = "rb_fn_46b84")]
#[unsafe(link_section = ".text.fn_46b84")]
pub unsafe extern "C" fn route_lookup_cached(blk: u64, from: u64, to: u64, flag: u64) -> i64 {
    unsafe {
        let mut pad = MaybeUninit::<[u64; 0]>::uninit();
        asm!("/* {0} */", in(reg) pad.as_mut_ptr(), options(nostack));
        let cell = k!(0xc000_0000_1fcc_4cc8) + 28728;
        if rd64(cell) == 0 {
            let base = (k!(0x9600_0000_0000_0000) + (names::node_number_5ac1c() << 32)) | 0x1c0_0000;
            wr64(cell, base);
            // SGI's three-instruction fill loop (the store in the branch's delay slot): the table is filled while the Hub's counter runs.
            asm!(
                ".set push",
                ".set noreorder",
                "1:",
                "daddiu {p}, {p}, 8",
                "bne {p}, {end}, 1b",
                "sd {v}, -8({p})",
                ".set pop",
                p = inout(reg) base => _,
                end = in(reg) base + 8192,
                v = in(reg) u64::MAX,
                options(nostack),
            );
        }
        let table = (k!(0x9600_0000_0000_0000) + (names::node_number_5ac1c() << 32)) | 0x1c0_0000;
        wr64(cell, table);
        if from != 0 || flag != 0 {
            return names::find_route(blk, from, to, flag);
        }
        if to == 0 {
            return -1;
        }
        if to >= 1024 {
            names::debug_printf(g!(-31104) + 26872, from, to);
            return names::find_route(blk, from, to, flag);
        }
        let hit = rd64(table + to * 8);
        if hit != u64::MAX {
            return hit as i64;
        }
        let r = names::find_route(blk, from, to, flag);
        wr64(rd64(cell) + to * 8, r as u64);
        r
    }
}

/// 0x470a0: `(nasid)`: 0 when the widget 0 probe fails. Otherwise reads a register of the neighbour (0x53954) chosen by the slot
/// identity (0x5485c twice: bit 0 of the first, the high nibble of the second, 5 meaning a Router) and gives 1 when that read fails.
#[inline(never)]
#[unsafe(export_name = "rb_fn_470a0")]
#[unsafe(link_section = ".text.fn_470a0")]
pub unsafe extern "C" fn probe_neighbour(nasid: u64) -> u64 {
    unsafe {
        let mut out = 0u64;
        let outp = &mut out as *mut u64 as u64;
        if names::probe_widget0(nasid) == 0 {
            return 0;
        }
        let low = names::node_slot_id(nasid) & 1;
        let ident = names::node_slot_id(nasid);
        let a;
        if ident & 0xf0 == 0x50 {
            if names::hub_block_read_local(0, 0, k!(0x60_0000), outp) < 0 {
                return 1;
            }
            if rd64(outp) & 0xf == 0 {
                return 0;
            }
            a = if low != 0 { 4 } else { 5 };
        } else {
            a = names::or_in_at_nibble_run(6, if low != 0 { 5 } else { 4 });
        }
        (names::hub_block_read_local(a, 0, k!(0x60_0100), outp) < 0) as u64
    }
}

/// 0x47174: waits up to a second for the local link, runs the discovery (0x23740) on the block at 0x1b00000 of the node's RAM and
/// prints what it found. Gives the discovery's result.
#[inline(never)]
#[unsafe(export_name = "rb_fn_47174")]
#[unsafe(link_section = ".text.ovf.fn_47174")]
pub unsafe extern "C" fn discover_neighbours(flags: u64) -> i64 {
    unsafe {
        let ni = rd64(NI_LINK) & (u64::MAX >> 16);
        let t0 = names::usec_now();
        let deadline = t0.wrapping_add(1_000_000);
        let mut now = names::usec_now();
        while now < deadline {
            if names::link_is_up() != 0 {
                break;
            }
            now = names::usec_now();
        }
        if now >= deadline {
            names::console_printf(POOL_C + 2296);
        }
        let blk = (names::node_number_5ac1c() << 32) | 0xa800_0000_0000_0000 | 0x1b0_0000;
        wr32(blk + 24, 0);
        wr32(blk + 4, 1663);
        wr32(blk, 0x5043_4647);
        let t2 = names::usec_now();
        let r = names::start_discovery(blk, ni, flags);
        if r < 0 {
            let code = names::error_code_text(156);
            names::report_diag_failure(POOL_C + 2328, 156, code);
            names::debug_printf(POOL_C + 2344);
            return r;
        }
        let t3 = names::usec_now();
        names::console_printf(POOL_C + 2392);
        let routers = rd32(blk + 20) as i32 as i64 as u64;
        let hubs = rd32(blk + 16) as i32 as i64 as u64;
        let objects = rd32(blk + 8) as i32 as i64 as u64;
        names::console_printf(POOL_C + 2400, objects, hubs, routers, t3.wrapping_sub(t2));
        r
    }
}

/// 0x4a308: runs the link walk 0x3b844 and the router passes 0x3ba14, 0x3bb24, 0x3bb8c and 0x3c248. SGI's instructions: the rebuild assembles to SGI's
/// bytes.
#[unsafe(naked)]
#[unsafe(export_name = "rb_fn_4a308")]
#[unsafe(link_section = ".text.fn_4a308")]
pub unsafe extern "C" fn link_pass(blk: u64, a1: u64) -> i64 {
    naked_asm!(
        ".set push",
        ".set noreorder",
        ".set noat",
        "daddiu $29,$29,-112",
        "sd $31,48($29)",
        "sd $16,56($29)",
        "sd $17,64($29)",
        "sd $18,72($29)",
        "sd $21,80($29)",
        "sd $22,88($29)",
        "sd $23,16($29)",
        "lw $8,8($4)",
        "sd $20,24($29)",
        "or $20,$4,$0",
        "or $23,$5,$0",
        "sd $19,8($29)",
        "or $19,$0,$0",
        "blez $8,L4a308_4a3f0",
        "sd $30,96($29)",
        "or $16,$4,$0",
        "addiu $22,$0,2",
        "lui $10,0x8000",
        "addiu $21,$0,1",
        "daddiu $18,$4,96",
        "addiu $30,$0,-1",
        "daddiu $17,$4,32",
        "dsrl $30,$30,0x18",
        "addiu $9,$0,-53",
        "beq $0,$0,L4a308_4a3a8",
        "dsll32 $9,$9,0x19",
        "L4a308_4a374:",
        "lbu $31,40($16)",
        "bne $23,$31,L4a308_4a390",
        "sll $0,$0,0x0",
        "lw $1,36($16)",
        "and $1,$10,$1",
        "beq $1,$0,L4a308_4a430",
        "sll $0,$0,0x0",
        "L4a308_4a390:",
        "addiu $19,$19,1",
        "slt $2,$19,$8",
        "daddiu $17,$17,512",
        "daddiu $18,$18,512",
        "beq $2,$0,L4a308_4a3f0",
        "daddiu $16,$16,512",
        "L4a308_4a3a8:",
        "lbu $7,32($16)",
        "beq $7,$21,L4a308_4a374",
        "sll $0,$0,0x0",
        "bne $7,$22,L4a308_4a390",
        "sll $0,$0,0x0",
        "lhu $3,38($16)",
        "andi $3,$3,0x1",
        "bne $3,$0,L4a308_4a390",
        "or $4,$20,$0",
        "or $5,$17,$0",
        "jal fn_3c248",
        "or $6,$0,$0",
        "lui $10,0x8000",
        "addiu $9,$0,-53",
        "beq $2,$0,L4a308_4a520",
        "dsll32 $9,$9,0x19",
        "beq $0,$0,L4a308_4a390",
        "lw $8,8($20)",
        "L4a308_4a3f0:",
        "ld $30,96($29)",
        "ld $22,88($29)",
        "ld $21,80($29)",
        "ld $19,8($29)",
        "ld $18,72($29)",
        "ld $17,64($29)",
        "or $4,$20,$0",
        "ld $16,56($29)",
        "jal fn_3b844",
        "or $5,$23,$0",
        "ld $31,48($29)",
        "or $2,$0,$0",
        "ld $23,16($29)",
        "ld $20,24($29)",
        "jr $31",
        "daddiu $29,$29,112",
        "L4a308_4a430:",
        "lh $7,34($16)",
        "dsll32 $7,$7,0x0",
        "daddu $5,$9,$7",
        "ori $6,$5,0x2000",
        "ld $6,72($6)",
        "and $6,$6,$30",
        "or $5,$5,$6",
        "lw $5,20($5)",
        "daddu $4,$5,$7",
        "beq $5,$0,L4a308_4a518",
        "and $4,$30,$4",
        "or $4,$9,$4",
        "L4a308_4a460:",
        "bne $4,$0,L4a308_4a494",
        "sd $4,0($29)",
        "beq $0,$0,L4a308_4a510",
        "sll $0,$0,0x0",
        "L4a308_4a470:",
        "dsrl32 $5,$4,0x0",
        "andi $5,$5,0xff",
        "dsll32 $5,$5,0x0",
        "daddu $5,$7,$5",
        "and $5,$30,$5",
        "or $5,$9,$5",
        "L4a308_4a488:",
        "or $4,$5,$0",
        "beq $5,$0,L4a308_4a50c",
        "sd $5,0($29)",
        "L4a308_4a494:",
        "lbu $7,5($4)",
        "addiu $6,$0,17",
        "beq $6,$7,L4a308_4a4b8",
        "sll $0,$0,0x0",
        "lw $7,0($4)",
        "bne $7,$0,L4a308_4a470",
        "or $5,$0,$0",
        "beq $0,$0,L4a308_4a488",
        "sll $0,$0,0x0",
        "L4a308_4a4b8:",
        "jal fn_3bb8c",
        "ld $5,64($16)",
        "jal fn_3bb24",
        "ld $4,0($29)",
        "ld $4,0($29)",
        "addiu $9,$0,-53",
        "lw $7,0($4)",
        "dsrl32 $5,$4,0x0",
        "dsll32 $9,$9,0x19",
        "andi $5,$5,0xff",
        "lui $10,0x8000",
        "lbu $8,40($16)",
        "dsll32 $5,$5,0x0",
        "sb $8,16($4)",
        "beq $7,$0,L4a308_4a5c4",
        "daddu $5,$7,$5",
        "and $5,$30,$5",
        "or $5,$9,$5",
        "L4a308_4a500:",
        "or $4,$5,$0",
        "bne $5,$0,L4a308_4a494",
        "sd $5,0($29)",
        "L4a308_4a50c:",
        "sd $5,0($29)",
        "L4a308_4a510:",
        "beq $0,$0,L4a308_4a390",
        "lw $8,8($20)",
        "L4a308_4a518:",
        "beq $0,$0,L4a308_4a460",
        "or $4,$0,$0",
        "L4a308_4a520:",
        "lbu $6,161($16)",
        "bne $23,$6,L4a308_4a5cc",
        "or $4,$16,$0",
        "beq $0,$0,L4a308_4a5d4",
        "or $5,$0,$0",
        "L4a308_4a534:",
        "addiu $5,$5,1",
        "L4a308_4a538:",
        "daddiu $4,$4,16",
        "beq $4,$18,L4a308_4a5bc",
        "addiu $8,$0,-1",
        "lh $7,64($4)",
        "L4a308_4a548:",
        "dsll $11,$7,0x9",
        "beq $7,$8,L4a308_4a538",
        "daddu $11,$20,$11",
        "lbu $12,32($11)",
        "bne $21,$12,L4a308_4a538",
        "sll $0,$0,0x0",
        "lw $12,36($11)",
        "and $12,$10,$12",
        "bne $12,$0,L4a308_4a538",
        "sll $0,$0,0x0",
        "sd $5,32($29)",
        "beq $5,$0,L4a308_4a534",
        "sd $4,40($29)",
        "ld $5,40($16)",
        "daddiu $6,$29,0",
        "lh $4,34($11)",
        "jal fn_3ba14",
        "or $7,$0,$0",
        "lui $10,0x8000",
        "ld $4,40($29)",
        "ld $5,32($29)",
        "addiu $9,$0,-53",
        "bne $2,$0,L4a308_4a534",
        "dsll32 $9,$9,0x19",
        "ld $12,0($29)",
        "lbu $11,9($12)",
        "ori $11,$11,0x4",
        "beq $0,$0,L4a308_4a534",
        "sb $11,9($12)",
        "L4a308_4a5bc:",
        "beq $0,$0,L4a308_4a390",
        "lw $8,8($20)",
        "L4a308_4a5c4:",
        "beq $0,$0,L4a308_4a500",
        "or $5,$0,$0",
        "L4a308_4a5cc:",
        "beq $0,$0,L4a308_4a390",
        "lw $8,8($20)",
        "L4a308_4a5d4:",
        "addiu $8,$0,-1",
        "beq $0,$0,L4a308_4a548",
        "lh $7,64($4)",
        ".set pop",
    )
}

/// 0x4a5e0: adds meta and HUBless routers ("Adding meta router NIC", "Adding HUBless rtr NIC") and warns when one cannot be added to a node. SGI's
/// instructions: the rebuild assembles to SGI's bytes.
#[unsafe(naked)]
#[unsafe(export_name = "rb_fn_4a5e0")]
#[unsafe(link_section = ".text.fn_4a5e0")]
pub unsafe extern "C" fn add_routers(blk: u64, a1: u64) -> i64 {
    naked_asm!(
        ".set push",
        ".set noreorder",
        ".set noat",
        "daddiu $29,$29,-112",
        "sd $31,72($29)",
        "sd $20,64($29)",
        "sd $18,88($29)",
        "sd $16,80($29)",
        "sd $19,40($29)",
        "lw $7,8($4)",
        "lui $1,0xc000",
        "or $19,$4,$0",
        "sd $22,32($29)",
        "daddiu $1,$1,0",
        "or $22,$5,$0",
        "sd $17,48($29)",
        "or $17,$0,$0",
        "blez $7,L4a5e0_4a794",
        "sd $21,96($29)",
        "or $16,$4,$0",
        "lui $2,0x1fc6",
        "dsll32 $1,$1,0x0",
        "daddiu $2,$2,24552",
        "daddiu $18,$4,32",
        "dadd $1,$1,$2",
        "addiu $20,$0,1",
        "daddiu $3,$1,24360",
        "sd $3,24($29)",
        "addiu $21,$0,2",
        "daddiu $2,$1,24424",
        "sd $2,8($29)",
        "daddiu $1,$1,24392",
        "beq $0,$0,L4a5e0_4a820",
        "sd $1,16($29)",
        "L4a5e0_4a65c:",
        "jal fn_569cc",
        "ld $5,40($16)",
        "or $4,$19,$0",
        "or $5,$17,$0",
        "jal fn_3c2c8",
        "or $6,$22,$0",
        "lw $7,8($19)",
        "L4a5e0_4a678:",
        "addiu $17,$17,1",
        "slt $2,$17,$7",
        "daddiu $18,$18,512",
        "lui $6,0x8000",
        "beq $2,$0,L4a5e0_4a794",
        "daddiu $16,$16,512",
        "lbu $2,32($16)",
        "L4a5e0_4a694:",
        "beq $20,$2,L4a5e0_4a724",
        "sll $0,$0,0x0",
        "L4a5e0_4a69c:",
        "bne $21,$2,L4a5e0_4a678",
        "sll $0,$0,0x0",
        "lhu $3,38($16)",
        "andi $3,$3,0x1",
        "bne $3,$0,L4a5e0_4a65c",
        "ld $4,24($29)",
        "lbu $4,161($16)",
        "bne $22,$4,L4a5e0_4a678",
        "or $4,$19,$0",
        "or $5,$18,$0",
        "jal fn_3c248",
        "or $6,$0,$0",
        "beq $2,$0,L4a5e0_4a7e4",
        "ld $4,16($29)",
        "jal fn_569cc",
        "ld $5,40($16)",
        "jal fn_5ac1c",
        "sll $0,$0,0x0",
        "or $5,$2,$0",
        "or $4,$19,$0",
        "or $6,$18,$0",
        "addiu $7,$0,49",
        "jal fn_3c430",
        "or $8,$22,$0",
        "bne $2,$0,L4a5e0_4a7c0",
        "addiu $5,$0,9",
        "jal fn_5ac1c",
        "sll $0,$0,0x0",
        "ld $4,8($29)",
        "or $6,$2,$0",
        "jal fn_569cc",
        "ld $5,40($16)",
        "beq $0,$0,L4a5e0_4a7dc",
        "sll $0,$0,0x0",
        "L4a5e0_4a724:",
        "lbu $5,40($16)",
        "bne $22,$5,L4a5e0_4a69c",
        "sll $0,$0,0x0",
        "lw $8,36($16)",
        "and $6,$6,$8",
        "bne $6,$0,L4a5e0_4a678",
        "sll $0,$0,0x0",
        "lh $2,48($16)",
        "addiu $9,$0,-1",
        "dsll $11,$2,0x9",
        "beq $2,$9,L4a5e0_4a678",
        "daddu $11,$19,$11",
        "lbu $10,32($11)",
        "bne $21,$10,L4a5e0_4a678",
        "daddiu $6,$11,32",
        "sd $6,56($29)",
        "lb $8,161($11)",
        "addiu $7,$0,49",
        "lh $5,34($16)",
        "or $4,$19,$0",
        "jal fn_3c430",
        "sd $5,0($29)",
        "beq $2,$0,L4a5e0_4a7ec",
        "ld $8,56($29)",
        "lbu $12,129($8)",
        "sb $12,16($2)",
        "beq $0,$0,L4a5e0_4a678",
        "lw $7,8($19)",
        "L4a5e0_4a794:",
        "or $2,$0,$0",
        "L4a5e0_4a798:",
        "ld $22,32($29)",
        "ld $20,64($29)",
        "ld $19,40($29)",
        "ld $16,80($29)",
        "ld $31,72($29)",
        "ld $18,88($29)",
        "ld $17,48($29)",
        "ld $21,96($29)",
        "jr $31",
        "daddiu $29,$29,112",
        "L4a5e0_4a7c0:",
        "lbu $13,161($16)",
        "or $4,$2,$0",
        "jal fn_50320",
        "sb $13,16($2)",
        "lbu $14,2($2)",
        "ori $14,$14,0x40",
        "sb $14,2($2)",
        "L4a5e0_4a7dc:",
        "beq $0,$0,L4a5e0_4a678",
        "lw $7,8($19)",
        "L4a5e0_4a7e4:",
        "beq $0,$0,L4a5e0_4a678",
        "lw $7,8($19)",
        "L4a5e0_4a7ec:",
        "lui $4,0xc000",
        "lui $5,0x1fc6",
        "daddiu $4,$4,0",
        "lbu $6,130($8)",
        "daddiu $5,$5,24552",
        "dsll32 $4,$4,0x0",
        "ld $7,0($29)",
        "dadd $4,$4,$5",
        "lbu $5,5($8)",
        "jal fn_57844",
        "daddiu $4,$4,24296",
        "beq $0,$0,L4a5e0_4a798",
        "addiu $2,$0,-1",
        "L4a5e0_4a820:",
        "lui $6,0x8000",
        "beq $0,$0,L4a5e0_4a694",
        "lbu $2,32($16)",
        ".set pop",
    )
}

/// 0x4abb8: sets up a meta router for an intra-partition reset (0x3c9b4 three times, 0x3cbac, 0x3cd44) and prints "meta_rtr_setup: Unable to setup META-
/// RTR NIC" on a failure. SGI's instructions: the rebuild assembles to SGI's bytes.
#[unsafe(naked)]
#[unsafe(export_name = "rb_fn_4abb8")]
#[unsafe(link_section = ".text.fn_4abb8")]
pub unsafe extern "C" fn meta_router_setup(blk: u64, a1: u64) {
    naked_asm!(
        ".set push",
        ".set noreorder",
        ".set noat",
        "daddiu $29,$29,-96",
        "sd $30,32($29)",
        "sd $23,40($29)",
        "sd $16,48($29)",
        "sd $21,56($29)",
        "sd $31,64($29)",
        "sd $22,72($29)",
        "sd $19,80($29)",
        "lw $2,8($4)",
        "sd $20,16($29)",
        "or $20,$4,$0",
        "sd $17,24($29)",
        "or $17,$0,$0",
        "blez $2,L4abb8_4ad18",
        "sd $18,88($29)",
        "addiu $22,$0,2",
        "daddiu $18,$4,32",
        "lui $30,0xc000",
        "lui $31,0x1fc6",
        "daddiu $30,$30,0",
        "daddiu $31,$31,-8216",
        "dsll32 $30,$30,0x0",
        "or $16,$4,$0",
        "dadd $30,$30,$31",
        "sd $5,8($29)",
        "beq $0,$0,L4abb8_4ac3c",
        "daddiu $30,$30,27984",
        "L4abb8_4ac24:",
        "lw $2,8($20)",
        "L4abb8_4ac28:",
        "addiu $17,$17,1",
        "slt $31,$17,$2",
        "daddiu $18,$18,512",
        "beq $31,$0,L4abb8_4ad18",
        "daddiu $16,$16,512",
        "L4abb8_4ac3c:",
        "lbu $1,32($16)",
        "bne $22,$1,L4abb8_4ac28",
        "sll $0,$0,0x0",
        "lhu $3,38($16)",
        "andi $3,$3,0x1",
        "beq $3,$0,L4abb8_4ac28",
        "or $4,$20,$0",
        "or $5,$18,$0",
        "ld $6,8($29)",
        "jal fn_3cbac",
        "daddiu $7,$29,0",
        "beq $2,$0,L4abb8_4adc4",
        "or $5,$0,$0",
        "or $6,$17,$0",
        "or $7,$0,$0",
        "ld $4,8($29)",
        "sb $4,161($16)",
        "jal fn_46b84",
        "or $4,$20,$0",
        "or $19,$2,$0",
        "or $4,$2,$0",
        "addiu $8,$0,63",
        "addiu $7,$0,1",
        "addiu $6,$0,1",
        "jal fn_3c9b4",
        "addiu $5,$0,63",
        "beq $2,$0,L4abb8_4acbc",
        "addiu $7,$0,2",
        "or $4,$30,$0",
        "jal fn_57844",
        "ld $5,40($16)",
        "addiu $7,$0,2",
        "L4abb8_4acbc:",
        "ld $8,0($29)",
        "addiu $6,$0,1",
        "or $4,$19,$0",
        "jal fn_3c9b4",
        "nor $5,$8,$0",
        "beq $2,$0,L4abb8_4ace0",
        "or $4,$30,$0",
        "jal fn_57844",
        "ld $5,40($16)",
        "L4abb8_4ace0:",
        "addiu $7,$0,2",
        "ld $8,0($29)",
        "addiu $6,$0,2",
        "or $4,$19,$0",
        "jal fn_3c9b4",
        "or $5,$8,$0",
        "beq $2,$0,L4abb8_4ad08",
        "or $4,$30,$0",
        "jal fn_57844",
        "ld $5,40($16)",
        "L4abb8_4ad08:",
        "or $21,$0,$0",
        "addiu $12,$0,1",
        "beq $0,$0,L4abb8_4adcc",
        "or $19,$16,$0",
        "L4abb8_4ad18:",
        "ld $18,88($29)",
        "ld $19,80($29)",
        "ld $22,72($29)",
        "ld $20,16($29)",
        "ld $21,56($29)",
        "ld $16,48($29)",
        "ld $31,64($29)",
        "ld $23,40($29)",
        "or $2,$0,$0",
        "ld $17,24($29)",
        "ld $30,32($29)",
        "jr $31",
        "daddiu $29,$29,96",
        "L4abb8_4ad4c:",
        "lh $23,64($19)",
        "or $4,$20,$0",
        "or $6,$17,$0",
        "jal fn_3cd44",
        "or $5,$23,$0",
        "dsll $9,$23,0x9",
        "dsll $8,$2,0x4",
        "daddu $9,$9,$20",
        "daddu $8,$8,$9",
        "lbu $7,51($8)",
        "addiu $5,$0,-3",
        "and $7,$5,$7",
        "sb $7,51($8)",
        "lbu $6,67($19)",
        "and $5,$5,$6",
        "sb $5,67($19)",
        "L4abb8_4ad8c:",
        "addiu $10,$0,6",
        "addiu $21,$21,1",
        "addiu $12,$0,1",
        "beq $21,$10,L4abb8_4ac24",
        "daddiu $19,$19,16",
        "ld $11,0($29)",
        "L4abb8_4ada4:",
        "sllv $12,$12,$21",
        "and $11,$11,$12",
        "bne $11,$0,L4abb8_4ad4c",
        "sll $0,$0,0x0",
        "lbu $13,67($19)",
        "ori $13,$13,0x2",
        "beq $0,$0,L4abb8_4ad8c",
        "sb $13,67($19)",
        "L4abb8_4adc4:",
        "beq $0,$0,L4abb8_4ac28",
        "lw $2,8($20)",
        "L4abb8_4adcc:",
        "beq $0,$0,L4abb8_4ada4",
        "ld $11,0($29)",
        ".set pop",
    )
}

/// 0x4d320: `(x)`: writes the network interface's port register three times (the old value twice, then the old value with `x` in
/// bits 15:8 and bit 16 clear), each with a barrier before and after and a 20 microsecond wait.
#[inline(never)]
#[unsafe(export_name = "rb_fn_4d320")]
#[unsafe(link_section = ".text.fn_4d320")]
pub unsafe extern "C" fn set_port_field(x: u64) {
    unsafe {
        let ni = k!(0x9200_0000_0160_0000);
        let old = rd64(ni);
        let new = (old & !0x1_ff00u64) | (x << 8);
        let mut v = old;
        let mut next = old;
        let mut i = 0;
        while i != 3 {
            names::barrier();
            wr64(ni, v);
            names::barrier();
            names::spin_delay(20);
            i += 1;
            v = next;
            next = new;
        }
    }
}

/// 0x4d3bc: gives 0 or -1: the coarse protection mode. With bit 21 of the control word clear it reads the variable `force_coarse` (0x58b60,
/// 0x57afc) and prints it when non-zero; a non-zero value, or bit 24 of the control word, sends it on. It prints the mode line and, for each hub
/// entry from index 1 whose flag word has bit 28 clear, the entry, reads the neighbour's port register (0x5a7a0, register 0x600000), puts the entry's
/// halfword +34 in bits 15:8 when bit 16 of the flag word is set, clears bit 17 and writes it back (0x5a854). A failed read or write gives -1.
/// Every exit but the first prints the closing line.
#[inline(never)]
#[unsafe(export_name = "rb_fn_4d3bc")]
#[unsafe(link_section = ".text.fn_4d3bc")]
pub unsafe extern "C" fn set_neighbour_ports() -> i64 {
    unsafe {
        let mut frame = MaybeUninit::<[u64; 9]>::uninit();
        asm!("/* {0} */", in(reg) frame.as_mut_ptr(), options(nostack));
        let sp = frame.as_mut_ptr() as u64;
        let pool = g!(-31104);
        let mut count = 0i64;
        let mut go = false;
        if (names::get_f0() << 10) as i64 >= 0 {
            let node = names::node_number_5ac1c();
            names::env_lookup(node, pool + 9728, sp, 0, 0);
            count = names::strtoul(sp, 0, 0) as u32 as i32 as i64;
            if count != 0 {
                names::console_printf(pool + 9744, count as u64);
                go = true;
            }
        }
        if !go && (names::get_f0() << 39) as i64 >= 0 {
            return 0;
        }
        names::console_printf(pool + 9776);
        let blk = (names::node_number_5ac1c() << 32) | k!(0xa800_0000_01b0_0000);
        let ni = k!(0x9200_0000_0160_0000);
        let reg = rd64(ni) & k!(!0x2_0000u64);
        wr64(sp + 64, reg);
        wr64(ni, reg);
        let r: i64 = 'run: {
        if lw(blk + 8) >= 2 {
            let mut i = 1u64;
            let mut e = blk + 512;
            loop {
                if rd8(e + 32) as u64 == k!(1) && rd32(e + 36) as u64 & k!(0x1000_0000) == 0 {
                    names::debug_printf(pool + 9816, i, rd64(e + 64), rd16(e + 34) as i16 as i64 as u64);
                    if names::vector_read_register(blk, i, k!(0x60_0000), sp + 64) < 0 {
                        break 'run -1;
                    }
                    let mut v = rd64(sp + 64);
                    if rd32(e + 36) as u64 & k!(0x1_0000) != 0 {
                        names::debug_printf(pool + 760, i, rd64(e + 64), rd16(e + 34) as i16 as i64 as u64);
                        v = (rd64(sp + 64) & k!(!0x1_ff00u64)) | ((rd16(e + 34) as i16 as i64 as u64) << 8);
                        wr64(sp + 64, v);
                    }
                    let w = v & k!(!0x2_0000u64);
                    wr64(sp + 64, w);
                    if names::vector_write_register(blk, i, k!(0x60_0000), w) < 0 {
                        break 'run -1;
                    }
                }
                i += 1;
                e += 512;
                if i as i64 >= lw(blk + 8) {
                    break;
                }
            }
        }
        0
        };
        names::console_printf(pool + 9872);
        r
    }
}

/// 0x4d61c: once the counter passes `*deadline`, moves it on 250,000 us and runs the link check.
#[inline(never)]
#[unsafe(export_name = "rb_fn_4d61c")]
#[unsafe(link_section = ".text.fn_4d61c")]
pub unsafe extern "C" fn poll_link(deadline: *mut u64) -> i64 {
    unsafe {
        let now = names::usec_now();
        if deadline.read() >= now {
            return 0;
        }
        deadline.write(now + 250_000);
        if names::call_link_check_entry() == 0 {
            return 0;
        }
        if names::wait_object_no_deadline() == 3 {
            names::console_printf(FLASH + STR_TIMER_LINK);
            return -1;
        }
        0
    }
}

/// 0x4d6a4: `Distributing NASIDs`: gives 0 or -1. Sets the network interface's low halfword from the local table's +34 halfword, then for each hub
/// entry from index 1 sets the neighbour's register: with bit 16 of the entry's flag word (printing the entry) register 0x600000 gets its halfword
/// +34 in bits 15:8, without it register 0x600108 gets that halfword in its low 16 bits.
#[inline(never)]
#[unsafe(export_name = "rb_fn_4d6a4")]
#[unsafe(link_section = ".text.fn_4d6a4")]
pub unsafe extern "C" fn set_neighbour_ids() -> i64 {
    unsafe {
        let mut out = 0u64;
        let outp = &mut out as *mut u64 as u64;
        let mut pad = MaybeUninit::<[u64; 2]>::uninit();
        asm!("/* {0} */", in(reg) pad.as_mut_ptr(), options(nostack));
        names::debug_printf(g!(-31104) + 736);
        let blk = (names::node_number_5ac1c() << 32) | k!(0xa800_0000_01b0_0000);
        let ni = k!(0x9200_0000_0160_0108);
        wr64(ni, (rd16(blk + 34) as i16 as i64 as u64) | (rd64(ni) & k!(!0xffffu64)));
        if lw(blk + 8) < 2 {
            return 0;
        }
        let mut i = 1u64;
        let mut e = blk + 512;
        loop {
            if rd8(e + 32) as u64 == k!(1) {
                if rd32(e + 36) as u64 & k!(0x1_0000) != 0 {
                    names::debug_printf(g!(-31104) + 760, i, rd64(e + 64), rd16(e + 34) as i16 as i64 as u64);
                    if names::vector_read_register(blk, i, k!(0x60_0000), outp) < 0 {
                        return -1;
                    }
                    let w = (rd64(outp) & k!(!0x1_ff00u64)) | ((rd16(e + 34) as i16 as i64 as u64) << 8);
                    wr64(outp, w);
                    if names::vector_write_register(blk, i, k!(0x60_0000), w) < 0 {
                        return -1;
                    }
                } else {
                    names::debug_printf(g!(-31104) + 808, i);
                    if names::vector_read_register(blk, i, k!(0x60_0108), outp) < 0 {
                        return -1;
                    }
                    let w = (rd16(e + 34) as i16 as i64 as u64) | (rd64(outp) & k!(!0xffffu64));
                    wr64(outp, w);
                    if names::vector_write_register(blk, i, k!(0x60_0108), w) < 0 {
                        return -1;
                    }
                }
            }
            i += 1;
            e += 512;
            if i as i64 >= lw(blk + 8) {
                return 0;
            }
        }
    }
}

/// 0x4d8a8, helper: writes `n` words of the entry's table, from `src`, to the neighbour's registers from `reg`, eight bytes apart. False at the first failure.
/// Its own piece: inlined four times the function is over its range.
#[inline(never)]
#[unsafe(export_name = "rb_fn_4d8a8_push")]
#[unsafe(link_section = ".text.ovf.fn_4d8a8.push")]
unsafe extern "C" fn write_table_words(blk: u64, idx: u64, reg: u64, src: u64, n: u64) -> bool {
    unsafe {
        let mut i = 0;
        while i < n {
            if names::vector_write_register(blk, idx, reg + 8 * i, rd32(src + 4 * i) as u64) < 0 {
                return false;
            }
            i += 1;
        }
        true
    }
}

/// 0x4d8a8: "Distributing routing tables". Copies the local node's two tables into the network interface's registers, then for each hub or router
/// entry of its table prints it and writes that neighbour's tables. Gives 0, or the answer that stopped it (-1 before a router's lookup).
#[inline(never)]
#[unsafe(export_name = "rb_fn_4d8a8")]
#[unsafe(link_section = ".text.ovf.fn_4d8a8")]
pub unsafe extern "C" fn distribute_routing_tables() -> i64 {
    unsafe {
        let mut frame = MaybeUninit::<[u64; 4]>::uninit();
        asm!("/* {0} */", in(reg) frame.as_mut_ptr(), options(nostack));
        let sp = frame.as_mut_ptr() as u64;
        let nasid = names::node_number_5ac1c();
        let pool = k!(0xc000_0000_1fc5_dfe8u64);
        names::debug_printf(at!(pool, 576));
        let blk = (nasid << 32) | k!(0xa800_0000_01b0_0000u64);
        let ni = k!(0x9200_0000_0163_8000u64);
        let mut i = 0;
        while i < 16 {
            wr64(ni + 0x100 + 8 * i, rd32(blk + 72 + 4 * i) as u64);
            i += 1;
        }
        i = 0;
        while i < 32 {
            wr64(ni + 8 * i, rd32(blk + 136 + 4 * i) as u64);
            i += 1;
        }
        let mut count = lw(blk + 8);
        if count < 2 {
            return 0;
        }
        let mut ret: i64 = -1;
        let mut idx = 1u64;
        let mut e = blk;
        loop {
            let kind = rd8(e + 544);
            if kind == 1 {
                names::debug_printf(at!(pool, 608), idx, rd64(e + 576), lh(e + 546) as u64);
                if !write_table_words(blk, idx, k!(0x63_8100u64), e + 584, 16) || !write_table_words(blk, idx, k!(0x63_8000u64), e + 648, 32) {
                    return ret;
                }
                count = lw(blk + 8);
            } else if kind == 2 {
                names::debug_printf(at!(pool, 656), idx, rd64(e + 552), (lh(e + 546) >> 4) as u64, rd8(e + 548) as u64);
                if names::vector_read_register(blk, idx, 24, sp + 8) < 0 {
                    return ret;
                }
                let v = rd64(sp + 8);
                let v = if lw(blk + 16) < 65 {
                    (v & !k!(0xffu64 << 28)) | k!(1u64 << 33)
                } else {
                    ((((v & !k!(0xfffu64 << 36)) | k!(1407u64 << 37)) & !k!(0xffu64 << 28)) | k!(127u64 << 29)) & !1
                };
                wr64(sp + 8, v);
                if names::vector_write_register(blk, idx, 24, v) < 0 {
                    return ret;
                }
                let route = names::route_lookup_cached(blk, 0, idx, 0);
                if route == -1 {
                    return ret;
                }
                ret = names::acquire_router_lock(route as u64, 10000, k!(3_000_000u64));
                if ret < 0 {
                    return ret;
                }
                ret = names::vector_read_register(blk, idx, 32, sp + 8);
                if ret < 0 {
                    names::release_router_lock(route as u64);
                    return ret;
                }
                let v = (rd64(sp + 8) & !k!(0xfu64 << 56)) | ((opaque(lh(e + 546) as u64) & 0xf) << 56) | k!(1u64 << 60);
                wr64(sp + 8, v);
                ret = names::vector_write_register(blk, idx, 32, v);
                if ret < 0 {
                    names::release_router_lock(route as u64);
                    return ret;
                }
                ret = names::release_router_lock(route as u64);
                if ret < 0 {
                    names::release_router_lock(route as u64);
                    return ret;
                }
                if names::vector_read_register(blk, idx, 16, sp + 8) < 0 {
                    return ret;
                }
                wr64(sp + 8, rd64(sp + 8) | ((rd8(e + 548) as u64) << 12) | 0x800);
                let mut hw = lh(e + 546);
                if hw < 0 {
                    names::console_printf(at!(pool, 712), idx);
                    wr16(e + 546, 0);
                    hw = 0;
                }
                let v = (rd64(sp + 8) & !0x7c0) | ((opaque(hw as u64) as i64 >> 4) as u64) << 6;
                wr64(sp + 8, v);
                if names::vector_write_register(blk, idx, 16, v) < 0 || !write_table_words(blk, idx, k!(0x7_0100u64), e + 676, 16) || !write_table_words(blk, idx, k!(0x7_0000u64), e + 740, 32) {
                    return ret;
                }
                count = lw(blk + 8);
            }
            idx += 1;
            if (idx as i64) >= count {
                return 0;
            }
            e += 512;
        }
    }
}

/// 0x4dd10: `(blk)`: `Calculating routes`: builds the routing tables of the node's table, gives 0 or -1. Resets the PROM's bump allocator, takes 1 MB from
/// it and calls the four stages (0x1fe10, 0x1fb4c, 0x1f978, 0x1f884), each of which must not give -1. A table of fewer than three entries
/// does nothing; one of more than 512 prints a message (0x1ff40) and fails. With bit 63 of the control word set each router entry
/// (kind 2) then gives the six port records before it a halfword at +144 of -1, where bit 5 of byte +147 is set, from its own +48.
#[inline(never)]
#[unsafe(export_name = "rb_fn_4dd10")]
#[unsafe(link_section = ".text.fn_4dd10")]
pub unsafe extern "C" fn build_routing_tables(blk: u64) -> i64 {
    unsafe {
        wr64(k!(0xc000_0000_1fcc_4cc8) + 28744, 0);
        let buf = names::bump_alloc(k!(0x10_0000));
        if rd32(k!(0xc000_0000_1fcd_ddd0)) != 0 {
            names::debug_printf(g!(-31104) + 31056);
        }
        let n = lw(blk + 8);
        if n < 3 {
            return 0;
        }
        if n >= 513 {
            names::print_value(g!(-31104) + 31080);
            return -1;
        }
        if names::check_router_halfwords(blk) == k!(u64::MAX) as i64 {
            return -1;
        }
        if names::assign_routes(blk, buf) == k!(u64::MAX) as i64 || names::distribute_route_info(blk, buf) == k!(u64::MAX) as i64 || names::verify_dependency_graph(blk) == k!(u64::MAX) as i64 {
            return -1;
        }
        if names::get_f0() >> 63 == 0 {
            return 0;
        }
        let mut n = lw(blk + 8);
        if n <= 0 {
            return 0;
        }
        let mut i = 0i64;
        let mut e = blk;
        loop {
            if rd8(e + 32) == 2 {
                let mut a = e;
                while a != e - 96 {
                    if rd8(a + 147) & 0x20 != 0 && rd16(a + 144) as i16 as i64 == k!(u64::MAX) as i64 {
                        let v = rd16(e + 48);
                        wr16(a + 144, v);
                    }
                    a -= 16;
                }
                n = lw(blk + 8);
            }
            let more = i + 1 < n;
            i += 1;
            e += 512;
            if !more {
                return 0;
            }
        }
    }
}

/// 0x4e888: `(blk, print, summary)`: dumps a node's table through `print`. For each entry (the route comes from 0x46b84): a hub
/// prints its id, its node number, module, slot, flags, PROM version and route, its module and partition and space, and without
/// `summary` the port 1 connection and status. A router (not with `summary` equal to 1) prints its id, its numbers and route and, for
/// each of its six ports, the connection (0x25b38) and the status. Any other kind prints `Bad entry`.
#[inline(never)]
#[unsafe(export_name = "rb_fn_4e888")]
#[unsafe(link_section = ".text.fn_4e888")]
pub unsafe extern "C" fn dump_table(blk: u64, print: u64, summary: u64) {
    unsafe {
        let mut frame = MaybeUninit::<[u64; 28]>::uninit();
        asm!("/* {0} */", in(reg) frame.as_mut_ptr(), options(nostack));
        let sp = frame.as_mut_ptr() as u64;
        let printer: Printer = core::mem::transmute(print as usize);
        let mut n = lw(blk + 8);
        if n <= 0 {
            return;
        }
        let mut i = 0u64;
        let mut e = blk;
        loop {
            let route = names::route_lookup_cached(blk, 0, i, 0) as u64;
            let kind = rd8(e + 32);
            if kind as u64 == k!(1) {
                let pool = g!(-31104);
                printer(pool + 25960, i, rd64(e + 64));
                printer(
                    pool + 25984,
                    rd16(e + 34) as i16 as i64 as u64,
                    rd8(e + 44) as u64,
                    rd8(e + 43) as u64,
                    rd32(e + 36) as i32 as i64 as u64,
                    rd8(e + 41) as u64,
                    rd8(e + 42) as u64,
                );
                printer(if i == 0 { pool + 26048 } else { pool + 26040 }, route);
                let space = if rd32(e + 36) & 0x1000_0000 != 0 { pool + 26104 } else { pool + 26096 };
                printer(pool + 26056, rd8(e + 44) as u64, rd8(e + 40) as u64, space);
                if summary != k!(1) {
                    let name = names::link_name(blk, e + 48, sp);
                    printer(g!(-31104) + 26120, name);
                    let st = if rd8(e + 51) & 2 != 0 { g!(-31104) + 26176 } else { g!(-31104) + 26180 };
                    printer(g!(-31104) + 26152, st);
                }
            } else if kind as u64 == k!(2) {
                if summary != k!(1) {
                    let pool = g!(-31104);
                    printer(pool + 26184, i, rd64(e + 40));
                    let hw = rd16(e + 34) as i16 as i64;
                    printer(pool + 26208, (hw >> 4) as u64, hw as u64, rd8(e + 162) as u64, rd16(e + 38) as u64, route);
                    let space = if rd16(e + 38) & 4 != 0 { pool + 26104 } else { pool + 26096 };
                    printer(pool + 26056, rd8(e + 37) as u64, rd8(e + 161) as u64, space);
                    let mut port = 1u64;
                    let mut p = e + 64;
                    while p != e + 160 {
                        let name = names::link_name(blk, p, sp);
                        printer(g!(-31104) + 26264, port, name);
                        let f = rd8(p + 3);
                        let a = if f & 1 != 0 { g!(-31104) + 26328 } else { g!(-31104) + 26332 };
                        let b = if f & 2 != 0 { g!(-31104) + 26176 } else { g!(-31104) + 26180 };
                        printer(g!(-31104) + 26296, port, a, b);
                        p += 16;
                        port += 1;
                    }
                }
            } else {
                printer(g!(-31104) + 26336, i, kind as u64);
            }
            n = lw(blk + 8);
            i += 1;
            e += 512;
            if i as i64 >= n {
                return;
            }
        }
    }
}

/// 0x4ebb8: `(blk)`: 0x3c8c8 on each router entry (kind 2) whose halfword +38 has bit 0 clear, with its index.
#[inline(never)]
#[unsafe(export_name = "rb_fn_4ebb8")]
#[unsafe(link_section = ".text.ovf.fn_4ebb8")]
pub unsafe extern "C" fn sweep_routers(blk: u64) {
    unsafe {
        let n = lw(blk + 8);
        if n <= 0 {
            return;
        }
        let mut i = 0i64;
        let mut e = blk;
        let mut end = blk + ((n as u64) << 9);
        loop {
            if rd8(e + 32) == 2 && rd16(e + 38) & 1 == 0 {
                names::check_router_connected(blk, i as u64);
                let n = lw(blk + 8);
                i += 1;
                e += 512;
                end = blk + ((n as u64) << 9);
                if i < n {
                    continue;
                }
                return;
            }
            e += 512;
            i += 1;
            if e >= end {
                return;
            }
        }
    }
}

/// 0x4efcc: for each kind-1 table entry from index 1 whose flag word has bit 28 clear, and bit 16 set when `all` is non-zero
/// (clear when it is zero), looks up the neighbour (0x46b84) and reads its register at 0x600100 (0x53954): when that works the
/// entry's byte +552 gets bits 55:48 of it.
#[inline(never)]
#[unsafe(export_name = "rb_fn_4efcc")]
#[unsafe(link_section = ".text.ovf.fn_4efcc")]
pub unsafe extern "C" fn read_neighbour_ports(blk: u64, all: u64) {
    unsafe {
        let mut cell = MaybeUninit::<[u64; 1]>::uninit();
        asm!("/* {0} */", in(reg) cell.as_mut_ptr(), options(nostack));
        let out = cell.as_mut_ptr() as u64;
        if (rd32(blk + 8) as i32) < 2 {
            return;
        }
        let mut i = 1u64;
        let mut e = blk;
        loop {
            if rd8(e + 544) as u64 == k_z!(1) {
                let f = rd32(e + 548) as u64;
                if f & k_z!(0x1000_0000) == 0 && (all == 0) == (f & k_z!(0x1_0000) == 0) {
                    let v = names::route_lookup_cached(blk, 0, i, 0);
                    if (v as u64) != k_z!(u64::MAX) && names::hub_block_read_local((v as u64), 0, k_z!(0x60_0100), out) >= 0 {
                        wr8(e + 552, (rd64(out) >> 48) as u8);
                    }
                }
            }
            i += 1;
            if i as i64 >= rd32(blk + 8) as i32 as i64 {
                break;
            }
            e += 512;
        }
    }
}

/// 0x4fd54: lists the kind-1 entries from index 1 that have a non-zero +576 and a byte +553 unlike the table's +41: prints a line
/// for each (what it prints depends on `short`). Gives -1 when it printed, else 0.
#[inline(never)]
#[unsafe(export_name = "rb_fn_4fd54")]
#[unsafe(link_section = ".text.ovf.fn_4fd54")]
pub unsafe extern "C" fn list_neighbour_mismatches(blk: u64, short: u64) -> i64 {
    unsafe {
        let mut cell = MaybeUninit::<[u64; 1]>::uninit();
        asm!("/* {0} */", in(reg) cell.as_mut_ptr(), options(nostack));
        if (rd32(blk + 8) as i32) < 2 {
            return 0;
        }
        let mut r = 0i64;
        let mut i = 1u64;
        let mut e = blk;
        loop {
            if rd8(e + 544) == 1 && rd64(e + 576) != 0 {
                let t = rd8(e + 553);
                let a2 = rd8(blk + 41);
                if a2 != t {
                    if short == 0 {
                        names::console_printf(g!(-31104) + 3144, rd64(blk + 64));
                    } else {
                        let a3 = rd16(e + 546) as i16 as i64 as u64;
                        let a1 = rd16(blk + 34) as i16 as i64 as u64;
                        names::console_printf(g!(-31104) + 3080, a1, a2 as u64, a3);
                    }
                    r = -1;
                }
            }
            i += 1;
            if i as i64 >= rd32(blk + 8) as i32 as i64 {
                break;
            }
            e += 512;
        }
        r
    }
}

/// 0x4fe4c: the NUMAlink connectivity discovery: reruns 0x47174 until every hub reports the same object count or 120,000,000 ticks
/// pass, then checks the hubs' link registers (spec-ip27prom-x). Gives 0, 1 (a link problem seen) or 2 (timed out).
#[inline(never)]
#[unsafe(export_name = "rb_fn_4fe4c")]
#[unsafe(link_section = ".text.ovf.fn_4fe4c")]
pub unsafe extern "C" fn discover_connectivity(blk: u64, flags: u64) -> u64 {
    unsafe {
        let mut scratch = MaybeUninit::<[u64; 5]>::uninit();
        let tg = scratch.as_mut_ptr() as u64;
        let (val, reg100, reg108) = (tg + 16, tg + 24, tg + 32);
        wr64(tg, 0);
        names::console_printf(POOL_C + 2456);
        if flags & 1 != 0 {
            names::console_printf(POOL_C + 1020);
        }
        let mut first = true;
        let (mut tries, mut dl, mut saved_dl) = (0u64, 0u64, 0u64);
        let (mut reason, mut result) = (0u64, 0u64);
        let (mut i, mut ptr, mut count) = (0u64, blk, 0i64);
        let mut st = Step::Top;
        loop {
            match st {
                Step::Top => {
                    tries += 1;
                    dl = names::usec_now().wrapping_add(120_000_000);
                    reason = 0;
                    result = 0;
                    st = Step::Disc;
                }
                Step::Disc => {
                    if result != 0 {
                        names::console_printf(POOL_C + 2504);
                        names::delay_usec(0x7a_1200);
                    }
                    names::discover_neighbours(flags);
                    let n = rd32(blk + 8) as i32 as i64 as u64;
                    let port = rd64(NI_PORT);
                    wr64(NI_PORT, 0x40_0000 | (n | port));
                    st = Step::Wait;
                }
                Step::Wait => {
                    if dl < names::usec_now() || names::poll_link(tg) != 0 {
                        st = Step::Timeout;
                        continue;
                    }
                    if first {
                        names::console_printf(POOL_C + 2680);
                        first = false;
                    }
                    if names::probe_neighbour(names::node_number_5ac1c()) != 0 {
                        names::console_printf(POOL_C + 2728, rd8(blk + 44) as u64, rd8(blk + 43) as u64);
                        result = 1;
                        reason = 4;
                        st = Step::Disc;
                        continue;
                    }
                    count = rd32(blk + 8) as i32 as i64;
                    i = 1;
                    ptr = blk;
                    saved_dl = dl;
                    st = if count < 2 { Step::After } else { Step::Scan1 };
                }
                Step::Scan1 => {
                    let w = rd32(ptr + 548);
                    if rd8(ptr + 544) == 1 && w & 0x1_0000 == 0 && w & 0x1000_0000 == 0 {
                        if names::vector_read_register(blk, i, 0x60_0108, val) < 0 {
                            dl = saved_dl;
                            names::console_printf(POOL_C + 2792, rd8(ptr + 556) as u64, rd8(ptr + 555) as u64, rd64(ptr + 576));
                            result = 1;
                            reason = 1;
                            st = Step::Disc;
                            continue;
                        }
                        let v = rd64(val);
                        if v & 0x40_0000 == 0 {
                            names::delay_usec(0x1e_8480);
                            dl = saved_dl;
                            reason = 3;
                            st = Step::Wait;
                            continue;
                        }
                        let found = v & 0xffff;
                        count = rd32(blk + 8) as i32 as i64;
                        if count as u64 != found {
                            dl = saved_dl;
                            names::console_printf(POOL_C + 2848, rd8(ptr + 556) as u64, rd8(ptr + 555) as u64, rd64(ptr + 576), found, count as u64);
                            result = 1;
                            reason = 2;
                            st = Step::Disc;
                            continue;
                        }
                    }
                    i += 1;
                    if (i as i64) < count {
                        ptr += 512;
                    } else {
                        st = Step::After;
                    }
                }
                Step::After => {
                    names::delay_usec(0x7_a120);
                    count = rd32(blk + 8) as i32 as i64;
                    if 1 < count {
                        let r = verify_links(blk, tries, &mut i);
                        if r == 3 {
                            st = Step::Top;
                            continue;
                        }
                        if r == 2 {
                            result = 2;
                        }
                    }
                    st = Step::End;
                }
                Step::Timeout => {
                    names::console_printf(POOL_C + 2560);
                    let e = blk.wrapping_add(i << 9);
                    let v = rd64(e + 64);
                    let b43 = rd8(e + 43) as u64;
                    let text = rd64(got!(-31096).wrapping_add(reason << 3) + 0x5_5358);
                    names::console_printf(POOL_C + 2624, rd8(e + 44) as u64, b43, v, text);
                    result = 2;
                    st = Step::End;
                }
                Step::End => {
                    names::console_printf(POOL_C + 2392);
                    return result;
                }
            }
        }
    }
}

/// The second half of 0x4fe4c, once the hubs agree: checks each hub's link registers. Gives 0, 2, or 3 for a rerun.
#[inline(never)]
#[unsafe(export_name = "rb_fn_4fe4c_post")]
#[unsafe(link_section = ".text.ovf.fn_4fe4c.post")]
unsafe extern "C" fn verify_links(blk: u64, tries: u64, last: &mut u64) -> u64 {
    unsafe {
        let mut regs = MaybeUninit::<[u64; 2]>::uninit();
        let reg100 = regs.as_mut_ptr() as u64;
        let reg108 = reg100 + 8;
        let mut count = rd32(blk + 8) as i32 as i64;
        let (mut i, mut ptr) = (1u64, blk);
        let reached_scan3 = 'scan2: loop {
            if rd8(ptr + 544) == 1 {
                let ok = names::vector_read_register(blk, i, 0x60_0100, reg100) >= 0 && names::vector_read_register(blk, i, 0x60_0108, reg108) >= 0;
                if ok {
                    let w = rd32(ptr + 548);
                    let skip = rd64(ptr + 576) == 0 && rd64(reg100) & (u64::MAX >> 16) != 0 && rd64(reg108) & (1 << 53) == 0;
                    if skip || (w & 0x1000_0000 != 0 && rd64(reg108) & (1 << 51) == 0) {
                        if (tries as i64) < 3 {
                            names::debug_printf(POOL_C + 2904, rd8(ptr + 556) as u64, rd8(ptr + 555) as u64, rd32(ptr + 548) as i32 as i64 as u64, rd64(reg100));
                            names::debug_printf(POOL_C + 2960, tries);
                            *last = i;
                            return 3;
                        }
                        names::console_printf(POOL_C + 2560);
                        names::console_printf(POOL_C + 2904, rd8(ptr + 556) as u64, rd8(ptr + 555) as u64, rd32(ptr + 548) as i32 as i64 as u64, rd64(reg100), rd64(reg108));
                        return 2;
                    }
                }
                count = rd32(blk + 8) as i32 as i64;
            }
            i += 1;
            if (i as i64) < count {
                ptr += 512;
            } else {
                break 'scan2 true;
            }
        };
        let _ = reached_scan3;
        let (mut i, mut ptr) = (1u64, blk);
        loop {
            let w = rd32(ptr + 548);
            if rd8(ptr + 544) == 1 && w & 0x1000_0000 == 0 && w & 0x1_0000 != 0 && w & 0x4000_0000 != 0 && rd8(ptr + 555) != 0 {
                names::console_printf(POOL_C + 3000, rd8(ptr + 556) as u64, rd8(ptr + 555) as u64, rd64(ptr + 576));
                count = rd32(blk + 8) as i32 as i64;
            }
            i += 1;
            if (i as i64) < count {
                ptr += 512;
            } else {
                return 0;
            }
        }
    }
}

/// 0x56d68: brings up the network link of the node an address belongs to. Returns 0 when the node
/// has no link to bring up or none is found, else fn_451ec's result.
#[unsafe(export_name = "rb_fn_56d68")]
#[unsafe(link_section = ".text.fn_56d68")]
#[inline(never)]
pub unsafe extern "C" fn node_link_bringup(addr: u64) -> u64 {
    unsafe {
        let n = (addr >> 32) & 0xff;
        names::ii_reset_registers(n);
        names::ii_open_access(n);
        if names::ii_link_is_up(n) == 0 {
            return 0;
        }
        let w = (n << 32).wrapping_add(slot!(S_IO_C00000));
        wr64(w + 504, 0xf_ffff);
        let v = rd64(w + 920);
        wr64(w + 920, (v & !0x7f00) | 0x2800);
        names::ii_wcr_set_bit17(n, 0);
        // fn_45424 passes a0 on to fn_5485c: it names the node whose slot id is read.
        let v = names::local_slot_table_byte_wrapper(n);
        names::ii_wcr_set_nibble(n, v);
        names::ii_link_set_bit10(n);
        if rd32(slot!(S_MACHINE_TYPE)) == 0 {
            names::delay_unless_flagged(0x4c_4b40);
        }
        let r = names::read_widget_id_flag1(n, 0);
        if r == !0 {
            return 0;
        }
        names::ii_widget_setup(n, r)
    }
}



/// `lwu`: the word zero-extended in one instruction (a volatile `u32` load comes out as `lw` and two shifts).
#[inline(always)]
unsafe fn lwu(a: u64) -> u64 {
    let v: u64;
    unsafe { asm!("# leasm: swap", "lwu {v}, 0({a})", v = out(reg) v, a = in(reg) a, options(nostack, preserves_flags)) };
    v
}

/// `lw`: the word sign-extended in one instruction (a volatile load of an `i32` comes out with an extra `sll`).
#[inline(always)]
unsafe fn lws(a: u64) -> i64 {
    let v: i64;
    unsafe { asm!("# leasm: swap", "lw {v}, 0({a})", v = out(reg) v, a = in(reg) a, options(nostack, preserves_flags)) };
    v
}

/// `sw`: stores the low word of `v` without the sign-extension the compiler would add first.
#[inline(always)]
unsafe fn sw(a: u64, v: u64) {
    unsafe { asm!("# leasm: swap", "sw {v}, 0({a})", v = in(reg) v, a = in(reg) a, options(nostack, preserves_flags)) };
}

/// `addiu` of 1: the 32-bit increment, sign-extended, in one instruction.
#[inline(always)]
fn addiu_p1(x: u64) -> u64 {
    let r: u64;
    unsafe { asm!("addiu {r}, {x}, 1", x = in(reg) x, r = out(reg) r, options(nomem, nostack, preserves_flags)) };
    r
}

/// `addiu` of -1: the 32-bit decrement, sign-extended, in one instruction.
#[inline(always)]
fn addiu_m1(x: u64) -> u64 {
    let r: u64;
    unsafe { asm!("addiu {r}, {x}, -1", x = in(reg) x, r = out(reg) r, options(nomem, nostack, preserves_flags)) };
    r
}

/// `x` modulo 6 by SGI's `div`/`mfhi`, which the compiler would turn into a multiplication.
#[inline(always)]
fn rem6(x: i32) -> i32 {
    let r: i32;
    unsafe { asm!("div $zero, {x}, {d}", "mfhi {r}", x = in(reg) x, d = in(reg) 6i32, r = out(reg) r, options(nomem, nostack)) };
    r
}

/// A word on the stack that the compiler cannot keep in a register, as SGI keeps its arguments across a call.
#[inline(always)]
unsafe fn keep(slot: *mut u64, v: u64) {
    unsafe { core::ptr::write_volatile(slot, v) };
}

/// 0x1d8c8: `(list, delay)`: queues the caller's context (0x5ae70) on `list` to wake `delay` microseconds from now, then switches to the entry with the largest key (0x1bb4c).
/// Gives the value the context resumes with.
#[inline(never)]
#[unsafe(export_name = "rb_fn_1d8c8")]
#[unsafe(link_section = ".text.fn_1d8c8")]
pub unsafe extern "C" fn park_timed_context(list: u64, delay: u64) -> u64 {
    unsafe {
        let deadline = names::usec_now() + delay;
        let n = lws(list);
        wr64((list as i64 + n * 112) as u64 + 8, deadline);
        let n = addiu_p1(lws(list) as u64) as i64;
        wr32(list, n as u32);
        let r = names::save_context((list as i64 + n * 112 - 96) as u64);
        if r != 0 {
            return r;
        }
        names::take_largest(list)
    }
}

/// 0x1d94c: `(node)`: parks a context on the list at `node`+24 with no delay when there is one (0x1d8c8), then polls the link at `node`+32 (0x4d61c).
#[inline(never)]
#[unsafe(export_name = "rb_fn_1d94c")]
#[unsafe(link_section = ".text.fn_1d94c")]
pub unsafe extern "C" fn yield_and_poll_link(node: u64) -> u64 {
    unsafe {
        let mut s = MaybeUninit::<u64>::uninit();
        keep(s.as_mut_ptr(), node);
        let list = rd64(node + 24);
        if list != 0 {
            names::park_timed_context(list, 0);
        }
        names::poll_link(s.as_ptr().read_volatile() + 32)
    }
}

/// 0x1d9ac: `(blk, from, to, hops, path, cnt)`: depth-first search from record `from` over its six links for record `to`, through router records while `hops` is above 1.
/// Each arrival counts `*cnt` down; the one that reaches -1 gives `path` with the port appended (0x46f2c). -1 when none.
#[inline(never)]
#[unsafe(export_name = "rb_fn_1d9ac")]
#[unsafe(link_section = ".text.fn_1d9ac")]
pub unsafe extern "C" fn find_route_path(blk: u64, from: u64, to: u64, hops: u64, path: u64, cnt: u64) -> i64 {
    unsafe {
        let depth = addiu_m1(hops);
        let deeper = 1 < hops as i64;
        let top = blk + (from << 9);
        let mut e = top;
        let mut port = 6u64;
        loop {
            let next = lh(e + 144);
            let rec = blk + ((next as u64) << 9);
            if next as u64 == to {
                let left = (lws(cnt) as i32).wrapping_sub(1);
                wr32(cnt, left as u32);
                if left == -1 {
                    return names::or_in_at_nibble_run(port, path) as i64;
                }
            }
            if deeper && rd8(rec + 32) == 2 {
                let p = names::or_in_at_nibble_run(port, path);
                let r = names::find_route_path(blk, next as u64, to, depth, p, cnt);
                if r != -1 {
                    return r;
                }
            }
            e -= 16;
            port -= 1;
            if e == top - 96 {
                return -1;
            }
        }
    }
}

/// 0x1dad4: `(blk, from, to, flag)`: the turns from `from` to `to`: 0x1d9ac with a hop limit raised from 1 to 14, the path's digits reversed (0x1d984).
/// -1 for no route, 0 for the same record with `flag` zero.
#[inline(never)]
#[unsafe(export_name = "rb_fn_1dad4")]
#[unsafe(link_section = ".text.fn_1dad4")]
pub unsafe extern "C" fn find_route(blk: u64, from: u64, to: u64, flag: u64) -> i64 {
    unsafe {
        let mut from = from;
        if from == to {
            return -1;
        }
        if rd8(blk + (from << 9) + 32) == 1 {
            let link = lh(blk + (from << 9) + 48);
            if link < 0 {
                return -1;
            }
            from = link as u64;
        }
        if to == from && flag == 0 {
            return 0;
        }
        if rd8(blk + (from << 9) + 32) == 1 {
            return -1;
        }
        let mut cnt = MaybeUninit::<u32>::uninit();
        let cp = cnt.as_mut_ptr() as u64;
        let mut hops = 1u64;
        loop {
            sw(cp, flag);
            let r = names::find_route_path(blk, from, to, hops, 0, cp);
            hops += 1;
            if r != k!(-1i64) as i64 {
                return names::reverse_nibbles(r as u64) as i64;
            }
            if lws(cp) < flag as i64 || hops == k!(15) {
                return -1;
            }
        }
    }
}

/// 0x1ddc8: `(base, a, b, c)`: 0x1dbe8 (`base`, this node's number from 0x5ac1c, `a`, `b`, `c`).
#[inline(never)]
#[unsafe(export_name = "rb_fn_1ddc8")]
#[unsafe(link_section = ".text.fn_1ddc8")]
pub unsafe extern "C" fn send_local_request(base: u64, a: u64, b: u64, c: u64) -> i64 {
    unsafe {
        let mut s = MaybeUninit::<[u64; 3]>::uninit();
        let s = s.as_mut_ptr() as *mut u64;
        keep(s, a);
        keep(s.add(1), b);
        keep(s.add(2), c);
        let node = names::node_number_5ac1c();
        names::send_node_request(base, node, s.read_volatile(), s.add(1).read_volatile(), s.add(2).read_volatile())
    }
}

/// 0x20ca4: `(blk, idx, mask, msg)`: prints module and slot of record `idx`, the ports in `mask` and `msg`, then lights those ports' LEDs (0x217b0).
#[inline(never)]
#[unsafe(export_name = "rb_fn_20ca4")]
#[unsafe(link_section = ".text.fn_20ca4")]
pub unsafe extern "C" fn report_module_configuration_error(blk: u64, idx: u64, mask: u64, msg: u64) {
    unsafe {
        let mut s = MaybeUninit::<[u64; 3]>::uninit();
        let s = s.as_mut_ptr() as *mut u64;
        keep(s, blk);
        keep(s.add(1), idx);
        keep(s.add(2), mask);
        let e = blk + (idx << 9);
        names::console_printf(g!(-32624) + 28416, rd8(e + 37) as u64, rd8(e + 162) as u64, mask, msg);
        names::console_printf(g!(-32624) + 28488);
        names::set_router_port_leds(s.read_volatile(), s.add(1).read_volatile(), s.add(2).read_volatile());
    }
}

/// 0x217b0: `(blk, idx, mask)`: read-modify-write of router register 0 bits 21:16 with `mask` (0x5a7a0, 0x5a854). 0, or -1 when either access fails.
#[inline(never)]
#[unsafe(export_name = "rb_fn_217b0")]
#[unsafe(link_section = ".text.fn_217b0")]
pub unsafe extern "C" fn set_router_port_leds(blk: u64, idx: u64, mask: u64) -> i64 {
    unsafe {
        let mut s = MaybeUninit::<[u64; 4]>::uninit();
        let s = s.as_mut_ptr() as *mut u64;
        keep(s.add(1), blk);
        keep(s.add(2), idx);
        keep(s.add(3), mask);
        if names::vector_read_register(blk, idx, 0, s as u64) < 0 {
            return -1;
        }
        let v = (rd64(s as u64) & !0x3f_0000) | (s.add(3).read_volatile() << 16);
        if names::vector_write_register(s.add(1).read_volatile(), s.add(2).read_volatile(), 0, v) < 0 {
            return -1;
        }
        0
    }
}

/// The body shared by both loops of 0x1de10: records word `i` under output port `q` and sets its bit in the dependency byte.
#[inline(always)]
unsafe fn add_dependency(dep: u64, vec: u64, skew: u64, t: i32, i: u64) -> (i32, u64) {
    unsafe {
        let q = rem6(t + skew as i32 - 1) + 1;
        let b = rd8(dep + 8);
        wr8(vec + q as u64, i as u8);
        let b = (b as u64 | 1 << (q + 1)) & 0xff;
        wr8(dep + 8, b as u8);
        (q, b)
    }
}

/// 0x1de10: `(router, ent, port)`: for each routing word of `ent` (16 at +132, then 32 at +196 unless flags bit 12), the turn count in nibble `port`-1, when 1 to 5,
/// gives the output port (count plus the entry's skew, modulo 6, plus 1): the word's index goes in that port's vector and its bit in the dependency byte.
#[inline(never)]
#[unsafe(export_name = "rb_fn_1de10")]
#[unsafe(link_section = ".text.fn_1de10")]
pub unsafe extern "C" fn add_router_dependencies(router: u64, ent: u64, port: u64) {
    unsafe {
        let dbg = g!(-32632);
        let nib = addiu_m1(port);
        let dep = dbg + port + 7 * router;
        let vec = dbg + 3592 + 49 * router + 7 * port;
        let skew = rd8(ent + 16 * port + 18) as u64;
        let mut i = 0u64;
        while i < 16 {
            let w = lwu(ent + 4 * i + 132);
            let t = names::nibble_get(w, nib) as i32;
            let flag = rd32(dbg);
            if t > 0 && t < 6 {
                let (q, b) = add_dependency(dep, vec, skew, t, i);
                if flag != 0 {
                    names::debug_printf(g!(-32720) + 31128, lws(ent + 4 * i + 132) as u64, port, t as u64, q as u64, b >> 2);
                }
            }
            i += 1;
        }
        if rd16(ent + 6) & 0x1000 != 0 {
            return;
        }
        let mut i = 100u64;
        while i < 132 {
            let w = lwu(ent + 4 * (i - 100) + 196);
            let t = names::nibble_get(w, nib) as i32;
            if t > 0 && t < 6 {
                add_dependency(dep, vec, skew, t, i);
            }
            i += 1;
        }
    }
}

/// 0x1e224: `(blk)`: for each router record (type 2) and each linked port whose far port is 1 to 6, builds the dependency vectors (0x1de10); prints them in debug mode.
#[inline(never)]
#[unsafe(export_name = "rb_fn_1e224")]
#[unsafe(link_section = ".text.fn_1e224")]
pub unsafe extern "C" fn build_dependency_graph(blk: u64) {
    unsafe {
        let dbg = g!(-32632);
        let on = rd32(dbg) != 0;
        wr64(dbg + 28680, 0);
        if on {
            names::debug_printf(g!(-32720) + 31184);
        }
        let mut total = 0u64;
        let mut i = 0u64;
        while (i as i64) < lw(blk + 8) {
            let rec = blk + 512 * i;
            if rd8(rec + 32) == 2 {
                let dep = dbg + 7 * i;
                if rd32(dbg) != 0 {
                    names::debug_printf(g!(-32720) + 31216, i);
                }
                let mut port = 1u64;
                while port < 7 {
                    let link = rec + 16 * (port - 1);
                    let far = lh(link + 64);
                    wr8(dep + 8 + port, 0);
                    if far != -1 {
                        let p = rd8(link + 66);
                        if p > 0 && p < 7 {
                            names::add_router_dependencies(i, rec + 32, port);
                            if rd32(dbg) != 0 {
                                names::debug_printf(g!(-32720) + 31232, port, (rd8(dep + 8 + port) >> 2) as u64);
                            }
                            total += 1;
                        }
                    }
                    port += 1;
                }
            }
            i += 1;
        }
        if rd32(dbg) != 0 {
            names::debug_printf(g!(-32720) + 31272, total);
        }
    }
}

/// 0x1e3ec: `(blk, idx, path, key, last_path, last_link)`: follows the route `key` (one turn count per nibble) from record `idx` and stores each step's turns in the local or meta
/// table of the record it crosses (0x23884); `*last_path` gets the path word (0x46f2c) and `*last_link` the final link, each when non-null.
#[inline(never)]
#[unsafe(export_name = "rb_fn_1e3ec")]
#[unsafe(link_section = ".text.fn_1e3ec")]
pub unsafe extern "C" fn set_path_turns(blk: u64, idx: u64, path: u64, key: u64, last_path: u64, last_link: u64) {
    unsafe {
        let hops = names::nibble_run(key);
        if hops == 0 {
            if last_path != 0 {
                wr64(last_path, 0);
            }
            if last_link != 0 {
                wr32(last_link, lh(blk + (idx << 9) + 48) as u32);
            }
            return;
        }
        let rec = blk + (idx << 9);
        let first = lh(rec + 48);
        let base = rd8(rec + 50) as u64;
        let turns = if names::nibble_get(key, 0) < base { names::nibble_get(key, 0).wrapping_sub(base).wrapping_add(6) } else { names::nibble_get(key, 0).wrapping_sub(base) };
        let hi = path as i64 >> 4;
        let lo = path & 0xf;
        if hi == lh(rec + 34) >> 4 {
            wr32(rec + 4 * lo + 72, turns as u32);
            if rd32(g!(-32632)) != 0 {
                names::debug_printf(g!(-32720) + 26928, idx, rd64(rec + 64), lh(rec + 34) as u64, lo, turns as i32 as u64);
            }
        } else {
            wr32(rec + 4 * hi as u64 + 136, turns as u32);
            if rd32(g!(-32632)) != 0 {
                names::debug_printf(g!(-32720) + 26992, idx, rd64(rec + 64), lh(rec + 34) as u64, hi as u64, turns as i32 as u64);
            }
        }
        let mut cur = blk + ((first as u64) << 9);
        let mut link = if rd8(cur + 32) == 1 { cur + 48 } else { cur + 16 * names::nibble_get(key, 0) + 48 };
        let mut at = base;
        let mut prev = first;
        let mut k = 1u64;
        let mut n = 0i32;
        let steps = (hops as i32).wrapping_sub(1);
        if (hops as i64) >= 2 {
            loop {
                let port = rd8(link + 2) as u64;
                at = names::or_in_at_nibble_run(port, at);
                let t = if names::nibble_get(key, k) < port { names::nibble_get(key, k).wrapping_sub(port).wrapping_add(6) } else { names::nibble_get(key, k).wrapping_sub(port) };
                let t = t as i32 as u64;
                let nib = names::nibble_get(key, n as u64) as i32 as u64;
                let nasid = lh(cur + 34);
                let ptr;
                if hi == nasid >> 4 || rd8(cur + 36) != 0 {
                    ptr = cur + 4 * lo + 164;
                    if rd32(g!(-32632)) != 0 {
                        names::debug_printf(g!(-32720) + 27056, prev as u64, rd64(cur + 40), nasid as u64, lo, nib, t);
                    }
                } else {
                    ptr = cur + 4 * hi as u64 + 228;
                    if rd32(g!(-32632)) != 0 {
                        names::debug_printf(g!(-32720) + 27128, prev as u64, rd64(cur + 40), nasid as u64, hi as u64, nib, t);
                    }
                }
                let w = names::nibble_set(lwu(ptr), nib.wrapping_sub(1) as i32 as i64 as u64, t);
                wr32(ptr, w as u32);
                prev = lh(link);
                cur = blk + ((prev as u64) << 9);
                link = if rd8(cur + 32) == 1 { cur + 48 } else { cur + 16 * names::nibble_get(key, k) + 48 };
                n += 1;
                k += 1;
                if n == steps {
                    break;
                }
            }
        }
        if last_link != 0 {
            wr32(last_link, lh(link) as u32);
        }
        if last_path != 0 {
            wr64(last_path, at);
        }
    }
}



/// `x` modulo `d` by SGI's `div`/`mfhi` (32-bit, sign of the dividend), which the compiler would turn into a multiplication or a trap check.
#[inline(always)]
fn rem_s(x: i32, d: i32) -> i32 {
    let r: i32;
    unsafe { asm!("div $zero, {x}, {d}", "mfhi {r}", x = in(reg) x, d = in(reg) d, r = out(reg) r, options(nomem, nostack)) };
    r
}

/// 0x1f884: `(blk)`: for each router record (type 2), builds the dependency graph (0x1e224) and walks the links from its first used port (0x1dffc).
/// A walk that fails prints its code and gives -1; otherwise 0.
#[inline(never)]
#[unsafe(export_name = "rb_fn_1f884")]
#[unsafe(link_section = ".text.ovf.fn_1f884")]
pub unsafe extern "C" fn verify_dependency_graph(blk: u64) -> i64 {
    unsafe {
        let mut pad = MaybeUninit::<[u64; 2]>::uninit();
        asm!("/* {0} */", in(reg) pad.as_mut_ptr(), options(nostack));
        let mut ret = 0;
        let mut i = 0u64;
        'walk: while (i as i64) < lws(blk + 8) {
            let rec = blk + 512 * i;
            if rd8(rec + 32) as u64 == k!(2) {
                let mut e = rec + 64;
                while e != rec + 160 {
                    if lh(e) != k!(-1i64) as i64 {
                        names::build_dependency_graph(blk);
                        let r = names::walk_topology_links(blk, i, (e - rec - 48) >> 4, 1);
                        if r != 0 {
                            names::debug_printf(g!(-32624) + 31488, r);
                            ret = -1;
                            break 'walk;
                        }
                        break;
                    }
                    e += 16;
                }
            }
            i += 1;
        }
        ret
    }
}

/// 0x20178: `(blk, q, idx)`: resets the walk marks of every router record (bits 11:8 of the half at +38 set, 7:4 clear, bit 6 of each port byte at +67 on clear), then marks record
/// `idx` as the start (bit 4 set, bits 11:8 clear), clears the queue `q` (0x20150) and pushes `idx` (0x20070).
#[inline(never)]
#[unsafe(export_name = "rb_fn_20178")]
#[unsafe(link_section = ".text.fn_20178")]
pub unsafe extern "C" fn reset_walk_marks_and_queue(blk: u64, q: u64, idx: u64) -> u64 {
    unsafe {
        let mut i = 0u64;
        while (i as i64) < lw(blk + 8) {
            let rec = blk + 512 * i;
            if rd8(rec + 32) == 2 {
                wr16(rec + 38, ((rd16(rec + 38) & !0xff0) | 0xf00) as u16);
                let mut k = 0u64;
                while k < 6 {
                    let p = rec + 67 + 16 * k;
                    wr8(p, rd8(p) & !0x40);
                    k += 1;
                }
            }
            i += 1;
        }
        let rec = blk + (idx << 9);
        wr16(rec + 38, (((rd16(rec + 38) & !0xf0) | 0x10) & !0xf00) as u16);
        names::queue_clear(q);
        names::queue_push(q, idx)
    }
}

/// 0x1f978: `(blk, tbl)`: for each hub record i whose partner is a router, and each other hub j likewise, finds the turns from i's router to j's (0x1e7c0, through `tbl`) and stores
/// them in i's tables (0x1e3ec). A hub without a router partner prints which and gives -1, as does a route that fails (240); otherwise 0.
#[inline(never)]
#[unsafe(export_name = "rb_fn_1f978")]
#[unsafe(link_section = ".text.ovf.fn_1f978")]
pub unsafe extern "C" fn distribute_route_info(blk: u64, tbl: u64) -> i64 {
    unsafe {
        let mut pad = MaybeUninit::<[u64; 1]>::uninit();
        asm!("/* {0} */", in(reg) pad.as_mut_ptr(), options(nostack));
        let mut i = 0u64;
        while (i as i64) < lws(blk + 8) {
            let ri = blk + 512 * i;
            if rd8(ri + 32) == 1 {
                let p = lh(ri + 48) as u64;
                if p == u64::MAX || rd8(blk + (p << 9) + 32) != 2 {
                    names::format_two_values(g!(-32624) + 30848, i);
                    return -1;
                }
                let mut j = 0u64;
                while (j as i64) < lws(blk + 8) {
                    let rj = blk + 512 * j;
                    if j != i && rd8(rj + 32) == 1 {
                        let q = lh(rj + 48) as u64;
                        if q == u64::MAX || rd8(blk + (q << 9) + 32) != 2 {
                            names::format_two_values(g!(-32624) + 30848, j);
                            return -1;
                        }
                        let r = names::trace_route(blk, p, q, j, tbl);
                        if rd32(g!(-32616)) != 0 {
                            names::debug_printf(g!(-32624) + 30912, i, p, j, q, r);
                        }
                        if r == 240 {
                            return -1;
                        }
                        names::set_path_turns(blk, i, lh(rj + 34) as u64, r, 0, 0);
                    }
                    j += 1;
                }
            }
            i += 1;
        }
        0
    }
}

/// 0x1e7c0: `(blk, src, dst, sel, tbl)`: the turn digits of the route from record `src` to `dst` (first hop in the low nibble; 0 when they are the same), each hop taking the record from
/// `tbl[cur * 512 + dst]` and the port whose rank among the links to it is `sel` modulo their number (7 for none). The last digit is the port of `dst` facing `sel`. 240 after a message when the walk fails.
#[inline(never)]
#[unsafe(export_name = "rb_fn_1e7c0")]
#[unsafe(link_section = ".text.ovf.fn_1e7c0")]
pub unsafe extern "C" fn trace_route(blk: u64, src: u64, dst: u64, sel: u64, tbl: u64) -> u64 {
    unsafe {
        let dbg = g!(-32632);
        let ra = blk + (src << 9);
        let rb = blk + (dst << 9);
        let id = rd8(ra + 161);
        let same_id = id == rd8(rb + 161);
        let same_grp = lh(ra + 34) >> 4 == lh(rb + 34) >> 4;
        if rd32(dbg) != 0 {
            names::debug_printf(g!(-32720) + 30648);
        }
        let mut digits = 0u64;
        if src != dst {
            let mut cur = src;
            loop {
                if rd32(dbg) != 0 {
                    names::debug_printf(g!(-32720) + 30680, cur);
                }
                if cur == u64::MAX {
                    names::print_value(g!(-32720) + 30688);
                    return 240;
                }
                let rc = blk + (cur << 9);
                let router_up = rd8(rc + 32) == 2 && rd16(rc + 38) & 1 == 1;
                if same_grp && router_up {
                    names::format_two_values(g!(-32720) + 30752, cur);
                    return 240;
                }
                if same_id && !router_up && id != rd8(rc + 161) {
                    names::format_two_values(g!(-32720) + 30792, cur);
                    return 240;
                }
                digits <<= 4;
                let next = lws(tbl + 4 * (dst + (cur << 9))) as u64;
                let mut cnt = 0u64;
                let mut k = 0u64;
                while k < 6 {
                    if lh(rc + 64 + 16 * k) as u64 == next {
                        cnt += 1;
                    }
                    k += 1;
                }
                let mut port = 7u64;
                let mut rank = 0i64;
                k = 0;
                while k < 6 {
                    if lh(rc + 64 + 16 * k) as u64 == next {
                        if rank == rem_s(sel as i32, cnt as i32) as i64 {
                            port = k + 1;
                            break;
                        }
                        rank += 1;
                    }
                    k += 1;
                }
                digits |= port;
                cur = next;
                if dst == next {
                    break;
                }
            }
        }
        if rd32(dbg) != 0 {
            names::debug_printf(g!(-32720) + 1020);
        }
        let mut port = 1u64;
        while port < 7 && lh(rb + 64 + 16 * (port - 1)) as u64 != sel {
            port += 1;
        }
        digits = (digits << 4) | port;
        let mut out = 0u64;
        loop {
            out = (out << 4) | (digits & 0xf);
            digits >>= 4;
            if digits == 0 {
                return out;
            }
        }
    }
}

/// `lw` at a constant offset, so a stack table's base stays one register.
#[inline(always)]
unsafe fn lwo<const O: i64>(a: u64) -> i64 {
    let v: i64;
    unsafe { asm!("lw {v}, {o}({a})", v = out(reg) v, o = const O, a = in(reg) a, options(nostack, preserves_flags)) };
    v
}

/// `sw` at a constant offset.
#[inline(always)]
unsafe fn swo<const O: i64>(a: u64, v: u64) {
    unsafe { asm!("sw {v}, {o}({a})", v = in(reg) v, o = const O, a = in(reg) a, options(nostack, preserves_flags)) };
}

/// One breadth-first sweep of 0x1eabc over the frame at `s` (queue words at +2048, head +8232, tail +8236, first hops +4136, reached marks +6184): accepts the routers linked
/// from each queued record that the sweep (`second` picks which) allows, queues them and stores for each member of group `x` the next hop toward it in `tbl`.
#[inline(always)]
unsafe fn spread_hops(blk: u64, n: i64, grp: u64, tbl: u64, x: u64, s: u64, second: bool) {
    unsafe {
        while lwo::<8232>(s) != lwo::<8236>(s) {
            let cur = lwo::<2048>(s + 4 * lwo::<8232>(s) as u64) as u64;
            let from = lwo::<4136>(s + 4 * cur);
            names::step_wrap(s + 8232);
            let rc = blk + (cur << 9);
            let mut k = 0u64;
            while k < 6 {
                let f = lh(rc + 64 + 16 * k);
                let far = rd8(rc + 66 + 16 * k);
                k += 1;
                if f == -1 || far == 7 {
                    continue;
                }
                let rf = blk + ((f as u64) << 9);
                let fw = s + 4 * f as u64;
                if rd8(rf + 32) != 2 || (rd16(rf + 38) & 1 != 0) == second || lwo::<6184>(fw) != 0 {
                    continue;
                }
                if !second && rd8(rc + 32) == 2 && rd16(rc + 38) & 1 == 1 && (rd8(rc + 36) != 0 || rd8(rf + 36) != 0) {
                    continue;
                }
                swo::<6184>(fw, 1);
                swo::<2048>(s + 4 * lwo::<8236>(s) as u64, f as u64);
                names::step_wrap(s + 8236);
                let mut j = 0u64;
                while (j as i64) < n {
                    if lws(grp + 4 * j) as u64 == x {
                        let at = tbl + 4 * (j + ((f as u64) << 9));
                        if from == -1 {
                            swo::<4136>(fw, f as u64);
                            sw(at, cur);
                        } else {
                            swo::<4136>(fw, from as u64);
                            sw(at, lwu(tbl + 4 * (from as u64 + ((f as u64) << 9))));
                        }
                    }
                    j += 1;
                }
            }
        }
    }
}

/// 0x1eabc: `(blk, grp, tbl)`: builds the next-hop table `tbl[from * 512 + to]` of the router network. For each distinct value in `grp` (a word per record, -1 for none) it spreads from all
/// the records holding it, first over routers with bit 0 of the half at +38 set, then over those with it clear, and marks the group done.
#[inline(never)]
#[unsafe(export_name = "rb_fn_1eabc")]
#[unsafe(link_section = ".text.fn_1eabc")]
pub unsafe extern "C" fn build_next_hop_table(blk: u64, grp: u64, tbl: u64) {
    unsafe {
        let mut frame = MaybeUninit::<[u64; 1030]>::uninit();
        asm!("/* {0} */", in(reg) frame.as_mut_ptr(), options(nostack));
        let s = frame.as_mut_ptr() as u64;
        let n = lws(blk + 8);
        let mut i = 0u64;
        while (i as i64) < n {
            let x = lws(grp + 4 * i) as u64;
            if x == u64::MAX || lwo::<0>(s + 4 * i) != 0 {
                i += 1;
                continue;
            }
            let mut j = 0u64;
            while (j as i64) < n {
                swo::<4136>(s + 4 * j, u64::MAX);
                swo::<6184>(s + 4 * j, 0);
                j += 1;
            }
            swo::<8232>(s, 0);
            swo::<8236>(s, 0);
            j = 0;
            while (j as i64) < n {
                if lws(grp + 4 * j) as u64 == x {
                    let t = lwo::<8236>(s) as u64;
                    swo::<8236>(s, t + 1);
                    swo::<4136>(s + 4 * j, u64::MAX);
                    swo::<2048>(s + 4 * t, j);
                    swo::<6184>(s + 4 * j, 1);
                }
                j += 1;
            }
            if lwo::<8236>(s) != 0 {
                spread_hops(blk, n, grp, tbl, x, s, false);
            }
            j = 0;
            while (j as i64) < n {
                swo::<4136>(s + 4 * j, u64::MAX);
                j += 1;
            }
            swo::<8232>(s, 0);
            swo::<8236>(s, 0);
            j = 0;
            while (j as i64) < n {
                if lwo::<6184>(s + 4 * j) != 0 {
                    let t = lwo::<8236>(s) as u64;
                    swo::<8236>(s, t + 1);
                    swo::<2048>(s + 4 * t, j);
                }
                j += 1;
            }
            if lwo::<8236>(s) != 0 {
                spread_hops(blk, n, grp, tbl, x, s, true);
            }
            j = 0;
            while (j as i64) < n {
                if lws(grp + 4 * j) as u64 == x {
                    swo::<0>(s + 4 * j, 1);
                }
                j += 1;
            }
            i += 1;
        }
    }
}



/// Prints the table rows `buf` holds, one line per router record, under the header at the PROM's gp-32624 plus `hdr`.
#[inline(always)]
unsafe fn print_route_rows(blk: u64, buf: u64, hdr: u64) {
    unsafe {
        let nl = g!(-32624) + 1020;
        names::debug_printf(nl);
        names::debug_printf(g!(-32624) + hdr);
        let mut i = 0u64;
        while (i as i64) < lws(blk + 8) {
            if rd8(blk + 512 * i + 32) == 2 {
                let mut j = 0u64;
                while (j as i64) < lws(blk + 8) {
                    if rd8(blk + 512 * j + 32) == 2 {
                        names::debug_printf(g!(-32624) + 30600, lw(buf + 2048 * i + 4 * j) as u64);
                    }
                    j += 1;
                }
                names::debug_printf(nl);
            }
            i += 1;
        }
        names::debug_printf(nl);
    }
}

/// 0x1fb4c: `(blk, buf)`: sizes the routing tables in a 1 MB scratch arena (0x1ff64), counts the links (0x1f820), builds the adjacency matrices both ways round (0x1f5b4, 0x1f00c),
/// then the next-hop table into `buf` (0x1eabc), printing the matrix before and the table after when the debug flag is set. Gives 0.
#[inline(never)]
#[unsafe(export_name = "rb_fn_1fb4c")]
#[unsafe(link_section = ".text.fn_1fb4c")]
pub unsafe extern "C" fn assign_routes(blk: u64, buf: u64) -> i64 {
    unsafe {
        let mut counts = MaybeUninit::<[u64; 256]>::uninit();
        let c = counts.as_mut_ptr() as u64;
        let tbl = names::bump_alloc(0x100000);
        names::store_link_counts(blk, c);
        names::build_adjacency_matrices_small(blk, 0, 1, tbl, c);
        names::build_adjacency_matrices(blk, 0, 1, tbl, buf);
        names::build_adjacency_matrices_small(blk, 1, 0, tbl, c);
        names::build_adjacency_matrices(blk, 1, 0, tbl, buf);
        if rd32(g!(-32616)) != 0 {
            print_route_rows(blk, buf, 30528);
        }
        names::build_next_hop_table(blk, c, buf);
        if rd32(g!(-32616)) != 0 {
            print_route_rows(blk, buf, 30608);
        }
        0
    }
}



/// Releases the router lock, printing the failure; true when it was released.
#[inline(always)]
unsafe fn unlock_router(h: u64) -> bool {
    unsafe {
        let r = names::release_router_lock(h);
        if r < 0 {
            fn_569cc_text(g!(-32624) + 25112, h, names::vector_error_text(r as u64));
            return false;
        }
        true
    }
}

/// Prints `fmt` with the router handle and an error text.
#[inline(always)]
unsafe fn fn_569cc_text(fmt: u64, h: u64, text: u64) {
    unsafe { names::console_printf(fmt, h, text) };
}

/// 0x21f44 (with the tail SGI's file lists as 0x22120): `(h, buf)`: reads the router's ID register (0x20) into `buf`; when its low 48 bits are clear, locks the router (0x3c5cc),
/// reads the register again and, still zero, reads the router's NIC (0x216f8; a failure is only reported) and writes it back with the top 16 bits kept. Unlocks and gives 0, or -1 after printing a failure.
#[inline(never)]
#[unsafe(export_name = "rb_fn_21f44")]
#[unsafe(link_section = ".text.fn_21f44")]
pub unsafe extern "C" fn cache_router_nic(h: u64, buf: u64) -> i64 {
    unsafe {
        let mut nic = MaybeUninit::<u64>::uninit();
        let r = names::hub_block_read_local(h, 0, 32, buf);
        if r < 0 {
            fn_569cc_text(g!(-32624) + 25000, h, names::vector_error_text(r as u64));
            return -1;
        }
        if rd64(buf) << 16 != 0 {
            return 0;
        }
        let r = names::acquire_router_lock(h, 10000, k!(3_000_000u64));
        if r < 0 {
            fn_569cc_text(g!(-32624) + 25056, h, names::vector_error_text(r as u64));
            return -1;
        }
        let ok = 'locked: {
            let r = names::hub_block_read_local(h, 0, 32, buf);
            if r < 0 {
                fn_569cc_text(g!(-32624) + 25000, h, names::vector_error_text(r as u64));
                break 'locked false;
            }
            if rd64(buf) << 16 != 0 {
                break 'locked true;
            }
            if names::read_router_nic(h, nic.as_mut_ptr() as u64) < 0 {
                names::console_printf(g!(-32624) + 25168, h);
            }
            let v = rd64(nic.as_mut_ptr() as u64) | (rd64(buf) & (u64::MAX << 48));
            wr64(buf, v);
            let r = names::hub_block_write_local(h, 0, 32, v);
            if r < 0 {
                fn_569cc_text(g!(-32624) + 25248, h, names::vector_error_text(r as u64));
                break 'locked false;
            }
            true
        };
        if unlock_router(h) && ok { 0 } else { -1 }
    }
}



/// 0x3c5a8: `(route)`: releases the lock on the router a route reaches by writing 0 to its register at 40 (0x5390c). Gives that call's code.
#[inline(never)]
#[unsafe(export_name = "rb_fn_3c5a8")]
#[unsafe(link_section = ".text.fn_3c5a8")]
pub unsafe extern "C" fn release_router_lock(route: u64) -> i64 {
    unsafe { names::hub_block_write_local(route, 0, 40, 0) }
}

/// 0x230fc: `(blk, idx, port, _, h, out)`: reads register 0x600000 through `h` into `out` (0x53954), retrying once after a failure; a second failure marks record `idx` (bit 25 of +36
/// for type 1, else bit `port` of +160). Gives the last code.
#[inline(never)]
#[unsafe(export_name = "rb_fn_230fc")]
#[unsafe(link_section = ".text.ovf.fn_230fc")]
pub unsafe extern "C" fn read_chip_id(blk: u64, idx: u64, port: u64, _a3: u64, h: u64, out: u64) -> i64 {
    unsafe {
        let mut spill = MaybeUninit::<[u64; 3]>::uninit();
        let sp = spill.as_mut_ptr() as *mut u64;
        keep(sp, port);
        keep(sp.add(1), blk);
        keep(sp.add(2), idx);
        let mut r = names::hub_block_read_local(h, 0, 0x600000, out);
        if lw(g!(-32616)) != 0 {
            names::debug_printf(g!(-32624) + 24512, h, rd64(out), r);
        }
        if r < 0 {
            let t = names::vector_error_text(r as u64);
            names::console_printf(g!(-32624) + 24552, h, t);
            r = names::hub_block_read_local(h, 0, 0x600000, out);
            if r < 0 {
                let t = names::vector_error_text(r as u64);
                names::console_printf(g!(-32624) + 24608, h, t);
                let e = sp.add(1).read_volatile() + (sp.add(2).read_volatile() << 9);
                if rd8(e + 32) == 1 {
                    wr32(e + 36, rd32(e + 36) | 0x200_0000);
                } else {
                    wr8(e + 160, rd8(e + 160) | bit32(sp.read_volatile()) as u8);
                }
            }
        }
        r
    }
}

/// `1 << n` as `sllv` does it: 32 bits, by the low five bits of `n`.
#[inline(always)]
fn bit32(n: u64) -> u32 {
    let r: u32;
    unsafe { asm!("li {r}, 1", "sllv {r}, {r}, {n}", n = in(reg) n, r = out(reg) r, options(nomem, nostack, preserves_flags)) };
    r
}

/// The record of entry `i` in the topology `blk`.
#[inline(always)]
fn ent(blk: u64, i: i64) -> u64 {
    blk.wrapping_add((i as u64) << 9)
}

/// The record port `p` of record `x` links to: a half at +144, the port slots counting down by 16.
#[inline(always)]
unsafe fn port_link(blk: u64, x: i64, p: u64) -> i64 {
    unsafe { lh(ent(blk, x) + 144 - 16 * p) }
}

#[inline(always)]
unsafe fn is_router(blk: u64, x: i64) -> bool {
    unsafe { rd8(ent(blk, x) + 32) == 2 }
}

/// Bit 0 of the half at +38 of record `x`.
#[inline(always)]
unsafe fn side(blk: u64, x: i64) -> u64 {
    unsafe { rd16(ent(blk, x) + 38) as u64 & 1 }
}

/// Bit 4 of the byte at +147 of record `x`'s slot for port `p`.
#[inline(always)]
unsafe fn port_flag(blk: u64, x: i64, p: u64) -> bool {
    unsafe { rd8(ent(blk, x) + 147 - 16 * p) & 0x10 != 0 }
}

/// A far end `n` that counts: not the record itself, not unlinked, a router on the same side as `nb`.
#[inline(always)]
unsafe fn counts(blk: u64, idx: i64, nb: i64, n: i64) -> bool {
    unsafe { n != idx && n != -1 && is_router(blk, n) && side(blk, nb) == side(blk, n) }
}

/// 0x20d08: `(blk, idx)`: for each same-side router neighbour of record `idx`, tallies the far ends its other ports reach by their flag (bit 4 of +147): -1 through 0x20ca4 on a clash
/// or when only flagged ends exist (code 7); an unlinked far port pair is joined in place (0x2026c) and lit (0x217b0). 0 when all is well.
#[inline(never)]
#[unsafe(export_name = "rb_fn_20d08")]
#[unsafe(link_section = ".text.fn_20d08")]
pub unsafe extern "C" fn check_module_links(blk: u64, idx: u64) -> i64 {
    unsafe {
        let idx = idx as i64;
        if lw(g!(-32608) + 28736) != 0 {
            names::debug_printf(g!(-32624) + 29128, idx as u64);
        }
        let mut p1 = 0u64;
        while p1 < 6 {
            let nb = port_link(blk, idx, p1);
            if nb != -1 && is_router(blk, nb) && side(blk, idx) == side(blk, nb) {
                let mut t1 = 0u32;
                let mut t2 = 0u32;
                let mut p = 0u64;
                while p < 6 {
                    if p != p1 {
                        let l = port_link(blk, idx, p);
                        let n = port_link(blk, nb, p);
                        if nb != l && l != -1 && is_router(blk, l) && side(blk, idx) == side(blk, l) {
                            if port_flag(blk, idx, p) {
                                t2 += 1;
                            } else {
                                t1 += 1;
                            }
                            if counts(blk, idx, nb, n) {
                                if port_flag(blk, nb, p) {
                                    t2 += 1;
                                } else {
                                    t1 += 1;
                                }
                            }
                            if port_flag(blk, idx, p) {
                                p += 1;
                                continue;
                            }
                            let m = port_link(blk, l, p1);
                            if m != idx && m != -1 && is_router(blk, m) && side(blk, nb) == side(blk, m) {
                                if port_flag(blk, nb, p) {
                                    t2 += 1;
                                } else {
                                    t1 += 1;
                                    if n != m {
                                        let bit = 5 - p;
                                        if n == -1 && port_link(blk, m, p) == -1 {
                                            let r = ent(blk, nb);
                                            names::console_printf(g!(-32624) + 29152, rd8(r + 37) as u64, rd8(r + 162) as u64, 6 - p);
                                            names::console_printf(g!(-32624) + 29240);
                                            let mask = (1u32 << bit) as u64 & 0xff;
                                            names::set_router_port_leds(blk, nb as u64, mask);
                                            names::set_router_port_leds(blk, m as u64, mask);
                                            names::link_records(blk + 32, nb as u64, m as u64, 6 - p);
                                        } else {
                                            names::report_module_configuration_error(blk, nb as u64, (1u32 << bit) as u64 & 0xff, g!(-32624) + 29296);
                                            return -1;
                                        }
                                    }
                                }
                            }
                            p += 1;
                            continue;
                        }
                        if counts(blk, idx, nb, n) {
                            if port_flag(blk, nb, p) {
                                t2 += 1;
                            } else {
                                t1 += 1;
                            }
                        }
                    }
                    p += 1;
                }
                if t2 != 0 && t1 == 0 {
                    names::report_module_configuration_error(blk, idx as u64, 7, g!(-32624) + 29352);
                    return -1;
                }
            }
            p1 += 1;
        }
        0
    }
}

/// Whether the PROM's verbose flag (the word at 28736 off the pool at gp-32608) is set.
#[inline(always)]
unsafe fn verbose() -> bool {
    unsafe { lw(g!(-32608) + 28736) != 0 }
}



/// SGI's frame for 0x204d4 below its saved registers: the two queues, the bitmap of numbers in use, then twenty words of its own state. Its callees get the queues and the
/// bitmap at these offsets from sp, so this is the only stack object and the compiler has no slot of its own to put below it.
#[repr(C)]
struct MetaFrame {
    queue: [[u8; 4104]; 2],
    used: [u64; 16],
    state: [u64; 20],
}

/// `ent` behind a barrier: the compiler cannot split the sum and carry `blk` plus each field offset in its own register across the calls.
#[inline(always)]
fn recq(blk: u64, i: i64) -> u64 {
    opaque(ent(blk, i))
}

/// An address in the frame. The big-endian build forms it from sp where it is used, as SGI's does; the little-endian build has spill slots below the frame, so it starts from `$fp`.
macro_rules! spx {
    ($fp:expr, $off:expr) => {{
        #[cfg(target_endian = "big")]
        let r: u64 = {
            let r: u64;
            unsafe { asm!("daddiu {r}, $sp, {o}", r = out(reg) r, o = const $off, options(nomem, nostack, preserves_flags)) };
            r
        };
        #[cfg(target_endian = "little")]
        let r = $fp as u64 + $off;
        r
    }};
}

/// The low half of `v`, sign-extended.
#[inline(always)]
fn half(v: i64) -> i64 {
    v as i16 as i64
}

/// 0x204d4: `(blk, hub, ptype, mptype, mask)`: walks the routers from the one `hub` plugs into and numbers them (and a plain router's hubs) in the half at +34, ports whose code in
/// `mptype` has bit 6 taking the lowest numbers free in `mask`. -1 when a number is used twice or 0x1ffcc finds a port mask wrong, else 0.
#[inline(never)]
#[unsafe(export_name = "rb_fn_204d4")]
#[unsafe(link_section = ".text.fn_204d4")]
pub unsafe extern "C" fn assign_meta_ports(blk: u64, hub: u64, ptype: u64, mptype: u64, mask: u64) -> i64 {
    unsafe {
        let mut frame = MaybeUninit::<MetaFrame>::uninit();
        let fp = frame.as_mut_ptr();
        let st = addr_of_mut!((*fp).state) as *mut u64;
        asm!("/* {0} */", in(reg) fp, options(nostack));
        let start = lh(recq(blk, hub as i64) + 48);
        names::reset_walk_marks_and_queue(blk, spx!(fp, 0), start as u64);
        names::queue_clear(spx!(fp, 4104));
        for i in 0..16 {
            ((spx!(fp, 8208) as *mut u64).add(i)).write_volatile(0);
        }
        if lh(recq(blk, start) + 34) == -1 {
            wr16(recq(blk, start) + 34, 0);
        }
        keep(st, ptype);
        keep(st.add(4), mask);
        let mut next = 0u64;
        loop {
            if names::queue_is_empty(spx!(fp, 0)) != 0 && names::queue_is_empty(spx!(fp, 4104)) != 0 {
                return 0;
            }
            let q = if names::queue_is_empty(spx!(fp, 0)) == 0 { spx!(fp, 0) } else { spx!(fp, 4104) };
            keep(st.add(1), names::queue_pop(q) as u64);
            let rec = recq(blk, st.add(1).read_volatile() as i64);
            let flags = rd16(rec + 38) as u64;
            if rd8(rec + 32) != 2 || lh(rec + 34) == -1 || (flags >> 4) & 0xf != 1 {
                names::console_printf(g!(-32624) + 28624, st.add(1).read_volatile());
                return -1;
            }
            keep(st.add(2), ((flags >> 8) & 0xf) + 1 << 8);
            let mut meta = flags & 1;
            if meta != 0 {
                let mut s = rec;
                let mut p = mptype;
                let mut n = 6u64;
                while n != 0 {
                    let nbi = lh(s + 144);
                    if rd8(p + 6) & 0x40 != 0 && nbi != -1 {
                        let r = names::compare_link_nibbles(rec + 32, recq(blk, nbi) + 32);
                        if r >= 0 {
                            wr8(p + 6, r as u8);
                            keep(st.add(4), half(st.add(4).read_volatile() as i64 | bit32(r as u64) as i64) as u64);
                            if verbose() {
                                names::debug_printf(g!(-32624) + 28664, n, lh(recq(blk, lh(s + 144)) + 34) as u64);
                                names::debug_printf(g!(-32624) + 28688, n, rd8(p + 6) as u64);
                                names::debug_printf(g!(-32624) + 28728, n, st.add(4).read_volatile());
                            }
                        }
                    }
                    s -= 16;
                    p -= 1;
                    n -= 1;
                }
                s = rec;
                p = mptype;
                n = 6;
                while n != 0 {
                    let nbi = lh(s + 144);
                    if rd8(p + 6) & 0x40 != 0 && nbi != -1 {
                        while (st.add(4).read_volatile() as i32 >> (next & 31)) & 1 != 0 {
                            next = (next + 1) & 0xff;
                        }
                        wr8(p + 6, next as u8);
                        next = (next + 1) & 0xff;
                        if verbose() {
                            names::debug_printf(g!(-32624) + 28664, n, lh(recq(blk, nbi) + 34) as u64);
                            names::debug_printf(g!(-32624) + 28688, n, rd8(p + 6) as u64);
                        }
                    }
                    s -= 16;
                    p -= 1;
                    n -= 1;
                }
                meta = rd16(rec + 38) as u64 & 1;
            }
            if verbose() {
                if meta == 0 {
                    names::debug_printf(g!(-32624) + 28808, st.add(1).read_volatile(), lh(rec + 34) as u64);
                } else {
                    names::debug_printf(g!(-32624) + 28752, st.add(1).read_volatile(), lh(rec + 34) as u64);
                }
                meta = rd16(rec + 38) as u64 & 1;
            }
            if meta == 0 {
                if names::bit_clear(lh(rec + 34) as u64, spx!(fp, 8208)) == 0 {
                    names::console_printf(g!(-32624) + 28856);
                    return -1;
                }
                let id = lh(rec + 34) as u64;
                let w = (spx!(fp, 8208) as *mut u64).add(opaque(id >> 6) as usize);
                w.write(w.read() | 1u64 << (id & 63));
            }
            let mut s = rec;
            let mut p = mptype;
            let mut n = 6u64;
            while n != 0 {
                let nbi = lh(s + 144);
                if nbi != -1 && rd8(recq(blk, nbi) + 32) == 2 && rd8(s + 147) & 0x10 == 0 {
                    if verbose() {
                        names::debug_printf(g!(-32624) + 28920, n);
                    }
                    let nb = recq(blk, lh(s + 144));
                    keep(st.add(3), (rd16(nb + 38) as u64 >> 4) & 0xf);
                    if st.add(3).read_volatile() == 2 || names::compare_link_nibbles(rec + 32, nb + 32) >= 0 {
                        if verbose() {
                            names::debug_printf(g!(-32624) + 28968, lh(nb + 34) as u64, st.add(3).read_volatile());
                        }
                    } else {
                        let id = lh(rec + 34);
                        let new = if rd16(rec + 38) & 1 == 0 {
                            if rd16(nb + 38) & 1 == 0 { id ^ bit32(rd8(st.read_volatile() + n) as u64) as i64 } else { id }
                        } else if rd16(nb + 38) & 1 == 0 {
                            ((id & 0xf) as i32 | ((rd8(p + 6) as i32 + (id as i32 >> 4)) << 4)) as i64
                        } else {
                            id ^ bit32(rd8(p + 6) as u64) as i64
                        };
                        let new = half(new);
                        wr16(nb + 34, new as u16);
                        if verbose() {
                            names::debug_printf(g!(-32624) + 28944, new as u64, st.add(3).read_volatile());
                        }
                    }
                    if st.add(3).read_volatile() == 0 {
                        let nf = st.add(2).read_volatile() | (rd16(nb + 38) as u64 & 0xff0f | 0x10) & 0xf0ff;
                        wr16(nb + 38, nf as u16);
                        names::queue_push(if nf & 1 == 0 { spx!(fp, 0) } else { spx!(fp, 4104) }, lh(s + 144) as u64);
                    }
                }
                s -= 16;
                p -= 1;
                n -= 1;
            }
            let m = names::link_mask(blk + 32, st.add(1).read_volatile()) & 0xff;
            if m != 0 {
                names::report_module_configuration_error(blk, st.add(1).read_volatile(), m, g!(-32624) + 29000);
                names::console_printf(g!(-32624) + 29032);
                return -1;
            }
            let nf = (rd16(rec + 38) as u64 & 0xff0f) | 0x20;
            wr16(rec + 38, nf as u16);
            if nf & 1 == 0 {
                let mut j = 0i64;
                let mut s = rec;
                let mut n = 6u64;
                while n != 0 {
                    let nbi = lh(s + 144);
                    if nbi != -1 && rd8(recq(blk, nbi) + 32) == 1 {
                        wr16(recq(blk, nbi) + 34, (lh(rec + 34) + j) as u16);
                        j += 1;
                    }
                    s -= 16;
                    n -= 1;
                }
            }
        }
    }
}

/// 0x21140: `(blk, idx, ptypes, multi)`: works out the type byte of each of router `idx`'s six ports, last first (bit 6, 0x10 for a pair whose ends differ, 0x20 for a
/// metarouter link), fills `ptypes[port]` where bit 7 asks and reports a clash or too many ports of one kind through 0x20ca4. -1 on a clash with a fixed byte, 1 on the other
/// errors, else 0; `*multi` becomes 1 for a metarouter with two or more router pairs.
#[inline(never)]
#[unsafe(export_name = "rb_fn_21140")]
#[unsafe(link_section = ".text.fn_21140")]
pub unsafe extern "C" fn assign_router_port_types(blk: u64, idx: u64, ptypes: u64, multi: *mut u32) -> i64 {
    unsafe {
        let modules = lw(blk + 20);
        if verbose() {
            names::debug_printf(g!(-32624) + 29384);
        }
        // Counts and port masks live in the frame, as in SGI's: n_hub, m_hub, n_meta, m_meta, n_pair, n_diff, m_diff, seen.
        let mut state = MaybeUninit::<[u64; 8]>::uninit();
        let st = state.as_mut_ptr() as *mut u64;
        let mut text = MaybeUninit::<[u64; 12]>::uninit();
        let buf = text.as_mut_ptr() as u64;
        for i in 0..8 {
            st.add(i).write_volatile(0);
        }
        let rec = ent(blk, idx as i64);
        let mut slot = rec;
        let mut p = ptypes;
        let mut bit = 5u64;
        while slot != rec.wrapping_sub(96) {
            let nb = lh(slot + 144);
            if nb as u64 != k!(u64::MAX) {
                let nrec = ent(blk, nb);
                let kind = rd8(nrec + 32);
                let mut t = kind | 0x40;
                if kind as u64 & 0xf == k!(1) {
                    st.add(0).write_volatile(st.add(0).read_volatile() + 1);
                    st.add(1).write_volatile((st.add(1).read_volatile() | bit32(bit) as u64) & 0xff);
                }
                if kind as u64 & 0xf == k!(2) {
                    if lh(rec + 34) as u64 != k!(u64::MAX) && lh(nrec + 34) as u64 != k!(u64::MAX) {
                        let v = names::compare_link_nibbles(rec + 32, nrec + 32);
                        if v >= 0 {
                            let mut cur = rd8(p + 6) as i64;
                            if cur & 0xc0 != 0 {
                                if verbose() {
                                    names::debug_printf(g!(-32624) + 29408, v, bit + 1);
                                }
                                cur = v & 0xff;
                                wr8(p + 6, v as u8);
                            }
                            if v != cur {
                                names::format_string(buf, g!(-32624) + 29440, cur, v);
                                names::report_module_configuration_error(blk, idx, bit32(bit) as u64 & 0xff, buf);
                            }
                        }
                    }
                    if rd16(nrec + 38) & 1 == 0 {
                        st.add(4).write_volatile(st.add(4).read_volatile() + 1);
                        if rd16(rec + 38) & 1 == 0 {
                            let far = rd8(slot + 146) as u64;
                            if bit + 1 != far {
                                names::format_string(buf, g!(-32624) + 29504);
                                names::report_module_configuration_error(blk, idx, bit32(bit) as u64 & 0xff, buf);
                                return 1;
                            }
                            if rd8(rec + 162) != rd8(nrec + 162) {
                                if st.add(7).read_volatile() == 0 && names::find_matching_router(blk, idx) == nb {
                                    st.add(7).write_volatile(1);
                                } else {
                                    st.add(5).write_volatile(st.add(5).read_volatile() + 1);
                                    wr8(slot + 147, rd8(slot + 147) | 0x10);
                                    t = (t & 0xcf) | 0x10;
                                    st.add(6).write_volatile((st.add(6).read_volatile() | bit32(bit) as u64) & 0xff);
                                    let far_slot = nrec + (far << 4);
                                    wr8(far_slot + 51, rd8(far_slot + 51) | 0x10);
                                }
                            }
                        }
                    } else {
                        st.add(2).write_volatile(st.add(2).read_volatile() + 1);
                        t = (t & 0xcf) | 0x20;
                        st.add(3).write_volatile((st.add(3).read_volatile() | bit32(bit) as u64) & 0xff);
                    }
                }
                let cur = rd8(p + 6);
                if cur & 0x40 != 0 && t != cur {
                    if verbose() {
                        names::debug_printf(g!(-32624) + 29544, t as u64, cur as u64);
                    }
                    names::format_string(buf, g!(-32624) + 29584);
                    names::report_module_configuration_error(blk, idx, bit32(bit) as u64 & 0xff, buf);
                    return -1;
                }
                if cur & 0x80 != 0 && cur & 0xf == 0 {
                    if verbose() {
                        if rd16(rec + 38) & 1 == 0 {
                            names::debug_printf(g!(-32624) + 29640, bit + 1, t as u64);
                        } else {
                            names::debug_printf(g!(-32624) + 29616, bit + 1, t as u64);
                        }
                    }
                    wr8(p + 6, t);
                }
            }
            slot = opaque(slot - 16);
            p -= 1;
            bit = bit.wrapping_sub(1);
        }
        let meta = rd16(rec + 38) & 1 != 0;
        let (n_hub, m_hub, n_meta, m_meta) = (st.read_volatile() as i64, st.add(1).read_volatile(), st.add(2).read_volatile() as i64, st.add(3).read_volatile());
        let (n_pair, n_diff, m_diff) = (st.add(4).read_volatile() as i64, st.add(5).read_volatile() as i64, st.add(6).read_volatile());
        if n_pair > 1 && meta {
            *multi = 1;
        }
        if n_meta >= 2 && !meta {
            names::format_string(buf, g!(-32624) + 29664);
            names::report_module_configuration_error(blk, idx, m_meta, buf);
            return 1;
        }
        if n_hub != 0 && meta {
            names::format_string(buf, g!(-32624) + 29696);
            names::report_module_configuration_error(blk, idx, m_hub, buf);
            return 1;
        }
        if n_hub >= 3 && modules >= 3 {
            names::format_string(buf, g!(-32624) + 29728, n_hub);
            names::report_module_configuration_error(blk, idx, m_hub, buf);
            return 1;
        }
        if n_diff != 0 && modules >= 9 {
            names::format_string(buf, g!(-32624) + 29768);
            names::report_module_configuration_error(blk, idx, m_diff, buf);
            return 1;
        }
        if n_diff >= 2 && (names::get_f0() << 4) as i64 >= 0 {
            names::format_string(buf, g!(-32624) + 29816);
            names::report_module_configuration_error(blk, idx, m_diff, buf);
            return 1;
        }
        0
    }
}



/// 0x240b8: `(h, v)`: read-modify-write of register 0x600000 through `h`: the bits the mask at gp-30592 keeps, `v` in bits 8 and up. 0, or the failed access's code.
#[inline(never)]
#[unsafe(export_name = "rb_fn_240b8")]
#[unsafe(link_section = ".text.fn_240b8")]
pub unsafe extern "C" fn set_chip_id_field(h: u64, v: u64) -> i64 {
    unsafe {
        let mut s = MaybeUninit::<u64>::uninit();
        let r = names::hub_block_read_local(h, 0, 0x600000, s.as_mut_ptr() as u64);
        if r < 0 {
            return r;
        }
        let w = (rd64(s.as_mut_ptr() as u64) & g!(-30592)) | (v << 8);
        let r = names::hub_block_write_local(h, 0, 0x600000, w);
        if r < 0 { r } else { 0 }
    }
}

/// 0x3cd10: `(blk, rec, module)`: 1 when the meta port check (0x3cbac) finds ports of `rec` that lead to `module` and two or more are set in its mask (0x3cb68).
#[inline(never)]
#[unsafe(export_name = "rb_fn_3cd10")]
#[unsafe(link_section = ".text.ovf.fn_3cd10")]
pub unsafe extern "C" fn has_several_meta_ports(blk: u64, rec: u64, module: u64) -> bool {
    unsafe {
        let mut mask = MaybeUninit::<u64>::uninit();
        if names::check_meta_ports(blk, rec, module, mask.as_mut_ptr() as u64) == 0 {
            return false;
        }
        names::at_most_one_bit(rd64(mask.as_mut_ptr() as u64)) == 0
    }
}

/// 0x3ba14: `(nasid, slot, board, entry)`: the router board in the node's board list (kind 0x31 for slot -1, else 0x3ac70) and its first type 9 entry, stored through
/// the pointers that are not null. 0, or -1 when either is missing.
#[inline(never)]
#[unsafe(export_name = "rb_fn_3ba14")]
#[unsafe(link_section = ".text.fn_3ba14")]
pub unsafe extern "C" fn find_node_router_entry(nasid: u64, slot: u64, board: *mut u64, entry: *mut u64) -> i64 {
    unsafe {
        let base = nasid << 32;
        let pfx = k!(0x9600_0000_0000_0000u64);
        let hub = pfx.wrapping_add(base);
        let w = lw((hub | (rd64((hub | 0x2000) + 0x48) & 0xff_ffff_ffff)) + 0x14);
        let head = if w == 0 { 0 } else { pfx | ((w as u64).wrapping_add(base) & 0xff_ffff_ffff) };
        let b = if slot == u64::MAX { names::find_in_list(head, 0x31) } else { names::find_board_by_id(head) };
        if b == 0 {
            return -1;
        }
        let e = names::next_board_entry(b, 0, 9);
        if e == 0 {
            return -1;
        }
        if !board.is_null() {
            *board = b;
        }
        if !entry.is_null() {
            *entry = e;
        }
        0
    }
}



/// 0x2326c: `(blk, q, flags)`: takes records off ring `q`; a record in state 1 has each port whose byte +67 has bit 0 set identified (0x23388) and goes to state 2, any other is printed. Gives 0.
#[inline(never)]
#[unsafe(export_name = "rb_fn_2326c")]
#[unsafe(link_section = ".text.ovf.fn_2326c")]
pub unsafe extern "C" fn discover_neighbour_chain(blk: u64, q: u64, flags: u64) -> i64 {
    unsafe {
        let mut taken = MaybeUninit::<[u64; 3]>::uninit();
        let t = taken.as_mut_ptr() as *mut u64;
        while names::ring_empty(q) == 0 {
            names::ring_take(q, t as u64);
            let rec = blk.wrapping_add((lw(t as u64) as u64) << 9);
            if (rd16(rec + 38) >> 4) & 0xf == 1 {
                let end = rec + 96;
                let mut e = rec;
                let mut port = 1u64;
                while e != end {
                    if rd8(e + 67) & 1 != 0 {
                        names::identify_neighbour(blk, lw(t as u64) as u64, port, t.add(1).read_volatile(), q, flags);
                    }
                    e += 16;
                    port += 1;
                }
                let done = blk.wrapping_add((lw(t as u64) as u64) << 9);
                wr16(done + 38, (rd16(done + 38) & 0xff0f) | 0x20);
            } else {
                names::console_printf(g!(-32624) + 26704, rd64(rec + 40), t.add(1).read_volatile());
            }
        }
        0
    }
}

/// 0x23388: `(blk, idx, port, peer, q, flags)`: reads the chip ID behind `port`: a hub goes to 0x22dcc, a router to 0x22984 and, if new (state 0), is queued on `q` and set to state 1.
/// Gives that routine's result, -1 on a failed read, or 0 for an unknown chip.
#[inline(never)]
#[unsafe(export_name = "rb_fn_23388")]
#[unsafe(link_section = ".text.ovf.fn_23388")]
pub unsafe extern "C" fn identify_neighbour(blk: u64, idx: u64, port: u64, peer: u64, q: u64, flags: u64) -> i64 {
    unsafe {
        let mut chip = MaybeUninit::<u64>::uninit();
        let h = names::or_in_at_nibble_run(peer, port);
        let r = names::read_chip_id(blk, idx, port, peer, h, chip.as_mut_ptr() as u64);
        if r < 0 {
            names::console_printf(g!(-32624) + 26592);
            return r;
        }
        let chip = rd64(chip.as_mut_ptr() as u64);
        match chip & 0xf {
            0 => names::discover_hub(blk, idx, port, peer, h, chip, flags),
            1 => {
                let r = names::discover_router(blk, idx, port, peer, h, chip, flags);
                if r < 0 {
                    return r;
                }
                let rec = blk.wrapping_add((r as u64) << 9);
                if (rd16(rec + 38) >> 4) & 0xf != 0 {
                    return r;
                }
                let mut entry = MaybeUninit::<[u64; 3]>::uninit();
                let en = entry.as_mut_ptr() as *mut u64;
                wr32(en as u64, r as u32);
                en.add(1).write_volatile(h);
                en.add(2).write_volatile(chip);
                names::store_log_entry(q, en as u64);
                wr16(rec + 38, (rd16(rec + 38) & 0xff0f) | 0x10);
                r
            }
            _ => {
                names::console_printf(g!(-32624) + 26640, h, chip);
                0
            }
        }
    }
}



/// 0x3cb68: `(mask)`: 1 when at most one bit of `mask` is set, else 0.
#[inline(never)]
#[unsafe(export_name = "rb_fn_3cb68")]
#[unsafe(link_section = ".text.fn_3cb68")]
pub unsafe extern "C" fn at_most_one_bit(mask: u64) -> u64 {
    (mask & mask.wrapping_sub(1) == 0) as u64
}

/// 0x3c248: `(blk, ports, skip)`: walks the six 16-byte port records at `ports`; 0 when a port leads to a hub (kind 1) whose word at +36 lacks
/// bit 31 or bit 16, 1 otherwise. A non-zero `skip` passes every port.
#[inline(never)]
#[unsafe(export_name = "rb_fn_3c248")]
#[unsafe(link_section = ".text.fn_3c248")]
pub unsafe extern "C" fn neighbour_hubs_all_flagged(blk: u64, ports: u64, skip: u64) -> u64 {
    unsafe {
        let mut p = ports;
        while p != ports + 96 {
            let n = lh(p + 32);
            p += 16;
            if n == -1 {
                continue;
            }
            let h = blk + ((n as u64) << 9);
            if rd8(h + 32) != 1 || skip != 0 {
                continue;
            }
            let w = rd32(h + 36);
            if w & 0x8000_0000 == 0 || w & 0x1_0000 == 0 {
                return 0;
            }
        }
        1
    }
}

/// 0x3b564: `(blk, router, hub, port)`: for each live port of `router` (records from +32) that leads to a hub with bit 31 of its flags clear, finds that hub's router
/// board entry (0x3ba14, else makes one with 0x3ae4c) and stores `hub`'s halfword +2 and the 0x3af84 lookup's word at its slot for `port`. 0, or -1 after a text.
#[inline(never)]
#[unsafe(export_name = "rb_fn_3b564")]
#[unsafe(link_section = ".text.ovf.fn_3b564")]
pub unsafe extern "C" fn connect_router_ports_to_hub(blk: u64, router: u64, hub: u64, port: u64) -> i64 {
    unsafe {
        let mut id = 0u64;
        if names::find_node_board_entry(lh(hub + 2) as u64, rd64(hub + 32), &mut id as *mut u64 as u64, 0) != 0 {
            names::console_printf(g!(-31200) + 24072, lh(hub + 2) as u64);
            return -1;
        }
        let mut e = router;
        while e != router + 96 {
            let n = lh(e + 32);
            let flags = rd8(e + 35);
            e += 16;
            if n == -1 || flags & 2 != 0 {
                continue;
            }
            let h = blk + ((n as u64) << 9);
            if rd8(h + 32) != 1 || rd32(h + 36) & 0x8000_0000 != 0 {
                continue;
            }
            let mut board = 0u64;
            let mut entry = 0u64;
            let (b, en) = (&mut board as *mut u64 as u64, &mut entry as *mut u64 as u64);
            if names::find_node_router_entry(lh(h + 34) as u64, rd64(router + 8), b, en) != 0
                && names::find_partition_router_entry(blk, rd64(router + 8), b, en, rd8(router + 129) as i8 as u64, 0) != 0
            {
                names::console_printf(g!(-31200) + 24248, lh(h + 34) as u64);
                return -1;
            }
            let slot = entry + port * 8;
            wr32(slot + 0x4c, id as u32);
            wr16(slot + 0x48, rd16(hub + 2));
        }
        0
    }
}

/// 0x25ea0: `(id, req, code, out)`: writes a vector request to the network registers and polls the status for its valid bit (bit 63) up to 10000 times, printing each fault
/// it shows. 0 when clean, else -1 (also for a timeout or a down link). A code other than 1 stores the read-data register at `out`; a non-zero code writes `out` first.
#[inline(never)]
#[unsafe(export_name = "rb_fn_25ea0")]
#[unsafe(link_section = ".text.fn_25ea0")]
pub unsafe extern "C" fn poll_vector_status(id: u64, req: u64, code: u64, out: u64) -> i64 {
    unsafe {
        if names::link_is_up() == 0 {
            names::console_printf(g!(-32552) + 12272);
            return -1;
        }
        let clear = g!(-30648);
        rd64(g!(-30568));
        wr64(g!(-30560), id);
        wr64(g!(-30552), clear);
        wr64(g!(-30544), clear);
        let data = if code != 0 { rd64(out) } else { clear };
        let masked = req & 0xffff8;
        wr64(g!(-30536), data);
        wr64(g!(-30528), masked | code | (0x123 << 40));
        let mut polls = 0u64;
        let status = loop {
            let s = rd64(g!(-30520));
            if s >> 63 != 0 {
                break s;
            }
            polls += 1;
            if polls == 10000 {
                names::console_printf(g!(-32552) + 12304, 10000u64);
                if code != 1 {
                    wr64(out, rd64(g!(-30544)));
                }
                return -1;
            }
        };
        let f = g!(-32552);
        names::console_printf(f + 12352);
        names::console_printf(f + 12360);
        let mut bad = false;
        if status >> 62 & 1 != 0 {
            names::console_printf(f + 12368);
            bad = true;
        }
        match status & 7 {
            4 => {
                names::console_printf(f + 12384);
                bad = true;
            }
            5 => {
                names::console_printf(f + 12400);
                bad = true;
            }
            6 => {
                names::console_printf(f + 12416);
                bad = true;
            }
            _ => {}
        }
        if status >> 40 & 0x3ff != 0x123 {
            names::console_printf(f + 12432, status >> 32);
            bad = true;
        }
        if status >> 32 & 0xff != 0 {
            names::console_printf(f + 12456, status >> 32 & 0xff);
            bad = true;
        }
        if masked != status & g!(-30640) {
            names::console_printf(f + 12480);
            bad = true;
        }
        if bad {
            names::console_printf(f + 12504, status >> 51 & 0x3ff);
        }
        names::console_printf(f + 12520, polls);
        if bad {
            names::console_printf(f + 12536, rd64(g!(-30552)));
            names::console_printf(f + 12568, rd64(g!(-30544)));
        }
        if code != 1 {
            wr64(out, rd64(g!(-30544)));
        }
        if bad { -1 } else { 0 }
    }
}

/// A nibble difference modulo 6 as the table programming takes it: `a` less `b`, plus 6 when `a` is the smaller.
#[inline(always)]
fn turns(a: u64, b: u64) -> u64 {
    if a < b { a.wrapping_sub(b).wrapping_add(6) } else { a - b }
}

/// A 32-bit result sign-extended, as SGI's word instructions leave it.
#[inline(always)]
fn sx(v: u64) -> u64 {
    v as u32 as i32 as i64 as u64
}

/// The failed vector operation's message; gives the code.
#[inline(always)]
unsafe fn vector_op_failed(e: i64) -> i64 {
    unsafe {
        names::console_printf(g!(-32624) + 23048, names::vector_error_text(e as u64));
    }
    e
}

/// 0x23910: `(path, node, nasid)`: sets the routing table entries for `nasid` along the router path `path` (one turn nibble per hop) and then the local and remote
/// tables, as turn counts modulo 6. Gives the last write's result, 1 for a failed table read after the first, or a failed operation's code (-8 when a hop is not
/// a router or its link is down) after printing it.
#[inline(never)]
#[unsafe(export_name = "rb_fn_23910")]
#[unsafe(link_section = ".text.fn_23910")]
pub unsafe extern "C" fn program_routing_tables_along_path(path: u64, node: u64, nasid: u64) -> i64 {
    unsafe {
        let pool = g!(-32624);
        let n = names::nibble_run(path) as i64;
        if n == 0 {
            names::debug_printf(pool + 22672);
            return 0;
        }
        let off = sx(nasid << 3);
        let reg = sx(off + 0x70100);
        let mut st = 0u64;
        let sp = &mut st as *mut u64 as u64;
        let mut acc = 0u64;
        let mut i = 0u64;
        while (i as i64) < n {
            let low = names::nibbles_low(path, i);
            names::debug_printf(pool + 22720, low);
            let r = names::hub_block_read_local(low, 0, 0, sp);
            if r < 0 {
                return vector_op_failed(r);
            }
            st = rd64(sp);
            if st & 0xf != 1 {
                names::console_printf(pool + 22760, low);
                return vector_op_failed(-8);
            }
            let a = names::nibble_get(path, i);
            if st & 1u64.wrapping_shl((a * 3 + 26) as u32) == 0 {
                names::console_printf(pool + 22792, low, a);
                return vector_op_failed(-8);
            }
            let inport = st >> 46 & 7;
            names::debug_printf(pool + 22832, low, inport);
            acc = acc << 4 | inport;
            let d = turns(a, inport);
            if i == 0 {
                names::debug_printf(pool + 22872, nasid, d);
                wr64(off + g!(-30600) - 32512, d);
            } else {
                let prev = names::nibbles_low(path, i - 1);
                let pa = names::nibble_get(path, i - 1);
                names::debug_printf(pool + 22912, prev, nasid, pa, d);
                if names::hub_block_read_local(prev, 0, reg, sp) < 0 {
                    return 1;
                }
                st = rd64(sp);
                st = names::nibble_set(st, sx(pa - 1), sx(d));
                let r = names::hub_block_write_local(prev, 0, reg, st);
                if r < 0 {
                    return vector_op_failed(r);
                }
            }
            i += 1;
        }
        names::debug_printf(pool + 22976, acc);
        let last = (n - 1) as u64;
        let d = turns(names::nibble_get(acc, 0), names::nibble_get(path, last));
        names::debug_printf(pool + 23000, node, d);
        let nodeoff = sx(node << 3);
        let r = names::hub_block_write_local(path, 0, sx(nodeoff + 0x638100), d);
        if r < 0 {
            return vector_op_failed(r);
        }
        let mut ret = r;
        let reg = sx(nodeoff + 0x70100);
        let (mut j, mut k, mut m, mut p) = (0u64, 1u64, (n - 2) as u64, last);
        if n >= 2 {
            loop {
                let low = names::nibbles_low(path, p);
                let x = names::nibble_get(acc, j);
                let d = turns(names::nibble_get(acc, k), names::nibble_get(path, m));
                names::debug_printf(pool + 22912, low, node, x, d);
                let r = names::hub_block_read_local(low, 0, reg, sp);
                if r < 0 {
                    return vector_op_failed(r);
                }
                st = rd64(sp);
                st = names::nibble_set(st, sx(x - 1), sx(d));
                ret = names::hub_block_write_local(low, 0, reg, st);
                if ret < 0 {
                    return vector_op_failed(ret);
                }
                j += 1;
                p -= 1;
                m -= 1;
                k += 1;
                if j == last {
                    break;
                }
            }
        }
        ret
    }
}

/// 0x24128: `(nasid, path)`: programs the routing tables for `nasid` along `path` (0x23910), then its chip ID field (0x240b8) and the node's words at +112 and +120.
/// A NASID of 32 or more only warns; a routing failure stops after its text.
#[inline(never)]
#[unsafe(export_name = "rb_fn_24128")]
#[unsafe(link_section = ".text.fn_24128")]
pub unsafe extern "C" fn program_remote_node_id(nasid: i64, path: u64) {
    unsafe {
        let f = g!(-32592);
        if nasid >= 32 {
            names::console_printf(f + 12920);
        }
        names::console_printf(f + 12976, nasid as u64, path);
        let r = names::program_routing_tables_along_path(path, names::node_number_5ac1c(), nasid as u64);
        if r < 0 {
            names::console_printf(f + 13016, names::vector_error_text(r as u64));
            return;
        }
        names::console_printf(f + 13048, nasid as u64);
        let r = names::set_chip_id_field(path, nasid as u64);
        if r < 0 {
            names::console_printf(f + 13080, names::vector_error_text(r as u64));
        }
        let node = g!(-30856) + ((nasid as u64) << 32);
        wr64(node + 112, 1);
        wr64(node + 120, 1);
        names::console_printf(f + 13096);
    }
}

/// 0x39124: `(blk, idx, down, want)`: polls the link register (0x600108) of record `idx` every 100 ms until its bit 17 is clear (`down` set) or set (`down` clear), or the link checker
/// (0x4d61c) reports it, printing progress after each 100 polls. A partner whose id differs from `want` (when positive) is reported at most ten times. -1 after an error or an error
/// code in the register's bits 47:44 (12); a record other than the node's own is flagged instead.
#[inline(never)]
#[unsafe(export_name = "rb_fn_39124")]
#[unsafe(link_section = ".text.ovf.fn_39124")]
pub unsafe extern "C" fn wait_link_partner(blk: u64, idx: u64, down: u64, want: u64) -> i64 {
    unsafe {
        let mut seen = 0u64;
        let mut reg = 0u64;
        let mut round = 0i32;
        let pool = g!(-31216);
        let who = pool + if lw(blk + 24) as u64 == idx { 912 } else { 920 };
        let kind = pool + if down == 0 { 936 } else { 928 };
        let rec = blk + (idx << 9);
        names::debug_printf(pool + 856, who, kind, idx, rd64(rec + 64), lh(rec + 34));
        let mut quiet = true;
        let linked = loop {
            if names::vector_read_register(blk, idx, k!(0x60_0108), &mut reg as *mut u64 as u64) < 0 {
                break false;
            }
            #[cfg(target_endian = "little")]
            {
                reg = rd64(&raw mut reg as u64);
            }
            let up = reg & k!(0x2_0000) != 0;
            if if up { down != 0 } else { down == 0 } || names::poll_link(&mut seen as *mut u64 as u64) != 0 {
                break true;
            }
            if reg & k!(1u64 << 53) != 0 && names::get_f0() & k!(1u64 << 56) == 0 {
                if lw(blk + 24) as u64 == idx {
                    break false;
                }
                wr32(rec + 36, rd32(rec + 36) | 0x4001_0000);
                break true;
            }
            if reg & k!(0xfu64 << 44) == k!(0xcu64 << 44) {
                if lw(blk + 24) as u64 == idx {
                    break false;
                }
                wr32(rec + 36, rd32(rec + 36) | 0x1_0000);
                break true;
            }
            round = rem_s(round + 1, 100);
            if round == 0 {
                if quiet {
                    names::console_printf(pool + 944, rd64(rec + 64), rd8(rec + 44) as u64, rd8(rec + 43) as u64);
                    quiet = false;
                } else {
                    names::console_printf(pool + 1016);
                }
            }
            names::delay_usec(k!(100_000));
        };
        if !linked {
            names::console_printf(pool + 1144, want, lh(rec + 34));
            return -1;
        }
        if !quiet {
            names::console_printf(pool + 1020);
        }
        if (want as i64) > 0 && want != (reg >> 24) & 0xffff && lw(g!(-31208) + 21376) < 10 {
            names::console_printf(pool + 1024, want, rd64(rec + 64) & (u64::MAX >> 16), (reg >> 24) & 0xffff);
            let n = lw(g!(-31208) + 21376) as i32 + 1;
            wr32(g!(-31208) + 21376, n as u32);
            if n == 10 {
                names::console_printf(pool + 1096);
            }
        }
        0
    }
}



/// The table word and the bit of node `n` in it (bit 63 is node 0), as SGI computes them: LLVM turns this shift into a mask and a right shift that cost more.
#[inline(always)]
unsafe fn tried_slot(n: u64) -> (u64, u64) {
    let mut w = n >> 6;
    let bit: u64;
    unsafe {
        asm!("/* {0} */", inout(reg) w, options(nomem, nostack, preserves_flags));
        asm!("andi {t}, {n}, 63", "li {b}, 63", "dsubu {b}, {b}, {t}", "li {t}, 1", "dsllv {b}, {t}, {b}",
             n = in(reg) n, t = out(reg) _, b = out(reg) bit, options(pure, nomem, nostack));
    }
    (g!(-31152) + 28784 + (w << 3), bit)
}

/// 0x3c430: `(blk, nasid, router, kind, module)`: a router board record on `nasid` (0x3c074); when none can be made, tries the nodes of the other hub entries of `module`,
/// each once (a 320-bit table at gp-31152 marks the tried ones). SGI keeps the arguments in stack slots; so do we, which saves the registers it would take.
#[inline(never)]
#[unsafe(export_name = "rb_fn_3c430")]
#[unsafe(link_section = ".text.fn_3c430")]
pub unsafe extern "C" fn new_router_board_on_module_node(blk: u64, nasid: u64, router: u64, kind: u64, module: u64) -> u64 {
    unsafe {
        let mut args = MaybeUninit::<[u64; 5]>::uninit();
        let a = args.as_mut_ptr() as *mut u64;
        a.write_volatile(nasid);
        a.add(1).write_volatile(router);
        a.add(2).write_volatile(kind);
        a.add(3).write_volatile(module);
        let r = names::new_router_board(blk, nasid, router, kind);
        a.add(4).write_volatile(r);
        if r != 0 {
            return r;
        }
        names::bzero(g!(-31152) + 28784, 40);
        let nasid = a.read_volatile();
        if (nasid as i64) < 256 {
            let (p, bit) = tried_slot(nasid);
            wr64(p, rd64(p) | bit);
        }
        let mut i = 0i32;
        let mut e = blk;
        while i < rd32(blk + 8) as i32 {
            if rd8(e + 0x20) as u64 == k!(1u64) && rd8(e + 0x28) as u64 == a.add(3).read_volatile() {
                let node = rd16(e + 34) as i16 as i64 as u64;
                let (p, bit) = tried_slot(node);
                if (node >> 6) >= 5 || rd64(p) & bit == 0 {
                    let r = names::new_router_board(blk, node, a.add(1).read_volatile(), a.add(2).read_volatile());
                    a.add(4).write_volatile(r);
                    if r != 0 {
                        break;
                    }
                    let node = rd16(e + 34) as i16 as i64 as u64;
                    if (node as i64) < 256 {
                        let (p, bit) = tried_slot(node);
                        wr64(p, rd64(p) | bit);
                    }
                }
            }
            i = i.wrapping_add(1);
            e += 512;
        }
        a.add(4).read_volatile()
    }
}

/// 0x3c5cc: `(route, step, limit)`: locks a router by writing 0xffff to its register at 40 until it reads back with the low 16 bits clear (0x1ddc8), waiting `step` microseconds
/// between tries. 0 when locked, the request's negative code, or -9 after `limit` microseconds. `step` sits in a stack slot, as in SGI's frame.
#[inline(never)]
#[unsafe(export_name = "rb_fn_3c5cc")]
#[unsafe(link_section = ".text.fn_3c5cc")]
pub unsafe extern "C" fn acquire_router_lock(route: u64, step: u64, limit: u64) -> i64 {
    unsafe {
        let mut slots = MaybeUninit::<[u64; 2]>::uninit();
        let w = slots.as_mut_ptr() as *mut u64;
        w.add(1).write_volatile(step);
        let deadline = limit + names::usec_now();
        loop {
            w.write(k!(0xffffu64));
            let r = names::send_local_request(route, 0, 40, w as u64);
            if r < 0 {
                return r;
            }
            if w.read() & 0xffff == 0 {
                return 0;
            }
            if names::usec_now() >= deadline {
                return -9;
            }
            names::delay_usec(w.add(1).read_volatile());
        }
    }
}

/// 0x3c8c8: `(blk, idx)`: sets byte 37 of router entry `idx` from the first positive number 0x3c8a8 gives for its halfwords +112 and +128, else from its neighbour (+144):
/// a hub's byte 44, or the neighbour's own numbers, which the neighbour gets too. Prints a text when there is no neighbour or no number.
#[inline(never)]
#[unsafe(export_name = "rb_fn_3c8c8")]
#[unsafe(link_section = ".text.fn_3c8c8")]
pub unsafe extern "C" fn check_router_connected(blk: u64, idx: u64) {
    unsafe {
        let e = blk + (idx << 9);
        let mut t = e;
        let mut n = 0u64;
        let mut round = 0u32;
        let text = 'none: loop {
            let v = names::read_entry_byte_by_index(blk, t + 112);
            let v = if v > 0 { v } else { names::read_entry_byte_by_index(blk, t + 128) };
            if v > 0 {
                wr8(e + 37, v as u8);
                if round != 0 {
                    wr8(n + 37, v as u8);
                }
                return;
            }
            if round != 0 {
                break 'none 9440;
            }
            let nb = rd16(e + 144) as i16 as i64 as u64;
            n = blk.wrapping_add(nb << 9);
            if nb == k!(u64::MAX) {
                break 'none 9408;
            }
            if rd8(n + 32) as u64 == k!(1u64) {
                wr8(e + 37, rd8(n + 44));
                return;
            }
            t = n;
            round = 1;
        };
        names::console_printf(g!(-31216) + text);
    }
}

/// 0x3c9b4: `(h, bits, clear, what, ports)`: locks the router (0x3c5cc), then sets (`clear` not 1) or clears the low six bits of `bits` in register 0x10 (`what` bit 0) and in
/// register 0x18 of each port in the 6-bit mask `ports` (`what` bit 1), and unlocks (0x3c5a8). Stops at the first failed access; gives the unlock's code.
#[inline(never)]
#[unsafe(export_name = "rb_fn_3c9b4")]
#[unsafe(link_section = ".text.ovf.fn_3c9b4")]
pub unsafe extern "C" fn fence_router_ports(h: u64, bits: u64, clear: u64, what: u64, ports: u64) -> i64 {
    unsafe {
        let lock = names::acquire_router_lock(h, 10000, k!(3_000_000u64));
        if lock < 0 {
            names::console_printf(g!(-31216) + 23072, h);
            return lock;
        }
        let mut word = MaybeUninit::<u64>::uninit();
        let w = word.as_mut_ptr();
        let m = bits & 0x3f;
        'work: {
            if what & 1 != 0 {
                if names::hub_block_read_local(h, 0, 0x10, w as u64) < 0 {
                    break 'work;
                }
                if clear == 1 { wr64(w as u64, rd64(w as u64) & !m) } else { wr64(w as u64, m | rd64(w as u64)) }
                if names::hub_block_write_local(h, 0, 0x10, rd64(w as u64)) < 0 {
                    break 'work;
                }
            }
            if what & 2 != 0 {
                let mut p = 0u64;
                while p < 6 {
                    if ports & (1 << p) != 0 {
                        let reg = ((p + 1) << 16) | 0x18;
                        if names::hub_block_read_local(h, 0, reg, w as u64) < 0 {
                            break 'work;
                        }
                        if clear == 1 { wr64(w as u64, rd64(w as u64) & !m) } else { wr64(w as u64, m | rd64(w as u64)) }
                        if names::hub_block_write_local(h, 0, reg, rd64(w as u64)) < 0 {
                            break 'work;
                        }
                    }
                    p += 1;
                }
            }
        }
        let r = names::release_router_lock(h);
        if r < 0 {
            names::console_printf(g!(-31216) + 23128, h);
        }
        r
    }
}

/// 0x3cbac: `(blk, rec, module, out)`: for each of the six ports of `rec` with a neighbour, picks that entry (bit 0 of +38 clear) or, past a meta entry, the first of its links that is one,
/// and sets bit `port` of `*out` (cleared first) when its signed byte +161 is `module`. SGI compares a stale byte when no link is found; ours starts at 0. 1 when any matched.
#[inline(never)]
#[unsafe(export_name = "rb_fn_3cbac")]
#[unsafe(link_section = ".text.fn_3cbac")]
pub unsafe extern "C" fn check_meta_ports(blk: u64, rec: u64, module: u64, out: u64) -> u64 {
    unsafe {
        wr64(out, 0);
        let mut found = 0u64;
        let mut last = 0i8;
        let mut i = 0u64;
        while i < 6 {
            let nb = rd16(rec + 32 + (i << 4)) as i16 as i64;
            if nb != -1 {
                let e = blk.wrapping_add((nb as u64) << 9);
                if rd16(e + 38) & 1 == 0 {
                    last = rd8(e + 161) as i8;
                } else {
                    let mut j = 0u64;
                    let mut f;
                    loop {
                        let n = rd16(e + 64 + (j << 4)) as i16 as i64;
                        f = blk.wrapping_add((n as u64) << 9);
                        j += 1;
                        if n != -1 && rd16(f + 38) & 1 == 0 {
                            last = rd8(f + 161) as i8;
                            break;
                        }
                        if j == 6 {
                            break;
                        }
                    }
                    names::debug_printf(g!(-31200) + 23936, i + 1);
                    names::debug_printf(g!(-31200) + 23976, i + 1, rd8(f + 37) as u64, rd8(f + 162) as u64);
                }
                if module as i64 == last as i64 {
                    wr64(out, rd64(out) | 1 << i);
                    found = 1;
                }
            }
            i += 1;
        }
        found
    }
}

/// 0x3cd44: `(blk, a, b)`: the number (1 to 6) of the first link of entry `b` whose neighbour is a router entry (type 2) with the same doubleword at +40 as entry `a`; 0 if none.
#[inline(never)]
#[unsafe(export_name = "rb_fn_3cd44")]
#[unsafe(link_section = ".text.fn_3cd44")]
pub unsafe extern "C" fn find_port_to_matching_router(blk: u64, a: u64, b: u64) -> u64 {
    unsafe {
        let key = rd64(blk + (a << 9) + 40);
        let mut port = 0u64;
        while port < 6 {
            let nb = rd16(blk + (b << 9) + 64 + (port << 4)) as i16 as i64;
            if nb != -1 {
                let n = blk.wrapping_add((nb as u64) << 9);
                if rd8(n + 32) == 2 && rd64(n + 40) == key {
                    return port + 1;
                }
            }
            port += 1;
        }
        0
    }
}



/// 0x3b6d0: `(rec, p)`: gives `rec`'s hub board the entry `p` (a router's component or a hub's board) at +64, 0 or -1 with a reason printed.
/// Bit 0 of +62 follows bit 1 of byte +19 of `rec`; a hub entry with bit 31 of +4 set is skipped.
#[inline(never)]
#[unsafe(export_name = "rb_fn_3b6d0")]
#[unsafe(link_section = ".text.fn_3b6d0")]
pub unsafe extern "C" fn connect_hub_port(rec: u64, p: u64) -> i64 {
    unsafe {
        let mut slot = MaybeUninit::<[u64; 3]>::uninit();
        let at = slot.as_mut_ptr() as *mut u64; // the finders store pointers here in the CPU's order
        let sp = at as u64;
        at.write_volatile(0);
        let nasid = rd16(rec + 2) as i16 as i64 as u64;
        if names::find_node_board_entry(nasid, rd64(rec + 32), sp + 8, sp + 16) != 0 {
            names::console_printf(g!(-31200) + 24072, rd16(rec + 2) as i16 as i64);
            return -1;
        }
        let found;
        match rd8(p) {
            2 => {
                if names::find_node_router_entry(rd16(rec + 2) as i16 as i64 as u64, rd64(p + 8), sp, 0) != 0 {
                    let blk = (names::node_number_5ac1c() << 32) | g!(-30584);
                    if names::find_partition_router_entry(blk, rd64(p + 8), sp, 0, rd8(p + 129) as i8 as i64 as u64, 0) != 0 {
                        names::console_printf(g!(-31200) + 24128, rd16(rec + 2) as i16 as i64, rd16(rec + 16) as i16 as i64);
                        return -1;
                    }
                }
                found = at.read_volatile();
            }
            1 => {
                if lw(p + 4) < 0 {
                    return 0;
                }
                found = names::find_node_board(rd16(p + 2) as i16 as i64 as u64, 17, rd64(p + 32));
                at.write_volatile(found);
            }
            _ => found = 0,
        }
        if found == 0 {
            names::console_printf(g!(-31200) + 24192, rd16(rec + 2) as i16 as i64, rd16(rec + 16) as i16 as i64);
            return -1;
        }
        let board = at.add(2).read_volatile();
        wr16(board + 60, rd16(found + 32));
        wr32(board + 64, found as u32);
        if rd8(rec + 19) & 2 != 0 {
            wr8(board + 62, rd8(board + 62) | 1);
        }
        0
    }
}

/// 0x3be60: `(blk, rec, out)`: sets the module halfword at +14 of `out` for meta router `rec`, from the hubs behind its router neighbours when bit 0 of its halfword +6
/// is set (a later hub with another bit 0 is reported), else from the hub two links out on its fourth or fifth link.
#[inline(never)]
#[unsafe(export_name = "rb_fn_3be60")]
#[unsafe(link_section = ".text.fn_3be60")]
pub unsafe extern "C" fn set_meta_router_module(blk: u64, rec: u64, out: u64) {
    unsafe {
        if rd16(rec + 6) & 1 == 0 {
            let a = lh(rec + 112);
            if a == -1 {
                return;
            }
            let e = blk.wrapping_add((a as u64) << 9);
            let b = lh(e + 112);
            if b != -1 {
                let h = blk.wrapping_add((b as u64) << 9);
                if rd32(h + 36) & 0x1_0000 == 0 {
                    wr16(out + 14, rd8(h + 44) as u16);
                    return;
                }
            }
            let c = lh(e + 128);
            if c != -1 {
                let h = blk.wrapping_add((c as u64) << 9);
                if rd32(h + 36) & 0x1_0000 == 0 {
                    wr16(out + 14, rd8(h + 44) as u16);
                    return;
                }
            }
            names::console_printf(g!(-31200) + 22088, rd64(out + 24));
            return;
        }
        let mut first = true;
        let mut bit = 0u64;
        let mut s = rec;
        loop {
            let a = lh(s + 32);
            if a != -1 {
                let r = blk.wrapping_add((a as u64) << 9);
                if rd8(r + 32) == 2 && rd16(r + 38) & 4 == 0 {
                    let mut t = r;
                    loop {
                        let b = lh(t + 64);
                        if b != -1 {
                            let h = blk.wrapping_add((b as u64) << 9);
                            if rd8(h + 32) == 1 && rd32(h + 36) & 0x1_0000 == 0 {
                                let m = rd8(h + 44) as u64;
                                if first {
                                    bit = m & 1;
                                    wr16(out + 14, names::meta_router_module_number(blk, m) as u16);
                                    first = false;
                                } else if (m & 1 != 0) != (bit != 0) {
                                    names::console_printf(g!(-31200) + 22152, rd64(rec + 8));
                                }
                            }
                        }
                        t += 16;
                        if t == r + 96 {
                            break;
                        }
                    }
                }
            }
            s += 16;
            if s == rec + 96 {
                break;
            }
        }
    }
}

/// 0x3cdec: `(blk, idx)`: for a router entry whose halfword +38 has bit 0 clear, bit 1 of each link's flag byte (+67 + 16 * port) and of the neighbour's link back is set
/// when the port has no neighbour or the neighbour is in another partition, else cleared; a meta router neighbour goes by 0x3cd10.
#[inline(never)]
#[unsafe(export_name = "rb_fn_3cdec")]
#[unsafe(link_section = ".text.fn_3cdec")]
pub unsafe extern "C" fn mark_partition_boundary_links(blk: u64, idx: u64) {
    unsafe {
        let rec = blk + (idx << 9);
        let mut i = 0u64;
        while i < 6 {
            let s0 = rec + (i << 4);
            i += 1;
            if rd16(rec + 38) & 1 != 0 {
                continue;
            }
            let n = rd16(s0 + 64) as i16 as i64;
            if n == -1 {
                wr8(s0 + 67, rd8(s0 + 67) | 2);
                continue;
            }
            let nb = blk.wrapping_add((n as u64) << 9);
            if rd8(nb + 32) == 1 {
                if rd8(nb + 40) == rd8(rec + 161) {
                    wr8(s0 + 67, rd8(s0 + 67) & !2);
                    wr8(nb + 51, rd8(nb + 51) & !2);
                } else {
                    wr8(s0 + 67, rd8(s0 + 67) | 2);
                    wr8(nb + 51, rd8(nb + 51) | 2);
                }
                continue;
            }
            let back = nb + (names::find_port_to_matching_router(blk, idx, n as u64) << 4);
            let mine = rd8(rec + 161);
            if rd16(nb + 38) & 1 != 0 {
                if names::has_several_meta_ports(blk, nb + 32, mine as i8 as i64 as u64) == 0 {
                    wr8(s0 + 67, rd8(s0 + 67) | 2);
                } else {
                    wr8(s0 + 67, rd8(s0 + 67) & !2);
                }
            } else if rd8(nb + 161) != mine {
                wr8(s0 + 67, rd8(s0 + 67) | 2);
                wr8(back + 51, rd8(back + 51) | 2);
            } else {
                wr8(s0 + 67, rd8(s0 + 67) & !2);
                wr8(back + 51, rd8(back + 51) & !2);
            }
        }
    }
}

/// 0x3cf7c: `(blk, partition)`: prints the first node entry (bit 28 of +36 set) or non-node entry (+38 bit 2 set, bit 0 clear) in `partition` and gives 1; 0 when none.
/// Overflow: Rust is 16 bytes over SGI's span (two more jumps than SGI's layout).
#[inline(never)]
#[unsafe(export_name = "rb_fn_3cf7c")]
#[unsafe(link_section = ".text.ovf.fn_3cf7c")]
pub unsafe extern "C" fn print_router_nic_line(blk: u64, partition: u64) -> u64 {
    unsafe {
        let n = lw(blk + 8);
        if n <= 0 {
            return 0;
        }
        let end = blk.wrapping_add((n << 9) as u64);
        let mut e = blk;
        loop {
            if rd8(e + 32) != 1 {
                let f = rd16(e + 38);
                if f & 1 == 0 {
                    asm!("");
                    if f & 4 != 0 && rd8(e + 161) as u64 == partition {
                        names::console_printf(g!(-31216) + 27288, rd64(e + 40), rd8(e + 37) as u64, rd8(e + 162) as u64, partition);
                        return 1;
                    }
                }
            } else if rd32(e + 36) & 0x1000_0000 != 0 && rd8(e + 40) as u64 == partition {
                names::console_printf(g!(-31216) + 27240, rd16(e + 34) as i16 as i64, partition);
                return 1;
            }
            e += 512;
            if e >= end {
                return 0;
            }
        }
    }
}

/// 0x3d3c4: `(blk, p)`: 1 when `p` (a table entry's type byte) is a router (type 2) and one of its ports 1, 2, 3 or 6 links to a node entry (type 1), else 0.
#[inline(never)]
#[unsafe(export_name = "rb_fn_3d3c4")]
#[unsafe(link_section = ".text.fn_3d3c4")]
pub unsafe extern "C" fn router_links_node_on_marked_port(blk: u64, p: u64) -> u64 {
    unsafe {
        if rd8(p) != 2 {
            return 0;
        }
        let mut m = 0x27u64;
        let mut q = p;
        loop {
            if m & 1 != 0 {
                let nb = lh(q + 32);
                if nb != -1 && rd8(blk.wrapping_add((nb as u64) << 9) + 32) == 1 {
                    return 1;
                }
            }
            m >>= 1;
            q += 16;
            if q == p + 96 {
                return 0;
            }
        }
    }
}

/// 0x3d434: `(blk, idx, mask, out)`: for router entry `idx`, stores the index of each neighbour behind a port 1 to 6 whose bit is in `mask` and that is a node entry (type 1)
/// into `out`, and gives their count; -1 when the entry is not a router.
#[inline(never)]
#[unsafe(export_name = "rb_fn_3d434")]
#[unsafe(link_section = ".text.fn_3d434")]
pub unsafe extern "C" fn list_router_node_links(blk: u64, idx: u64, mask: u64, out: *mut u32) -> i64 {
    unsafe {
        let rec = blk + (idx << 9);
        if rd8(rec + 32) != 2 {
            return -1;
        }
        let mut count = 0i64;
        let mut out = out;
        let mut n = 1u64;
        let mut q = rec;
        while n < 7 {
            if (mask >> n) & 1 != 0 {
                let nb = opaque(lh(q + 64) as u64) as i64;
                if nb != -1 && rd8(blk.wrapping_add((nb as u64) << 9) + 32) == 1 {
                    out.write(nb as u32);
                    out = out.add(1);
                    count += 1;
                }
            }
            n += 1;
            q += 16;
        }
        count
    }
}

/// 0x5a7a0: `(blk, entry, reg, out)`: reads register `reg` of the entry's router or hub by its route into `*out`; 0, or -1 after printing a missing route or the read error.
/// Overflow: the result needs a callee-saved register in Rust, 4 bytes over SGI's span.
#[inline(never)]
#[unsafe(export_name = "rb_fn_5a7a0")]
#[unsafe(link_section = ".text.ovf.fn_5a7a0")]
pub unsafe extern "C" fn vector_read_register(blk: u64, entry: u64, reg: u64, out: u64) -> i64 {
    unsafe {
        let mut keep = MaybeUninit::<[u64; 2]>::uninit();
        let k = keep.as_mut_ptr() as u64;
        wr64(k, entry);
        wr64(k + 8, out);
        let route = names::route_lookup_cached(blk, 0, entry, 0);
        if route == -1 {
            names::console_printf(g!(-31024) + 408, rd64(k));
            return -1;
        }
        let e = names::hub_block_read_local(route as u64, 0, reg as u32 as i32 as i64 as u64, rd64(k + 8));
        if e < 0 {
            let t = names::vector_error_text(e as u64);
            names::console_printf(g!(-31024) + 520, t, rd64(k), route, reg);
            return -1;
        }
        0
    }
}

/// 0x5a854: `(blk, entry, reg, v)`: writes `v` to register `reg` of the entry's router or hub by its route; 0, or -1 after printing a missing route or the write error.
/// Overflow: the result needs a callee-saved register in Rust, 4 bytes over SGI's span.
#[inline(never)]
#[unsafe(export_name = "rb_fn_5a854")]
#[unsafe(link_section = ".text.ovf.fn_5a854")]
pub unsafe extern "C" fn vector_write_register(blk: u64, entry: u64, reg: u64, v: u64) -> i64 {
    unsafe {
        let mut keep = MaybeUninit::<[u64; 2]>::uninit();
        let k = keep.as_mut_ptr() as u64;
        wr64(k, entry);
        wr64(k + 8, v);
        let route = names::route_lookup_cached(blk, 0, entry, 0);
        if route == -1 {
            names::console_printf(g!(-31024) + 408, rd64(k));
            return -1;
        }
        let e = names::hub_block_write_local(route as u64, 0, reg as u32 as i32 as i64 as u64, rd64(k + 8));
        if e < 0 {
            let t = names::vector_error_text(e as u64);
            names::console_printf(g!(-31024) + 464, t, rd64(k), route, reg);
            return -1;
        }
        0
    }
}

/// 0x5a93c: `(entry, a, b, usec)`: writes router register 0x38 with the timer base word and `a`, `b` in bits 10 and 2, polls it until bit 1 or a failed read,
/// waits `usec` and gives bit 0 of the last value. Reached only through a pointer in the table at 0xdd6a0.
#[inline(never)]
#[unsafe(export_name = "rb_fn_5a93c")]
#[unsafe(link_section = ".text.fn_5a93c")]
pub unsafe extern "C" fn router_vector_write_poll(entry: i32, a: u64, b: u64, usec: u64) -> u64 {
    unsafe {
        let mut v = MaybeUninit::<u64>::uninit();
        let p = v.as_mut_ptr();
        let entry = entry as i64 as u64;
        let t = names::timer_base_word();
        let m: u64;
        asm!("sll {m}, {a}, 10", "sll {t}, {b}, 2", "or {m}, {m}, {t}", a = in(reg) a, b = in(reg) b, m = out(reg) m, t = out(reg) _, options(nomem, nostack, pure));
        wr64(p as u64, t | m);
        let blk = (names::node_number_5ac1c() << 32) | g!(-30584);
        names::vector_write_register(blk, entry, 0x38, rd64(p as u64));
        loop {
            let blk = (names::node_number_5ac1c() << 32) | g!(-30584);
            if names::vector_read_register(blk, entry, 0x38, p as u64) < 0 || rd64(p as u64) & 2 != 0 {
                break;
            }
        }
        names::delay_usec(usec);
        rd64(p as u64) & 1
    }
}



/// 0x22dcc: `(blk, idx, port, peer, h, chip, mode)`: identifies the Hub behind `port` of record `idx` from its NIC word (waits up to 45 s for it), links the record to its parent and runs the link diagnostic.
/// Gives the record's index, or -1 when a read or the table fails.
#[inline(never)]
#[unsafe(export_name = "rb_fn_22dcc")]
#[unsafe(link_section = ".text.fn_22dcc")]
pub unsafe extern "C" fn discover_hub(blk: u64, idx: u64, port: u64, peer: u64, h: u64, chip: u64, mode: u64) -> i64 {
    unsafe {
        let mut keep = MaybeUninit::<[u64; 2]>::uninit();
        let kp = keep.as_mut_ptr() as *mut u64;
        kp.write_volatile(mode);
        kp.add(1).write_volatile(peer);
        let mut a = MaybeUninit::<u64>::uninit();
        let mut b = MaybeUninit::<u64>::uninit();
        let mut c = MaybeUninit::<u64>::uninit();
        let ap = a.as_mut_ptr();
        let bp = b.as_mut_ptr();
        let cp = c.as_mut_ptr();
        ap.write_volatile(0);
                let s = g!(-32624);
        let dbg = g!(-32616);
        if rd32(dbg) != 0 {
            names::debug_printf(s + 24664, h, chip, idx, port);
        }
        let deadline = names::usec_now().wrapping_add(k!(45_000_000));
        loop {
            let r = names::hub_block_read_local(h, 0, k!(0x60_0100), bp as u64);
            if r < 0 {
                names::console_printf(s + 24712, h, names::vector_error_text(r as u64));
                return -1;
            }
            if rd64(bp as u64) != k!(-1i64) {
                break;
            }
            if deadline < names::usec_now() || names::poll_link(ap as u64) != 0 {
                bp.write_volatile(0);
                break;
            }
            names::delay_usec(k!(100_000));
        }
        let id = rd64(bp as u64);
        let nic = opaque(id << 16) >> 16;
        if rd32(dbg) != 0 {
            names::debug_printf(s + 24760, nic);
        }
        let r = names::hub_block_read_local(h, 0, k!(0x60_0108), cp as u64);
        if r < 0 {
            names::console_printf(s + 24784, h, names::vector_error_text(r as u64));
            return -1;
        }
        if rd32(dbg) != 0 {
            names::debug_printf(s + 24832, rd64(bp as u64), rd64(cp as u64));
        }
        let mut at = if nic == 0 { -1 } else { names::find_record_index(blk, nic) };
        if at < 0 {
            at = names::add_table_entry(blk, nic);
            if at < 0 {
                return -1;
            }
        }
        let rec = blk.wrapping_add((at as u64) << 9);
        wr8(rec + 33, ((opaque(chip) >> 4) & 0xf) as u8);
        wr8(rec + 40, (id >> 48) as u8);
        let parent = blk.wrapping_add(idx << 9);
        match rd8(parent + 32) {
            1 => {
                wr8(parent + 50, 255);
                wr16(parent + 48, at as u16);
            }
            2 => {
                let p = parent.wrapping_add(port << 4);
                wr8(p + 50, 255);
                wr16(p + 48, at as u16);
            }
            _ => {}
        }
        wr8(rec + 50, port as u8);
        wr16(rec + 48, idx as u16);
        if rd32(dbg) != 0 {
            names::debug_printf(s + 24864);
        }
        let diag = names::hub_link_vector_diag(kp.read_volatile(), blk, idx, port, at as u64, kp.add(1).read_volatile(), h);
        let r = names::hub_block_read_local(h, 0, k!(0x60_0108), cp as u64);
        if r < 0 {
            names::console_printf(s + 24784, h, names::vector_error_text(r as u64));
            return -1;
        }
        names::decode_link_status(rec + 32, rd64(cp as u64));
        if (opaque(rd32(rec + 36) as i32 as i64 as u64) << 35) as i64 >= 0 {} else {
            wr16(rec + 34, ((chip >> 8) & 0x1ff) as u16);
        }
        if diag != 0 {
            names::console_printf(s + 24896, rd8(rec + 44) as u64, rd8(rec + 43) as u64);
        }
        if rd32(dbg) != 0 {
            names::debug_printf(s + 24944, rd64(cp as u64), rd32(rec + 36) as i32 as i64, rd8(rec + 41) as u64, rd8(rec + 43) as u64);
        }
        at
    }
}



/// 0x22984: `(blk, idx, port, peer, h, chip, mode)`: identifies the router behind `port` of record `idx` from its NIC, loads its six port registers, runs the link diagnostic and sets the per-port flag bytes.
/// Gives the record's index, or -1. SGI's frame is 144 bytes, ours 160; a parent of neither kind makes it store through a stack word nobody wrote, as SGI does.
#[inline(never)]
#[unsafe(export_name = "rb_fn_22984")]
#[unsafe(link_section = ".text.fn_22984")]
pub unsafe extern "C" fn discover_router(blk: u64, idx: u64, port: u64, peer: u64, h: u64, chip: u64, mode: u64) -> i64 {
    unsafe {
        let mut keep = MaybeUninit::<[u64; 2]>::uninit();
        let kp = keep.as_mut_ptr() as *mut u64;
        kp.write_volatile(mode);
        kp.add(1).write_volatile(peer);
        let mut idw = MaybeUninit::<u64>::uninit();
        let mut regw = MaybeUninit::<u64>::uninit();
        let mut stale = MaybeUninit::<u64>::uninit();
        let mut sp = MaybeUninit::<[u64; 3]>::uninit();
        let spp = sp.as_mut_ptr() as *mut u64;
        let idp = idw.as_mut_ptr();
        let regp = regw.as_mut_ptr();
        let s = g!(-32624);
        if rd32(g!(-32616)) != 0 {
            names::debug_printf(s + 25304, h, chip);
        }
        if (names::nibble_run(h) as i64) >= 15 {
            names::console_printf(s + 25344, h);
            return -1;
        }
        if names::cache_router_nic(h, idp as u64) < 0 {
            return -1;
        }
        let nic = opaque(rd64(idp as u64) << 16) >> 16;
        let mut at = names::find_router_index(blk, nic);
        if at < 0 {
            at = names::append_record(blk, nic);
            if at < 0 {
                return -1;
            }
        }
        let rec = blk.wrapping_add((at as u64) << 9);
        let at = ();
        let _ = at;
        let ty = (chip >> 8) & 0xf;
        let mut flags = rd16(rec + 38);
        wr8(rec + 33, ((chip >> 4) & 0xf) as u8);
        if ty & 8 == 0 {
            flags |= 1;
            wr16(rec + 38, flags);
        }
        let tb = if flags & 1 == 0 { names::table_byte_a(ty) } else { names::table_byte_b(ty) };
        wr8(rec + 0xa2, (tb & 0xf) as u8);
        spp.write_volatile(idx);
        let parent = blk.wrapping_add(idx << 9);
        spp.add(1).write_volatile(parent);
        let slot = match rd8(parent + 32) {
            1 => parent + 48,
            2 => parent + (port << 4) + 48,
            _ => stale.as_mut_ptr().read_volatile(),
        };
        wr16(slot, (opaque(rec.wrapping_sub(blk)) >> 9) as u16);
        let lp = (chip >> 46) & 7;
        wr8(slot + 2, lp as u8);
        spp.add(2).write_volatile(lp);
        let pe = rec + (lp << 4);
        wr8(pe + 50, port as u8);
        wr16(pe + 48, spp.read_volatile() as u16);
        if rd32(g!(-32616)) != 0 {
            names::debug_printf(s + 25400);
        }
        let mut k = 1u64;
        loop {
            let r = names::hub_block_read_local(h, 0, (opaque(k) << 16) | 8, rec + 56 + (k << 4));
            if r < 0 {
                names::console_printf(s + 25440, h, names::vector_error_text(r as u64));
                return -1;
            }
            k += 1;
            if k == 7 {
                break;
            }
        }
        if rd32(g!(-32616)) != 0 {
            names::debug_printf(s + 25496);
        }
        let diag = names::router_link_vector_diag(kp.read_volatile(), blk, spp.read_volatile(), port, opaque(rec.wrapping_sub(blk)) >> 9, kp.add(1).read_volatile(), h);
        if diag != 0 {
            if rd8(spp.add(1).read_volatile() + 32) == 1 {
                names::console_printf(s + 25528);
                names::console_printf(s + 25576, rd8(spp.add(1).read_volatile() + 44) as u64, rd8(spp.add(1).read_volatile() + 43) as u64);
                names::console_printf(s + 25600, spp.add(2).read_volatile(), rd8(spp.add(1).read_volatile() + 44) as u64, rd8(rec + 0xa2) as u64);
            } else {
                names::console_printf(s + 25528);
                names::console_printf(s + 25648, port, rd8(spp.add(1).read_volatile() + 0xa2) as u64);
                names::console_printf(s + 25704, spp.add(2).read_volatile(), rd8(rec + 0xa2) as u64);
                names::set_router_port_leds(blk, spp.read_volatile(), ((1u32 << ((port as u32).wrapping_sub(1) & 31)) & 0xff) as u64);
            }
            names::console_printf(s + 25760);
            names::set_router_port_leds(blk, opaque(rec.wrapping_sub(blk)) >> 9, ((1u32 << ((spp.add(2).read_volatile() as u32).wrapping_sub(1) & 31)) & 0xff) as u64);
        }
        if names::hub_block_read_local(h, 0, 16, regp as u64) < 0 {
            names::console_printf(s + 25832, h);
            regp.write_volatile(0);
        }
        let id = rd64(idp as u64);
        let rv = rd64(regp as u64);
        if id & (1 << 60) != 0 {
            wr16(rec + 38, rd16(rec + 38) | 4);
            wr16(rec + 34, (((id >> 56) & 0xf) | (((rv >> 6) & 0x1f) << 4)) as u16);
        }
        let mut e = rec;
        let mut j = 0u64;
        loop {
            let b = rd8(e + 67);
            if chip & (1u64 << (29 + 3 * j)) == 0 {
                wr8(e + 67, b & 0xfc);
            } else {
                wr8(e + 67, b | 1);
                if (1u64 << j) & !rv != 0 {
                    wr8(e + 67, b | 3);
                } else {
                    wr8(e + 67, (b | 1) & 0xfd);
                }
            }
            j += 1;
            if j == 6 {
                break;
            }
            e += 16;
        }
        (opaque(rec.wrapping_sub(blk)) >> 9) as i64
    }
}

/// 0x3b094: `(blk, a, b, port)`: `a` and `b` point 32 bytes into two router records. Unless a router is already known for `b`'s hubs (0x3ba14, then the partition table 0x3ae4c, which gives -1),
/// stores the one found for `a`'s hubs in the port table (+72, +80) of the board behind `a`'s `port`, marked when that port's flag byte has bit 1. Gives 0. SGI's frame is 192 bytes, ours 208.
#[inline(never)]
#[unsafe(export_name = "rb_fn_3b094")]
#[unsafe(link_section = ".text.fn_3b094")]
pub unsafe extern "C" fn connect_router_port_to_router(blk: u64, a: u64, b: u64, port: u64) -> i64 {
    unsafe {
        let mut l = MaybeUninit::<[u64; 7]>::uninit();
        let lp = l.as_mut_ptr() as *mut u64;
        lp.write_volatile(0);
        lp.add(6).write_volatile(port);
        let mut res = 1i64;
        let mut e = b;
        while e != b + 96 {
            let v = lh(e + 32);
            if v != -1 && rd8(e + 35) & 2 == 0 {
                let n = blk.wrapping_add((v as u64) << 9);
                let mut skip = false;
                if rd8(n + 32) == 1 {
                    if lw(n + 36) < 0 {
                        skip = true;
                    } else {
                        res = names::find_node_router_entry(lh(n + 34) as u64, rd64(b + 8), lp as u64, 0);
                    }
                }
                if !skip {
                    if rd16(b + 6) & 1 != 0 && rd8(n + 32) == 2 {
                        let mut m = n;
                        loop {
                            let v2 = lh(m + 64);
                            if v2 != -1 {
                                let q = blk.wrapping_add((v2 as u64) << 9);
                                if rd8(q + 32) == 1 && lw(q + 36) >= 0 {
                                    res = names::find_node_router_entry(lh(q + 34) as u64, rd64(b + 8), lp as u64, 0);
                                    if res == 0 {
                                        break;
                                    }
                                }
                            }
                            m += 16;
                            if m == n + 96 {
                                break;
                            }
                        }
                    }
                    if res == 0 {
                        break;
                    }
                }
            }
            e += 16;
        }
        if res != 0 && names::find_partition_router_entry(blk, rd64(b + 8), lp as u64, 0, rd8(b + 129) as i8 as u64, 0) != 0 {
            return -1;
        }
        let pa = a + (lp.add(6).read_volatile() << 4);
        let mut cnt = 0u64;
        let mut hit = false;
        let mut e = a;
        let mut k = 0u64;
        while e != a + 96 {
            let v = lh(e + 32);
            if v != -1 {
                let n = blk.wrapping_add((v as u64) << 9);
                let typed = rd8(e + 35) & 2 == 0;
                if !typed && rd16(n + 38) & 1 != 0 {
                    lp.add(3).write_volatile(0);
                    lp.add(2).write_volatile(0);
                    lp.add(1).write_volatile(0);
                    let r = names::find_partition_router_entry(blk, rd64(a + 8), lp.add(2) as u64, lp.add(3) as u64, rd8(a + 129) as i8 as u64, 0);
                    if r == 0 && lp.add(2).read_volatile() != 0 {
                        names::find_partition_router_entry(blk, rd64(n + 40), lp.add(1) as u64, 0, rd8(a + 129) as i8 as u64, 0);
                        let t = lp.add(1).read_volatile();
                        let o = lp.add(3).read_volatile();
                        if t != 0 && o != 0 {
                            wr32(k + o + 84, t as u32);
                            wr16(k + o + 80, lh(t + 32) as u16);
                            let r2 = names::find_partition_router_entry(blk, rd64(a + 8), lp.add(2) as u64, lp.add(3) as u64, rd8(a + 129) as i8 as u64, 1);
                            let t = lp.add(1).read_volatile();
                            let o = lp.add(3).read_volatile();
                            if r2 == 0 && lp.add(2).read_volatile() != 0 && o != 0 {
                                wr32(k + o + 84, t as u32);
                                wr16(k + o + 80, lh(t + 32) as u16);
                            }
                        }
                    }
                }
                if typed {
                    let mut go = true;
                    if rd8(n + 32) == 1 {
                        if lw(n + 36) < 0 {
                            go = false;
                        } else {
                            cnt += 1;
                            if names::find_node_router_entry(lh(n + 34) as u64, rd64(a + 8), lp.add(4) as u64, lp.add(5) as u64) == 0 {
                                let f = lp.read_volatile();
                                let o = lp.add(5).read_volatile() + (lp.add(6).read_volatile() << 3);
                                wr32(o + 76, f as u32);
                                wr16(o + 72, lh(f + 32) as u16);
                                if rd8(pa + 19) & 2 != 0 {
                                    wr8(o + 74, rd8(o + 74) | 1);
                                }
                            } else {
                                hit = true;
                            }
                        }
                    }
                    if go && rd16(a + 6) & 1 != 0 && rd8(n + 32) == 2 {
                        let mut m = n;
                        loop {
                            let v2 = lh(m + 64);
                            if v2 != -1 {
                                let q = blk.wrapping_add((v2 as u64) << 9);
                                if rd8(q + 32) == 1 && lw(q + 36) >= 0 {
                                    cnt += 1;
                                    if names::find_node_router_entry(lh(q + 34) as u64, rd64(a + 8), lp.add(4) as u64, lp.add(5) as u64) == 0 {
                                        let f = lp.read_volatile();
                                        let o = lp.add(5).read_volatile() + (lp.add(6).read_volatile() << 3);
                                        wr32(o + 76, f as u32);
                                        wr16(o + 72, lh(f + 32) as u16);
                                        if rd8(pa + 19) & 2 != 0 {
                                            wr8(o + 74, rd8(o + 74) | 1);
                                        }
                                    }
                                }
                            }
                            m += 16;
                            if m == n + 96 {
                                break;
                            }
                        }
                    }
                }
            }
            e += 16;
            k += 8;
        }
        if cnt == 0 || hit {
            if names::find_partition_router_entry(blk, rd64(a + 8), lp.add(4) as u64, lp.add(5) as u64, rd8(a + 129) as i8 as u64, 0) != 0 {
                return -1;
            }
            let f = lp.read_volatile();
            let o = lp.add(5).read_volatile() + (lp.add(6).read_volatile() << 3);
            wr32(o + 76, f as u32);
            wr16(o + 72, lh(f + 32) as u16);
            if rd8(pa + 19) & 2 != 0 {
                wr8(o + 74, rd8(o + 74) | 1);
            }
        }
        0
    }
}
