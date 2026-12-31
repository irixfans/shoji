//! boot subsystem. Offsets of every function: subsystems.tsv.

#![allow(dead_code, unsafe_op_in_unsafe_fn, unused_unsafe)]

use crate::names;
use core::arch::{asm, global_asm, naked_asm};
use core::mem::MaybeUninit;
use crate::hw::{rd16, rd32, rd64, rd8, wr16, wr32, wr64, wr8};

macro_rules! gp_slot {
    ($off:literal) => {{
        let v: u64;
        unsafe { core::arch::asm!(concat!("ld {v}, ", $off, "($gp)"), v = out(reg) v, options(pure, readonly, nostack)) };
        v
    }};
}

/// A doubleword of SGI's global-pointer table, which holds the addresses and masks the PROM uses.
macro_rules! g {
    ($slot:expr) => {{
        let v: u64;
        unsafe { asm!("ld {v}, {s}($gp)", v = out(reg) v, s = const $slot, options(readonly, nostack, preserves_flags)) };
        v
    }};
}

/// Whether this processor is the console master (0x585a8).
macro_rules! master {
    () => {
        names::cpu_is_master() != 0
    };
}

/// The master with an option bit set in the Hub's scratch register.
macro_rules! option {
    ($m:expr) => {
        (names::cpu_is_master() != 0 && rd64(g!(-30920)) & ($m) != 0)
    };
}

/// Whether a later step runs: with bit 25 of the control word set, the master and option bit 20; with it clear, the master and option bit 35.
macro_rules! step_on {
    () => {{
        let v = names::get_f0();
        if v & M_S3 != 0 { option!(M_S4) } else { option!(FLAG35) }
    }};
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

/// `ld` from SGI's global-pointer table (the value each slot holds in the 6.156 image is noted).
macro_rules! got_main {
    ($slot:expr) => {{
        let v: u64;
        unsafe {
            asm!("ld {v}, {s}($gp)", v = out(reg) v, s = const $slot, options(readonly, nostack, preserves_flags))
        };
        v
    }};
}

/// A constant loaded where it is used: the compiler would otherwise load it early into a register that
/// the next call to SGI's code clobbers without its knowing.
macro_rules! k_main {
    ($v:expr) => {{
        let r: u64;
        unsafe { asm!("dli {r}, {v}", r = out(reg) r, v = const (($v) as u64 as i64), options(nostack, preserves_flags)) };
        r
    }};
}

/// `x << n` through an instruction the compiler cannot turn into a mask test (it would load the mask into a
/// register that the next call clobbers); `shl32!` is for shifts of 32 or more.
macro_rules! shl {
    ($x:expr, $n:expr) => {{
        let r: u64;
        unsafe { asm!("dsll {r}, {x}, {n}", r = out(reg) r, x = in(reg) ($x) as u64, n = const $n, options(pure, nomem, nostack)) };
        r
    }};
}

macro_rules! shl32 {
    ($x:expr, $n:expr) => {{
        let r: u64;
        unsafe { asm!("dsll32 {r}, {x}, {n}", r = out(reg) r, x = in(reg) ($x) as u64, n = const $n, options(pure, nomem, nostack)) };
        r
    }};
}

/// `x == c` and `x != c` for a small constant, through `xori` so that the compiler does not keep the
/// constant in a register across a call.
macro_rules! eqi {
    ($x:expr, $c:expr) => {{
        let r: u64;
        unsafe { asm!("xori {r}, {x}, {c}", r = out(reg) r, x = in(reg) ($x) as u64, c = const $c, options(pure, nomem, nostack)) };
        r == 0
    }};
}

macro_rules! nei {
    ($x:expr, $c:expr) => {
        !eqi!($x, $c)
    };
}

/// `addiu r, x, 1`: a 32-bit increment, sign-extended.
macro_rules! addiu1 {
    ($x:expr) => {{
        let r: u64;
        unsafe { asm!("addiu {r}, {x}, 1", r = out(reg) r, x = in(reg) ($x) as u64, options(pure, nomem, nostack)) };
        r
    }};
}

/// `x == -1`.
macro_rules! eqm1 {
    ($x:expr) => {{
        let r: u64;
        unsafe { asm!("daddiu {r}, {x}, 1", r = out(reg) r, x = in(reg) ($x) as u64, options(pure, nomem, nostack)) };
        r == 0
    }};
}

/// `1 << n`.
macro_rules! bit {
    ($n:expr) => {{
        let r: u64;
        unsafe { asm!("daddiu {r}, $0, 1", "dsllv {r}, {r}, {n}", r = out(reg) r, n = in(reg) ($n) as u64, options(pure, nomem, nostack)) };
        r
    }};
}

/// `iio |= bits`: the IIO scratch register is read, then written.
macro_rules! iio_or {
    ($bits:expr) => {{
        let a = got_main!(GOT_IIO_SCRATCH);
        wr64(a, rd64(a) | $bits);
    }};
}

/// An address in SGI's string table.
macro_rules! s {
    ($off:expr) => {
        got_main!(GOT_STR_main) + $off
    };
}

/// SGI's frame is the stack pointer's: loads and stores at the width SGI used, and addresses.
macro_rules! fr {
    ($o:expr) => {{
        let a: u64;
        unsafe { asm!("daddiu {a}, $29, {o}", a = out(reg) a, o = const $o, options(nostack)) };
        a
    }};
}

macro_rules! ld64 {
    ($o:expr) => {{
        let v: u64;
        unsafe { asm!("ld {v}, {o}($29)", v = out(reg) v, o = const $o, options(readonly, nostack, preserves_flags)) };
        v
    }};
}

macro_rules! ld32 {
    ($o:expr) => {{
        let v: u64;
        unsafe { asm!("lw {v}, {o}($29)", v = out(reg) v, o = const $o, options(readonly, nostack, preserves_flags)) };
        v
    }};
}

macro_rules! ld16 {
    ($o:expr) => {{
        let v: u64;
        unsafe { asm!("lhu {v}, {o}($29)", v = out(reg) v, o = const $o, options(readonly, nostack, preserves_flags)) };
        v
    }};
}

/// A halfword a callee filled through `wr16`: SGI's order in the cell, so the little-endian build reads it through `rd16`.
macro_rules! ld16_cell {
    ($o:expr) => {{
        #[cfg(target_endian = "little")]
        let v = rd16(fr!($o)) as u64;
        #[cfg(target_endian = "big")]
        let v = ld16!($o);
        v
    }};
}

macro_rules! ld8 {
    ($o:expr) => {{
        let v: u64;
        unsafe { asm!("lbu {v}, {o}($29)", v = out(reg) v, o = const $o, options(readonly, nostack, preserves_flags)) };
        v
    }};
}

macro_rules! st64 {
    ($o:expr, 0) => {
        unsafe { asm!("sd $0, {o}($29)", o = const $o, options(nostack, preserves_flags)) }
    };
    ($o:expr, $v:expr) => {
        unsafe { asm!("sd {v}, {o}($29)", v = in(reg) ($v) as u64, o = const $o, options(nostack, preserves_flags)) }
    };
}

macro_rules! st32 {
    ($o:expr, 0) => {
        unsafe { asm!("sw $0, {o}($29)", o = const $o, options(nostack, preserves_flags)) }
    };
    ($o:expr, $v:expr) => {
        unsafe { asm!("sw {v}, {o}($29)", v = in(reg) ($v) as u64, o = const $o, options(nostack, preserves_flags)) }
    };
}

/// `c!` with the first argument an address in SGI's string table, built in the delay slot.
macro_rules! cs {
    ($f:path, $off:expr) => {{
        let r: u64;
        asm_call!(".set push\n .set noreorder\n ld $25, {g}($gp)\n jal {f}\n daddiu $4, $25, {o}\n .set pop",
            f = sym $f, lateout("$2") r,
            g = const GOT_STR_main, o = const $off, lateout("$4") _, lateout("$5") _, lateout("$6") _, lateout("$7") _,
            lateout("$8") _, lateout("$9") _, lateout("$10") _, lateout("$11") _,
        );
        r
    }};
    ($f:path, $off:expr, $a0:expr) => {{
        let r: u64;
        asm_call!(".set push\n .set noreorder\n ld $25, {g}($gp)\n jal {f}\n daddiu $4, $25, {o}\n .set pop",
            f = sym $f, lateout("$2") r,
            g = const GOT_STR_main, o = const $off, lateout("$4") _, inout("$5") ($a0) as u64 => _, lateout("$6") _,
            lateout("$7") _, lateout("$8") _, lateout("$9") _, lateout("$10") _, lateout("$11") _,
        );
        r
    }};
    ($f:path, $off:expr, $a0:expr, $a1:expr) => {{
        let r: u64;
        asm_call!(".set push\n .set noreorder\n ld $25, {g}($gp)\n jal {f}\n daddiu $4, $25, {o}\n .set pop",
            f = sym $f, lateout("$2") r,
            g = const GOT_STR_main, o = const $off, lateout("$4") _, inout("$5") ($a0) as u64 => _, inout("$6") ($a1) as u64 =>
            _, lateout("$7") _, lateout("$8") _, lateout("$9") _, lateout("$10") _, lateout("$11") _,
        );
        r
    }};
    ($f:path, $off:expr, $a0:expr, $a1:expr, $a2:expr) => {{
        let r: u64;
        asm_call!(".set push\n .set noreorder\n ld $25, {g}($gp)\n jal {f}\n daddiu $4, $25, {o}\n .set pop",
            f = sym $f, lateout("$2") r,
            g = const GOT_STR_main, o = const $off, lateout("$4") _, inout("$5") ($a0) as u64 => _, inout("$6") ($a1) as u64 =>
            _, inout("$7") ($a2) as u64 => _, lateout("$8") _, lateout("$9") _, lateout("$10") _, lateout("$11") _,
        );
        r
    }};
    ($f:path, $off:expr, $a0:expr, $a1:expr, $a2:expr, $a3:expr) => {{
        let r: u64;
        asm_call!(".set push\n .set noreorder\n ld $25, {g}($gp)\n jal {f}\n daddiu $4, $25, {o}\n .set pop",
            f = sym $f, lateout("$2") r,
            g = const GOT_STR_main, o = const $off, lateout("$4") _, inout("$5") ($a0) as u64 => _, inout("$6") ($a1) as u64 =>
            _, inout("$7") ($a2) as u64 => _, inout("$8") ($a3) as u64 => _, lateout("$9") _, lateout("$10") _,
            lateout("$11") _,
        );
        r
    }};
    ($f:path, $off:expr, $a0:expr, $a1:expr, $a2:expr, $a3:expr, $a4:expr) => {{
        let r: u64;
        asm_call!(".set push\n .set noreorder\n ld $25, {g}($gp)\n jal {f}\n daddiu $4, $25, {o}\n .set pop",
            f = sym $f, lateout("$2") r,
            g = const GOT_STR_main, o = const $off, lateout("$4") _, inout("$5") ($a0) as u64 => _, inout("$6") ($a1) as u64 =>
            _, inout("$7") ($a2) as u64 => _, inout("$8") ($a3) as u64 => _, inout("$9") ($a4) as u64 => _, lateout("$10")
            _, lateout("$11") _,
        );
        r
    }};
    ($f:path, $off:expr, $a0:expr, $a1:expr, $a2:expr, $a3:expr, $a4:expr, $a5:expr) => {{
        let r: u64;
        asm_call!(".set push\n .set noreorder\n ld $25, {g}($gp)\n jal {f}\n daddiu $4, $25, {o}\n .set pop",
            f = sym $f, lateout("$2") r,
            g = const GOT_STR_main, o = const $off, lateout("$4") _, inout("$5") ($a0) as u64 => _, inout("$6") ($a1) as u64 =>
            _, inout("$7") ($a2) as u64 => _, inout("$8") ($a3) as u64 => _, inout("$9") ($a4) as u64 => _, inout("$10")
            ($a5) as u64 => _, lateout("$11") _,
        );
        r
    }};
    ($f:path, $off:expr, $a0:expr, $a1:expr, $a2:expr, $a3:expr, $a4:expr, $a5:expr, $a6:expr) => {{
        let r: u64;
        asm_call!(".set push\n .set noreorder\n ld $25, {g}($gp)\n jal {f}\n daddiu $4, $25, {o}\n .set pop",
            f = sym $f, lateout("$2") r,
            g = const GOT_STR_main, o = const $off, lateout("$4") _, inout("$5") ($a0) as u64 => _, inout("$6") ($a1) as u64 =>
            _, inout("$7") ($a2) as u64 => _, inout("$8") ($a3) as u64 => _, inout("$9") ($a4) as u64 => _, inout("$10")
            ($a5) as u64 => _, inout("$11") ($a6) as u64 => _,
        );
        r
    }};
}

/// Call SGI's function `$f` at the stack pointer SGI's code had, with the move of argument 0 in the jump's
/// delay slot. The body keeps nothing live across a call (its state lives in SGI's frame), so it needs no
/// frame of its own. Constants other than 0 pass through `k_main!`.
macro_rules! c {
    ($f:path) => {{
        let r: u64;
        asm_call!(".set push\n .set noreorder\n jal {f}\n nop\n .set pop", f = sym $f, lateout("$2") r,
            lateout("$4") _, lateout("$5") _, lateout("$6") _, lateout("$7") _, lateout("$8") _, lateout("$9") _,
            lateout("$10") _, lateout("$11") _,
        );
        r
    }};
    ($f:path, $a0:literal) => {{
        let r: u64;
        asm_call!(".set push\n .set noreorder\n jal {f}\n daddiu $4, $0, {a0}\n .set pop", f = sym $f, lateout("$2") r,
            a0 = const $a0, lateout("$4") _, lateout("$5") _, lateout("$6") _, lateout("$7") _, lateout("$8") _,
            lateout("$9") _, lateout("$10") _, lateout("$11") _,
        );
        r
    }};
    ($f:path, $a0:expr) => {{
        let r: u64;
        asm_call!(".set push\n .set noreorder\n jal {f}\n move $4, {a0}\n .set pop", f = sym $f, lateout("$2") r,
            a0 = in(reg) ($a0) as u64, lateout("$4") _, lateout("$5") _, lateout("$6") _, lateout("$7") _, lateout("$8") _,
            lateout("$9") _, lateout("$10") _, lateout("$11") _,
        );
        r
    }};
    ($f:path, $a0:literal, $a1:expr) => {{
        let r: u64;
        asm_call!(".set push\n .set noreorder\n jal {f}\n daddiu $4, $0, {a0}\n .set pop", f = sym $f, lateout("$2") r,
            a0 = const $a0, lateout("$4") _, inout("$5") ($a1) as u64 => _, lateout("$6") _, lateout("$7") _, lateout("$8")
            _, lateout("$9") _, lateout("$10") _, lateout("$11") _,
        );
        r
    }};
    ($f:path, $a0:expr, $a1:expr) => {{
        let r: u64;
        asm_call!(".set push\n .set noreorder\n jal {f}\n move $4, {a0}\n .set pop", f = sym $f, lateout("$2") r,
            a0 = in(reg) ($a0) as u64, lateout("$4") _, inout("$5") ($a1) as u64 => _, lateout("$6") _, lateout("$7") _,
            lateout("$8") _, lateout("$9") _, lateout("$10") _, lateout("$11") _,
        );
        r
    }};
    ($f:path, $a0:literal, $a1:expr, $a2:expr) => {{
        let r: u64;
        asm_call!(".set push\n .set noreorder\n jal {f}\n daddiu $4, $0, {a0}\n .set pop", f = sym $f, lateout("$2") r,
            a0 = const $a0, lateout("$4") _, inout("$5") ($a1) as u64 => _, inout("$6") ($a2) as u64 => _, lateout("$7") _,
            lateout("$8") _, lateout("$9") _, lateout("$10") _, lateout("$11") _,
        );
        r
    }};
    ($f:path, $a0:expr, $a1:expr, $a2:expr) => {{
        let r: u64;
        asm_call!(".set push\n .set noreorder\n jal {f}\n move $4, {a0}\n .set pop", f = sym $f, lateout("$2") r,
            a0 = in(reg) ($a0) as u64, lateout("$4") _, inout("$5") ($a1) as u64 => _, inout("$6") ($a2) as u64 => _,
            lateout("$7") _, lateout("$8") _, lateout("$9") _, lateout("$10") _, lateout("$11") _,
        );
        r
    }};
    ($f:path, $a0:literal, $a1:expr, $a2:expr, $a3:expr) => {{
        let r: u64;
        asm_call!(".set push\n .set noreorder\n jal {f}\n daddiu $4, $0, {a0}\n .set pop", f = sym $f, lateout("$2") r,
            a0 = const $a0, lateout("$4") _, inout("$5") ($a1) as u64 => _, inout("$6") ($a2) as u64 => _, inout("$7") ($a3)
            as u64 => _, lateout("$8") _, lateout("$9") _, lateout("$10") _, lateout("$11") _,
        );
        r
    }};
    ($f:path, $a0:expr, $a1:expr, $a2:expr, $a3:expr) => {{
        let r: u64;
        asm_call!(".set push\n .set noreorder\n jal {f}\n move $4, {a0}\n .set pop", f = sym $f, lateout("$2") r,
            a0 = in(reg) ($a0) as u64, lateout("$4") _, inout("$5") ($a1) as u64 => _, inout("$6") ($a2) as u64 => _,
            inout("$7") ($a3) as u64 => _, lateout("$8") _, lateout("$9") _, lateout("$10") _, lateout("$11") _,
        );
        r
    }};
    ($f:path, $a0:literal, $a1:expr, $a2:expr, $a3:expr, $a4:expr) => {{
        let r: u64;
        asm_call!(".set push\n .set noreorder\n jal {f}\n daddiu $4, $0, {a0}\n .set pop", f = sym $f, lateout("$2") r,
            a0 = const $a0, lateout("$4") _, inout("$5") ($a1) as u64 => _, inout("$6") ($a2) as u64 => _, inout("$7") ($a3)
            as u64 => _, inout("$8") ($a4) as u64 => _, lateout("$9") _, lateout("$10") _, lateout("$11") _,
        );
        r
    }};
    ($f:path, $a0:expr, $a1:expr, $a2:expr, $a3:expr, $a4:expr) => {{
        let r: u64;
        asm_call!(".set push\n .set noreorder\n jal {f}\n move $4, {a0}\n .set pop", f = sym $f, lateout("$2") r,
            a0 = in(reg) ($a0) as u64, lateout("$4") _, inout("$5") ($a1) as u64 => _, inout("$6") ($a2) as u64 => _,
            inout("$7") ($a3) as u64 => _, inout("$8") ($a4) as u64 => _, lateout("$9") _, lateout("$10") _, lateout("$11")
            _,
        );
        r
    }};
    ($f:path, $a0:literal, $a1:expr, $a2:expr, $a3:expr, $a4:expr, $a5:expr) => {{
        let r: u64;
        asm_call!(".set push\n .set noreorder\n jal {f}\n daddiu $4, $0, {a0}\n .set pop", f = sym $f, lateout("$2") r,
            a0 = const $a0, lateout("$4") _, inout("$5") ($a1) as u64 => _, inout("$6") ($a2) as u64 => _, inout("$7") ($a3)
            as u64 => _, inout("$8") ($a4) as u64 => _, inout("$9") ($a5) as u64 => _, lateout("$10") _, lateout("$11") _,
        );
        r
    }};
    ($f:path, $a0:expr, $a1:expr, $a2:expr, $a3:expr, $a4:expr, $a5:expr) => {{
        let r: u64;
        asm_call!(".set push\n .set noreorder\n jal {f}\n move $4, {a0}\n .set pop", f = sym $f, lateout("$2") r,
            a0 = in(reg) ($a0) as u64, lateout("$4") _, inout("$5") ($a1) as u64 => _, inout("$6") ($a2) as u64 => _,
            inout("$7") ($a3) as u64 => _, inout("$8") ($a4) as u64 => _, inout("$9") ($a5) as u64 => _, lateout("$10") _,
            lateout("$11") _,
        );
        r
    }};
    ($f:path, $a0:literal, $a1:expr, $a2:expr, $a3:expr, $a4:expr, $a5:expr, $a6:expr) => {{
        let r: u64;
        asm_call!(".set push\n .set noreorder\n jal {f}\n daddiu $4, $0, {a0}\n .set pop", f = sym $f, lateout("$2") r,
            a0 = const $a0, lateout("$4") _, inout("$5") ($a1) as u64 => _, inout("$6") ($a2) as u64 => _, inout("$7") ($a3)
            as u64 => _, inout("$8") ($a4) as u64 => _, inout("$9") ($a5) as u64 => _, inout("$10") ($a6) as u64 => _,
            lateout("$11") _,
        );
        r
    }};
    ($f:path, $a0:expr, $a1:expr, $a2:expr, $a3:expr, $a4:expr, $a5:expr, $a6:expr) => {{
        let r: u64;
        asm_call!(".set push\n .set noreorder\n jal {f}\n move $4, {a0}\n .set pop", f = sym $f, lateout("$2") r,
            a0 = in(reg) ($a0) as u64, lateout("$4") _, inout("$5") ($a1) as u64 => _, inout("$6") ($a2) as u64 => _,
            inout("$7") ($a3) as u64 => _, inout("$8") ($a4) as u64 => _, inout("$9") ($a5) as u64 => _, inout("$10") ($a6)
            as u64 => _, lateout("$11") _,
        );
        r
    }};
    ($f:path, $a0:literal, $a1:expr, $a2:expr, $a3:expr, $a4:expr, $a5:expr, $a6:expr, $a7:expr) => {{
        let r: u64;
        asm_call!(".set push\n .set noreorder\n jal {f}\n daddiu $4, $0, {a0}\n .set pop", f = sym $f, lateout("$2") r,
            a0 = const $a0, lateout("$4") _, inout("$5") ($a1) as u64 => _, inout("$6") ($a2) as u64 => _, inout("$7") ($a3)
            as u64 => _, inout("$8") ($a4) as u64 => _, inout("$9") ($a5) as u64 => _, inout("$10") ($a6) as u64 => _,
            inout("$11") ($a7) as u64 => _,
        );
        r
    }};
    ($f:path, $a0:expr, $a1:expr, $a2:expr, $a3:expr, $a4:expr, $a5:expr, $a6:expr, $a7:expr) => {{
        let r: u64;
        asm_call!(".set push\n .set noreorder\n jal {f}\n move $4, {a0}\n .set pop", f = sym $f, lateout("$2") r,
            a0 = in(reg) ($a0) as u64, lateout("$4") _, inout("$5") ($a1) as u64 => _, inout("$6") ($a2) as u64 => _,
            inout("$7") ($a3) as u64 => _, inout("$8") ($a4) as u64 => _, inout("$9") ($a5) as u64 => _, inout("$10") ($a6)
            as u64 => _, inout("$11") ($a7) as u64 => _,
        );
        r
    }};
}

/// `asm!` for a call of SGI's code: besides the operands, every caller-saved register but `$at` (which the
/// compiler does not let an asm name; `tools/check_frameless.py` checks the body never relies on it) is clobbered.
macro_rules! asm_call {
    ($tpl:expr, $($ops:tt)*) => {
        asm!($tpl, $($ops)* lateout("$3") _, lateout("$12") _, lateout("$13") _, lateout("$14") _, lateout("$15") _,
            lateout("$24") _, lateout("$25") _)
    };
}

/// Word in the boot flash's configuration block (uncached XKPHYS window onto 0x100000a8).
const CONFIG_FLAGS: u64 = 0x9000_0000_1000_00a8;

const SCRATCH_BIT22: u64 = 1 << 22;

/// Set by the first processor of the comparator rendezvous (the "alive" signal).
const SCRATCH_ALIVE: u64 = 1 << 23;

const NODE_RAM: u64 = 0x9600_0000_0000_0000;

const MASK40: u64 = u64::MAX >> 24;

const FLAG35: u64 = 1 << 35;

const M_S3: u64 = 0x200_0000;

const M_S4: u64 = 0x10_0000;

/// A failing step: the time (0x569a8) goes into the message with `a`, then the error code.
#[inline(always)]
unsafe fn report(fmt: u64, a: u64, code: u64, sev: u64) {
    unsafe {
        let t = names::slot_nibble();
        names::console_printf(g!(-31104) + fmt, a, t);
        names::show_failure_leds(code, sev);
    }
}

#[inline(always)]
fn blk(nasid: u64) -> u64 {
    (nasid << 32) | g!(-30584)
}

#[inline(always)]
unsafe fn i32_at(a: u64) -> i64 {
    unsafe { rd32(a) as i32 as i64 }
}

#[inline(always)]
unsafe fn i16_at(a: u64) -> i64 {
    unsafe { rd16(a) as i16 as i64 }
}

const S_IIO_SCRATCH0: i64 = -30920; // LOCAL + 0x400150

const S_MD_PERF_CNT2: i64 = -29440; // LOCAL + 0x210020

const S_MD_PERF_CNT3: i64 = -29432; // LOCAL + 0x210028

const S_MD_PERF_CNT4: i64 = -29424; // LOCAL + 0x210030

const S_MD_PERF_CNT5: i64 = -29416; // LOCAL + 0x210038

// Entries of the gp table and what the 6.156 image holds in each.
const GOT_POOL_A: i32 = -31024; // flash 0x5dfe8, base of the strings these functions print

const GOT_PROM_END: i32 = -31016; // flash 0xdddd0, end of the PROM image

const GOT_PROM_BASE: i32 = -31008; // flash 0x00000, start of the PROM image

const GOT_PROM_SRC_LOCAL: i32 = -30832; // 0x9000_0000_1000_0000, the PROM copy source on this node

const GOT_PROM_SRC_REMOTE: i32 = -30824; // 0x9000_0000_3000_0000, ... plus the nasid on another node

const GOT_MD_WINDOW: i32 = -30808; // 0x9200_0000_01a0_0000, the node's memory-controller window

const GOT_RAM_ALIAS: i32 = -29784; // 0x9600_0000_01a0_0000, node RAM at 0x1a00000, cached

// Byte offsets from the first string base of the strings these routines print.
const A_PROM_TEXT_DATA: u64 = 21880;

const A_COPY_TRACE: u64 = 21896;

const A_VERIFYING: u64 = 21944;

const A_CHECKSUM_RAM: u64 = 21960;

const A_RAM_SUM_BAD: u64 = 22016;

const A_CHECKSUM_PROM: u64 = 22072;

const A_PROM_SUM_ZERO: u64 = 22128;

const A_PROM_SUM_BAD: u64 = 22168;

const A_PROM_SUM_BAD2: u64 = 22200;

const A_DONE: u64 = 22256;

const A_CHECKSUM_TAG: u64 = 2072;

const MD_MEMORY_CONFIG: u64 = 24; // offset in the memory-controller window

const GOT_STR: i32 = -31024; // 0xc00000001fc5dfe8, string table base

const GOT_IIO_SCRATCH0: i32 = -30920; // 0x9200000001400150

const GOT_PI_CPU_NUM: i32 = -30912; // 0x9200000001000020

const GOT_PI_BASE: i32 = -30576; // 0x9200000001000000

const GOT_PI_CPU_PRESENT_A: i32 = -30032; // 0x9200000001000040

const GOT_PI_CPU_PRESENT_B: i32 = -30016; // 0x9200000001000048

const GOT_PI_CPU_ENABLE_A: i32 = -29400; // 0x9200000001000050

const GOT_PI_CPU_ENABLE_B: i32 = -29408; // 0x9200000001000058

const GOT_PI_RT_COMPARE_A: i32 = -29384; // 0x9200000001000108

const GOT_PI_RT_COMPARE_B: i32 = -29392; // 0x9200000001000110

const GOT_NI_SCRATCH0: i32 = -30616; // 0x9200000001600100

/// Byte offsets from the string table base (STR) of the strings these routines name.
const STR_DISABLE_A: u64 = 1568; // "DisableA"

const STR_DISABLE_B: u64 = 1584; // "DisableB"

const STR_EARLY_INIT_CNT_A: u64 = 3312; // "EarlyInitCntA"

const STR_EARLY_INIT_CNT_B: u64 = 3328; // "EarlyInitCntB"

const STR_ZERO: u64 = 1320; // "0"

/// Bits of the hub's IIO scratch register that the PROM keeps per CPU (inferred from their use; the
/// chips pages do not name the register's fields).
const SCR_CPU_B_OFF: u64 = 0x80_0000;

const SCR_CPU_A_OFF: u64 = 0x40_0000;

/// Offset of the per-CPU progress word from the base of the PI register window.
const PI_PROGRESS: u64 = 264;

/// Sign-extend the low 32 bits, as MIPS 64-bit word operations do.
#[inline(always)]
fn sext32(x: u64) -> u64 {
    x as u32 as i32 as i64 as u64
}

/// `(x / 1,000,000, x % 1,000,000)`, each as a sign-extended word, with the hardware divide (no zero check).
#[inline(always)]
fn div_million(x: u64) -> (u64, u64) {
    let (q, r): (u64, u64);
    unsafe {
        asm!("dli {d}, 1000000", "ddivu $0, {x}, {d}", "mflo {q}", "mfhi {r}", "sll {q}, {q}, 0", "sll {r}, {r}, 0",
            x = in(reg) x, d = out(reg) _, q = out(reg) q, r = out(reg) r, options(pure, nomem, nostack))
    };
    (q, r)
}

const GOT_PROM_END_main: i32 = -31016; // 0xc00000001fcdddd0

const GOT_FLASH_BASE: i32 = -31008; // 0xc00000001fc00000

const GOT_TABLE: i32 = -30984; // 0xc00000001fc74cc8, table of 16-byte entries (the version string first)

const GOT_ENTRY_CB: i32 = -30952; // 0xc00000001fc5aa38, callback of the node entry walk

const GOT_BSS_END: i32 = -30944; // 0xc00000001fce9542

const GOT_PROM_END_WORD: i32 = -30936; // 0xc00000001fcdddd0, the word the Verbose variable sets

const GOT_COPY_ENTRY: i32 = -30928; // 0xc00000001fc514c4, where the RAM copy of the PROM starts

const GOT_IIO_SCRATCH: i32 = -30920; // 0x9200000001400150

const GOT_MD_CONFIG: i32 = -30904; // 0x9200000001200018, MD_MEMORY_CONFIG

const GOT_PROM_090: i32 = -30880; // 0x9000000010000090, machine-type word

const GOT_NODE_BASE: i32 = -30824; // 0x9000000030000000

const GOT_PROM_09C: i32 = -30816; // 0x900000001000009c

const GOT_PROM_08C: i32 = -30792; // 0x900000001000008c

const GOT_PROM_078: i32 = -30712; // 0x9000000010000078, hub clock in Hz

const GOT_PROM_088: i32 = -30696; // 0x9000000010000088

const GOT_PROM_0A8: i32 = -30688; // 0x90000000100000a8

const GOT_NI_STATUS: i32 = -30624; // 0x9200000001600000

const GOT_NI_SCRATCH1: i32 = -30608; // 0x9200000001600108

const GOT_PI_ERR_STACK_A: i32 = -30024; // 0x9200000001000418

const GOT_PI_ERR_STACK_B: i32 = -30008; // 0x9200000001000420

const GOT_BD_F000: i32 = -29944; // 0x9600000001bdf000

const GOT_IIO_ILCSR: i32 = -29920; // 0x9200000001400128

const GOT_MD_210010: i32 = -29824; // 0x9200000001210010

const GOT_NI_0X10: i32 = -29688; // 0x9200000001600010

const GOT_MD_210020: i32 = -29440; // 0x9200000001210020

const GOT_MD_210028: i32 = -29432; // 0x9200000001210028

const GOT_MD_210030: i32 = -29424; // 0x9200000001210030

const GOT_MD_210038: i32 = -29416; // 0x9200000001210038

const GOT_MD_210000: i32 = -29376; // 0x9200000001210000

const GOT_MD_210018: i32 = -29368; // 0x9200000001210018, the slot scan's bit set

const GOT_CTX: i32 = -29360; // 0xa800000000104000, the node context

const GOT_CLEAR_BIT32: i32 = -29352; // 0xfffffffeffffffff

const GOT_BOOT_MASK: i32 = -29344; // 0xffff000000020000

const GOT_MD_CONFIG_KEEP: i32 = -29336; // 0xffc00f83dfffffff

const GOT_MD_B0: i32 = -29328; // 0x92000000012000b0

const GOT_MD_B8: i32 = -29320; // 0x92000000012000b8

const GOT_PI_CRB_SFACTOR: i32 = -29312; // 0x9200000001000038

const GOT_PROM_098: i32 = -29304; // 0x9000000010000098

const GOT_CTX_CPU0: i32 = -29296; // 0x9600000001bdf800

const GOT_CTX_CPU1: i32 = -29288; // 0x9600000001bdfc00

const GOT_UALIAS: i32 = -29280; // 0xc00000001fdf0000

// Offsets into SGI's string table of the strings used here.
const S_MSC: u64 = 24;

const S_NL: u64 = 1020;

const S_ZERO: u64 = 1320; // "0"

const S_HEX: u64 = 1456; // "%x"

const S_PREMIUM: u64 = 1464;

const S_DISABLE_MEM_MASK: u64 = 1472;

const S_DISABLE_A: u64 = 1568;

const S_DISABLE_B: u64 = 1584;

const S_DONE: u64 = 2392;

const S_EARLY_CNT_A: u64 = 3312;

const S_EARLY_CNT_B: u64 = 3328;

const S_DISABLE_IO: u64 = 3384;

const S_RT_CLOCK_TEST: u64 = 3400;

const S_DEC: u64 = 368; // "%d"

const S_MODULE_VAR: u64 = 376; // "Origin200Module"

const S_LAST_MODULE_VAR: u64 = 392;

const S_BLANK8: u64 = 3416;

const S_NAME_FMT: u64 = 3432; // "P%2d M%2d"

const S_JEN: u64 = 3448;

const S_DIP_HELP_A: u64 = 3456; // four lines of DIP-switch help, then the prompt

const S_DIP_HELP_B: u64 = 3496;

const S_DIP_HELP_C: u64 = 3560;

const S_DIP_HELP_D: u64 = 3608;

const S_DIP_PROMPT: u64 = 3664;

const S_DIP_DEFAULT: u64 = 3688; // "0000"

const S_DIP_SET: u64 = 3696;

const S_NO_PF_WAR: u64 = 3760;

const S_BOOT_START: u64 = 3768;

const S_JIEN: u64 = 3800;

const S_BANNER: u64 = 3808;

const S_MASTER_CPU: u64 = 3824;

const S_SLAVE_CPU: u64 = 3864;

const S_PROM_LENGTHS: u64 = 3904;

const S_HUB_CLOCK: u64 = 3960;

const S_HUB_IO: u64 = 4000;

const S_HUB_REV: u64 = 4032;

const S_PROM_BACKUP: u64 = 4080;

const S_ERR_EPC: u64 = 4096;

const S_PEER_PLED: u64 = 4128;

const S_PEER_DIED: u64 = 4144;

const S_CONFIG_MEM: u64 = 4200;

const S_MFG_MODE: u64 = 4224;

const S_SKIP_DIAGS: u64 = 4336;

const S_DBG_SWITCHES: u64 = 4384;

const S_DIAG_LEVEL: u64 = 4440;

const S_INFO_VERBOSE: u64 = 4472;

const S_STOP_AT: u64 = 4504;

const S_IGNORE_ENV: u64 = 4544;

const S_BYPASS_IO6: u64 = 4584;

const S_GIVE_UP_MASTER: u64 = 4616;

const S_DIP_REQUEST: u64 = 4656;

const S_WAR_PANIC: u64 = 4688;

const S_WAR_FAILED: u64 = 4720;

const S_OVERRIDE_NIC: u64 = 4744;

const S_NIC_BROKEN: u64 = 4760;

const S_USING_BASEIO_NIC: u64 = 4784;

const S_NO_BASEIO: u64 = 4808;

const S_HUB_NIC: u64 = 4840;

const S_GLOBAL_MASTER: u64 = 4856;

const S_FORCE_CONSOLE: u64 = 4872;

const S_SR1: u64 = 4888;

const S_SR0: u64 = 4904;

const S_INTRPT_FAILED: u64 = 4920;

const S_MEM_TESTING: u64 = 4968;

const S_DIMM_BANKS: u64 = 5016;

const S_BANK_DISABLED: u64 = 5120;

const S_MEM_TEST: u64 = 5184;

const S_BOX: u64 = 5224;

const S_BOX_BANK: u64 = 5272;

const S_BOX_SLOT: u64 = 5320;

const S_PASS: u64 = 5368;

const S_SWAP_BANKS: u64 = 5376;

const S_NO_RAM: u64 = 5416;

const S_ADD_RAM: u64 = 5496;

const S_COPYING: u64 = 5576;

const S_DOWNLOAD_PROM: u64 = 5624;

const S_SWITCH_UALIAS: u64 = 5640;

const S_NOW_UALIAS: u64 = 5672;

const S_ENABLE_A: u64 = 5712;

const S_ENABLE_B: u64 = 5776;

const S_CLEAR_FAILED: u64 = 5840;

const S_VERBOSE: u64 = 5888;

const S_SKIP_SCACHE: u64 = 5896;

const S_SCACHE_TEST_MSG: u64 = 5928;

const S_ID_STR: u64 = 5968; // "%d: %s"

const S_SCACHE_TEST: u64 = 5976;

const S_SCACHE_FAILED: u64 = 5992;

const S_CACHE_REGS: u64 = 6072;

const S_SWITCH_STACK: u64 = 6184;

// The strings of the diagnostic-level menus: SGI keeps two tables of four pointers on the stack.
const S_LVL_NORMAL: u64 = 4264;

const S_LVL_HEAVY: u64 = 4272;

const S_LVL_NONE: u64 = 4280;

const S_LVL_MFG: u64 = 4288;

const S_STOP_NEVER: u64 = 4304;

const S_STOP_LOCAL: u64 = 4312;

const S_STOP_GLOBAL: u64 = 240;

const S_STOP_NO_MEM_POD: u64 = 4320;

// SGI's frame, as offsets from its base (the stack pointer its callees run at).
const F_OUT: u64 = 0; // outgoing words 0, 8, 16 of the call with ten arguments

const F_ID: u64 = 32; // 16-byte record read from the node's ID device

const F_ID_MODULE: u64 = F_ID + 8;

const F_ID_SLOT: u64 = F_ID + 12;

const F_NAME: u64 = 48; // "P%2d M%2d"

const F_NO_MODULE: u64 = 96; // word: 1 when no module number is known

const F_MODBUF_A: u64 = 104; // module variable text

const F_MODNUM: u64 = 120; // word: module number

const F_MODBUF_B: u64 = 128;

const F_REC: u64 = 144; // 56-byte record of fn_57894 that the I/O scan fills in

const F_REC_NIC: u64 = F_REC + 40; // its word that stands in for a missing Hub NIC

const F_DIP_TEXT: u64 = 200;

const F_IO_WORD: u64 = 208; // word a slave CPU reads for the I/O scan result

const F_STATUS: u64 = 212; // fn_566c8's output

const F_TBL_LEVEL: u64 = 216; // four pointers: diagnostic level names

const F_TBL_STOP: u64 = 248; // four pointers: boot stop names

const F_NIC_TEXT: u64 = 280;

const F_NIC: u64 = 312;

const F_SCAN_EXTRA: u64 = 320;

const F_MD_BIT29: u64 = 328;

const F_SLOTS: u64 = 336; // text: the numbers of the slots that passed

const F_BANK_A: u64 = 352;

const F_BANK_B: u64 = 360;

const F_VAR: u64 = 368; // DisableA / DisableB value

const F_CNT_A: u64 = 432;

const F_ENTRY_A: u64 = 440;

const F_CNT_B: u64 = 568;

const F_ENTRY_B: u64 = 576;

const F_MODULE_TEXT: u64 = 704;

const F_PREMIUM_TEXT: u64 = 720;

const F_REGS: u64 = 728; // ten words of cache test state

const F_CACHE_TEXT: u64 = 808;

const F_CACHE_OUT: u64 = 872;

// SGI's compiler temporaries, reused for this body's cross-call state so the compiler keeps few values live.
const V_TMPA: u64 = 880; // short-lived values that must survive a call

const V_TMPB: u64 = 888;

const V_ERR: u64 = 896;

const V_FOUND: u64 = 920;

const V_FL: u64 = 928;

const V_IOFOUND: u64 = 936;

const V_FAILED: u64 = 944;

const V_TEXT: u64 = 952;

const V_CPU: u64 = 960;

const V_PASS: u64 = 968;

const V_SLOT: u64 = 976;

const V_MD: u64 = 984;

const V_N: u64 = 992;

const V_LVL2: u64 = 1040; // boot stop level

const V_MD28: u64 = 1048; // MD_MEMORY_CONFIG bit 28

const V_MODULE: u64 = 1056; // module number

const V_REV: u64 = 1064; // fn_569a8_main's result in the slot scan

const V_PEER: u64 = 1072; // what the other CPU's progress word held

const V_MHZ: u64 = 1080; // node clock in MHz in the slot scan

const V_IO: u64 = 1088; // result of the I/O scan

const V_LVL: u64 = 1160; // diagnostic level

const V_FLAG7: u64 = 1168; // the previous run died with the cache-error signature

const PI_PROGRESS_main: u64 = 264; // PI offset of the progress word of CPU 0 (CPU 1 follows at +8)

const IIO_NO_IO: u64 = 1 << 34; // I/O discovery is switched off

const IIO_IO_FOUND: u64 = 1 << 33; // the I/O scan found a device

const IIO_BIT32: u64 = 1 << 32;

const MD_BIT29: u64 = 0x2000_0000;

const XK_UNCACHED_96: u64 = 0x9600_0000_0000_0000;

#[inline(always)]
fn sext32_main(x: u64) -> u64 {
    x as u32 as i32 as i64 as u64
}

const GOT_STR_main: i32 = -31024; // 0xc00000001fc5dfe8, SGI's string table



// 0x03fd0: bit 16 of the PROM's flag word in floating-point register 0.
#[unsafe(naked)]
#[unsafe(export_name = "rb_fn_03fd0")]
#[unsafe(link_section = ".text.fn_03fd0")]
pub unsafe extern "C" fn diagnostics_enabled() -> u64 {
    naked_asm!(
        ".set push",
        ".set noreorder",
        "dmfc1 $v0, $f0",
        "dsrl $v0, $v0, 16",
        "jr $ra",
        "andi $v0, $v0, 1",
        ".set pop",
    )
}

/// 0x4884: the launch mailbox: waits for a launch block, then calls its address. Entries 0x4bd0 (post a launch), 0x4c34 (wait for it to clear) and 0x4c78 (state) are inside it.
#[unsafe(export_name = "rb_fn_04884")]
#[unsafe(link_section = ".text.fn_04884")]
#[unsafe(naked)]
pub unsafe extern "C" fn launch_wait() {
    naked_asm!(
        ".set push",
        ".set noreorder",
        ".set noat",
        "1:",
        "jal fn_04848",
        "nop",
        "or $15, $2, $0",
        "lui $2, 0x9200",
        "dsll $2, $2, 0x10",
        "ori $2, $2, 0x100",
        "dsll $2, $2, 0x10",
        "ld $2, 32($2)",
        "addi $12, $2, 10",
        "or $2, $0, $12",
        "lui $3, 0x9200",
        "dsll $3, $3, 0x10",
        "ori $3, $3, 0x100",
        "dsll $3, $3, 0x10",
        "sd $2, 144($3)",
        "sync",
        "lui $2, 0xaddb",
        "ori $2, $2, 0xead2",
        "dsll $2, $2, 0x10",
        "ori $2, $2, 0xaddb",
        "dsll $2, $2, 0x10",
        "ori $2, $2, 0xead3",
        "sd $2, 0($15)",
        "sd $0, 8($15)",
        "sd $0, 16($15)",
        "sd $0, 24($15)",
        "sd $0, 32($15)",
        "sd $0, 40($15)",
        "sd $0, 48($15)",
        "sd $0, 56($15)",
        "sd $0, 64($15)",
        "sd $0, 72($15)",
        "addiu $14, $0, 69",
        "2:",
        "addiu $13, $0, 20000",
        "lui $27, 0x9000",
        "dsll $27, $27, 0x10",
        "ori $27, $27, 0x1000",
        "dsll $27, $27, 0x10",
        "ori $27, $27, 0x90",
        "lw $27, 0($27)",
        "lui $26, 0x9200",
        "dsll $26, $26, 0x10",
        "ori $26, $26, 0x100",
        "dsll $26, $26, 0x10",
        "ori $26, $26, 0x20",
        "bne $27, $0, 3f",
        "nop",
        "ld $27, 0($26)",
        "lui $26, 0x9200",
        "dsll $26, $26, 0x10",
        "ori $26, $26, 0x122",
        "dsll $26, $26, 0x10",
        "ori $26, $26, 0x50",
        "beq $0, $0, 4f",
        "dsll $27, $27, 0x3",
        "3:",
        "ld $27, 0($26)",
        "lui $26, 0x9200",
        "dsll $26, $26, 0x10",
        "ori $26, $26, 0x122",
        "dsll $26, $26, 0x10",
        "ori $26, $26, 0x80",
        "dsll $27, $27, 0x5",
        "4:",
        "daddu $26, $26, $27",
        "or $27, $0, $14",
        "sd $27, 0($26)",
        "5:",
        "lui $2, 0x9200",
        "dsll $2, $2, 0x10",
        "ori $2, $2, 0x100",
        "dsll $2, $2, 0x10",
        "or $3, $0, $12",
        "slti $1, $3, 64",
        "beq $1, $0, 6f",
        "nop",
        "beq $0, $0, 7f",
        "ld $2, 152($2)",
        "6:",
        "ld $2, 160($2)",
        "addi $3, $3, -64",
        "7:",
        "dsrlv $2, $2, $3",
        "andi $2, $2, 0x1",
        "bne $2, $0, 8f",
        "nop",
        "addi $13, $13, -1",
        "bne $13, $0, 5b",
        "nop",
        "ld $2, 8($15)",
        "bne $2, $0, 8f",
        "nop",
        "beq $0, $0, 2b",
        "xori $14, $14, 0x45",
        "8:",
        "lui $27, 0x9000",
        "dsll $27, $27, 0x10",
        "ori $27, $27, 0x1000",
        "dsll $27, $27, 0x10",
        "ori $27, $27, 0x90",
        "lw $27, 0($27)",
        "lui $26, 0x9200",
        "dsll $26, $26, 0x10",
        "ori $26, $26, 0x100",
        "dsll $26, $26, 0x10",
        "ori $26, $26, 0x20",
        "bne $27, $0, 9f",
        "nop",
        "ld $27, 0($26)",
        "lui $26, 0x9200",
        "dsll $26, $26, 0x10",
        "ori $26, $26, 0x122",
        "dsll $26, $26, 0x10",
        "ori $26, $26, 0x50",
        "beq $0, $0, 10f",
        "dsll $27, $27, 0x3",
        "9:",
        "ld $27, 0($26)",
        "lui $26, 0x9200",
        "dsll $26, $26, 0x10",
        "ori $26, $26, 0x122",
        "dsll $26, $26, 0x10",
        "ori $26, $26, 0x80",
        "dsll $27, $27, 0x5",
        "10:",
        "daddu $26, $26, $27",
        "ori $27, $zero, 0x46",
        "sd $27, 0($26)",
        "ld $2, 0($15)",
        "lui $3, 0xaddb",
        "ori $3, $3, 0xead2",
        "dsll $3, $3, 0x10",
        "ori $3, $3, 0xaddb",
        "dsll $3, $3, 0x10",
        "ori $3, $3, 0xead3",
        "bne $2, $3, 17f",
        "nop",
        "ld $2, 8($15)",
        "beq $2, $0, 17f",
        "nop",
        "ld $14, 16($15)",
        "ld $2, 24($15)",
        "sd $0, 24($15)",
        "daddu $2, $2, $14",
        "daddiu $2, $2, 1",
        "bne $2, $0, 17f",
        "nop",
        "lui $27, 0x9000",
        "dsll $27, $27, 0x10",
        "ori $27, $27, 0x1000",
        "dsll $27, $27, 0x10",
        "ori $27, $27, 0x90",
        "lw $27, 0($27)",
        "lui $26, 0x9200",
        "dsll $26, $26, 0x10",
        "ori $26, $26, 0x100",
        "dsll $26, $26, 0x10",
        "ori $26, $26, 0x20",
        "bne $27, $0, 11f",
        "nop",
        "ld $27, 0($26)",
        "lui $26, 0x9200",
        "dsll $26, $26, 0x10",
        "ori $26, $26, 0x122",
        "dsll $26, $26, 0x10",
        "ori $26, $26, 0x50",
        "beq $0, $0, 12f",
        "dsll $27, $27, 0x3",
        "11:",
        "ld $27, 0($26)",
        "lui $26, 0x9200",
        "dsll $26, $26, 0x10",
        "ori $26, $26, 0x122",
        "dsll $26, $26, 0x10",
        "ori $26, $26, 0x80",
        "dsll $27, $27, 0x5",
        "12:",
        "daddu $26, $26, $27",
        "ori $27, $zero, 0x47",
        "sd $27, 0($26)",
        "ld $4, 40($15)",
        "beq $4, $0, 13f",
        "or $29, $4, $0",
        "13:",
        "ld $4, 48($15)",
        "beq $4, $0, 14f",
        "or $28, $4, $0",
        "14:",
        "jalr $14",
        "ld $4, 32($15)",
        "lui $27, 0x9000",
        "dsll $27, $27, 0x10",
        "ori $27, $27, 0x1000",
        "dsll $27, $27, 0x10",
        "ori $27, $27, 0x90",
        "lw $27, 0($27)",
        "lui $26, 0x9200",
        "dsll $26, $26, 0x10",
        "ori $26, $26, 0x100",
        "dsll $26, $26, 0x10",
        "ori $26, $26, 0x20",
        "bne $27, $0, 15f",
        "nop",
        "ld $27, 0($26)",
        "lui $26, 0x9200",
        "dsll $26, $26, 0x10",
        "ori $26, $26, 0x122",
        "dsll $26, $26, 0x10",
        "ori $26, $26, 0x50",
        "beq $0, $0, 16f",
        "dsll $27, $27, 0x3",
        "15:",
        "ld $27, 0($26)",
        "lui $26, 0x9200",
        "dsll $26, $26, 0x10",
        "ori $26, $26, 0x122",
        "dsll $26, $26, 0x10",
        "ori $26, $26, 0x80",
        "dsll $27, $27, 0x5",
        "16:",
        "daddu $26, $26, $27",
        "ori $27, $zero, 0x48",
        "sd $27, 0($26)",
        "17:",
        "j 1b",
        "nop",
        "or $12, $31, $0",
        "jal fn_04800",
        "nop",
        "or $15, $2, $0",
        "sd $6, 16($15)",
        "nor $2, $6, $0",
        "sd $2, 24($15)",
        "sd $7, 32($15)",
        "sd $8, 40($15)",
        "sd $9, 48($15)",
        "addiu $2, $0, 1",
        "sd $2, 8($15)",
        "addi $13, $5, 10",
        "or $2, $0, $13",
        "ori $2, $2, 0x100",
        "or $3, $0, $4",
        "dsll32 $3, $3, 0x0",
        "lui $1, 0x9200",
        "dsll $1, $1, 0x10",
        "ori $1, $1, 0x180",
        "dsll $1, $1, 0x10",
        "daddu $3, $3, $1",
        "sd $2, 144($3)",
        "jr $12",
        "nop",
        "or $12, $31, $0",
        "jal fn_04800",
        "nop",
        "or $15, $2, $0",
        "18:",
        "ld $2, 8($15)",
        "beq $2, $0, 20f",
        "nop",
        "addiu $2, $0, 10000",
        "19:",
        "bne $2, $0, 19b",
        "addi $2, $2, -1",
        "addi $6, $6, -1",
        "bne $6, $0, 18b",
        "nop",
        "jr $12",
        "addiu $2, $0, -1",
        "20:",
        "jr $12",
        "addiu $2, $0, 0",
        "or $12, $31, $0",
        "jal fn_04800",
        "nop",
        "or $15, $2, $0",
        "ld $3, 24($15)",
        "bne $3, $0, 21f",
        "addiu $2, $0, 1",
        "ld $3, 8($15)",
        "bne $3, $0, 21f",
        "addiu $2, $0, 2",
        "addiu $2, $0, 0",
        "21:",
        "jr $12",
        "nop",
        "nop",
        ".set pop",
    )
}

/// 0x05ea8: 1 when bit 0 of the configuration-flags word is clear, otherwise 1 when `fn_569a8`
/// returns less than 5.
#[inline(never)]
#[unsafe(export_name = "rb_fn_05ea8")]
#[unsafe(link_section = ".text.fn_05ea8")]
pub unsafe extern "C" fn config_flag_slot_check() -> u64 {
    unsafe {
        if rd32(CONFIG_FLAGS) & 1 == 0 {
            1
        } else {
            (names::slot_nibble() < 5) as u64
        }
    }
}

/// 0x05f40: when at least two slices are marked alive (`fn_1878c`), raise this slice's pending
/// levels and wait while the partner's stay as they are, calling `fn_39098` each pass. Once ten
/// seconds have passed, each pass also clears this slice's alive bit and moves one level.
/// Slice 0 raises levels 116 and 114 and waits on 115; any other slice raises 115, lowers 114
/// and waits on 116. Hand assembly: it leaves 0xf0 at 8(sp) and a later routine reads that stale slot.
#[unsafe(naked)]
#[unsafe(export_name = "rb_fn_05f40")]
#[unsafe(link_section = ".text.fn_05f40")]
pub unsafe extern "C" fn slice_pair_wait() {
    naked_asm!(
        ".set push",
        ".set noreorder",
        ".set noat",
        "daddiu $29, $29, -64",
        "sd $16, 48($29)",
        "sd $17, 32($29)",
        "li $1, 240",
        "sd $1, 8($29)", // flags word handed to fn_39098
        "sd $31, 40($29)",
        "jal fn_1878c", // alive slices
        "sd $0, 0($29)", // second argument of fn_39098
        "slti $2, $2, 2",
        "bnez $2, 10f",
        "ld $31, 40($29)",
        "jal fn_5ad4c",
        "nop",
        "jal fn_5aa80",
        "sd $2, 16($29)", // start time
        "lui $17, 0x100",
        "lui $6, 0x9200",
        "dsll32 $6, $6, 0",
        "ori $16, $17, 0xa0", // PI_INT_PEND1
        "ori $17, $17, 0x90", // PI_INT_PEND_MOD
        "or $16, $6, $16",
        "beqz $2, 20f",
        "or $17, $6, $17",
        // slice 1: raise 115, lower 114, wait on 116
        "li $8, 0x72",
        "li $9, 0x173",
        "sd $9, 0($17)",
        "sd $8, 0($17)",
        "ld $7, 0($16)",
        "dsll $7, $7, 11",
        "bgez $7, 10f",
        "ld $31, 40($29)",
        "ld $10, 0($16)",
        "dsll $10, $10, 13",
        "lui $12, 0x98",
        "ld $11, 16($29)",
        "bltz $10, 11f",
        "ori $12, $12, 0x9680", // ten seconds
        "daddu $11, $11, $12",
        "b 2f",
        "sd $11, 24($29)", // deadline
        "1:",
        "ld $13, 0($16)",
        "dsll $13, $13, 13",
        "bltz $13, 11f",
        "2:", // also the entry from the first pass; its next instruction fills the delay slot
        "daddiu $5, $29, 0",
        "jal fn_39098",
        "daddiu $4, $29, 8",
        "jal fn_5ad4c",
        "nop",
        "ld $14, 24($29)",
        "lui $25, 0x9200",
        "sltu $14, $14, $2",
        "lui $24, 0xff7f",
        "lui $31, 0x140",
        "beqz $14, 3f",
        "ori $31, $31, 0x150", // IIO_SCRATCH_REG0
        "li $15, 0x172",
        "dsll32 $25, $25, 0",
        "or $25, $25, $31",
        "ld $31, 0($25)",
        "ori $24, $24, 0xffff",
        "and $24, $24, $31", // clear bit 23
        "sd $24, 0($25)",
        "sd $15, 0($17)",
        "3:",
        "ld $1, 0($16)",
        "dsll $1, $1, 11",
        "bltz $1, 1b",
        "nop",
        "11:",
        "ld $31, 40($29)",
        "10:",
        "ld $16, 48($29)",
        "ld $17, 32($29)",
        "jr $31",
        "daddiu $29, $29, 64",
        // slice 0: raise 116 and 114, wait on 115
        "20:",
        "li $4, 0x174",
        "sd $4, 0($17)",
        "li $3, 0x172",
        "sd $3, 0($17)",
        "ld $2, 0($16)",
        "dsll $2, $2, 12",
        "bgez $2, 10b",
        "ld $31, 40($29)",
        "ld $5, 0($16)",
        "dsll $5, $5, 13",
        "bgez $5, 10b",
        "ld $31, 40($29)",
        "ld $7, 16($29)",
        "lui $8, 0x98",
        "ori $8, $8, 0x9680",
        "daddu $7, $7, $8",
        "sd $7, 24($29)",
        "daddiu $5, $29, 0",
        "4:",
        "jal fn_39098",
        "daddiu $4, $29, 8",
        "jal fn_5ad4c",
        "nop",
        "ld $9, 24($29)",
        "sltu $9, $9, $2",
        "beqz $9, 5f",
        "lui $12, 0x9200",
        "lui $13, 0x140",
        "ori $13, $13, 0x150",
        "dsll32 $12, $12, 0",
        "or $12, $12, $13",
        "lui $11, 0xffbf",
        "ld $13, 0($12)",
        "ori $11, $11, 0xffff",
        "and $11, $11, $13", // clear bit 22
        "sd $11, 0($12)",
        "li $10, 0x72",
        "sd $10, 0($17)",
        "5:",
        "ld $14, 0($16)",
        "dsll $14, $14, 12",
        "bgez $14, 10b",
        "ld $31, 40($29)",
        "ld $15, 0($16)",
        "dsll $15, $15, 13",
        "bltz $15, 4b",
        "daddiu $5, $29, 0",
        "b 10b",
        "ld $31, 40($29)",
        ".set pop",
    )
}

/// 0x06600: zero the three 136-byte records at `base + 4`, `base + 140` and `base + 276`.
#[inline(never)]
#[unsafe(export_name = "rb_fn_06600")]
#[unsafe(link_section = ".text.fn_06600")]
pub unsafe extern "C" fn clear_three_records(base: u64, _unused: u64) {
    unsafe {
        names::bzero(base.wrapping_add(4), 136);
        names::bzero(base.wrapping_add(140), 136);
        names::bzero(base.wrapping_add(276), 136);
    }
}

/// 0x06644: clear the three records of the PROM data block that FP register 5 points to.
#[inline(never)]
#[unsafe(export_name = "rb_fn_06644")]
#[unsafe(link_section = ".text.fn_06644")]
pub unsafe extern "C" fn clear_prom_data_records(arg: u64) {
    unsafe {
        let base = names::get_f5();
        names::clear_three_records(base, arg);
    }
}

/// 0x1349c: `(wait)`: calls the check at +8 of the object 0x3f98 returns until it gives non-zero, then the one at +16, and returns its result; a heartbeat flips through 0x5ab14 every 1,000,000 counter ticks, and with a `wait` other than 0 it returns -1 when the counter passes the deadline.
#[unsafe(naked)]
#[unsafe(export_name = "rb_fn_1349c")]
#[unsafe(link_section = ".text.fn_1349c")]
pub unsafe extern "C" fn poll_object_until_ready() {
    naked_asm!(
        ".set push",
        ".set noreorder",
        ".set noat",
        "daddiu $29,$29,-48",
        "sd $31,8($29)",
        "sd $17,0($29)",
        "or $17,$4,$0",
        "jal fn_03f98",
        "sd $19,32($29)",
        "jal fn_54e84",
        "or $19,$2,$0",
        "jal fn_5ad4c",
        "sd $16,40($29)",
        "sd $20,24($29)",
        "or $16,$2,$0",
        "beq $17,$0,L1349c_134e4",
        "sd $18,16($29)",
        "jal fn_5ad4c",
        "sll $0,$0,0x0",
        "beq $0,$0,L1349c_134e8",
        "daddu $18,$2,$17",
        "L1349c_134e4:",
        "addiu $18,$0,-1",
        "L1349c_134e8:",
        "addiu $17,$0,128",
        "lui $20,0xf",
        "beq $0,$0,L1349c_13528",
        "ori $20,$20,0x4240",
        "L1349c_134f8:",
        "jal fn_5ad4c",
        "sll $0,$0,0x0",
        "sltu $24,$2,$16",
        "sltu $25,$2,$18",
        "beq $24,$0,L1349c_13514",
        "or $4,$2,$0",
        "bne $25,$0,L1349c_13550",
        "L1349c_13514:",
        "sltu $31,$4,$18",
        "L1349c_13518:",
        "beq $31,$0,L1349c_1357c",
        "addiu $4,$0,-1",
        "lw $1,56($19)",
        "xor $17,$1,$17",
        "L1349c_13528:",
        "jal fn_5ab14",
        "or $4,$17,$0",
        "jal fn_5ad4c",
        "daddu $16,$20,$16",
        "or $4,$2,$0",
        "sltu $2,$2,$16",
        "beq $2,$0,L1349c_13514",
        "sltu $3,$4,$18",
        "beq $3,$0,L1349c_13518",
        "sltu $31,$4,$18",
        "L1349c_13550:",
        "ld $4,8($19)",
        "jalr $4",
        "sll $0,$0,0x0",
        "beq $2,$0,L1349c_134f8",
        "sll $0,$0,0x0",
        "jal fn_5ab14",
        "addiu $4,$0,255",
        "ld $5,16($19)",
        "jalr $5",
        "sll $0,$0,0x0",
        "or $4,$2,$0",
        "L1349c_1357c:",
        "ld $16,40($29)",
        "ld $19,32($29)",
        "ld $31,8($29)",
        "ld $20,24($29)",
        "or $2,$4,$0",
        "ld $18,16($29)",
        "ld $17,0($29)",
        "jr $31",
        "daddiu $29,$29,48",
        ".set pop",
    )
}

/// 0x1878c: how many of the two boot-state bits (22 and 23) of IIO_SCRATCH_REG0 are set; one read each.
/// The register's address (hub offset 0x400150, local window, uncached) is the slot at gp-30920.
#[inline(never)]
#[unsafe(export_name = "rb_fn_1878c")]
#[unsafe(link_section = ".text.fn_1878c")]
pub unsafe extern "C" fn scratch_state_count() -> u64 {
    let reg = gp_slot!("-30920");
    let first = rd64(reg);
    let second = rd64(reg);
    ((first & SCRATCH_BIT22 != 0) as u64) + ((second & SCRATCH_ALIVE != 0) as u64)
}

/// 0x478d0: with the machine word at flash `0x10000090` non-zero, 0x2a614 on the local node's number; otherwise -1.
#[inline(never)]
#[unsafe(export_name = "rb_fn_478d0")]
#[unsafe(link_section = ".text.fn_478d0")]
pub unsafe extern "C" fn local_node_setting() -> i64 {
    unsafe {
        if rd32(k!(0x9000_0000_1000_0090)) == 0 {
            return -1;
        }
        names::node_number_2a614(names::node_number_5ac1c())
    }
}

/// 0x48b08: checks the CPU, Hub and backplane frequencies and prints the mixed-frequency, illegal-combination and "does not know the backplane frequency"
/// warnings. SGI's instructions: the rebuild assembles to SGI's bytes.
#[unsafe(naked)]
#[unsafe(export_name = "rb_fn_48b08")]
#[unsafe(link_section = ".text.fn_48b08")]
pub unsafe extern "C" fn check_frequencies(blk: u64) {
    naked_asm!(
        ".set push",
        ".set noreorder",
        ".set noat",
        "daddiu $29,$29,-2288",
        "sd $31,2248($29)",
        "sd $17,2264($29)",
        "sd $22,2216($29)",
        "sd $30,2224($29)",
        "sd $16,2256($29)",
        "sd $20,2240($29)",
        "sd $18,2208($29)",
        "lw $2,8($4)",
        "sd $19,2232($29)",
        "addiu $1,$0,2",
        "addiu $19,$0,1",
        "sd $23,2136($29)",
        "or $23,$4,$0",
        "beq $2,$1,L48b08_48ec0",
        "sd $21,2272($29)",
        "or $18,$0,$0",
        "L48b08_48b4c:",
        "blez $2,L48b08_490e4",
        "lui $21,0x9000",
        "or $4,$0,$0",
        "or $16,$23,$0",
        "addiu $30,$0,195",
        "lui $22,0x1",
        "lui $24,0x3000",
        "dsll32 $21,$21,0x0",
        "lui $3,0xc000",
        "sd $0,2152($29)",
        "lui $5,0x1fc6",
        "daddiu $3,$3,0",
        "sd $0,2160($29)",
        "daddiu $5,$5,-8216",
        "dsll32 $3,$3,0x0",
        "sd $29,2184($29)",
        "lui $20,0xf",
        "dadd $3,$3,$5",
        "ori $20,$20,0x4240",
        "daddiu $6,$3,23664",
        "sd $6,2128($29)",
        "or $21,$21,$24",
        "daddiu $5,$3,23656",
        "sd $5,2120($29)",
        "daddiu $3,$3,23576",
        "beq $0,$0,L48b08_48bd4",
        "sd $3,2176($29)",
        "L48b08_48bb8:",
        "sd $31,2160($29)",
        "sw $18,0($24)",
        "sd $25,2184($29)",
        "L48b08_48bc4:",
        "addiu $18,$18,1",
        "slt $1,$18,$2",
        "beq $1,$0,L48b08_48c98",
        "daddiu $16,$16,512",
        "L48b08_48bd4:",
        "lbu $3,32($16)",
        "bne $19,$3,L48b08_48bc4",
        "sll $0,$0,0x0",
        "lbu $6,40($23)",
        "lbu $5,40($16)",
        "ld $24,2184($29)",
        "ld $31,2160($29)",
        "bne $5,$6,L48b08_48bc4",
        "daddiu $25,$24,4",
        "lw $7,36($16)",
        "and $7,$22,$7",
        "bne $7,$0,L48b08_48bb8",
        "addiu $31,$31,1",
        "lh $11,34($16)",
        "dsll32 $24,$11,0x0",
        "daddu $24,$21,$24",
        "ld $24,112($24)",
        "ddivu $0,$24,$20",
        "mflo $17",
        "addiu $8,$0,180",
        "sll $17,$17,0x0",
        "beq $8,$17,L48b08_490f0",
        "ld $9,2184($29)",
        "beq $30,$17,L48b08_490f0",
        "sd $4,2280($29)",
        "or $4,$11,$0",
        "ld $5,2176($29)",
        "daddiu $6,$29,2048",
        "ld $7,2120($29)",
        "jal fn_58b60",
        "or $8,$0,$0",
        "bltz $2,L48b08_48c74",
        "ld $4,2280($29)",
        "jal fn_55590",
        "daddiu $4,$29,2048",
        "addiu $25,$0,360",
        "addiu $31,$0,390",
        "beq $2,$25,L48b08_49158",
        "ld $4,2280($29)",
        "beq $2,$31,L48b08_491bc",
        "L48b08_48c74:",
        "ld $3,2160($29)",
        "ld $1,2184($29)",
        "addiu $3,$3,1",
        "sd $3,2160($29)",
        "sw $18,0($1)",
        "daddiu $2,$1,4",
        "sd $2,2184($29)",
        "L48b08_48c90:",
        "beq $0,$0,L48b08_48bc4",
        "lw $2,8($23)",
        "L48b08_48c98:",
        "ld $5,2152($29)",
        "beq $5,$0,L48b08_48f00",
        "lui $6,0xc000",
        "beq $4,$0,L48b08_48ce8",
        "lui $22,0x1",
        "lui $16,0xc000",
        "lui $24,0x1fc6",
        "daddiu $16,$16,0",
        "daddiu $24,$24,-8216",
        "dsll32 $16,$16,0x0",
        "dadd $16,$16,$24",
        "daddiu $16,$16,23768",
        "jal fn_57844",
        "or $4,$16,$0",
        "addiu $4,$0,2",
        "jal fn_54ecc",
        "or $5,$16,$0",
        "beq $0,$0,L48b08_48e94",
        "ld $18,2208($29)",
        "L48b08_48ce4:",
        "lui $22,0x1",
        "L48b08_48ce8:",
        "lui $1,0x1fc6",
        "ld $24,2152($29)",
        "lui $31,0xc000",
        "daddiu $1,$1,-8216",
        "daddiu $31,$31,0",
        "lui $21,0xc000",
        "ld $25,2160($29)",
        "daddiu $21,$21,0",
        "beq $24,$0,L48b08_48e90",
        "dsll32 $21,$21,0x0",
        "lui $24,0x1fc6",
        "beq $25,$0,L48b08_48e90",
        "daddiu $24,$24,-8216",
        "dsll32 $31,$31,0x0",
        "dadd $31,$31,$1",
        "ld $1,2160($29)",
        "lw $31,23568($31)",
        "blez $1,L48b08_48e90",
        "sw $31,2072($29)",
        "dadd $21,$21,$24",
        "daddiu $1,$21,23576",
        "daddiu $31,$21,24240",
        "daddiu $25,$21,24088",
        "daddiu $24,$21,24040",
        "daddiu $21,$21,24152",
        "sd $21,2144($29)",
        "daddiu $19,$29,0",
        "sd $24,2200($29)",
        "addiu $30,$0,195",
        "lui $21,0x9000",
        "ld $24,2160($29)",
        "lui $20,0xf",
        "sd $1,2176($29)",
        "dsll32 $21,$21,0x0",
        "ori $20,$20,0x4240",
        "sd $31,2168($29)",
        "dsll $24,$24,0x2",
        "daddu $24,$24,$29",
        "sd $24,2184($29)",
        "lui $24,0x3000",
        "sd $25,2192($29)",
        "beq $0,$0,L48b08_491c4",
        "or $21,$21,$24",
        "L48b08_48d94:",
        "jal fn_57844",
        "ld $4,2200($29)",
        "or $5,$17,$0",
        "ld $4,2192($29)",
        "jal fn_57844",
        "or $6,$16,$0",
        "ld $24,2184($29)",
        "L48b08_48db0:",
        "daddiu $19,$19,4",
        "addiu $31,$0,90",
        "beq $19,$24,L48b08_48e90",
        "addiu $1,$0,100",
        "lw $18,0($19)",
        "L48b08_48dc4:",
        "dsll $18,$18,0x9",
        "daddu $18,$23,$18",
        "lh $4,34($18)",
        "dsll32 $24,$4,0x0",
        "daddu $24,$21,$24",
        "ld $25,112($24)",
        "ddivu $0,$25,$20",
        "ld $24,120($24)",
        "mflo $17",
        "sll $0,$0,0x0",
        "sll $0,$0,0x0",
        "ddivu $0,$24,$20",
        "sll $17,$17,0x0",
        "addiu $24,$0,180",
        "mflo $16",
        "beq $30,$17,L48b08_48e5c",
        "sll $16,$16,0x0",
        "beq $24,$17,L48b08_48e60",
        "daddiu $6,$29,2072",
        "lw $25,36($18)",
        "and $25,$22,$25",
        "beq $25,$0,L48b08_48e74",
        "sll $0,$0,0x0",
        "beq $31,$16,L48b08_48e60",
        "daddiu $6,$29,2072",
        "bne $1,$16,L48b08_48d94",
        "ld $4,2168($29)",
        "lbu $7,43($18)",
        "or $5,$16,$0",
        "jal fn_57844",
        "lbu $6,44($18)",
        "lbu $8,43($18)",
        "or $6,$16,$0",
        "ld $5,2168($29)",
        "lbu $7,44($18)",
        "jal fn_54ecc",
        "addiu $4,$0,2",
        "lh $4,34($18)",
        "L48b08_48e5c:",
        "daddiu $6,$29,2072",
        "L48b08_48e60:",
        "ld $5,2176($29)",
        "jal fn_55104",
        "or $7,$0,$0",
        "beq $0,$0,L48b08_48db0",
        "ld $24,2184($29)",
        "L48b08_48e74:",
        "ld $4,2144($29)",
        "lbu $7,43($18)",
        "or $5,$17,$0",
        "jal fn_57844",
        "lbu $6,44($18)",
        "beq $0,$0,L48b08_48db0",
        "ld $24,2184($29)",
        "L48b08_48e90:",
        "ld $18,2208($29)",
        "L48b08_48e94:",
        "ld $22,2216($29)",
        "ld $30,2224($29)",
        "ld $19,2232($29)",
        "ld $20,2240($29)",
        "ld $16,2256($29)",
        "ld $31,2248($29)",
        "ld $17,2264($29)",
        "ld $21,2272($29)",
        "ld $23,2136($29)",
        "jr $31",
        "daddiu $29,$29,2288",
        "L48b08_48ec0:",
        "lbu $3,544($4)",
        "addiu $4,$0,1",
        "bne $3,$4,L48b08_48b4c",
        "or $18,$0,$0",
        "lui $4,0xc000",
        "daddiu $4,$4,0",
        "lui $5,0x1fc6",
        "dsll32 $4,$4,0x0",
        "daddiu $5,$5,-8216",
        "dadd $4,$4,$5",
        "jal fn_569cc",
        "daddiu $4,$4,23632",
        "jal fn_39c8c",
        "or $4,$23,$0",
        "beq $0,$0,L48b08_48e94",
        "ld $18,2208($29)",
        "L48b08_48f00:",
        "beq $4,$0,L48b08_48ce4",
        "ld $5,2160($29)",
        "beq $5,$0,L48b08_48ce4",
        "lui $7,0x1fc6",
        "daddiu $6,$6,0",
        "daddiu $7,$7,-8216",
        "dsll32 $6,$6,0x0",
        "dadd $6,$6,$7",
        "ld $7,2160($29)",
        "lw $6,23624($6)",
        "blez $7,L48b08_48ce4",
        "sw $6,2056($29)",
        "daddiu $19,$29,0",
        "lui $7,0xc000",
        "lui $8,0x1fc6",
        "daddiu $7,$7,0",
        "daddiu $8,$8,-8216",
        "dsll32 $7,$7,0x0",
        "dadd $7,$7,$8",
        "daddiu $13,$7,24000",
        "sd $13,2112($29)",
        "daddiu $12,$7,23904",
        "sd $12,2104($29)",
        "daddiu $11,$7,23232",
        "sd $11,2096($29)",
        "daddiu $10,$7,23256",
        "sd $10,2088($29)",
        "daddiu $9,$7,24088",
        "sd $9,2192($29)",
        "daddiu $8,$7,24040",
        "sd $8,2200($29)",
        "daddiu $7,$7,24152",
        "beq $0,$0,L48b08_491d4",
        "sd $7,2144($29)",
        "L48b08_48f88:",
        "jal fn_57844",
        "ld $4,2200($29)",
        "or $5,$17,$0",
        "ld $4,2192($29)",
        "jal fn_57844",
        "or $6,$16,$0",
        "L48b08_48fa0:",
        "ld $8,2184($29)",
        "L48b08_48fa4:",
        "daddiu $19,$19,4",
        "addiu $1,$0,-1024",
        "lui $3,0x9200",
        "beq $19,$8,L48b08_48ce4",
        "addiu $31,$0,100",
        "lw $18,0($19)",
        "L48b08_48fbc:",
        "dsll $18,$18,0x9",
        "daddu $18,$23,$18",
        "lh $4,34($18)",
        "dsll32 $2,$4,0x0",
        "daddu $24,$21,$2",
        "ld $25,112($24)",
        "ddivu $0,$25,$20",
        "ld $24,120($24)",
        "mflo $17",
        "sll $0,$0,0x0",
        "sll $0,$0,0x0",
        "ddivu $0,$24,$20",
        "addiu $24,$0,180",
        "sll $17,$17,0x0",
        "addiu $25,$0,90",
        "mflo $16",
        "beq $24,$17,L48b08_4910c",
        "sll $16,$16,0x0",
        "beq $30,$17,L48b08_4904c",
        "daddiu $6,$29,2056",
        "lw $24,36($18)",
        "and $24,$22,$24",
        "beq $24,$0,L48b08_4912c",
        "lui $4,0x1e1",
        "beq $25,$16,L48b08_49060",
        "sll $0,$0,0x0",
        "bne $31,$16,L48b08_48f88",
        "dsll32 $3,$3,0x0",
        "or $3,$3,$4",
        "daddu $3,$3,$2",
        "ld $4,-32768($3)",
        "and $1,$1,$4",
        "ori $1,$1,0x12",
        "sd $1,-32768($3)",
        "L48b08_49044:",
        "lh $4,34($18)",
        "daddiu $6,$29,2056",
        "L48b08_4904c:",
        "ld $5,2176($29)",
        "jal fn_55104",
        "or $7,$0,$0",
        "beq $0,$0,L48b08_48fa4",
        "ld $8,2184($29)",
        "L48b08_49060:",
        "lbu $17,50($18)",
        "blez $17,L48b08_48fa4",
        "ld $8,2184($29)",
        "or $4,$23,$0",
        "or $5,$0,$0",
        "lh $6,48($18)",
        "jal fn_46b84",
        "or $7,$0,$0",
        "addiu $5,$0,-1",
        "beq $5,$2,L48b08_48fa0",
        "or $16,$2,$0",
        "daddiu $7,$29,2064",
        "or $5,$0,$0",
        "sll $6,$17,0x10",
        "or $4,$2,$0",
        "jal fn_53954",
        "sd $6,2080($29)",
        "bltz $2,L48b08_49148",
        "ld $8,2064($29)",
        "or $4,$16,$0",
        "addiu $7,$0,-1024",
        "or $5,$0,$0",
        "ld $6,2080($29)",
        "and $7,$7,$8",
        "ori $7,$7,0x4",
        "jal fn_5390c",
        "sd $7,2064($29)",
        "bgez $2,L48b08_49044",
        "sll $0,$0,0x0",
        "jal fn_57844",
        "ld $4,2088($29)",
        "beq $0,$0,L48b08_48fa4",
        "ld $8,2184($29)",
        "L48b08_490e4:",
        "sd $0,2160($29)",
        "beq $0,$0,L48b08_48ce4",
        "sd $0,2152($29)",
        "L48b08_490f0:",
        "daddiu $10,$9,4",
        "sw $18,0($9)",
        "ld $11,2160($29)",
        "sd $10,2184($29)",
        "addiu $11,$11,1",
        "beq $0,$0,L48b08_48bc4",
        "sd $11,2160($29)",
        "L48b08_4910c:",
        "jal fn_57844",
        "ld $4,2104($29)",
        "ld $4,2112($29)",
        "lbu $6,43($18)",
        "jal fn_57844",
        "lbu $5,44($18)",
        "beq $0,$0,L48b08_48fa4",
        "ld $8,2184($29)",
        "L48b08_4912c:",
        "ld $4,2144($29)",
        "lbu $7,43($18)",
        "or $5,$17,$0",
        "jal fn_57844",
        "lbu $6,44($18)",
        "beq $0,$0,L48b08_48fa4",
        "ld $8,2184($29)",
        "L48b08_49148:",
        "jal fn_57844",
        "ld $4,2096($29)",
        "beq $0,$0,L48b08_48fa4",
        "ld $8,2184($29)",
        "L48b08_49158:",
        "lh $24,34($16)",
        "dsll32 $24,$24,0x0",
        "daddu $24,$21,$24",
        "ld $24,120($24)",
        "ddivu $0,$24,$20",
        "mflo $17",
        "addiu $12,$0,100",
        "ld $13,2152($29)",
        "sll $17,$17,0x0",
        "addiu $13,$13,1",
        "bne $12,$17,L48b08_48c90",
        "sd $13,2152($29)",
        "ld $4,2128($29)",
        "lbu $7,43($16)",
        "or $5,$17,$0",
        "jal fn_57844",
        "lbu $6,44($16)",
        "lbu $8,43($16)",
        "or $6,$17,$0",
        "ld $5,2128($29)",
        "lbu $7,44($16)",
        "jal fn_54ecc",
        "addiu $4,$0,2",
        "beq $0,$0,L48b08_48c90",
        "ld $4,2280($29)",
        "L48b08_491bc:",
        "beq $0,$0,L48b08_48c90",
        "addiu $4,$4,1",
        "L48b08_491c4:",
        "addiu $1,$0,100",
        "addiu $31,$0,90",
        "beq $0,$0,L48b08_48dc4",
        "lw $18,0($19)",
        "L48b08_491d4:",
        "addiu $31,$0,100",
        "addiu $1,$0,-1024",
        "lui $3,0x9200",
        "beq $0,$0,L48b08_48fbc",
        "lw $18,0($19)",
        ".set pop",
    )
}

/// 0x4aa70: compares a name with "SN0" and "SN00" and prints "ERROR: %S: is NOT %s" on a mismatch. SGI's instructions: the rebuild assembles to SGI's
/// bytes.
#[unsafe(naked)]
#[unsafe(export_name = "rb_fn_4aa70")]
#[unsafe(link_section = ".text.fn_4aa70")]
pub unsafe extern "C" fn check_sn_name(a0: u64) -> i64 {
    naked_asm!(
        ".set push",
        ".set noreorder",
        ".set noat",
        "lui $9,0x9000",
        "lui $12,0x1000",
        "ori $12,$12,0x90",
        "dsll32 $9,$9,0x0",
        "lw $13,8($4)",
        "or $12,$9,$12",
        "daddiu $29,$29,-16",
        "lw $12,0($12)",
        "lui $10,0x1",
        "addiu $8,$0,1",
        "blez $13,L4aa70_4ab8c",
        "sltu $12,$0,$12",
        "lui $14,0x3000",
        "lbu $11,40($4)",
        "or $2,$4,$0",
        "dsll $7,$13,0x9",
        "or $14,$9,$14",
        "dsll32 $11,$11,0x18",
        "daddu $7,$7,$4",
        "beq $0,$0,L4aa70_4aae0",
        "dsra32 $11,$11,0x18",
        "L4aa70_4aac4:",
        "addiu $9,$0,1",
        "L4aa70_4aac8:",
        "beq $9,$0,L4aa70_4ab10",
        "sll $0,$0,0x0",
        "L4aa70_4aad0:",
        "daddiu $2,$2,512",
        "L4aa70_4aad4:",
        "sltu $15,$2,$7",
        "beq $15,$0,L4aa70_4ab8c",
        "sll $0,$0,0x0",
        "L4aa70_4aae0:",
        "lbu $24,32($2)",
        "bne $8,$24,L4aa70_4aad0",
        "sll $0,$0,0x0",
        "lw $25,36($2)",
        "and $25,$10,$25",
        "bne $25,$0,L4aa70_4aac4",
        "or $9,$0,$0",
        "lbu $1,40($2)",
        "bne $11,$1,L4aa70_4aac4",
        "sll $0,$0,0x0",
        "beq $0,$0,L4aa70_4aac8",
        "sll $0,$0,0x0",
        "L4aa70_4ab10:",
        "lbu $5,41($4)",
        "lbu $3,41($2)",
        "bne $3,$5,L4aa70_4aad0",
        "sll $0,$0,0x0",
        "lbu $9,42($4)",
        "lbu $6,42($2)",
        "bne $6,$9,L4aa70_4aad0",
        "sll $0,$0,0x0",
        "lh $13,34($2)",
        "dsll32 $13,$13,0x0",
        "daddu $13,$14,$13",
        "lw $13,144($13)",
        "sltu $13,$0,$13",
        "beql $13,$12,L4aa70_4aad4",
        "daddiu $2,$2,512",
        "beq $12,$0,L4aa70_4ab98",
        "sd $31,0($29)",
        "lui $10,0xc000",
        "daddiu $10,$10,0",
        "lui $11,0x1fc6",
        "dsll32 $10,$10,0x0",
        "daddiu $11,$11,-8216",
        "dadd $10,$10,$11",
        "daddiu $7,$10,27224",
        "L4aa70_4ab70:",
        "lbu $6,43($2)",
        "lbu $5,44($2)",
        "jal fn_57844",
        "daddiu $4,$10,27200",
        "ld $31,0($29)",
        "beq $0,$0,L4aa70_4ab90",
        "addiu $2,$0,-1",
        "L4aa70_4ab8c:",
        "or $2,$0,$0",
        "L4aa70_4ab90:",
        "jr $31",
        "daddiu $29,$29,16",
        "L4aa70_4ab98:",
        "lui $10,0xc000",
        "daddiu $10,$10,0",
        "lui $11,0x1fc6",
        "dsll32 $10,$10,0x0",
        "daddiu $11,$11,-8216",
        "dadd $10,$10,$11",
        "beq $0,$0,L4aa70_4ab70",
        "daddiu $7,$10,27232",
        ".set pop",
    )
}

/// 0x514c4: the start-up sequence run after the PROM has copied itself to RAM: discovers the node's I/O and the NUMAlink,
/// sizes memory, runs the diagnostics the control word selects and reports.
#[inline(never)]
#[unsafe(export_name = "rb_fn_514c4")]
#[unsafe(link_section = ".text.ovf.fn_514c4")]
pub unsafe extern "C" fn startup_sequence(count: u64, mode: u64) {
    unsafe {
        // 26 doublewords: with the compiler's own spills and saved registers the frame comes to SGI's 368 bytes.
        let mut frame = MaybeUninit::<[u64; 26]>::uninit();
        asm!("/* {0} */", in(reg) frame.as_mut_ptr(), options(nostack));
        let fb = frame.as_mut_ptr() as u64;
        macro_rules! sp {
            ($o:expr) => {
                fb + ($o)
            };
        }
        let pool = g!(-31104);
        // Progress code 65, then the control word, the Hub's I/O status and the link's port register.
        names::checkpoint(65);
        wr64(sp!(0), 0);
        let ctl0 = names::get_f0();
        let hub_a = rd64(g!(-30904));
        let ni = rd64(g!(-30608));
        let mut s3v = ni >> 56;
        let flag0 = (hub_a & 0x1000_0000 != 0) as u64;
        wr64(sp!(200), ctl0);
        names::wait_for_pi_handshake();
        names::lock_bit(10);
        names::debug_printf(pool + 6248);
        names::clear_perf_cnt0_bit(10);
        names::checkpoint(62);
        names::enter_uncached_b();
        names::checkpoint(63);
        names::lock_bit(10);
        names::debug_printf(pool + 6296);
        names::clear_perf_cnt0_bit(10);
        names::wait_for_pi_handshake();
        if master!() && names::clear_load_ranges(mode) < 0 {
            names::console_printf(pool + 6320);
            let r = rd64(g!(-30904));
            names::report_with_local_node(2, pool + 6360, r);
            names::record_status_code(152);
        }
        names::wait_for_pi_handshake();
        names::invalidate_secondary_cache();
        names::wait_for_pi_handshake();
        if master!() {
            names::debug_printf(pool + 6416);
            let v = names::node_number_5ac1c();
            names::fill_page_registers(v);
            names::debug_printf(pool + 6440);
            let v = names::node_number_5ac1c();
            names::file_memory_shape(v);
            names::debug_printf(pool + 6472);
            names::init_node_heaps_for_caller(u64::MAX);
            if count as i64 > 0 {
                let c1 = names::node_number_5ac1c();
                let c2 = names::node_number_5ac1c();
                let c3 = names::node_number_5ac1c();
                let c4 = names::node_number_5ac1c();
                let c5 = names::node_number_5ac1c();
                let w0 = rd64(((NODE_RAM.wrapping_add(c2 << 32)) | 0x2000) + 72);
                let w3 = rd64(((NODE_RAM.wrapping_add(c4 << 32)) | 0x2000) + 72);
                let a0 = (w0 & MASK40) | NODE_RAM.wrapping_add(c3 << 32);
                let len = i32_at(a0 + 16) as u64;
                let a3 = (w3 & MASK40) | NODE_RAM.wrapping_add(c5 << 32);
                names::move_bytes(len.wrapping_add(a3), (c1 << 32) | g!(-29944), 56);
            }
            names::debug_printf(pool + 6496);
        }
        names::wait_for_pi_handshake();
        names::checkpoint(91);
        wr64(sp!(192), flag0);
        let nasid0 = names::node_number_5ac1c();
        let cpu = names::cpu_number();
        names::init_table_entry(nasid0, cpu);
        names::wait_for_pi_handshake();
        let v = names::get_f0();
        names::set_f0(v | 0x800);
        if master!() {
            let n = names::node_number_5ac1c();
            let rec = names::node_board((n << 32).wrapping_add(g!(-30856)), 0);
            wr64(sp!(8), rec);
            if rec == 0 {
                report(6528, s3v, 161, 1);
            }
            if rd32(g!(-30880)) != 0 || rd32(g!(-30688)) & 1 != 0 {
                let w = i16_at(rec + 32) as u64;
                if names::widget_is_plain_if_enabled(w) == 0 {
                    let w = i16_at(rec + 32) as u64;
                    names::midplane_board((w << 32).wrapping_add(0x9200_0000_0000_0000), rec);
                }
            }
            if count as i64 <= 0 {
                let n = names::node_number_5ac1c();
                names::set_hub_entry_halfword(n);
            } else {
                let s4 = rd64(sp!(200));
                names::checkpoint(79);
                let fl = if ((s4 << 13) as i64) < 0 { 16 } else { 0 };
                names::discover_local_widget(rec, mode | fl);
                names::checkpoint(90);
            }
            names::copy_config_blocks(rec);
        }
        names::wait_for_pi_handshake();
        if master!() {
            let sel = rd64(g!(-30912)) as i32 as i64;
            let n = names::node_number_5ac1c();
            let r1 = names::env_lookup(n, pool + 1568, sp!(16), 0, 0);
            let n = names::node_number_5ac1c();
            let r2 = names::env_lookup(n, pool + 1584, sp!(18), 0, 0);
            if sel == 0 {
                if !(r2 < 0 && rd64(g!(-30016)) != 0) {
                    let n = names::node_number_5ac1c();
                    names::fill_cpu_clock(n, 1);
                }
            } else if sel == 1 && !(r1 < 0 && rd64(g!(-30032)) != 0) {
                let n = names::node_number_5ac1c();
                names::fill_cpu_clock(n, 0);
            }
        } else {
            let n = names::node_number_5ac1c();
            let w = rd64(g!(-30912)) as i32 as i64 as u64;
            names::fill_cpu_clock(n, w);
        }
        names::wait_for_pi_handshake();
        let me = names::node_number_5ac1c();
        if master!() && mode != 2 {
            names::console_printf(pool + 6560);
            if names::bte_diag(mode) != 0 {
                let t = names::slot_nibble();
                names::console_printf(pool + 6576, s3v, t);
            }
        }
        names::wait_for_pi_handshake();
        if master!() {
            if mode != 2 {
                let s0 = names::local_link_diag(mode);
                let rec = rd64(sp!(8));
                if rec != 0 {
                    let v = names::first_entry(rec, 2);
                    if v != 0 {
                        wr16(v + 4, s0 as u16);
                    }
                }
            }
            let s2 = blk(me);
            if names::discover_connectivity(s2, mode) != 0 {
                report(6608, s3v, 171, 2);
            }
            names::list_neighbour_mismatches(s2, 0);
        }
        names::wait_for_pi_handshake();
        if master!() {
            let s2 = blk(me);
            let t3 = i32_at(s2 + 8);
            if t3 > 0 {
                let v = i16_at(s2 + 48);
                let mut go = 0;
                if v != -1 && rd8(s2 + ((v as u64) << 9) + 32) == 2 {
                    go = 1;
                }
                if go == 0 && t3 == 2 {
                    go = 2;
                }
                if go == 1 {
                    let n = names::node_number_5ac1c();
                    if names::check_hub_clock_ratio(rd8(s2 + 50) as u64, n, 0) < 0 {
                        names::console_printf(pool + 6656);
                        names::show_failure_leds(181, 2);
                    }
                } else if go == 2 {
                    wr64(g!(-30176), (rd64(g!(-30176)) & !0x3ffu64) | 0x12);
                }
            }
        }
        names::wait_for_pi_handshake();
        if master!() {
            names::elect_master(1);
            let s2 = blk(me);
            let idx = i32_at(s2 + 24) as u64;
            let e = s2.wrapping_add(idx << 9);
            let (t0, a3, a2) = (rd8(e + 43) as u64, rd8(e + 44) as u64, rd64(e + 64));
            names::debug_printf(pool + 6712, idx, a2, a3, t0);
            let idx = i32_at(s2 + 24) as u64;
            let e = s2.wrapping_add(idx << 9);
            names::console_printf(pool + 6760, rd8(e + 44) as u64, rd8(e + 43) as u64);
            names::global_barrier(4418);
            let a3 = rd64(g!(-30608)) | 0xffff;
            wr64(g!(-30608), a3);
            let s4a = pool + 1304;
            let mut s0: u64;
            let mut redo = false;
            if rd32(g!(-30880)) != 0 {
                let n = names::node_number_5ac1c();
                names::env_lookup(n, s4a, sp!(24), pool + 1320, 0);
                s0 = (names::parse_decimal(sp!(24)) as u64);
            } else {
                let v = names::get_f5();
                let r = (names::read_eeprom_byte_after_check(v) as i64);
                s0 = r as u64;
                if r < 0 {
                    redo = true;
                    let n = names::node_number_5ac1c();
                    names::env_lookup(n, s4a, sp!(24), pool + 1320, 0);
                    s0 = (names::parse_decimal(sp!(24)) as u64);
                }
            }
            wr8(s2 + 40, s0 as u8);
            let t0 = (rd64(g!(-30616)) & g!(-29936)) | (s0 << 48);
            wr64(g!(-30616), t0);
            names::global_barrier(4446);
            names::read_neighbour_ports(s2, 0);
            if redo {
                s0 = names::vote_partition_id(s2, 0) as u64;
            }
            if (s0 as i64) < 0 {
                names::console_printf(pool + 6784, rd8(s2 + 44) as u64, rd8(s2 + 43) as u64);
                s0 = 0;
            }
            names::format_string(sp!(24), pool + 368, s0);
            let n = names::node_number_5ac1c();
            names::set_variable(n, s4a, sp!(24), 0);
            wr8(s2 + 40, s0 as u8);
        }
        if master!() {
            let v = names::get_f0();
            let s2 = blk(me);
            let t3 = i32_at(s2 + 8);
            let mut t5 = 0x40_0000 | v;
            if t3 > 0 {
                let mut a0 = s2;
                let mut t2 = 0;
                loop {
                    let kind = rd8(a0 + 32);
                    t2 += 1;
                    if kind == 1 {
                        let t4 = rd32(a0 + 36) as u64;
                        if t4 & 0x1_0000 == 0 {
                            if t4 & 0x80_0000 != 0 {
                                t5 |= 0x10_0000;
                            }
                            if t4 & 0x100_0000 != 0 {
                                t5 |= 0x20_0000;
                            }
                            if t4 & 0x40_0000 != 0 {
                                t5 |= 0x8_0000;
                            }
                            if t4 & 0x800_0000 == 0 {
                                t5 &= !0x40_0000u64;
                            }
                        }
                    }
                    if t2 == t3 {
                        break;
                    }
                    a0 += 512;
                }
            }
            names::set_f0(t5);
        }
        names::flags_scratch_sync(0x78_0000);
        if master!() && rd64(g!(-30608)) & (1 << 55) != 0 {
            let s2 = blk(me);
            let s0 = names::vote_module_number(s2, 0);
            s3v = s0 as u64;
            names::console_printf(pool + 6824, s0 as u64);
            if s0 < 0 {
                report(6864, 0, 177, 2);
            } else {
                let t9 = (rd64(g!(-30608)) & (u64::MAX >> 8)) | ((s0 as u64) << 56);
                wr64(g!(-30608), t9);
                names::set_linked_records_byte(s2, 0, s0 as u64);
                names::format_string(sp!(32), pool + 368, s0 as u64);
                let n = names::node_number_5ac1c();
                let off = if rd32(g!(-30880)) == 0 { 392 } else { 376 };
                names::set_variable(n, pool + off, sp!(32), 0);
                let v = names::get_f5();
                names::write_eeprom_byte_after_check(v, s0 as u64);
            }
        }
        if master!() && names::pi_error_ack() == 0 {
            names::console_printf(pool + 4688);
            names::fatal_reset_entry(0, 253, pool + 4720);
        }
        names::wait_for_pi_handshake();
        if !master!() && names::pi_error_ack() == 0 {
            names::console_printf(pool + 4688);
            names::fatal_reset_entry(0, 253, pool + 4720);
        }
        names::wait_for_pi_handshake();
        names::wait_for_pi_handshake();
        let flag296 = if master!() && rd64(g!(-30920)) & FLAG35 != 0 {
            names::sweep_routers(blk(me));
            1
        } else {
            0
        };
        if option!(FLAG35) {
            names::debug_printf(pool + 6920);
            let s2 = blk(me);
            names::dump_table_4e888(s2, g!(-31048), 0);
            if names::calculate_nasids(s2, 0) < 0 {
                report(6976, s3v, 172, 2);
            }
            let v = names::get_f0();
            let adj: i64;
            if ((v << 10) as i64) < 0 {
                adj = 0;
            } else {
                let n = names::node_number_5ac1c();
                names::env_lookup(n, pool + 7016, sp!(40), pool + 1320, 0);
                let r = names::strtoul(sp!(40), 0, 0);
                adj = r as i16 as i64;
                if adj != 0 {
                    names::console_printf(pool + 7032, adj as u64);
                }
            }
            wr64(sp!(184), s3v);
            let mut s5 = 0i64;
            let mut t3 = i32_at(s2 + 8);
            if t3 > 0 {
                let mut p = s2;
                loop {
                    if rd8(p + 32) == 1 {
                        let v = (i16_at(p + 34) as i32).wrapping_add(adj as i32) as i16;
                        wr16(p + 34, v as u16);
                        if v as i64 >= 64 {
                            let c = names::get_f0();
                            names::set_f0(0x100_0000 | c);
                        }
                        t3 = i32_at(s2 + 8);
                    }
                    s5 += 1;
                    if s5 >= t3 {
                        break;
                    }
                    p += 512;
                }
            }
            names::debug_printf(pool + 7072);
            names::dump_table_4e888(s2, g!(-31048), 0);
            if names::build_routing_tables(s2) < 0 {
                report(7104, s3v, 173, 2);
            }
            if names::distribute_routing_tables() < 0 {
                report(7152, s3v, 174, 2);
            }
            let v = names::get_f0();
            if ((v << 41) as i64) >= 0 {
                let mut t3 = i32_at(s2 + 8);
                if t3 > 0 {
                    let mut i = 0i64;
                    loop {
                        let a3 = s2.wrapping_add((i as u64) << 9);
                        if rd8(a3 + 32) == 1 {
                            let t0 = i16_at(a3 + 34) >> 4;
                            i += 1;
                            if t0 != 0 {
                                names::console_printf(pool + 7200);
                                t3 = i32_at(s2 + 8);
                                let mut s5 = 0i64;
                                if t3 > 0 {
                                    let mut p = s2;
                                    loop {
                                        if rd8(p + 32) == 1 {
                                            if rd32(p + 36) & 0x800_0000 == 0 {
                                                let a2 = rd8(p + 43) as u64;
                                                names::console_printf(pool + 7272, rd8(p + 44) as u64, a2);
                                            }
                                            t3 = i32_at(s2 + 8);
                                        }
                                        s5 += 1;
                                        if s5 >= t3 {
                                            break;
                                        }
                                        p += 512;
                                    }
                                }
                                names::console_printf(pool + 7296);
                                names::show_failure_leds(147, 1);
                                t3 = i32_at(s2 + 8);
                                i = s5 + 1;
                            }
                        } else {
                            i += 1;
                        }
                        if i >= t3 {
                            break;
                        }
                    }
                }
            }
            let a3 = rd64(g!(-30608)) | (1 << 51);
            wr64(sp!(104), a3);
            wr64(g!(-30608), a3);
            let mut t3 = i32_at(s2 + 8);
            if t3 > 0 {
                let mut s5 = 0i64;
                let mut p = s2;
                loop {
                    if rd8(p + 32) == 1 {
                        let t2 = rd32(p + 36);
                        if t2 & 0x1_0000 != 0 && t2 & 0x1000_0000 == 0 {
                            if names::vector_read_register(s2, s5 as u64, 0x60_0108, sp!(104)) < 0 {
                                names::console_printf(pool + 7320);
                            } else {
                                names::vector_write_register(s2, s5 as u64, 0x60_0108, (1 << 51) | rd64(sp!(104)));
                            }
                            t3 = i32_at(s2 + 8);
                        }
                    }
                    s5 += 1;
                    if s5 >= t3 {
                        break;
                    }
                    p += 512;
                }
            }
            if names::set_neighbour_ids() < 0 {
                report(7352, s3v, 175, 2);
            }
        } else if !master!() {
            names::debug_printf(pool + 7464);
        } else {
            names::debug_printf(pool + 7392);
            names::dump_table_4e888(blk(me), g!(-31048), 0);
            let a3 = rd64(g!(-30608)) | (1 << 51);
            wr64(g!(-30608), a3);
            names::debug_printf(pool + 7424);
            if rd64(g!(-30608)) & 0xffff == 0xffff {
                loop {
                    if names::poll_link(sp!(0)) != 0 {
                        break;
                    }
                    names::delay_usec(100_000);
                    if rd64(g!(-30608)) & 0xffff != 0xffff {
                        break;
                    }
                }
            }
        }
        names::wait_for_pi_handshake();
        let mut s0 = rd64(g!(-30608)) as i16 as i64;
        if master!() {
            if s0 < 0 {
                names::console_printf(pool + 7504);
                names::show_failure_leds(176, 2);
                s0 = 0;
            } else {
                names::debug_printf(pool + 7544, s0 as u64);
            }
            names::format_string(sp!(112), pool + 368, s0 as u64);
            let n = names::node_number_5ac1c();
            names::set_variable(n, pool + 7576, sp!(112), 0);
            if option!(FLAG35) {
                names::list_neighbour_mismatches(blk(me), 1);
            }
        } else if s0 < 0 {
            s0 = 0;
        }
        let s0 = s0 as u64;
        names::wait_for_pi_handshake();
        names::lock_bit(10);
        names::debug_printf(pool + 5640);
        names::clear_perf_cnt0_bit(10);
        names::checkpoint(60);
        names::enter_uncached_a();
        names::checkpoint(61);
        names::lock_bit(10);
        names::debug_printf(pool + 7584);
        names::clear_perf_cnt0_bit(10);
        names::lock_bit(10);
        names::debug_printf(pool + 7616);
        names::clear_perf_cnt0_bit(10);
        names::invalidate_secondary_cache();
        names::clear_secondary_cache();
        names::clear_primary_dcache();
        names::icache_clear();
        let v = names::get_f0();
        names::set_f0(v & !2u64);
        if option!(FLAG35) && names::set_neighbour_ports() < 0 {
            report(7664, s3v, 174, 2);
        }
        if master!() {
            names::debug_printf(pool + 7712, s0);
            names::call_table_entry_6();
            names::global_barrier(4908);
        }
        names::wait_for_pi_handshake();
        if !master!() {
            names::spin_delay(8480);
        } else {
            names::spin_delay(4240);
            names::set_port_field(s0);
            names::spin_delay(4240);
        }
        names::wait_for_pi_handshake();
        wr64(sp!(184), s3v);
        if master!() && s0 != 0 {
            let v = names::get_f5();
            let n = names::node_number_5ac1c();
            names::set_f5(v | (n << 32));
            let v = names::get_f5();
            let n = names::node_number_5ac1c();
            names::init_node_context(v, n);
            let a = names::get_f4();
            let n = names::node_number_5ac1c();
            names::set_f4(a | (n << 32));
            names::debug_printf(pool + 7736);
            let c1 = names::node_number_5ac1c();
            let c2 = names::node_number_5ac1c();
            let flag = rd64(sp!(192));
            names::fill_directory(flag, NODE_RAM.wrapping_add(c1 << 32), M_S3 | NODE_RAM.wrapping_add(c2 << 32));
        }
        names::wait_for_pi_handshake();
        let s5 = names::node_number_5ac1c();
        if !master!() && s0 != 0 {
            let v = names::get_f5();
            let n = names::node_number_5ac1c();
            names::set_f5(v | (n << 32));
            let v = names::get_f5();
            let n = names::node_number_5ac1c();
            names::init_node_context(v, n);
            let a = names::get_f4();
            let n = names::node_number_5ac1c();
            names::set_f4(a | (n << 32));
        }
        names::wait_for_pi_handshake();
        names::global_barrier(4981);
        let v = names::get_f0();
        names::set_f0(v | 0x400_0000);
        names::wait_for_pi_handshake();
        names::lock_bit(10);
        names::debug_printf(pool + 7776, s0);
        names::clear_perf_cnt0_bit(10);
        names::checkpoint(62);
        names::enter_uncached_node(s0);
        names::checkpoint(63);
        let fmt = pool + 6296;
        names::lock_bit(10);
        names::debug_printf(fmt);
        names::clear_perf_cnt0_bit(10);
        names::wait_for_pi_handshake();
        if master!() {
            let v = names::get_f0();
            if ((v << 39) as i64) < 0 {
                names::check_node_groups(blk(s5));
            }
            let n = names::node_number_5ac1c();
            names::env_lookup(n, pool + 1472, sp!(120), 0, 0);
            names::copy_cstr(sp!(136), sp!(120));
            names::console_printf(pool + 7816);
            let n = names::node_number_5ac1c();
            if names::test_banks(n, 1, sp!(120), mode) < 0 {
                names::console_printf(pool + 1020);
                let msg = if names::find_char(sp!(120), 48) == 0 {
                    false
                } else if names::find_char(sp!(120), 49) != 0 {
                    true
                } else {
                    names::find_char(sp!(136), 48) == 0
                };
                if msg {
                    names::console_printf(pool + 5416);
                    names::console_printf(pool + 5496);
                    let r = rd64(g!(-30904));
                    names::report_with_local_node(2, pool + 7856, r);
                    names::record_status_code(152);
                }
            }
            names::console_printf(pool + 7912);
            let v = names::get_f0();
            if ((v << 7) as i64) >= 0 {
                let n = names::node_number_5ac1c();
                names::mark_listed(n, sp!(120));
            }
            let n = names::node_number_5ac1c();
            names::drop_empty_banks(n);
        }
        names::wait_for_pi_handshake();
        if master!() && !option!(FLAG35) {
            let s2 = g!(-30584) | (s5 << 32);
            let a1 = i32_at(s2 + 24) as u64;
            if names::vector_read_register(s2, a1, 0x60_0000, sp!(152)) == -1 {
                names::console_printf(pool + 7920);
            } else {
                let a1 = (rd64(sp!(152)) >> 8) & 0x1ff;
                names::update_hub_nasids(s2, g!(-30584) | (a1 << 32));
            }
        }
        if master!() {
            let n = names::node_number_5ac1c();
            names::set_partition_ids(n);
        }
        if option!(FLAG35) {
            let n = names::node_number_5ac1c();
            names::build_node_config(n, mode);
        } else {
            let n = names::node_number_5ac1c();
            names::return_zero(n);
        }
        names::wait_for_pi_handshake();
        if master!() {
            let n = names::node_number_5ac1c();
            names::settle_bank_variables(n);
        }
        names::global_barrier(5108);
        if master!() {
            let s2 = blk(s5);
            let r = names::all_hubs_numbered(s2);
            wr32(sp!(160), r as u32);
            if r != 0 {
                names::read_neighbour_ports(s2, 1);
                names::assign_router_partitions(s2);
                let q = names::check_partitions(s2);
                if q == 0 {
                    let v = names::get_f0();
                    names::set_f0(M_S3 | v);
                    names::mark_entries(s2);
                    names::elect_master(2);
                    let a3 = s2.wrapping_add((i32_at(s2 + 28) as u64) << 9);
                    if rd8(a3 + 40) > 0 {
                        let a2 = rd8(a3 + 43) as u64;
                        names::console_printf(pool + 7960, rd8(a3 + 44) as u64, a2);
                    }
                    names::debug_printf(pool + 7984);
                    names::dump_table_4e888(s2, g!(-31048), 0);
                } else if q == 1 {
                    names::console_printf(pool + 8016, rd8(s2 + 44) as u64, rd8(s2 + 43) as u64);
                    names::console_printf(pool + 8056);
                    names::isolate_excluded_entries(s2);
                    let v = names::read_lladdr();
                    names::write_lladdr((v & !0xf0u64) | 0x0ead_0030);
                }
            }
        }
        names::flags_scratch_sync(M_S3);
        let v = names::get_f0();
        if M_S3 & v != 0 && option!(FLAG35) {
            names::erect_fences(blk(s5));
        }
        if master!() && rd32(sp!(160)) == 0 {
            names::clear_stale_entry_flags(blk(s5));
        }
        if step_on!() && flag296 == 0 {
            names::sweep_routers(blk(s5));
        }
        if step_on!() {
            let s2 = blk(s5);
            names::set_console(s2);
            let a1 = s2.wrapping_add((i32_at(s2 + 28) as u64) << 9);
            names::meta_router_setup(s2, rd8(a1 + 40) as i8 as i64 as u64);
            if names::check_sn_name(s2) < 0 {
                names::console_printf(pool + 8096);
                names::show_failure_leds(178, 1);
            }
        }
        if master!() {
            let n = names::node_number_5ac1c();
            names::update_modules(n, 0);
        }
        names::wait_for_pi_handshake();
        if step_on!() {
            names::debug_printf(pool + 8168);
            names::checkpoint(81);
            let s2 = blk(s5);
            names::mark_headless(s2);
            if names::add_routers(s2, rd8(s2 + 40) as i8 as i64 as u64) == -1 {
                report(8216, rd64(sp!(184)), 159, 1);
            }
            names::debug_printf(pool + 8272);
            names::checkpoint(80);
            if names::link_pass(s2, rd8(s2 + 40) as i8 as i64 as u64) < 0 {
                report(8320, rd64(sp!(184)), 158, 1);
            }
        }
        names::wait_for_pi_handshake();
        if master!() {
            names::read_router_nics();
        }
        names::wait_for_pi_handshake();
        if master!() {
            wr32(sp!(164), names::read_module_nic() as u32);
        }
        names::wait_for_pi_handshake();
        if step_on!() {
            let a0 = blk(s5);
            names::read_meta_router_nic(a0, rd8(a0 + 40) as i8 as i64 as u64);
        }
        names::wait_for_pi_handshake();
        names::lock_bit(10);
        names::debug_printf(pool + 8368);
        names::clear_perf_cnt0_bit(10);
        names::invalidate_secondary_cache();
        names::wait_for_pi_handshake();
        if master!() {
            names::describe_modules(i32_at(sp!(164)) as u64);
        }
        names::wait_for_pi_handshake();
        if step_on!() {
            let v = names::get_f0();
            if ((v << 3) as i64) < 0 {
                let v = names::get_f0();
                if ((v << 44) as i64) >= 0 {
                    names::dump_error_nodes_with_labels();
                } else {
                    names::console_printf(pool + 8392);
                }
            }
        }
        if step_on!() {
            let s2 = blk(s5);
            names::test_node_cpus(s2, rd8(s2 + 40) as i8 as i64 as u64);
            names::set_hub_fences(s2, rd8(s2 + 40) as i8 as i64 as u64);
            names::check_frequencies(s2);
            names::report_hub_status_change(s2);
            names::announce_master(s2);
            names::choose_xbox_nasid(s2);
        }
        if master!() {
            names::note_hub_boards();
        }
        names::global_barrier(5355);
        names::wait_for_pi_handshake();
        if master!() {
            let v0 = rd8(g!(-31096) + 8) as u64;
            let t9 = rd64(g!(-30608));
            let ra = rd8(g!(-31096) + 9) as u64;
            let t9 = (((t9 & g!(-29928)) | (v0 << 24)) & g!(-30304)) | (ra << 32);
            wr64(g!(-30608), t9);
        }
        let v = names::get_f0();
        let on = if M_S3 & v != 0 { option!(M_S4) } else { option!(FLAG35) };
        if on {
            let s2 = blk(s5);
            let mut n = i32_at(s2 + 8);
            if n > 0 {
                let mut t3 = 0i64;
                let mut t2 = s2;
                loop {
                    let k = rd8(t2 + 32);
                    t3 += 1;
                    if k == 1 && 0x1_0000 & rd32(t2 + 36) != 0 {
                        let a3 = rd8(s2 + 40);
                        if rd8(t2 + 40) == a3 {
                            let t4 = i16_at(t2 + 34) as u64;
                            let t4 = t4 << 32;
                            let t1 = g!(-30664).wrapping_add(t4);
                            let t0 = rd64(t1 + 264);
                            let b = g!(-30824).wrapping_add(t4);
                            let t5 = rd32(b + 160) as u64;
                            let t4b = rd32(b + 164) as u64;
                            wr64(t1 + 264, t0 | (t5 << 24) | (t4b << 32));
                            n = i32_at(s2 + 8);
                        }
                    }
                    if t3 >= n {
                        break;
                    }
                    t2 += 512;
                }
            }
        }
        let v = names::get_f0();
        let mut go_5340 = false;
        if M_S4 & v != 0 {
            go_5340 = names::set_fp3_if_nonzero(0) == g!(-31096) + 240 || master!();
        } else {
            let v = names::get_f0();
            if ((v << 42) as i64) >= 0 {
                let v = names::get_f0();
                let on = if M_S3 & v != 0 { option!(M_S4) } else { option!(FLAG35) };
                if on {
                    let v = names::get_f0();
                    if ((v << 1) as i64) < 0 {
                        names::console_printf(pool + 8456, 15);
                        names::load_baseio_prom(pool + 2088, 4, mode);
                    }
                    if count as i64 > 0 {
                        let s0b = pool + 2088;
                        if rd64(g!(-30920)) & (1 << 33) != 0 {
                            #[cfg(feature = "os-type")]
                            crate::ostype::check_entry(blk(s5));
                            // the base I/O monitor is big-endian code: a little-endian start enters the ARC layer in its place
                            #[cfg(all(feature = "nt-handover", target_endian = "little"))]
                            crate::handover::enter_layer();
                            let s2 = if (names::str_compare_unbounded(s0b, s0b) as u64) == 0 { pool + 2096 } else { s0b };
                            if names::local_node_setting() == -1 {
                                names::console_printf(pool + 8992, s2);
                                let a1 = rd32(g!(-30880));
                                names::load_baseio_prom(s0b, if a1 != 0 { 4 } else { 5 }, mode);
                            } else {
                                names::console_printf(pool + 9032, s2);
                                names::load_baseio_prom(s0b, 5, mode);
                            }
                            names::console_printf(pool + 9072);
                        } else {
                            names::console_printf(pool + 8728);
                            let s2 = blk(s5);
                            if names::find_next_console_node(s2, sp!(168), sp!(172), sp!(176)) < 0 {
                                names::console_printf(pool + 8888);
                                names::console_printf(pool + 8944);
                            } else {
                                let a2 = i32_at(sp!(172)) as u64;
                                let a1 = i16_at(sp!(168)) as u64;
                                names::console_printf(pool + 8776, a1, a2);
                                names::console_printf(pool + 8824);
                                names::set_variable(i16_at(sp!(176)) as u64, pool + 4872, pool + 8880, 0);
                                names::delay_usec(2_000_000);
                                names::store_lladdr_per_cpu_record(s2);
                                names::spin_then_store_flag();
                            }
                        }
                    } else {
                        let v = (rd64(g!(-29920)) as i64 >> 12) & 3;
                        if v == 0 {
                            names::console_printf(pool + 8528);
                            names::console_printf(pool + 8568);
                            names::show_failure_leds(167, 1);
                        } else if v == 1 {
                            names::console_printf(pool + 8616);
                            names::console_printf(pool + 8568);
                            names::show_failure_leds(168, 1);
                        } else {
                            names::console_printf(pool + 8664);
                        }
                    }
                    go_5340 = true;
                }
            } else {
                let v = names::get_f0();
                go_5340 = if M_S3 & v != 0 { option!(M_S4) } else { option!(FLAG35) };
            }
        }
        if go_5340 {
            names::fatal_reset_entry(-2i64 as u64, 0, pool + 9096);
        }
        names::lock_bit(10);
        let a1 = if master!() { pool + 912 } else { pool + 920 };
        names::console_printf(pool + 9120, a1);
        names::clear_perf_cnt0_bit(10);
        let f: extern "C" fn() = core::mem::transmute(0xffff_ffff_bfc0_0010u64);
        f();
    }
}

/// 0x54888: copies 16 bytes from `src` to the status block at flash 0xdddd0 + 0x7098.
#[inline(never)]
#[unsafe(export_name = "rb_fn_54888")]
#[unsafe(link_section = ".text.ovf.fn_54888")]
pub unsafe extern "C" fn copy_status_block(src: u64) -> u64 {
    unsafe { core::hint::black_box(names::move_bytes(0xc000_0000_1fcd_ddd0 + 0x7098, src, 16)) }
}

/// 0x54d54: copies 0x200 bytes from the PROM's table at 0xa800000000104400 to this node's
/// window at 0x9600000001bd0000.
#[inline(never)]
#[unsafe(export_name = "rb_fn_54d54")]
#[unsafe(link_section = ".text.ovf.fn_54d54")]
pub unsafe extern "C" fn copy_table_to_node() -> u64 {
    unsafe {
        let node = names::node_number_5ac1c() << 32;
        core::hint::black_box(names::move_bytes(node | 0x9600_0000_01bd_0000, 0xa800_0000_0010_4400, 0x200))
    }
}

/// 0x54e84: runs the routine at word 6 of the call table, when there is one, and returns its result;
/// else 0. The callee sees the caller's argument registers untouched.
#[unsafe(naked)]
#[unsafe(export_name = "rb_fn_54e84")]
#[unsafe(link_section = ".text.fn_54e84")]
pub unsafe extern "C" fn call_table_entry_6() -> u64 {
    naked_asm!(
        ".set push\n .set noreorder\n .set noat",
        "daddiu $sp, $sp, -0x10",
        "sd $ra, 0($sp)",
        "jal fn_03f98",
        "nop",
        "ld $1, 0x30($2)",
        "bnez $1, 2f",
        "move $6, $0",
        "1: ld $ra, 0($sp)",
        "move $2, $6",
        "jr $ra",
        "daddiu $sp, $sp, 0x10",
        "2: jal fn_03f98",
        "nop",
        "ld $2, 0x30($2)",
        "jalr $2",
        "nop",
        "b 1b",
        "move $6, $2",
        ".set pop",
    )
}

/// 0x55738: copies the PROM image to the node's RAM at 0x1a00000 and, unless `mode` is 2, verifies the
/// copy (read-back, then the byte sum of the copy and of the original). Returns 0, or -1 on failure.
#[unsafe(export_name = "rb_fn_55738")]
#[unsafe(link_section = ".text.ovf.fn_55738")]
#[inline(never)]
pub unsafe extern "C" fn copy_prom_to_ram(mode: u64) -> i64 {
    unsafe {
        let mut jmp = MaybeUninit::<[u64; 17]>::uninit();
        let nasid = names::node_number_5ac1c() as i16 as i64 as u64;
        let node = nasid << 32;
        let directory_hi = (rd64(got!(GOT_MD_WINDOW).wrapping_add(node) + MD_MEMORY_CONFIG) & 0x1000_0000 != 0) as u64;
        let src = if names::node_number_5ac1c() == nasid { got!(GOT_PROM_SRC_LOCAL) } else { got!(GOT_PROM_SRC_REMOTE).wrapping_add(node) };
        // A little-endian CPU sees the flash as the image only in the reset window, uncached attribute 3; SGI's 0x10000000 alias reads the stored order.
        #[cfg(target_endian = "little")]
        let src = src & !0x3fff_ffff | 0x0600_0000_1fc0_0000;
        let pool = got!(GOT_POOL_A);
        let len = got!(GOT_PROM_END).wrapping_sub(got!(GOT_PROM_BASE));
        let ram = node | got!(GOT_RAM_ALIAS);
        if names::prepare_destination(pool + A_PROM_TEXT_DATA, ram, len.wrapping_add(4095) & !4095, directory_hi, mode) < 0 {
            return -1;
        }
        names::debug_printf(pool + A_COPY_TRACE, src, ram, len);
        names::copy_blocks(src, ram, len);
        if mode != 2 {
            names::debug_printf(pool + A_VERIFYING, 0, 0, 0);
            if names::compare_blocks(src, ram, len, jmp.as_mut_ptr() as u64) < 0 {
                names::show_link_state(jmp.as_mut_ptr() as u64, 0, 0);
                return -1;
            }
            names::debug_printf(pool + A_CHECKSUM_RAM, ram, len, 0);
            let sum = names::byte_sum(ram, len);
            if sum & 0xff != 0 {
                names::console_printf(pool + A_RAM_SUM_BAD, sum & 0xff, sum);
                names::console_printf(pool + A_CHECKSUM_PROM, src, len);
                let sum = names::byte_sum(src, len);
                if sum & 0xff == 0 {
                    names::report_diag_failure(pool + A_CHECKSUM_TAG, 41, pool + A_PROM_SUM_ZERO);
                } else {
                    names::report_diag_failure(pool + A_CHECKSUM_TAG, 40, pool + A_PROM_SUM_BAD);
                    names::console_printf(pool + A_PROM_SUM_BAD2, sum & 0xff, sum);
                }
                return -1;
            }
        }
        names::debug_printf(pool + A_DONE, 0, 0, 0);
        0
    }
}

/// 0x57384: reports progress `code` through fn_5ab14 and, when fn_585a8 says so and IIO scratch
/// bit 21 is clear, passes it on to fn_3bc04 with the slot nibble.
#[unsafe(export_name = "rb_fn_57384")]
#[unsafe(link_section = ".text.ovf.fn_57384")]
#[inline(never)]
pub unsafe extern "C" fn checkpoint(code: u64) {
    unsafe {
        names::set_led(code);
        if names::cpu_is_master() != 0 && ((rd64(slot!(S_IIO_SCRATCH0)) << 42) as i64) >= 0 {
            names::display_hex_byte(crate::klconfig::slot_nibble(), code);
        }
    }
}

/// 0x55918: `(code)`: stores `code` in this processor's and the other's status slot (+0x108 of the table) and on the LEDs, clears a
/// word, sets bits 47:46 of the flag word and zeroes the table's words at +0x50 and +0x58. Overflow: 4 bytes over SGI's size.
#[inline(never)]
#[unsafe(export_name = "rb_fn_55918")]
#[unsafe(link_section = ".text.ovf.fn_55918")]
pub unsafe extern "C" fn record_status_code(code: u64) {
    unsafe {
        let cpu = g!(-30912);
        let table = g!(-30576);
        wr64(table + rd64(cpu) * 8 + 0x108, code);
        names::set_led(code);
        let t = { let mut t = table; asm!("/* {0} */", inout(reg) t, options(nostack)); t };
        wr64(t + (rd64(cpu) == 0) as u64 * 8 + 0x108, code);
        names::set_led(code);
        wr64(g!(-30616), 0);
        let flags = g!(-30608);
        wr64(flags, rd64(flags) | 0xc000_0000_0000);
        wr64(table + if rd64(cpu) != 0 { 0x50 } else { 0x58 }, 0);
        wr64(table + if rd64(cpu) == 0 { 0x50 } else { 0x58 }, 0);
    }
}

/// 0x57474: saves the $f0 flag word in MD_PERF_CNT2..5 while fn_585a8 is non-zero, and merges the
/// `mask` bits back into $f0 once it is zero.
#[unsafe(export_name = "rb_fn_57474")]
#[unsafe(link_section = ".text.ovf.fn_57474")]
#[inline(never)]
pub unsafe extern "C" fn flags_scratch_sync(mask: u64) {
    unsafe {
        let f0 = names::get_f0();
        if names::cpu_is_master() != 0 {
            wr64(slot!(S_MD_PERF_CNT2), f0 >> 60);
            wr64(slot!(S_MD_PERF_CNT3), f0 >> 40);
            wr64(slot!(S_MD_PERF_CNT4), f0 >> 20);
            wr64(slot!(S_MD_PERF_CNT5), f0);
        }
        names::wait_for_pi_handshake();
        if names::cpu_is_master() != 0 {
            return;
        }
        const M: u64 = 0xf_ffff;
        let c5 = rd64(slot!(S_MD_PERF_CNT5));
        let c4 = rd64(slot!(S_MD_PERF_CNT4));
        let c2 = rd64(slot!(S_MD_PERF_CNT2));
        let c3 = rd64(slot!(S_MD_PERF_CNT3));
        let saved = (c2 << 60) | ((c3 & M) << 40) | ((c4 & M) << 20) | (c5 & M);
        names::set_f0((names::get_f0() & !mask) | (mask & saved));
    }
}

/// 0x57e78: act on the DisableA / DisableB variables and the EarlyInitCnt counters. A CPU that its
/// variable disables (or, for a count of 1000 or more, one whose count says it keeps failing early
/// start-up) is switched off: its enable register is cleared and its bit set in the IIO scratch register.
/// A hub with neither CPU present clears the NI scratch register.
#[inline(never)]
#[unsafe(export_name = "rb_fn_57e78")]
#[unsafe(link_section = ".text.ovf.fn_57e78")]
pub unsafe extern "C" fn apply_cpu_disable_vars() {
    // Frame offsets: two value buffers, two count texts, two counts.
    const A: u64 = 0;
    const B: u64 = 64;
    const TEXT_A: u64 = 128;
    const TEXT_B: u64 = 136;
    const COUNT_A: u64 = 144;
    const COUNT_B: u64 = 152;
    unsafe {
        sgi_frame!(160);
        let cpu = names::cpu_number();
        let mut a_on = (crate::environment::env_lookup(names::node_number_5ac1c(), got_m!(GOT_STR) + STR_DISABLE_A, fb!() + A, 0, 0) >= 0) as u64;
        let mut b_on = (crate::environment::env_lookup(names::node_number_5ac1c(), got_m!(GOT_STR) + STR_DISABLE_B, fb!() + B, 0, 0) >= 0) as u64;
        crate::environment::env_lookup(names::node_number_5ac1c(), got_m!(GOT_STR) + STR_EARLY_INIT_CNT_A, fb!() + TEXT_A, got_m!(GOT_STR) + STR_ZERO, 0);
        crate::environment::env_lookup(names::node_number_5ac1c(), got_m!(GOT_STR) + STR_EARLY_INIT_CNT_B, fb!() + TEXT_B, got_m!(GOT_STR) + STR_ZERO, 0);
        wr64(fb!() + COUNT_A, (names::parse_decimal(fb!() + TEXT_A) as u64));
        wr64(fb!() + COUNT_B, (names::parse_decimal(fb!() + TEXT_B) as u64));
        // A value "NN:MM" is cut at the colon; a first field that reads as 32 keeps the variable's
        // effect only while the count stays under 1000.
        let colon = names::find_char(fb!() + A, 58);
        if colon != 0 {
            wr8(colon, 0);
            a_on &= if (names::parse_decimal(fb!() + A) as u64) != 32 {
                1
            } else if (names::parse_decimal(fb!() + A) as u64) != 32 || (rd64(fb!() + COUNT_A) as i64) < 1000 {
                0
            } else {
                1
            };
        }
        let colon = names::find_char(fb!() + B, 58);
        if colon != 0 {
            wr8(colon, 0);
            b_on &= if (names::parse_decimal(fb!() + B) as u64) != 32 {
                1
            } else if (names::parse_decimal(fb!() + B) as u64) != 32 || (rd64(fb!() + COUNT_B) as i64) < 1000 {
                0
            } else {
                1
            };
        }
        let clear_ni = if a_on != 0 {
            b_on != 0 || rd64(got_m!(GOT_PI_CPU_PRESENT_B)) == 0
        } else {
            b_on != 0 && rd64(got_m!(GOT_PI_CPU_PRESENT_A)) == 0
        };
        if clear_ni {
            wr64(got_m!(GOT_NI_SCRATCH0), 0);
        }
        crate::hub::wait_for_pi_handshake();
        if (a_on != 0 && cpu == 0) || (b_on != 0 && cpu != 0) {
            let n = rd64(got_m!(GOT_PI_CPU_NUM));
            wr64(got_m!(GOT_PI_BASE) + (n << 3) + PI_PROGRESS, 154);
            names::set_led(154);
            let (bit, enable) = if cpu == 0 {
                (SCR_CPU_B_OFF, got_m!(GOT_PI_CPU_ENABLE_A))
            } else {
                (SCR_CPU_A_OFF, got_m!(GOT_PI_CPU_ENABLE_B))
            };
            let scratch = got_m!(GOT_IIO_SCRATCH0);
            let v = rd64(scratch) & !bit;
            wr64(scratch, v);
            wr64(enable, 0);
        }
        names::spin_delay(200);
        sgi_frame_end!(160);
    }
}

/// 0x580e8: fold the node's two module-id bytes into the boot flags. `rec` is a 16-byte module record
/// (bytes 5 and 6 are used) or 0 to ask the context's driver. The flags' top two bytes become the first
/// id byte and the second xor the low byte of the driver's reply; bit 17 and, when either id is nonzero,
/// bit 23 are set.
#[inline(never)]
#[unsafe(export_name = "rb_fn_580e8")]
#[unsafe(link_section = ".text.ovf.fn_580e8")]
pub unsafe extern "C" fn fold_module_id_into_flags(rec: u64) {
    const REC: u64 = 8;
    unsafe {
        sgi_frame!(16);
        wr64(fb!() + REC, rec);
        let ctx = names::get_f5();
        let rec = rd64(fb!() + REC);
        if rec != 0 {
            wr8(fb!(), rd8(rec + 5));
            wr8(fb!() + 1, rd8(rec + 6));
        } else if names::write_device_pair(ctx, fb!(), fb!() + 1) < 0 {
            wr8(fb!(), 0);
            wr8(fb!() + 1, 0);
        }
        let reply = names::read_rsw(ctx);
        wr64(fb!() + REC, reply as u64);
        if reply >= 0 {
            let flags = names::get_f0();
            let id0 = rd8(fb!()) as u64;
            let id1 = rd8(fb!() + 1) as u64;
            let bit23 = if id0 | id1 != 0 { 0x80_0000 } else { 0 };
            names::set_f0(bit23 | (flags & 0x0000_ffff_ffff_ffff) | id0 << 56 | (id1 ^ (rd64(fb!() + REC) & 0xff)) << 48 | 0x2_0000);
        }
        sgi_frame_end!(16);
    }
}

/// 0x58438: clear the 632-byte node context at `ctx` and give it its node number and two defaults.
#[inline(never)]
#[unsafe(export_name = "rb_fn_58438")]
#[unsafe(link_section = ".text.ovf.fn_58438")]
pub unsafe extern "C" fn init_node_context(ctx: u64, nasid: u64) {
    unsafe {
        sgi_frame!(16);
        wr64(fb!(), nasid);
        names::bzero(ctx, 632);
        wr32(ctx + 436, 1);
        wr32(ctx + 432, -1i32 as u32);
        wr16(ctx, rd64(fb!()) as u16);
        sgi_frame_end!(16);
    }
}

/// 0x5878c: record progress code 36, then wait for the other CPU on the hub to do the same. When the
/// other CPU is missing or never answers (200,000 reads), switch it off: clear its enable register and
/// set its bit in the IIO scratch register. Returns what the other CPU's progress word held, or 0.
#[inline(never)]
#[unsafe(export_name = "rb_fn_5878c")]
#[unsafe(link_section = ".text.ovf.fn_5878c")]
pub unsafe extern "C" fn sync_with_peer_cpu() -> u64 {
    unsafe {
        let n = rd64(got_m!(GOT_PI_CPU_NUM));
        wr64(got_m!(GOT_PI_BASE) + (n << 3) + PI_PROGRESS, 36);
        names::set_led(36);
        let cpu = names::cpu_number();
        let mut result = 0;
        let mut peer_answered = false;
        if rd64(got_m!(GOT_PI_CPU_PRESENT_A)) != 0 && rd64(got_m!(GOT_PI_CPU_PRESENT_B)) != 0 {
            let (own, peer) = if cpu == 0 {
                (got_m!(GOT_PI_RT_COMPARE_A), got_m!(GOT_PI_RT_COMPARE_B))
            } else {
                (got_m!(GOT_PI_RT_COMPARE_B), got_m!(GOT_PI_RT_COMPARE_A))
            };
            if rd64(own) != 36 {
                names::show_failure_leds(145, 4);
            }
            let mut i = 0;
            while i != 200_000 {
                if rd64(peer) == 36 {
                    peer_answered = true;
                    break;
                }
                i += 1;
            }
            if !peer_answered {
                result = sext32(rd64(peer));
            }
        }
        if peer_answered {
            if cpu == 0 {
                let scratch = got_m!(GOT_IIO_SCRATCH0);
                wr64(scratch, rd64(scratch) | SCR_CPU_B_OFF);
                wr64(scratch, rd64(scratch) | SCR_CPU_A_OFF);
            } else {
                names::delay_usec(1000);
            }
            return 0;
        }
        let (enable, bit) = if cpu != 0 { (80, SCR_CPU_A_OFF) } else { (88, SCR_CPU_B_OFF) };
        wr64(got_m!(GOT_PI_BASE) + enable, 0);
        let scratch = got_m!(GOT_IIO_SCRATCH0);
        wr64(scratch, rd64(scratch) | bit);
        result
    }
}

/// 0x58b30: when `v` is nonzero make it the value held in FP register 3, and return that register.
#[inline(never)]
#[unsafe(export_name = "rb_fn_58b30")]
#[unsafe(link_section = ".text.fn_58b30")]
pub unsafe extern "C" fn set_fp3_if_nonzero(v: u64) -> u64 {
    if v != 0 {
        unsafe { names::set_f3(v) };
    }
    unsafe { names::get_f3() }
}

// Entered by a jump from the prologue and left by a jump to `main_post`, which ends in SGI's epilogue.
#[inline(never)]
#[unsafe(export_name = "rb_fn_58c3c_body")]
#[unsafe(link_section = ".text.ovf.fn_58c3c")]
unsafe extern "C" fn main_body() -> ! {
    use crate::hw::frame::{rd32, rd64, wr32, wr32c, wr64, wr64c};
    unsafe {

        // Progress word 13 (before the progress call), then the DisableIO variable.
        let n = rd64(got_main!(GOT_PI_CPU_NUM));
        wr64c::<13>(got_main!(GOT_PI_BASE) + (n << 3) + PI_PROGRESS_main);
        c!(names::set_led, 13);
        let nasid = c!(names::node_number_5ac1c);
        if (c!(names::env_lookup, nasid, s!(S_DISABLE_IO), 0, 0, 0) as i64) >= 0 {
            iio_or!(k_main!(IIO_NO_IO));
        }
        c!(names::set_fp3_if_nonzero, got_main!(GOT_TABLE) + 24);
        // The PROM's own state words; the real-time counter must then move across a short spin.
        wr64c::<0>(got_main!(GOT_MD_210000));
        wr64c::<0>(got_main!(GOT_MD_210010));
        wr64c::<0>(got_main!(GOT_MD_210018));
        wr64c::<0>(got_main!(GOT_MD_210020));
        wr64c::<0>(got_main!(GOT_MD_210028));
        wr64c::<0>(got_main!(GOT_MD_210030));
        wr64c::<0>(got_main!(GOT_MD_210038));
        st64!(V_TMPA, c!(names::usec_now));
        c!(names::spin_delay, 500);
        let now = c!(names::usec_now);
        if ld64!(V_TMPA) >= now {
            let v = c!(names::error_code_text, 161);
            cs!(names::report_diag_failure, S_RT_CLOCK_TEST, k_main!(161), v);
            c!(names::show_failure_leds, 135, k_main!(4));
        }

        // Meet the other CPU, then the master reaches the other node's console register pair.
        let peer = c!(names::sync_with_peer_cpu);
        st64!(V_PEER, peer);
        c!(names::set_led, 40);
        c!(names::wait_for_pi_handshake);
        c!(names::set_led, 56);
        let n = rd64(got_main!(GOT_PI_CPU_NUM));
        wr64c::<0>(got_main!(GOT_PI_BASE) + (n << 3) + PI_PROGRESS_main);
        c!(names::set_led, 0);
        if c!(names::cpu_is_master) != 0 {
            c!(names::set_led, 76);
            let a = c!(names::node_number_5ac1c);
            c!(names::init_remote_register_pair, a);
            let b = c!(names::node_number_5ac1c);
            c!(names::wait_remote_byte_change, b, k_main!(5_000_000));
            c!(names::set_led, 77);
        }
        c!(names::wait_for_pi_handshake);

        // Node context, the callback walk, the ID bytes and the display names.
        c!(names::set_f5, got_main!(GOT_CTX));
        st64!(V_TMPA, c!(names::node_number_5ac1c));
        let ctx = c!(names::get_f5);
        c!(names::init_node_context, ctx, ld64!(V_TMPA));
        let ctx = c!(names::get_f5);
        c!(names::for_each_node_entry, ctx, got_main!(GOT_ENTRY_CB), 0);
        wr64(got_main!(GOT_NI_0X10), k_main!(-2i64));
        let nasid = c!(names::node_number_5ac1c);
        c!(names::read_module_id_bytes, nasid, fr!(F_ID));
        wr64(got_main!(GOT_NI_0X10), k_main!(1));
        if c!(names::cpu_is_master) != 0 {
            let ctx = c!(names::get_f5);
            c!(names::set_display_name, ctx, s!(S_BLANK8));
        }
        if c!(names::cpu_is_master) != 0 {
            let slot = ld8!(F_ID_SLOT);
            let module = ld8!(F_ID_MODULE);
            c!(names::format_string, fr!(F_NAME), s!(S_NAME_FMT), slot, module);
            let ctx = c!(names::get_f5);
            c!(names::set_display_name, ctx, fr!(F_NAME));
        }
        c!(names::fold_module_id_into_flags, fr!(F_ID));

        // Boot flag bit 17 selects IIO scratch bit 32; unless flag bit 56 is set, the disable variables.
        let f = c!(names::get_f0);
        let v = if (shl32!(f, 14) as i64) >= 0 { rd64(got_main!(GOT_IIO_SCRATCH)) & got_main!(GOT_CLEAR_BIT32) } else { rd64(got_main!(GOT_IIO_SCRATCH)) | k_main!(IIO_BIT32) };
        wr64(got_main!(GOT_IIO_SCRATCH), v);
        let f = c!(names::get_f0);
        if (shl!(f, 7) as i64) >= 0 {
            c!(names::apply_cpu_disable_vars);
        }

        // The module number: the ID byte, the Origin200Module / LastModule variable or, for a slave, the
        // master's copy in NI scratch register 1.
        if c!(names::cpu_is_master) != 0 {
            let machine = rd32(got_main!(GOT_PROM_090));
            let module = ld8!(F_ID_MODULE);
            if machine == 0 {
                st32!(F_NO_MODULE, (module == 0) as u32);
                if module == 0 {
                    let nasid = c!(names::node_number_5ac1c);
                    let name = if rd32(got_main!(GOT_PROM_090)) == 0 { k_main!(S_LAST_MODULE_VAR) } else { k_main!(S_MODULE_VAR) };
                    c!(names::env_lookup, nasid, s!(name), fr!(F_MODBUF_B), s!(S_ZERO), 0);
                    let m = c!(names::strtoul, fr!(F_MODBUF_B), 0, 0);
                    st32!(F_MODNUM, m as u32);
                } else {
                    st32!(F_MODNUM, module as u32);
                }
            } else {
                st32!(F_NO_MODULE, 0);
                let nasid = c!(names::node_number_5ac1c);
                let name = if rd32(got_main!(GOT_PROM_090)) == 0 { k_main!(S_LAST_MODULE_VAR) } else { k_main!(S_MODULE_VAR) };
                c!(names::env_lookup, nasid, s!(name), fr!(F_MODBUF_A), s!(S_ZERO), 0);
                let m = c!(names::strtoul, fr!(F_MODBUF_A), 0, 0);
                st32!(F_MODNUM, m as u32);
            }
        }

        // The ID device's record, the DIP-switch menu (unless flag bit 17), the boot flags.
        if c!(names::cpu_is_master) != 0 {
            let ctx = c!(names::get_f5);
            if (c!(names::env_hex_setting, ctx) as i64) > 0 {
                let f = c!(names::get_f0);
                c!(names::set_f0, f | k_main!(0x8_0000));
            }
        }
        c!(names::console_select_by_spec, fr!(F_REC), s!(S_JEN), 0, 0, fr!(F_ID));
        c!(names::wait_for_pi_handshake);
        if c!(names::cpu_is_master) != 0 {
            let f = c!(names::get_f0);
            if f & k_main!(0x2_0000) == 0 {
                cs!(names::console_printf, S_DIP_HELP_A);
                cs!(names::console_printf, S_DIP_HELP_B);
                cs!(names::console_printf, S_DIP_HELP_C);
                cs!(names::console_printf, S_DIP_HELP_D);
                cs!(names::console_printf, S_DIP_PROMPT);
                c!(names::read_edited_line, fr!(F_DIP_TEXT), k_main!(5), k_main!(5_000_000), s!(S_DIP_DEFAULT));
                st64!(V_TMPA, c!(names::get_f0));
                let dips = c!(names::strtoul, fr!(F_DIP_TEXT), 0, k_main!(16));
                c!(names::set_f0, k_main!(0x2_0000) | ld64!(V_TMPA) | dips << 48);
            }
        }
        c!(names::flags_scratch_sync, got_main!(GOT_BOOT_MASK));
        let f = c!(names::get_f0);
        if (shl!(f, 1) as i64) < 0 {
            cs!(names::console_printf, S_DIP_SET, k_main!(15));
            iio_or!(k_main!(IIO_NO_IO));
        }
        let f = c!(names::get_f0);
        c!(names::set_f0_bit16, (f >> 50) & 1);

        // The Hub memory configuration, from the PROM's data words.
        const CACHE_ERR_SIGNATURE: u64 = 0x0ead_0000;
        const CACHE_ERR_MASK: u64 = 0x0fff_0000;
        if c!(names::cpu_is_master) != 0 {
            wr64c::<0>(got_main!(GOT_PI_ERR_STACK_B));
            st64!(V_ERR, sext32_main(rd64(got_main!(GOT_PI_ERR_STACK_A))));
            c!(names::write_lladdr, ld64!(V_ERR));
            let err = ld64!(V_ERR);
            if err & k_main!(CACHE_ERR_MASK) == k_main!(CACHE_ERR_SIGNATURE) && err & 0x100 != 0 {
                c!(names::set_discovery_flags, 2);
            }
            c!(names::checkpoint, 14);
            let mut a0 = sext32_main(rd32(got_main!(GOT_PROM_09C)) as u64);
            if a0 == 0 {
                a0 = 1;
            }
            let cfg = rd64(got_main!(GOT_MD_CONFIG));
            let w8c = rd32(got_main!(GOT_PROM_08C)) as u64;
            let w88 = rd32(got_main!(GOT_PROM_088));
            let mut cfg = (cfg & got_main!(GOT_MD_CONFIG_KEEP)) | a0 << 44 | w8c << 49 | k_main!(5u64 << 35);
            if w88 == 0 {
                cfg |= k_main!(MD_BIT29);
            }
            wr64(got_main!(GOT_MD_CONFIG), cfg);
            c!(names::checkpoint, 15);
            c!(names::hub_node_init);
            c!(names::checkpoint, 87);
            c!(names::hub_clear_errors);
            c!(names::checkpoint, 88);
            c!(names::pi_error_setup, 63, k_main!(1), k_main!(1));
            c!(names::checkpoint, 89);
        }
        if c!(names::cpu_is_master) != 0 {
            c!(names::ni_reset_state, got_main!(GOT_PI_CRB_SFACTOR));
            let slot = ld8!(F_ID_SLOT);
            if slot > 0 && slot < 64 {
                let nasid = c!(names::node_number_5ac1c);
                if (c!(names::env_lookup, nasid, s!(S_NO_PF_WAR), 0, 0, 0) as i64) < 0 {
                    c!(names::llp_pfail_workaround, 8);
                }
            }
        }
        wr64(got_main!(GOT_MD_B0), k_main!(1u64 << 62));
        wr64(got_main!(GOT_MD_B8), k_main!(1u64 << 62));
        wr64c::<8192>(got_main!(GOT_PI_CRB_SFACTOR));
        c!(names::wait_for_pi_handshake);
        // flag7: the cache-error word shows the previous run died with the cache-error signature.
        let v = c!(names::read_lladdr);
        st64!(V_FLAG7, (v & k_main!(CACHE_ERR_MASK) == k_main!(CACHE_ERR_SIGNATURE) && v & 0x100 != 0) as u64);
        c!(names::write_lladdr, v & k_main!(!0x100u64));

        // The I/O scan (master only, unless I/O discovery is off); a slave takes the result from its frame.
        st64!(V_IO, 0);
        if c!(names::cpu_is_master) != 0 {
            if rd64(got_main!(GOT_IIO_SCRATCH)) & k_main!(IIO_NO_IO) == 0 {
                c!(names::checkpoint, 82);
                cs!(names::console_printf, S_BOOT_START);
                st64!(V_IO, c!(names::node_link_bringup, got_main!(GOT_PI_BASE)));
                if (ld64!(V_IO) as i64) < 0 {
                    c!(names::show_failure_leds, 160, k_main!(1));
                }
                c!(names::checkpoint, 86);
            }
        } else {
            st64!(V_IO, ld32!(F_IO_WORD));
        }
        c!(names::wait_for_pi_handshake);
        if c!(names::cpu_is_master) != 0 && (ld64!(V_IO) as i64) > 0 {
            c!(names::checkpoint, 83);
            let f1 = c!(names::get_f0);
            st64!(V_TMPA, if (shl!(f1, 13) as i64) >= 0 { 0 } else { k_main!(16) });
            let f2 = c!(names::get_f0);
            st64!(V_TMPA, ld64!(V_TMPA) | (f2 >> 49) & 1);
            let f3 = c!(names::get_f0);
            st64!(V_TMPA, sext32_main(ld64!(V_TMPA) | ((f3 >> 48) & 1) << 1));
            let nasid = c!(names::node_number_5ac1c);
            c!(names::xtalk_probe_widget, nasid, ld64!(V_TMPA), 0);
            let f4 = c!(names::get_f0);
            st64!(V_TMPB, c!(names::uart_attach, fr!(F_REC), ld64!(V_TMPA), (f4 >> 58) & 1, ld32!(F_MODNUM), 0));
            c!(names::checkpoint, 84);
            if (ld64!(V_TMPB) as i64) >= 0 {
                iio_or!(k_main!(IIO_IO_FOUND));
                c!(names::ioc3_uart_setup, fr!(F_REC));
            }
        }
        c!(names::wait_for_pi_handshake);
        let f = c!(names::get_f0);
        c!(names::console_select_by_spec, fr!(F_REC), s!(S_JIEN), (f >> 58) & 1, 0, fr!(F_ID));
        c!(names::wait_for_pi_handshake);

        // The banner and the CPU lines.
        if c!(names::cpu_is_master) != 0 {
            let version = rd64(got_main!(GOT_TABLE));
            cs!(names::console_printf, S_BANNER, version);
            let rev = c!(names::read_cp0_register, 15);
            cs!(names::debug_printf, S_MASTER_CPU, rev);
        }
        c!(names::wait_for_pi_handshake);
        if c!(names::cpu_is_master) == 0 {
            let rev = c!(names::read_cp0_register, 15);
            cs!(names::debug_printf, S_SLAVE_CPU, rev);
        }
        c!(names::wait_for_pi_handshake);

        // The master's report: PROM and BSS lengths, hub clock, Hub IO status, revision, error PC, the
        // other CPU's last LEDs.
        if c!(names::cpu_is_master) != 0 {
            let prom_end = got_main!(GOT_PROM_END_main);
            let a1 = prom_end - got_main!(GOT_FLASH_BASE);
            let a2 = got_main!(GOT_BSS_END) - prom_end;
            let a3 = sext32_main(rd32(got_main!(GOT_PROM_098)) as u64);
            cs!(names::debug_printf, S_PROM_LENGTHS, a1, a2, a3);
            let hz = rd64(got_main!(GOT_PROM_078));
            let (mhz, hz_frac) = div_million(hz);
            cs!(names::debug_printf, S_HUB_CLOCK, mhz, hz_frac);
            let ilcsr = rd64(got_main!(GOT_IIO_ILCSR));
            cs!(names::debug_printf, S_HUB_IO, ld64!(V_IO), ilcsr);
            let rev = c!(names::slot_nibble);
            let hub_rev = ((rd64(got_main!(GOT_NI_STATUS)) as i64) >> 4) as u64 & 0xf;
            let who = if ld32!(F_NO_MODULE) == 0 { s!(k_main!(S_MSC)) } else { s!(k_main!(S_PROM_BACKUP)) };
            cs!(names::debug_printf, S_HUB_REV, hub_rev, ld32!(F_MODNUM), who, rev);
            st64!(V_TMPA, c!(names::read_cp0_register, 30));
            let b = c!(names::read_cp0_register, 30);
            cs!(names::debug_printf, S_ERR_EPC, ld64!(V_TMPA), b);
            if (ld64!(V_PEER) as i64) > 0 {
                let v = c!(names::error_code_text, 30);
                cs!(names::report_diag_failure, S_PEER_PLED, k_main!(30), v);
                cs!(names::debug_printf, S_PEER_DIED, ld64!(V_PEER));
            }
        }
        c!(names::wait_for_pi_handshake);
        if c!(names::cpu_is_master) != 0 {
            cs!(names::debug_printf, S_CONFIG_MEM);
            let nasid = c!(names::node_number_5ac1c);
            let hz = rd64(got_main!(GOT_PROM_078));
            c!(names::md_refresh_setup, nasid, hz);
            c!(names::probe_memory_banks, 0, fr!(F_STATUS));
        }
        c!(names::wait_for_pi_handshake);

        // The diagnostic level, DIP-switch reports and the secondary-cache test level, from the flags.
        st64!(V_MD28, (rd64(got_main!(GOT_MD_CONFIG)) & k_main!(0x1000_0000) != 0) as u64);
        let fa = c!(names::get_f0);
        st64!(V_LVL, (fa >> 49) & 1);
        let fb = c!(names::get_f0);
        st64!(V_LVL, sext32_main(ld64!(V_LVL) | ((fb >> 48) & 1) << 1));
        let fc = c!(names::get_f0);
        st64!(V_LVL2, (fc >> 52) & 1);
        let fd = c!(names::get_f0);
        st64!(V_LVL2, sext32_main(ld64!(V_LVL2) | ((fd >> 51) & 1) << 1));
        if eqi!(ld64!(V_LVL), 3) {
            let f = c!(names::get_f0);
            c!(names::set_f0, f | 0x80);
            if c!(names::cpu_is_master) != 0 {
                cs!(names::console_printf_locked, S_MFG_MODE);
            }
        }
        c!(names::wait_for_pi_handshake);
        let master = c!(names::cpu_is_master) != 0;
        if master {
            st64!(F_TBL_STOP + 24, s!(S_STOP_NO_MEM_POD));
            st64!(F_TBL_STOP + 16, s!(S_STOP_GLOBAL));
            st64!(F_TBL_STOP + 8, s!(S_STOP_LOCAL));
            st64!(F_TBL_STOP, s!(S_STOP_NEVER));
            st64!(F_TBL_LEVEL + 24, s!(S_LVL_MFG));
            st64!(F_TBL_LEVEL + 16, s!(S_LVL_NONE));
            st64!(F_TBL_LEVEL + 8, s!(S_LVL_HEAVY));
            st64!(F_TBL_LEVEL, s!(S_LVL_NORMAL));
            if ld64!(V_FLAG7) != 0 {
                cs!(names::console_printf, S_SKIP_DIAGS);
                st64!(V_LVL, 2);
            }
            let f = c!(names::get_f0);
            if (shl32!(f, 8) as i64) < 0 {
                cs!(names::console_printf, S_DBG_SWITCHES);
            }
            if ld64!(V_LVL) != 0 {
                let p = core::ptr::read_volatile((fr!(F_TBL_LEVEL) + (ld64!(V_LVL) << 3)) as *const u64);
                cs!(names::console_printf, S_DIAG_LEVEL, p, ld64!(V_LVL));
            }
            let f = c!(names::get_f0);
            if (shl!(f, 13) as i64) < 0 {
                cs!(names::console_printf, S_INFO_VERBOSE);
            }
            if ld64!(V_LVL2) != 0 {
                let p = core::ptr::read_volatile((fr!(F_TBL_STOP) + (ld64!(V_LVL2) << 3)) as *const u64);
                cs!(names::console_printf, S_STOP_AT, p, ld64!(V_LVL2));
            }
            let f = c!(names::get_f0);
            if (shl!(f, 10) as i64) < 0 {
                cs!(names::console_printf, S_IGNORE_ENV);
            }
            let f = c!(names::get_f0);
            if (shl!(f, 9) as i64) < 0 {
                cs!(names::console_printf, S_BYPASS_IO6);
            }
            let f = c!(names::get_f0);
            if (shl!(f, 8) as i64) < 0 {
                cs!(names::console_printf, S_GIVE_UP_MASTER);
            }
        }
        c!(names::wait_for_pi_handshake);
        if eqi!(ld64!(V_LVL2), 3) {
            c!(names::fatal_reset_entry, 0, k_main!(253), s!(S_DIP_REQUEST));
        }
        if c!(names::cpu_is_master) != 0 && c!(names::pi_error_ack) == 0 {
            cs!(names::console_printf, S_WAR_PANIC);
            c!(names::fatal_reset_entry, 0, k_main!(253), s!(S_WAR_FAILED));
        }
        c!(names::wait_for_pi_handshake);
        if c!(names::cpu_is_master) == 0 && c!(names::pi_error_ack) == 0 {
            cs!(names::console_printf, S_WAR_PANIC);
            c!(names::fatal_reset_entry, 0, k_main!(253), s!(S_WAR_FAILED));
        }

        // NI scratch registers 0 and 1 (master).
        c!(names::wait_for_pi_handshake);
        if c!(names::cpu_is_master) != 0 {
            let nasid = c!(names::node_number_5ac1c);
            if (c!(names::env_lookup, nasid, s!(S_OVERRIDE_NIC), fr!(F_NIC_TEXT), 0, 0) as i64) >= 0 {
                let v = c!(names::strtoul, fr!(F_NIC_TEXT), 0, 0);
                st64!(F_NIC, v);
            } else {
                let nasid = c!(names::node_number_5ac1c);
                let r = c!(names::read_module_ident, nasid, 0, fr!(F_NIC)) as i64;
                // The callee filled the cell in SGI's order.
                #[cfg(target_endian = "little")]
                st64!(F_NIC, rd64(fr!(F_NIC)));
                let v = ld64!(F_NIC);
                if r < 0 || v == 0 || eqm1!(v) {
                    cs!(names::debug_printf, S_NIC_BROKEN);
                    let no_io = rd64(got_main!(GOT_IIO_SCRATCH)) & k_main!(IIO_NO_IO) != 0;
                    let nic = ld64!(F_REC_NIC);
                    if !no_io {
                        st64!(F_NIC, nic);
                    }
                    if !no_io && nic != 0 {
                        cs!(names::console_printf, S_USING_BASEIO_NIC);
                    } else {
                        st64!(V_TMPB, c!(names::slot_nibble));
                        let t = c!(names::usec_now);
                        st64!(F_NIC, (ld64!(V_TMPB) & k_main!(0xffff_ffff)).wrapping_mul(t));
                        cs!(names::console_printf, S_NO_BASEIO);
                    }
                }
            }
            let nic = ld64!(F_NIC);
            cs!(names::debug_printf, S_HUB_NIC, nic);
            let nasid = c!(names::node_number_5ac1c);
            st64!(V_FOUND, 1);
            if (c!(names::env_lookup, nasid, s!(S_GLOBAL_MASTER), 0, 0, 0) as i64) < 0 {
                let nasid = c!(names::node_number_5ac1c);
                st64!(V_FOUND, ((c!(names::env_lookup, nasid, s!(S_FORCE_CONSOLE), 0, 0, 0) as i64) >= 0) as u64);
            }
            st64!(V_IOFOUND, 0);
            if rd64(got_main!(GOT_IIO_SCRATCH)) & k_main!(IIO_IO_FOUND) != 0 {
                st64!(V_IOFOUND, k_main!(0x1_0000));
            }
            st64!(V_FL, c!(names::get_f0));
            let rev = c!(names::slot_nibble);
            let ni1 = got_main!(GOT_NI_SCRATCH1);
            let old = rd64(ni1);
            let lvl2 = ld64!(V_LVL2);
            let mut v = ((eqi!(lvl2, 1) as u64) << 18) | ((eqi!(lvl2, 2) as u64) << 19);
            let mut a3 = old | ld64!(V_IOFOUND);
            a3 |= (if ld64!(V_FOUND) != 0 { k_main!(0x20_0000) } else { 0 }) | (if ld64!(V_FL) & k_main!(0x8_0000) != 0 { k_main!(0x80_0000) } else { 0 });
            v |= a3;
            v |= (if ld64!(V_MD28) != 0 { k_main!(1u64 << 48) } else { 0 }) | rev << 40;
            let tbl = got_main!(GOT_TABLE);
            v |= (rd8(tbl + 8) as u64) << 24 | (rd8(tbl + 9) as u64) << 32;
            v |= ld32!(F_MODNUM) << 56 | ld32!(F_NO_MODULE) << 55;
            wr64(ni1, v);
            let back = rd64(ni1);
            cs!(names::debug_printf, S_SR1, back);
            let ni0 = got_main!(GOT_NI_SCRATCH0);
            wr64(ni0, ld64!(F_NIC) & k_main!(u64::MAX >> 16));
            let back = rd64(ni0);
            cs!(names::debug_printf, S_SR0, back);
        }
        c!(names::wait_for_pi_handshake);
        // s8: the module number, the master's own or (slave) its copy in NI scratch register 1.
        st64!(V_MODULE, ld32!(F_MODNUM));
        if c!(names::cpu_is_master) == 0 {
            st64!(V_TMPB, rd64(got_main!(GOT_NI_SCRATCH1)));
            c!(names::pi_error_setup, 63, k_main!(1), 0);
            st64!(V_MODULE, ld64!(V_TMPB) >> 56);
        }
        c!(names::wait_for_pi_handshake);
        c!(names::checkpoint, 92);
        if c!(names::cpu_is_master) != 0 && nei!(ld64!(V_LVL), 2) && c!(names::hub_interrupt_diag, ld64!(V_LVL)) != 0 {
            st64!(V_TMPB, c!(names::slot_nibble));
            let cpu = c!(names::cpu_number);
            cs!(names::console_printf, S_INTRPT_FAILED, ld64!(V_MODULE), ld64!(V_TMPB), cpu);
        }
        c!(names::wait_for_pi_handshake);
        if c!(names::cpu_is_master) == 0 && nei!(ld64!(V_LVL), 2) && c!(names::hub_interrupt_diag, ld64!(V_LVL)) != 0 {
            st64!(V_TMPB, c!(names::slot_nibble));
            let cpu = c!(names::cpu_number);
            cs!(names::console_printf, S_INTRPT_FAILED, ld64!(V_MODULE), ld64!(V_TMPB), cpu);
        }

        // Memory: the slot scans (the master's pass, then the slave's).
        c!(names::wait_for_pi_handshake);
        st64!(V_MD, rd64(got_main!(GOT_MD_CONFIG)));
        let nasid = c!(names::node_number_5ac1c);
        c!(names::read_bank_size_fields, nasid, fr!(F_SCAN_EXTRA));
        if c!(names::cpu_is_master) != 0 {
            let md = ld64!(V_MD);
            st64!(F_MD_BIT29, md & k_main!(MD_BIT29));
            if (shl32!(md, 2) as i64) >= 0 {
                wr64(got_main!(GOT_MD_CONFIG), md | k_main!(MD_BIT29));
            }
            st64!(V_TMPA, 0);
            let f = c!(names::get_f0);
            if (shl!(f, 7) as i64) >= 0 {
                let nasid = c!(names::node_number_5ac1c);
                if (c!(names::env_lookup, nasid, s!(S_DISABLE_MEM_MASK), fr!(F_SLOTS), 0, 0) as i64) >= 0 {
                    st64!(V_TMPA, c!(names::disabled_banks_word, fr!(F_SLOTS)));
                }
            }
            wr64(got_main!(GOT_MD_210018), ld64!(V_TMPA));
        }
        st64!(V_PASS, 0);
        while nei!(ld64!(V_PASS), 2) {
            // Pass 0 is the master's, pass 1 the slave's.
            let on_master = c!(names::cpu_is_master) != 0;
            let pass = ld64!(V_PASS);
            if pass == 0 && on_master || eqi!(pass, 1) && !on_master {
                cs!(names::console_printf, S_MEM_TESTING);
                st64!(V_SLOT, 0);
                while nei!(ld64!(V_SLOT), 8) {
                    let nasid = c!(names::node_number_5ac1c);
                    let clock = rd64(got_main!(GOT_NODE_BASE) + (nasid << 32) + 112);
                    st64!(V_MHZ, div_million(clock).0);
                    let nasid = c!(names::node_number_5ac1c);
                    c!(names::bank_address_and_size, nasid, ld64!(V_SLOT), fr!(F_BANK_A), fr!(F_BANK_B));
                    st64!(V_REV, c!(names::slot_nibble));
                    let bank_b = ld64!(F_BANK_B);
                    let mhz = ld64!(V_MHZ);
                    if bank_b == k_main!(0x1000_0000) && (eqi!(mhz, 180) || eqi!(mhz, 195)) {
                        cs!(names::console_printf, S_DIMM_BANKS, ld64!(V_MODULE), ld64!(V_REV), ld64!(V_SLOT));
                        let st = rd64(got_main!(GOT_MD_210018)) | bit!(ld64!(V_SLOT)) << 1 | 1;
                        wr64(got_main!(GOT_MD_210018), st);
                        cs!(names::console_printf, S_BANK_DISABLED, ld64!(V_SLOT), ld64!(V_MODULE), ld64!(V_REV));
                    } else if bank_b != 0 {
                        if rd64(got_main!(GOT_MD_210018)) & (bit!(ld64!(V_SLOT)) << 1) == 0 {
                            if ld64!(V_LVL) & 1 != 0 {
                                cs!(names::console_printf, S_NL);
                                cs!(names::console_printf, S_MEM_TEST, ld64!(V_REV), ld64!(V_SLOT));
                            }
                            let a1 = k_main!(XK_UNCACHED_96) | (k_main!(u64::MAX >> 24) & ld64!(F_BANK_A));
                            if (c!(names::test_directory_and_memory, ld64!(V_MD28), a1, 0) as i64) >= 0 {
                                if ld64!(V_LVL) & 1 != 0 {
                                    cs!(names::console_printf, S_PASS);
                                }
                            } else {
                                cs!(names::console_printf, S_NL);
                                cs!(names::console_printf, S_BOX);
                                cs!(names::console_printf, S_BOX_BANK, ld64!(V_SLOT));
                                cs!(names::console_printf, S_BOX_SLOT, ld64!(V_REV));
                                cs!(names::console_printf, S_BOX);
                                let st = rd64(got_main!(GOT_MD_210018));
                                wr64(got_main!(GOT_MD_210018), st | bit!(ld64!(V_SLOT)) << 1 | 1);
                                cs!(names::console_printf, S_BANK_DISABLED, ld64!(V_SLOT), ld64!(V_MODULE), ld64!(V_REV));
                            }
                        }
                    }
                    st64!(V_SLOT, ld64!(V_SLOT) + 1);
                }
                cs!(names::console_printf, S_DONE);
            }
            c!(names::wait_for_pi_handshake);
            st64!(V_PASS, ld64!(V_PASS) + 1);
        }
        if c!(names::cpu_is_master) != 0 && ld64!(F_MD_BIT29) == 0 {
            let v = rd64(got_main!(GOT_MD_CONFIG));
            wr64(got_main!(GOT_MD_CONFIG), v & !k_main!(MD_BIT29));
        }
        c!(names::wait_for_pi_handshake);
        let cfg = rd64(got_main!(GOT_MD_CONFIG));
        let st = rd64(got_main!(GOT_MD_210018));
        if st & 2 != 0 || cfg & 7 == 0 {
            if (cfg >> 3) & 7 == 0 || st & 4 != 0 {
                cs!(names::console_printf, S_NO_RAM);
                cs!(names::console_printf, S_ADD_RAM);
                c!(names::record_status_code, 152);
            } else if c!(names::cpu_is_master) != 0 {
                cs!(names::console_printf, S_SWAP_BANKS);
                let nasid = c!(names::node_number_5ac1c);
                c!(names::swap_bank_size_fields, nasid, k_main!(2));
            }
        }
        c!(names::wait_for_pi_handshake);
        if c!(names::cpu_is_master) != 0 {
            if rd64(got_main!(GOT_MD_210018)) & 1 == 0 {
                wr8(fr!(F_SLOTS), 0);
            } else {
                let mut p = fr!(F_SLOTS);
                let mut i = 0u64;
                while nei!(i, 8) {
                    if rd64(got_main!(GOT_MD_210018)) & (bit!(i) << 1) != 0 {
                        wr8(p, 48 + i as u8);
                        p += 1;
                    }
                    i += 1;
                }
                wr8(p, 0);
            }
        }
        c!(names::wait_for_pi_handshake);
        if nei!(ld64!(V_LVL), 2) && ld64!(V_LVL) != 0 {
            let f = c!(names::get_f0);
            c!(names::set_f0, f | 0x400);
        }
        c!(names::flags_scratch_sync, 1024);
        if c!(names::cpu_is_master) != 0 {
            cs!(names::console_printf, S_COPYING);
        }
        c!(names::wait_for_pi_handshake);
        asm!(".set push\n .set noreorder\n j {b}\n nop\n .set pop", b = sym main_post, options(noreturn));
    }
}

// SGI's prologue and epilogue around the body. First in the section: the overlay jumps to its start.
global_asm!(
    ".section .text.ovf.fn_58c3c,\"ax\"",
    ".globl rb_fn_58c3c",
    "rb_fn_58c3c:",
    ".set push\n .set noreorder",
    "daddiu $29, $29, -1184",
    "sd $30, 1024($29)",
    "sd $31, 1032($29)",
    "sd $16, 1144($29)",
    "sd $19, 1112($29)",
    "sd $22, 1096($29)",
    "sd $21, 1104($29)",
    "sd $23, 1120($29)",
    "sd $20, 1136($29)",
    "sd $17, 1152($29)",
    "sd $18, 1128($29)",
    "j {body}",
    "nop",
    ".set pop",
    body = sym main_body,
);

// The rest of the routine, from the copy of the PROM into RAM on. The body above runs once, before the copy,
// and is not in the RAM copy; this part is, so ovf_layout.py places it below the copy end.
#[inline(never)]
#[unsafe(export_name = "rb_fn_58c3c_post")]
#[unsafe(link_section = ".text.ovf.fn_58c3c.post")]
unsafe extern "C" fn main_post() -> ! {
    use crate::hw::frame::{rd16, rd32, rd64, wr32, wr32c, wr64, wr64c};
    unsafe {
        if c!(names::cpu_is_master) != 0 {
            let bit = rd32(got_main!(GOT_PROM_0A8)) & 1;
            let arg = if bit != 0 { k_main!(2) } else { ld64!(V_LVL) };
            if (c!(names::copy_prom_to_ram, arg) as i64) < 0 {
                let v = c!(names::error_code_text, 42);
                cs!(names::report_diag_failure, S_DOWNLOAD_PROM, k_main!(42), v);
                c!(names::record_status_code, 155);
            }
        }
        if c!(names::cpu_is_master) != 0 {
            cs!(names::console_printf, S_DONE);
        }
        c!(names::wait_for_pi_handshake);
        c!(names::lock_bit, 10);
        cs!(names::debug_printf, S_SWITCH_UALIAS);
        c!(names::clear_perf_cnt0_bit, 10);
        c!(names::checkpoint, 60);
        c!(names::enter_uncached_a);
        c!(names::checkpoint, 61);
        c!(names::lock_bit, 10);
        cs!(names::debug_printf, S_NOW_UALIAS);
        c!(names::clear_perf_cnt0_bit, 10);

        // The master applies DisableA / DisableB (a first field of 32 counts early-init failures).
        if c!(names::cpu_is_master) != 0 {
            macro_rules! apply_disable {
                ($name:expr, $cnt_name:expr, $cnt:expr, $entry:expr, $fmt:expr) => {
                    let nasid = c!(names::node_number_5ac1c);
                    if (c!(names::env_lookup, nasid, s!($name), fr!(F_VAR), 0, 0) as i64) >= 0 {
                        let colon = c!(names::find_char, fr!(F_VAR), k_main!(58));
                        if colon != 0 {
                            wr8(colon, 0);
                            if eqi!(c!(names::parse_decimal, fr!(F_VAR)), 32) {
                                let nasid = c!(names::node_number_5ac1c);
                                c!(names::env_lookup, nasid, s!($cnt_name), fr!($cnt), s!(S_ZERO), 0);
                                st64!(V_N, c!(names::parse_decimal, fr!($cnt)));
                                c!(names::format_string, fr!($entry), s!($fmt), ld64!(V_N));
                                let nasid = c!(names::node_number_5ac1c);
                                c!(names::change_disable_setting, nasid, s!($name), 0, fr!($entry), 0, k_main!(1));
                                c!(names::format_string, fr!($cnt), s!(S_DEC), addiu1!(ld64!(V_N)));
                                let nasid = c!(names::node_number_5ac1c);
                                c!(names::set_variable, nasid, s!($cnt_name), fr!($cnt), 0);
                            }
                        }
                    }
                };
            }
            apply_disable!(S_DISABLE_A, S_EARLY_CNT_A, F_CNT_A, F_ENTRY_A, S_ENABLE_A);
            apply_disable!(S_DISABLE_B, S_EARLY_CNT_B, F_CNT_B, F_ENTRY_B, S_ENABLE_B);
            let nasid = c!(names::node_number_5ac1c);
            c!(names::unset_variable, nasid, s!(S_FORCE_CONSOLE), 0);
            if ld32!(F_NO_MODULE) == 0 && ld64!(V_MODULE) != 0 {
                c!(names::format_string, fr!(F_MODULE_TEXT), s!(S_DEC), ld64!(V_MODULE));
                let nasid = c!(names::node_number_5ac1c);
                let name = if rd32(got_main!(GOT_PROM_090)) == 0 { k_main!(S_LAST_MODULE_VAR) } else { k_main!(S_MODULE_VAR) };
                c!(names::set_variable, nasid, s!(name), fr!(F_MODULE_TEXT), 0);
            }
            if (c!(names::clear_prom_ranges, ld64!(V_LVL)) as i64) < 0 {
                let v = c!(names::error_code_text, 42);
                cs!(names::report_diag_failure, S_DOWNLOAD_PROM, k_main!(42), v);
                let cfg = rd64(got_main!(GOT_MD_CONFIG));
                c!(names::report_with_local_node, 2, s!(S_CLEAR_FAILED), cfg);
                c!(names::record_status_code, 155);
            }
        }
        c!(names::wait_for_pi_handshake);
        c!(names::call_table_entry_6);
        c!(names::wait_for_pi_handshake);
        if c!(names::cpu_is_master) != 0 {
            wr32c::<0>(got_main!(GOT_PROM_END_WORD));
            let nasid = c!(names::node_number_5ac1c);
            let found = (c!(names::env_lookup, nasid, s!(S_VERBOSE), 0, 0, 0) as i64) >= 0;
            let old = rd32(got_main!(GOT_PROM_END_WORD));
            wr32(got_main!(GOT_PROM_END_WORD), if found { k_main!(1) as u32 } else { old });
        }
        c!(names::wait_for_pi_handshake);
        let f = c!(names::get_f0);
        if (shl!(f, 7) as i64) >= 0 && c!(names::cpu_is_master) != 0 && c!(names::string_length, fr!(F_SLOTS)) != 0 {
            let nasid = c!(names::node_number_5ac1c);
            c!(names::mark_listed, nasid, fr!(F_SLOTS));
        }
        c!(names::wait_for_pi_handshake);
        if c!(names::cpu_is_master) != 0 {
            c!(names::format_string, fr!(F_PREMIUM_TEXT), s!(S_HEX), ld16_cell!(F_STATUS));
            c!(names::set_variable, 0, s!(S_PREMIUM), fr!(F_PREMIUM_TEXT), 0);
        }
        c!(names::wait_for_pi_handshake);
        c!(names::wait_for_pi_handshake);
        let cpu = c!(names::cpu_number);
        c!(names::set_f5, if cpu == 0 { got_main!(GOT_CTX_CPU0) } else { got_main!(GOT_CTX_CPU1) });
        st64!(V_TMPA, c!(names::node_number_5ac1c));
        let ctx = c!(names::get_f5);
        c!(names::init_node_context, ctx, ld64!(V_TMPA));
        if c!(names::cpu_is_master) != 0 {
            c!(names::copy_table_to_node);
            let nasid = c!(names::node_number_5ac1c);
            let a = k_main!(XK_UNCACHED_96) | ((nasid << 32 | got_main!(GOT_BD_F000)) & k_main!(u64::MAX >> 24));
            c!(names::move_bytes, a, fr!(F_REC), k_main!(56));
        }
        c!(names::wait_for_pi_handshake);
        c!(names::lock_bit, 10);
        if eqi!(ld64!(V_LVL), 2) {
            cs!(names::debug_printf, S_SKIP_SCACHE);
            c!(names::clear_perf_cnt0_bit, 10);
        } else {
            let size = c!(names::secondary_cache_size);
            cs!(names::debug_printf, S_SCACHE_TEST_MSG, ((size as u32 as i32) >> 20) as u64);
            c!(names::clear_perf_cnt0_bit, 10);
            c!(names::checkpoint, 6);
            st64!(V_FAILED, c!(names::test_secondary_cache, fr!(F_REGS)));
            if ld64!(V_FAILED) == 0 {
                cs!(names::print_name_tag, S_SCACHE_TEST, ld64!(V_LVL));
            } else {
                st64!(V_TEXT, c!(names::error_code_text, ld64!(V_FAILED)));
                c!(names::format_string, fr!(F_CACHE_TEXT), s!(S_ID_STR), ld64!(V_FAILED), ld64!(V_TEXT));
                st64!(V_TMPA, if c!(names::cpu_number) == 0 { k_main!(S_DISABLE_A) } else { k_main!(S_DISABLE_B) });
                let a0 = c!(names::local_slot_id);
                c!(names::format_board_label, a0, fr!(F_CACHE_OUT));
                c!(names::lock_bit, 10);
                let nasid = c!(names::node_number_5ac1c);
                c!(names::change_disable_setting, nasid, s!(ld64!(V_TMPA)), fr!(F_CACHE_TEXT), ld64!(V_TEXT), 0, 0);
                cs!(names::report_diag_failure, S_SCACHE_TEST, sext32_main(0u64.wrapping_sub(ld64!(V_FAILED))), ld64!(V_TEXT));
                st64!(V_TMPB, c!(names::slot_nibble));
                let cpu = c!(names::cpu_number);
                cs!(names::console_printf, S_SCACHE_FAILED, ld64!(V_MODULE), ld64!(V_TMPB), cpu);
                // The register state, ten words: seven in registers, three passed on the stack.
                let w = |i: u64| rd64(fr!(F_REGS) + 8 * i);
                st64!(F_OUT, w(7));
                st64!(F_OUT + 8, w(8));
                st64!(F_OUT + 16, w(9));
                cs!(names::console_printf, S_CACHE_REGS, w(0), w(1), w(2), w(3), w(4), w(5), w(6));
                c!(names::clear_perf_cnt0_bit, 10);
                c!(names::checkpoint, 133);
                c!(names::delay_usec, k_main!(2_000_000));
                c!(names::spin_then_store_flag);
            }
        }
        c!(names::clear_secondary_cache);
        c!(names::wait_for_pi_handshake);
        st64!(V_CPU, c!(names::cpu_number));
        c!(names::lock_bit, 10);
        cs!(names::debug_printf, S_SWITCH_STACK);
        c!(names::clear_perf_cnt0_bit, 10);
        c!(names::wait_for_pi_handshake);
        c!(names::checkpoint, 64);
        c!(names::copy_status_block, fr!(F_ID));
        let r = c!(names::jump_to_program, got_main!(GOT_COPY_ENTRY), ld64!(V_IO), ld64!(V_LVL), k_main!(6), sext32_main(ld64!(V_CPU) << 16).wrapping_add(got_main!(GOT_UALIAS)));
        // SGI's epilogue.
        asm!(
            ".set push\n .set noreorder\n ld $16, 1144($29)\n ld $17, 1152($29)\n ld $18, 1128($29)\n ld $19, 1112($29)\n \
             ld $20, 1136($29)\n ld $21, 1104($29)\n ld $22, 1096($29)\n ld $23, 1120($29)\n ld $30, 1024($29)\n \
             ld $31, 1032($29)\n jr $31\n daddiu $29, $29, 1184\n .set pop",
            in("$2") r, options(noreturn)
        )
    }
}

/// 0x38fe0: clears the enable bit (0x80_0000, or 0x40_0000 when the select word is set) in the word at gp-30920,
/// says so, and hands this node and processor number to 0x38ee8, which does not return.
#[inline(never)]
#[unsafe(export_name = "rb_fn_38fe0")]
#[unsafe(link_section = ".text.fn_38fe0")]
pub unsafe extern "C" fn disable_cpu_permanently() {

    unsafe {
        let select = core::ptr::read_volatile(g!(-30912) as *const u64);
        let word = g!(-30920) as *mut u64;
        let mut bit: u64 = if select == 0 { 0x80_0000 } else { 0x40_0000 };
        asm!("# {0}", inout(reg) bit, options(nomem, nostack, preserves_flags));
        let v = core::ptr::read_volatile(word);
        core::ptr::write_volatile(word, v & !bit);
        names::console_printf(g!(-31200) + 21120, select);
        let mut node = names::node_number_5ac1c();
        core::ptr::write_volatile(&mut node, node);
        let cpu = names::cpu_number();
        names::clear_slot_word_and_report(core::ptr::read_volatile(&node), cpu);
    }
}
