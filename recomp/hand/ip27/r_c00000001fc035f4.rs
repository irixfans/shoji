/// # Safety
/// IP27 start-up only, secondary cache unused; `report` must be writable for eleven doublewords.
#[no_mangle]
pub unsafe extern "C" fn test_scache_arrays(report: i64) -> i64 {
    extern "C" {
        static g_c00000001fc74b00: u32;
    }
    const BASE: usize = 0xa800_0000_0000_0000;
    // the TagLo and TagHi bits the tag tests flip or keep
    const LO_BITS: u32 = 0xffff_cdff;
    const HI_BITS: u32 = 15;
    // two rows laid out as the primary cache tests'
    let table = core::ptr::addr_of!(g_c00000001fc74b00);
    let word = |row: usize, n: usize| core::ptr::read_volatile(table.add(6 * row + n));
    let lines = ((0x8_0000u32 << (recomp_rt::mfc0::<16>() >> 16 & 7)) >> 8) as i32;
    let wide = |v: u32| v as i32 as u64;
    // what a failure leaves in the caller's buffer
    macro_rules! fail {
        ($code:expr, $($value:expr),+) => {{
            let mut out = report as *mut u64;
            $(
                core::ptr::write_volatile(out, $value);
                out = out.add(1);
            )+
            let _ = out;
            return $code;
        }};
    }
    macro_rules! tags_match {
        ($slot:ident, $way:expr, $left:ident, $row:expr, $lo:expr, $hi:expr, $mask_lo:expr, $mask_hi:expr) => {{
            recomp_rt::cache::<0x07>($slot + $way);
            let got_lo = recomp_rt::mfc0::<28>() & $mask_lo;
            let got_hi = recomp_rt::mfc0::<29>() & $mask_hi;
            if got_lo != $lo || got_hi != $hi {
                fail!(18 + $way as i64, wide(HI_BITS), wide($lo), wide($hi), wide(LO_BITS), report as u64,
                    wide(got_lo), wide(got_hi), $left as u64, $row as u64, $slot as u64);
            }
        }};
    }

    let mut row = 0;
    while row < 2 {
        let (lo, hi) = (word(row, 1), word(row, 0));
        let (mut left, mut slot) = (lines, BASE);
        loop {
            recomp_rt::mtc0::<28>(lo ^ LO_BITS);
            recomp_rt::mtc0::<29>(hi ^ HI_BITS);
            recomp_rt::cache::<0x0b>(slot);
            recomp_rt::mtc0::<28>(lo);
            recomp_rt::mtc0::<29>(hi);
            recomp_rt::cache::<0x0b>(slot + 1);
            slot += 128;
            left -= 1;
            if left <= 0 {
                break;
            }
        }
        let (mut left, mut slot) = (lines, BASE);
        loop {
            tags_match!(slot, 0, left, table.add(6 * row), lo ^ LO_BITS, hi ^ HI_BITS, !0, !0);
            tags_match!(slot, 1, left, table.add(6 * row), lo, hi, !0, !0);
            slot += 128;
            left -= 1;
            if left <= 0 {
                break;
            }
        }
        row += 1;
    }

    // a different tag in every line and way
    let (mut lo, mut hi) = (0u32, 0u32);
    let (mut left, mut slot) = (lines, BASE);
    loop {
        lo &= LO_BITS;
        recomp_rt::mtc0::<28>(lo);
        recomp_rt::mtc0::<29>(hi);
        recomp_rt::cache::<0x0b>(slot);
        recomp_rt::mtc0::<28>(lo.wrapping_add(0x4001));
        recomp_rt::mtc0::<29>(hi.wrapping_add(1));
        recomp_rt::cache::<0x0b>(slot + 1);
        lo = lo.wrapping_add(0x8002);
        hi = hi.wrapping_add(2);
        slot += 128;
        left -= 1;
        if left <= 0 {
            break;
        }
    }
    let (mut lo, mut hi) = (0u32, 0u32);
    let (mut left, mut slot) = (lines, BASE);
    loop {
        lo &= LO_BITS;
        hi &= HI_BITS;
        tags_match!(slot, 0, left, table.add(12), lo, hi, LO_BITS, HI_BITS);
        lo = lo.wrapping_add(0x4001);
        hi = hi.wrapping_add(1);
        tags_match!(slot, 1, left, table.add(12), lo, hi, LO_BITS, HI_BITS);
        lo = lo.wrapping_add(0x4001);
        hi = hi.wrapping_add(1);
        slot += 128;
        left -= 1;
        if left <= 0 {
            break;
        }
    }

    // data patterns, in each doubleword of a quadword in turn
    let mut row = 0;
    while row < 2 {
        let mut offset = 8;
        loop {
            let (ecc, lo, hi) = (word(row, 2), word(row, 5), word(row, 4));
            recomp_rt::mtc0::<26>(ecc);
            recomp_rt::mtc0::<28>(lo);
            recomp_rt::mtc0::<29>(hi);
            let (mut left, mut slot) = (lines * 8, BASE + offset);
            loop {
                recomp_rt::cache::<0x1f>(slot);
                recomp_rt::cache::<0x1f>(slot + 1);
                recomp_rt::cache::<0x1f>(slot + 16);
                recomp_rt::cache::<0x1f>(slot + 17);
                slot += 32;
                left -= 2;
                if left <= 0 {
                    break;
                }
            }
            let (mut left, mut slot) = (lines * 8, BASE + offset);
            macro_rules! data_match {
                ($add:expr) => {{
                    recomp_rt::cache::<0x1b>(slot + $add);
                    let got_ecc = recomp_rt::mfc0::<26>();
                    let got_hi = recomp_rt::mfc0::<29>();
                    let got_lo = recomp_rt::mfc0::<28>();
                    if got_ecc != ecc || got_hi != hi || got_lo != lo {
                        // the pair is counted off before the step's last comparison
                        let left = left - 2 * ($add == 17 && got_ecc == ecc && got_hi == hi) as i32;
                        fail!(5 + ($add as i64 & 1), wide(got_ecc), wide(got_hi), wide(got_lo), slot as u64, left as u64,
                            wide(lo), wide(hi), wide(ecc), table.add(6 * row) as u64, offset as u64);
                    }
                }};
            }
            loop {
                data_match!(0);
                data_match!(1);
                data_match!(16);
                data_match!(17);
                slot += 32;
                left -= 2;
                if left <= 0 {
                    break;
                }
            }
            if offset == 0 {
                break;
            }
            offset = 0;
        }
        row += 1;
    }

    // each quadword holds its own address
    let mut offset = 8;
    loop {
        recomp_rt::mtc0::<26>(0);
        let (mut left, mut slot) = (lines * 8, BASE + offset);
        loop {
            recomp_rt::mtc0::<28>(slot as u32);
            recomp_rt::mtc0::<29>((slot + 4) as u32);
            recomp_rt::cache::<0x1f>(slot);
            recomp_rt::cache::<0x1f>(slot + 1);
            slot += 16;
            left -= 1;
            if left <= 0 {
                break;
            }
        }
        let (mut left, mut slot) = (lines * 8, BASE + offset);
        macro_rules! address_match {
            ($way:expr) => {{
                recomp_rt::cache::<0x1b>(slot + $way);
                let got_hi = recomp_rt::mfc0::<29>();
                let got_lo = recomp_rt::mfc0::<28>();
                if got_hi != (slot + 4) as u32 || got_lo != slot as u32 {
                    // as above
                    let left = left - ($way == 1 && got_hi == (slot + 4) as u32) as i32;
                    fail!(5 + $way as i64, 0, wide(got_hi), wide(got_lo), slot as u64, left as u64,
                        slot as u32 as u64, (slot + 4) as u32 as u64, 0, 0xffff_ffff, offset as u64);
                }
            }};
        }
        loop {
            address_match!(0);
            address_match!(1);
            slot += 16;
            left -= 1;
            if left <= 0 {
                break;
            }
        }
        if offset == 0 {
            return 0;
        }
        offset = 0;
    }
}
