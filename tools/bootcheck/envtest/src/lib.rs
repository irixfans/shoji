//! The restart checks' native program, run by the session manager in place of `autochk.exe`: reads the
//! boot variable `NTENVTEST`, sets it when absent, and prints each step on the HAL's console.
//! With the feature `osmode` (the Origin 300's return check, and the os_type checks) it sets `os_type=irix` (the Origin HALs'
//! NVRAM byte) and `OSMODE=irix` and restarts the machine on the first boot, and on the next boot, which a file in the
//! system root marks, only reports what the variables hold.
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
    #[cfg(feature = "osmode")]
    fn NtCreateFile(
        handle: *mut isize, access: u32, attributes: *const ObjectAttributes, io: *mut IoStatus, size: *const u64, file_attributes: u32,
        share: u32, disposition: u32, options: u32, ea: *const u8, ea_length: u32,
    ) -> i32;
    #[cfg(feature = "osmode")]
    fn NtClose(handle: isize) -> i32;
    #[cfg(feature = "osmode")]
    fn NtShutdownSystem(action: u32) -> i32;
}

#[cfg(feature = "osmode")]
#[repr(C)]
struct ObjectAttributes {
    length: u32,
    root: usize,
    name: *const UnicodeString,
    attributes: u32,
    security: usize,
    quality: usize,
}

#[cfg(feature = "osmode")]
#[repr(C)]
struct IoStatus {
    status: i32,
    information: u32,
}

const SE_SYSTEM_ENVIRONMENT_PRIVILEGE: u32 = 22;
#[cfg(not(feature = "osmode"))]
const NAME: &[u8] = b"NTENVTEST";
#[cfg(not(feature = "osmode"))]
const VALUE: &[u8] = b"shoji-1";
#[cfg(feature = "osmode")]
const NAME: &[u8] = b"OSMODE";
#[cfg(feature = "osmode")]
const VALUE: &[u8] = b"irix";
#[cfg(feature = "osmode")]
const OS_TYPE: &[u8] = b"os_type";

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

/// Creates the file that marks the first boot: success the first time, `STATUS_OBJECT_NAME_COLLISION` after.
#[cfg(feature = "osmode")]
fn mark() -> i32 {
    let mut buf = [0u16; 32];
    let name = wide(b"\\SystemRoot\\osmode.done", &mut buf);
    let oa = ObjectAttributes { length: core::mem::size_of::<ObjectAttributes>() as u32, root: 0, name: &name, attributes: 0x40, security: 0, quality: 0 };
    let (mut h, mut io) = (0isize, IoStatus { status: 0, information: 0 });
    // GENERIC_WRITE | SYNCHRONIZE, FILE_CREATE, FILE_NON_DIRECTORY_FILE | FILE_SYNCHRONOUS_IO_NONALERT
    let st = unsafe { NtCreateFile(&mut h, 0x4010_0000, &oa, &mut io, core::ptr::null(), 0x80, 0, 2, 0x60, core::ptr::null(), 0) };
    if st >= 0 {
        unsafe { NtClose(h) };
    }
    st
}

#[cfg(feature = "osmode")]
#[no_mangle]
pub extern "system" fn NtProcessStartup(_peb: *mut u8) {
    const COLLISION: i32 = 0xc000_0035u32 as i32;
    let mut was = 0u8;
    let adj = unsafe { RtlAdjustPrivilege(SE_SYSTEM_ENVIRONMENT_PRIVILEGE, 1, 0, &mut was) };
    let (mut nbuf, mut vbuf, mut tbuf, mut buf) = ([0u16; 16], [0u16; 16], [0u16; 16], [0u16; 64]);
    let name = wide(NAME, &mut nbuf);
    let value = wide(VALUE, &mut vbuf);
    let os_type = wide(OS_TYPE, &mut tbuf);
    let first = mark();
    // the status is the answer to whether the volume takes the marker file
    Line::new().text(b"OSMODE: marker file status ").hex(first as u32).print();
    let boot = match first {
        COLLISION => &b"second boot"[..],
        st if st >= 0 => &b"first boot"[..],
        _ => {
            Line::new().text(b"OSMODE: no marker file, leaving the machine alone").print();
            unsafe { NtTerminateProcess(-1, 1) };
            return;
        }
    };
    match query(&name, &mut buf) {
        Ok(n) => {
            Line::new().text(b"OSMODE: ").text(boot).text(b", ").text(NAME).text(b"=").wide(buf.get(..n).unwrap_or(&[])).print();
        }
        Err(st) => {
            Line::new().text(b"OSMODE: ").text(boot).text(b", ").text(NAME).text(b" absent (query ").hex(st as u32).text(b", privilege ").hex(adj as u32).text(b")").print();
        }
    }
    // the byte the HAL keeps in the Timekeeper NVRAM: what it holds now, and (on a first boot) irix after the set
    match query(&os_type, &mut buf) {
        Ok(n) => {
            Line::new().text(b"OSMODE: ").text(boot).text(b", ").text(OS_TYPE).text(b"=").wide(buf.get(..n).unwrap_or(&[])).print();
        }
        Err(st) => {
            Line::new().text(b"OSMODE: ").text(boot).text(b", ").text(OS_TYPE).text(b" absent (query ").hex(st as u32).text(b")").print();
        }
    }
    if first >= 0 {
        let st = unsafe { NtSetSystemEnvironmentValue(&os_type, &value) };
        Line::new().text(b"OSMODE: set ").text(OS_TYPE).text(b"=").text(VALUE).text(b" status ").hex(st as u32).print();
        if let Ok(n) = query(&os_type, &mut buf) {
            Line::new().text(b"OSMODE: read back ").text(OS_TYPE).text(b"=").wide(buf.get(..n).unwrap_or(&[])).print();
        }
        let st = unsafe { NtSetSystemEnvironmentValue(&name, &value) };
        Line::new().text(b"OSMODE: set ").text(NAME).text(b"=").text(VALUE).text(b" status ").hex(st as u32).print();
        if let Ok(n) = query(&name, &mut buf) {
            Line::new().text(b"OSMODE: read back ").text(NAME).text(b"=").wide(buf.get(..n).unwrap_or(&[])).print();
        }
        Line::new().text(b"OSMODE: restarting").print();
        const SE_SHUTDOWN_PRIVILEGE: u32 = 19;
        unsafe { RtlAdjustPrivilege(SE_SHUTDOWN_PRIVILEGE, 1, 0, &mut was) };
        // ShutdownReboot
        let st = unsafe { NtShutdownSystem(1) };
        Line::new().text(b"OSMODE: shutdown returned ").hex(st as u32).print();
    }
    unsafe { NtTerminateProcess(-1, 0) };
}

#[cfg(not(feature = "osmode"))]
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
