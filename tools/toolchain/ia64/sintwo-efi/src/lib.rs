//! Readies SGI's EFI for a Windows loader: masks the timer, whose handler hangs in the loader's translation,
//! and makes the SAL call that unhides the ACPI namespace. Run it before the loader.
#![no_std]

use core::ffi::c_void;
use core::fmt::{self, Write};

unsafe extern "C" {
    fn mask_timer();
    fn sal_call(entry: u64, gp: u64, index: u64, a1: u64, a2: u64, a3: u64, out: *mut u64);
}

#[repr(C)]
pub struct TextOutput {
    reset: unsafe extern "C" fn(*mut TextOutput, bool) -> usize,
    output_string: unsafe extern "C" fn(*mut TextOutput, *const u16) -> usize,
}

/// The EFI 1.10 system table, as far as the console.
#[repr(C)]
pub struct SystemTable {
    header: [u64; 3],
    firmware_vendor: *const u16,
    firmware_revision: u32,
    console_in_handle: *mut c_void,
    con_in: *mut c_void,
    console_out_handle: *mut c_void,
    con_out: *mut TextOutput,
    std_err_handle: *mut c_void,
    std_err: *mut c_void,
    runtime: *mut c_void,
    boot: *mut c_void,
    entries: usize,
    config: *const ConfigEntry,
}

#[repr(C)]
struct ConfigEntry {
    guid: [u8; 16],
    table: u64,
}

const SAL_GUID: [u8; 16] = [0x32, 0x2d, 0x9d, 0xeb, 0x88, 0x2d, 0xd3, 0x11, 0x9a, 0x16, 0x00, 0x90, 0x27, 0x3f, 0xc1, 0x4d];
const SET_OS_FEATURE_SET: u64 = 0x0200_0066;

fn rd8(a: u64) -> u8 {
    unsafe { core::ptr::read_volatile(a as *const u8) }
}

fn rd64(a: u64) -> u64 {
    (0..8).fold(0, |v, i| v | (rd8(a + i) as u64) << (8 * i))
}

/// SAL hides the DSDT and SSDTs until the OS makes this call with feature 2; None means no SAL table.
fn announce_os(st: &SystemTable) -> Option<i64> {
    for i in 0..st.entries {
        let e = unsafe { &*st.config.add(i) };
        if e.guid != SAL_GUID {
            continue;
        }
        let (a, mut o) = (e.table, 0x60u64);
        for _ in 0..(rd8(a + 10) as u64 | (rd8(a + 11) as u64) << 8) {
            let t = rd8(a + o);
            if t == 0 {
                let mut r = [0u64; 4];
                unsafe { sal_call(rd64(a + o + 16), rd64(a + o + 24), SET_OS_FEATURE_SET, 2, 0, 0, r.as_mut_ptr()) };
                return Some(r[0] as i64);
            }
            o += match t {
                1 | 3 => 32,
                2 | 4 | 5 => 16,
                _ => return None,
            };
        }
    }
    None
}

struct Con(*mut TextOutput);

impl Write for Con {
    fn write_str(&mut self, s: &str) -> fmt::Result {
        for c in s.chars() {
            let buf = if c == '\n' { [b'\r' as u16, b'\n' as u16, 0] } else { [if c.is_ascii() { c as u16 } else { b'?' as u16 }, 0, 0] };
            unsafe { ((*self.0).output_string)(self.0, buf.as_ptr()) };
        }
        Ok(())
    }
}

#[unsafe(no_mangle)]
pub extern "C" fn _entry(_image: *mut c_void, st: *const SystemTable) -> usize {
    let mut out = Con(unsafe { (*st).con_out });
    unsafe { mask_timer() };
    let _ = writeln!(out, "sintwo: interval timer interrupt masked, so SGI's handler never runs in the loader's translation");
    match announce_os(unsafe { &*st }) {
        Some(s) => {
            let _ = writeln!(out, "sintwo: SAL_SET_OS_FEATURE_SET feature 2: status {}", s);
        }
        None => {
            let _ = writeln!(out, "sintwo: no SAL entry point, ACPI namespace stays hidden");
        }
    }
    0
}

#[panic_handler]
fn panic(_: &core::panic::PanicInfo) -> ! {
    loop {}
}
