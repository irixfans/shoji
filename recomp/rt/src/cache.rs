//! The R10000-family cache clears and the cache-as-RAM claim the CPU PROMs start with, before there is RAM.

/// # Safety
/// Start-up only: it overwrites the whole primary instruction cache.
#[no_mangle]
pub unsafe extern "C" fn clear_icache() {
    // 64-byte lines per way
    let sets = (0x1000u32 << (crate::mfc0::<16>() >> 29)) >> 7;
    crate::mtc0::<28>(0);
    crate::mtc0::<29>(0);
    crate::mtc0::<26>(0);
    const BASE: usize = 0xa800_0000_0000_0000;
    let (mut line, mut slot) = (0, BASE);
    loop {
        crate::cache::<0x08>(slot);
        crate::cache::<0x08>(slot + 1);
        slot += 64;
        line += 1;
        if line > sets {
            break;
        }
    }
    let (mut left, mut slot) = (sets as i32 * 64, BASE);
    loop {
        crate::cache::<0x1c>(slot);
        crate::cache::<0x1c>(slot + 1);
        slot += 4;
        left -= 4;
        if left <= 0 {
            break;
        }
    }
}

/// # Safety
/// Start-up only: it overwrites the whole primary data cache, losing dirty lines.
#[no_mangle]
pub unsafe extern "C" fn clear_dcache() {
    // 32-byte lines per way
    let sets = (0x1000u32 << (crate::mfc0::<16>() >> 26 & 7)) >> 6;
    crate::mtc0::<28>(0);
    crate::mtc0::<29>(0x2000_0000);
    crate::mtc0::<26>(0);
    const BASE: usize = 0xa800_0000_0000_0000;
    let (mut line, mut slot) = (0, BASE);
    loop {
        crate::cache::<0x09>(slot);
        crate::cache::<0x09>(slot + 1);
        slot += 32;
        line += 1;
        if line > sets {
            break;
        }
    }
    let (mut left, mut slot) = (sets as i32 * 32, BASE);
    loop {
        crate::cache::<0x1d>(slot);
        crate::cache::<0x1d>(slot + 1);
        slot += 4;
        left -= 4;
        if left < 0 {
            break;
        }
    }
}

/// # Safety
/// Start-up only: it overwrites the whole secondary cache, losing dirty lines.
#[no_mangle]
pub unsafe extern "C" fn clear_scache() -> i64 {
    // 128-byte lines per way
    let mut left = ((0x8_0000u32 << (crate::mfc0::<16>() >> 16 & 7)) >> 8) as i32;
    crate::mtc0::<28>(0);
    crate::mtc0::<29>(0);
    crate::mtc0::<26>(0);
    let mut slot = 0xa800_0000_0000_0000usize;
    loop {
        crate::cache::<0x0b>(slot);
        crate::cache::<0x0b>(slot + 1);
        let mut quad = 0;
        while quad < 128 {
            crate::cache::<0x1f>(slot + quad);
            crate::cache::<0x1f>(slot + quad + 1);
            quad += 16;
        }
        slot += 128;
        left -= 1;
        if left < 0 {
            break;
        }
    }
    slot as i64
}

/// # Safety
/// `index` must be a cached address whose data cache lines may be overwritten.
#[no_mangle]
pub unsafe extern "C" fn claim_dcache_lines(index: u64, physical: u64, bytes: u32) {
    // 32-byte lines: those that fit go to way 0, the rest to way 1
    let way_lines = ((0x1000u32 << (crate::mfc0::<16>() >> 26 & 7)) >> 6) as i32;
    let lines = (bytes >> 5) as i32;
    let first = if way_lines < lines { way_lines } else { lines };
    let (mut slot, mut physical) = (index as usize, physical);
    let mut way = 0;
    let mut left = first;
    loop {
        while left > 0 {
            let address = physical >> 4 & 0xf_ffff_ff00;
            // folded here: a call would need a stack
            let mut parity = address ^ address >> 32;
            parity ^= parity >> 16;
            parity ^= parity >> 8;
            parity ^= parity >> 4;
            parity ^= parity >> 2;
            parity ^= parity >> 1;
            // state dirty exclusive, and bit 61
            let tag = address | (parity & 1) | 0x2000_0000_0000_00c0;
            crate::mtc0::<28>(tag as u32);
            crate::mtc0::<29>((tag >> 32) as u32);
            crate::cache::<0x09>(slot + way);
            crate::mtc0::<26>(0);
            crate::mtc0::<28>(0);
            let end = slot + 32;
            loop {
                crate::cache::<0x1d>(slot + way);
                slot += 4;
                if slot >= end {
                    break;
                }
            }
            physical += 32;
            left -= 1;
        }
        if way == 1 {
            break;
        }
        way = 1;
        left = lines - first;
    }
}
