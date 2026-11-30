//! console subsystem. Offsets of every function: subsystems.tsv.

#![allow(clippy::missing_safety_doc, dead_code, unused_assignments, unused_unsafe)]

use crate::names;
use core::arch::{asm, naked_asm};
use core::ffi::VaList;
use core::mem::MaybeUninit;
use crate::hw::{rd16, rd32, rd64, rd8, wr32, wr64, wr8};

macro_rules! console_putc { () => { gp_ld!(-32520) }; } // address of the console putc, flash 0x32740

/// A constant loaded where it is used, so the compiler holds no callee-saved register for it across a call.
macro_rules! k {
    ($v:expr) => {{
        let r: u64;
        unsafe { asm!("dli {r}, {v}", r = out(reg) r, v = const (($v) as u64 as i64), options(nostack, preserves_flags)) };
        r
    }};
}

/// Reserve `$n` doublewords of frame so a callee's stack slots land where they do under SGI's code.
macro_rules! pad_frame {
    ($n:expr) => {
        let mut pad = MaybeUninit::<[u64; $n]>::uninit();
        unsafe { asm!("/* {0} */", in(reg) pad.as_mut_ptr(), options(nostack)) };
    };
}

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

/// A formatted-output sink: the character, then the caller's cookie.
type Putc = unsafe extern "C" fn(u64, u64);

const TEXT_B: u64 = 0xc000_0000_1fc5_dfe8;

#[inline(always)]
fn sx32(v: u32) -> u64 {
    v as i32 as i64 as u64
}

/// The text `n` past the first string pool.
#[inline(always)]
unsafe fn s1(n: u64) -> u64 {
    g!(-32744) + n
}

const S_CONSOLES: i64 = -30984; // flash 0x74cc8: console descriptors, stride 72 from +24

const S_PRINTF_DEV: i64 = -30976; // flash 0x32740: output descriptor console_printf prints through

const S_IIO_SCRATCH0: i64 = -30920; // LOCAL + 0x400150

/// A byte read through the aligned word that holds it, which is how SGI's string code reads.
#[inline(always)]
unsafe fn byte_via_word(p: u64) -> u8 {
    let w = unsafe { rd32(p & !3) } as i32;
    ((w << ((p & 3) * 8)) >> 24) as u8
}

const GOT_PRINTF_DEV: i32 = -30976; // flash 0x32740, the output descriptor printf prints through

const GOT_IIO_SCRATCH0: i32 = -30920; // 0x9200000001400150

/// Bits of the hub's IIO scratch register that the PROM keeps per CPU (inferred from their use; the
/// chips pages do not name the register's fields).
const SCR_CPU_B_OFF: u64 = 0x80_0000;

const SCR_CPU_A_OFF: u64 = 0x40_0000;

const B2: u64 = 0xC000_0000_1FC6_5FE8;



/// 0x6124: `(addr, level)`: folds an address in the boot PROM's window (0xbfc00000-0xbfcfffff, sign-extended) to the mapped alias, asks 0x169d4 about it
/// and prints one of three texts through 0x581b4 by whether it gave 0 and whether its out word is 0; gives what 0x581b4 gives.
#[inline(never)]
#[unsafe(export_name = "rb_fn_06124")]
#[unsafe(link_section = ".text.fn_06124")]
pub unsafe extern "C" fn report_address(addr: u64, level: u64) -> u64 {
    unsafe {
        let mut a = addr;
        if (0xffff_ffff_bfc0_0000..0xffff_ffff_bfd0_0000).contains(&addr) {
            a = (addr & 0x1fff_ffff) | 0xc000_0000_0000_0000;
        }
        let mut out = MaybeUninit::<u64>::uninit();
        let v = names::lookup_symbol_distance(a, out.as_mut_ptr() as u64);
        let w = core::ptr::read_volatile(out.as_ptr());
        if v == 0 {
            names::format_string(level, TEXT_B + 13072, a, w)
        } else if w == 0 {
            names::format_string(level, TEXT_B + 13064, v, w)
        } else {
            names::format_string(level, TEXT_B + 13048, v, w)
        }
    }
}

/// 0x64a8: `(dev, s)`: sends the bytes of `s` (a default text when 0) to 0x19fd8; -1 when that fails. Entry 0x6568 `(s)` asks 0x4010 for the device first.
#[unsafe(export_name = "rb_fn_064a8")]
#[unsafe(link_section = ".text.fn_064a8")]
#[unsafe(naked)]
pub unsafe extern "C" fn put_string() {
    naked_asm!(
        ".set push",
        ".set noreorder",
        ".set noat",
        "1:",
        "daddiu $29, $29, -32",
        "sd $17, 8($29)",
        "lui $24, 0x1fc6",
        "or $17, $4, $0",
        "sd $16, 0($29)",
        "or $16, $5, $0",
        "daddiu $24, $24, -8216",
        "sd $18, 16($29)",
        "addiu $18, $0, -4",
        "bne $5, $0, 2f",
        "sd $31, 24($29)",
        "lui $16, 0xc000",
        "daddiu $16, $16, 0",
        "dsll32 $16, $16, 0x0",
        "dadd $16, $16, $24",
        "daddiu $16, $16, 31672",
        "2:",
        "andi $6, $16, 0x3",
        "and $5, $18, $16",
        "lw $5, 0($5)",
        "dsll $6, $6, 0x3",
        "sll $6, $6, 0x0",
        "sllv $5, $5, $6",
        "sra $5, $5, 0x18",
        "andi $5, $5, 0xff",
        "beq $5, $0, 4f",
        "or $2, $0, $0",
        "3:",
        "jal fn_19fd8",
        "or $4, $17, $0",
        "bltz $2, 5f",
        "daddiu $16, $16, 1",
        "andi $6, $16, 0x3",
        "and $5, $18, $16",
        "lw $5, 0($5)",
        "dsll $6, $6, 0x3",
        "sll $6, $6, 0x0",
        "sllv $5, $5, $6",
        "sra $5, $5, 0x18",
        "andi $5, $5, 0xff",
        "bne $5, $0, 3b",
        "or $2, $0, $0",
        "4:",
        "ld $31, 24($29)",
        "ld $18, 16($29)",
        "ld $16, 0($29)",
        "ld $17, 8($29)",
        "jr $31",
        "daddiu $29, $29, 32",
        "5:",
        "beq $0, $0, 4b",
        "addiu $2, $0, -1",
        ".global rb_fn_064a8_at_c0",
        "rb_fn_064a8_at_c0:",
        "daddiu $29, $29, -16",
        "sd $30, 8($29)",
        "sd $31, 0($29)",
        "jal fn_04010",
        "or $30, $4, $0",
        "or $4, $2, $0",
        "jal 1b",
        "or $5, $30, $0",
        "ld $31, 0($29)",
        "ld $30, 8($29)",
        "jr $31",
        "daddiu $29, $29, 16",
        ".set pop",
    )
}

/// 0x14bdc: prints the PROM's banner line with the text at the start of the PROM's data table.
#[inline(never)]
#[unsafe(export_name = "rb_fn_14bdc")]
#[unsafe(link_section = ".text.fn_14bdc")]
pub unsafe extern "C" fn print_banner() -> u64 {
    unsafe { names::console_printf(B2 + 17464, rd64(0xC000_0000_1FC7_4CC8)) }
}

/// 0x18e18: `(s, set)`: with `set` writes the number in `s` (0x32cbc) as the byte through 0x18dcc; without, prints the partition id (0x4f0d0).
#[inline(never)]
#[unsafe(export_name = "rb_fn_18e18")]
#[unsafe(link_section = ".text.ovf.fn_18e18")]
pub unsafe extern "C" fn err_line(s: u64, set: u64) -> u64 {
    unsafe {
        if set != 0 {
            let v = names::pop_word(s);
            let me = names::get_f5();
            return names::write_device_byte(me, sx32(v as u32)) as u64;
        }
        let me = names::get_f5();
        let id = names::read_eeprom_byte_after_check(me);
        names::console_printf(s1(16448), id)
    }
}

/// Prints `fmt` with the error text 0x3ab30 gives for `code`. Its own piece: the callers share one copy to stay in free flash.
#[inline(never)]
#[unsafe(export_name = "rb_fn_18e18_err")]
#[unsafe(link_section = ".text.ovf.fn_18e18.err")]
pub(crate) unsafe extern "C" fn err_line_piece(fmt: u64, code: u64) -> u64 {
    unsafe {
        let e = names::dispatch_error_text(code);
        names::console_printf(fmt, e)
    }
}

/// 0x1ff40: `(x)`: prints `x` through 0x57844 with a fixed format string.
#[unsafe(naked)]
#[unsafe(export_name = "rb_fn_1ff40")]
#[unsafe(link_section = ".text.fn_1ff40")]
pub unsafe extern "C" fn print_value() {
    naked_asm!(
        ".set push",
        ".set noreorder",
        ".set noat",
        "or $5,$4,$0",
        "ld $4,-32624($28)",
        "daddiu $29,$29,-16",
        "sd $31,0($29)",
        "jal fn_57844",
        "daddiu $4,$4,30408",
        "ld $31,0($29)",
        "jr $31",
        "daddiu $29,$29,16",
        ".set pop",
    )
}

/// 0x26268: `()`: prints the PROM's text at gp-32552+12216, 0x58b30 of the text at gp-32536+240 and 0x32740 of 10 when 0x37e30 is not 0 (and gives that); else prints
/// the text at +12240.
#[inline(never)]
#[unsafe(export_name = "rb_fn_26268")]
#[unsafe(link_section = ".text.fn_26268")]
pub unsafe extern "C" fn report_status_a() -> u64 {
    unsafe {
        if names::call_with_display() == 0 {
            return names::console_printf(g!(-32552) + 12240);
        }
        names::console_printf(g!(-32552) + 12216);
        names::set_fp3_if_nonzero(g!(-32536) + 240);
        names::console_write(10)
    }
}

/// 0x262bc: `()`: as 0x26268 for 0x5aa30, with the texts at gp-32552+12160 and +12184 and gp-32536+96.
#[inline(never)]
#[unsafe(export_name = "rb_fn_262bc")]
#[unsafe(link_section = ".text.fn_262bc")]
pub unsafe extern "C" fn report_status_b() -> u64 {
    unsafe {
        if names::return_zero_a(0) == 0 {
            return names::console_printf(g!(-32552) + 12184);
        }
        names::console_printf(g!(-32552) + 12160);
        names::set_fp3_if_nonzero(g!(-32536) + 96);
        names::console_write(10)
    }
}

/// 0x26bf0: formatted output of `fmt` with argument array `va` to the console.
#[inline(never)]
#[unsafe(export_name = "rb_fn_26bf0")]
#[unsafe(link_section = ".text.fn_26bf0")]
pub unsafe extern "C" fn vprintf(fmt: *const u8, va: u64) -> u64 {
    unsafe {
        crate::libc::doprnt(core::mem::transmute::<u64, Putc>(console_putc!()), 0, fmt, va);
        0
    }
}

/// Calls the character output entry (offset 32) of the console descriptor the FP register file
/// holds, with the caller's argument.
#[unsafe(export_name = "fn_32740")]
#[unsafe(link_section = ".text.fn_32740")]
#[inline(never)]
pub unsafe extern "C" fn console_write(a0: u64) -> u64 {
    unsafe {
        let ops = names::get_f3();
        let entry: unsafe extern "C" fn(u64) -> u64 = core::mem::transmute(rd64(ops + 32));
        entry(a0)
    }
}

#[inline(never)]
#[unsafe(export_name = "rb_fn_37e30")]
#[unsafe(link_section = ".text.fn_37e30")]
pub unsafe extern "C" fn call_with_display() -> u64 {
    unsafe { names::ver_readable(names::get_f5()) }
}

/// 0x4add4: the ForceConsole check and the console change: "New console on module %d", "Setting ConsolePath variable and resetting". SGI's instructions:
/// the rebuild assembles to SGI's bytes.
#[unsafe(naked)]
#[unsafe(export_name = "rb_fn_4add4")]
#[unsafe(link_section = ".text.fn_4add4")]
pub unsafe extern "C" fn set_console(blk: u64) {
    naked_asm!(
        ".set push",
        ".set noreorder",
        ".set noat",
        "daddiu $29,$29,-96",
        "sd $31,56($29)",
        "sd $16,64($29)",
        "sd $19,72($29)",
        "lw $8,8($4)",
        "sd $20,40($29)",
        "lui $1,0xc000",
        "or $20,$4,$0",
        "sd $18,48($29)",
        "or $18,$0,$0",
        "blez $8,L4add4_4af58",
        "sd $17,80($29)",
        "addiu $19,$0,1",
        "daddiu $1,$1,0",
        "lui $2,0x1fc6",
        "daddiu $2,$2,-8216",
        "dsll32 $1,$1,0x0",
        "dadd $1,$1,$2",
        "or $16,$4,$0",
        "daddiu $6,$1,8880",
        "sd $6,16($29)",
        "daddiu $17,$4,32",
        "daddiu $4,$1,4872",
        "sd $4,24($29)",
        "daddiu $3,$1,28248",
        "sd $3,32($29)",
        "lui $5,0x1",
        "daddiu $2,$1,28176",
        "sd $2,8($29)",
        "daddiu $1,$1,28144",
        "beq $0,$0,L4add4_4ae6c",
        "sd $1,0($29)",
        "L4add4_4ae54:",
        "lw $8,8($20)",
        "L4add4_4ae58:",
        "addiu $18,$18,1",
        "slt $2,$18,$8",
        "daddiu $17,$17,512",
        "beq $2,$0,L4add4_4af58",
        "daddiu $16,$16,512",
        "L4add4_4ae6c:",
        "lbu $3,32($16)",
        "bne $19,$3,L4add4_4ae58",
        "sll $0,$0,0x0",
        "lw $9,36($16)",
        "and $4,$5,$9",
        "lui $6,0x8000",
        "bne $4,$0,L4add4_4ae58",
        "and $6,$6,$9",
        "bne $6,$0,L4add4_4ae58",
        "sll $0,$0,0x0",
        "lbu $10,40($20)",
        "blez $10,L4add4_4ae58",
        "sll $0,$0,0x0",
        "lbu $11,40($16)",
        "blez $11,L4add4_4ae58",
        "sll $0,$0,0x0",
        "bne $10,$11,L4add4_4ae58",
        "lui $7,0x10",
        "and $7,$7,$9",
        "beq $7,$0,L4add4_4ae58",
        "lui $9,0x9000",
        "lui $10,0x1000",
        "ori $10,$10,0x90",
        "dsll32 $9,$9,0x0",
        "or $9,$9,$10",
        "lw $9,0($9)",
        "bne $9,$0,L4add4_4ae58",
        "sll $0,$0,0x0",
        "jal fn_5ac1c",
        "sll $0,$0,0x0",
        "lh $11,34($16)",
        "beq $11,$2,L4add4_4ae54",
        "lui $5,0x1",
        "jal fn_3c740",
        "or $4,$17,$0",
        "blez $2,L4add4_4af50",
        "lui $5,0x1",
        "ld $4,0($29)",
        "jal fn_57844",
        "lbu $5,44($16)",
        "jal fn_57844",
        "ld $4,8($29)",
        "jal fn_57844",
        "ld $4,32($29)",
        "lh $4,34($16)",
        "ld $5,24($29)",
        "ld $6,16($29)",
        "jal fn_55104",
        "or $7,$0,$0",
        "lui $4,0x1e",
        "jal fn_5ad88",
        "ori $4,$4,0x8480",
        "jal fn_4793c",
        "or $4,$20,$0",
        "jal fn_548fc",
        "sll $0,$0,0x0",
        "lui $5,0x1",
        "L4add4_4af50:",
        "beq $0,$0,L4add4_4ae58",
        "lw $8,8($20)",
        "L4add4_4af58:",
        "ld $17,80($29)",
        "ld $20,40($29)",
        "ld $31,56($29)",
        "ld $18,48($29)",
        "ld $19,72($29)",
        "ld $16,64($29)",
        "jr $31",
        "daddiu $29,$29,96",
        ".set pop",
    )
}

/// 0x56610: printf to the console the processor's state selects (the default descriptor, or the
/// second or fourth when the $f0 flags and the IIO scratch bit say so), restoring the old one.
#[unsafe(export_name = "rb_fn_56610")]
#[unsafe(link_section = ".text.ovf.fn_56610")]
#[inline(never)]
pub unsafe extern "C" fn console_printf_locked(fmt: *const u8, args: ...) -> i32 {
    unsafe {
        let saved = names::set_fp3_if_nonzero(0);
        let base = slot!(S_CONSOLES);
        let mut dev = base + 24;
        if names::get_f0() & 0x80 != 0 {
            if names::return_zero_a(0) != 0 {
                dev = base + 96;
            } else if rd64(slot!(S_IIO_SCRATCH0)) & (1 << 32) != 0 {
                dev = base + 240;
            }
        }
        names::set_fp3_if_nonzero(dev);
        names::vprintf(fmt, args);
        names::set_fp3_if_nonzero(saved);
        0
    }
}

/// 0x569cc: printf, but only while fn_03fd0 says diagnostics are on; the argument registers are spilled
/// where the formatter reads them as a va_list.
#[unsafe(export_name = "rb_fn_569cc")]
#[unsafe(link_section = ".text.ovf.fn_569cc")]
#[inline(never)]
pub unsafe extern "C" fn debug_printf(fmt: u64, a1: u64, a2: u64, a3: u64, a4: u64, a5: u64, a6: u64, a7: u64) -> u64 {
    unsafe {
        let mut args = MaybeUninit::<[u64; 8]>::uninit();
        let base = args.as_mut_ptr().cast::<u64>();
        let p = base as u64;
        core::ptr::write_volatile((p + 56) as *mut u64, a7);
        core::ptr::write_volatile((p + 48) as *mut u64, a6);
        core::ptr::write_volatile((p + 40) as *mut u64, a5);
        core::ptr::write_volatile((p + 32) as *mut u64, a4);
        core::ptr::write_volatile((p + 24) as *mut u64, a3);
        core::ptr::write_volatile((p + 16) as *mut u64, a2);
        core::ptr::write_volatile((p + 8) as *mut u64, a1);
        core::ptr::write_volatile(p as *mut u64, fmt);
        if names::diagnostics_enabled() != 0 {
            names::doprnt(got!(GOT_PRINTF_DEV), 0, core::ptr::read_volatile(p as *const u64), base.add(1) as u64);
        }
        0
    }
}

/// 0x57844: printf to the PROM's console output descriptor.
#[unsafe(export_name = "rb_fn_57844")]
#[unsafe(link_section = ".text.ovf.fn_57844")]
#[inline(never)]
#[inline(never)]
pub unsafe extern "C" fn console_printf(fmt: *const u8, args: ...) -> i32 {
    unsafe {
        names::doprnt(slot!(S_PRINTF_DEV), 0, (fmt as u64), core::mem::transmute::<_, u64>(args));
        0
    }
}

/// 0x57894: picks the console from the letters of the console string: 'j', 'e' and 'i' choose the
/// second, fourth and third descriptor; the first letter that succeeds ends the scan.
#[unsafe(export_name = "rb_fn_57894")]
#[unsafe(link_section = ".text.ovf.fn_57894")]
#[inline(never)]
pub unsafe extern "C" fn console_select_by_spec(ctx: u64, spec: u64, a2: u64, a3: u64, a4: u64) {
    unsafe {
        let con = slot!(S_CONSOLES);
        names::set_fp3_if_nonzero(con + 24);
        names::fold_module_id_into_flags(a4);
        let mut p = spec;
        let mut e_result: i64 = 0;
        let mut chosen: u64 = 0;
        loop {
            let c = byte_via_word(p);
            if c == 0 {
                break;
            }
            if c == b'j' {
                if names::cpu_is_master() != 0 && (names::return_zero_a(0) as i64) > 0 {
                    chosen = con + 96;
                }
            } else if c == b'e' {
                if e_result >= 0 {
                    names::set_led(26);
                    e_result = names::call_with_display() as i64;
                    names::set_led(28);
                    if e_result > 0 {
                        chosen = con + 240;
                    }
                }
            } else if c == b'i' && names::cpu_is_master() != 0 && rd64(slot!(S_IIO_SCRATCH0)) & (1 << 34) == 0 {
                names::set_led(83);
                let r = crate::uart::uart_attach(ctx, 2, a2, !0, a3);
                names::set_led(84);
                if r >= 0 {
                    names::set_f4(rd64(ctx));
                    chosen = con + 168;
                }
            }
            p += 1;
            if chosen != 0 {
                names::set_fp3_if_nonzero(chosen);
                break;
            }
        }
        names::set_led(29);
        names::call_hook(ctx);
        names::set_led(30);
    }
}

/// 0x585a8: whether console output is wanted on this CPU. CPU 0 and 2 always; CPU 1 and 3 unless their
/// bit in the IIO scratch register is set; any other number never.
#[inline(never)]
#[unsafe(export_name = "rb_fn_585a8")]
#[unsafe(link_section = ".text.fn_585a8")]
pub unsafe extern "C" fn cpu_is_master() -> u64 {
    let cpu = unsafe { names::cpu_number() };
    if cpu >= 4 {
        return 0;
    }
    if cpu & 1 == 0 {
        return 1;
    }
    let bit = if cpu == 1 { SCR_CPU_B_OFF } else { SCR_CPU_A_OFF };
    (unsafe { rd64(got_m!(GOT_IIO_SCRATCH0)) } & bit == 0) as u64
}

/// 0x169d4: `(addr, out)`: asks 0x185a0 to fill a two-word record whose second word starts as `addr`. Stores the distance of `addr` from that word at `*out`
/// and gives the first word when the distance is at most 8192, else 0; gives 0 and leaves `*out` alone when 0x185a0 gives -1.
#[inline(never)]
#[unsafe(export_name = "rb_fn_169d4")]
#[unsafe(link_section = ".text.fn_169d4")]
pub unsafe extern "C" fn lookup_symbol_distance(addr: u64, out: *mut u64) -> u64 {
    unsafe {
        // Arguments live in the frame so no callee-saved register is spilled, as in SGI's code.
        let mut f = MaybeUninit::<[u64; 4]>::uninit();
        let r = f.as_mut_ptr() as *mut u64;
        core::ptr::write_volatile(r.add(1), addr);
        core::ptr::write_volatile(r.add(2), addr);
        core::ptr::write_volatile(r.add(3), out as u64);
        if names::find_symbol_record(r as u64) == -1 {
            return 0;
        }
        let d = core::ptr::read_volatile(r.add(2)).wrapping_sub(core::ptr::read_volatile(r.add(1)));
        core::ptr::write_volatile(core::ptr::read_volatile(r.add(3)) as *mut u64, d);
        if d < 8193 { core::ptr::read_volatile(r) } else { 0 }
    }
}

/// 0x32d30: `(count, lines)`: counts one printed line in the word at `count`. When the count reaches `lines` prints a --More-- text, waits for a key, and
/// blanks the line. Gives 1 to go on and 0 to stop (q, Q or ^C); return and newline restart the count at `lines - 1`, any other key at 0.
#[inline(never)]
#[unsafe(export_name = "rb_fn_32d30")]
#[unsafe(link_section = ".text.fn_32d30")]
pub unsafe extern "C" fn page_output(count: *mut u32, lines: u64) -> u64 {
    unsafe {
        let n = rd32(count as u64).wrapping_add(1);
        wr32(count as u64, n);
        if n as i32 as i64 as u64 != lines {
            return 1;
        }
        names::console_printf(got!(-32440) + 31688);
        let mut c = names::wait_object_no_deadline();
        while !matches!(c, 13 | 10 | 113 | 81 | 32 | 3) {
            c = names::wait_object_no_deadline();
        }
        names::console_write(13);
        for _ in 0..10 {
            names::console_write(32);
        }
        names::console_write(13);
        match c {
            113 | 81 | 3 => 0,
            13 | 10 => {
                wr32(count as u64, lines.wrapping_sub(1) as u32);
                1
            }
            _ => {
                wr32(count as u64, 0);
                1
            }
        }
    }
}

/// 0x8c5c: `(level, fmt, ...)`: formats the message into the node's log scratch, builds the level's line (`!`, then `+` and two spaces per level) and, for level 5 or with
/// bit 4 set, appends the text of every pending line up to `level` to the log (counted at +0, text from +4, 16,383 bytes at most), noting where it began in the
/// level's slot; unless bit 5 is set it then blanks each noted `!` and clears the slots. Bits 4 and 5 are not part of the level.
#[inline(never)]
#[unsafe(export_name = "rb_fn_08c5c")]
#[unsafe(link_section = ".text.fn_08c5c")]
pub unsafe extern "C" fn log_message_at_level(level: u64, fmt: u64, a2: u64, a3: u64, a4: u64, a5: u64, a6: u64, a7: u64) {
    const LOG: u64 = 0x9600_0000_01bd_0000; // per-node message log in uncached memory
    const LINES: u64 = 16440; // 256-byte line per level
    const SLOTS: u64 = 16392; // 8-byte slot per level, 6 used
    const SCRATCH: u64 = 17976; // formatted message
    unsafe {
        let va = [a2, a3, a4, a5, a6, a7];
        let base = LOG + (names::node_number_5ac1c() << 32);
        names::format_at_cursor(base + SCRATCH, fmt, va.as_ptr() as u64);
        let keep = level & 0x20 != 0;
        let lv = level & !0x30;
        let emit = lv == 5 || level & 0x10 != 0;
        let line = base + LINES + (lv << 8);
        wr8(line, b'!');
        let mut p = line + 1;
        if lv != 0 {
            wr8(p, b'+');
            let n = lv.wrapping_mul(2) as i64;
            if n > 0 {
                for i in 1..=n as u64 {
                    wr8(p + i, b' ');
                }
                p += n as u64;
            }
            p += 1;
        }
        let plen = names::string_length(line);
        let blen = names::string_length(base + SCRATCH);
        let take = if plen + blen < 255 { blen } else { 255 - plen } as i32 as i64 as u64;
        names::copy_string_by_words(p, base + SCRATCH, take);
        wr8(p + take, 0);
        wr64(base + SLOTS + (lv << 3), 0);
        if !emit {
            return;
        }
        if (lv as i64) >= 0 {
            let mut off = 0;
            while off != (lv + 1) << 8 {
                let src = base + LINES + off;
                let len = names::string_length(src) as i32;
                if len != 0 {
                    let cur = rd32(base) as i32;
                    wr64(base + SLOTS + (off >> 5), base + cur as i64 as u64 + 4);
                    let n = if cur + len < 16383 { len } else { 16383 - rd32(base) as i32 };
                    names::move_bytes(base + rd32(base) as i32 as i64 as u64 + 4, src, (n + 1) as i64 as u64);
                    wr32(base, (rd32(base) as i32 + n) as u32);
                    wr8(src, 0);
                }
                off += 256;
            }
        }
        if !keep {
            for i in 0..6 {
                let q = rd64(base + SLOTS + 8 * i);
                if q != 0 {
                    wr8(q, b' ');
                }
                wr64(base + SLOTS + 8 * i, 0);
            }
        }
    }
}



/// 0x479f8: `(table, *widget, *priority, *node)`: the best console candidate among the table's free type 1 records on its module, by the type 0x11 entry's
/// word at +14 (at most 255) and then the type 0x21 entries' priority nibble. Gives -1 with the outputs untouched when none qualifies, else 0.
#[unsafe(export_name = "rb_fn_479f8")]
#[unsafe(link_section = ".text.fn_479f8")]
#[inline(never)]
pub unsafe extern "C" fn find_next_console_node(table: u64, widget: *mut u16, priority: *mut u32, node: *mut u16) -> i64 {
    pad_frame!(6);
    let keep = |x: u64| (x << 24) >> 24;
    unsafe {
        let mut best_widget = 255i64;
        let mut best_prio = 16i64;
        let mut best_node = 0u16;
        let count = rd32(table + 8) as i32;
        for i in 0..count as i64 {
            let rec = table + 512 * i as u64;
            if rd8(rec + 32) != 1 {
                continue;
            }
            let flags = rd32(rec + 36);
            if flags & 0x1000_0000 != 0 || rd8(rec + 40) != rd8(table + 40) || flags & 0x8001_0000 != 0 {
                continue;
            }
            let id = rd16(rec + 34) as i16 as i64 as u64;
            let list_head = || {
                let hub = k!(0x9600_0000_0000_0000) + (id << 32);
                let root = rd32((hub | keep(rd64((hub | 0x2000) + 72))) + 20) as i32 as i64 as u64;
                let at = k!(0x9600_0000_0000_0000) | keep(root.wrapping_add(id << 32));
                if root == 0 { 0 } else { at }
            };
            let first = names::find_in_list(list_head(), 0x21);
            let cpu = if first == 0 { 0 } else { names::find_in_list(list_head(), 0x11) };
            if cpu == 0 {
                if first != 0 {
                    names::console_printf(slot!(-31184) + 20768, id);
                }
                continue;
            }
            let w = rd16(cpu + 14) as i16 as i64;
            if w > best_widget {
                continue;
            }
            if w < best_widget {
                best_prio = 16;
            }
            let mut e = first;
            loop {
                if rd8(e + 5) == 0x21 {
                    let p = (rd8(e + 10) & 0xf) as i64;
                    if p < best_prio {
                        best_prio = p;
                        best_widget = w;
                        best_node = rd16(cpu + 32);
                    }
                }
                let next = rd32(e) as i32 as i64 as u64;
                if next == 0 {
                    break;
                }
                e = k!(0x9600_0000_0000_0000) | keep(next.wrapping_add(((e >> 32) & 0xff) << 32));
            }
        }
        if best_prio == 16 {
            return -1;
        }
        *node = best_node;
        *priority = best_prio as u32;
        *widget = best_widget as u16;
        0
    }
}



// Function codes, one bit per code: COP1 forms of `fd, fs`, COP1 `movz`/`movn`, COP1X indexed loads and COP1X multiply-adds.
const DIS_FP_UNARY: u64 = 0x370060f0f0;
const DIS_FP_MOVZN: u64 = 3 << 18;
const DIS_X_INDEXED: u64 = 3;
const DIS_X_MADD: u64 = 0x707070700000000;

/// 0x16c74: `(addr, opt, cont)`: prints the MIPS instruction at `addr` as `[word<TAB>]name operands<NL>` through the console, naming registers through 0x16aa4 and symbols through 0x16ba0; a branch or jump prints its target
/// and the instruction in its delay slot (with `cont` passed on). Gives the bytes used, 4 or 8, or 4 when the context save fails.
#[inline(never)]
#[unsafe(export_name = "rb_fn_16c74")]
#[unsafe(link_section = ".text.fn_16c74")]
pub unsafe extern "C" fn disassemble_instruction(addr: u64, opt: u64, cont: u64) -> u64 {
    unsafe {
        let mut fr = MaybeUninit::<[u64; 28]>::uninit();
        let p = fr.as_mut_ptr() as u64;
        core::ptr::write_volatile(p as *mut u32, 0);
        let pb = core::hint::black_box(0xC000_0000_1FC5_DFE8u64);
        let fl = (opt != 0) as u64;
        macro_rules! pf { ($f:expr $(, $a:expr)*) => { { names::console_printf(pb + $f $(, $a)*); } }; }
        macro_rules! nm { ($t:expr, $i:expr) => { rd64(0xC000_0000_1FC7_4CC8u64 + $t + (($i) as u64) * 8) }; }
        macro_rules! r { ($n:expr) => { names::note_and_lookup($n, fl, p, p + 192) }; }

        let sym = names::format_symbol_offset(addr, p + 8, 0);
        if sym != 0 {
            pf!(17104, sym, addr);
        } else {
            pf!(17120, addr);
        }
        if names::save_context(p + 88) != 0 {
            pf!(17128);
            return 4;
        }
        let wv = names::load_word(addr);
        let w = wv as u32;
        if cont == 0 {
            names::print_hex_word(wv);
            names::write_console_char(9);
        }
        macro_rules! op { () => { (w >> 26) as u64 }; }
        macro_rules! rs { () => { ((w >> 21) & 31) as u64 }; }
        macro_rules! rt { () => { ((w >> 16) & 31) as u64 }; }
        macro_rules! rd { () => { ((w >> 11) & 31) as u64 }; }
        macro_rules! sa { () => { ((w >> 6) & 31) as u64 }; }
        macro_rules! funct { () => { (w & 63) as u64 }; }
        macro_rules! imm { () => { (w & 0xffff) as u64 }; }
        macro_rules! simm { () => { w as u16 as i16 as i64 as u64 }; }
        // Bit 0: a delay slot follows; bit 1: a branch target; bit 2: ends with `imm(base)`.
        let mut mode = 0u8;
        match op!() {
            0 => {
                let mut generic = true;
                if w == 0 {
                    pf!(17144);
                    generic = false;
                } else if (funct!() == 33 || funct!() == 45 || funct!() == 37) && rt!() == 0 {
                    generic = false;
                    if funct!() == 33 && rd!() == 0 && rs!() == 0 {
                        pf!(17152);
                    } else {
                        let a = r!(rd!());
                        let b = r!(rs!());
                        pf!(17160, a, b);
                    }
                } else if funct!() == 0 && rd!() == 0 && rs!() == 0 && sa!() == 1 {
                    pf!(17176);
                    generic = false;
                }
                if generic {
                    names::console_printf(nm!(0x55cc8, funct!()));
                    match funct!() {
                        0 | 2 | 3 => {
                            let a = r!(rd!());
                            let b = r!(rt!());
                            pf!(17200, a, b, sa!());
                        }
                        56 | 58 | 59 | 60 | 62 | 63 => {
                            let a = r!(rd!());
                            let b = r!(rt!());
                            pf!(17184, a, b, sa!() + (rs!() << 5));
                        }
                        4 | 6 | 7 | 20 | 22 | 23 => {
                            let a = r!(rd!());
                            let b = r!(rt!());
                            let c = r!(rs!());
                            pf!(17216, a, b, c);
                        }
                        1 => {
                            let a = r!(rd!());
                            let b = r!(rs!());
                            let ch = if (w >> 16) & 1 != 0 { 116u64 } else { 102 };
                            pf!(17232, ch, a, b, ((w >> 18) & 7) as u64);
                        }
                        8 => {
                            let a = r!(rs!());
                            pf!(17256, a);
                            mode |= 1;
                        }
                        9 => {
                            let a = r!(rd!());
                            let b = r!(rs!());
                            pf!(17264, a, b);
                            mode |= 1;
                        }
                        12 | 15 => {}
                        13 => {
                            let code = (rs!() << 5) + rt!();
                            let tail = (rd!() << 5) + sa!();
                            if tail == 0 {
                                pf!(17272, code, tail);
                            } else {
                                pf!(17280, code, tail);
                            }
                        }
                        16 | 18 => {
                            let a = r!(rd!());
                            pf!(17256, a);
                        }
                        17 | 19 => {
                            let a = r!(rs!());
                            pf!(17256, a);
                        }
                        24..=31 | 48..=52 | 54 => {
                            let a = r!(rs!());
                            let b = r!(rt!());
                            pf!(17264, a, b);
                        }
                        _ => {
                            let a = r!(rd!());
                            let b = r!(rs!());
                            let c = r!(rt!());
                            pf!(17216, a, b, c);
                        }
                    }
                }
            }
            1 => {
                if matches!(rt!(), 8..=12 | 14) {
                    let a = r!(rs!());
                    pf!(17296, nm!(0x55ec8, rt!()), a, simm!());
                } else {
                    let a = r!(rs!());
                    pf!(17312, nm!(0x55ec8, rt!()), a);
                    mode |= 1;
                    mode |= 2;
                }
            }
            2 | 3 => {
                pf!(17344, nm!(0x55ac8, op!()));
                let tg = (addr.wrapping_add(1) & 0xffff_ffff_f000_0000).wrapping_add(((w & 0x3ff_ffff) << 2) as u64);
                let s = names::format_symbol_offset(tg, p + 8, 1);
                if s != 0 {
                    pf!(13064, s);
                } else {
                    pf!(17352, tg);
                }
                mode |= 1;
            }
            4 if rs!() == 0 && rt!() == 0 => {
                pf!(17320);
                mode |= 1;
                mode |= 2;
            }
            4 | 5 | 20 | 21 => {
                let a = r!(rs!());
                let b = r!(rt!());
                pf!(17328, nm!(0x55ac8, op!()), a, b);
                mode |= 1;
                mode |= 2;
            }
            6 | 7 | 22 | 23 => {
                let a = r!(rs!());
                pf!(17312, nm!(0x55ac8, op!()), a);
                mode |= 1;
                mode |= 2;
            }
            8 | 9 if rs!() == 0 => {
                let a = r!(rt!());
                pf!(17584, a, simm!());
            }
            12..=14 if rs!() == 0 && op!() != 12 => {
                let a = r!(rt!());
                pf!(17584, a, imm!());
            }
            12..=15 => {
                let a = r!(rt!());
                if op!() == 15 && rs!() == 0 {
                    pf!(17296, nm!(0x55ac8, op!()), a, imm!());
                } else {
                    let b = r!(rs!());
                    pf!(17600, nm!(0x55ac8, op!()), a, b, imm!());
                }
            }
            16 => match rs!() {
                0 | 1 | 4 | 5 => {
                    if rs!() & 1 != 0 {
                        pf!(16666);
                    }
                    let a = r!(rt!());
                    let b = names::table_entry_a(rd!());
                    pf!(if rs!() < 2 { 17640 } else { 17624 }, a, b);
                }
                2 | 6 => {
                    let a = r!(rt!());
                    pf!(if rs!() == 2 { 17656 } else { 17672 }, a, rd!());
                }
                8 => {
                    pf!(17616, nm!(0x561c8, rt!()));
                    mode |= 1;
                    mode |= 2;
                }
                16 => pf!(17688, nm!(0x562c8, funct!())),
                24 => pf!(17688, nm!(0x564c8, funct!())),
                _ => pf!(17696, rs!()),
            },
            17 => match rs!() {
                0 | 1 | 4 | 5 => {
                    if rs!() & 1 != 0 {
                        pf!(16666);
                    }
                    let a = r!(rt!());
                    let b = names::table_entry_b(rd!());
                    pf!(if rs!() < 2 { 17752 } else { 17736 }, a, b);
                }
                2 | 6 => {
                    let a = r!(rt!());
                    pf!(if rs!() == 2 { 17768 } else { 17784 }, a, rd!());
                }
                8 => {
                    let cc = ((w >> 18) & 7) as u64;
                    let n = nm!(0x561c8, rt!() & 3);
                    if cc == 0 {
                        pf!(17728, n);
                    } else {
                        pf!(17712, n, cc);
                    }
                    mode |= 1;
                    mode |= 2;
                }
                16..=21 => {
                    let fname = nm!(0x55fc8, funct!());
                    let fmt = nm!(0x569c8, rs!() - 16);
                    if funct!() == 17 {
                        pf!(17800, fname, if (w >> 16) & 1 != 0 { 116u64 } else { 102 }, fmt);
                    } else {
                        pf!(17816, fname, fmt, fmt);
                    }
                    if (DIS_FP_UNARY >> funct!()) & 1 != 0 {
                        let a = names::table_entry_b(sa!());
                        let b = names::table_entry_b(rd!());
                        pf!(17824, a, b);
                    } else if funct!() >= 48 {
                        let cc = ((w >> 8) & 7) as u64;
                        let a = names::table_entry_b(rd!());
                        let b = names::table_entry_b(rt!());
                        if cc == 0 {
                            pf!(17824, a, b);
                        } else {
                            pf!(17832, cc, a, b);
                        }
                    } else if (DIS_FP_MOVZN >> funct!()) & 1 != 0 {
                        let a = names::table_entry_b(sa!());
                        let b = names::table_entry_b(rd!());
                        let c = r!(rt!());
                        pf!(17864, a, b, c);
                    } else if funct!() == 17 {
                        let a = names::table_entry_b(sa!());
                        let b = names::table_entry_b(rd!());
                        pf!(17848, a, b, ((w >> 18) & 7) as u64);
                    } else {
                        let a = names::table_entry_b(sa!());
                        let b = names::table_entry_b(rd!());
                        let c = names::table_entry_b(rt!());
                        pf!(17864, a, b, c);
                    }
                }
                _ => {}
            },
            18 => match rs!() {
                0 | 1 | 4 | 5 => {
                    if rs!() & 1 != 0 {
                        pf!(16666);
                    }
                    let a = r!(rt!());
                    pf!(if rs!() < 2 { 17968 } else { 17944 }, 2u64, a, rd!());
                }
                2 | 6 => {
                    let a = r!(rt!());
                    pf!(if rs!() == 2 { 17992 } else { 18016 }, 2u64, a, rd!());
                }
                8 => {
                    pf!(17928, 2u64, nm!(0x561c8, rt!()));
                    mode |= 1;
                    mode |= 2;
                }
                _ => pf!(18040, 2u64, rs!(), funct!()),
            },
            19 => {
                pf!(17344, nm!(0x567c8, funct!()));
                if funct!() < 59 {
                    if (DIS_X_INDEXED >> funct!()) & 1 != 0 {
                        let a = names::table_entry_b(sa!());
                        let b = r!(rt!());
                        let c = r!(rs!());
                        pf!(17880, a, b, c);
                    } else if funct!() == 8 || funct!() == 9 {
                        let a = names::table_entry_b(rd!());
                        let b = r!(rt!());
                        let c = r!(rs!());
                        pf!(17880, a, b, c);
                    } else if funct!() == 15 {
                        let a = r!(rt!());
                        let b = r!(rs!());
                        pf!(17896, rd!(), a, b);
                    } else if (DIS_X_MADD >> funct!()) & 1 != 0 {
                        let a = names::table_entry_b(sa!());
                        let b = names::table_entry_b(rs!());
                        let c = names::table_entry_b(rd!());
                        let e = names::table_entry_b(rt!());
                        pf!(17912, a, b, c, e);
                    }
                }
            }
            47 => {
                let which = ((w >> 16) & 3) as u64;
                let (s, which) = match (w >> 18) & 7 {
                    0 => (pb + if which & 1 == 0 { 17384 } else { 17408 }, which),
                    1 => (pb + 17440, which),
                    2 => (pb + 17456, which),
                    3 => {
                        let v: u64;
                        asm!("ld {v}, 216($sp)", v = out(reg) v, options(nostack, readonly));
                        (v, which)
                    }
                    4 => (pb + 17472, which),
                    5 if which == 0 => (pb + 17488, 2),
                    5 => (pb + 17496, which),
                    6 => (pb + 17528, which),
                    _ => (pb + 17544, which),
                };
                pf!(17568, nm!(0x55ac8, op!()), s, nm!(0x56d48, which));
                mode |= 4;
            }
            49 | 53 | 57 | 61 => {
                let a = names::table_entry_b(rt!());
                pf!(17312, nm!(0x55ac8, op!()), a);
                mode |= 4;
            }
            50 | 54 | 58 | 62 => {
                pf!(17360, nm!(0x55ac8, op!()), rt!());
                mode |= 4;
            }
            51 => {
                pf!(17376, nm!(0x55ac8, op!()), rt!());
                mode |= 4;
            }
            26 | 27 | 32..=46 | 48 | 52 | 55 | 56 | 60 | 63 => {
                let a = r!(rt!());
                pf!(17312, nm!(0x55ac8, op!()), a);
                mode |= 4;
            }
            _ => {
                let a = r!(rt!());
                let b = r!(rs!());
                pf!(17600, nm!(0x55ac8, op!()), a, b, simm!());
            }
        }
        if mode & 4 != 0 {
            let a = r!(rs!());
            pf!(18064, imm!(), a);
        }
        if mode & 2 != 0 {
            let tg = addr.wrapping_add(simm!() << 2).wrapping_add(4);
            if names::format_symbol_offset(tg, p + 8, 1) != 0 {
                pf!(17352, tg);
            }
        }
        names::write_console_char(10);
        if mode & 1 != 0 {
            names::disassemble_instruction(addr + 4, fl, cont);
            8
        } else {
            4
        }
    }
}

/// 0x57558: `(buf, size, wait, default)`: reads a line of at most `size - 1` characters from the console into `buf`, echoing it. Backspace and delete rub out one character,
/// ^U the line, ^R reprints it, tab pads with blanks to a multiple of 8, a backslash before return continues the line and ^C gives 0 with `buf` emptied; anything else
/// unprintable, or a full line, rings the bell. A `wait` that runs out before the first key, or an empty line with a default whose first byte is non-zero, prints and
/// copies the default (a null `default` is the text at a fixed pool offset) and gives `buf`.
#[inline(never)]
#[unsafe(export_name = "rb_fn_57558")]
#[unsafe(link_section = ".text.fn_57558")]
pub unsafe extern "C" fn read_edited_line(buf: u64, size: u64, wait: u64, default: u64) -> u64 {
    unsafe {
        let default = if default == 0 { got!(-31024) + 11648 } else { default };
        let end = buf.wrapping_add(size).wrapping_sub(1);
        let mut p = buf;
        let mut c = (names::poll_object_until_ready(wait) as i64);
        loop {
            if c < 0 {
                break;
            }
            match c {
                3 => {
                    names::console_write(94);
                    names::console_write(67);
                    names::console_write(10);
                    wr8(buf, 0);
                    return 0;
                }
                8 | 127 => {
                    asm!("/* {0} */", inout(reg) p, options(nomem, nostack, preserves_flags));
                    if buf < p {
                        p -= 1;
                        names::console_write(8);
                        names::console_write(32);
                        names::console_write(8);
                    } else {
                        names::console_write(7);
                    }
                }
                9 => loop {
                    if p >= end {
                        names::console_write(7);
                        break;
                    }
                    wr8(p, b' ');
                    p += 1;
                    names::console_write(32);
                    if (p - buf) & 7 == 0 {
                        break;
                    }
                },
                10 | 13 => {
                    asm!("/* {0} */", inout(reg) p, options(nomem, nostack, preserves_flags));
                    if buf < p && rd8(p - 1) == b'\\' {
                        wr8(p - 1, b'\n');
                        names::console_write(10);
                        c = (names::poll_object_until_ready(0) as i64);
                        continue;
                    }
                    wr8(p, 0);
                    if rd8(buf) != 0 || byte_via_word(default) == 0 {
                        names::console_write(10);
                        return buf;
                    }
                    break;
                }
                18 => {
                    names::console_write(10);
                    let mut q = buf;
                    while q != p {
                        names::console_write(rd8(q) as u64);
                        q += 1;
                    }
                }
                21 => {
                    let n = p.wrapping_sub(buf);
                    for _ in 0..n {
                        names::console_write(8);
                        names::console_write(32);
                        names::console_write(8);
                    }
                    p = buf;
                }
                32..=126 if p < end => {
                    wr8(p, c as u8);
                    p += 1;
                    names::console_write(c as u64);
                }
                _ => {
                    names::console_write(7);
                }
            }
            c = (names::poll_object_until_ready(0) as i64);
        }
        names::console_printf(got!(-31024) + 9488, default);
        names::copy_cstr(buf, default);
        buf
    }
}
