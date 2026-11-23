//! Clearing memory with CRIME's memory transfer engine: a four-entry page
//! table of its own, start and end addresses, a fill value, a byte mask and a command.

use crate::hw::*;
use crate::regs::*;

const TLB: u32 = MTE_BASE + 0x1000;
const TLB_OFFSET: u32 = 0x700;
const DST_START: u32 = MTE_BASE + 0x3030;
const DST_END: u32 = MTE_BASE + 0x3038;
const FILL_VALUE: u32 = MTE_BASE + 0x3018;
const BYTE_MASK: u32 = MTE_BASE + 0x3008;
const COMMAND: u32 = MTE_BASE + 0x3800;
const STATUS: u32 = MTE_BASE + 0x4000;
const CMD_FILL: u32 = 0x11;
const MAX_CHUNK: u32 = 0x2_0000;

/// Free command-queue slots: the engine's status word, bits 24:18.
fn fifo_free() -> u32 {
    64 - ((r32(STATUS) >> 18) & 0x7f)
}

/// Spin a short while on the system timer's scale of 66 ticks per unit,
/// starting the count by zeroing CRIME's timer.
fn short_wait(units: u32) {
    w64(CRIME_TIMER, 0);
    let target = units.wrapping_mul(66) as i32;
    while target.wrapping_sub(r64(CRIME_TIMER) as i32) > 0 {}
}

fn wait_fifo(slots: u32) {
    while fifo_free() < slots {
        short_wait(1);
    }
}

/// Load the engine's page table for the span, at most 0x20000 bytes from an
/// even page; returns the bytes mapped.
fn map(addr: u32, len: u32) -> u32 {
    let end = addr.wrapping_add(len).wrapping_sub(1);
    let mut first = addr >> 12;
    let mut last = end >> 12;
    let mut mapped = 0u32;
    if first & 1 != 0 {
        first -= 1;
        mapped = 0u32.wrapping_sub(0x1000);
    }
    if end.wrapping_sub(first << 12) >= MAX_CHUNK {
        last = ((first << 12).wrapping_add(0x1_ffff)) >> 12;
    }
    wait_fifo(last.wrapping_sub(first) >> 1);
    while first <= last {
        let slot = (first & 0x1f) >> 1;
        // The upper half carries only the valid and base bits of the
        // first page's neighbour; SGI's code stores all ones there.
        let entry = u64::from(ALL_ONES) << 32 | u64::from(KSEG0 | first.wrapping_add(1));
        w64(TLB + TLB_OFFSET + slot * 8, entry);
        mapped = mapped.wrapping_add(0x2000);
        first = first.wrapping_add(2);
    }
    mapped
}

/// Clear `len` bytes at physical `addr`, 128 KB at a time: the fill value is
/// 0 and the byte mask all ones. Does nothing on CRIME revision 0.
pub fn clear(mut addr: u32, mut len: u32) {
    if (r64(CRIME_ID) & 0xf) as i64 <= 0 || len == 0 {
        return;
    }
    while len != 0 {
        let want = if len < MAX_CHUNK + 1 { len } else { MAX_CHUNK };
        let mapped = map(addr, want);
        let chunk = (want as i32).min(mapped as i32) as u32;
        wait_fifo(5);
        w32(DST_START, addr);
        let next = addr.wrapping_add(chunk);
        w32(DST_END, next.wrapping_sub(1));
        len = len.wrapping_sub(chunk);
        w32(FILL_VALUE, 0);
        w32(BYTE_MASK, ALL_ONES);
        w32(COMMAND, CMD_FILL);
        // SGI's wait for the engine to go idle reads the status once and
        // never loops; the read stays.
        let _ = r32(STATUS);
        addr = next;
    }
}
