//! The PROM's main routine (flash 0x58c3c-0x5a7a0): from the second progress code to the hand-off to
//! the RAM copy of the PROM. Spec: docs/research/specs/spec-ip27prom-m.md, "The main routine".
//!
//! SGI's callees read stale stack words, so they must run at SGI's stack pointer. The entry makes SGI's
//! 1,184-byte frame and saves registers in SGI's order; the body then runs with that same stack pointer
//! and no frame of its own (`tools/check_frameless.py` checks it): it keeps its state in SGI's spill
//! slots and calls SGI's code through inline assembly, which the compiler cannot see into. The routine
//! is two pieces: the part before the copy to RAM, and the part from it on, which the RAM copy must hold.
#![allow(unused_unsafe, clashing_extern_declarations)]

use core::arch::{asm, global_asm};

use crate::hw::{rd8, rd32, rd64, wr8, wr32, wr64};

unsafe extern "C" {
    fn fn_0356c();
    fn fn_03070();
    fn fn_035f4();
    fn fn_03f74();
    fn fn_03f80();
    fn fn_03fa4();
    fn fn_04004();
    fn fn_04010();
    fn fn_0411c();
    fn fn_045bc();
    fn fn_045f8();
    fn fn_05340();
    fn fn_059a0();
    fn fn_54888();
    fn fn_548b0();
    fn fn_548fc();
    fn fn_54924();
    fn fn_549b8();
    fn fn_549dc();
    fn fn_54d54();
    fn fn_54d88();
    fn fn_54e20();
    fn fn_54e84();
    fn fn_54ecc();
    fn fn_54f1c();
    fn fn_55030();
    fn fn_55104();
    fn fn_55220();
    fn fn_55590();
    fn fn_5566c();
    fn fn_5571c();
    fn fn_55738();
    fn fn_556d8();
    fn fn_55918();
    fn fn_559cc();
    fn fn_55a98();
    fn fn_55e9c();
    fn fn_55f48();
    fn fn_55fd8();
    fn fn_56038();
    fn fn_562cc();
    fn fn_56548();
    fn fn_56610();
    fn fn_566c8();
    fn fn_568ec();
    fn fn_569a8();
    fn fn_569cc();
    fn fn_56a24();
    fn fn_56ad0();
    fn fn_56b9c();
    fn fn_56d68();
    fn fn_56e5c();
    fn fn_5706c();
    fn fn_5714c();
    fn fn_57288();
    fn fn_572d8();
    fn fn_57384();
    fn fn_573dc();
    fn fn_57474();
    fn fn_57558();
    fn fn_57844();
    fn fn_57894();
    fn fn_57a7c();
    fn fn_57afc();
    fn fn_57e78();
    fn fn_580e8();
    fn fn_581b4();
    fn fn_5820c();
    fn fn_582e8();
    fn fn_583b8();
    fn fn_58438();
    fn fn_5847c();
    fn fn_58520();
    fn fn_585a8();
    fn fn_5862c();
    fn fn_5878c();
    fn fn_588e0();
    fn fn_58a40();
    fn fn_58ac4();
    fn fn_58b30();
    fn fn_58b60();
    fn fn_5aa80();
    fn fn_5ab14();
    fn fn_5ac1c();
    fn fn_5ad4c();
    fn fn_5ad88();
    fn fn_5ae34();
    fn fn_5ae40();
}

/// `ld` from SGI's global-pointer table (the value each slot holds in the 6.156 image is noted).
macro_rules! got {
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
macro_rules! k {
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
        let a = got!(GOT_IIO_SCRATCH);
        wr64(a, rd64(a) | $bits);
    }};
}

/// An address in SGI's string table.
macro_rules! s {
    ($off:expr) => {
        got!(GOT_STR) + $off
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
macro_rules! st8 {
    ($o:expr, 0) => {
        unsafe { asm!("sb $0, {o}($29)", o = const $o, options(nostack, preserves_flags)) }
    };
    ($o:expr, $v:expr) => {
        unsafe { asm!("sb {v}, {o}($29)", v = in(reg) ($v) as u64, o = const $o, options(nostack, preserves_flags)) }
    };
}

/// `asm!` for a call of SGI's code: besides the operands, every caller-saved register but `$at` (which the
/// compiler does not let an asm name; `tools/check_frameless.py` checks the body never relies on it) is clobbered.
macro_rules! asm_call {
    ($tpl:expr, $($ops:tt)*) => {
        asm!($tpl, $($ops)* lateout("$3") _, lateout("$12") _, lateout("$13") _, lateout("$14") _, lateout("$15") _,
            lateout("$24") _, lateout("$25") _)
    };
}

/// `c!` with the first argument an address in SGI's string table, built in the delay slot.
macro_rules! cs {
    ($f:ident, $off:expr) => {{
        let r: u64;
        asm_call!(".set push\n .set noreorder\n ld $25, {g}($gp)\n jal {f}\n daddiu $4, $25, {o}\n .set pop",
            f = sym $f, lateout("$2") r,
            g = const GOT_STR, o = const $off, lateout("$4") _, lateout("$5") _, lateout("$6") _, lateout("$7") _,
            lateout("$8") _, lateout("$9") _, lateout("$10") _, lateout("$11") _,
        );
        r
    }};
    ($f:ident, $off:expr, $a0:expr) => {{
        let r: u64;
        asm_call!(".set push\n .set noreorder\n ld $25, {g}($gp)\n jal {f}\n daddiu $4, $25, {o}\n .set pop",
            f = sym $f, lateout("$2") r,
            g = const GOT_STR, o = const $off, lateout("$4") _, inout("$5") ($a0) as u64 => _, lateout("$6") _,
            lateout("$7") _, lateout("$8") _, lateout("$9") _, lateout("$10") _, lateout("$11") _,
        );
        r
    }};
    ($f:ident, $off:expr, $a0:expr, $a1:expr) => {{
        let r: u64;
        asm_call!(".set push\n .set noreorder\n ld $25, {g}($gp)\n jal {f}\n daddiu $4, $25, {o}\n .set pop",
            f = sym $f, lateout("$2") r,
            g = const GOT_STR, o = const $off, lateout("$4") _, inout("$5") ($a0) as u64 => _, inout("$6") ($a1) as u64 =>
            _, lateout("$7") _, lateout("$8") _, lateout("$9") _, lateout("$10") _, lateout("$11") _,
        );
        r
    }};
    ($f:ident, $off:expr, $a0:expr, $a1:expr, $a2:expr) => {{
        let r: u64;
        asm_call!(".set push\n .set noreorder\n ld $25, {g}($gp)\n jal {f}\n daddiu $4, $25, {o}\n .set pop",
            f = sym $f, lateout("$2") r,
            g = const GOT_STR, o = const $off, lateout("$4") _, inout("$5") ($a0) as u64 => _, inout("$6") ($a1) as u64 =>
            _, inout("$7") ($a2) as u64 => _, lateout("$8") _, lateout("$9") _, lateout("$10") _, lateout("$11") _,
        );
        r
    }};
    ($f:ident, $off:expr, $a0:expr, $a1:expr, $a2:expr, $a3:expr) => {{
        let r: u64;
        asm_call!(".set push\n .set noreorder\n ld $25, {g}($gp)\n jal {f}\n daddiu $4, $25, {o}\n .set pop",
            f = sym $f, lateout("$2") r,
            g = const GOT_STR, o = const $off, lateout("$4") _, inout("$5") ($a0) as u64 => _, inout("$6") ($a1) as u64 =>
            _, inout("$7") ($a2) as u64 => _, inout("$8") ($a3) as u64 => _, lateout("$9") _, lateout("$10") _,
            lateout("$11") _,
        );
        r
    }};
    ($f:ident, $off:expr, $a0:expr, $a1:expr, $a2:expr, $a3:expr, $a4:expr) => {{
        let r: u64;
        asm_call!(".set push\n .set noreorder\n ld $25, {g}($gp)\n jal {f}\n daddiu $4, $25, {o}\n .set pop",
            f = sym $f, lateout("$2") r,
            g = const GOT_STR, o = const $off, lateout("$4") _, inout("$5") ($a0) as u64 => _, inout("$6") ($a1) as u64 =>
            _, inout("$7") ($a2) as u64 => _, inout("$8") ($a3) as u64 => _, inout("$9") ($a4) as u64 => _, lateout("$10")
            _, lateout("$11") _,
        );
        r
    }};
    ($f:ident, $off:expr, $a0:expr, $a1:expr, $a2:expr, $a3:expr, $a4:expr, $a5:expr) => {{
        let r: u64;
        asm_call!(".set push\n .set noreorder\n ld $25, {g}($gp)\n jal {f}\n daddiu $4, $25, {o}\n .set pop",
            f = sym $f, lateout("$2") r,
            g = const GOT_STR, o = const $off, lateout("$4") _, inout("$5") ($a0) as u64 => _, inout("$6") ($a1) as u64 =>
            _, inout("$7") ($a2) as u64 => _, inout("$8") ($a3) as u64 => _, inout("$9") ($a4) as u64 => _, inout("$10")
            ($a5) as u64 => _, lateout("$11") _,
        );
        r
    }};
    ($f:ident, $off:expr, $a0:expr, $a1:expr, $a2:expr, $a3:expr, $a4:expr, $a5:expr, $a6:expr) => {{
        let r: u64;
        asm_call!(".set push\n .set noreorder\n ld $25, {g}($gp)\n jal {f}\n daddiu $4, $25, {o}\n .set pop",
            f = sym $f, lateout("$2") r,
            g = const GOT_STR, o = const $off, lateout("$4") _, inout("$5") ($a0) as u64 => _, inout("$6") ($a1) as u64 =>
            _, inout("$7") ($a2) as u64 => _, inout("$8") ($a3) as u64 => _, inout("$9") ($a4) as u64 => _, inout("$10")
            ($a5) as u64 => _, inout("$11") ($a6) as u64 => _,
        );
        r
    }};
}

/// Call SGI's function `$f` at the stack pointer SGI's code had, with the move of argument 0 in the jump's
/// delay slot. The body keeps nothing live across a call (its state lives in SGI's frame), so it needs no
/// frame of its own. Constants other than 0 pass through `k!`.
macro_rules! c {
    ($f:ident) => {{
        let r: u64;
        asm_call!(".set push\n .set noreorder\n jal {f}\n nop\n .set pop", f = sym $f, lateout("$2") r,
            lateout("$4") _, lateout("$5") _, lateout("$6") _, lateout("$7") _, lateout("$8") _, lateout("$9") _,
            lateout("$10") _, lateout("$11") _,
        );
        r
    }};
    ($f:ident, $a0:literal) => {{
        let r: u64;
        asm_call!(".set push\n .set noreorder\n jal {f}\n daddiu $4, $0, {a0}\n .set pop", f = sym $f, lateout("$2") r,
            a0 = const $a0, lateout("$4") _, lateout("$5") _, lateout("$6") _, lateout("$7") _, lateout("$8") _,
            lateout("$9") _, lateout("$10") _, lateout("$11") _,
        );
        r
    }};
    ($f:ident, $a0:expr) => {{
        let r: u64;
        asm_call!(".set push\n .set noreorder\n jal {f}\n move $4, {a0}\n .set pop", f = sym $f, lateout("$2") r,
            a0 = in(reg) ($a0) as u64, lateout("$4") _, lateout("$5") _, lateout("$6") _, lateout("$7") _, lateout("$8") _,
            lateout("$9") _, lateout("$10") _, lateout("$11") _,
        );
        r
    }};
    ($f:ident, $a0:literal, $a1:expr) => {{
        let r: u64;
        asm_call!(".set push\n .set noreorder\n jal {f}\n daddiu $4, $0, {a0}\n .set pop", f = sym $f, lateout("$2") r,
            a0 = const $a0, lateout("$4") _, inout("$5") ($a1) as u64 => _, lateout("$6") _, lateout("$7") _, lateout("$8")
            _, lateout("$9") _, lateout("$10") _, lateout("$11") _,
        );
        r
    }};
    ($f:ident, $a0:expr, $a1:expr) => {{
        let r: u64;
        asm_call!(".set push\n .set noreorder\n jal {f}\n move $4, {a0}\n .set pop", f = sym $f, lateout("$2") r,
            a0 = in(reg) ($a0) as u64, lateout("$4") _, inout("$5") ($a1) as u64 => _, lateout("$6") _, lateout("$7") _,
            lateout("$8") _, lateout("$9") _, lateout("$10") _, lateout("$11") _,
        );
        r
    }};
    ($f:ident, $a0:literal, $a1:expr, $a2:expr) => {{
        let r: u64;
        asm_call!(".set push\n .set noreorder\n jal {f}\n daddiu $4, $0, {a0}\n .set pop", f = sym $f, lateout("$2") r,
            a0 = const $a0, lateout("$4") _, inout("$5") ($a1) as u64 => _, inout("$6") ($a2) as u64 => _, lateout("$7") _,
            lateout("$8") _, lateout("$9") _, lateout("$10") _, lateout("$11") _,
        );
        r
    }};
    ($f:ident, $a0:expr, $a1:expr, $a2:expr) => {{
        let r: u64;
        asm_call!(".set push\n .set noreorder\n jal {f}\n move $4, {a0}\n .set pop", f = sym $f, lateout("$2") r,
            a0 = in(reg) ($a0) as u64, lateout("$4") _, inout("$5") ($a1) as u64 => _, inout("$6") ($a2) as u64 => _,
            lateout("$7") _, lateout("$8") _, lateout("$9") _, lateout("$10") _, lateout("$11") _,
        );
        r
    }};
    ($f:ident, $a0:literal, $a1:expr, $a2:expr, $a3:expr) => {{
        let r: u64;
        asm_call!(".set push\n .set noreorder\n jal {f}\n daddiu $4, $0, {a0}\n .set pop", f = sym $f, lateout("$2") r,
            a0 = const $a0, lateout("$4") _, inout("$5") ($a1) as u64 => _, inout("$6") ($a2) as u64 => _, inout("$7") ($a3)
            as u64 => _, lateout("$8") _, lateout("$9") _, lateout("$10") _, lateout("$11") _,
        );
        r
    }};
    ($f:ident, $a0:expr, $a1:expr, $a2:expr, $a3:expr) => {{
        let r: u64;
        asm_call!(".set push\n .set noreorder\n jal {f}\n move $4, {a0}\n .set pop", f = sym $f, lateout("$2") r,
            a0 = in(reg) ($a0) as u64, lateout("$4") _, inout("$5") ($a1) as u64 => _, inout("$6") ($a2) as u64 => _,
            inout("$7") ($a3) as u64 => _, lateout("$8") _, lateout("$9") _, lateout("$10") _, lateout("$11") _,
        );
        r
    }};
    ($f:ident, $a0:literal, $a1:expr, $a2:expr, $a3:expr, $a4:expr) => {{
        let r: u64;
        asm_call!(".set push\n .set noreorder\n jal {f}\n daddiu $4, $0, {a0}\n .set pop", f = sym $f, lateout("$2") r,
            a0 = const $a0, lateout("$4") _, inout("$5") ($a1) as u64 => _, inout("$6") ($a2) as u64 => _, inout("$7") ($a3)
            as u64 => _, inout("$8") ($a4) as u64 => _, lateout("$9") _, lateout("$10") _, lateout("$11") _,
        );
        r
    }};
    ($f:ident, $a0:expr, $a1:expr, $a2:expr, $a3:expr, $a4:expr) => {{
        let r: u64;
        asm_call!(".set push\n .set noreorder\n jal {f}\n move $4, {a0}\n .set pop", f = sym $f, lateout("$2") r,
            a0 = in(reg) ($a0) as u64, lateout("$4") _, inout("$5") ($a1) as u64 => _, inout("$6") ($a2) as u64 => _,
            inout("$7") ($a3) as u64 => _, inout("$8") ($a4) as u64 => _, lateout("$9") _, lateout("$10") _, lateout("$11")
            _,
        );
        r
    }};
    ($f:ident, $a0:literal, $a1:expr, $a2:expr, $a3:expr, $a4:expr, $a5:expr) => {{
        let r: u64;
        asm_call!(".set push\n .set noreorder\n jal {f}\n daddiu $4, $0, {a0}\n .set pop", f = sym $f, lateout("$2") r,
            a0 = const $a0, lateout("$4") _, inout("$5") ($a1) as u64 => _, inout("$6") ($a2) as u64 => _, inout("$7") ($a3)
            as u64 => _, inout("$8") ($a4) as u64 => _, inout("$9") ($a5) as u64 => _, lateout("$10") _, lateout("$11") _,
        );
        r
    }};
    ($f:ident, $a0:expr, $a1:expr, $a2:expr, $a3:expr, $a4:expr, $a5:expr) => {{
        let r: u64;
        asm_call!(".set push\n .set noreorder\n jal {f}\n move $4, {a0}\n .set pop", f = sym $f, lateout("$2") r,
            a0 = in(reg) ($a0) as u64, lateout("$4") _, inout("$5") ($a1) as u64 => _, inout("$6") ($a2) as u64 => _,
            inout("$7") ($a3) as u64 => _, inout("$8") ($a4) as u64 => _, inout("$9") ($a5) as u64 => _, lateout("$10") _,
            lateout("$11") _,
        );
        r
    }};
    ($f:ident, $a0:literal, $a1:expr, $a2:expr, $a3:expr, $a4:expr, $a5:expr, $a6:expr) => {{
        let r: u64;
        asm_call!(".set push\n .set noreorder\n jal {f}\n daddiu $4, $0, {a0}\n .set pop", f = sym $f, lateout("$2") r,
            a0 = const $a0, lateout("$4") _, inout("$5") ($a1) as u64 => _, inout("$6") ($a2) as u64 => _, inout("$7") ($a3)
            as u64 => _, inout("$8") ($a4) as u64 => _, inout("$9") ($a5) as u64 => _, inout("$10") ($a6) as u64 => _,
            lateout("$11") _,
        );
        r
    }};
    ($f:ident, $a0:expr, $a1:expr, $a2:expr, $a3:expr, $a4:expr, $a5:expr, $a6:expr) => {{
        let r: u64;
        asm_call!(".set push\n .set noreorder\n jal {f}\n move $4, {a0}\n .set pop", f = sym $f, lateout("$2") r,
            a0 = in(reg) ($a0) as u64, lateout("$4") _, inout("$5") ($a1) as u64 => _, inout("$6") ($a2) as u64 => _,
            inout("$7") ($a3) as u64 => _, inout("$8") ($a4) as u64 => _, inout("$9") ($a5) as u64 => _, inout("$10") ($a6)
            as u64 => _, lateout("$11") _,
        );
        r
    }};
    ($f:ident, $a0:literal, $a1:expr, $a2:expr, $a3:expr, $a4:expr, $a5:expr, $a6:expr, $a7:expr) => {{
        let r: u64;
        asm_call!(".set push\n .set noreorder\n jal {f}\n daddiu $4, $0, {a0}\n .set pop", f = sym $f, lateout("$2") r,
            a0 = const $a0, lateout("$4") _, inout("$5") ($a1) as u64 => _, inout("$6") ($a2) as u64 => _, inout("$7") ($a3)
            as u64 => _, inout("$8") ($a4) as u64 => _, inout("$9") ($a5) as u64 => _, inout("$10") ($a6) as u64 => _,
            inout("$11") ($a7) as u64 => _,
        );
        r
    }};
    ($f:ident, $a0:expr, $a1:expr, $a2:expr, $a3:expr, $a4:expr, $a5:expr, $a6:expr, $a7:expr) => {{
        let r: u64;
        asm_call!(".set push\n .set noreorder\n jal {f}\n move $4, {a0}\n .set pop", f = sym $f, lateout("$2") r,
            a0 = in(reg) ($a0) as u64, lateout("$4") _, inout("$5") ($a1) as u64 => _, inout("$6") ($a2) as u64 => _,
            inout("$7") ($a3) as u64 => _, inout("$8") ($a4) as u64 => _, inout("$9") ($a5) as u64 => _, inout("$10") ($a6)
            as u64 => _, inout("$11") ($a7) as u64 => _,
        );
        r
    }};
}

const GOT_STR: i32 = -31024; // 0xc00000001fc5dfe8, SGI's string table
const GOT_PROM_END: i32 = -31016; // 0xc00000001fcdddd0
const GOT_FLASH_BASE: i32 = -31008; // 0xc00000001fc00000
const GOT_TABLE: i32 = -30984; // 0xc00000001fc74cc8, table of 16-byte entries (the version string first)
const GOT_ENTRY_CB: i32 = -30952; // 0xc00000001fc5aa38, callback of the node entry walk
const GOT_BSS_END: i32 = -30944; // 0xc00000001fce9542
const GOT_PROM_END_WORD: i32 = -30936; // 0xc00000001fcdddd0, the word the Verbose variable sets
const GOT_COPY_ENTRY: i32 = -30928; // 0xc00000001fc514c4, where the RAM copy of the PROM starts
const GOT_IIO_SCRATCH: i32 = -30920; // 0x9200000001400150
const GOT_PI_CPU_NUM: i32 = -30912; // 0x9200000001000020
const GOT_MD_CONFIG: i32 = -30904; // 0x9200000001200018, MD_MEMORY_CONFIG
const GOT_PROM_090: i32 = -30880; // 0x9000000010000090, machine-type word
const GOT_NODE_BASE: i32 = -30824; // 0x9000000030000000
const GOT_PROM_09C: i32 = -30816; // 0x900000001000009c
const GOT_PROM_08C: i32 = -30792; // 0x900000001000008c
const GOT_PROM_078: i32 = -30712; // 0x9000000010000078, hub clock in Hz
const GOT_PROM_088: i32 = -30696; // 0x9000000010000088
const GOT_PROM_0A8: i32 = -30688; // 0x90000000100000a8
const GOT_NI_STATUS: i32 = -30624; // 0x9200000001600000
const GOT_NI_SCRATCH0: i32 = -30616; // 0x9200000001600100
const GOT_NI_SCRATCH1: i32 = -30608; // 0x9200000001600108
const GOT_PI_BASE: i32 = -30576; // 0x9200000001000000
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
const V_REV: u64 = 1064; // fn_569a8's result in the slot scan
const V_PEER: u64 = 1072; // what the other CPU's progress word held
const V_MHZ: u64 = 1080; // node clock in MHz in the slot scan
const V_IO: u64 = 1088; // result of the I/O scan
const V_LVL: u64 = 1160; // diagnostic level
const V_FLAG7: u64 = 1168; // the previous run died with the cache-error signature

const PI_PROGRESS: u64 = 264; // PI offset of the progress word of CPU 0 (CPU 1 follows at +8)
const IIO_NO_IO: u64 = 1 << 34; // I/O discovery is switched off
const IIO_IO_FOUND: u64 = 1 << 33; // the I/O scan found a device
const IIO_BIT32: u64 = 1 << 32;
const MD_BIT29: u64 = 0x2000_0000;
const XK_UNCACHED_96: u64 = 0x9600_0000_0000_0000;

#[inline(always)]
fn sext32(x: u64) -> u64 {
    x as u32 as i32 as i64 as u64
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

// Entered by a jump from the prologue and left by a jump to `main_post`, which ends in SGI's epilogue.
#[inline(never)]
#[unsafe(export_name = "rb_fn_58c3c_body")]
#[unsafe(link_section = ".text.ovf.fn_58c3c")]
unsafe extern "C" fn main_body() -> ! {
    unsafe {

        // Progress word 13 (before the progress call), then the DisableIO variable.
        let n = rd64(got!(GOT_PI_CPU_NUM));
        wr64(got!(GOT_PI_BASE) + (n << 3) + PI_PROGRESS, 13);
        c!(fn_5ab14, 13);
        let nasid = c!(fn_5ac1c);
        if (c!(fn_58b60, nasid, s!(S_DISABLE_IO), 0, 0, 0) as i64) >= 0 {
            iio_or!(k!(IIO_NO_IO));
        }
        c!(fn_58b30, got!(GOT_TABLE) + 24);
        // The PROM's own state words; the real-time counter must then move across a short spin.
        wr64(got!(GOT_MD_210000), 0);
        wr64(got!(GOT_MD_210010), 0);
        wr64(got!(GOT_MD_210018), 0);
        wr64(got!(GOT_MD_210020), 0);
        wr64(got!(GOT_MD_210028), 0);
        wr64(got!(GOT_MD_210030), 0);
        wr64(got!(GOT_MD_210038), 0);
        st64!(V_TMPA, c!(fn_5ad4c));
        c!(fn_045bc, 500);
        let now = c!(fn_5ad4c);
        if ld64!(V_TMPA) >= now {
            let v = c!(fn_58ac4, 161);
            cs!(fn_58a40, S_RT_CLOCK_TEST, k!(161), v);
            c!(fn_588e0, 135, k!(4));
        }

        // Meet the other CPU, then the master reaches the other node's console register pair.
        let peer = c!(fn_5878c);
        st64!(V_PEER, peer);
        c!(fn_5ab14, 40);
        c!(fn_5862c);
        c!(fn_5ab14, 56);
        let n = rd64(got!(GOT_PI_CPU_NUM));
        wr64(got!(GOT_PI_BASE) + (n << 3) + PI_PROGRESS, 0);
        c!(fn_5ab14, 0);
        if c!(fn_585a8) != 0 {
            c!(fn_5ab14, 76);
            let a = c!(fn_5ac1c);
            c!(fn_58520, a);
            let b = c!(fn_5ac1c);
            c!(fn_5847c, b, k!(5_000_000));
            c!(fn_5ab14, 77);
        }
        c!(fn_5862c);

        // Node context, the callback walk, the ID bytes and the display names.
        c!(fn_04004, got!(GOT_CTX));
        st64!(V_TMPA, c!(fn_5ac1c));
        let ctx = c!(fn_04010);
        c!(fn_58438, ctx, ld64!(V_TMPA));
        let ctx = c!(fn_04010);
        c!(fn_583b8, ctx, got!(GOT_ENTRY_CB), 0);
        wr64(got!(GOT_NI_0X10), k!(-2i64));
        let nasid = c!(fn_5ac1c);
        c!(fn_582e8, nasid, fr!(F_ID));
        wr64(got!(GOT_NI_0X10), k!(1));
        if c!(fn_585a8) != 0 {
            let ctx = c!(fn_04010);
            c!(fn_5820c, ctx, s!(S_BLANK8));
        }
        if c!(fn_585a8) != 0 {
            let slot = ld8!(F_ID_SLOT);
            let module = ld8!(F_ID_MODULE);
            c!(fn_581b4, fr!(F_NAME), s!(S_NAME_FMT), slot, module);
            let ctx = c!(fn_04010);
            c!(fn_5820c, ctx, fr!(F_NAME));
        }
        c!(fn_580e8, fr!(F_ID));

        // Boot flag bit 17 selects IIO scratch bit 32; unless flag bit 56 is set, the disable variables.
        let f = c!(fn_03f80);
        let v = if (shl32!(f, 14) as i64) >= 0 { rd64(got!(GOT_IIO_SCRATCH)) & got!(GOT_CLEAR_BIT32) } else { rd64(got!(GOT_IIO_SCRATCH)) | k!(IIO_BIT32) };
        wr64(got!(GOT_IIO_SCRATCH), v);
        let f = c!(fn_03f80);
        if (shl!(f, 7) as i64) >= 0 {
            c!(fn_57e78);
        }

        // The module number: the ID byte, the Origin200Module / LastModule variable or, for a slave, the
        // master's copy in NI scratch register 1.
        if c!(fn_585a8) != 0 {
            let machine = rd32(got!(GOT_PROM_090));
            let module = ld8!(F_ID_MODULE);
            if machine == 0 {
                st32!(F_NO_MODULE, (module == 0) as u32);
                if module == 0 {
                    let nasid = c!(fn_5ac1c);
                    let name = if rd32(got!(GOT_PROM_090)) == 0 { k!(S_LAST_MODULE_VAR) } else { k!(S_MODULE_VAR) };
                    c!(fn_58b60, nasid, s!(name), fr!(F_MODBUF_B), s!(S_ZERO), 0);
                    let m = c!(fn_57afc, fr!(F_MODBUF_B), 0, 0);
                    st32!(F_MODNUM, m as u32);
                } else {
                    st32!(F_MODNUM, module as u32);
                }
            } else {
                st32!(F_NO_MODULE, 0);
                let nasid = c!(fn_5ac1c);
                let name = if rd32(got!(GOT_PROM_090)) == 0 { k!(S_LAST_MODULE_VAR) } else { k!(S_MODULE_VAR) };
                c!(fn_58b60, nasid, s!(name), fr!(F_MODBUF_A), s!(S_ZERO), 0);
                let m = c!(fn_57afc, fr!(F_MODBUF_A), 0, 0);
                st32!(F_MODNUM, m as u32);
            }
        }

        // The ID device's record, the DIP-switch menu (unless flag bit 17), the boot flags.
        if c!(fn_585a8) != 0 {
            let ctx = c!(fn_04010);
            if (c!(fn_57a7c, ctx) as i64) > 0 {
                let f = c!(fn_03f80);
                c!(fn_03f74, f | k!(0x8_0000));
            }
        }
        c!(fn_57894, fr!(F_REC), s!(S_JEN), 0, 0, fr!(F_ID));
        c!(fn_5862c);
        if c!(fn_585a8) != 0 {
            let f = c!(fn_03f80);
            if f & k!(0x2_0000) == 0 {
                cs!(fn_57844, S_DIP_HELP_A);
                cs!(fn_57844, S_DIP_HELP_B);
                cs!(fn_57844, S_DIP_HELP_C);
                cs!(fn_57844, S_DIP_HELP_D);
                cs!(fn_57844, S_DIP_PROMPT);
                c!(fn_57558, fr!(F_DIP_TEXT), k!(5), k!(5_000_000), s!(S_DIP_DEFAULT));
                st64!(V_TMPA, c!(fn_03f80));
                let dips = c!(fn_57afc, fr!(F_DIP_TEXT), 0, k!(16));
                c!(fn_03f74, k!(0x2_0000) | ld64!(V_TMPA) | dips << 48);
            }
        }
        c!(fn_57474, got!(GOT_BOOT_MASK));
        let f = c!(fn_03f80);
        if (shl!(f, 1) as i64) < 0 {
            cs!(fn_57844, S_DIP_SET, k!(15));
            iio_or!(k!(IIO_NO_IO));
        }
        let f = c!(fn_03f80);
        c!(fn_03fa4, (f >> 50) & 1);

        // The Hub memory configuration, from the PROM's data words.
        const CACHE_ERR_SIGNATURE: u64 = 0x0ead_0000;
        const CACHE_ERR_MASK: u64 = 0x0fff_0000;
        if c!(fn_585a8) != 0 {
            wr64(got!(GOT_PI_ERR_STACK_B), 0);
            st64!(V_ERR, sext32(rd64(got!(GOT_PI_ERR_STACK_A))));
            c!(fn_5ae40, ld64!(V_ERR));
            let err = ld64!(V_ERR);
            if err & k!(CACHE_ERR_MASK) == k!(CACHE_ERR_SIGNATURE) && err & 0x100 != 0 {
                c!(fn_573dc, 2);
            }
            c!(fn_57384, 14);
            let mut a0 = sext32(rd32(got!(GOT_PROM_09C)) as u64);
            if a0 == 0 {
                a0 = 1;
            }
            let cfg = rd64(got!(GOT_MD_CONFIG));
            let w8c = rd32(got!(GOT_PROM_08C)) as u64;
            let w88 = rd32(got!(GOT_PROM_088));
            let mut cfg = (cfg & got!(GOT_MD_CONFIG_KEEP)) | a0 << 44 | w8c << 49 | k!(5u64 << 35);
            if w88 == 0 {
                cfg |= k!(MD_BIT29);
            }
            wr64(got!(GOT_MD_CONFIG), cfg);
            c!(fn_57384, 15);
            c!(fn_572d8);
            c!(fn_57384, 87);
            c!(fn_57288);
            c!(fn_57384, 88);
            c!(fn_5714c, 63, k!(1), k!(1));
            c!(fn_57384, 89);
        }
        if c!(fn_585a8) != 0 {
            c!(fn_5706c, got!(GOT_PI_CRB_SFACTOR));
            let slot = ld8!(F_ID_SLOT);
            if slot > 0 && slot < 64 {
                let nasid = c!(fn_5ac1c);
                if (c!(fn_58b60, nasid, s!(S_NO_PF_WAR), 0, 0, 0) as i64) < 0 {
                    c!(fn_56e5c, 8);
                }
            }
        }
        wr64(got!(GOT_MD_B0), k!(1u64 << 62));
        wr64(got!(GOT_MD_B8), k!(1u64 << 62));
        wr64(got!(GOT_PI_CRB_SFACTOR), 8192);
        c!(fn_5862c);
        // flag7: the cache-error word shows the previous run died with the cache-error signature.
        let v = c!(fn_5ae34);
        st64!(V_FLAG7, (v & k!(CACHE_ERR_MASK) == k!(CACHE_ERR_SIGNATURE) && v & 0x100 != 0) as u64);
        c!(fn_5ae40, v & k!(!0x100u64));

        // The I/O scan (master only, unless I/O discovery is off); a slave takes the result from its frame.
        st64!(V_IO, 0);
        if c!(fn_585a8) != 0 {
            if rd64(got!(GOT_IIO_SCRATCH)) & k!(IIO_NO_IO) == 0 {
                c!(fn_57384, 82);
                cs!(fn_57844, S_BOOT_START);
                st64!(V_IO, c!(fn_56d68, got!(GOT_PI_BASE)));
                if (ld64!(V_IO) as i64) < 0 {
                    c!(fn_588e0, 160, k!(1));
                }
                c!(fn_57384, 86);
            }
        } else {
            st64!(V_IO, ld32!(F_IO_WORD));
        }
        c!(fn_5862c);
        if c!(fn_585a8) != 0 && (ld64!(V_IO) as i64) > 0 {
            c!(fn_57384, 83);
            let f1 = c!(fn_03f80);
            st64!(V_TMPA, if (shl!(f1, 13) as i64) >= 0 { 0 } else { k!(16) });
            let f2 = c!(fn_03f80);
            st64!(V_TMPA, ld64!(V_TMPA) | (f2 >> 49) & 1);
            let f3 = c!(fn_03f80);
            st64!(V_TMPA, sext32(ld64!(V_TMPA) | ((f3 >> 48) & 1) << 1));
            let nasid = c!(fn_5ac1c);
            c!(fn_56b9c, nasid, ld64!(V_TMPA), 0);
            let f4 = c!(fn_03f80);
            st64!(V_TMPB, c!(fn_56ad0, fr!(F_REC), ld64!(V_TMPA), (f4 >> 58) & 1, ld32!(F_MODNUM), 0));
            c!(fn_57384, 84);
            if (ld64!(V_TMPB) as i64) >= 0 {
                iio_or!(k!(IIO_IO_FOUND));
                c!(fn_56a24, fr!(F_REC));
            }
        }
        c!(fn_5862c);
        let f = c!(fn_03f80);
        c!(fn_57894, fr!(F_REC), s!(S_JIEN), (f >> 58) & 1, 0, fr!(F_ID));
        c!(fn_5862c);

        // The banner and the CPU lines.
        if c!(fn_585a8) != 0 {
            let version = rd64(got!(GOT_TABLE));
            cs!(fn_57844, S_BANNER, version);
            let rev = c!(fn_0411c, 15);
            cs!(fn_569cc, S_MASTER_CPU, rev);
        }
        c!(fn_5862c);
        if c!(fn_585a8) == 0 {
            let rev = c!(fn_0411c, 15);
            cs!(fn_569cc, S_SLAVE_CPU, rev);
        }
        c!(fn_5862c);

        // The master's report: PROM and BSS lengths, hub clock, Hub IO status, revision, error PC, the
        // other CPU's last LEDs.
        if c!(fn_585a8) != 0 {
            let prom_end = got!(GOT_PROM_END);
            let a1 = prom_end - got!(GOT_FLASH_BASE);
            let a2 = got!(GOT_BSS_END) - prom_end;
            let a3 = sext32(rd32(got!(GOT_PROM_098)) as u64);
            cs!(fn_569cc, S_PROM_LENGTHS, a1, a2, a3);
            let hz = rd64(got!(GOT_PROM_078));
            let (mhz, hz_frac) = div_million(hz);
            cs!(fn_569cc, S_HUB_CLOCK, mhz, hz_frac);
            let ilcsr = rd64(got!(GOT_IIO_ILCSR));
            cs!(fn_569cc, S_HUB_IO, ld64!(V_IO), ilcsr);
            let rev = c!(fn_569a8);
            let hub_rev = ((rd64(got!(GOT_NI_STATUS)) as i64) >> 4) as u64 & 0xf;
            let who = if ld32!(F_NO_MODULE) == 0 { s!(k!(S_MSC)) } else { s!(k!(S_PROM_BACKUP)) };
            cs!(fn_569cc, S_HUB_REV, hub_rev, ld32!(F_MODNUM), who, rev);
            st64!(V_TMPA, c!(fn_0411c, 30));
            let b = c!(fn_0411c, 30);
            cs!(fn_569cc, S_ERR_EPC, ld64!(V_TMPA), b);
            if (ld64!(V_PEER) as i64) > 0 {
                let v = c!(fn_58ac4, 30);
                cs!(fn_58a40, S_PEER_PLED, k!(30), v);
                cs!(fn_569cc, S_PEER_DIED, ld64!(V_PEER));
            }
        }
        c!(fn_5862c);
        if c!(fn_585a8) != 0 {
            cs!(fn_569cc, S_CONFIG_MEM);
            let nasid = c!(fn_5ac1c);
            let hz = rd64(got!(GOT_PROM_078));
            c!(fn_568ec, nasid, hz);
            c!(fn_566c8, 0, fr!(F_STATUS));
        }
        c!(fn_5862c);

        // The diagnostic level, DIP-switch reports and the secondary-cache test level, from the flags.
        st64!(V_MD28, (rd64(got!(GOT_MD_CONFIG)) & k!(0x1000_0000) != 0) as u64);
        let fa = c!(fn_03f80);
        st64!(V_LVL, (fa >> 49) & 1);
        let fb = c!(fn_03f80);
        st64!(V_LVL, sext32(ld64!(V_LVL) | ((fb >> 48) & 1) << 1));
        let fc = c!(fn_03f80);
        st64!(V_LVL2, (fc >> 52) & 1);
        let fd = c!(fn_03f80);
        st64!(V_LVL2, sext32(ld64!(V_LVL2) | ((fd >> 51) & 1) << 1));
        if eqi!(ld64!(V_LVL), 3) {
            let f = c!(fn_03f80);
            c!(fn_03f74, f | 0x80);
            if c!(fn_585a8) != 0 {
                cs!(fn_56610, S_MFG_MODE);
            }
        }
        c!(fn_5862c);
        let master = c!(fn_585a8) != 0;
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
                cs!(fn_57844, S_SKIP_DIAGS);
                st64!(V_LVL, 2);
            }
            let f = c!(fn_03f80);
            if (shl32!(f, 8) as i64) < 0 {
                cs!(fn_57844, S_DBG_SWITCHES);
            }
            if ld64!(V_LVL) != 0 {
                let p = rd64(fr!(F_TBL_LEVEL) + (ld64!(V_LVL) << 3));
                cs!(fn_57844, S_DIAG_LEVEL, p, ld64!(V_LVL));
            }
            let f = c!(fn_03f80);
            if (shl!(f, 13) as i64) < 0 {
                cs!(fn_57844, S_INFO_VERBOSE);
            }
            if ld64!(V_LVL2) != 0 {
                let p = rd64(fr!(F_TBL_STOP) + (ld64!(V_LVL2) << 3));
                cs!(fn_57844, S_STOP_AT, p, ld64!(V_LVL2));
            }
            let f = c!(fn_03f80);
            if (shl!(f, 10) as i64) < 0 {
                cs!(fn_57844, S_IGNORE_ENV);
            }
            let f = c!(fn_03f80);
            if (shl!(f, 9) as i64) < 0 {
                cs!(fn_57844, S_BYPASS_IO6);
            }
            let f = c!(fn_03f80);
            if (shl!(f, 8) as i64) < 0 {
                cs!(fn_57844, S_GIVE_UP_MASTER);
            }
        }
        c!(fn_5862c);
        if eqi!(ld64!(V_LVL2), 3) {
            c!(fn_05340, 0, k!(253), s!(S_DIP_REQUEST));
        }
        if c!(fn_585a8) != 0 && c!(fn_56548) == 0 {
            cs!(fn_57844, S_WAR_PANIC);
            c!(fn_05340, 0, k!(253), s!(S_WAR_FAILED));
        }
        c!(fn_5862c);
        if c!(fn_585a8) == 0 && c!(fn_56548) == 0 {
            cs!(fn_57844, S_WAR_PANIC);
            c!(fn_05340, 0, k!(253), s!(S_WAR_FAILED));
        }

        // NI scratch registers 0 and 1 (master).
        c!(fn_5862c);
        if c!(fn_585a8) != 0 {
            let nasid = c!(fn_5ac1c);
            if (c!(fn_58b60, nasid, s!(S_OVERRIDE_NIC), fr!(F_NIC_TEXT), 0, 0) as i64) >= 0 {
                let v = c!(fn_57afc, fr!(F_NIC_TEXT), 0, 0);
                st64!(F_NIC, v);
            } else {
                let nasid = c!(fn_5ac1c);
                let r = c!(fn_562cc, nasid, 0, fr!(F_NIC)) as i64;
                let v = ld64!(F_NIC);
                if r < 0 || v == 0 || eqm1!(v) {
                    cs!(fn_569cc, S_NIC_BROKEN);
                    let no_io = rd64(got!(GOT_IIO_SCRATCH)) & k!(IIO_NO_IO) != 0;
                    let nic = ld64!(F_REC_NIC);
                    if !no_io {
                        st64!(F_NIC, nic);
                    }
                    if !no_io && nic != 0 {
                        cs!(fn_57844, S_USING_BASEIO_NIC);
                    } else {
                        st64!(V_TMPB, c!(fn_569a8));
                        let t = c!(fn_5ad4c);
                        st64!(F_NIC, (ld64!(V_TMPB) & k!(0xffff_ffff)).wrapping_mul(t));
                        cs!(fn_57844, S_NO_BASEIO);
                    }
                }
            }
            let nic = ld64!(F_NIC);
            cs!(fn_569cc, S_HUB_NIC, nic);
            let nasid = c!(fn_5ac1c);
            st64!(V_FOUND, 1);
            if (c!(fn_58b60, nasid, s!(S_GLOBAL_MASTER), 0, 0, 0) as i64) < 0 {
                let nasid = c!(fn_5ac1c);
                st64!(V_FOUND, ((c!(fn_58b60, nasid, s!(S_FORCE_CONSOLE), 0, 0, 0) as i64) >= 0) as u64);
            }
            st64!(V_IOFOUND, 0);
            if rd64(got!(GOT_IIO_SCRATCH)) & k!(IIO_IO_FOUND) != 0 {
                st64!(V_IOFOUND, k!(0x1_0000));
            }
            st64!(V_FL, c!(fn_03f80));
            let rev = c!(fn_569a8);
            let ni1 = got!(GOT_NI_SCRATCH1);
            let old = rd64(ni1);
            let lvl2 = ld64!(V_LVL2);
            let mut v = ((eqi!(lvl2, 1) as u64) << 18) | ((eqi!(lvl2, 2) as u64) << 19);
            let mut a3 = old | ld64!(V_IOFOUND);
            a3 |= (if ld64!(V_FOUND) != 0 { k!(0x20_0000) } else { 0 }) | (if ld64!(V_FL) & k!(0x8_0000) != 0 { k!(0x80_0000) } else { 0 });
            v |= a3;
            v |= (if ld64!(V_MD28) != 0 { k!(1u64 << 48) } else { 0 }) | rev << 40;
            let tbl = got!(GOT_TABLE);
            v |= (rd8(tbl + 8) as u64) << 24 | (rd8(tbl + 9) as u64) << 32;
            v |= ld32!(F_MODNUM) << 56 | ld32!(F_NO_MODULE) << 55;
            wr64(ni1, v);
            let back = rd64(ni1);
            cs!(fn_569cc, S_SR1, back);
            let ni0 = got!(GOT_NI_SCRATCH0);
            wr64(ni0, ld64!(F_NIC) & k!(u64::MAX >> 16));
            let back = rd64(ni0);
            cs!(fn_569cc, S_SR0, back);
        }
        c!(fn_5862c);
        // s8: the module number, the master's own or (slave) its copy in NI scratch register 1.
        st64!(V_MODULE, ld32!(F_MODNUM));
        if c!(fn_585a8) == 0 {
            st64!(V_TMPB, rd64(got!(GOT_NI_SCRATCH1)));
            c!(fn_5714c, 63, k!(1), 0);
            st64!(V_MODULE, ld64!(V_TMPB) >> 56);
        }
        c!(fn_5862c);
        c!(fn_57384, 92);
        if c!(fn_585a8) != 0 && nei!(ld64!(V_LVL), 2) && c!(fn_56038, ld64!(V_LVL)) != 0 {
            st64!(V_TMPB, c!(fn_569a8));
            let cpu = c!(fn_5aa80);
            cs!(fn_57844, S_INTRPT_FAILED, ld64!(V_MODULE), ld64!(V_TMPB), cpu);
        }
        c!(fn_5862c);
        if c!(fn_585a8) == 0 && nei!(ld64!(V_LVL), 2) && c!(fn_56038, ld64!(V_LVL)) != 0 {
            st64!(V_TMPB, c!(fn_569a8));
            let cpu = c!(fn_5aa80);
            cs!(fn_57844, S_INTRPT_FAILED, ld64!(V_MODULE), ld64!(V_TMPB), cpu);
        }

        // Memory: the slot scans (the master's pass, then the slave's).
        c!(fn_5862c);
        st64!(V_MD, rd64(got!(GOT_MD_CONFIG)));
        let nasid = c!(fn_5ac1c);
        c!(fn_55fd8, nasid, fr!(F_SCAN_EXTRA));
        if c!(fn_585a8) != 0 {
            let md = ld64!(V_MD);
            st64!(F_MD_BIT29, md & k!(MD_BIT29));
            if (shl32!(md, 2) as i64) >= 0 {
                wr64(got!(GOT_MD_CONFIG), md | k!(MD_BIT29));
            }
            st64!(V_TMPA, 0);
            let f = c!(fn_03f80);
            if (shl!(f, 7) as i64) >= 0 {
                let nasid = c!(fn_5ac1c);
                if (c!(fn_58b60, nasid, s!(S_DISABLE_MEM_MASK), fr!(F_SLOTS), 0, 0) as i64) >= 0 {
                    st64!(V_TMPA, c!(fn_55f48, fr!(F_SLOTS)));
                }
            }
            wr64(got!(GOT_MD_210018), ld64!(V_TMPA));
        }
        st64!(V_PASS, 0);
        while nei!(ld64!(V_PASS), 2) {
            // Pass 0 is the master's, pass 1 the slave's.
            let on_master = c!(fn_585a8) != 0;
            let pass = ld64!(V_PASS);
            if pass == 0 && on_master || eqi!(pass, 1) && !on_master {
                cs!(fn_57844, S_MEM_TESTING);
                st64!(V_SLOT, 0);
                while nei!(ld64!(V_SLOT), 8) {
                    let nasid = c!(fn_5ac1c);
                    let clock = rd64(got!(GOT_NODE_BASE) + (nasid << 32) + 112);
                    st64!(V_MHZ, div_million(clock).0);
                    let nasid = c!(fn_5ac1c);
                    c!(fn_55e9c, nasid, ld64!(V_SLOT), fr!(F_BANK_A), fr!(F_BANK_B));
                    st64!(V_REV, c!(fn_569a8));
                    let bank_b = ld64!(F_BANK_B);
                    let mhz = ld64!(V_MHZ);
                    if bank_b == k!(0x1000_0000) && (eqi!(mhz, 180) || eqi!(mhz, 195)) {
                        cs!(fn_57844, S_DIMM_BANKS, ld64!(V_MODULE), ld64!(V_REV), ld64!(V_SLOT));
                        let st = rd64(got!(GOT_MD_210018)) | bit!(ld64!(V_SLOT)) << 1 | 1;
                        wr64(got!(GOT_MD_210018), st);
                        cs!(fn_57844, S_BANK_DISABLED, ld64!(V_SLOT), ld64!(V_MODULE), ld64!(V_REV));
                    } else if bank_b != 0 {
                        if rd64(got!(GOT_MD_210018)) & (bit!(ld64!(V_SLOT)) << 1) == 0 {
                            if ld64!(V_LVL) & 1 != 0 {
                                cs!(fn_57844, S_NL);
                                cs!(fn_57844, S_MEM_TEST, ld64!(V_REV), ld64!(V_SLOT));
                            }
                            let a1 = k!(XK_UNCACHED_96) | (k!(u64::MAX >> 24) & ld64!(F_BANK_A));
                            if (c!(fn_55a98, ld64!(V_MD28), a1, 0) as i64) >= 0 {
                                if ld64!(V_LVL) & 1 != 0 {
                                    cs!(fn_57844, S_PASS);
                                }
                            } else {
                                cs!(fn_57844, S_NL);
                                cs!(fn_57844, S_BOX);
                                cs!(fn_57844, S_BOX_BANK, ld64!(V_SLOT));
                                cs!(fn_57844, S_BOX_SLOT, ld64!(V_REV));
                                cs!(fn_57844, S_BOX);
                                let st = rd64(got!(GOT_MD_210018));
                                wr64(got!(GOT_MD_210018), st | bit!(ld64!(V_SLOT)) << 1 | 1);
                                cs!(fn_57844, S_BANK_DISABLED, ld64!(V_SLOT), ld64!(V_MODULE), ld64!(V_REV));
                            }
                        }
                    }
                    st64!(V_SLOT, ld64!(V_SLOT) + 1);
                }
                cs!(fn_57844, S_DONE);
            }
            c!(fn_5862c);
            st64!(V_PASS, ld64!(V_PASS) + 1);
        }
        if c!(fn_585a8) != 0 && ld64!(F_MD_BIT29) == 0 {
            let v = rd64(got!(GOT_MD_CONFIG));
            wr64(got!(GOT_MD_CONFIG), v & !k!(MD_BIT29));
        }
        c!(fn_5862c);
        let cfg = rd64(got!(GOT_MD_CONFIG));
        let st = rd64(got!(GOT_MD_210018));
        if st & 2 != 0 || cfg & 7 == 0 {
            if (cfg >> 3) & 7 == 0 || st & 4 != 0 {
                cs!(fn_57844, S_NO_RAM);
                cs!(fn_57844, S_ADD_RAM);
                c!(fn_55918, 152);
            } else if c!(fn_585a8) != 0 {
                cs!(fn_57844, S_SWAP_BANKS);
                let nasid = c!(fn_5ac1c);
                c!(fn_559cc, nasid, k!(2));
            }
        }
        c!(fn_5862c);
        if c!(fn_585a8) != 0 {
            if rd64(got!(GOT_MD_210018)) & 1 == 0 {
                wr8(fr!(F_SLOTS), 0);
            } else {
                let mut p = fr!(F_SLOTS);
                let mut i = 0u64;
                while nei!(i, 8) {
                    if rd64(got!(GOT_MD_210018)) & (bit!(i) << 1) != 0 {
                        wr8(p, 48 + i as u8);
                        p += 1;
                    }
                    i += 1;
                }
                wr8(p, 0);
            }
        }
        c!(fn_5862c);
        if nei!(ld64!(V_LVL), 2) && ld64!(V_LVL) != 0 {
            let f = c!(fn_03f80);
            c!(fn_03f74, f | 0x400);
        }
        c!(fn_57474, 1024);
        if c!(fn_585a8) != 0 {
            cs!(fn_57844, S_COPYING);
        }
        c!(fn_5862c);
        asm!(".set push\n .set noreorder\n j {b}\n nop\n .set pop", b = sym main_post, options(noreturn));
    }
}

// The rest of the routine, from the copy of the PROM into RAM on. The body above runs once, before the copy,
// and is not in the RAM copy; this part is, so ovf_layout.py places it below the copy end.
#[inline(never)]
#[unsafe(export_name = "rb_fn_58c3c_post")]
#[unsafe(link_section = ".text.ovf.fn_58c3c.post")]
unsafe extern "C" fn main_post() -> ! {
    unsafe {
        if c!(fn_585a8) != 0 {
            let bit = rd32(got!(GOT_PROM_0A8)) & 1;
            let arg = if bit != 0 { k!(2) } else { ld64!(V_LVL) };
            if (c!(fn_55738, arg) as i64) < 0 {
                let v = c!(fn_58ac4, 42);
                cs!(fn_58a40, S_DOWNLOAD_PROM, k!(42), v);
                c!(fn_55918, 155);
            }
        }
        if c!(fn_585a8) != 0 {
            cs!(fn_57844, S_DONE);
        }
        c!(fn_5862c);
        c!(fn_5571c, 10);
        cs!(fn_569cc, S_SWITCH_UALIAS);
        c!(fn_556d8, 10);
        c!(fn_57384, 60);
        c!(fn_059a0);
        c!(fn_57384, 61);
        c!(fn_5571c, 10);
        cs!(fn_569cc, S_NOW_UALIAS);
        c!(fn_556d8, 10);

        // The master applies DisableA / DisableB (a first field of 32 counts early-init failures).
        if c!(fn_585a8) != 0 {
            macro_rules! apply_disable {
                ($name:expr, $cnt_name:expr, $cnt:expr, $entry:expr, $fmt:expr) => {
                    let nasid = c!(fn_5ac1c);
                    if (c!(fn_58b60, nasid, s!($name), fr!(F_VAR), 0, 0) as i64) >= 0 {
                        let colon = c!(fn_5566c, fr!(F_VAR), k!(58));
                        if colon != 0 {
                            wr8(colon, 0);
                            if eqi!(c!(fn_55590, fr!(F_VAR)), 32) {
                                let nasid = c!(fn_5ac1c);
                                c!(fn_58b60, nasid, s!($cnt_name), fr!($cnt), s!(S_ZERO), 0);
                                st64!(V_N, c!(fn_55590, fr!($cnt)));
                                c!(fn_581b4, fr!($entry), s!($fmt), ld64!(V_N));
                                let nasid = c!(fn_5ac1c);
                                c!(fn_55220, nasid, s!($name), 0, fr!($entry), 0, k!(1));
                                c!(fn_581b4, fr!($cnt), s!(S_DEC), addiu1!(ld64!(V_N)));
                                let nasid = c!(fn_5ac1c);
                                c!(fn_55104, nasid, s!($cnt_name), fr!($cnt), 0);
                            }
                        }
                    }
                };
            }
            apply_disable!(S_DISABLE_A, S_EARLY_CNT_A, F_CNT_A, F_ENTRY_A, S_ENABLE_A);
            apply_disable!(S_DISABLE_B, S_EARLY_CNT_B, F_CNT_B, F_ENTRY_B, S_ENABLE_B);
            let nasid = c!(fn_5ac1c);
            c!(fn_55030, nasid, s!(S_FORCE_CONSOLE), 0);
            if ld32!(F_NO_MODULE) == 0 && ld64!(V_MODULE) != 0 {
                c!(fn_581b4, fr!(F_MODULE_TEXT), s!(S_DEC), ld64!(V_MODULE));
                let nasid = c!(fn_5ac1c);
                let name = if rd32(got!(GOT_PROM_090)) == 0 { k!(S_LAST_MODULE_VAR) } else { k!(S_MODULE_VAR) };
                c!(fn_55104, nasid, s!(name), fr!(F_MODULE_TEXT), 0);
            }
            if (c!(fn_54f1c, ld64!(V_LVL)) as i64) < 0 {
                let v = c!(fn_58ac4, 42);
                cs!(fn_58a40, S_DOWNLOAD_PROM, k!(42), v);
                let cfg = rd64(got!(GOT_MD_CONFIG));
                c!(fn_54ecc, 2, s!(S_CLEAR_FAILED), cfg);
                c!(fn_55918, 155);
            }
        }
        c!(fn_5862c);
        c!(fn_54e84);
        c!(fn_5862c);
        if c!(fn_585a8) != 0 {
            wr32(got!(GOT_PROM_END_WORD), 0);
            let nasid = c!(fn_5ac1c);
            let found = (c!(fn_58b60, nasid, s!(S_VERBOSE), 0, 0, 0) as i64) >= 0;
            let old = rd32(got!(GOT_PROM_END_WORD));
            wr32(got!(GOT_PROM_END_WORD), if found { k!(1) as u32 } else { old });
        }
        c!(fn_5862c);
        let f = c!(fn_03f80);
        if (shl!(f, 7) as i64) >= 0 && c!(fn_585a8) != 0 && c!(fn_54e20, fr!(F_SLOTS)) != 0 {
            let nasid = c!(fn_5ac1c);
            c!(fn_54d88, nasid, fr!(F_SLOTS));
        }
        c!(fn_5862c);
        if c!(fn_585a8) != 0 {
            c!(fn_581b4, fr!(F_PREMIUM_TEXT), s!(S_HEX), ld16!(F_STATUS));
            c!(fn_55104, 0, s!(S_PREMIUM), fr!(F_PREMIUM_TEXT), 0);
        }
        c!(fn_5862c);
        c!(fn_5862c);
        let cpu = c!(fn_5aa80);
        c!(fn_04004, if cpu == 0 { got!(GOT_CTX_CPU0) } else { got!(GOT_CTX_CPU1) });
        st64!(V_TMPA, c!(fn_5ac1c));
        let ctx = c!(fn_04010);
        c!(fn_58438, ctx, ld64!(V_TMPA));
        if c!(fn_585a8) != 0 {
            c!(fn_54d54);
            let nasid = c!(fn_5ac1c);
            let a = k!(XK_UNCACHED_96) | ((nasid << 32 | got!(GOT_BD_F000)) & k!(u64::MAX >> 24));
            c!(fn_549dc, a, fr!(F_REC), k!(56));
        }
        c!(fn_5862c);
        c!(fn_5571c, 10);
        if eqi!(ld64!(V_LVL), 2) {
            cs!(fn_569cc, S_SKIP_SCACHE);
            c!(fn_556d8, 10);
        } else {
            let size = c!(fn_03070);
            cs!(fn_569cc, S_SCACHE_TEST_MSG, ((size as u32 as i32) >> 20) as u64);
            c!(fn_556d8, 10);
            c!(fn_57384, 6);
            st64!(V_FAILED, c!(fn_035f4, fr!(F_REGS)));
            if ld64!(V_FAILED) == 0 {
                cs!(fn_548b0, S_SCACHE_TEST, ld64!(V_LVL));
            } else {
                st64!(V_TEXT, c!(fn_58ac4, ld64!(V_FAILED)));
                c!(fn_581b4, fr!(F_CACHE_TEXT), s!(S_ID_STR), ld64!(V_FAILED), ld64!(V_TEXT));
                st64!(V_TMPA, if c!(fn_5aa80) == 0 { k!(S_DISABLE_A) } else { k!(S_DISABLE_B) });
                let a0 = c!(fn_549b8);
                c!(fn_54924, a0, fr!(F_CACHE_OUT));
                c!(fn_5571c, 10);
                let nasid = c!(fn_5ac1c);
                c!(fn_55220, nasid, s!(ld64!(V_TMPA)), fr!(F_CACHE_TEXT), ld64!(V_TEXT), 0, 0);
                cs!(fn_58a40, S_SCACHE_TEST, sext32(0u64.wrapping_sub(ld64!(V_FAILED))), ld64!(V_TEXT));
                st64!(V_TMPB, c!(fn_569a8));
                let cpu = c!(fn_5aa80);
                cs!(fn_57844, S_SCACHE_FAILED, ld64!(V_MODULE), ld64!(V_TMPB), cpu);
                // The register state, ten words: seven in registers, three passed on the stack.
                let w = |i: u64| rd64(fr!(F_REGS) + 8 * i);
                st64!(F_OUT, w(7));
                st64!(F_OUT + 8, w(8));
                st64!(F_OUT + 16, w(9));
                cs!(fn_57844, S_CACHE_REGS, w(0), w(1), w(2), w(3), w(4), w(5), w(6));
                c!(fn_556d8, 10);
                c!(fn_57384, 133);
                c!(fn_5ad88, k!(2_000_000));
                c!(fn_548fc);
            }
        }
        c!(fn_0356c);
        c!(fn_5862c);
        st64!(V_CPU, c!(fn_5aa80));
        c!(fn_5571c, 10);
        cs!(fn_569cc, S_SWITCH_STACK);
        c!(fn_556d8, 10);
        c!(fn_5862c);
        c!(fn_57384, 64);
        c!(fn_54888, fr!(F_ID));
        let r = c!(fn_045f8, got!(GOT_COPY_ENTRY), ld64!(V_IO), ld64!(V_LVL), k!(6), sext32(ld64!(V_CPU) << 16).wrapping_add(got!(GOT_UALIAS)));
        // SGI's epilogue.
        asm!(
            ".set push\n .set noreorder\n ld $16, 1144($29)\n ld $17, 1152($29)\n ld $18, 1128($29)\n ld $19, 1112($29)\n \
             ld $20, 1136($29)\n ld $21, 1104($29)\n ld $22, 1096($29)\n ld $23, 1120($29)\n ld $30, 1024($29)\n \
             ld $31, 1032($29)\n jr $31\n daddiu $29, $29, 1184\n .set pop",
            in("$2") r, options(noreturn)
        )
    }
}
