//! What the network stack and the network loaders ask of the rest of the firmware. Memory is
//! addressed by 32-bit address and routines are named as SGI's are, so the same code runs on the
//! target and, over a model of memory and of the routines it calls, in the host tests.

/// An Ethernet driver the stack can use: its set-up, a probe that says whether unit `n` exists
/// (negative when there are no more units of the driver, 0 when this one is absent), and the
/// open and close the device entry runs.
#[derive(Clone, Copy)]
pub struct NetDriver {
    pub init: fn(),
    pub probe: fn(u32) -> i32,
    pub open: fn(u32) -> u32,
    pub close: fn(u32) -> u32,
}

#[cfg(target_arch = "mips")]
pub use target::*;

#[cfg(all(test, not(target_arch = "mips")))]
pub use crate::net_model_tests::*;

#[cfg(target_arch = "mips")]
mod target {
    use crate::rt::Global;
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
    pub fn w8(a: u32, v: u32) {
        unsafe { write_volatile(a as *mut u8, v as u8) }
    }
    pub fn w16(a: u32, v: u32) {
        unsafe { write_volatile(a as *mut u16, crate::be::Be::be(v as u16)) }
    }
    pub fn w32(a: u32, v: u32) {
        unsafe { write_volatile(a as *mut u32, crate::be::Be::be(v)) }
    }

    /// The address of a firmware variable.
    pub fn addr_of<T>(variable: &'static Global<T>) -> u32 {
        variable.as_ptr() as usize as u32
    }
    /// The address of a constant string.
    pub fn static_addr(s: &'static [u8]) -> u32 {
        s.as_ptr() as usize as u32
    }
    /// The address a routine is called by.
    pub fn code_addr(f: extern "C-unwind" fn()) -> u32 {
        f as usize as u32
    }
    /// Run `f` with the address of `N` words of stack.
    pub fn with_stack_words<const N: usize, R>(f: impl FnOnce(u32) -> R) -> R {
        let mut words = [0u32; N];
        f(words.as_mut_ptr() as usize as u32)
    }

    /// Call a routine by address; the interface records hold code addresses as words.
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
    pub fn call3(f: u32, a: u32, b: u32, c: u32) -> u32 {
        let f: extern "C" fn(u32, u32, u32) -> u32 = unsafe { core::mem::transmute(f as usize) };
        f(a, b, c)
    }

    fn ec_init() {
        crate::mace_ec::mace_ec_init();
    }
    fn ec_probe(unit: u32) -> i32 {
        crate::mace_ec::unit_status(unit)
    }
    fn ec_open(entry: u32) -> u32 {
        crate::mace_ec::mace_ec_open(entry)
    }
    fn ec_close(_entry: u32) -> u32 {
        crate::mace_ec::mace_ec_close();
        0
    }
    /// The drivers: the one Ethernet controller.
    static DRIVERS: [super::NetDriver; 1] = [super::NetDriver { init: ec_init, probe: ec_probe, open: ec_open, close: ec_close }];
    pub fn driver_count() -> u32 {
        DRIVERS.len() as u32
    }
    pub fn driver(index: u32) -> super::NetDriver {
        DRIVERS[index as usize]
    }

    pub fn memmove(src: u32, dst: u32, n: u32) {
        crate::libc_string_mem::memmove(src as *const u8, dst as *mut u8, n)
    }
    pub fn memset_zero(dst: u32, n: u32) {
        crate::libc_string_mem::memset_zero(dst as *mut u8, n as i32)
    }
    /// 0 when the `n` bytes are equal.
    pub fn memcmp(a: u32, b: u32, n: u32) -> u32 {
        crate::libc_string_mem::memcpy_words(a as *const u8, b as *const u8, n as i32)
    }
    pub fn strcpy(dst: u32, src: u32) {
        crate::libc_string_mem::strcpy(dst as *mut u8, src as *const u8);
    }
    pub fn strlen(s: u32) -> u32 {
        crate::libc_string_mem::strlen_046cc4(s as *const u8)
    }
    pub fn strcmp(a: u32, b: u32) -> i32 {
        crate::libc_string_mem::strcmp(a as *const u8, b as *const u8)
    }
    pub fn strchr(s: u32, c: u32) -> u32 {
        crate::libc_string_mem::strchr(s as *const u8, c as i32) as usize as u32
    }
    pub fn min_signed(a: i32, b: i32) -> i32 {
        crate::libc_stdio::min_signed(a, b)
    }

    pub fn malloc(n: u32) -> u32 {
        crate::malloc_heap::malloc(n) as usize as u32
    }
    pub fn free(a: u32) {
        crate::malloc_heap::free(a as *mut u8)
    }
    pub fn malloc_dma(n: u32) -> u32 {
        crate::malloc_heap::malloc_aligned_dma(n) as usize as u32
    }
    pub fn free_dma(a: u32) {
        crate::malloc_heap::free_alias_b(a as *mut u8)
    }

    /// Print on the console; the format takes at most six arguments.
    pub fn printf(fmt: &'static [u8], args: &[u32]) {
        let f = fmt.as_ptr();
        let a = |i: usize| args.get(i).copied().unwrap_or(0);
        unsafe {
            match args.len() {
                0 => crate::libc_stdio::printf_console(f),
                1 => crate::libc_stdio::printf_console(f, a(0)),
                2 => crate::libc_stdio::printf_console(f, a(0), a(1)),
                3 => crate::libc_stdio::printf_console(f, a(0), a(1), a(2)),
                4 => crate::libc_stdio::printf_console(f, a(0), a(1), a(2), a(3)),
                5 => crate::libc_stdio::printf_console(f, a(0), a(1), a(2), a(3), a(4)),
                _ => crate::libc_stdio::printf_console(f, a(0), a(1), a(2), a(3), a(4), a(5)),
            };
        }
    }
    pub fn sprintf(dst: u32, fmt: &'static [u8], args: &[u32]) {
        let f = fmt.as_ptr();
        let d = dst as *mut u8;
        let a = |i: usize| args.get(i).copied().unwrap_or(0);
        unsafe {
            match args.len() {
                0 => crate::libc_stdio::sprintf(d, f),
                1 => crate::libc_stdio::sprintf(d, f, a(0)),
                2 => crate::libc_stdio::sprintf(d, f, a(0), a(1)),
                3 => crate::libc_stdio::sprintf(d, f, a(0), a(1), a(2)),
                4 => crate::libc_stdio::sprintf(d, f, a(0), a(1), a(2), a(3)),
                5 => crate::libc_stdio::sprintf(d, f, a(0), a(1), a(2), a(3), a(4)),
                _ => crate::libc_stdio::sprintf(d, f, a(0), a(1), a(2), a(3), a(4), a(5)),
            };
        }
    }
    /// Stop with a message (the routine waits for a key and re-enters the monitor).
    pub fn panic(fmt: &'static [u8]) {
        crate::panic_libsc_misc::panic(fmt.as_ptr(), &[])
    }

    pub fn getenv(name: &'static [u8]) -> u32 {
        crate::env_core::getenv(name.as_ptr()) as usize as u32
    }
    /// Debug and verbose levels, and the switch for UDP checksums.
    pub fn env_debug() -> u32 {
        *crate::env_core::ENV_DEBUG.get()
    }
    pub fn env_verbose() -> u32 {
        *crate::env_core::ENV_VERBOSE.get()
    }
    pub fn env_udpcksum() -> u32 {
        *crate::env_core::ENV_UDPCKSUM.get()
    }

    /// Arm the one-shot timeout (0 cancels); returns the seconds the previous one had left.
    pub fn timeout_arm(seconds: u32) -> u32 {
        crate::timeout_timer::timeout_arm(seconds)
    }
    pub fn signal_set_handler(signal: u32, handler: u32) -> u32 {
        crate::signals::signal_set_handler(signal as i32, handler)
    }
    pub fn idle_poll() {
        crate::arcs_io::idle_poll()
    }

    /// Run `body` under a jump buffer: true when it returned, false when a `longjmp` to the
    /// buffer cut it short.
    #[inline(never)]
    pub fn jump_guard(buf: &'static Global<[u32; 13]>, body: impl FnOnce()) -> bool {
        if crate::libc_setjmp::setjmp(buf.as_ptr().cast()) == 0 {
            body();
            true
        } else {
            false
        }
    }
    pub fn longjmp(buf: &'static Global<[u32; 13]>, value: i32) -> ! {
        crate::libc_setjmp::longjmp(buf.as_ptr().cast(), value)
    }

    // Routines of groups that are rebuilt on their own, under the module map's names.
    /// The text of an Ethernet address, in a buffer the network stack owns.
    pub fn format_mac(mac: u32) -> u32 {
        crate::net_stack::format_mac(mac)
    }
    /// Drop a reference to socket `index` of the network stack.
    pub fn free_socket(index: u32) {
        crate::net_stack::free_socket(index);
    }
    /// The host part of an IP address, by its class.
    pub fn inet_lnaof(ip: u32) -> u32 {
        crate::text_prompts::host_part(ip)
    }
    /// The dotted text of an IP address, in a buffer the routine owns.
    pub fn inet_ntoa(ip: u32) -> u32 {
        crate::text_prompts::address_text(ip) as usize as u32
    }
    /// Parse dotted text into `*out`; -1 for text that is not an address.
    pub fn inet_addr(out: u32, text: u32) {
        crate::text_prompts::parse_dotted_address(out as usize as *mut u32, text as usize as *const u8);
    }
    /// The 16-bit ones-complement sum of `len` bytes from `ptr`, continued from `init`.
    pub fn cksum_sum(ptr: u32, len: u32, init: u32) -> u32 {
        crate::libc_endian_cksum::libc_endian_cksum_fn_040edc(ptr as usize as *const u8, len as i32, init)
    }
    /// The two bytes of a halfword swapped.
    pub fn swap16(v: u32) -> u32 {
        crate::libc_endian_cksum::libc_endian_cksum_fn_040f54(v)
    }
    // Routines the loaders call.
    pub fn code_addr1(f: extern "C" fn(u32) -> u32) -> u32 {
        f as usize as u32
    }
    pub fn strncmp(a: u32, b: u32, n: u32) -> i32 {
        crate::libc_string_mem::strncmp(a as *const u8, b as *const u8, n as i32)
    }
    pub fn strncpy(dst: u32, src: u32, n: u32) {
        crate::libc_string_mem::strncpy(dst as *mut u8, src as *const u8, n as i32);
    }
    /// Enter a device name with its filesystem driver and the component types it serves.
    pub fn register_device_name(routine: u32, name: u32, type_mask: u32) {
        crate::arcs_path_resolve::register_device_name(routine, name, type_mask);
    }
    /// A 1 KiB buffer for packets (stopping with a message when there is none), and its release.
    pub fn alloc_io_buffers() -> u32 {
        crate::arcs_io::alloc_io_buffers()
    }
    pub fn free_io_buffer(buffer: u32) {
        crate::arcs_io::free_io_buffer(buffer)
    }
    pub fn time_to_seconds() -> u32 {
        crate::date_time::time_to_seconds()
    }
    pub fn set_environment_variable(name: u32, value: u32) -> u32 {
        crate::arcs_io::set_environment_variable(name, value)
    }
    /// Set a variable in the environment's string table only (no flash write).
    pub fn strtab_set(name: u32, value: u32) {
        crate::string_table::strtab_set(name as *const u8, value as *const u8, crate::env_core::ENV_TABLE.as_ptr().cast());
    }
    pub fn progress_spinner_start(interval: u32) {
        crate::libc_stdio::progress_spinner_start(interval)
    }
    pub fn progress_spinner_tick() {
        crate::libc_stdio::progress_spinner_tick()
    }
    pub fn progress_spinner_clear() {
        crate::libc_stdio::progress_spinner_clear()
    }
    /// Swap the bytes of `n` words in place.
    pub fn swap_words(ptr: u32, n: u32) {
        crate::libc_endian_cksum::libc_endian_cksum_fn_040f94(ptr as usize as *mut u32, n);
    }
}

