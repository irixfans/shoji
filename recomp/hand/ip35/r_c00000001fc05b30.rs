/// Writes TLB entry `index`, the page pair our code runs in for `asid`, and leaves `asid` current.
///
/// # Safety
/// Kernel mode, from the PROM in the boot flash.
#[no_mangle]
pub unsafe extern "C" fn write_window_entry(index: i64, asid: i64, lo0: i64, lo1: i64) {
    #[inline(never)]
    unsafe extern "C" fn write(index: i64, hi: u64, lo0: u64, lo1: u64) {
        recomp_rt::dmtc0::<10>(hi);
        recomp_rt::dmtc0::<2>(lo0);
        recomp_rt::dmtc0::<3>(lo1);
        recomp_rt::mtc0::<0>(index as u32);
        recomp_rt::tlbwi();
    }
    // not a constant: the link would read the window's address as a use of SGI's code
    let window = write_window_entry as *const () as u64 & !0x1f_ffff;
    // a new ASID may have no mapping of this code until the entry is written
    let uncached = write as *const () as usize & 0x1fff_ffff | 0xffff_ffff_a000_0000;
    let write: unsafe extern "C" fn(i64, u64, u64, u64) = core::mem::transmute(uncached);
    write(index, window | asid as u64, lo0 as u64, lo1 as u64)
}
