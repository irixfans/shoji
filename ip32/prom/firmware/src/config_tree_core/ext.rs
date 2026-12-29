//! What the ARCS modules ask of the rest of the firmware. Memory is addressed by 32-bit
//! address so the same code runs on the target and over a RAM model in host tests.

/// The cache sizes and line sizes the CPU set-up read from the CPU. The tertiary words are
/// those of CPUs with a third cache; the R10000 family has none.
#[derive(Clone, Copy, Default)]
pub struct CacheGeometry {
    pub icache_size: u32,
    pub dcache_size: u32,
    pub scache_size: u32,
    pub scache_size_copy: u32,
    pub tcache_size: u32,
    pub icache_line: u32,
    pub dcache_line: u32,
    pub scache_line: u32,
    pub tcache_line: u32,
}

#[cfg(target_arch = "mips")]
pub use target::*;

#[cfg(all(test, not(target_arch = "mips")))]
pub use super::sim::*;

#[cfg(target_arch = "mips")]
mod target {
    use core::ptr::{read_volatile, write_volatile};

    pub fn r8(a: u32) -> u32 {
        u32::from(unsafe { read_volatile(a as *const u8) })
    }
    pub fn r16(a: u32) -> u32 {
        u32::from(crate::be::Be::be(unsafe { read_volatile(a as *const u16) }))
    }
    pub fn r32(a: u32) -> u32 {
        crate::be::Be::be(unsafe { read_volatile(a as *const u32) })
    }
    /// A word in the CPU's own order, as a string table holds its pointers and count.
    pub fn r32_native(a: u32) -> u32 {
        unsafe { read_volatile(a as *const u32) }
    }
    pub fn w8(a: u32, v: u32) {
        unsafe { write_volatile(a as *mut u8, v as u8) }
    }
    pub fn w16(a: u32, v: u32) {
        unsafe { write_volatile(a as *mut u16, crate::be::Be::be(v as u16)) }
    }
    pub fn w32(a: u32, v: u32) {
        unsafe { write_volatile(a as *mut u32, crate::be::Be::be(v)) }
    }

    /// The address of a constant string (or table).
    pub fn static_addr(s: &'static [u8]) -> u32 {
        s.as_ptr() as u32
    }

    /// Scratch component the board installers fill in and hand to `AddChild`, which copies
    /// it: class, type, flags, version and revision, key, affinity, data size, identifier
    /// length, identifier address.
    pub fn component_template(words: [u32; 9]) -> u32 {
        static TEMPLATE: crate::rt::Global<[u32; 9]> = crate::rt::Global::new([0; 9]);
        *TEMPLATE.get() = words.map(crate::be::Be::be);
        TEMPLATE.as_ptr() as u32
    }

    pub fn malloc(n: u32) -> u32 {
        crate::malloc_heap::malloc(n) as u32
    }
    pub fn free(a: u32) {
        crate::malloc_heap::free(a as *mut u8)
    }
    /// An I/O buffer the transfer engine may write: cache-line aligned.
    pub fn malloc_aligned_dma(n: u32) -> u32 {
        crate::malloc_heap::malloc_aligned_dma(n) as u32
    }
    pub fn free_dma(a: u32) {
        crate::malloc_heap::free_alias_b(a as *mut u8)
    }
    pub fn memmove(src: u32, dst: u32, n: u32) {
        crate::libc_string_mem::memmove(src as *const u8, dst as *mut u8, n)
    }
    pub fn memset_zero(dst: u32, n: u32) {
        crate::libc_string_mem::memset_zero(dst as *mut u8, n as i32)
    }
    pub fn strncpy(dst: u32, src: u32, n: u32) {
        crate::libc_string_mem::strncpy(dst as *mut u8, src as *const u8, n as i32);
    }
    pub fn strdup(s: u32) -> u32 {
        crate::libc_string_mem::strdup(s as *const u8) as u32
    }
    pub fn strcpy(dst: u32, src: u32) {
        crate::libc_string_mem::strcpy(dst as *mut u8, src as *const u8);
    }
    pub fn strcat(dst: u32, src: u32) {
        crate::libc_string_mem::strcat(dst as *mut u8, src as *const u8);
    }
    pub fn strcmp(a: u32, b: u32) -> i32 {
        crate::libc_string_mem::strcmp(a as *const u8, b as *const u8)
    }
    pub fn strncmp(a: u32, b: u32, n: u32) -> i32 {
        crate::libc_string_mem::strncmp(a as *const u8, b as *const u8, n as i32)
    }
    pub fn strlen(s: u32) -> u32 {
        crate::libc_string_mem::strlen_046cc4(s as *const u8)
    }
    pub fn strchr(s: u32, c: u32) -> u32 {
        crate::libc_string_mem::strchr(s as *const u8, c as i32) as u32
    }
    pub fn is_digit(c: u32) -> bool {
        crate::libc_string_mem::ctype_flags(c as i32) & 4 != 0
    }
    /// Convert the number at `s` into the word at `out`; returns where it stopped.
    pub fn strtoul_base(s: u32, out: u32) -> u32 {
        crate::libc_strtol::strtoul_base(s as *const u8, out as *mut u32) as u32
    }
    pub fn strtoul(s: u32) -> (u32, u32) {
        let mut value = 0u32;
        let end = strtoul_base(s, &mut value as *mut u32 as usize as u32);
        let mut value = value;
        crate::be::be_cell(&mut value);
        (value, end)
    }
    /// 64-bit `a + b` of two position pairs into `out`, and `v` added to the pair at `pair`.
    pub fn add_64(a: u32, b: u32, out: u32) {
        crate::libc_strtol::add_64(a as *const u32, b as *const u32, out as *mut u32);
    }
    pub fn add_32_to_64(v: u32, pair: u32) {
        crate::libc_strtol::add_32_to_64(v, pair as *mut u32);
    }

    /// The address of a firmware variable that loaded programs are given a pointer to.
    pub fn addr_of_static<T>(variable: &'static crate::rt::Global<T>) -> u32 {
        variable.as_ptr() as usize as u32
    }
    /// Run `f` with the address of `N` words of stack.
    pub fn with_stack_words<const N: usize, R>(f: impl FnOnce(u32) -> R) -> R {
        let mut words = [0u32; N];
        f(words.as_mut_ptr() as usize as u32)
    }

    /// Call a function by address; the firmware's tables hold code addresses as words.
    pub fn call0(f: u32) -> u32 {
        let f: extern "C" fn() -> u32 = unsafe { core::mem::transmute(f as usize) };
        f()
    }
    pub fn call1(f: u32, a: u32) -> u32 {
        let f: extern "C" fn(u32) -> u32 = unsafe { core::mem::transmute(f as usize) };
        f(a)
    }
    pub fn call2(f: u32, a: u32, b: u32) -> u32 {
        let f: extern "C" fn(u32, u32) -> u32 = unsafe { core::mem::transmute(f as usize) };
        f(a, b)
    }
    pub fn code_addr1(f: extern "C" fn(u32) -> u32) -> u32 {
        f as usize as u32
    }

    // Console and error output. The formats are constant strings.
    pub fn printf0(fmt: &'static [u8]) {
        unsafe { crate::libc_stdio::printf_console(fmt.as_ptr()) };
    }
    pub fn printf1(fmt: &'static [u8], a: u32) {
        unsafe { crate::libc_stdio::printf_console(fmt.as_ptr(), a) };
    }
    pub fn printf4(fmt: &'static [u8], a: u32, b: u32, c: u32, d: u32) {
        unsafe { crate::libc_stdio::printf_console(fmt.as_ptr(), a, b, c, d) };
    }
    pub fn sprintf3(dst: u32, fmt: &'static [u8], a: u32, b: u32, c: u32) {
        unsafe { crate::libc_stdio::sprintf(dst as *mut u8, fmt.as_ptr(), a, b, c) };
    }
    pub fn assert_fail(expr: &'static [u8], file: &'static [u8], line: u32) {
        crate::assert_panic::assert_fail(expr.as_ptr(), file.as_ptr(), line)
    }
    pub fn panic(fmt: &'static [u8]) {
        crate::panic_libsc_misc::panic(fmt.as_ptr(), &[])
    }

    // Callees outside the ARCS modules.
    pub fn getenv(name: &'static [u8]) -> u32 {
        crate::env_core::getenv(name.as_ptr()) as u32
    }
    pub fn getenv_addr(name: u32) -> u32 {
        crate::env_core::getenv(name as *const u8) as u32
    }
    pub fn env_set(name: u32, value: u32) -> u32 {
        crate::env_core::env_set(name as *const u8, value as *const u8, 0) as u32
    }
    pub fn rtc_get_time(out: u32) {
        crate::date_time::rtc_get_time(out)
    }
    pub fn timeout_check() {
        crate::timeout_timer::timeout_check()
    }
    pub fn poll_power_request() {
        crate::rtc_init_poll::poll_power_request()
    }
    pub fn signal_next_pending() -> u32 {
        crate::signals::signal_next_pending() as u32
    }
    pub fn signal_dispatch(n: u32) {
        crate::signals::signal_dispatch(n as i32)
    }
    pub fn crash_hook_cpu_savecfg() {
        crate::crash_hooks::crash_hook_cpu_savecfg()
    }
    pub fn read_prid_normalised() -> u32 {
        crate::cpu_regs_access::read_prid_normalised()
    }
    pub fn memory_size_bytes() -> u32 {
        crate::memory_sizing::memory_size_bytes()
    }
    pub fn serial_tx_raw(c: u32) {
        crate::console_serial::serial_tx_raw(c as u8)
    }
    /// Cache geometry the CPU set-up leaves behind: sizes, line sizes.
    pub fn cache_geometry() -> super::CacheGeometry {
        use crate::cpu::*;
        super::CacheGeometry {
            icache_size: *ICACHE_SIZE.get(),
            dcache_size: *DCACHE_SIZE.get(),
            scache_size: *SCACHE_SIZE.get(),
            scache_size_copy: *SCACHE_SIZE_COPY.get(),
            tcache_size: *TCACHE_SIZE.get(),
            icache_line: *ICACHE_LINE.get(),
            dcache_line: *DCACHE_LINE.get(),
            scache_line: *SCACHE_LINE.get(),
            tcache_line: *TCACHE_LINE.get(),
        }
    }
}
