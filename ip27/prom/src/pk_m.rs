//! Work package m: flash 0x57e78 to 0x595cc, the node start-up helpers and the PROM's main routine.
//! Specified in docs/research/specs/spec-ip27prom-m.md.
//!
//! SGI's code reaches every address constant through its global-pointer table (a flash table the
//! register `$gp` points at); `got!` makes the same load. A function that fills buffers SGI's callees
//! read lowers the stack pointer to where SGI's frame put it (`sgi_frame!`): callees read uninitialised
//! stack words, so their stack addresses must match SGI's.

use core::arch::asm;
use core::mem::MaybeUninit;

use crate::hw::{rd8, rd64, wr8, wr16, wr32, wr64};

unsafe extern "C" {
    fn fn_03f74(flags: u64);
    fn fn_03f80() -> u64;
    fn fn_03f8c(v: u64);
    fn fn_03f98() -> u64;
    fn fn_04010() -> u64;
    fn fn_045bc(spins: u64);
    fn fn_164c4(code: u64) -> u64;
    fn fn_16680(ctx: u64, name: u64, buf: u64, flags: u64) -> i64;
    fn fn_1bc5c(ctx: u64, nasid: u64, flags: u64) -> i64;
    fn fn_25c88(ctx: u64) -> i64;
    fn fn_25d0c(ctx: u64, hi: u64, lo: u64) -> i64;
    fn fn_26310(sink: u64, buf: u64, fmt: u64, args: u64);
    fn fn_39098(state: u64, deadline: u64);
    fn fn_4667c(buf: u64, len: u64);
    fn fn_4cf50(dst: u64, src: u64);
    fn fn_53f34(ctx: u64, a: u64, b: u64, c: u64) -> i64;
    fn fn_541c0(ctx: u64, a: u64) -> i64;
    fn fn_5435c(ctx: u64, a1: u64, a2: u64, a3: u64, a4: u64, a5: u64, a6: u64, a7: u64);
    fn fn_546b0(a: u64, b: u64);
    fn fn_54794(ctx: u64, buf: u64, len: u64) -> i64;
    fn fn_5485c(nasid: u64) -> u64;
    fn fn_55590(s: u64) -> u64;
    fn fn_5566c(s: u64, c: u64) -> u64;
    fn fn_556d8(a: u64);
    fn fn_57844(fmt: u64, a1: u64, a2: u64, a3: u64);
    fn fn_5aa80() -> u64;
    fn fn_5ab14(code: u64);
    fn fn_588e0(code: u64, flags: u64);
    fn fn_5ad88(us: u64);
    fn fn_5ac1c() -> u64;
    fn fn_5ad4c() -> u64;
}

/// `ld` from SGI's global-pointer table: slot offsets from `$gp`, each commented with the value the
/// image holds there.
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

/// Hide a value from the optimiser so it is computed where it is used instead of being kept in a
/// callee-saved register across calls.
#[inline(always)]
fn opaque(x: u64) -> u64 {
    let y: u64;
    unsafe { asm!("/* {v} */", v = inout(reg) x => y, options(nomem, nostack, preserves_flags)) };
    y
}

/// Zero that the optimiser cannot fold, taken from `x` where it is used (it would otherwise keep a
/// constant in a callee-saved register for a return value, which changes the frame size).
#[inline(always)]
fn zero_after(x: u64) -> u64 {
    opaque(x).wrapping_sub(opaque(x))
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
/// A constant loaded where it is used, so the optimiser cannot hoist it into a saved register.
macro_rules! imm {
    ($v:expr) => {{
        let r: u64;
        asm!("li {r}, {v}", r = out(reg) r, v = const $v as i64, options(nomem, nostack, preserves_flags));
        r
    }};
}
/// The stack pointer, read where it is used so no register holds it across calls.
macro_rules! fb {
    () => {{
        let r: u64;
        asm!("move {r}, $sp", r = out(reg) r, options(nomem, nostack, preserves_flags));
        r
    }};
}

const GOT_STR: i32 = -31024; // 0xc00000001fc5dfe8, string table base
const GOT_STR2: i32 = -31000; // 0xc00000001fc65fe8, second string table base
const GOT_STR3: i32 = -30968; // 0xc00000001fc6dfe8, third string table base
const GOT_SPRINTF_SINK: i32 = -30960; // 0xc00000001fc32728, character sink for formatting into memory
const GOT_IIO_SCRATCH0: i32 = -30920; // 0x9200000001400150
const GOT_PI_CPU_NUM: i32 = -30912; // 0x9200000001000020
const GOT_PI_BASE: i32 = -30576; // 0x9200000001000000
const GOT_PI_CPU_PRESENT_A: i32 = -30032; // 0x9200000001000040
const GOT_PI_CPU_PRESENT_B: i32 = -30016; // 0x9200000001000048
const GOT_PI_CPU_ENABLE_A: i32 = -29400; // 0x9200000001000050
const GOT_PI_CPU_ENABLE_B: i32 = -29408; // 0x9200000001000058
const GOT_PI_WAIT_STATE: i32 = -30864; // 0x9200000001000090
const GOT_PI_INT_PEND1: i32 = -30056; // 0x92000000010000a0
const GOT_PI_RT_COMPARE_A: i32 = -29384; // 0x9200000001000108
const GOT_PI_RT_COMPARE_B: i32 = -29392; // 0x9200000001000110
const GOT_NI_SCRATCH0: i32 = -30616; // 0x9200000001600100
const GOT_HUB_1A2_0000: i32 = -30784; // 0x9200000001a20000

/// Byte offsets from the string table base (STR) of the strings these routines name.
const STR_DISABLE_A: u64 = 1568; // "DisableA"
const STR_DISABLE_B: u64 = 1584; // "DisableB"
const STR_EARLY_INIT_CNT_A: u64 = 3312; // "EarlyInitCntA"
const STR_EARLY_INIT_CNT_B: u64 = 3328; // "EarlyInitCntB"
const STR_ZERO: u64 = 1320; // "0"
/// The "dsp " prefix of the display-name string, in the second string table.
const STR2_DSP: u64 = 26080;
/// The "error reading" format of fn_58b60, in the third string table.
const STR3_ERROR_READING: u64 = 16688;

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
        let cpu = fn_5aa80();
        let mut a_on = (env_lookup(fn_5ac1c(), got!(GOT_STR) + STR_DISABLE_A, fb!() + A, 0, 0) >= 0) as u64;
        let mut b_on = (env_lookup(fn_5ac1c(), got!(GOT_STR) + STR_DISABLE_B, fb!() + B, 0, 0) >= 0) as u64;
        env_lookup(fn_5ac1c(), got!(GOT_STR) + STR_EARLY_INIT_CNT_A, fb!() + TEXT_A, got!(GOT_STR) + STR_ZERO, 0);
        env_lookup(fn_5ac1c(), got!(GOT_STR) + STR_EARLY_INIT_CNT_B, fb!() + TEXT_B, got!(GOT_STR) + STR_ZERO, 0);
        wr64(fb!() + COUNT_A, fn_55590(fb!() + TEXT_A));
        wr64(fb!() + COUNT_B, fn_55590(fb!() + TEXT_B));
        // A value "NN:MM" is cut at the colon; a first field that reads as 32 keeps the variable's
        // effect only while the count stays under 1000.
        let colon = fn_5566c(fb!() + A, 58);
        if colon != 0 {
            wr8(colon, 0);
            a_on &= if fn_55590(fb!() + A) != 32 {
                1
            } else if fn_55590(fb!() + A) != 32 || (rd64(fb!() + COUNT_A) as i64) < 1000 {
                0
            } else {
                1
            };
        }
        let colon = fn_5566c(fb!() + B, 58);
        if colon != 0 {
            wr8(colon, 0);
            b_on &= if fn_55590(fb!() + B) != 32 {
                1
            } else if fn_55590(fb!() + B) != 32 || (rd64(fb!() + COUNT_B) as i64) < 1000 {
                0
            } else {
                1
            };
        }
        let clear_ni = if a_on != 0 {
            b_on != 0 || rd64(got!(GOT_PI_CPU_PRESENT_B)) == 0
        } else {
            b_on != 0 && rd64(got!(GOT_PI_CPU_PRESENT_A)) == 0
        };
        if clear_ni {
            wr64(got!(GOT_NI_SCRATCH0), 0);
        }
        wait_for_pi_handshake();
        if (a_on != 0 && cpu == 0) || (b_on != 0 && cpu != 0) {
            let n = rd64(got!(GOT_PI_CPU_NUM));
            wr64(got!(GOT_PI_BASE) + (n << 3) + PI_PROGRESS, 154);
            fn_5ab14(154);
            let (bit, enable) = if cpu == 0 {
                (SCR_CPU_B_OFF, got!(GOT_PI_CPU_ENABLE_A))
            } else {
                (SCR_CPU_A_OFF, got!(GOT_PI_CPU_ENABLE_B))
            };
            let scratch = got!(GOT_IIO_SCRATCH0);
            let v = rd64(scratch) & !bit;
            wr64(scratch, v);
            wr64(enable, 0);
        }
        fn_045bc(200);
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
        let ctx = fn_04010();
        let rec = rd64(fb!() + REC);
        if rec != 0 {
            wr8(fb!(), rd8(rec + 5));
            wr8(fb!() + 1, rd8(rec + 6));
        } else if fn_25d0c(ctx, fb!(), fb!() + 1) < 0 {
            wr8(fb!(), 0);
            wr8(fb!() + 1, 0);
        }
        let reply = fn_25c88(ctx);
        wr64(fb!() + REC, reply as u64);
        if reply >= 0 {
            let flags = fn_03f80();
            let id0 = rd8(fb!()) as u64;
            let id1 = rd8(fb!() + 1) as u64;
            let bit23 = if id0 | id1 != 0 { 0x80_0000 } else { 0 };
            fn_03f74(bit23 | (flags & 0x0000_ffff_ffff_ffff) | id0 << 56 | (id1 ^ (rd64(fb!() + REC) & 0xff)) << 48 | 0x2_0000);
        }
        sgi_frame_end!(16);
    }
}

/// 0x581b4: format into the buffer at `buf` (a printf-style `sprintf`); the extra arguments are spilled
/// to the frame where the formatter reads them as a va_list. Returns 0.
#[inline(never)]
#[unsafe(export_name = "rb_fn_581b4")]
#[unsafe(link_section = ".text.ovf.fn_581b4")]
pub unsafe extern "C" fn format_string(buf: u64, fmt: u64, a2: u64, a3: u64, a4: u64, a5: u64, a6: u64, a7: u64) -> u64 {
    #[repr(C)]
    struct Frame {
        buf: u64,
        fmt: u64,
        a2: u64,
        a3: u64,
        a4: u64,
        a5: u64,
        a6: u64,
        a7: u64,
    }
    unsafe {
        let mut f = MaybeUninit::<Frame>::uninit();
        let fp = f.as_mut_ptr();
        wr64(&raw mut (*fp).buf as u64, buf);
        wr64(&raw mut (*fp).a7 as u64, a7);
        wr64(&raw mut (*fp).a6 as u64, a6);
        wr64(&raw mut (*fp).a5 as u64, a5);
        wr64(&raw mut (*fp).a4 as u64, a4);
        wr64(&raw mut (*fp).fmt as u64, fmt);
        wr64(&raw mut (*fp).a3 as u64, a3);
        wr64(&raw mut (*fp).a2 as u64, a2);
        fn_26310(got!(GOT_SPRINTF_SINK), &raw mut (*fp).buf as u64, fmt, &raw mut (*fp).a2 as u64);
        wr8(rd64(&raw mut (*fp).buf as u64), 0);
        0
    }
}

/// 0x5820c: put "dsp " and the first 8 characters of `name` (padded with spaces) in the context's
/// display-name field at +440, then run the two driver calls that publish it. Returns 0 or the failing
/// call's negative result.
#[inline(never)]
#[unsafe(export_name = "rb_fn_5820c")]
#[unsafe(link_section = ".text.fn_5820c")]
pub unsafe extern "C" fn set_display_name(ctx: u64, name: u64) -> i64 {
    unsafe {
        format_string(ctx + 440, got!(GOT_STR2) + STR2_DSP, 0, 0, 0, 0, 0, 0);
        let mut src = name;
        let mut c = rd8(src);
        let mut i = 0;
        loop {
            if c != 0 {
                src += 1;
                wr8(ctx + i + 444, c);
            } else {
                wr8(ctx + i + 444, 32);
            }
            i += 1;
            if i == 8 {
                break;
            }
            c = rd8(src);
        }
        wr8(ctx + 452, 0);
        let r = fn_541c0(ctx, 0);
        if r < 0 {
            return r;
        }
        let r = fn_53f34(ctx, 0, 0, 0);
        if r < 0 {
            return r;
        }
        0
    }
}

/// 0x582e8: read the 16 bytes at 0x700..0x70f of the node's ID device (the bus device at 0x50 plus the
/// address's bits 10:8) into `out`, one transfer per byte under the 5,000,000-tick bus lock.
#[inline(never)]
#[unsafe(export_name = "rb_fn_582e8")]
#[unsafe(link_section = ".text.ovf.fn_582e8")]
pub unsafe extern "C" fn read_module_id_bytes(ctx: u64, out: u64) {
    // Frame offsets: the address byte, two out parameters of the transfer, the data byte, then this
    // function's own state. The transfer's three stack arguments sit below, at 0..24.
    const ADDR: u64 = 32;
    const OUT4: u64 = 48;
    const DATA: u64 = 56;
    const OUT7: u64 = 72;
    const CTX: u64 = 80;
    const OUT: u64 = 88;
    const A: u64 = 96;
    unsafe {
        sgi_frame!(128);
        wr64(fb!() + CTX, ctx);
        wr64(fb!() + OUT, out);
        wr64(fb!() + A, 0x700);
        while rd64(fb!() + A) != 0x710 {
            wr8(fb!() + ADDR, rd64(fb!() + A) as u8);
            fn_546b0(15, imm!(5_000_000));
            // Three stack arguments (an int at +4, a long at +8, an int at +20), written as SGI does.
            wr32(fb!() + 20, 0);
            wr64(fb!() + 8, imm!(1_000_000));
            wr32(fb!() + 4, imm!(-1) as u32);
            fn_5435c(
                rd64(fb!() + CTX),
                (rd64(fb!() + A) >> 8 & 7 | 0x50) & 0xff,
                fb!() + ADDR,
                1,
                fb!() + OUT4,
                fb!() + DATA,
                1,
                fb!() + OUT7,
            );
            fn_556d8(15);
            wr8(rd64(fb!() + OUT) + (rd64(fb!() + A) - 0x700), rd8(fb!() + DATA));
            wr64(fb!() + A, rd64(fb!() + A) + 1);
        }
        sgi_frame_end!(128);
    }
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
        if cb != 0 && fn_54794(ctx, fb!(), 96) >= 0 {
            let cb: unsafe extern "C" fn(u64, u64) = core::mem::transmute(cb);
            loop {
                cb(arg, fb!());
                if fn_54794(ctx, fb!(), 96) < 0 {
                    break;
                }
            }
        }
        sgi_frame_end!(96);
        0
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
        fn_4667c(ctx, 632);
        wr32(ctx + 436, 1);
        wr32(ctx + 432, -1i32 as u32);
        wr16(ctx, rd64(fb!()) as u16);
        sgi_frame_end!(16);
    }
}

/// 0x5847c: wait up to `ticks` of the real-time counter for the low byte of node `nasid`'s register at
/// local address 0x01a2_0000 to change. Returns 1 when it changed, 0 on timeout.
#[inline(never)]
#[unsafe(export_name = "rb_fn_5847c")]
#[unsafe(link_section = ".text.fn_5847c")]
pub unsafe extern "C" fn wait_remote_byte_change(nasid: u64, ticks: u64) -> u64 {
    unsafe {
        let start = fn_5ad4c();
        let reg = (nasid << 32).wrapping_add(got!(GOT_HUB_1A2_0000));
        let first = rd64(reg) & 0xff;
        let deadline = start.wrapping_add(ticks);
        if fn_5ad4c() >= deadline {
            return 0;
        }
        loop {
            if first != rd64(reg) & 0xff {
                return 1;
            }
            if fn_5ad4c() >= deadline {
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
        let reg = (nasid << 32).wrapping_add(got!(GOT_HUB_1A2_0000));
        wr64(reg + 8, 128);
        wr64(reg, 127);
        wr64(reg + 8, 160);
        wr64(reg, 28);
        wr64(reg + 8, 128);
        if rd64(reg) & 0xff != 127 {
            return u64::MAX;
        }
        wr64(reg + 8, 128);
        let v = fn_5485c(nasid);
        wr64(reg, (v & 0xf) + 8);
        wr64(reg + 8, 192);
        0
    }
}

/// 0x585a8: whether console output is wanted on this CPU. CPU 0 and 2 always; CPU 1 and 3 unless their
/// bit in the IIO scratch register is set; any other number never.
#[inline(never)]
#[unsafe(export_name = "rb_fn_585a8")]
#[unsafe(link_section = ".text.fn_585a8")]
pub unsafe extern "C" fn cpu_is_master() -> u64 {
    let cpu = unsafe { fn_5aa80() };
    if cpu >= 4 {
        return 0;
    }
    if cpu & 1 == 0 {
        return 1;
    }
    let bit = if cpu == 1 { SCR_CPU_B_OFF } else { SCR_CPU_A_OFF };
    (unsafe { rd64(got!(GOT_IIO_SCRATCH0)) } & bit == 0) as u64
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
        let cpu = fn_5aa80();
        wr64(fb!() + FIRST, fn_5aa80());
        wr64(fb!() + MASK, if cpu ^ 1 != 0 { SCR_CPU_A_OFF } else { SCR_CPU_B_OFF });
        if rd64(fb!() + FIRST) == 0 {
            wr64(got!(GOT_PI_WAIT_STATE), 0x171);
        }
        while (rd64(got!(GOT_PI_INT_PEND1)) << if rd64(fb!() + FIRST) != 0 { 14 } else { 15 }) as i64 >= 0
            && rd64(got!(GOT_IIO_SCRATCH0)) & rd64(fb!() + MASK) != 0
        {
            fn_39098(fb!() + STATE, fb!() + DEADLINE);
        }
        wr64(got!(GOT_PI_WAIT_STATE), if rd64(fb!() + FIRST) != 0 { 0x170 } else { 0x71 });
        while ((rd64(got!(GOT_PI_INT_PEND1)) << if rd64(fb!() + FIRST) != 0 { 14 } else { 15 }) as i64) < 0
            && rd64(got!(GOT_IIO_SCRATCH0)) & rd64(fb!() + MASK) != 0
        {
            fn_39098(fb!() + STATE, fb!() + DEADLINE);
        }
        if rd64(fb!() + FIRST) != 0 {
            wr64(got!(GOT_PI_WAIT_STATE), 0x70);
        }
        sgi_frame_end!(32);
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
        let n = rd64(got!(GOT_PI_CPU_NUM));
        wr64(got!(GOT_PI_BASE) + (n << 3) + PI_PROGRESS, 36);
        fn_5ab14(36);
        let cpu = fn_5aa80();
        let mut result = 0;
        let mut peer_answered = false;
        if rd64(got!(GOT_PI_CPU_PRESENT_A)) != 0 && rd64(got!(GOT_PI_CPU_PRESENT_B)) != 0 {
            let (own, peer) = if cpu == 0 {
                (got!(GOT_PI_RT_COMPARE_A), got!(GOT_PI_RT_COMPARE_B))
            } else {
                (got!(GOT_PI_RT_COMPARE_B), got!(GOT_PI_RT_COMPARE_A))
            };
            if rd64(own) != 36 {
                fn_588e0(145, 4);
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
                let scratch = got!(GOT_IIO_SCRATCH0);
                wr64(scratch, rd64(scratch) | SCR_CPU_B_OFF);
                wr64(scratch, rd64(scratch) | SCR_CPU_A_OFF);
            } else {
                fn_5ad88(1000);
            }
            return 0;
        }
        let (enable, bit) = if cpu != 0 { (80, SCR_CPU_A_OFF) } else { (88, SCR_CPU_B_OFF) };
        wr64(got!(GOT_PI_BASE) + enable, 0);
        let scratch = got!(GOT_IIO_SCRATCH0);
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
        unsafe { fn_03f8c(v) };
    }
    unsafe { fn_03f98() }
}

/// 0x58b60: read the PROM environment variable `name` of node `nasid` into `buf`. `flags` bit 2 asks
/// for an error message on failure. `default` (when nonzero) is copied in place of a missing value and
/// turns the failure into success; with neither a default nor a buffer the lookup's error comes back.
/// Returns 0 or a negative error.
#[inline(never)]
#[unsafe(export_name = "rb_fn_58b60")]
#[unsafe(link_section = ".text.ovf.fn_58b60")]
pub unsafe extern "C" fn env_lookup(nasid: u64, name: u64, buf: u64, default: u64, flags: u64) -> i64 {
    // Frame offsets: the lookup state the helpers fill, then the flags.
    const FLAGS: u64 = 144;
    unsafe {
        sgi_frame!(144);
        wr64(fb!() + FLAGS, flags);
        let mut r = fn_1bc5c(fb!(), nasid, flags);
        let ret = 'out: {
            if r >= 0 {
                r = fn_16680(fb!(), name, buf, 0);
                if r >= 0 {
                    break 'out zero_after(r as u64) as i64;
                }
                if default == 0 && rd64(fb!() + FLAGS) & 4 != 0 {
                    let msg = fn_164c4(r as u64);
                    fn_57844(got!(GOT_STR3) + STR3_ERROR_READING, name, msg, 0);
                }
            }
            if buf == 0 {
                break 'out r;
            }
            if default != 0 {
                fn_4cf50(buf, default);
                break 'out zero_after(r as u64) as i64;
            }
            wr8(buf, 0);
            r
        };
        sgi_frame_end!(144);
        ret
    }
}
