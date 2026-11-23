//! Hooks called around the init chain and from the keyboard and exception code. The two that
//! name a CPU save-configuration or ECC-decode routine this build does not have print that and
//! hang; the others return.

// 0x81049690, 0x810496ac, 0x81052aa0
pub const CALLING_CPU_SAVECFG: &[u8] = b"CRASH calling cpu_savecfg\n\0";
pub const CALLING_ECC_ERROR_DECODE: &[u8] = b"CRASH calling ecc_error_decode\n\0";

/// An empty hook.
pub fn crash_hook_noop() -> u32 {
    0
}

/// An empty hook.
pub fn crash_hooks_fn_002ab0() -> u32 {
    0
}

/// An empty hook.
pub fn crash_hooks_fn_002af0() {}

/// Called before the init chain on a first start.
pub fn crash_hook_before_chain() {}

/// Called after the init chain on a first start.
pub fn crash_hook_after_chain() {}

#[cfg(target_arch = "mips")]
fn print_and_hang(text: &'static [u8]) -> ! {
    crate::console_raw_output::puts_raw_console(text.as_ptr());
    loop {}
}

#[cfg(target_arch = "mips")]
pub fn crash_hook_cpu_savecfg() -> ! {
    print_and_hang(CALLING_CPU_SAVECFG)
}

#[cfg(target_arch = "mips")]
pub fn crash_hook_ecc_error_decode() -> ! {
    print_and_hang(CALLING_ECC_ERROR_DECODE)
}

/// The same print as `crash_hook_cpu_savecfg`, from the second copy in the firmware.
#[cfg(target_arch = "mips")]
pub fn crash_hook_cpu_savecfg_b() -> ! {
    print_and_hang(CALLING_CPU_SAVECFG)
}
