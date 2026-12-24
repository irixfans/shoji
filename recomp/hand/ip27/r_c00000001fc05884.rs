/// TLB entry `index`'s EntryLo0 (`which` 0) or EntryLo1, the low word sign-extended.
///
/// # Safety
/// Kernel mode, from the PROM in the boot flash.
#[no_mangle]
pub unsafe extern "C" fn read_entry_lo(index: i64, which: i64) -> i64 {
    #[inline(never)]
    unsafe extern "C" fn read(index: i64, which: i64) -> i64 {
        let current = recomp_rt::dmfc0::<10>();
        recomp_rt::mtc0::<0>(index as u32);
        recomp_rt::tlbr();
        let lo = if which == 0 { recomp_rt::mfc0::<2>() } else { recomp_rt::mfc0::<3>() };
        recomp_rt::dmtc0::<10>(current);
        lo as i32 as i64
    }
    // TLBR changes the current ASID, which may have no mapping of this code
    let uncached = read as *const () as usize & 0x1fff_ffff | 0xffff_ffff_a000_0000;
    let read: unsafe extern "C" fn(i64, i64) -> i64 = core::mem::transmute(uncached);
    read(index, which)
}
