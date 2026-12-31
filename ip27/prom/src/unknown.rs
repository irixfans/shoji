//! unknown subsystem. Offsets of every function: subsystems.tsv.

#![allow(dead_code, unused_unsafe)]

use crate::names;
use core::arch::{asm, naked_asm};
use core::mem::MaybeUninit;
use crate::hw::{cell16, cell32, cell64, rd16, rd32, rd64, rd8, wr16, wr32, wr64, wr8};

// Slots used below, each a base address into SGI's flash string pool or tables.
macro_rules! pool_a { ($o:expr) => { gp_ld!(-32552) + $o }; } // 0x65fe8: "rsw" at +26144, "ver" at +26040

/// A pointer-table slot SGI's code loads relative to $gp (the register holds the table's middle).
macro_rules! gp_ld {
    ($off:literal) => {{
        let v: u64;
        core::arch::asm!(concat!("ld {v}, ", $off, "($gp)"), v = out(reg) v, options(readonly, nostack));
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

/// A constant loaded where it is used, so no callee-saved register holds it across a call.
macro_rules! k {
    ($v:expr) => {{
        let r: u64;
        unsafe { asm!("dli {r}, {v}", r = out(reg) r, v = const (($v) as u64 as i64), options(nostack, preserves_flags)) };
        r
    }};
}

/// SGI's code reaches its flash through the mapped window; strings are read in place from there.
const FLASH: u64 = 0xc000_0000_1fc0_0000;

const STR_STATUS_A: u64 = STR_POOL_A + 0x7b70;

const STR_STATUS_B: u64 = STR_POOL_A + 0x7b88;

const STR_STATUS_C: u64 = STR_POOL_A + 0x7ba0;

const STR_POOL_A: u64 = 0x5dfe8;



/// 0xa5fc: `(p)`: flips the word at +112 between 0 and 1 and swaps the word pairs at +116/+124 and +120/+128.
#[unsafe(naked)]
#[unsafe(export_name = "rb_fn_0a5fc")]
#[unsafe(link_section = ".text.fn_0a5fc")]
pub unsafe extern "C" fn flip_and_swap_pairs() {
    naked_asm!(
        ".set push",
        ".set noreorder",
        ".set noat",
        "lw $3,124($4)",
        "lw $5,116($4)",
        "lw $6,128($4)",
        "lw $7,120($4)",
        "sw $7,128($4)",
        "sw $6,120($4)",
        "sw $5,124($4)",
        "lw $2,112($4)",
        "addiu $1,$0,1",
        "sw $3,116($4)",
        "subu $1,$1,$2",
        "jr $31",
        "sw $1,112($4)",
        ".set pop",
    )
}

/// 0x1240c: `(q, kind)`: walks the 4-byte slots of a ring in `q` back from its cursor at +132 through 0x12b14, until a slot's header (+136) is valid and matches `kind` (2, 98 or any); returns 0, a negative error, or -4 at the ring's start.
#[unsafe(naked)]
#[unsafe(export_name = "rb_fn_1240c")]
#[unsafe(link_section = ".text.fn_1240c")]
pub unsafe extern "C" fn find_entry_backwards() {
    naked_asm!(
        ".set push",
        ".set noreorder",
        ".set noat",
        "lw $1,124($4)",
        "lw $2,132($4)",
        "daddiu $29,$29,-48",
        "sd $16,32($29)",
        "sltu $1,$2,$1",
        "or $16,$4,$0",
        "sd $17,24($29)",
        "or $17,$5,$0",
        "bne $1,$0,L1240c_1244c",
        "sd $18,16($29)",
        "lw $3,128($4)",
        "sltu $3,$2,$3",
        "beq $3,$0,L1240c_12450",
        "or $18,$0,$0",
        "beq $0,$0,L1240c_12450",
        "addiu $18,$0,1",
        "L1240c_1244c:",
        "or $18,$0,$0",
        "L1240c_12450:",
        "addiu $4,$0,2",
        "beq $18,$0,L1240c_12574",
        "sd $19,8($29)",
        "beq $17,$4,L1240c_12478",
        "addiu $19,$0,98",
        "beq $17,$19,L1240c_12478",
        "sll $0,$0,0x0",
        "lw $2,116($16)",
        "or $18,$0,$0",
        "sw $2,132($16)",
        "L1240c_12478:",
        "beq $0,$0,L1240c_12484",
        "sd $31,0($29)",
        "L1240c_12480:",
        "lw $2,132($16)",
        "L1240c_12484:",
        "beq $18,$0,L1240c_124fc",
        "addiu $9,$0,2",
        "lw $4,124($16)",
        "beq $4,$2,L1240c_124d8",
        "addiu $5,$2,-4",
        "L1240c_12498:",
        "sw $5,132($16)",
        "jal fn_12b14",
        "or $4,$16,$0",
        "bltz $2,L1240c_124dc",
        "or $4,$2,$0",
        "lw $2,136($16)",
        "srl $6,$2,0x1f",
        "srl $7,$2,0x1d",
        "beq $6,$0,L1240c_12480",
        "andi $7,$7,0x3",
        "beq $17,$19,L1240c_124d0",
        "sll $0,$0,0x0",
        "bne $17,$7,L1240c_12480",
        "sll $0,$0,0x0",
        "L1240c_124d0:",
        "beq $0,$0,L1240c_124dc",
        "or $4,$0,$0",
        "L1240c_124d8:",
        "addiu $4,$0,-4",
        "L1240c_124dc:",
        "ld $16,32($29)",
        "ld $31,0($29)",
        "ld $17,24($29)",
        "or $2,$4,$0",
        "ld $18,16($29)",
        "ld $19,8($29)",
        "jr $31",
        "daddiu $29,$29,48",
        "L1240c_124fc:",
        "lw $8,116($16)",
        "bne $8,$2,L1240c_12498",
        "addiu $5,$2,-4",
        "bne $17,$9,L1240c_124d8",
        "addiu $18,$0,3",
        "bne $17,$19,L1240c_124dc",
        "addiu $4,$0,-4",
        "lw $10,124($16)",
        "beq $0,$0,L1240c_12530",
        "sw $10,132($16)",
        "L1240c_12524:",
        "lw $11,132($16)",
        "addiu $11,$11,4",
        "sw $11,132($16)",
        "L1240c_12530:",
        "jal fn_12b14",
        "or $4,$16,$0",
        "bltz $2,L1240c_124dc",
        "or $4,$2,$0",
        "lw $2,136($16)",
        "srl $12,$2,0x1f",
        "srl $13,$2,0x1d",
        "beq $12,$0,L1240c_12524",
        "and $13,$18,$13",
        "bne $18,$13,L1240c_12524",
        "sll $0,$0,0x0",
        "lw $2,132($16)",
        "lw $14,124($16)",
        "beq $14,$2,L1240c_124d8",
        "addiu $18,$0,1",
        "beq $0,$0,L1240c_12498",
        "addiu $5,$2,-4",
        "L1240c_12574:",
        "beq $0,$0,L1240c_12478",
        "addiu $19,$0,98",
        ".set pop",
    )
}

/// 0x16a34: `(i)`: the doubleword `i` (low 32 bits) of the table at flash 0xcb390.
#[inline(never)]
#[unsafe(export_name = "rb_fn_16a34")]
#[unsafe(link_section = ".text.fn_16a34")]
pub unsafe extern "C" fn table_entry_a(i: u64) -> u64 {
    unsafe { rd64(0xc000_0000_1fcc_b390 + (i & 0xffff_ffff) * 8) }
}

/// 0x16a6c: `(i)`: the doubleword `i` (low 32 bits) of the table at flash 0xcb910.
#[inline(never)]
#[unsafe(export_name = "rb_fn_16a6c")]
#[unsafe(link_section = ".text.fn_16a6c")]
pub unsafe extern "C" fn table_entry_b(i: u64) -> u64 {
    unsafe { rd64(0xc000_0000_1fcc_b910 + (i & 0xffff_ffff) * 8) }
}

/// 0x16aa4: `(v, row, count_p, list)`: appends `v` to the counted word list unless present, then returns the table doubleword it selects.
#[unsafe(naked)]
#[unsafe(export_name = "rb_fn_16aa4")]
#[unsafe(link_section = ".text.fn_16aa4")]
pub unsafe extern "C" fn note_and_lookup() {
    naked_asm!(
        ".set push",
        ".set noreorder",
        ".set noat",
        "lw $12, 0($a2)",
        "or $10, $zero, $zero",
        "blez $12, 5f",
        "dsll $13, $12, 0x2",
        "dsll $13, $12, 0x2",
        "or $9, $a3, $zero",
        "daddu $11, $13, $a3",
        "1:",
        "lw $at, 0($9)",
        "daddiu $9, $9, 4",
        "beq $at, $a0, 2f",
        "sltu $v0, $9, $11",
        "bne $v0, $zero, 1b",
        "addiu $10, $10, 1",
        "2:",
        "slt $v1, $10, $12",
        "bne $v1, $zero, 4f",
        "addiu $9, $12, 1",
        "3:",
        "sw $9, 0($a2)",
        "daddu $8, $13, $a3",
        "sw $a0, 0($8)",
        "4:",
        "lui $v0, 0x5",
        "lui $a3, 0x1fc7",
        "dsll $a2, $a1, 0x5",
        "daddiu $a1, $a3, 19656",
        "lui $v1, 0xc000",
        "dsll32 $a0, $a0, 0x0",
        "dsrl32 $a0, $a0, 0x0",
        "daddiu $v1, $v1, 0",
        "dsll32 $v1, $v1, 0x0",
        "daddu $a0, $a0, $a2",
        "dsll $a0, $a0, 0x3",
        "dadd $v1, $v1, $a1",
        "ori $v0, $v0, 0x6a48",
        "daddu $v1, $v1, $a0",
        "daddu $v0, $v0, $v1",
        "jr $ra",
        "ld $v0, 0($v0)",
        "5:",
        "beq $zero, $zero, 3b",
        "addiu $9, $12, 1",
        ".set pop",
    )
}

/// 0x1a7f4: `(n)`: the doubleword at gp[-32704] + 0x60000 + (n & 7) * 8 + 0x2750, or +0x2770 when bit 12 of `n` is set.
#[unsafe(naked)]
#[unsafe(export_name = "rb_fn_1a7f4")]
#[unsafe(link_section = ".text.fn_1a7f4")]
pub unsafe extern "C" fn table_word() {
    naked_asm!(
        ".set push",
        ".set noreorder",
        ".set noat",
        "dsll32 $9, $4, 0x13",
        "ld $7, -32704($28)",
        "andi $8, $4, 0x7",
        "dsll $8, $8, 0x3",
        "daddu $7, $7, $8",
        "lui $8, 0x6",
        "bltz $9, .Lbc_1a820",
        "daddu $7, $7, $8",
        "ld $2, 10064($7)",
        "jr $31",
        "nop",
        ".Lbc_1a820:",
        "jr $31",
        "ld $2, 10096($7)",
        ".set pop",
    )
}

/// 0x25c88: reads the "rsw" attribute of the device record `dev` as a hex number and returns it with
/// its low byte complemented; a negative status from the open or read comes back unchanged.
#[inline(never)]
#[unsafe(export_name = "rb_fn_25c88")]
#[unsafe(link_section = ".text.fn_25c88")]
pub unsafe extern "C" fn read_rsw(dev: u64) -> i64 {
    unsafe {
        let mut buf = MaybeUninit::<[u8; 96]>::uninit();
        let b = buf.as_mut_ptr() as *mut u8;
        names::format_string(dev + 440, pool_a!(26144));
        let r = names::l1_exchange(dev, 0);
        if r < 0 {
            return r;
        }
        let r = names::parse_command_words(dev, b, 0, 0);
        if r < 0 {
            return r;
        }
        ((names::strtoul((b as u64), 0, 16) as i64) as i32 as i64) ^ 0xff
    }
}

/// 0x25d84: `()`: 0x580e8 with 0, then reads 0x3f80 twice and gives 0x47174 of bit 49 of the first and bit 48 of the second (as bits 0 and 1).
#[inline(never)]
#[unsafe(export_name = "rb_fn_25d84")]
#[unsafe(link_section = ".text.fn_25d84")]
pub unsafe extern "C" fn apply_flags() -> i64 {
    unsafe {
        names::fold_module_id_into_flags(0);
        let a = names::get_f0();
        let b = names::get_f0();
        names::discover_neighbours(((a >> 49) & 1) | (((b >> 48) & 1) << 1))
    }
}

/// 0x261d8: reads the "ver" attribute of `dev` into `buf`; 0 or a negative status.
#[unsafe(export_name = "rb_fn_261d8")]
#[unsafe(link_section = ".text.fn_261d8")]
#[inline(never)]
pub unsafe extern "C" fn read_ver(dev: u64, buf: *mut u8) -> i64 {
    unsafe {
        names::format_string(dev + 440, pool_a!(26040));
        let r = names::l1_exchange(dev, 0);
        if r < 0 {
            return r;
        }
        let r = names::parse_command_words(dev, buf, 0, 0);
        if r < 0 {
            return r;
        }
        0
    }
}

/// 0x26244: 1 when the "ver" attribute of `dev` can be read, else 0.
#[inline(never)]
#[unsafe(export_name = "rb_fn_26244")]
#[unsafe(link_section = ".text.fn_26244")]
pub unsafe extern "C" fn ver_readable(dev: u64) -> u64 {
    unsafe {
        let mut buf = MaybeUninit::<[u8; 96]>::uninit();
        let r = read_ver(dev, buf.as_mut_ptr() as *mut u8);
        let neg: u64;
        core::arch::asm!("slti {n}, {r}, 0", n = out(reg) neg, r = in(reg) r, options(pure, nomem, nostack));
        neg ^ 1
    }
}

/// 0x280f8: `()`: 0x2b948 on the local node with 0, then prints the PROM's text at gp-32552+12056.
#[inline(never)]
#[unsafe(export_name = "rb_fn_280f8")]
#[unsafe(link_section = ".text.fn_280f8")]
pub unsafe extern "C" fn local_wait_report() -> u64 {
    unsafe {
        let n = names::node_number_5ac1c();
        names::read_error_state(n, 0);
        names::console_printf(g!(-32552) + 12056)
    }
}

/// 0x2ac04: `(rec)`: 0 when the record's doubleword at +64 equals the PROM's expected value (gp-30472), else a message and -1. SGI's 14
/// instructions: the compiler's version is four bytes over the function's range.
#[unsafe(naked)]
#[unsafe(export_name = "rb_fn_2ac04")]
#[unsafe(link_section = ".text.fn_2ac04")]
pub unsafe extern "C" fn check_record(rec: u64) -> i64 {
    naked_asm!(
        ".set push",
        ".set noreorder",
        ".set noat",
        "ld $1, -30472($28)",
        "ld $5, 64($4)",
        "daddiu $29, $29, -16",
        "bne $5, $1, 2f",
        "sd $31, 0($29)",
        "move $2, $0",
        "1:",
        "jr $31",
        "daddiu $29, $29, 16",
        "2:",
        "ld $4, -32544($28)",
        "jal fn_57844",
        "daddiu $4, $4, 31760",
        "ld $31, 0($29)",
        "b 1b",
        "li $2, -1",
        ".set pop",
    )
}

/// 0x3296c: the status byte's bit 0 when bits 3:1 are clear; else prints the line for the bit set.
#[inline(never)]
#[unsafe(export_name = "rb_fn_3296c")]
#[unsafe(link_section = ".text.fn_3296c")]
pub unsafe extern "C" fn check_status_byte() -> u64 {
    unsafe {
        let b = ((names::get_f4() + 5) as *const u8).read_volatile() as u64;
        if b & 0xe == 0 {
            return b & 1;
        }
        let msg = if b & 2 != 0 {
            STR_STATUS_A
        } else if b & 8 != 0 {
            STR_STATUS_B
        } else {
            STR_STATUS_C
        };
        names::uart_put_string(FLASH + msg);
        0
    }
}

/// 0x39070: calls the routine at word 1 of the call table, returning what it returns.
#[inline(never)]
#[unsafe(export_name = "rb_fn_39070")]
#[unsafe(link_section = ".text.ovf.fn_39070")]
pub unsafe extern "C" fn call_link_check_entry() -> u64 {
    unsafe {
        let f: unsafe extern "C" fn() -> u64 = core::mem::transmute(rd64(names::get_f3() + 8));
        core::hint::black_box(f())
    }
}

/// 0x3e824: programs the IOC3 UART at `base` + 0x20170, the same way 0x3e7cc programs the one at +0x20178. The closing
/// reads go to the other UART's status and data registers, as SGI's do (seen in the stock trace).
#[inline(never)]
#[unsafe(export_name = "rb_fn_3e824")]
#[unsafe(link_section = ".text.ovf.fn_3e824")]
pub unsafe extern "C" fn program_ioc3_uart_b(base: u64) {
    unsafe {
        let mut u = base + 0x20000;
        // Keeps the base in one register so each store is a single instruction, as in SGI's.
        asm!("# {0}", inout(reg) u, options(nomem, nostack, preserves_flags));
        wr8(u + 0x176, 0);
        wr8(u + 0x173, 0x80);
        wr8(u + 0x171, 0);
        wr8(u + 0x170, 0x5f);
        wr8(u + 0x177, 6);
        wr8(u + 0x173, 3);
        wr8(u + 0x171, 0);
        wr8(u + 0x174, 3);
        wr8(u + 0x172, 7);
        wr8(u + 0x172, 1);
        rd8(u + 0x17d);
        rd8(u + 0x178);
        rd8(u + 0x17d);
    }
}

/// 0x451ac: zeroes the four registers (+0x400 on, 0x20 apart) of each of the 15 I/O request buffer entries of node `nasid`.
#[inline(never)]
#[unsafe(export_name = "rb_fn_451ac")]
#[unsafe(link_section = ".text.fn_451ac")]
pub unsafe extern "C" fn clear_io_request_buffers(nasid: u64) {
    unsafe {
        let mut p = 0x9200_0000_01c0_0000u64 + (nasid << 32);
        let end = p + 480;
        while p != end {
            wr64(p + 0x400, 0);
            wr64(p + 0x408, 0);
            p += 32;
            // The barrier keeps the last two stores relative to the stepped pointer, so one fills the branch's delay slot.
            asm!("# {0}", inout(reg) p, options(nomem, nostack, preserves_flags));
            wr64(p + 0x3f0, 0);
            wr64(p + 0x3f8, 0);
        }
    }
}

/// The string pool the monitor commands below print from, as SGI's code builds its address.
const MSG: u64 = 0xc000_0000_1fc6_5fe8;



/// 0x15d44: `(nasid)`: prints the error state of every Bridge on `nasid`: widget 0's when its part number is a Bridge's, else each widget a probe finds
/// (the node's own interface widget skipped) whose part number is. A fault on the way reports the node and carries on.
#[inline(never)]
#[unsafe(export_name = "rb_fn_15d44")]
#[unsafe(link_section = ".text.fn_15d44")]
pub unsafe extern "C" fn dump_bridges_of_node(nasid: u64) {
    unsafe {
        let mut jb = MaybeUninit::<[u64; 13]>::uninit();
        let mut saved = MaybeUninit::<u64>::uninit();
        let mut rec = MaybeUninit::<[u64; 15]>::uninit();
        let ctx: [u64; 2] = [crate::code_at!(0x57844, names::console_printf) as u64, 1];
        names::interface_nibble(nasid);
        if names::set_handler(jb.as_mut_ptr() as u64, saved.as_mut_ptr() as u64) != 0 {
            names::console_printf(MSG + 16984, nasid);
            names::console_printf(MSG + 17048);
            names::set_handler_plain(rd64(saved.as_ptr() as u64));
            return;
        }
        let base = (nasid << 32).wrapping_add(0x9200_0000_0000_0000);
        // Bit 12 set folds the two Bridge part numbers 0xc002 and 0xd002 into one compare.
        let part = (rd32(base + 4) >> 12) & 0xffff;
        if (part | 0x1000) == 0xd002 {
            names::widget_regs_record(nasid, rec.as_mut_ptr() as u64, 8, ctx.as_ptr() as u64);
            names::print_bridge_errors(rec.as_ptr() as u64, ctx.as_ptr() as u64);
        } else if part == 0 || part == 0xd000 {
            let mut w = names::find_port_from(base, 0);
            while w >= 0 {
                if names::interface_nibble(nasid) != w as u64 {
                    let part = ((names::read_widget_id_flag1(nasid, w as u64) as u32) >> 12) & 0xffff;
                    if (part | 0x1000) == 0xd002 {
                        names::widget_regs_record(nasid, rec.as_mut_ptr() as u64, w as u64, ctx.as_ptr() as u64);
                        names::print_bridge_errors(rec.as_ptr() as u64, ctx.as_ptr() as u64);
                    }
                }
                w = names::find_port_from(base, w + 1);
            }
        }
        names::set_handler_plain(rd64(saved.as_ptr() as u64));
    }
}

/// 0x15f0c: `(dev, flags)`: Bridge error dump command. With bit 0 of `flags` it takes a node from the argument stack and dumps that node's Bridges;
/// without, it walks the configuration table the PROM keeps for this node and dumps each entry of type 1 that has a node, or says why it cannot.
#[inline(never)]
#[unsafe(export_name = "rb_fn_15f0c")]
#[unsafe(link_section = ".text.fn_15f0c")]
pub unsafe extern "C" fn bridge_error_dump_command(dev: u64, flags: u64) {
    unsafe {
        let node = names::node_number_5ac1c();
        names::console_printf(MSG + 17080);
        if flags & 1 != 0 {
            let n = names::pop_word(dev);
            dump_bridges_of_node(n as i16 as i64 as u64);
        } else {
            let cfg = (node << 32) | 0xa800_0000_01b0_0000;
            if rd32(cfg) != 0x5043_4647 {
                names::console_printf(MSG + 17176);
                names::console_printf(MSG + 17256);
                return;
            }
            let n = rd32(cfg + 8) as i32;
            let mut p = cfg;
            let mut i = 0;
            while i < n {
                if rd8(p + 32) == 1 {
                    let h = rd16(p + 34) as i16;
                    if h != -1 {
                        dump_bridges_of_node(h as i64 as u64);
                    }
                }
                i += 1;
                p += 512;
            }
        }
        names::console_printf(MSG + 17128);
    }
}

/// 0x160b0: monitor command that prints the board and error-info dump (0x49634).
#[inline(never)]
#[unsafe(export_name = "rb_fn_160b0")]
#[unsafe(link_section = ".text.fn_160b0")]
pub unsafe extern "C" fn error_dump_command() -> u64 {
    unsafe { names::dump_error_nodes_with_labels() }
}

/// 0x160cc: monitor command that gathers the hardware error state (0x3ecb8) and prints it between its two forced-dump heading lines.
#[inline(never)]
#[unsafe(export_name = "rb_fn_160cc")]
#[unsafe(link_section = ".text.fn_160cc")]
pub unsafe extern "C" fn hardware_error_dump_command() -> u64 {
    unsafe {
        names::print_all_error_nodes();
        names::print_error_nodes(MSG + 16888, MSG + 16936)
    }
}

/// 1 when `v` is non-zero, as SGI's `sltu` leaves it: the compiler adds a mask to a `bool`.
#[inline(always)]
fn nonzero(v: u64) -> u64 {
    let r: u64;
    unsafe { asm!("sltu {r}, $zero, {v}", r = out(reg) r, v = in(reg) v, options(nomem, nostack, pure)) };
    r
}

/// 0x1610c: `(dev, given)`: interrupt mask command. With an argument it pops the mask and sets CP0 Status bits 15:8 to it and IE (bit 0)
/// to whether it is non-zero; then prints the mask and IE from Status.
#[inline(never)]
#[unsafe(export_name = "rb_fn_1610c")]
#[unsafe(link_section = ".text.fn_1610c")]
pub unsafe extern "C" fn interrupt_mask_command(dev: u64, given: u64) -> u64 {
    unsafe {
        if given != 0 {
            let m = names::pop_word(dev);
            let sr = names::read_cp0_register(12);
            names::write_cp0_register(12, nonzero(m) | (sr & !0xff00) | (m << 8));
        }
        let sr = names::read_cp0_register(12);
        names::console_printf(MSG + 16848, (sr >> 8) & 0xff, sr & 1)
    }
}

/// 0x51a0: restores the registers parked in FP registers 6 to 31 (0x50c8's), steps EPC over the instruction that stopped the program and
/// returns from the exception.
#[unsafe(naked)]
#[unsafe(export_name = "rb_fn_051a0")]
#[unsafe(link_section = ".text.fn_051a0")]
pub unsafe extern "C" fn resume_after_stop() {
    naked_asm!(
        ".set push",
        ".set noreorder",
        ".set noat",
        "dmfc0 $25, $14",
        "dmfc1 $1, $f6",
        "dmfc1 $4, $f7",
        "dmfc1 $5, $f8",
        "dmfc1 $6, $f9",
        "dmfc1 $2, $f10",
        "dmfc1 $3, $f11",
        "dmfc1 $12, $f12",
        "daddi $25, $25, 4",
        "dmtc0 $25, $14",
        "dmfc1 $13, $f13",
        "dmfc1 $14, $f14",
        "dmfc1 $15, $f15",
        "dmfc1 $8, $f16",
        "dmfc1 $9, $f17",
        "dmfc1 $10, $f18",
        "dmfc1 $11, $f19",
        "dmfc1 $16, $f20",
        "dmfc1 $17, $f21",
        "dmfc1 $18, $f22",
        "dmfc1 $19, $f23",
        "dmfc1 $20, $f24",
        "dmfc1 $21, $f25",
        "dmfc1 $24, $f27",
        "dmfc1 $25, $f28",
        "dmfc1 $29, $f29",
        "dmfc1 $31, $f31",
        "eret",
        ".set pop",
    )
}



#[inline(always)]
unsafe fn epc() -> u64 {
    let r: u64;
    asm!("dmfc0 {r}, $14", r = out(reg) r, options(nomem, nostack, preserves_flags));
    r
}

/// 0x5210: breakpoint stop: prints the high half of the instruction at EPC and EPC, and asks whether to go on. Anything but `q` resumes (0x51a0),
/// `q` re-enters POD mode.
#[inline(never)]
#[unsafe(export_name = "rb_fn_05210")]
#[unsafe(link_section = ".text.fn_05210")]
pub unsafe extern "C" fn report_breakpoint() -> ! {
    unsafe {
        names::write_console_string(0xc000_0000_1fc7_4c28);
        let pc = epc();
        names::put_hex_doubleword((rd32(pc) >> 16) as u64 & 0xf_ffff);
        names::write_console_string(0xc000_0000_1fc7_4c3b);
        names::put_hex_doubleword(pc);
        names::write_console_string(0xc000_0000_1fc7_4c78);
        if names::wait_object_no_deadline() != 0x71 {
            resume_after_stop();
        }
        names::report_exception(0xf2, 0xc000_0000_1fc7_4c48)
    }
}

/// 0x52cc: `(code, text)`: watchpoint stop (4 bytes over SGI's size, so an overflow function): prints EPC and asks whether to go on. Anything but `q` resumes (0x51a0), `q` reports `code` and `text` as the
/// caller gave them.
#[inline(never)]
#[unsafe(export_name = "rb_fn_052cc")]
#[unsafe(link_section = ".text.ovf.fn_052cc")]
pub unsafe extern "C" fn report_watchpoint(code: u64, text: u64) -> ! {
    unsafe {
        names::write_console_string(0xc000_0000_1fc7_4c5f);
        names::put_hex_doubleword(epc());
        (names::console_write(10) as i64);
        names::write_console_string(0xc000_0000_1fc7_4c78);
        if names::wait_object_no_deadline() != 0x71 {
            resume_after_stop();
        }
        names::report_exception(code, text)
    }
}



/// 0x16b3c: `(x)`: prints the eight lower-case hex digits of the low 32 bits of `x`, most significant first, one character at a time through 0x32d00.
#[inline(never)]
#[unsafe(export_name = "rb_fn_16b3c")]
#[unsafe(link_section = ".text.fn_16b3c")]
pub unsafe extern "C" fn print_hex_word(x: u64) {
    unsafe {
        let mut v = x as u32;
        let mut left = 8;
        while left != 0 {
            let d = v >> 28;
            v <<= 4;
            names::write_console_char(if d < 10 { d + 48 } else { d + 87 } as u64);
            left -= 1;
        }
    }
}

/// 0x16ba0: `(addr, buf, bare)`: formats `addr` into `buf` as `0x<addr>` when 0x169d4 knows no symbol for it, else as `<name>+0x<distance, 4 digits>`; with `bare` set and a distance of 0 only
/// the name. Gives `buf`.
#[inline(never)]
#[unsafe(export_name = "rb_fn_16ba0")]
#[unsafe(link_section = ".text.fn_16ba0")]
pub unsafe extern "C" fn format_symbol_offset(addr: u64, buf: u64, bare: u64) -> u64 {
    unsafe {
        let mut dist = 0u64;
        let name = names::lookup_symbol_distance(addr, (&raw mut dist as u64));
        let dist = core::ptr::read_volatile(&dist);
        let (fmt, arg) = if name == 0 {
            (13072, addr)
        } else if dist != 0 || bare == 0 {
            (13080, name)
        } else {
            (13064, name)
        };
        names::format_string(buf, FLASH + STR_POOL_A + fmt, arg, dist);
        buf
    }
}

/// 0x18580: `(addr)`: 0x16c74 on the instruction at `addr`, with its two options zero; gives the bytes it used.
#[inline(never)]
#[unsafe(export_name = "rb_fn_18580")]
#[unsafe(link_section = ".text.fn_18580")]
pub unsafe extern "C" fn disassemble_one(addr: u64) -> u64 {
    unsafe { names::disassemble_instruction(addr, 0, 0) }
}

/// 0x185a0: `(rec)`: hands the record at `rec` to 0x611c with the symbol table of the local node (the pointers at +0x30 and +0x38 and the word at +0x2c of the block the node's page at 0x2000+0xd0 points to) when
/// bit 13 of the word 0x3f80 gives is set and the block exists, else with the PROM's own table; a first answer of -1 falls back to the PROM's table. Gives 0x611c's answer.
#[inline(never)]
#[unsafe(export_name = "rb_fn_185a0")]
#[unsafe(link_section = ".text.fn_185a0")]
pub unsafe extern "C" fn find_symbol_record(rec: u64) -> i64 {
    unsafe {
        // The node's page, through the uncached window, as SGI's code builds it from the node number.
        fn page(n: u64) -> u64 {
            (0x9600_0000_0000_0000u64.wrapping_add(n << 32)) | 0x2000
        }
        if names::get_f0() & 0x2000 != 0 && rd64(page(names::node_number_5ac1c()) + 0xd0) != 0 && rd64(rd64(page(names::node_number_5ac1c()) + 0xd0) + 0x30) != 0 {
            let n1 = names::node_number_5ac1c();
            let n2 = names::node_number_5ac1c();
            let n3 = names::node_number_5ac1c();
            let c = rd32(rd64(page(n3) + 0xd0) + 0x2c) as i32 as i64 as u64;
            let p2 = rd64(page(n2) + 0xd0);
            let p1 = rd64(page(n1) + 0xd0);
            let end = rd64(p2 + 0x38);
            let start = rd64(p1 + 0x30);
            let r = names::unsupported_c(rec, start, end, c);
            if r != -1 {
                return r;
            }
        }
        let t = g!(-32752);
        let c = rd32(t + 23232) as i32 as i64 as u64;
        names::unsupported_c(rec, t + 23200, t + 23216, c)
    }
}

/// 0x186b8: `(dev, argc)`: the disassemble command: pops a count when `argc` is 2 or more, then the address, and disassembles instructions from there (0x18580), checking the link (0x4d61c) before each, until
/// the count of instructions runs out or the check stops it. A negative or missing count is the instructions left in the symbol that holds the address (0x185a0), or 12 when none is known.
#[inline(never)]
#[unsafe(export_name = "rb_fn_186b8")]
#[unsafe(link_section = ".text.fn_186b8")]
pub unsafe extern "C" fn disassemble_command(dev: u64, argc: u64) -> u64 {
    unsafe {
        let mut count: i32 = if argc >= 2 { names::pop_word(dev) as i32 } else { -1 };
        let mut addr = names::pop_word(dev);
        if count < 0 {
            let mut rec = MaybeUninit::<[u64; 3]>::uninit();
            let r = rec.as_mut_ptr() as *mut u64;
            core::ptr::write_volatile(r.add(1), addr);
            let found = names::find_symbol_record((r as u64));
            if found >= 0 {
                let start = core::ptr::read_volatile(r.add(1));
                let size = core::ptr::read_volatile(r.add(2) as *const i32) as i64;
                let left = size.wrapping_sub(addr.wrapping_sub(start) as i64);
                count = ((left as u64) >> 2) as i32;
            }
            if count < 1 {
                count = 12;
            }
        }
        let mut ret = count as i64 as u64;
        if count > 0 {
            loop {
                ret = names::poll_link(dev + 1208);
                if ret != 0 {
                    break;
                }
                ret = names::disassemble_one(addr);
                count = count.wrapping_sub((ret as i32) >> 2);
                addr = addr.wrapping_add(ret);
                if count <= 0 {
                    break;
                }
            }
        }
        ret
    }
}

/// 0x1c32c: `(list)`: parks the caller on `list` with no delay (0x1d8c8) until the count in its first word is zero.
#[inline(never)]
#[unsafe(export_name = "rb_fn_1c32c")]
#[unsafe(link_section = ".text.ovf.fn_1c32c")]
pub unsafe extern "C" fn run_parked_contexts(list: u64) {
    unsafe {
        loop {
            if rd32(list) == 0 {
                return;
            }
            names::park_timed_context(list, 0);
        }
    }
}

/// 0x1c36c: `(list, entry, stack, arg)`: queues the caller's context on `list` stamped with the time now, as 0x1d8c8 does; when that context first runs this call starts `entry(arg)` on `stack`
/// and the queue's next entry (0x5af80), else gives the value the context resumes with.
#[inline(never)]
#[unsafe(export_name = "rb_fn_1c36c")]
#[unsafe(link_section = ".text.fn_1c36c")]
pub unsafe extern "C" fn park_and_start(list: u64, entry: u64, stack: u64, arg: u64) -> u64 {
    unsafe {
        // The three arguments wait in the frame, as in SGI's code, so only `list` needs a saved register.
        let mut keep = MaybeUninit::<[u64; 3]>::uninit();
        let k = keep.as_mut_ptr() as *mut u64;
        core::ptr::write_volatile(k, entry);
        core::ptr::write_volatile(k.add(1), stack);
        core::ptr::write_volatile(k.add(2), arg);
        let now = names::usec_now();
        let n = rd32(list) as i32 as i64;
        wr64((list as i64 + n * 112) as u64 + 8, now);
        let n = (n as i32).wrapping_add(1) as i64;
        wr32(list, n as u32);
        let r = names::save_context((list as i64 + n * 112 - 96) as u64);
        if r != 0 {
            return r;
        }
        names::run_on_stack_then_take_largest(list, core::ptr::read_volatile(k), core::ptr::read_volatile(k.add(1)), core::ptr::read_volatile(k.add(2)))
    }
}

/// 0x25dd4: `(dev)`: pops three words, runs the vector transaction 0x25ea0 with code 3 on the third, the second and a buffer that starts as the first; when that gives 0 prints the buffer as "RdData".
/// Gives 0x25ea0's answer when it is not 0, else what the print gives.
#[inline(never)]
#[unsafe(export_name = "rb_fn_25dd4")]
#[unsafe(link_section = ".text.fn_25dd4")]
pub unsafe extern "C" fn vector_rddata_command(dev: u64) -> u64 {
    unsafe {
        let mut data = MaybeUninit::<u64>::uninit();
        let d = data.as_mut_ptr();
        core::ptr::write_volatile(d, names::pop_word(dev));
        let b = names::pop_word(dev);
        let a = names::pop_word(dev);
        let r = names::run_vector_transaction(a, b, 3, (d as u64));
        if r != 0 {
            return r;
        }
        names::console_printf(g!(-32552) + 12600, core::ptr::read_volatile(d))
    }
}

/// 0x25e48: `(dev)`: as 0x25dd4 with code 1 and no print; gives 0x25ea0's answer.
#[inline(never)]
#[unsafe(export_name = "rb_fn_25e48")]
#[unsafe(link_section = ".text.fn_25e48")]
pub unsafe extern "C" fn vector_code1_command(dev: u64) -> u64 {
    unsafe {
        let mut data = MaybeUninit::<u64>::uninit();
        let d = data.as_mut_ptr();
        core::ptr::write_volatile(d, names::pop_word(dev));
        let b = names::pop_word(dev);
        let a = names::pop_word(dev);
        names::run_vector_transaction(a, b, 1, (d as u64))
    }
}

/// 0x285c0: `(dev)`: refuses (0x2f204, which prints why) in mode 2 and in mode 1; otherwise sets up this node's memory refresh from the Hub clock (0x568ec) and probes the banks of node 0 (0x566c8).
/// Gives 0x2f204's answer when it refused, else the probe's.
#[inline(never)]
#[unsafe(export_name = "rb_fn_285c0")]
#[unsafe(link_section = ".text.ovf.fn_285c0")]
pub unsafe extern "C" fn probe_memory_command(dev: u64) -> u64 {
    unsafe {
        let r = names::read_pair_entry(dev, 2);
        if r != 0 {
            return r;
        }
        let r = names::read_pair_entry(dev, 1);
        if r != 0 {
            return r;
        }
        let node = names::node_number_5ac1c();
        names::md_refresh_setup(node, rd64(g!(-30712)));
        let mut banks = MaybeUninit::<u64>::uninit();
        names::probe_memory_banks(0, banks.as_mut_ptr())
    }
}

/// 0x287ec: `(dst, code)`: copies the text 0x58ac4 gives for the low byte of `code` to `dst` (0x4cf50).
#[inline(never)]
#[unsafe(export_name = "rb_fn_287ec")]
#[unsafe(link_section = ".text.fn_287ec")]
pub unsafe extern "C" fn copy_error_message(dst: u64, code: u64) {
    unsafe {
        names::copy_cstr(dst, names::error_code_text(code & 0xff));
    }
}

/// 0x2cbe8: `(x)`: `x` with its 64 bits in reverse order, by swapping halves and then ever smaller groups with the mask words of SGI's table.
#[inline(never)]
#[unsafe(export_name = "rb_fn_2cbe8")]
#[unsafe(link_section = ".text.fn_2cbe8")]
pub unsafe extern "C" fn reverse_bits64(x: u64) -> u64 {
    unsafe {
        let v = (x << 32) | (x >> 32);
        let v = ((v >> 16) & g!(-30416)) | ((v << 16) & g!(-30408));
        let v = ((v >> 8) & g!(-30400)) | ((v << 8) & g!(-30392));
        let v = ((v >> 4) & g!(-30384)) | ((v << 4) & g!(-30376));
        let v = ((v >> 2) & g!(-30368)) | ((v << 2) & g!(-30360));
        ((v >> 1) & g!(-30456)) | ((v << 1) & g!(-30464))
    }
}

/// 0x2cc84: `(words, start, count)`: the `count` bits that begin at bit `start` of the bit string in `words` (bit 0 is the top bit of the first doubleword), the first one the top bit of the result.
#[inline(never)]
#[unsafe(export_name = "rb_fn_2cc84")]
#[unsafe(link_section = ".text.ovf.fn_2cc84")]
pub unsafe extern "C" fn extract_scan_bits(words: *const u64, start: i32, count: i32) -> u64 {
    unsafe {
        let mut v = 0u64;
        let mut bit = start;
        let mut left = count;
        while left > 0 {
            let idx = bit.wrapping_add((bit >> 31) & 63) >> 6;
            let word = core::ptr::read(words.offset(idx as isize));
            v = (v << 1) | ((word >> (63i32.wrapping_sub(bit & 63) as u32 & 63)) & 1);
            bit = bit.wrapping_add(1);
            left -= 1;
        }
        v
    }
}

/// The scan engine's access routine: `(op, buf, node)`. Op 3 reads the status word; 0, 2, 4 and 6 write to the engine.
type ScanAccess = unsafe extern "C" fn(op: u64, buf: *mut u64, node: u64) -> i64;



/// 0x2ce60: `(scan, node)`: waits for the scan engine, sends it command 6 with a zero word and waits again. Gives 0 or the first negative answer.
#[inline(never)]
#[unsafe(export_name = "rb_fn_2ce60")]
#[unsafe(link_section = ".text.fn_2ce60")]
pub unsafe extern "C" fn start_scan(scan: u64, node: u64) -> i64 {
    unsafe {
        let access: ScanAccess = core::mem::transmute(scan);
        let mut zero = 0u64;
        let r = names::wait_scan_ready(scan, node);
        if r < 0 {
            return r;
        }
        let r = access(6, &mut zero, node);
        if r < 0 {
            return r;
        }
        let r = names::wait_scan_ready(scan, node);
        if r < 0 {
            return r;
        }
        0
    }
}

/// `$b` plus `$off` bytes, computed where it is used: the compiler otherwise keeps each slot's address in a saved register.
macro_rules! slot {
    ($b:expr, $off:literal) => {{
        let out: *mut u64;
        asm!("daddiu {o}, {b}, {d}", o = out(reg) out, b = in(reg) $b, d = const $off, options(nostack, preserves_flags));
        out
    }};
}

/// 0x2ced0: `(scan, node, chain, data, bits)`: loads `bits` bits of `data` into scan chain `chain`, a doubleword at a time from the last, each bit-reversed and sent
/// with a control word (chain and bit count, 0 for 64) between waits for the engine. Gives 0 or the first negative answer.
#[inline(never)]
#[unsafe(export_name = "rb_fn_2ced0")]
#[unsafe(link_section = ".text.fn_2ced0")]
pub unsafe extern "C" fn load_scan_chain(scan: u64, node: u64, chain: u64, data: *const u64, bits: u64) -> i64 {
    unsafe {
        let access: ScanAccess = core::mem::transmute(scan);
        let words = (bits as i32).wrapping_add(63) / 64;
        if words <= 0 {
            return 0;
        }
        let tail = bits & 0x3f;
        let control = (chain << 6) as i32 as i64 as u64;
        let mut w = MaybeUninit::<[u64; 3]>::uninit();
        let mut i = words as isize;
        loop {
            let b = w.as_mut_ptr() as *mut u64;
            *b = 0;
            *b.add(1) = control | if i > 1 { 0 } else { tail };
            *b.add(2) = names::reverse_bits64(*data.offset(i - 1));
            let r = names::wait_scan_ready(scan, node);
            if r < 0 {
                return r;
            }
            let r = access(2, slot!(b, 8), node);
            if r < 0 {
                return r;
            }
            let r = names::wait_scan_ready(scan, node);
            if r < 0 {
                return r;
            }
            let r = access(0, slot!(b, 16), node);
            if r < 0 {
                return r;
            }
            let r = access(4, b, node);
            if r < 0 {
                return r;
            }
            let r = names::wait_scan_ready(scan, node);
            if r < 0 {
                return r;
            }
            i -= 1;
            if i == 0 {
                return 0;
            }
        }
    }
}

/// 0x2d0dc: `(node)`: loads the Hub's array self test chains, chain 3 with 1 bit and chain 2 with 110, and starts the scan engine. Gives 0 or the first negative answer.
#[inline(never)]
#[unsafe(export_name = "rb_fn_2d0dc")]
#[unsafe(link_section = ".text.fn_2d0dc")]
pub unsafe extern "C" fn prepare_abist_chains(node: u64) -> i64 {
    unsafe {
        let r = names::load_scan_chain(g!(-32456), node, 3, g!(-32496) + 28112, 1);
        if r < 0 {
            return r;
        }
        let r = names::load_scan_chain(g!(-32456), node, 2, g!(-32496) + 28168, 110);
        if r < 0 {
            return r;
        }
        let r = names::start_scan(g!(-32456), node);
        if r < 0 {
            return r;
        }
        0
    }
}

/// 0x2d490: `(node)`: as 0x2d0dc for the other self test's tables: chain 3 with 3 bits and chain 2 with 114, then the scan engine.
#[inline(never)]
#[unsafe(export_name = "rb_fn_2d490")]
#[unsafe(link_section = ".text.fn_2d490")]
pub unsafe extern "C" fn prepare_abist_chains_wide(node: u64) -> i64 {
    unsafe {
        let r = names::load_scan_chain(g!(-32448), node, 3, g!(-32432) + 28008, 3);
        if r < 0 {
            return r;
        }
        let r = names::load_scan_chain(g!(-32448), node, 2, g!(-32432) + 28080, 114);
        if r < 0 {
            return r;
        }
        let r = names::start_scan(g!(-32448), node);
        if r < 0 {
            return r;
        }
        0
    }
}

/// 0x2f8f4: `(args, reg)`: pops a node number and prints register `reg`: the word at SGI's base plus `reg`'s offset word, with the node's low 16 bits (signed) put in bits 63:32.
#[inline(never)]
#[unsafe(export_name = "rb_fn_2f8f4")]
#[unsafe(link_section = ".text.fn_2f8f4")]
pub unsafe extern "C" fn print_node_register_command(args: u64, reg: u64) -> u64 {
    unsafe {
        let node = names::pop_word(args);
        let addr = (((node as i16 as i64) << 32) as u64).wrapping_add(*((reg + 8) as *const u64)).wrapping_add(g!(-30856));
        names::print_register_value(g!(-32432) + 30248, reg, addr, *(addr as *const i32) as i64 as u64, 3)
    }
}

/// 0x39f94: `(ident)`: whether a CPU identity byte is a known part. SGI's PROM knows none.
#[inline(never)]
#[unsafe(export_name = "rb_fn_39f94")]
#[unsafe(link_section = ".text.fn_39f94")]
pub unsafe extern "C" fn cpu_identity_known(_ident: u64) -> u64 {
    0
}

// ---- the register print commands' helpers, the console and UART text writers, and the lookup helpers ----



/// A doubleword of SGI's global-pointer table, reloaded at every use so the compiler keeps no saved register for it.
macro_rules! gv {
    ($slot:expr) => {{
        let v: u64;
        unsafe { asm!("ld {v}, {s}($gp)", v = out(reg) v, s = const $slot, options(nostack, preserves_flags)) };
        v
    }};
}

/// The register window of node numbers: a node's registers sit at this base plus the number shifted up 32 bits.
const NODE_REGS: u64 = 0x9200_0000_0000_0000;

/// The uncached window onto node memory: a node's pages sit at this base plus the node number shifted up 32 bits.
const NODE_UNCACHED: u64 = 0x9600_0000_0000_0000;

/// 0x2f9a0: `(_, rec)`: prints the value `combine_fields` gives for the record, at the record's offset in the local node's window, flag 1.
#[inline(never)]
#[unsafe(export_name = "rb_fn_2f9a0")]
#[unsafe(link_section = ".text.fn_2f9a0")]
pub unsafe extern "C" fn print_local_table_value(_dev: u64, rec: u64) -> u64 {
    unsafe {
        let node = names::node_number_5ac1c();
        let value = names::combine_register_fields(gv!(-32432) + 30248, rec);
        names::print_register_value(gv!(-32432) + 30248, rec, rd64(rec + 8) | (node << 32).wrapping_add(NODE_REGS), value, 1)
    }
}

/// 0x2fa10: `(dev, rec)`: pops a value and prints it at the record's offset in the local node's window, flag 0.
#[inline(never)]
#[unsafe(export_name = "rb_fn_2fa10")]
#[unsafe(link_section = ".text.ovf.fn_2fa10")]
pub unsafe extern "C" fn pop_and_print_local_value(dev: u64, rec: u64) -> u64 {
    unsafe {
        let node = names::node_number_5ac1c();
        let value = names::pop_word(dev);
        names::print_register_value(g!(-32432) + 30248, rec, rd64(rec + 8) | (node << 32).wrapping_add(NODE_REGS), value, 0)
    }
}

/// 0x2fb8c: `(table, rec)`: ORs, for each of the record's field entries (a 16-bit first index at +16 and a count at +18, entries of
/// 16 bytes from the pointer at +8 of the table) with a non-zero flag byte at +7, the doubleword at +8 shifted left by the byte at +5.
#[inline(never)]
#[unsafe(export_name = "rb_fn_2fb8c")]
#[unsafe(link_section = ".text.fn_2fb8c")]
pub unsafe extern "C" fn combine_register_fields(table: u64, rec: u64) -> u64 {
    unsafe {
        let mut e = rd64(table + 8) + ((rd16(rec + 16) as u64) << 4);
        let mut value = 0;
        for _ in 0..rd8(rec + 18) {
            if rd8(e + 7) != 0 {
                value |= rd64(e + 8) << (rd8(e + 5) & 63);
            }
            e += 16;
        }
        value
    }
}

/// 0x32770: `(v)`: writes `v` as sixteen lower-case hex digits, top nibble first, through the console's character entry; -1 when one fails.
#[inline(never)]
#[unsafe(export_name = "rb_fn_32770")]
#[unsafe(link_section = ".text.fn_32770")]
pub unsafe extern "C" fn put_hex_doubleword(v: u64) -> i64 {
    unsafe {
        let mut v = v;
        for _ in 0..16 {
            let d = v >> 60;
            if (names::console_write(d + if d < 10 { 48 } else { 87 }) as i64) < 0 {
                return -1;
            }
            v <<= 4;
        }
        0
    }
}

/// 0x328ac: `(s)`: sends the string `s` (the PROM's own null text when `s` is zero) to the UART a byte at a time; -1 when one fails.
#[inline(never)]
#[unsafe(export_name = "rb_fn_328ac")]
#[unsafe(link_section = ".text.fn_328ac")]
pub unsafe extern "C" fn uart_put_string(s: u64) -> i64 {
    unsafe {
        let mut p = if s == 0 { g!(-32440) + 31672 } else { s };
        loop {
            let c = rd8(p);
            if c == 0 {
                return 0;
            }
            if names::uart_putc(c as u64) < 0 {
                return -1;
            }
            p += 1;
        }
    }
}

/// 0x329e4: waits for a received console byte, polling the status 2000 times between LED writes that alternate 0xc0 and 0xcc; gives the byte.
#[inline(never)]
#[unsafe(export_name = "rb_fn_329e4")]
#[unsafe(link_section = ".text.fn_329e4")]
pub unsafe extern "C" fn uart_wait_byte() -> u64 {
    unsafe {
        let mut led = 0xc0;
        loop {
            for _ in 0..2000 {
                if names::check_status_byte() != 0 {
                    return names::read_byte_at_f4();
                }
            }
            names::set_led(led);
            led ^= 0xc;
        }
    }
}

/// 0x32a4c: `(dev, hi, lo, delay_us)`: one NIC transfer as 0x5bc8 does, on register 0x38 reached through 0x5390c and 0x53954: writes
/// the timer base word with `hi << 10` and `lo << 2`, polls for bit 1, waits `delay_us` and gives bit 0 of the last word read.
#[inline(never)]
#[unsafe(export_name = "rb_fn_32a4c")]
#[unsafe(link_section = ".text.fn_32a4c")]
pub unsafe extern "C" fn nic_transfer_remote(dev: u64, hi: u64, lo: u64, delay_us: u64) -> u64 {
    unsafe {
        let mut word = names::timer_base_word() | (((hi << 10) | (lo << 2)) as u32 as i32 as i64 as u64);
        names::hub_block_write_local(dev, 0, 0x38, word);
        let out = &mut word as *mut u64 as u64;
        wr64(out, word);
        while names::hub_block_read_local(dev, 0, 0x38, out) >= 0 && rd64(out) & 2 == 0 {}
        names::delay_usec(delay_us);
        rd64(out) & 1
    }
}

/// 0x32b04: `(index, p, dev)`: the remote register access `index` selects: 0, 2, 4, 5 and 6 write the doubleword at `p` to register 0x50,
/// 0x60, 0x68, 0x70 and 0x78 through 0x5390c; 1 and 3 read register 0x50 and 0x58 into `p` through 0x53954; -999 for an index past 6.
#[inline(never)]
#[unsafe(export_name = "rb_fn_32b04")]
#[unsafe(link_section = ".text.fn_32b04")]
pub unsafe extern "C" fn remote_register_access(index: u64, p: u64, dev: u64) -> i64 {
    unsafe {
        if index > 6 {
            return -999;
        }
        // The register is 0x50 plus eight times a 3-bit field of the constant, and indexes 1 and 3 read.
        let reg = 0x50 + (((0x16_3280u64 >> (index * 3)) & 7) << 3);
        if (0b1010 >> index) & 1 != 0 { names::hub_block_read_local(dev, 0, reg, p) } else { names::hub_block_write_local(dev, 0, reg, rd64(p)) }
    }
}

/// 0x32bb0: `(index, p, node)`: runs the local node register routine `index` selects (0x32bfc, 0x32bdc, 0x32c9c, 0x32c7c, 0x32c5c, 0x32c3c,
/// 0x32c1c, from SGI's table) with `p` and `node` and gives 0, or -999 for an index past 6. Assembly: it jumps to the routine and has no frame.
#[unsafe(naked)]
#[unsafe(export_name = "rb_fn_32bb0")]
#[unsafe(link_section = ".text.fn_32bb0")]
pub unsafe extern "C" fn local_register_access(index: u64, p: u64, node: u64) -> i64 {
    naked_asm!(
        ".set push",
        ".set noreorder",
        ".set noat",
        "ld $2, -32416($28)",
        "sltiu $7, $4, 7",
        "dsll $3, $4, 3",
        "daddiu $2, $2, 944",
        "beqz $7, 1f",
        "daddu $2, $2, $3",
        "ld $3, 0($2)",
        "jr $3",
        "move $2, $0",
        "1:",
        "jr $31",
        "li $2, -999",
        ".set pop",
    )
}

/// 0x32ea4: `(dst, src)`: copies the string `src` to `dst` with a-z turned to capitals, ends it with a NUL and gives the address of that NUL.
#[inline(never)]
#[unsafe(export_name = "rb_fn_32ea4")]
#[unsafe(link_section = ".text.fn_32ea4")]
pub unsafe extern "C" fn copy_uppercase(dst: u64, src: u64) -> u64 {
    unsafe {
        let (mut d, mut s) = (dst, src);
        loop {
            let c = rd8(s);
            if c == 0 {
                wr8(d, 0);
                return d;
            }
            wr8(d, if c.wrapping_sub(97) < 26 { c - 32 } else { c });
            s += 1;
            d += 1;
        }
    }
}

/// 0x32f2c: `(table, name, prefix)`: the 24-byte register record of `table` (records from the pointer at +0, their name offsets into the strings at +16) whose
/// name is `name` in capitals; with `prefix` an exact match wins and otherwise a name that starts with it, when only one does. 0 when none.
#[inline(never)]
#[unsafe(export_name = "rb_fn_32f2c")]
#[unsafe(link_section = ".text.fn_32f2c")]
pub unsafe extern "C" fn find_register_record(table: u64, name: u64, prefix: u64) -> u64 {
    unsafe {
        let mut buf = MaybeUninit::<[u8; 80]>::uninit();
        let b = buf.as_mut_ptr() as u64;
        let (mut e, strs) = (rd64(table), rd64(table + 16));
        names::copy_uppercase(b, name);
        let len = if prefix != 0 { names::string_length(b) as i32 as i64 as u64 } else { 0 };
        let (mut found, mut last) = (0, 0);
        while rd32(e) != 0 {
            let s = rd32(e) as u64 + strs;
            if prefix == 0 || names::strncmp_words(b, s, len) == 0 {
                if names::str_compare_unbounded(b, s) == 0 {
                    return e;
                }
                found += 1;
                last = e;
            }
            e += 24;
        }
        if prefix != 0 && found == 1 { last } else { 0 }
    }
}

/// 0x33078: `(name)`: the address of the 24-byte record whose name pointer (from the table at gp-32392) equals `name`, or 0.
#[inline(never)]
#[unsafe(export_name = "rb_fn_33078")]
#[unsafe(link_section = ".text.fn_33078")]
pub unsafe extern "C" fn find_record_by_name(name: u64) -> u64 {
    unsafe {
        let mut e = g!(-32392);
        if rd64(e.wrapping_sub(16224)) == 0 {
            return 0;
        }
        let mut base = g!(-32408);
        loop {
            let n = rd64(e.wrapping_sub(16240));
            if n != 0 && names::str_compare_unbounded(n, name) == 0 {
                return base.wrapping_add(0x5c090);
            }
            e = e.wrapping_add(24);
            if rd64(e.wrapping_sub(16224)) == 0 {
                return 0;
            }
            base = base.wrapping_add(24);
        }
    }
}

/// 0x33198: `(list, s)`: appends to the record's token list a push of each 8-byte chunk of the string `s`, last chunk first, then a push of its length.
#[inline(never)]
#[unsafe(export_name = "rb_fn_33198")]
#[unsafe(link_section = ".text.ovf.fn_33198")]
pub unsafe extern "C" fn queue_string_pushes(list: u64, s: u64) -> u64 {
    unsafe {
        let len = names::string_length(s) as i32;
        let mut off = len.wrapping_sub(1) & !7;
        while off >= 0 {
            let mut word = MaybeUninit::<u64>::uninit();
            names::move_bytes(word.as_mut_ptr() as u64, s + off as i64 as u64, 8);
            names::append_token(list, g!(-32344), rd64(word.as_ptr() as u64));
            off -= 8;
        }
        names::append_token(list, g!(-32344), len as i64 as u64)
    }
}

/// 0x370cc: turns on kernel symbol table lookup when it is off and the node's page (its +208 pointer) names a block with the magic "XFER"
/// and a non-zero pointer at +48: prints one text and sets bit 13 of the status word. Otherwise prints the other text.
#[inline(never)]
#[unsafe(export_name = "rb_fn_370cc")]
#[unsafe(link_section = ".text.fn_370cc")]
pub unsafe extern "C" fn enable_symbol_lookup() -> u64 {
    unsafe {
        let blk = || rd64(((names::node_number_5ac1c() << 32).wrapping_add(NODE_UNCACHED) | 0x2000) + 208);
        if names::get_f0() & 0x2000 == 0 {
            if blk() != 0 && rd32(blk()) == 0x5846_4552 && rd64(blk() + 48) != 0 {
                names::console_printf(rd64(g!(-31192) + 20504));
                return names::set_f0(names::get_f0() | 0x2000);
            }
        }
        names::console_printf(rd64(g!(-31192) + 20512))
    }
}

/// Plain loads of the PROM's klconfig data (ordinary memory, no device), in SGI's order: the compiler may place them freely.
#[inline(always)]
unsafe fn m8(a: u64) -> u8 { unsafe { *(a as *const u8) } }
#[inline(always)]
unsafe fn m16(a: u64) -> u16 { cell16(unsafe { *(a as *const u16) }) }
#[inline(always)]
unsafe fn m32(a: u64) -> u32 { cell32(unsafe { *(a as *const u32) }) }
#[inline(always)]
unsafe fn m64(a: u64) -> u64 { cell64(unsafe { *(a as *const u64) }) }

const LOW40: u64 = 0xff_ffff_ffff;



/// Sign-extended 32-bit load, as `lw` leaves it in a register (a volatile load Rust sign-extends takes an extra `sll`).
#[inline(always)]
unsafe fn lw_sx(addr: u64) -> u64 {
    let r: u64;
    unsafe { asm!("# leasm: swap", "lw {r}, 0({a})", r = out(reg) r, a = in(reg) addr, options(readonly, nostack, preserves_flags)) };
    r
}

/// `x` with only its low 40 bits: two shifts as SGI's code has.
#[inline(always)]
fn low40(x: u64) -> u64 {
    let r: u64;
    unsafe { asm!("dsll {r}, {x}, 24", "dsrl {r}, {r}, 24", r = out(reg) r, x = in(reg) x, options(pure, nomem, nostack)) };
    r
}

/// The klconfig table of `n`'s node: bits 39:0 of the doubleword at +72 of the page at 0x2000 in its window.
#[inline(always)]
unsafe fn config_table(n: u64) -> u64 {
    unsafe { low40(m64(((NODE_UNCACHED.wrapping_add(n << 32)) | 0x2000) + 72)) }
}

/// The board list word at +20 of the table `tbl` as `n`'s window shows it.
#[inline(always)]
unsafe fn list_word(tbl: u64, n: u64) -> u64 {
    unsafe { lw_sx((NODE_UNCACHED.wrapping_add(n << 32) | tbl) + 20) }
}

/// The first board record of `nasid`'s board list, or 0.
#[inline(always)]
unsafe fn node_board_list(nasid: u64) -> u64 {
    unsafe {
        let w = list_word(config_table(nasid), nasid);
        if w == 0 { 0 } else { NODE_UNCACHED | low40(w.wrapping_add(nasid << 32)) }
    }
}

/// 0x3acd8: `(nasid, kind, nic)`: the board record of type `kind` in the node's board list: the first of that type when `nic` is -1 (0x45884), else the
/// one 0x3ac70 finds for that id, if its type matches. Nasid -1 is this node, asked of 0x5ac1c at each step. 0 when there is none.
#[inline(never)]
#[unsafe(export_name = "rb_fn_3acd8")]
#[unsafe(link_section = ".text.ovf.fn_3acd8")]
pub unsafe extern "C" fn find_node_board(nasid: u64, kind: u64, nic: u64) -> u64 {
    unsafe {
        let head = if nasid != u64::MAX {
            node_board_list(nasid)
        } else {
            let tbl = config_table(names::node_number_5ac1c());
            if list_word(tbl, names::node_number_5ac1c()) == 0 {
                0
            } else {
                let tbl = config_table(names::node_number_5ac1c());
                let w = list_word(tbl, names::node_number_5ac1c());
                NODE_UNCACHED | low40(w.wrapping_add(names::node_number_5ac1c() << 32))
            }
        };
        if nic == u64::MAX {
            return names::find_in_list(head, kind);
        }
        let b = names::find_board_by_id(head, nic);
        if b != 0 && m8(b + 5) as u64 == kind { b } else { 0 }
    }
}

/// 0x3ae4c: `(blk, nic, board, entry, part, odd)`: walks the table's hubs (kind 1, bit 31 of the flag word clear) in partition `part` (any when -1);
/// 0x3ba14 looks up each one's router board for `nic` and gives 0 for the first whose board has bit 2 of byte +9 set exactly when `odd` is not zero. -1 when none.
#[inline(never)]
#[unsafe(export_name = "rb_fn_3ae4c")]
#[unsafe(link_section = ".text.fn_3ae4c")]
pub unsafe extern "C" fn find_partition_router_entry(blk: u64, nic: u64, board: *mut u64, entry: *mut u64, part: u64, odd: u64) -> i64 {
    unsafe {
        let mut e = blk;
        let mut i = 0i32;
        let mut count = m32(blk + 8) as i32;
        while i < count {
            if m8(e + 32) == 1 && (part == m8(e + 40) as u64 || part == u64::MAX) && m32(e + 36) & 0x8000_0000 == 0 {
                if names::find_node_router_entry(m16(e + 34) as i16 as i64 as u64, nic as u64, board as u64, entry as u64) == 0 {
                    let b = *board;
                    if b != 0 && (m8(b + 9) & 4 != 0) == (odd != 0) {
                        return 0;
                    }
                }
                count = m32(blk + 8) as i32;
            }
            i += 1;
            e += 512;
        }
        -1
    }
}

/// 0x3af84: `(nasid, nic, board, entry)`: the node's board of type 17 (the first when `nic` is -1, else the one 0x3ac70 finds for that id) and its first
/// entry of type 2, stored through the pointers that are not null. 0, or -1 when either is missing.
#[inline(never)]
#[unsafe(export_name = "rb_fn_3af84")]
#[unsafe(link_section = ".text.fn_3af84")]
pub unsafe extern "C" fn find_node_board_entry(nasid: u64, nic: u64, board: *mut u64, entry: *mut u64) -> i64 {
    unsafe {
        let head = node_board_list(nasid);
        let b = if nic == u64::MAX { names::find_in_list(head, 17) } else { names::find_board_by_id(head, nic) };
        if b == 0 {
            return -1;
        }
        let e = names::next_board_entry(b, 0, 2);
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

/// `x / 20` as SGI's `div`, which the compiler would turn into a multiply of eight instructions.
#[inline(always)]
fn div20(x: i32) -> i32 {
    let q: i32;
    unsafe { asm!("div $0, {x}, {d}", "mflo {q}", x = in(reg) x, d = in(reg) 20, q = out(reg) q, options(nomem, nostack)) };
    q
}

/// 0x3bc70: `(blk, n)`: the module number of the meta router numbered `n`. The count of hub entries (kind 1) in the table is kept at +20532 of the PROM's
/// data (counted on first use); with 64 or fewer, 99 for an odd `n` and 98 for an even one, else 99 less four times (n - 1) / 20 less (n - 1) % 4.
#[inline(never)]
#[unsafe(export_name = "rb_fn_3bc70")]
#[unsafe(link_section = ".text.fn_3bc70")]
pub unsafe extern "C" fn meta_router_module_number(blk: u64, n: u64) -> u64 {
    unsafe {
        let mut hubs = m32(g!(-31192) + 20532) as i32;
        if hubs == 0 {
            let total = m32(blk + 8) as i32 as i64;
            for i in 0..total {
                if m8(blk + (i as u64) * 512 + 32) == 1 {
                    hubs = hubs.wrapping_add(1);
                    wr32(g!(-31192) + 20532, hubs as u32);
                }
            }
        }
        if hubs < 65 {
            return if n & 1 != 0 { 99 } else { 98 };
        }
        let x = (n as i32).wrapping_sub(1);
        99i32.wrapping_sub(div20(x).wrapping_shl(2).wrapping_add(x % 4)) as i64 as u64
    }
}

/// 0x3c074: `(blk, nasid, router, kind)`: a board record of type `kind` for the router: its id at +24, flags, and (unless the router has bit 0 of its
/// halfword +6) its partition and, when 0x3c248 agrees, its type at +14 in place of the module (0x3be60); then a router component (0x3bd20, none for kind 50)
/// and the append to the node's list. 0 when no record can be made.
#[inline(never)]
#[unsafe(export_name = "rb_fn_3c074")]
#[unsafe(link_section = ".text.fn_3c074")]
pub unsafe extern "C" fn new_router_board(blk: u64, nasid: u64, router: u64, kind: u64) -> u64 {
    unsafe {
        let rec = names::new_board_record(nasid);
        if rec == 0 {
            return 0;
        }
        wr8(rec + 5, kind as u8);
        wr64(rec + 24, m64(router + 8));
        wr8(rec + 10, m8(router + 130) | 0x10);
        let mut named = false;
        if m16(router + 6) & 1 == 0 {
            wr8(rec + 16, m8(router + 129));
            if names::neighbour_hubs_all_flagged(blk, router, 0) == 0 {
                wr16(rec + 14, m8(router + 5) as u16);
                named = true;
            }
        }
        if !named {
            names::set_meta_router_module(blk, router, rec);
        }
        if kind != 50 {
            names::build_router_component(router, rec, 0, 0);
        }
        names::append_to_list(nasid, rec)
    }
}

/// 0x3c174: `(blk, idx, port, cursor)`: the next hub behind port `port` of entry `idx`: the neighbour itself when it is a hub (once: `*cursor` goes to -2),
/// else, for a router without bit 0 of its halfword +38, the first hub on its ports after port `*cursor` (-1: from the first), which `*cursor` then
/// names. -1 when there is none.
#[inline(never)]
#[unsafe(export_name = "rb_fn_3c174")]
#[unsafe(link_section = ".text.ovf.fn_3c174")]
pub unsafe extern "C" fn next_hub_behind_port(blk: u64, idx: u64, port: u64, cursor: *mut u32) -> i64 {
    unsafe {
        let nb = m16(blk + (idx << 9) + (port << 4) + 48) as i16 as i64;
        if nb == -1 {
            return -1;
        }
        let n = blk.wrapping_add((nb as u64) << 9);
        if m8(n + 32) == 1 {
            if m32(cursor as u64) as i32 == -2 {
                return -1;
            }
            wr32(cursor as u64, -2i32 as u32);
            return nb;
        }
        if m16(n + 38) & 1 != 0 {
            return -1;
        }
        let cur = lw_sx(cursor as u64) as i64;
        let p = if cur == -1 { 1 } else if cur < 6 { cur + 1 } else { return -1 };
        let end = n + 112;
        let mut a = n.wrapping_add((p << 4) as u64);
        loop {
            let m = m16(a + 48) as i16 as i64;
            if m != -1 && m8(blk.wrapping_add((m as u64) << 9) + 32) == 1 {
                wr32(cursor as u64, (a.wrapping_sub(n) >> 4) as u32);
                return m;
            }
            a += 16;
            if a == end {
                return -1;
            }
        }
    }
}

/// 0x3d04c: `(blk, idx)`: the partition byte (+40) of the first hub (kind 1, bit 16 of its flag word clear) on the six ports of entry `idx`; -1 when none.
#[inline(never)]
#[unsafe(export_name = "rb_fn_3d04c")]
#[unsafe(link_section = ".text.fn_3d04c")]
pub unsafe extern "C" fn router_hub_partition(blk: u64, idx: u64) -> i64 {
    unsafe {
        let e = blk + (idx << 9);
        let end = e + 96;
        let mut p = e;
        loop {
            let nb = m16(p + 64) as i16 as i64;
            p += 16;
            if nb != -1 {
                let n = blk.wrapping_add((nb as u64) << 9);
                if m8(n + 32) == 1 && m32(n + 36) & 0x1_0000 == 0 {
                    return m8(n + 40) as i8 as i64;
                }
            }
            if p == end {
                return -1;
            }
        }
    }
}



/// 0x4b1e8: `(blk)`: marks each entry's exclusion byte from its flags (hub byte +40 from bit 28, other byte +161 from bit 2 of
/// the word at +36) and cuts the links of an unmarked non-hub to an excluded hub or router. Gives 0.
#[inline(never)]
#[unsafe(export_name = "rb_fn_4b1e8")]
#[unsafe(link_section = ".text.fn_4b1e8")]
pub unsafe extern "C" fn isolate_excluded_entries(blk: u64) -> u64 {
    unsafe {
        if rd32(blk + 8) as i32 <= 0 {
            return 0;
        }
        let mut e = blk;
        let mut i = 0i64;
        loop {
            if rd8(e + 32) == 1 {
                wr8(e + 40, if rd32(e + 36) & 0x1000_0000 != 0 { 0xff } else { 0 });
                if rd32(0x9000_0000_1000_0090) != 0 {
                    wr16(e + 48, 0xffff);
                }
            } else if rd16(e + 38) & 4 != 0 {
                wr8(e + 161, 0xff);
            } else {
                wr8(e + 161, 0);
                let mut l = e;
                while l != e + 96 {
                    let to = rd16(l + 64) as i16 as i64;
                    if to != -1 {
                        let t = blk + ((to as u64) << 9);
                        let kind = rd8(t + 32);
                        if (kind == 1 && rd32(t + 36) & 0x1000_0000 != 0) || (kind == 2 && rd16(t + 38) & 4 != 0) {
                            wr16(l + 64, 0xffff);
                            wr8(l + 67, rd8(l + 67) | 2);
                        } else {
                            wr8(l + 67, rd8(l + 67) & 0xfd);
                        }
                    }
                    l += 16;
                }
            }
            i += 1;
            e += 512;
            if i >= rd32(blk + 8) as i32 as i64 {
                return 0;
            }
        }
    }
}

/// 0x4c81c: `(blk, other)`: sets each hub's NASID (halfword +34) from the hub of `other` with the same key at +64, else from
/// the hub register 0x600000 read through the route to it. Prints a line and gives -1 when a hub has no route, else 0.
#[inline(never)]
#[unsafe(export_name = "rb_fn_4c81c")]
#[unsafe(link_section = ".text.fn_4c81c")]
pub unsafe extern "C" fn update_hub_nasids(blk: u64, other: u64) -> i64 {
    unsafe {
        // SGI's frame is 80 bytes: the reply word and two spill slots.
        let mut word = MaybeUninit::<[u64; 3]>::uninit();
        if blk == other {
            return 0;
        }
        let mut n = rd32(blk + 8) as i32 as i64;
        if n < 1 {
            return 0;
        }
        let mut result = 0i64;
        let mut i = 0i64;
        let mut e = blk;
        loop {
            if rd8(e + 32) as u64 == k!(1) {
                'next: {
                    let key = rd64(e + 64);
                    if key != 0 {
                        let idx = names::find_record_index(other, key);
                        if idx as u64 != k!(u64::MAX) {
                            let mut o = other;
                            asm!("# {0}", inout(reg) o, options(nomem, nostack, preserves_flags));
                            wr16(e + 34, rd16(o + ((idx as u64) << 9) + 34));
                            break 'next;
                        }
                    }
                    let route = names::route_lookup_cached(blk, 0, i as u64, 0);
                    if route as u64 == k!(u64::MAX) {
                        names::console_printf(k!(FLASH + STR_POOL_A + 27912));
                        result = -1;
                    } else if {
                        let mut w = word.as_mut_ptr() as u64;
                        asm!("# {0}", inout(reg) w, options(nomem, nostack, preserves_flags));
                        names::hub_block_read_local(route as u64, 0, 0x60_0000, w) == 0
                    } {
                        wr16(e + 34, ((rd64(word.as_ptr() as u64) >> 8) & 0x1ff) as u16);
                    }
                }
                i += 1;
                e += 512;
                n = rd32(blk + 8) as i32 as i64;
                if i >= n {
                    return result;
                }
            } else {
                i += 1;
                e += 512;
                if e >= blk + ((n as u64) << 9) {
                    return result;
                }
            }
        }
    }
}

/// 0x4cfa8: `(blk)`: reports each hub with bit 16 of its flags set, and each half group of eight NASIDs that is neither empty nor
/// full, then stops in the monitor (0x5340, code 253) after any report.
#[inline(never)]
#[unsafe(export_name = "rb_fn_4cfa8")]
#[unsafe(link_section = ".text.fn_4cfa8")]
pub unsafe extern "C" fn check_node_groups(blk: u64) {
    unsafe {
        // SGI's frame is 800 bytes: the 16-word set, the node context and spill slots.
        let mut frame = MaybeUninit::<[u64; 88]>::uninit();
        let bits = frame.as_mut_ptr() as *mut u32;
        let ctx = bits as u64 + 64;
        for k in 0..16 {
            wr32(bits.add(k) as u64, 0);
        }
        let mut headless = false;
        let mut n = rd32(blk + 8) as i32 as i64;
        let mut i = 0i64;
        let mut e = blk;
        while i < n {
            if rd8(e + 32) == 1 {
                let nasid = rd16(e + 34) as i16 as i64;
                if rd32(e + 36) & 0x1_0000 != 0 {
                    names::init_node_context(ctx, nasid as u64);
                    let name = names::read_text_byte(ctx);
                    let slot = names::node_slot_id(nasid as u64);
                    names::console_printf(k!(FLASH + STR_POOL_A + 9888), nasid);
                    names::console_printf(k!(FLASH + STR_POOL_A + 9952));
                    if name != 0 {
                        names::console_printf(k!(FLASH + STR_POOL_A + 10032), name, slot & 0xf);
                    }
                    headless = true;
                    n = rd32(blk + 8) as i32 as i64;
                }
                let nasid = rd16(e + 34) as i16 as i32;
                let w = bits.add((nasid >> 4) as u32 as usize);
                *w |= 1 << (nasid & 0xf);
            }
            i += 1;
            e += 512;
        }
        let mut reported = false;
        let mut g = 0i32;
        while g < 16 {
            let w = *bits.add(g as usize);
            let (lo, hi) = (w & 0xff, (w >> 8) & 0xff);
            let lo_bad = lo != 0 && lo != 0xff;
            let hi_bad = hi != 0 && hi != 0xff;
            if lo_bad || hi_bad {
                let first = if lo_bad { g * 16 } else { g * 16 + 8 };
                let last = g * 16 + 7 + if hi_bad { 8 } else { 0 };
                names::console_printf(k!(FLASH + STR_POOL_A + 10072), w as i32 as i64 as u64, (g * 16 + 7) as u64);
                names::console_printf(k!(FLASH + STR_POOL_A + 10128), first as u64, last as u64);
                names::console_printf(k!(FLASH + STR_POOL_A + 10176));
                names::console_printf(k!(FLASH + STR_POOL_A + 10248));
                reported = true;
            }
            g += 1;
        }
        if headless || reported {
            names::fatal_reset_entry(0, 253, k!(FLASH + STR_POOL_A + 10320));
        }
    }
}

/// 0x4ed34: `(blk, i)`: of the entries 0x46e08 lists for entry `i`, those without bit 16 vote their byte +44; gives the one
/// that a majority of them share (0x3d4b4), else -1.
#[inline(never)]
#[unsafe(export_name = "rb_fn_4ed34")]
#[unsafe(link_section = ".text.fn_4ed34")]
pub unsafe extern "C" fn vote_module_number(blk: u64, i: u64) -> i64 {
    unsafe {
        let mut frame = MaybeUninit::<[i32; 22]>::uninit();
        let all = frame.as_mut_ptr() as *mut i32;
        let live = all.add(6);
        let same = all.add(12);
        for k in 0..6 {
            wr32(all.add(k) as u64, u32::MAX);
        }
        names::collect_linked_records(blk, i, all as u64);
        let mut n = 0usize;
        for k in 0..6 {
            let idx = all.add(k).read();
            if idx != -1 && rd32(blk + ((idx as i64 as u64) << 9) + 36) & 0x1_0000 == 0 {
                live.add(n).write(idx);
                n += 1;
            }
        }
        for a in 0..n {
            let want = rd8(blk + ((live.add(a).read() as i64 as u64) << 9) + 44);
            for b in 0..n {
                let got = rd8(blk + ((live.add(b).read() as i64 as u64) << 9) + 44);
                same.add(b).write((got == want) as i32);
            }
            if names::majority_nonzero_words(n as u64, same as u64) != 0 {
                return want as i64;
            }
        }
        -1
    }
}



/// 0x4ee80: `(blk, i)`: of the entries 0x46e08 lists for entry `i`, those without bit 16 vote their byte +40, the partition id;
/// gives the one that a majority of them share (0x3d4b4), else -1.
#[inline(never)]
#[unsafe(export_name = "rb_fn_4ee80")]
#[unsafe(link_section = ".text.fn_4ee80")]
pub unsafe extern "C" fn vote_partition_id(blk: u64, i: u64) -> i64 {
    unsafe {
        let mut frame = MaybeUninit::<[i32; 22]>::uninit();
        let all = frame.as_mut_ptr() as *mut i32;
        let live = all.add(6);
        let same = all.add(12);
        for k in 0..6 {
            wr32(all.add(k) as u64, u32::MAX);
        }
        names::collect_linked_records(blk, i, all as u64);
        let mut n = 0usize;
        for k in 0..6 {
            let idx = all.add(k).read();
            if idx != -1 && rd32(blk + ((idx as i64 as u64) << 9) + 36) & 0x1_0000 == 0 {
                live.add(n).write(idx);
                n += 1;
            }
        }
        for a in 0..n {
            let rec = blk + ((live.add(a).read() as i64 as u64) << 9);
            let want = rd8(rec + 40);
            for b in 0..n {
                let got = rd8(blk + ((live.add(b).read() as i64 as u64) << 9) + 40);
                same.add(b).write((got == want) as i32);
            }
            if names::majority_nonzero_words(n as u64, same as u64) != 0 {
                return rd8(rec + 40) as i8 as i64;
            }
        }
        -1
    }
}

/// 0x559cc: `(nasid, v)`: in the node's memory configuration register (+24 of gp-30808's window) sets bits 33:32 to `v` (ORed over the
/// cleared field), then swaps the four pairs of adjacent 3-bit fields at bits 2:0 and 5:3 up to 20:18 and 23:21.
#[inline(never)]
#[unsafe(export_name = "rb_fn_559cc")]
#[unsafe(link_section = ".text.fn_559cc")]
pub unsafe extern "C" fn swap_bank_size_fields(nasid: u64, v: u64) {
    unsafe {
        let reg = g!(-30808) + (nasid << 32) + 24;
        let mut w = (rd64(reg) & g!(-29776)) | (v << 32);
        let mut lo = 0u32;
        while lo < 24 {
            let hi = lo + 3;
            let (a, b) = ((w >> lo) & 7, (w >> hi) & 7);
            w = (w & !((7u64 << lo) | (7u64 << hi))) | (a << hi) | (b << lo);
            lo += 6;
        }
        wr64(reg, w);
    }
}

/// 0x55f48: `(s)`: the memory bank disable word for the digits '0' to '7' in `s`: bit i+1 for each digit i found, and bit 0 when
/// any is.
#[inline(never)]
#[unsafe(export_name = "rb_fn_55f48")]
#[unsafe(link_section = ".text.fn_55f48")]
pub unsafe extern "C" fn disabled_banks_word(s: u64) -> u64 {
    unsafe {
        let mut word = 0u64;
        for i in 0..8u64 {
            if names::find_char(s, 48 + i) != 0 {
                word |= 1 << (i + 1);
                word |= 1;
            }
        }
        word
    }
}

/// 0x56e5c: `(kind)`: the link power-fail workaround. The first vector register's low nibble picks the fix: 0 adjusts the network
/// diagnostic parameters, 1 the 0x7000 field of register 48 on the local and peer devices (`kind` 8 sets it); a failed read prints.
#[inline(never)]
#[unsafe(export_name = "rb_fn_56e5c")]
#[unsafe(link_section = ".text.fn_56e5c")]
pub unsafe extern "C" fn llp_pfail_workaround(kind: u64) {
    unsafe {
        // SGI's frame is 48 bytes: three word slots below the saved registers.
        let mut frame = MaybeUninit::<[u64; 3]>::uninit();
        let first = frame.as_mut_ptr() as *mut u64;
        let word = first.add(1);
        let peer = first.add(2);
        names::spin_delay(100);
        if names::hub_block_read_local(0, 0, 0, first as u64) < 0 {
            names::console_printf(g!(-31024) + 3344);
            return;
        }
        let v = rd64(first as u64) & 0xf;
        if v == 0 {
            if rd32(g!(-30880)) != 0 {
                let reg = g!(-30328);
                let mut w = rd64(reg);
                w = if kind == 8 { w | 0x1000 } else { w & !0x1000 };
                wr64(word as u64, w);
                wr64(reg, w);
                wr64(g!(-29816), 2);
                names::spin_delay(100);
            }
        } else if v == 1 {
            let r = names::hub_block_read_local(6, 0, 0, peer as u64);
            let mut p = rd64(peer as u64);
            if r < 0 {
                p = 0;
            }
            wr64(peer as u64, p);
            if p & 0xf == 1 {
                names::hub_block_read_local(6, 0, 48, word as u64);
                let w = rd64(word as u64);
                let w = if kind == 8 { w | 0x7000 } else { w & 0x8fff };
                wr64(word as u64, w);
                names::hub_block_write_local(6, 0, 48, w);
                names::hub_block_read_local(6, 0, 48, word as u64);
            }
            names::hub_block_read_local(0, 0, 48, word as u64);
            let w = rd64(word as u64);
            let w = if kind == 8 { w | 0x7000 } else { w & 0x8fff };
            wr64(word as u64, w);
            names::hub_block_write_local(0, 0, 48, w);
            names::hub_block_read_local(0, 0, 48, word as u64);
            names::spin_delay(100);
            if rd64(peer as u64) & 0xf == 1 {
                names::hub_block_write_local(6, 0, 8, 14);
            }
            names::hub_block_write_local(0, 0, 8, 14);
        }
        names::spin_delay(100);
        let _ = rd64(g!(-30336));
    }
}

/// 0x573dc: `(v)`: sets bit 49 of the flags register (FP register 0) from bit 0 of `v` and bit 48 from bit 1: the two discovery
/// options 0x25d84 passes to the neighbour discovery.
#[inline(never)]
#[unsafe(export_name = "rb_fn_573dc")]
#[unsafe(link_section = ".text.fn_573dc")]
pub unsafe extern "C" fn set_discovery_flags(v: u64) {
    unsafe {
        let f = names::get_f0();
        names::set_f0(if v & 1 != 0 { f | 1 << 49 } else { f & g!(-29456) });
        let f = names::get_f0();
        names::set_f0(if v & 2 != 0 { f | 1 << 48 } else { f & g!(-29448) });
    }
}

/// 0x58ac4: `(code)`: the text for a diagnostic result code from the 143-entry table of 16-byte entries (code byte, text pointer at
/// +8) at gp-30984 + 0x62c80, or the "unknown" text when no entry has that code.
#[inline(never)]
#[unsafe(export_name = "rb_fn_58ac4")]
#[unsafe(link_section = ".text.fn_58ac4")]
pub unsafe extern "C" fn error_code_text(code: u64) -> u64 {
    unsafe {
        let mut e = g!(-30984) + 0x62c80;
        let end = e + 143 * 16;
        while e != end {
            if rd8(e) as u64 == code {
                return rd64(e + 8);
            }
            e += 16;
        }
        g!(-31000) + 27872
    }
}

/// 0x5aa9c: reads three local Hub words. Gives 0 when bit 0 of the word at +0xa8 of the PROM's node
/// words is set or the word at +0x90 is non-zero, else whether the low byte of a memory-directory
/// register is below 3. No caller or pointer to it is in the image.
#[inline(never)]
#[unsafe(export_name = "rb_fn_5aa9c")]
#[unsafe(link_section = ".text.fn_5aa9c")]
pub unsafe extern "C" fn unknown_5aa9c() -> u64 {
    unsafe {
        if rd32(0x9000_0000_1000_00a8) & 1 != 0 || rd32(0x9000_0000_1000_0090) != 0 {
            return 0;
        }
        ((rd64(0x9200_0000_0122_0048) & 0xff) < 3) as u64
    }
}
