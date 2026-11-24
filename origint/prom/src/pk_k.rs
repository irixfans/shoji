//! Work package k (flash 0x5399c-0x54e84): Hub error snapshots, the system-controller exchange over
//! the Hub's I2C controller, a ring reader, a command-text splitter, memmove and strlen. Spec:
//! docs/research/specs/spec-ip27prom-k.md. The functions the stock run never enters stay SGI's bytes.

use crate::hw::{rd32, rd64, wr8, wr32, wr64};
use core::arch::asm;
use core::mem::MaybeUninit;

// Hub register offsets from a node's window (the local node's is 0x9200_0000_0100_0000, its nasid in
// bits 32 and up). Names are those of the public SN0 headers, matched by offset (a software
// expectation).
const PI_ERR_INT_PEND: u64 = 0x400;
const PI_ERR_STATUS0_A: u64 = 0x430;
const PI_ERR_STATUS1_A: u64 = 0x440;
const PI_ERR_STATUS0_B: u64 = 0x450;
const PI_ERR_STATUS1_B: u64 = 0x460;
const MD: u64 = 0x20_0000;
const MD_DIR_ERROR: u64 = 0x50;
const MD_MEM_ERROR: u64 = 0x60;
const MD_PROTOCOL_ERR: u64 = 0x70;
const MD_MISC_ERROR: u64 = 0x80;
const IIO: u64 = 0x40_0000;
const IIO_WSTAT: u64 = 0x8;
const IIO_IOPRB_0: u64 = 0x198; // nine, eight bytes apart
const IIO_ICRB_A: u64 = 0x400; // fifteen entries 0x20 apart; B at +8 and C at +0x10 of each
const IIO_ICRB_B: u64 = 0x408;
const IIO_ICRB_C: u64 = 0x410;
const IIO_IBLS_0: u64 = 0x1_0000; // block-transfer engine 0 (IBLS, IBSA, IBDA); engine 1 is +0x10000
const NI: u64 = 0x60_0000;
const NI_VECTOR_STATUS: u64 = 0x300;
const NI_PORT_ERROR: u64 = NI + 0x8008;
const ICRB_COUNT: u64 = 15;

// PCF8584 registers at the controller base (public datasheet): S0 data at +0, S1 control/status at +8.
const S1: u64 = 8;
const S1_START: u64 = 0xc5; // PIN | ESO | STA | ACK
const S1_REPEAT_START: u64 = 0x45; // ESO | STA | ACK
const S1_LAST_BYTE: u64 = 0x40; // ESO, ACK off: the next byte read is the last
const S1_STOP: u64 = 0xc2; // PIN | ESO | STO
const S1_ERROR: u64 = 0x16; // BER | AAS | LAB
const S1_NACK: u64 = 0x8; // LRB
const S1_PIN: u64 = 0x80; // reads 0 when the byte transfer is complete

const I2C_LOCK_BIT: u64 = 15;
const I2C_LOCK_WAIT_US: u64 = 5_000_000;
const I2C_XFER_TIMEOUT_US: u64 = 1_000_000;
const ELSC_I2C_ADDR: u64 = 8;

// SGI's text, read in place through the PROM's pointer table (gp-relative): the failure messages
// and the keywords the command-text splitter compares against.
const GOT_MESSAGES: i64 = -31080;
const GOT_KEYWORDS: i64 = -31088;
// Pointer-table entries holding register addresses (checked against the 6.156 image).
const GOT_I2C: i64 = -30784; // 0x9200_0000_01a2_0000: the PCF8584 through the Hub window alias; MD_SLOTID_USTAT is +0x48
const GOT_PI_ERR_INT_PEND: i64 = -29880; // window + 0x400
const GOT_NI_PORT_ERROR: i64 = -30632; // window + 0x60_8008
const GOT_MD_MEM_ERROR: i64 = -29872; // window + 0x20_0060
const GOT_MD_MISC_ERROR: i64 = -29864; // window + 0x20_0080
const GOT_MD_PROTOCOL_ERR: i64 = -29856; // window + 0x20_0070
const GOT_MD_DIR_ERROR: i64 = -29848; // window + 0x20_0050
const GOT_IIO_BASE: i64 = -29840; // window + 0x40_0000
const GOT_IIO_ICRB_END: i64 = -29832; // window + 0x40_01e0: stops the 0x20-stride ICRB walk
const GOT_LOCK: i64 = -29824; // MD_PERF_CNT0 (0x21_0010): SGI uses bit 15 as the I2C controller's lock
const GOT_SLOTID_USTAT: i64 = -29808; // MD_SLOTID_USTAT (0x22_0048)
const MSG_IO: (u64, u64) = (1592, 1648);
const MSG_NI: (u64, u64) = (1712, 1768);
const MSG_MD: (u64, u64) = (1472, 1528);
const MSG_PI: (u64, u64) = (1352, 1408);
const KW_PREFIX3: u64 = 25976;
const KW_PREFIX2: u64 = 26024;
const KW_A: (u64, u64) = (25984, 4);
const KW_B: (u64, u64) = (25992, 3);
const KW_C: (u64, u64) = (25996, 3);
const KW_D: (u64, u64) = (26000, 4);
const KW_E: (u64, u64) = (26008, 9);

unsafe extern "C" {
    /// Arms the bus-error catcher: stores the old handler in `*old` and returns 0, or returns
    /// non-zero again when a fault later unwinds to this call.
    fn fn_5aee4(buf: u64, old: u64) -> i64;
    fn fn_5af4c(old: u64);
    fn fn_57844(fmt: u64, arg: u64) -> i64;
    fn fn_47364(dst: u64, val: u64, len: u64);
    /// Microseconds, from the Hub's real-time counter.
    fn fn_5ad4c() -> u64;
    fn fn_3978c(nasid: u64, timeout: u64, flag: u64) -> i64;
    fn fn_3726c(a: u64, b: u64, len: u64) -> i64;
    fn fn_556d8(bit: u64);
    fn fn_05f40();
    fn fn_05ef8();
    fn fn_461fc(v: u64) -> u64;
}

/// One entry of the PROM's pointer table, addressed from SGI's global pointer: a register address
/// or the start of a text block. Read in place, as SGI's code does.
#[inline(always)]
unsafe fn got<const OFF: i64>() -> u64 {
    let v: u64;
    unsafe { asm!("ld {v}, {off}($gp)", v = out(reg) v, off = const OFF, options(nostack, readonly, pure)) };
    v
}

/// `v`, hidden from the optimiser so a base address stays in a register and the loads that follow
/// keep their small displacements, as SGI's do.
#[inline(always)]
fn opaque(mut v: u64) -> u64 {
    unsafe { asm!("# {0}", inout(reg) v, options(pure, nomem, nostack)) };
    v
}

/// Reserve unused stack so this frame is as large as SGI's: SGI's flash probe reads a stale stack
/// word, so its callees' frames must land where they do in the stock run (see the spec).
macro_rules! frame_pad {
    ($n:literal) => {{
        let mut pad = MaybeUninit::<[u64; $n]>::uninit();
        asm!("# {0}", in(reg) pad.as_mut_ptr(), options(nostack));
    }};
}

/// The byte at `p`, read as SGI's copy and length routines do: the aligned word, shifted so the
/// byte is on top.
#[inline(always)]
unsafe fn byte_via_word(p: u64) -> u8 {
    unsafe { ((rd32(p & !3) << (((p & 3) * 8) as u32)) >> 24) as u8 }
}

#[inline(always)]
unsafe fn lbu(p: u64) -> u8 {
    unsafe { core::ptr::read_volatile(p as *const u8) }
}

#[inline(always)]
unsafe fn lw(a: u64) -> i32 {
    unsafe { rd32(a) as i32 }
}

#[inline(always)]
unsafe fn sw(a: u64, v: i32) {
    unsafe { wr32(a, v as u32) }
}

/// The two lines SGI prints when a Hub register read faults.
#[inline(always)]
unsafe fn report_read_fault(hub: u64, msg: (u64, u64)) {
    unsafe {
        fn_57844(got::<GOT_MESSAGES>() + msg.0, (hub >> 32) & 0xff);
        fn_57844(got::<GOT_MESSAGES>() + msg.1, 0);
    }
}

/// Run `$body` with the bus-error catcher armed; a fault reading the Hub prints `$msg` instead.
macro_rules! guarded {
    ($hub:expr, $msg:expr, $body:block) => {{
        let mut jb = MaybeUninit::<[u64; 13]>::uninit();
        let mut old = MaybeUninit::<u64>::uninit();
        if fn_5aee4(jb.as_mut_ptr() as u64, old.as_mut_ptr() as u64) == 0 $body else {
            report_read_fault($hub, $msg);
        }
        fn_5af4c(core::ptr::read_volatile(old.as_ptr()));
    }};
}

/// 0x5399c: copy the Hub's fifteen I/O request-buffer entries (ICRB_B) and nine pending-request
/// registers (IOPRB) into `out`, a 192-byte record.
#[unsafe(export_name = "rb_fn_5399c")]
#[unsafe(link_section = ".text.fn_5399c")]
#[inline(never)]
pub unsafe extern "C" fn read_hub_io_requests(hub: u64, out: u64) {
    unsafe {
        guarded!(hub, MSG_IO, {
            fn_47364(out, 0, 192);
            let iio = opaque(hub + IIO);
            for i in 0..ICRB_COUNT {
                wr64(out + 8 * i, rd64(iio + IIO_ICRB_B + 0x20 * i));
            }
            for i in 0..9 {
                wr64(out + 120 + 8 * i, rd64(iio + IIO_IOPRB_0 + 8 * i));
            }
        });
    }
}

/// 0x53a70: read the network interface's vector status and port error registers into words 1 and
/// 2 of a 32-byte record.
#[unsafe(export_name = "rb_fn_53a70")]
#[unsafe(link_section = ".text.fn_53a70")]
#[inline(never)]
pub unsafe extern "C" fn read_hub_ni_status(hub: u64, out: u64) {
    unsafe {
        guarded!(hub, MSG_NI, {
            fn_47364(out, 0, 32);
            // One base, so both offsets fit the load's 16-bit displacement.
            let ni = opaque(hub + NI + 0x8000);
            wr64(out + 8, rd64(ni - 0x8000 + NI_VECTOR_STATUS));
            wr64(out + 16, rd64(ni + (NI_PORT_ERROR - NI - 0x8000)));
        });
    }
}

/// 0x53b14: snapshot the I/O interface's write status, the six block-transfer registers and
/// fifteen request-buffer entries (A, with bit 58 added when C's bit 48 is set) into a 192-byte
/// record.
#[unsafe(export_name = "rb_fn_53b14")]
#[unsafe(link_section = ".text.fn_53b14")]
#[inline(never)]
pub unsafe extern "C" fn read_hub_io_state(hub: u64, out: u64) {
    unsafe {
        guarded!(hub, MSG_IO, {
            fn_47364(out, 0, 192);
            let iio = opaque(hub + IIO);
            wr64(out + 8, rd64(iio + IIO_WSTAT));
            let e0 = opaque(iio + IIO_IBLS_0);
            wr64(out + 136, rd64(e0));
            wr64(out + 152, rd64(e0 + 8));
            wr64(out + 168, rd64(e0 + 16));
            let e1 = opaque(e0 + 0x1_0000);
            wr64(out + 144, rd64(e1));
            wr64(out + 160, rd64(e1 + 8));
            wr64(out + 176, rd64(e1 + 16));
            for i in 0..ICRB_COUNT {
                let a = rd64(iio + IIO_ICRB_A + 0x20 * i);
                wr64(out + 16 + 8 * i, a);
                let c = rd64(iio + IIO_ICRB_C + 0x20 * i);
                let flag = if ((c << 15) as i64) < 0 { 1u64 << 58 } else { 0 };
                wr64(out + 16 + 8 * i, a | flag);
            }
        });
    }
}

/// 0x53c2c: read the memory/directory error registers into an 80-byte record, keeping each only
/// when its top bits mark it valid (any of the top three, two, one bits; the last just non-zero).
#[unsafe(export_name = "rb_fn_53c2c")]
#[unsafe(link_section = ".text.fn_53c2c")]
#[inline(never)]
pub unsafe extern "C" fn read_hub_md_errors(hub: u64, out: u64) {
    unsafe {
        guarded!(hub, MSG_MD, {
            fn_47364(out, 0, 80);
            let v = rd64(hub + MD + MD_DIR_ERROR);
            if v >> 61 != 0 {
                wr64(out + 8, v);
            }
            let v = rd64(hub + MD + MD_PROTOCOL_ERR);
            if v >> 62 != 0 {
                wr64(out + 24, v);
            }
            let v = rd64(hub + MD + MD_MEM_ERROR);
            if v >> 63 != 0 {
                wr64(out + 40, v);
            }
            let v = rd64(hub + MD + MD_MISC_ERROR);
            if v != 0 {
                wr64(out + 56, v);
            }
        });
    }
}

/// 0x53d30: read the processor interface's error registers into an 80-byte record. A processor's
/// status words are kept only when valid and not the one address field SGI treats as benign.
#[unsafe(export_name = "rb_fn_53d30")]
#[unsafe(link_section = ".text.fn_53d30")]
#[inline(never)]
pub unsafe extern "C" fn read_hub_pi_errors(hub: u64, out: u64) {
    const BENIGN: u64 = 0x48_0041;
    unsafe {
        guarded!(hub, MSG_PI, {
            fn_47364(out, 0, 80);
            wr64(out + 16, rd64(hub + PI_ERR_INT_PEND));
            let s = rd64(hub + PI_ERR_STATUS0_A);
            if s >> 63 != 0 && (s >> 25) & 0x1f_ffff_ffff != BENIGN {
                wr64(out + 40, rd64(hub + PI_ERR_STATUS0_A));
                wr64(out + 56, rd64(hub + PI_ERR_STATUS1_A));
            }
            let s = rd64(hub + PI_ERR_STATUS0_B);
            if s >> 63 != 0 && (s >> 25) & 0x1f_ffff_ffff != BENIGN {
                wr64(out + 48, rd64(hub + PI_ERR_STATUS0_B));
                wr64(out + 64, rd64(hub + PI_ERR_STATUS1_B));
            }
        });
    }
}

#[inline(always)]
fn count_bits(mut v: u64) -> u64 {
    let mut n = 0;
    while v != 0 {
        v &= v - 1;
        n += 1;
    }
    n
}

/// 0x53e3c: count the local Hub's error indications; returns 1 when there are fewer than sixteen.
#[unsafe(export_name = "rb_fn_53e3c")]
#[unsafe(link_section = ".text.fn_53e3c")]
#[inline(never)]
pub unsafe extern "C" fn hub_error_count_ok() -> u64 {
    unsafe {
        let mut n = count_bits(rd64(got::<GOT_PI_ERR_INT_PEND>()));
        n += count_bits(rd64(got::<GOT_NI_PORT_ERROR>()) & (0x3fff << 24));
        if rd64(got::<GOT_MD_MEM_ERROR>()) >> 63 != 0 {
            n += 1;
        }
        if rd64(got::<GOT_MD_MISC_ERROR>()) & 0x3ff != 0 {
            n += 1;
        }
        if rd64(got::<GOT_MD_PROTOCOL_ERR>()) >> 63 != 0 {
            n += 1;
        }
        if rd64(got::<GOT_MD_DIR_ERROR>()) >> 62 != 0 {
            n += 1;
        }
        let mut a = got::<GOT_IIO_BASE>();
        let end = got::<GOT_IIO_ICRB_END>();
        loop {
            if ((rd64(a + IIO_ICRB_A) << 8) as i64) < 0 {
                n += 1;
            }
            a += 0x20;
            if a == end {
                break;
            }
        }
        (n < 16) as u64
    }
}

/// Copy one word of the command text to `dst` (a space ends it) and return the byte after it.
/// `p` is left on that byte.
#[inline(always)]
unsafe fn copy_word(dst: &mut u64, p: &mut u64) -> u8 {
    unsafe {
        loop {
            wr8(*dst, lbu(*p));
            let next = lbu(*p + 1);
            *dst += 1;
            *p += 1;
            if next == 0 || next == b' ' {
                return next;
            }
        }
    }
}

/// 0x53f34: split the record's command text (at +536) into up to three words. Returns the number
/// of words stored (0 to 3), or a negative code for a recognised keyword or -112 for an unknown one.
#[unsafe(export_name = "rb_fn_53f34")]
#[unsafe(link_section = ".text.fn_53f34")]
#[inline(never)]
pub unsafe extern "C" fn parse_command_words(rec: u64, w1: u64, w2: u64, w3: u64) -> i32 {
    unsafe {
        if w1 != 0 {
            wr8(w1, 0);
        }
        if w2 != 0 {
            wr8(w2, 0);
        }
        if w3 != 0 {
            wr8(w3, 0);
        }
        let text = got::<GOT_KEYWORDS>();
        let buf = rec + 536;
        if fn_3726c(buf, text + KW_PREFIX3, 3) == 0 {
            let p = rec + 540;
            if fn_3726c(p, text + KW_A.0, KW_A.1) == 0 {
                return -101;
            }
            if fn_3726c(p, text + KW_B.0, KW_B.1) == 0 {
                return -102;
            }
            if fn_3726c(p, text + KW_C.0, KW_C.1) == 0 {
                return -103;
            }
            if fn_3726c(p, text + KW_D.0, KW_D.1) == 0 {
                return -104;
            }
            return if fn_3726c(p, text + KW_E.0, KW_E.1) == 0 { -105 } else { -112 };
        }
        if fn_3726c(buf, text + KW_PREFIX2, 2) != 0 {
            return -112;
        }
        let c = lbu(rec + 538);
        if c == 0 {
            return 0;
        }
        if c != b' ' {
            return -112;
        }
        let mut p = rec + 539;
        if lbu(p) == 0 || w1 == 0 {
            return 0;
        }
        let mut dst = w1;
        if lbu(p) != b' ' {
            copy_word(&mut dst, &mut p);
        }
        wr8(dst, 0);
        let mut c = lbu(p);
        if c == b' ' {
            c = lbu(p + 1);
            p += 1;
        }
        if c == 0 || w2 == 0 {
            return 1;
        }
        let mut dst = w2;
        if c != b' ' {
            c = copy_word(&mut dst, &mut p);
        }
        wr8(dst, 0);
        if c == b' ' {
            c = lbu(p + 1);
            p += 1;
        }
        if c == 0 || w3 == 0 {
            return 2;
        }
        let mut dst = w3;
        if c != b' ' {
            copy_word(&mut dst, &mut p);
        }
        wr8(dst, 0);
        3
    }
}

/// 0x541c0: send the record's string (at +440) to the system controller as a length-prefixed,
/// checksummed message and read the reply string into the record at +536. Returns 0, or the
/// transfer's or the framing's negative error code.
#[unsafe(export_name = "rb_fn_541c0")]
#[unsafe(link_section = ".text.ovf.fn_541c0")]
#[inline(never)]
pub unsafe extern "C" fn elsc_exchange(rec: u64, flag: i32) -> i32 {
    unsafe {
        let mut tx = MaybeUninit::<[u8; 96]>::uninit();
        let mut rx = MaybeUninit::<[u8; 112]>::uninit();
        let mut tx_count = MaybeUninit::<i32>::uninit();
        let mut rx_count = MaybeUninit::<i32>::uninit();
        let txp = tx.as_mut_ptr() as u64;
        let rxp = rx.as_mut_ptr() as u64;
        let mut sum: i32 = 0;
        let mut src = rec + 440;
        let mut dst = txp + 1;
        loop {
            let b = lbu(src);
            if b == 0 {
                break;
            }
            wr8(dst, b);
            sum = sum.wrapping_add(b as i32);
            src += 1;
            dst += 1;
        }
        let len = src - (rec + 440);
        wr8(txp, len as u8);
        wr8(dst, 0i32.wrapping_sub(len as i32).wrapping_sub(sum) as u8);
        acquire_lock(I2C_LOCK_BIT, I2C_LOCK_WAIT_US);
        let total = len as i32 + 2;
        let rc = i2c_transfer(
            core::ptr::read_volatile(rec as *const i16) as i64 as u64,
            ELSC_I2C_ADDR,
            txp,
            total as i64,
            tx_count.as_mut_ptr(),
            rxp,
            96,
            rx_count.as_mut_ptr(),
            2,
            I2C_XFER_TIMEOUT_US,
            flag,
        );
        fn_556d8(I2C_LOCK_BIT);
        if rc < 0 {
            return rc;
        }
        if core::ptr::read_volatile(tx_count.as_ptr()) != total {
            return -100;
        }
        let n = lbu(rxp) as u64;
        // A reply is its length byte, that many bytes, and a checksum; fewer than two bytes cannot
        // satisfy the equality, which is why it is the only count test.
        if (n >= 96) | (core::ptr::read_volatile(rx_count.as_ptr()) as i64 != n as i64 + 2) {
            return -112;
        }
        let mut sum = n as i32;
        for k in 0..n {
            let c = lbu(rxp + 1 + k);
            wr8(rec + 536 + k, c);
            sum = sum.wrapping_add(c as i32);
        }
        let chk = lbu(rxp + n + 1) as i32;
        wr8(rec + 536 + n, 0);
        if sum.wrapping_add(chk) & 0xff == 0 { 0 } else { -111 }
    }
}

/// 0x5435c: one PCF8584 transaction on `nasid`'s controller: write `tx` to `slave`, then read up to
/// `rx_max` bytes (a first-byte length when `rx_extra` >= 0). Returns 0, -2 bus error, -3 no
/// acknowledge, -6/-7/-9 timeout (address, written byte, read byte), -10 bus busy, or 0x3978c's error.
#[unsafe(export_name = "rb_fn_5435c")]
#[unsafe(link_section = ".text.ovf.fn_5435c")]
#[inline(never)]
pub unsafe extern "C" fn i2c_transfer(
    nasid: u64,
    slave: u64,
    tx: u64,
    tx_len: i64,
    tx_count: *mut i32,
    rx: u64,
    rx_max: i32,
    rx_count: *mut i32,
    rx_extra: i32,
    timeout: u64,
    need_idle: i32,
) -> i32 {
    unsafe {
        frame_pad!(12);
        let start = fn_5ad4c();
        sw(tx_count as u64, 0);
        sw(rx_count as u64, 0);
        let idle = fn_3978c(nasid, timeout, 0);
        if idle < 0 {
            return idle as i32;
        }
        if need_idle != 0 && idle == 0 {
            return -10;
        }
        let c = (nasid << 32).wrapping_add(got::<GOT_I2C>());
        if rd64(c + S1) & S1_ERROR != 0 {
            return -2;
        }
        let addr = ((slave as u32) << 1) as i32 as i64 as u64;
        wr64(c, addr);
        let deadline = start.wrapping_add(timeout);
        wr64(c + S1, S1_START);
        // Wait for PIN to clear. A bus error or the deadline ends the transaction: every exit past
        // here, success too, sends one stop and returns its code (shared, to fit the free flash).
        let rc: i32 = 'xfer: {
            macro_rules! done {
                ($late:expr) => {{
                    loop {
                        let st = rd64(c + S1) & 0xff;
                        if st & S1_ERROR != 0 {
                            break 'xfer -2;
                        }
                        if !st & S1_PIN != 0 {
                            break st;
                        }
                        if deadline < fn_5ad4c() {
                            break 'xfer $late;
                        }
                    }
                }};
            }
            if done!(-6) & S1_NACK != 0 {
                break 'xfer -3;
            }
            if tx_len > 0 {
                let mut p = tx;
                let mut left = tx_len;
                loop {
                    wr64(c, lbu(p) as u64);
                    let st = done!(-7);
                    let n = lw(tx_count as u64);
                    sw(tx_count as u64, n.wrapping_add(1));
                    p += 1;
                    left -= 1;
                    if st & S1_NACK != 0 || left == 0 {
                        break;
                    }
                }
            }
            wr64(c + S1, S1_REPEAT_START);
            wr64(c, addr | 1);
            if done!(-6) & S1_NACK != 0 {
                break 'xfer -3;
            }
            let mut rx_max = rx_max;
            if rx_max == 1 {
                wr64(c + S1, S1_LAST_BYTE);
            }
            let _ = rd64(c);
            if rx_max > 0 {
                let mut i: i32 = 0;
                let mut q = rx;
                loop {
                    let _ = done!(-9);
                    if i == rx_max.wrapping_sub(2) {
                        wr64(c + S1, S1_LAST_BYTE);
                    }
                    wr8(q, rd64(c) as u8);
                    if i == 0 && rx_extra >= 0 {
                        rx_max = rx_extra.wrapping_add(lbu(rx) as i32);
                    }
                    i += 1;
                    let n = lw(rx_count as u64);
                    q += 1;
                    sw(rx_count as u64, n.wrapping_add(1));
                    if i >= rx_max {
                        break;
                    }
                }
            }
            wr64(c + S1, S1_REPEAT_START);
            wr64(c, 0xfe);
            let _ = done!(-6);
            0
        };
        wr64(c + S1, S1_STOP);
        rc
    }
}

/// 0x546b0: take lock `bit` of `MD_PERF_CNT0` with interrupts off, waiting up to `timeout`
/// microseconds (for ever when 0). Returns 0, or -1 on timeout.
#[unsafe(export_name = "rb_fn_546b0")]
#[unsafe(link_section = ".text.fn_546b0")]
#[inline(never)]
pub unsafe extern "C" fn acquire_lock(bit: u64, timeout: u64) -> i64 {
    unsafe {
        frame_pad!(4);
        let deadline = if timeout != 0 { fn_5ad4c().wrapping_add(timeout) } else { u64::MAX };
        let mask = 1u64 << (bit & 63);
        let lock = got::<GOT_LOCK>();
        let mut taken = false;
        loop {
            if rd64(lock) & mask != 0 {
                loop {
                    if deadline < fn_5ad4c() {
                        return -1;
                    }
                    if rd64(lock) & mask == 0 {
                        break;
                    }
                }
            }
            fn_05f40();
            if rd64(lock) & mask == 0 {
                let v = rd64(lock);
                taken = true;
                wr64(lock, v | mask);
            }
            fn_05ef8();
            if taken {
                return 0;
            }
        }
    }
}

/// The ring's next index, by SGI's sign-folding arithmetic (128 slots).
#[inline(always)]
fn next_slot(head: i32) -> i32 {
    let a = head.wrapping_add(1);
    let s = a >> 31;
    ((((a ^ s).wrapping_sub(s)) & 0x7f) ^ s).wrapping_sub(s)
}

/// 0x54794: take one counted string from the 128-byte ring at `ring` +276 (head index at +408, tail
/// at +404): the first byte is the count; up to `cap`-1 bytes are stored and the rest dropped.
/// Returns 0, or -1 when the ring runs dry first.
#[unsafe(export_name = "rb_fn_54794")]
#[unsafe(link_section = ".text.fn_54794")]
#[inline(never)]
pub unsafe extern "C" fn ring_take_string(ring: u64, out: u64, cap: i32) -> i32 {
    unsafe {
        let limit = cap.wrapping_sub(1);
        let head = lw(ring + 408);
        if lw(ring + 404) == head {
            return -1;
        }
        let count = lbu(ring.wrapping_add(head as i64 as u64) + 276) as i32;
        sw(ring + 408, next_slot(head));
        let mut out = out;
        if count != 0 {
            let mut taken: i32 = 0;
            let mut seen: i32 = 0;
            let mut keep = 0 < limit;
            loop {
                let head = lw(ring + 408);
                if lw(ring + 404) == head {
                    return -1;
                }
                let c = lbu(ring.wrapping_add(head as i64 as u64) + 276);
                seen += 1;
                sw(ring + 408, next_slot(head));
                if keep {
                    wr8(out, c);
                    out += 1;
                    taken += 1;
                }
                keep = taken < limit;
                if seen == count {
                    break;
                }
            }
        }
        wr8(out, 0);
        0
    }
}

/// 0x5485c: read node `nasid`'s MD_SLOTID_USTAT through the I2C window alias and hand its low byte
/// to the slot-identity decoder.
#[unsafe(export_name = "rb_fn_5485c")]
#[unsafe(link_section = ".text.fn_5485c")]
#[inline(never)]
pub unsafe extern "C" fn node_slot_id(nasid: u64) -> u64 {
    unsafe { fn_461fc(rd64((nasid << 32).wrapping_add(got::<GOT_I2C>()) + 0x48) & 0xff) }
}

/// 0x549b8: the same for the local node, through MD_SLOTID_USTAT's own address.
#[unsafe(export_name = "rb_fn_549b8")]
#[unsafe(link_section = ".text.fn_549b8")]
#[inline(never)]
pub unsafe extern "C" fn local_slot_id() -> u64 {
    unsafe { fn_461fc(rd64(got::<GOT_SLOTID_USTAT>()) & 0xff) }
}

/// 0x549dc: memmove. Bytewise when source and destination differ mod 8; otherwise doublewords
/// (64-byte blocks first) between byte-wide head and tail runs. It walks upward unless the ranges
/// overlap with the destination above the source. Source bytes come from aligned word loads.
/// Returns `dst`.
#[unsafe(export_name = "rb_fn_549dc")]
#[unsafe(link_section = ".text.fn_549dc")]
#[inline(never)]
pub unsafe extern "C" fn move_bytes(dst: u64, src: u64, n: u64) -> u64 {
    unsafe {
        let (mut d, mut s, mut n) = (dst, src, n);
        if dst < src || src.wrapping_add(n) < dst {
            if (d ^ s) & 7 == 0 {
                if n != 0 && d & 7 != 0 {
                    loop {
                        wr8(d, byte_via_word(s));
                        s += 1;
                        n -= 1;
                        d += 1;
                        if n == 0 || d & 7 == 0 {
                            break;
                        }
                    }
                }
                while n >= 64 {
                    for k in 0..8 {
                        wr64(d + 8 * k, rd64(s + 8 * k));
                    }
                    n -= 64;
                    s += 64;
                    d += 64;
                }
                while n >= 8 {
                    wr64(d, rd64(s));
                    n -= 8;
                    s += 8;
                    d += 8;
                }
            }
            while n != 0 {
                wr8(d, byte_via_word(s));
                s += 1;
                d += 1;
                n -= 1;
            }
        } else {
            s += n;
            d += n;
            if (s ^ d) & 7 == 0 {
                if n != 0 && d & 7 != 0 {
                    loop {
                        s -= 1;
                        let b = byte_via_word(s);
                        n -= 1;
                        d -= 1;
                        wr8(d, b);
                        if n == 0 || d & 7 == 0 {
                            break;
                        }
                    }
                }
                while n >= 64 {
                    for k in 1..=8 {
                        wr64(d - 8 * k, rd64(s - 8 * k));
                    }
                    n -= 64;
                    s -= 64;
                    d -= 64;
                }
                while n >= 8 {
                    s -= 8;
                    d -= 8;
                    wr64(d, rd64(s));
                    n -= 8;
                }
            }
            while n != 0 {
                s -= 1;
                d -= 1;
                wr8(d, byte_via_word(s));
                n -= 1;
            }
        }
        dst
    }
}

/// 0x54e20: strlen, reading each byte through its aligned word.
#[unsafe(export_name = "rb_fn_54e20")]
#[unsafe(link_section = ".text.fn_54e20")]
#[inline(never)]
pub unsafe extern "C" fn string_length(s: u64) -> u64 {
    unsafe {
        let mut n = 0;
        while byte_via_word(s + n) != 0 {
            n += 1;
        }
        n
    }
}
