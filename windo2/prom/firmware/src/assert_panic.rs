//! Assertion failure and the four-words-per-line dump, both written for the raw console.

// 0x81049990, 0x810499a8
pub const FOUR_WORDS_FORMAT: &[u8] = b"%08x %08x %08x %08x\n\0";
pub const ASSERT_FORMAT: &[u8] = b"assertion failure (%s) in file %s at line %d\n\0";

/// Text buffers on SGI's stack: 80 bytes for a dump line, 128 for an assertion message.
#[cfg(target_arch = "mips")]
const DUMP_LINE: usize = 80;
#[cfg(target_arch = "mips")]
const ASSERT_LINE: usize = 128;

/// Print four words as hex, one line, straight to the console.
#[cfg(target_arch = "mips")]
pub fn print_four_words(a: u32, b: u32, c: u32, d: u32) {
    let mut line = [0u8; DUMP_LINE];
    unsafe { crate::libc_stdio::sprintf(line.as_mut_ptr(), FOUR_WORDS_FORMAT.as_ptr(), a, b, c, d) };
    crate::console_raw_output::puts_raw_console(line.as_ptr());
}

/// Report a failed assertion through `panic`; the formatted text is its format string.
#[cfg(target_arch = "mips")]
pub fn assert_fail(expr: *const u8, file: *const u8, line: u32) {
    let mut text = [0u8; ASSERT_LINE];
    unsafe { crate::libc_stdio::sprintf(text.as_mut_ptr(), ASSERT_FORMAT.as_ptr(), expr as u32, file as u32, line) };
    crate::panic_libsc_misc::panic(text.as_ptr(), &[]);
}

/// A break instruction, for code that must never be reached. Code 1, as SGI's.
#[cfg(target_arch = "mips")]
pub fn abort_trap() {
    unsafe { core::arch::asm!("break 0, 1", options(nostack)) }
}
