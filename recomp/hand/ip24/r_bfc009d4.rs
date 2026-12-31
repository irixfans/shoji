extern "C" {
    fn size_memory_banks() -> i32;
}

/// Marks PROM RAM set up and records the top of PROM's stack, in the caller's segment, and the memory size.
///
/// # Safety
/// Kernel mode, on an Indy. It does not move the stack: the caller does, to the word at 0xa8740e40.
#[no_mangle]
#[inline(never)]
pub unsafe extern "C" fn set_prom_stack() {
    use core::ptr::write_volatile;

    let segment = recomp_rt::return_address() & 0xe000_0000;
    write_volatile(0xa87c_7ad0 as *mut u32, 0xfeed_dead);
    // SGI's HI holds the bad memory banks; our bring-up stops on those
    write_volatile(0xa87c_7ad4 as *mut u32, 0);
    write_volatile(0xa874_0e40 as *mut u32, 0x087f_fff0 | segment);
    write_volatile(0xa874_0dbc as *mut u32, size_memory_banks() as u32);
}
