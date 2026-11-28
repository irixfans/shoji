//! Panic and the small helpers beside it: the CPU number, the close-everything helper and the
//! file-offset print.

use crate::rt::Global;

// 0x81052afc, 0x81052aec, 0x81052ac8, 0x81052b08
pub const PANIC_PREFIX: &[u8] = b"\r\nPANIC: \0";
pub const DOUBLE_PANIC: &[u8] = b"\r\nDOUBLE PANIC\n\0";
pub const PRESS_RESET: &[u8] = b"\n[Press reset or ENTER to restart.]\0";
pub const OFFSET_FORMAT: &[u8] = b"offset=0x%x 0x%x\n\0";

/// ARCS file descriptors the close-everything helper walks.
#[cfg(target_arch = "mips")]
const DESCRIPTORS: u32 = 20;

/// How many times `panic` has been entered since the last restart prompt.
pub static PANIC_ENTERED: Global<u32> = Global::new(0);

/// What `panic` does on its `entered`-th entry (0 for the first).
#[derive(Debug, PartialEq, Eq)]
pub enum PanicStage {
    /// Print the message and wait for ENTER.
    First,
    /// A panic inside the panic: say so, then hang.
    Double,
    /// A third: hang quietly.
    Silent,
}

pub fn panic_stage(entered: u32) -> PanicStage {
    match entered {
        0 => PanicStage::First,
        1 => PanicStage::Double,
        _ => PanicStage::Silent,
    }
}

/// ENTER ends the wait, as a line feed or a carriage return.
pub fn is_enter(c: i32) -> bool {
    c == 10 || c == 13
}

/// The CPU number: always 0 here. Private vector entry 10.
pub extern "C" fn current_cpu_number() -> u32 {
    0
}

/// Close every descriptor from 0 to 19.
#[cfg(target_arch = "mips")]
pub fn close_all_then_return() {
    for fd in 0..DESCRIPTORS {
        crate::arcs_io::Close(fd);
    }
}

/// With a debug block present, trap into the debugger; then ask for ENTER and re-enter the
/// interactive monitor.
#[cfg(target_arch = "mips")]
pub fn panic_notice() {
    if crate::hw::r32(crate::spb_vectors_regs::SPB_BASE + 16) != 0 {
        crate::assert_panic::abort_trap();
    }
    unsafe { crate::libc_stdio::printf_console(PRESS_RESET.as_ptr()) };
    while !is_enter(crate::libc_stdio::getchar_console()) {}
    *PANIC_ENTERED.get() = 0;
    crate::arcs_entry_stubs::arcs_enter_interactive_stub();
}

/// Print `PANIC: ` and the message the formatter builds from `fmt` and `args`, then wait for
/// ENTER. A second panic prints DOUBLE PANIC and a third says nothing; both hang.
#[cfg(target_arch = "mips")]
pub fn panic(fmt: *const u8, args: &[u32]) {
    let entered = *PANIC_ENTERED.get();
    *PANIC_ENTERED.get() = entered + 1;
    match panic_stage(entered) {
        PanicStage::First => {}
        PanicStage::Double => {
            crate::console_raw_output::puts_raw_console(DOUBLE_PANIC.as_ptr());
            loop {}
        }
        PanicStage::Silent => loop {},
    }
    crate::console_raw_output::puts_raw_console(PANIC_PREFIX.as_ptr());
    crate::libc_stdio::printf_console_buffered(fmt, args.as_ptr());
    crate::libc_stdio::putchar_console(u32::from(b'\n'));
    panic_notice();
}

/// Print the descriptor's current file position: Seek by 0 from the current position gives
/// the two words printed.
#[cfg(target_arch = "mips")]
pub fn print_file_offset(fd: u32) {
    let mut offset = [0u32; 2];
    crate::arcs_io::Seek(fd, offset.as_mut_ptr(), 1);
    unsafe { crate::libc_stdio::printf_console(OFFSET_FORMAT.as_ptr(), offset[0], offset[1]) };
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn second_panic_says_so_and_the_third_is_quiet() {
        assert_eq!(panic_stage(0), PanicStage::First);
        assert_eq!(panic_stage(1), PanicStage::Double);
        assert_eq!(panic_stage(2), PanicStage::Silent);
        assert_eq!(panic_stage(7), PanicStage::Silent);
    }

    #[test]
    fn only_a_line_feed_or_carriage_return_ends_the_wait() {
        assert!(is_enter(10) && is_enter(13));
        assert!(!is_enter(b'x' as i32) && !is_enter(-1));
        assert_eq!(current_cpu_number(), 0);
    }
}
