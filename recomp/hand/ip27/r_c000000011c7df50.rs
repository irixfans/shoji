extern "C" {
    fn sn_flush_scache();
}

/// Starts a loaded program: writes its code out of the caches and calls it on its own stack, or on this one when
/// `stack_top` is 0.
///
/// # Safety
/// `function` must be code taking three words, and `stack_top` the top of an unused stack.
#[no_mangle]
pub unsafe extern "C" fn call_on_fresh_stack(first: i64, second: i64, third: i64, function: i64, stack_top: i64) -> i64 {
    sn_flush_scache();
    recomp_rt::call_on_stack(first, second, third, function, stack_top as u64)
}
