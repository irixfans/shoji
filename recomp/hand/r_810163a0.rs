extern "C" {
    fn run_cache_flush_hook();
}

/// # Safety
/// `function` must be code taking three words, and `stack_top` the top of an unused stack.
#[no_mangle]
pub unsafe extern "C" fn call_on_fresh_stack(
    first: u32,
    second: u32,
    third: u32,
    function: Option<unsafe extern "C" fn() -> i32>,
    stack_top: *mut u8,
) -> core::ffi::c_int {
    // the caller has usually just loaded `function`'s code
    run_cache_flush_hook();
    recomp_rt::call_on_stack(
        first as i32,
        second as i32,
        third as i32,
        function.map_or(0, |f| f as usize as i32),
        stack_top as u32,
    )
}
