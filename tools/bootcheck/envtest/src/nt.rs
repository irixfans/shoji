//! The Win32 side: console output, the privilege and the system-environment calls. No C runtime is linked.
use crate::report::{held, read_back, set, Held, NAME, VALUE};

// memset for the zeroed buffers
extern crate nt_mem;

#[repr(C)]
struct UnicodeString {
    length: u16,
    max: u16,
    buffer: *mut u16,
}

extern "system" {
    fn ExitProcess(code: u32) -> !;
    fn GetStdHandle(which: u32) -> isize;
    fn WriteFile(h: isize, buf: *const u8, n: u32, done: *mut u32, overlapped: *mut u8) -> i32;
    fn NtQuerySystemEnvironmentValue(name: *const UnicodeString, value: *mut u16, size: u16, ret: *mut u16) -> i32;
    fn NtSetSystemEnvironmentValue(name: *const UnicodeString, value: *const UnicodeString) -> i32;
    fn RtlAdjustPrivilege(privilege: u32, enable: u8, current_thread: u8, was: *mut u8) -> i32;
}

const STD_OUTPUT: u32 = -11i32 as u32;
const SE_SYSTEM_ENVIRONMENT_PRIVILEGE: u32 = 22;

fn print(mut l: crate::report::Line) {
    let s = l.finish();
    let mut done = 0u32;
    unsafe { WriteFile(GetStdHandle(STD_OUTPUT), s.as_ptr(), s.len() as u32, &mut done, core::ptr::null_mut()) };
}

fn wide(s: &[u8], out: &mut [u16]) -> UnicodeString {
    for (o, &c) in out.iter_mut().zip(s) {
        *o = u16::from(c);
    }
    UnicodeString { length: (s.len() * 2) as u16, max: (out.len() * 2) as u16, buffer: out.as_mut_ptr() }
}

/// The variable's value in `buf` (without a NUL), or the failing status.
fn query<'a>(name: &UnicodeString, buf: &'a mut [u16; 64]) -> Held<'a> {
    let mut got = 0u16;
    let st = unsafe { NtQuerySystemEnvironmentValue(name, buf.as_mut_ptr(), (buf.len() * 2) as u16, &mut got) };
    if st < 0 {
        return Err(st);
    }
    // bytes of value, no NUL: the HAL's string is as long as the value
    Ok(buf.get(..(got as usize / 2).min(buf.len())).unwrap_or(&[]))
}

fn run() -> u32 {
    let mut was = 0u8;
    let privilege = unsafe { RtlAdjustPrivilege(SE_SYSTEM_ENVIRONMENT_PRIVILEGE, 1, 0, &mut was) };
    let (mut nbuf, mut vbuf, mut buf) = ([0u16; 16], [0u16; 16], [0u16; 64]);
    let name = wide(NAME, &mut nbuf);
    let value = wide(VALUE, &mut vbuf);
    let (line, absent) = held(query(&name, &mut buf), privilege);
    print(line);
    if absent {
        print(set(unsafe { NtSetSystemEnvironmentValue(&name, &value) }));
        if let Ok(v) = query(&name, &mut buf) {
            print(read_back(v));
        }
    }
    0
}

#[no_mangle]
pub extern "system" fn start() -> ! {
    unsafe { ExitProcess(run()) }
}

#[panic_handler]
fn panic(_: &core::panic::PanicInfo) -> ! {
    unsafe { ExitProcess(3) }
}
