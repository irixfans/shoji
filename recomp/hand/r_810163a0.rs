extern "C" {
    fn FlushAllCaches();
}

/// # Safety
/// `function` must be code taking three words, and `stack_top` the top of an unused stack.
#[no_mangle]
pub unsafe extern "C" fn call_on_fresh_stack(
    first: core::ffi::c_int,
    second: core::ffi::c_int,
    third: core::ffi::c_int,
    function: core::ffi::c_int,
    stack_top: core::ffi::c_int,
) -> core::ffi::c_int {
    // the caller has usually just loaded `function`'s code
    FlushAllCaches();
    recomp_rt::call_on_stack(first, second, third, function, stack_top as u32)
}
