//! The power-on diagnostic, copied to RAM at 0xa0004000 and run there: it
//! resets the TLB and primary data cache, then tests both UARTs.
//! Everything sits in `.diag` sections and calls only inlined code, since
//! flash is out of `jal` range from RAM.

use core::mem::MaybeUninit;

use crate::hw::*;
use crate::regs::*;

/// Where each UART port keeps its registers, one byte per 0x100.
const fn reg(base: u32, n: u32) -> u32 {
    base + 7 + 0x100 * n
}
const DATA: u32 = 0;
const IER: u32 = 1;
const FCR: u32 = 2;
const LCR: u32 = 3;
const MCR: u32 = 4;
const LSR: u32 = 5;
const SCR: u32 = 7;

const LSR_READY: u8 = 0x01;
const LSR_TX_EMPTY: u8 = 0x20;
const LAMP_ONE: u64 = 0x20;
const LAMP_BOTH: u64 = 0x30;
const SECOND: u64 = 1_000_000;
const BUFFER: usize = 256;
const LOOPBACK_BYTES: u32 = 255;

/// Scratch-register test of both ports, the other port read in between; a
/// bit of the result per failed pattern.
#[inline(never)]
#[unsafe(link_section = ".diag.text.scratch")]
fn scratch_test() -> u32 {
    let a = UART_A_BASE;
    let b = UART_B_BASE;
    let mut e = 0;
    w8(reg(a, SCR), 0x55);
    let _ = r8(reg(b, SCR));
    if r8(reg(a, SCR)) != 0x55 { e = 1 }
    w8(reg(a, SCR), 0xaa);
    let _ = r8(reg(b, SCR));
    if r8(reg(a, SCR)) != 0xaa { e |= 2 }
    w8(reg(a, SCR), 0xf0);
    let _ = r8(reg(b, SCR));
    let _ = r8(reg(a, SCR));
    w8(reg(a, SCR), 0x0f);
    let _ = r8(reg(b, SCR));
    let _ = r8(reg(a, SCR));
    for n in 0..7 {
        let _ = r8(reg(a, n));
    }
    w8(reg(b, SCR), 0x55);
    let _ = r8(reg(a, SCR));
    if r8(reg(b, SCR)) != 0x55 { e |= 4 }
    w8(reg(b, SCR), 0xaa);
    let _ = r8(reg(a, SCR));
    if r8(reg(b, SCR)) != 0xaa { e |= 8 }
    w8(reg(b, SCR), 0xf0);
    let _ = r8(reg(a, SCR));
    let _ = r8(reg(b, SCR));
    w8(reg(b, SCR), 0xf0);
    let _ = r8(reg(a, SCR));
    let _ = r8(reg(b, SCR));
    for n in 0..7 {
        let _ = r8(reg(b, n));
    }
    e
}

/// Send bytes 0 to 254 through a port in loopback and check they return in
/// order: 0, 0x100 | the index of the first wrong byte, or 0x200 for a bad port number.
#[inline(never)]
#[unsafe(link_section = ".diag.text.loopback")]
fn loopback(port: u32) -> u32 {
    let base = match port {
        1 => UART_A_BASE,
        2 => UART_B_BASE,
        _ => return 0x200,
    };
    let data = reg(base, DATA);
    let lsr = reg(base, LSR);
    let mut buf = MaybeUninit::<[u8; BUFFER]>::uninit();
    let buf = buf.as_mut_ptr().cast::<u8>();
    let put = |i: usize, v: u8| unsafe { buf.add(i).write(v) };
    let get = |i: usize| unsafe { buf.add(i).read() };

    w8(reg(base, LCR), 0x80);
    w8(reg(base, SCR), 0x18);
    w8(reg(base, IER), 0);
    w8(data, 12);
    w8(reg(base, LCR), 3);
    w8(reg(base, FCR), 1);
    w8(reg(base, IER), 0);
    w8(reg(base, MCR), 0x13);
    // Drain whatever is already waiting, up to 32 bytes.
    if r8(lsr) & LSR_READY != 0 {
        let mut n = 0;
        loop {
            put(n, r8(data));
            n += 1;
            if r8(lsr) & LSR_READY == 0 || n == 32 { break }
        }
    }
    let mut count = 0usize;
    let mut seq = 0u32;
    loop {
        if r8(lsr) & LSR_TX_EMPTY != 0 {
            w8(data, seq as u8);
        } else {
            let mut left = 10_000;
            loop {
                wait_ust(100);
                let l = r8(lsr);
                left -= 1;
                if l & LSR_TX_EMPTY != 0 || left == 0 {
                    w8(data, seq as u8);
                    break;
                }
            }
        }
        let l = r8(lsr);
        seq = (seq + 1) & 0xff;
        if l & LSR_READY != 0 && count < BUFFER {
            loop {
                put(count, r8(data));
                count += 1;
                let room = count < BUFFER;
                if r8(lsr) & LSR_READY == 0 || !room { break }
            }
        }
        if seq >= LOOPBACK_BYTES { break }
    }
    wait_ust(10_000);
    if r8(lsr) & LSR_READY != 0 && count < BUFFER {
        let mut p = count;
        loop {
            put(p, r8(data));
            p += 1;
            wait_ust(10_000);
            if r8(lsr) & LSR_READY == 0 || p >= BUFFER { break }
        }
    }
    if get(0) != 0 { return 0x100 }
    if get(1) != 1 { return 0x101 }
    if get(2) != 2 { return 0x102 }
    let mut i = 3u32;
    while i != LOOPBACK_BYTES {
        for k in 0..4 {
            let want = (i + k) as u8;
            if get((i + k) as usize) != want { return 0x100 | (i + k) }
        }
        i += 4;
    }
    0
}

/// Release the ISA bus, run both tests and show failures on the lamps.
#[inline(never)]
#[unsafe(link_section = ".diag.text.uart")]
fn uart_tests() -> i32 {
    w64(MACE_ISA_RING_BASE, 0);
    if scratch_test() != 0 {
        w64(MACE_ISA_MISC, LAMP_ONE);
        wait_ust(SECOND);
        w64(MACE_ISA_MISC, LAMP_BOTH);
    }
    if loopback(1) != 0 {
        w64(MACE_ISA_MISC, LAMP_ONE);
        wait_ust(SECOND);
        w64(MACE_ISA_MISC, LAMP_BOTH);
    }
    let second = loopback(2);
    if second != 0 {
        w64(MACE_ISA_MISC, LAMP_ONE);
        wait_ust(SECOND);
        w64(MACE_ISA_MISC, LAMP_ONE);
        wait_ust(SECOND);
        w64(MACE_ISA_MISC, LAMP_BOTH);
    }
    second as i32
}

/// The last table entry: -1 ends the run.
#[inline(never)]
#[unsafe(link_section = ".diag.text.end")]
fn end_test() -> i32 {
    -1
}

/// How many TLB entries the diagnostic touches: 48 on an R5000, else 35.
#[inline(always)]
fn tlb_entries() -> u32 {
    if cpu_family() == 0x23 { 48 } else { 35 }
}

/// Interrupts off, CRIME's error state cleared, the TLB rewritten and the
/// primary data cache's tags reset.
#[inline(never)]
#[unsafe(link_section = ".diag.text.prepare")]
fn prepare() {
    set_status(status() & !1);
    w64(CRIME_MC_CONTROL, 0);
    w64(CRIME_CPU_ERROR_ADDR, 0);
    w64(CRIME_CPU_ERROR_STAT, 0);
    w64(CRIME_CPU_ERROR_ENA, 0);
    w64(CRIME_MEM_ERROR_STAT, 0);
    let n = tlb_entries();
    set_pagemask(0);
    let mut hi = 0u32;
    let mut lo = 0x15u32;
    for i in 0..n {
        set_index(i);
        set_entryhi(hi);
        set_entrylo0(lo);
        lo += 64;
        set_entrylo1(lo);
        tlb_write_indexed();
        hi += 0x2000;
        lo += 64;
    }
    let size = 0x1000u32 << ((config() >> 6) & 7);
    let mut off = 0u32;
    while (off as i32) < size as i32 {
        let a = KSEG0 | off;
        cache::<0>(a);
        set_taglo((a >> 12) << 8);
        cache::<9>(a);
        off += 32;
    }
    let cfg = config();
    // R5000 with a secondary cache: pulse its enable around one index store.
    if cfg & (1 << 17) != 0 {
        set_config(cfg | 0x1000);
        cache::<3>(KSEG0);
        set_config(cfg & !0x1000);
    }
}

/// The diagnostic's entry, at the start of the RAM copy.
#[unsafe(no_mangle)]
#[inline(never)]
#[unsafe(link_section = ".diag.text.entry")]
pub extern "C" fn diag_entry() -> u32 {
    prepare();
    let _ = uart_tests();
    prepare();
    let _ = end_test();
    prepare();
    1
}
