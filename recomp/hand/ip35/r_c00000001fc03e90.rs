/// Floating-point register `register`, all 64 bits; a number past 31 reads 0.
///
/// # Safety
/// Kernel mode, with the FPU enabled.
#[no_mangle]
pub unsafe extern "C" fn read_fpr_by_index(register: i64) -> u64 {
    macro_rules! by_number {
        ($($n:literal)*) => {
            match register { $($n => recomp_rt::dmfc1::<$n>(),)* _ => 0 }
        };
    }
    by_number!(0 1 2 3 4 5 6 7 8 9 10 11 12 13 14 15 16 17 18 19 20 21 22 23 24 25 26 27 28 29 30 31)
}
