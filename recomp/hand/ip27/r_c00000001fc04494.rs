/// Writes all 64 bits of floating-point register `register`; a number past 31 writes nothing.
///
/// # Safety
/// Kernel mode, with the FPU enabled, and the caller owns what the register holds.
#[no_mangle]
pub unsafe extern "C" fn set_fp_reg_by_index(register: i64, value: u64) {
    macro_rules! by_number {
        ($($n:literal)*) => {
            match register { $($n => recomp_rt::dmtc1::<$n>(value),)* _ => () }
        };
    }
    by_number!(0 1 2 3 4 5 6 7 8 9 10 11 12 13 14 15 16 17 18 19 20 21 22 23 24 25 26 27 28 29 30 31)
}
