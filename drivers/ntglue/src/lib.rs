//! What every IOC3 driver needs: console lines, status codes, IRP offsets, and finding and mapping the
//! IOC3 through the HAL's PCI calls.
#![no_std]
#![no_builtins]

use core::ffi::c_void;

pub type NtStatus = i32;
pub const SUCCESS: NtStatus = 0;
pub const UNSUCCESSFUL: NtStatus = 0xc000_0001u32 as i32;
pub const INVALID_PARAMETER: NtStatus = 0xc000_000du32 as i32;
pub const NO_SUCH_DEVICE: NtStatus = 0xc000_000eu32 as i32;
pub const INVALID_DEVICE_REQUEST: NtStatus = 0xc000_0010u32 as i32;
pub const BUFFER_TOO_SMALL: NtStatus = 0xc000_0023u32 as i32;
pub const IO_TIMEOUT: NtStatus = 0xc000_00b5u32 as i32;

// Offsets into the NT 4.0 structures (MIPS o32), from a clang probe of the DDK headers.
pub const DRV_MAJOR_FUNCTION: usize = 56;
pub const DEV_EXTENSION: usize = 40;
pub const DEV_FLAGS: usize = 28;
pub const IRP_SYSTEM_BUFFER: usize = 12;
pub const IRP_STATUS: usize = 24;
pub const IRP_INFORMATION: usize = 28;
pub const IRP_STACK: usize = 96;
/// Read and write `Length`, and a device control's `OutputBufferLength`.
pub const SL_LENGTH: usize = 4;
pub const SL_IN_LEN: usize = 8;
pub const SL_CODE: usize = 12;
pub const IRP_MJ_CREATE: usize = 0;
pub const IRP_MJ_CLOSE: usize = 2;
pub const IRP_MJ_READ: usize = 3;
pub const IRP_MJ_WRITE: usize = 4;
pub const IRP_MJ_DEVICE_CONTROL: usize = 14;
pub const IRP_MJ_CLEANUP: usize = 18;
pub const DO_BUFFERED_IO: u32 = 4;
pub const DO_DEVICE_INITIALIZING: u32 = 0x80;

#[repr(C)]
pub struct UnicodeString {
    pub length: u16,
    pub max: u16,
    pub buffer: *const u16,
}

// stdcall on x86, the one C convention on MIPS; the x86 kernel's fast-call exports are fastcall.
#[cfg(not(target_arch = "x86"))]
extern "system" {
    pub fn IofCompleteRequest(irp: *mut c_void, boost: i8);
}
#[cfg(target_arch = "x86")]
extern "fastcall" {
    pub fn IofCompleteRequest(irp: *mut c_void, boost: i8);
    fn KfAcquireSpinLock(lock: *mut u32) -> u8;
    fn KfReleaseSpinLock(lock: *mut u32, old: u8);
}

extern "system" {
    pub fn RtlInitUnicodeString(dst: *mut UnicodeString, src: *const u16);
    pub fn KeStallExecutionProcessor(us: u32);
    pub fn MmMapIoSpace(pa: i64, len: u32, cache: u8) -> *mut c_void;
    pub fn HalGetBusData(ty: u32, bus: u32, slot: u32, buf: *mut c_void, len: u32) -> u32;
    pub fn HalTranslateBusAddress(iface: u32, bus: u32, addr: i64, space: *mut u32, out: *mut i64) -> u8;
    pub fn HalDisplayString(s: *const u8);
    #[cfg(not(target_arch = "x86"))]
    fn KeAcquireSpinLockRaiseToDpc(lock: *mut u32) -> u8;
    #[cfg(not(target_arch = "x86"))]
    fn KeReleaseSpinLock(lock: *mut u32, old: u8);
    fn KeAcquireSpinLockAtDpcLevel(lock: *mut u32);
    fn KeReleaseSpinLockFromDpcLevel(lock: *mut u32);
}

// cdecl on both: a variadic call has no callee-cleaned form.
extern "C" {
    pub fn DbgPrint(fmt: *const u8, ...) -> u32;
}

/// Spin locks. NT 4.0 on x86 has no `KeAcquireSpinLockRaiseToDpc`; its raise-and-acquire is `KfAcquireSpinLock`.
pub mod lock {
    /// Raises to DISPATCH_LEVEL and takes `l`; returns the old level for `release`.
    #[inline(always)]
    pub unsafe fn acquire(l: &mut u32) -> u8 {
        #[cfg(target_arch = "x86")]
        return super::KfAcquireSpinLock(l);
        #[cfg(not(target_arch = "x86"))]
        return super::KeAcquireSpinLockRaiseToDpc(l);
    }

    #[inline(always)]
    pub unsafe fn release(l: &mut u32, old: u8) {
        #[cfg(target_arch = "x86")]
        super::KfReleaseSpinLock(l, old);
        #[cfg(not(target_arch = "x86"))]
        super::KeReleaseSpinLock(l, old);
    }

    /// For code already at DISPATCH_LEVEL, such as a DPC.
    #[inline(always)]
    pub unsafe fn acquire_at_dpc(l: &mut u32) {
        super::KeAcquireSpinLockAtDpcLevel(l);
    }

    #[inline(always)]
    pub unsafe fn release_at_dpc(l: &mut u32) {
        super::KeReleaseSpinLockFromDpcLevel(l);
    }
}

// Signatures only: consts are checked, not emitted, so the host test needs no NT symbols.
#[cfg(test)]
mod tests {
    use super::lock;
    const _: unsafe fn(&mut u32) -> u8 = lock::acquire;
    const _: unsafe fn(&mut u32, u8) = lock::release;
    const _: unsafe fn(&mut u32) = lock::acquire_at_dpc;
    const _: unsafe fn(&mut u32) = lock::release_at_dpc;

    #[test]
    fn lock_wrappers_compile_on_the_host() {}
}

/// A NUL-terminated UTF-16 constant from an ASCII literal.
#[macro_export]
macro_rules! wstr {
    ($s:expr) => {{
        const B: &[u8] = concat!($s, "\0").as_bytes();
        static W: [u16; B.len()] = {
            let mut out = [0u16; B.len()];
            let mut i = 0;
            while i < B.len() {
                out[i] = B[i] as u16;
                i += 1;
            }
            out
        };
        W.as_ptr()
    }};
}

/// `name: text`, then the value as eight hex digits when given, then a newline, NUL-terminated.
fn format_line(name: &str, text: &str, v: Option<u32>) -> [u8; 120] {
    let mut line = [0u8; 120]; // name, ": ", text, 8 digits, newline, NUL
    let mut n = 0;
    for &b in name.as_bytes().iter().chain(b": ").chain(text.as_bytes()).take(100) {
        if let Some(c) = line.get_mut(n) {
            *c = b;
            n += 1;
        }
    }
    if let Some(v) = v {
        for i in (0..8).rev() {
            if let Some(c) = line.get_mut(n) {
                *c = b"0123456789abcdef"[(v >> (4 * i)) as usize & 15];
                n += 1;
            }
        }
    }
    if let Some(c) = line.get_mut(n) {
        *c = b'\n';
    }
    line
}

/// The line on the HAL's console. For drivers that load before Win32: once a video driver owns the
/// display, the HAL takes it back for the first line.
#[inline]
pub fn say_hex(name: &str, text: &str, v: Option<u32>) {
    unsafe { HalDisplayString(format_line(name, text, v).as_ptr()) }
}

#[inline]
pub fn say(name: &str, text: &str) {
    say_hex(name, text, None);
}

/// The line through `DbgPrint`, for drivers that load after Win32 and must leave the screen alone.
/// Inline, so only a driver that calls it imports `DbgPrint`.
#[inline]
pub fn dbg_hex(name: &str, text: &str, v: Option<u32>) {
    unsafe { DbgPrint(b"%s\0".as_ptr(), format_line(name, text, v).as_ptr()) };
}

#[inline]
pub fn dbg(name: &str, text: &str) {
    dbg_hex(name, text, None);
}

pub unsafe fn complete(irp: *mut c_void, status: NtStatus, info: u32) -> NtStatus {
    let p = irp as *mut u8;
    *p.add(IRP_STATUS).cast::<i32>() = status;
    *p.add(IRP_INFORMATION).cast::<u32>() = info;
    IofCompleteRequest(irp, 0);
    status
}

/// The PCI bus holding the IOC3 and its memory BAR0 as a bus address, from the first slot that holds
/// the chip. The Origin 300's IOC3 is on bus 1 (its second XBridge head); a HAL with one bus answers
/// nothing for bus 1.
pub unsafe fn find_ioc3() -> Option<(u32, u32)> {
    let mut cfg = [0u32; 64];
    for bus in 0..2 {
        for slot in 0..8 {
            let n = HalGetBusData(4, bus, slot, cfg.as_mut_ptr().cast(), 256);
            if n >= 0x14 && cfg[0] as u16 == ioc3::ps2::VENDOR && (cfg[0] >> 16) as u16 == ioc3::ps2::DEVICE_ID {
                return Some((bus, cfg[4] & !0xf));
            }
        }
    }
    None
}

/// Finds the IOC3, translates its BAR0 and maps `len` bytes of it; says why on failure. Inline so that a driver that
/// never calls it links no `HalDisplayString`.
#[inline]
pub unsafe fn map_ioc3(name: &str, len: u32) -> Result<*mut u8, NtStatus> {
    let Some((bus, bar)) = find_ioc3() else {
        say(name, "no IOC3");
        return Err(NO_SUCH_DEVICE);
    };
    let mut space = 0u32;
    let mut pa = 0i64;
    if HalTranslateBusAddress(5, bus, bar as i64, &mut space, &mut pa) == 0 {
        say(name, "cannot translate the IOC3 BAR");
        return Err(UNSUCCESSFUL);
    }
    // address space 1: the HAL's pointer is already mapped
    let p = if space != 0 { pa as u32 as *mut u8 } else { MmMapIoSpace(pa, len, 0).cast::<u8>() };
    if p.is_null() {
        say(name, "cannot map the IOC3");
        return Err(UNSUCCESSFUL);
    }
    say_hex(name, "IOC3 at bus address ", Some(bar));
    Ok(p)
}
