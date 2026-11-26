//! What the Adaptec driver asks of the rest of the firmware. Records are addressed by 32-bit
//! address; a device register is a byte access to a bus address; everything else is a call.

use crate::scsi_adaptec_regs::*;

pub use crate::config_tree_core::ext::{r16 as rh, r32 as rw, r8 as rb, w16 as wh, w32 as ww, w8 as wb};

/// A byte of the chip's register window.
#[inline(always)]
pub fn adp_read_u8(addr: u32) -> u32 {
    rb(addr)
}

#[inline(always)]
pub fn adp_write_u8(addr: u32, v: u32) {
    wb(addr, v & 0xff)
}

/// The byte offset of register `r` after the bus swap, as a runtime value (stock calls this routine
/// with the register number 0x23, 0x31 and 0x45).
#[inline(always)]
pub fn adp_swizzle_helper(r: u32) -> u32 {
    (r & 0xff) ^ 3
}

pub fn printf(fmt: &'static [u8], args: &[u32]) {
    let f = fmt.as_ptr();
    unsafe {
        match *args {
            [] => crate::libc_stdio::printf_console(f),
            [a] => crate::libc_stdio::printf_console(f, a),
            [a, b] => crate::libc_stdio::printf_console(f, a, b),
            [a, b, c] => crate::libc_stdio::printf_console(f, a, b, c),
            _ => crate::libc_stdio::printf_console(f, args[0], args[1], args[2], args[3]),
        };
    }
}

pub fn sprintf(dst: u32, fmt: &'static [u8], arg: u32) {
    unsafe { crate::libc_stdio::sprintf(dst as *mut u8, fmt.as_ptr(), arg) };
}

/// A device register word or byte (the PCI error latch and the chip's own window).
pub fn dev_rw(a: u32) -> u32 {
    rw(a)
}
pub fn dev_ww(a: u32, v: u32) {
    ww(a, v)
}
pub fn dev_rb(a: u32) -> u32 {
    rb(a)
}
pub fn dev_wb(a: u32, v: u32) {
    wb(a, v & 0xff)
}

pub fn call1(f: u32, a: u32) -> u32 {
    crate::config_tree_core::ext::call1(f, a)
}

#[inline(never)]
pub fn calloc_dma(n: u32) -> u32 {
    crate::malloc_heap::malloc_aligned_dma(n) as usize as u32
}
#[inline(never)]
pub fn free_dma(a: u32) {
    crate::malloc_heap::free_alias_b(a as usize as *mut u8)
}

pub fn static_addr(s: &'static [u8]) -> u32 {
    s.as_ptr() as usize as u32
}

#[inline(never)]
pub fn delay_us(us: u32) {
    crate::hw_primitives::delay_us(us);
}

#[inline(never)]
pub fn malloc(n: u32) -> u32 {
    crate::malloc_heap::malloc(n) as usize as u32
}

#[inline(never)]
pub fn calloc(count: u32, size: u32) -> u32 {
    crate::malloc_heap::calloc(count, size) as usize as u32
}

#[inline(never)]
pub fn free(a: u32) {
    crate::malloc_heap::free(a as usize as *mut u8)
}

pub fn memset_zero(a: u32, n: u32) {
    crate::libc_string_mem::memset_zero(a as usize as *mut u8, n as i32)
}

pub fn memmove(src: u32, dst: u32, n: u32) {
    crate::libc_string_mem::memmove(src as usize as *const u8, dst as usize as *mut u8, n)
}

pub fn strlen(s: u32) -> u32 {
    crate::libc_string_mem::strlen_046cc4(s as usize as *const u8)
}

pub fn strcat(dst: u32, src: u32) {
    crate::libc_string_mem::strcat(dst as usize as *mut u8, src as usize as *const u8);
}

pub fn strcpy(dst: u32, src: u32) {
    crate::libc_string_mem::strcpy(dst as usize as *mut u8, src as usize as *const u8);
}

pub fn strncpy(dst: u32, src: u32, n: u32) {
    crate::libc_string_mem::strncpy(dst as usize as *mut u8, src as usize as *const u8, n as i32);
}

pub fn strncat(dst: u32, src: u32, n: u32) {
    crate::libc_string_mem::libc_string_mem_fn_0473d4(dst as usize as *mut u8, src as usize as *const u8, n as i32);
}

#[inline(never)]
pub fn getenv(name: &'static [u8]) -> u32 {
    crate::env_core::getenv(name.as_ptr()) as usize as u32
}

pub fn atoi_hex_or_dec(s: u32) -> u32 {
    crate::libc_strtol::atoi_hex_or_dec(s as usize as *const u8)
}

#[inline(never)]
pub fn add_child(parent: u32, component: u32, data: u32) -> u32 {
    if !cfg!(target_endian = "little") {
        return crate::config_tree_core::AddChild(parent, component, data);
    }
    let mut words = [0u32; 9];
    for (i, w) in words.iter_mut().enumerate() {
        *w = unsafe { (component as usize as *const u32).add(i).read() };
    }
    crate::config_tree_core::add_words_child(parent, words, data)
}

#[inline(never)]
pub fn set_component_key(node: u32, driver: u32) {
    crate::config_tree_core::set_component_key(node, driver);
}

#[inline(never)]
pub fn config_malloc_failed(what: &'static [u8]) {
    crate::config_ip32::config_malloc_failed(static_addr(what));
}

/// The address of a routine, for a table the driver or the tree keeps.
pub fn code_addr(f: usize) -> u32 {
    f as u32
}

pub fn call3(f: u32, a: u32, b: u32, c: u32) -> u32 {
    let f: extern "C" fn(u32, u32, u32) -> u32 = unsafe { core::mem::transmute(f as usize) };
    f(a, b, c)
}

/// Call a routine of the driver's tables by address.
pub fn call2(f: u32, a: u32, b: u32) -> u32 {
    crate::config_tree_core::ext::call2(f, a, b)
}

/// SGI's range write-back for DMA buffers: every data-cache line, then every secondary-cache
/// line, that holds `len` bytes at `addr`, by hit operations. Stock refuses nothing here: its test
/// for a bad address can never be true.
#[inline(never)]
pub fn cache_wb_inval_range(addr: u32, len: u32) {
    use crate::cpu::*;
    use crate::regs::{CACHE_ADDR_MASK, KSEG0};
    let start = (addr & CACHE_ADDR_MASK) | KSEG0;
    let end = start.wrapping_add(len);
    let mask = !*DCACHE_MASK.get();
    let (mut p, last) = (start & mask, end & mask);
    crate::hw::sync();
    loop {
        crate::hw::cache::<HIT_WB_INV_D>(p & mask);
        p = p.wrapping_add(*DCACHE_LINE.get());
        if last < p {
            break;
        }
    }
    if *SCACHE_SIZE.get() != 0 && *CACHE_KIND.get() != 0 {
        let mask = !*SCACHE_MASK.get();
        let (mut p, last) = (start & mask, end & mask);
        crate::hw::sync();
        loop {
            crate::hw::cache::<HIT_WB_INV_S>(p & mask);
            p = p.wrapping_add(*SCACHE_LINE.get());
            if last < p {
                break;
            }
        }
    }
}

/// SGI's write-back of a range through the cache table, for the sense buffer.
#[inline(never)]
pub fn cache_range_op_a(addr: u32, len: u32) {
    crate::cpu::cache_range_op_a(addr, len);
}

#[inline(never)]
pub fn flush_all_caches() {
    crate::cpu::flush_all();
}

// Calls into the PCI layer and the other SCSI drivers.
pub fn pci_register(record: u32) -> u32 {
    crate::pci::pci_register(record) as u32
}

pub fn pci_get_cfg(handle: u32, reg: u32) -> u32 {
    crate::pci::pci_get_cfg(handle, reg)
}

pub fn pci_put_cfg(handle: u32, reg: u32, value: u32) {
    crate::pci::pci_put_cfg(handle, reg, value);
}

pub fn scsi_glue_hook(a: u32) {
    crate::scsi_glue::scsi_glue_fn_022b5c(a);
}

pub fn tape_name_suffix(inquiry: u32) -> u32 {
    crate::scsi_tape::scsi_tape_fn_035e1c(inquiry, 0)
}

pub fn parse_sync_enable(value: u32, out: u32) {
    crate::monitor_commands::monitor_commands_fn_046e00(value as usize as *const u8, out as usize as *mut u32);
}

/// The fixture build reports the call here, where the fixture can see its arguments; without it the call is the
/// boot-start module's, which is a stub that never returns until that module is rebuilt.
#[cfg(feature = "fixture")]
#[unsafe(no_mangle)]
#[inline(never)]
pub extern "C" fn adp_fixture_boot_log(level: u32, fmt: *const u8, a: u32) -> u32 {
    core::hint::black_box((level, fmt, a));
    0
}

pub fn console_log(level: u32, fmt: &'static [u8], a: u32, b: u32, c: u32, d: u32) {
    let _ = (b, c, d);
    // The routine takes up to four values after the format; the stub takes the first only.
    #[cfg(feature = "fixture")]
    adp_fixture_boot_log(level, fmt.as_ptr(), a);
    #[cfg(not(feature = "fixture"))]
    crate::boot_start_system::boot_start_system_fn_045d80(level, fmt.as_ptr(), a);
}

pub fn disk_driver_entry() -> u32 {
    crate::disk_dksc::disk_dksc_fn_0272c8 as usize as u32
}

pub fn tape_driver_entry() -> u32 {
    crate::scsi_tape::scsi_tape_fn_035d6c as usize as u32
}
