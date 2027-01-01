extern "C" {
    fn start_over(mode: i32) -> !;
}

/// ARCS Halt: start over, then say it is safe to switch off.
///
/// # Safety
/// Kernel mode, on an Indy. It does not return; translated callers type it as returning a word.
#[no_mangle]
pub unsafe extern "C" fn halt_system() -> u32 {
    start_over(1)
}
