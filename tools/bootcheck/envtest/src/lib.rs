//! The Indy restart check's native program, run by the session manager in place of `autochk.exe`: reads the
//! boot variable `NTENVTEST`, sets it when absent, and prints each step on the HAL's console.
#![no_std]

use core::panic::PanicInfo;

// memset for the zeroed buffers
extern crate nt_mem;

#[repr(C)]
struct UnicodeString {
    length: u16,
    max: u16,
    buffer: *mut u16,
}

extern "system" {
    fn NtDisplayString(s: *const UnicodeString) -> i32;
    fn NtTerminateProcess(process: isize, status: i32) -> i32;
    fn NtQuerySystemEnvironmentValue(name: *const UnicodeString, value: *mut u16, size: u16, ret: *mut u16) -> i32;
    fn NtSetSystemEnvironmentValue(name: *const UnicodeString, value: *const UnicodeString) -> i32;
    fn RtlAdjustPrivilege(privilege: u32, enable: u8, current_thread: u8, was: *mut u8) -> i32;
}

const SE_SYSTEM_ENVIRONMENT_PRIVILEGE: u32 = 22;
const NAME: &[u8] = b"NTENVTEST";
const VALUE: &[u8] = b"shoji-1";

/// ASCII text in a fixed UTF-16 buffer.
struct Line {
    w: [u16; 120],
    n: usize,
}

impl Line {
    fn new() -> Line {
        Line { w: [0; 120], n: 0 }
    }
    fn text(&mut self, s: &[u8]) -> &mut Line {
        for &c in s {
            self.push(u16::from(c));
        }
        self
    }
    fn wide(&mut self, s: &[u16]) -> &mut Line {
        for &c in s {
            self.push(c);
        }
        self
    }
    fn push(&mut self, c: u16) {
        if let Some(slot) = self.w.get_mut(self.n) {
            *slot = c;
            self.n += 1;
        }
    }
    fn hex(&mut self, v: u32) -> &mut Line {
        for i in (0..8).rev() {
            self.push(u16::from(b"0123456789abcdef".get((v >> (4 * i) & 15) as usize).copied().unwrap_or(b'?')));
        }
        self
    }
    fn print(&mut self) {
        self.text(b"\r\n");
        let u = UnicodeString { length: (self.n * 2) as u16, max: (self.w.len() * 2) as u16, buffer: self.w.as_mut_ptr() };
        unsafe { NtDisplayString(&u) };
    }
}

fn wide(s: &[u8], out: &mut [u16]) -> UnicodeString {
    for (o, &c) in out.iter_mut().zip(s) {
        *o = u16::from(c);
    }
    UnicodeString { length: (s.len() * 2) as u16, max: (out.len() * 2) as u16, buffer: out.as_mut_ptr() }
}

/// The variable's value in `buf` (without a NUL), or the failing status.
fn query(name: &UnicodeString, buf: &mut [u16; 64]) -> Result<usize, i32> {
    let mut got = 0u16;
    let st = unsafe { NtQuerySystemEnvironmentValue(name, buf.as_mut_ptr(), (buf.len() * 2) as u16, &mut got) };
    if st < 0 {
        return Err(st);
    }
    // bytes of value, no NUL: the HAL's string is as long as the value
    Ok((got as usize / 2).min(buf.len()))
}

#[no_mangle]
pub extern "system" fn NtProcessStartup(_peb: *mut u8) {
    let mut was = 0u8;
    let adj = unsafe { RtlAdjustPrivilege(SE_SYSTEM_ENVIRONMENT_PRIVILEGE, 1, 0, &mut was) };
    let (mut nbuf, mut vbuf, mut buf) = ([0u16; 16], [0u16; 16], [0u16; 64]);
    let name = wide(NAME, &mut nbuf);
    let value = wide(VALUE, &mut vbuf);
    match query(&name, &mut buf) {
        Ok(n) => {
            Line::new().text(b"ENVTEST: ").text(NAME).text(b"=").wide(buf.get(..n).unwrap_or(&[])).print();
        }
        Err(st) => {
            Line::new().text(b"ENVTEST: ").text(NAME).text(b" absent (query ").hex(st as u32).text(b", privilege ").hex(adj as u32).text(b")").print();
            let st = unsafe { NtSetSystemEnvironmentValue(&name, &value) };
            Line::new().text(b"ENVTEST: set ").text(NAME).text(b"=").text(VALUE).text(b" status ").hex(st as u32).print();
            if let Ok(n) = query(&name, &mut buf) {
                Line::new().text(b"ENVTEST: read back ").text(NAME).text(b"=").wide(buf.get(..n).unwrap_or(&[])).print();
            }
        }
    }
    unsafe { NtTerminateProcess(-1, 0) };
}

#[panic_handler]
fn panic(_: &PanicInfo) -> ! {
    unsafe { NtTerminateProcess(-1, 1) };
    loop {}
}
