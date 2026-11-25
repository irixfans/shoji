//! What the reports reach outside this module, so host tests can stand in for it. The tables, the
//! record and the flags are words at addresses the handlers read through `r32` and `w32`; on the
//! target those addresses are the module's statics, in the model they are the stock addresses.

use super::tables;

pub use crate::config_tree_core::ext::{r32, w32};

#[cfg(target_arch = "mips")]
pub use target::*;
#[cfg(all(test, not(target_arch = "mips")))]
pub use super::sim_tests::*;

/// One printf argument: a word, or a string the format prints with `%s`.
#[derive(Clone, Copy)]
pub enum Arg {
    Num(u32),
    Str(&'static [u8]),
}

/// The address of a field table, as the printf reads it.
pub fn table_exc() -> u32 {
    tables::EXC_NAMES.as_ptr() as usize as u32
}

pub fn table_status() -> u32 {
    tables::STATUS_FIELDS.as_ptr() as usize as u32
}

pub fn table_cause() -> u32 {
    tables::CAUSE_FIELDS.as_ptr() as usize as u32
}

pub fn table_cache() -> u32 {
    tables::CACHE_FIELDS.as_ptr() as usize as u32
}

/// Digits of `value` in `base` into `buf`, NUL-terminated.
pub fn number(buf: &mut [u8; 36], value: u32, base: i32) {
    crate::libc_stdio::format::number_to_string(buf.as_mut_ptr(), value, base);
}

#[cfg(target_arch = "mips")]
mod target {
    use super::Arg;
    use crate::rt::Global;
    use crate::trap_vectors::EXCEPTION_RECORD;

    /// The record words reset clears: byte offsets 0x4c and 0x34.
    const JMP_BUF_WORD: usize = 0x13;
    const DEPTH_WORD: usize = 0xd;

    static FAULT: Global<[u32; 32]> = Global::new([0; 32]);
    static INT: Global<[u32; 8]> = Global::new([0; 8]);
    static CACHE: Global<[u32; 3]> = Global::new([0; 3]);
    static DUMP_SAVED_REGS: Global<u32> = Global::new(1);
    static CURRENT: Global<u32> = Global::new(0);

    fn addr<T>(g: &Global<T>) -> u32 {
        g.as_ptr() as usize as u32
    }

    /// The boot CPU's record: its first word, then the words the handlers use.
    pub fn record_base() -> u32 {
        unsafe { core::ptr::addr_of!((*EXCEPTION_RECORD.as_ptr()).words) as usize as u32 }
    }

    /// The frame area that follows the record words.
    pub fn default_frame() -> u32 {
        unsafe { core::ptr::addr_of!((*EXCEPTION_RECORD.as_ptr()).frame) as usize as u32 }
    }

    pub fn fault_table() -> u32 {
        addr(&FAULT)
    }

    pub fn int_table() -> u32 {
        addr(&INT)
    }

    pub fn cache_table() -> u32 {
        addr(&CACHE)
    }

    pub fn dump_saved_regs() -> u32 {
        *DUMP_SAVED_REGS.get()
    }

    pub fn set_dump_saved_regs(v: u32) {
        *DUMP_SAVED_REGS.get() = v;
    }

    pub fn clear_current() {
        *CURRENT.get() = 0;
    }

    /// The CPU the caller runs on; one CPU, so 0.
    pub fn current_cpu() -> u32 {
        crate::panic_libsc_misc::current_cpu_number()
    }

    /// Coprocessor 1's control and status register, read as stock's routine does.
    pub fn read_fcr31() -> u32 {
        let v: u32;
        unsafe {
            core::arch::asm!(
                ".set push",
                ".set hardfloat",
                "cfc1 {0}, $31",
                ".set pop",
                out(reg) v,
                options(nomem, nostack, preserves_flags)
            );
        }
        v
    }

    pub fn printf(fmt: &'static [u8], args: &[Arg]) {
        let mut words = [0u32; 8];
        for (w, a) in words.iter_mut().zip(args) {
            *w = match *a {
                Arg::Num(n) => n,
                Arg::Str(s) => s.as_ptr() as usize as u32,
            };
        }
        let _ = crate::libc_stdio::printf_console_buffered(fmt.as_ptr(), words.as_ptr());
    }

    /// Print a NUL-terminated string on the raw console.
    pub fn puts(s: &[u8]) {
        crate::console_raw_output::puts_raw_console(s.as_ptr());
    }

    pub fn panic_text(text: &'static [u8]) -> ! {
        crate::panic_libsc_misc::panic(text.as_ptr(), &[]);
        loop {}
    }

    pub fn longjmp(buf: u32, val: u32) -> ! {
        crate::libc_setjmp::longjmp(buf as usize as *const u32, val as i32)
    }

    /// The stock routine that prints and hangs on an ECC error.
    pub fn ecc_decode_hang() -> ! {
        crate::crash_hooks::crash_hook_ecc_error_decode()
    }

    pub fn spin() -> ! {
        loop {}
    }

    /// Stock 0x81018320: forget the exception being reported, stop the time-out timer and clear the CPU's saved
    /// jump buffer and nesting count.
    pub fn reset_exception_state() {
        clear_current();
        crate::timeout_timer::timeout_clear();
        let words = &mut EXCEPTION_RECORD.get().words;
        words[JMP_BUF_WORD] = 0;
        words[DEPTH_WORD] = 0;
    }
}
