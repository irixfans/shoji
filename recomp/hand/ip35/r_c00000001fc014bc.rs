/// What vector slot 0x10 does before it waits: the PROM's state in the processor cleared and the flash mapped again.
///
/// # Safety
/// Only the runtime's `slave_entry` may call it, from the uncached flash; it touches no stack.
#[no_mangle]
pub unsafe extern "C" fn recomp_slave_reset() {
    recomp_rt::mtc0::<12>(0x2440_0080);
    recomp_rt::dmtc1::<0>(0);
    recomp_rt::dmtc1::<1>(0);
    recomp_rt::dmtc1::<2>(0);
    recomp_rt::dmtc1::<3>(0);
    recomp_rt::dmtc1::<4>(0);
    recomp_rt::dmtc1::<5>(0);
    recomp_rt::dmtc1::<6>(0);
    recomp_rt::dmtc1::<7>(0);
    recomp_rt::mtc0::<13>(0);
    recomp_rt::mtc0::<18>(0);
    recomp_rt::mtc0::<19>(0);
    recomp_rt::mtc0::<6>(0);
    recomp_rt::mtc0::<26>(0);
    recomp_rt::dmtc0::<4>(0);
    recomp_rt::mtc0::<11>(0);
    recomp_rt::dmtc0::<20>(0);

    recomp_rt::mtc0::<5>(0);
    recomp_rt::dmtc0::<10>(0xc000_0000_0000_0000);
    recomp_rt::dmtc0::<2>(0);
    recomp_rt::dmtc0::<3>(0);
    let mut entry = 64;
    while entry > 0 {
        entry -= 1;
        recomp_rt::mtc0::<0>(entry);
        recomp_rt::tlbwi();
    }
    recomp_rt::mtc0::<5>(0x1f_e000);
    recomp_rt::mtc0::<21>(0);
    recomp_rt::dmtc0::<10>(0xc000_0000_1fc0_0001);
    recomp_rt::dmtc0::<2>(0x7f_0012);
    recomp_rt::dmtc0::<3>(0x7f_4012);
    recomp_rt::mtc0::<0>(62);
    recomp_rt::tlbwi();
}
