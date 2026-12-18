//! The Win32 side: console I/O, the privileges, the system-environment calls and the restart. No C runtime is linked.
use crate::cmd::{may_restart, parse, Action, Value};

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
    fn GetCommandLineA() -> *const u8;
    fn GetStdHandle(which: u32) -> isize;
    fn WriteFile(h: isize, buf: *const u8, n: u32, done: *mut u32, overlapped: *mut u8) -> i32;
    fn ReadFile(h: isize, buf: *mut u8, n: u32, done: *mut u32, overlapped: *mut u8) -> i32;
    fn ExitWindowsEx(flags: u32, reason: u32) -> i32;
    fn NtQuerySystemEnvironmentValue(name: *const UnicodeString, value: *mut u16, size: u16, ret: *mut u16) -> i32;
    fn NtSetSystemEnvironmentValue(name: *const UnicodeString, value: *const UnicodeString) -> i32;
    fn RtlAdjustPrivilege(privilege: u32, enable: u8, current_thread: u8, was: *mut u8) -> i32;
}

const STD_INPUT: u32 = -10i32 as u32;
const STD_OUTPUT: u32 = -11i32 as u32;
const SE_SHUTDOWN_PRIVILEGE: u32 = 19;
const SE_SYSTEM_ENVIRONMENT_PRIVILEGE: u32 = 22;
const EWX_REBOOT: u32 = 2;
const EWX_FORCE: u32 = 4;

/// ASCII text for the console.
struct Line {
    b: [u8; 120],
    n: usize,
}

impl Line {
    fn new() -> Line {
        Line { b: [0; 120], n: 0 }
    }
    fn text(&mut self, s: &[u8]) -> &mut Line {
        for &c in s {
            if let Some(slot) = self.b.get_mut(self.n) {
                *slot = c;
                self.n += 1;
            }
        }
        self
    }
    fn wide(&mut self, s: &[u16]) -> &mut Line {
        for &c in s {
            self.text(&[if c < 0x80 { c as u8 } else { b'?' }]);
        }
        self
    }
    fn hex(&mut self, v: u32) -> &mut Line {
        for i in (0..8).rev() {
            self.text(&[b"0123456789abcdef"[(v >> (4 * i) & 15) as usize]]);
        }
        self
    }
    fn print(&mut self) {
        self.text(b"\r\n");
        write(self.b.get(..self.n).unwrap_or(&[]));
    }
}

fn write(s: &[u8]) {
    let mut done = 0u32;
    unsafe { WriteFile(GetStdHandle(STD_OUTPUT), s.as_ptr(), s.len() as u32, &mut done, core::ptr::null_mut()) };
}

fn wide(s: &[u8], out: &mut [u16]) -> UnicodeString {
    for (o, &c) in out.iter_mut().zip(s) {
        *o = u16::from(c);
    }
    UnicodeString { length: (s.len() * 2) as u16, max: (out.len() * 2) as u16, buffer: out.as_mut_ptr() }
}

/// The variable's value in `buf` (no NUL), or the failing status.
fn query(name: &[u8], buf: &mut [u16; 64]) -> Result<usize, i32> {
    let mut nbuf = [0u16; 16];
    let name = wide(name, &mut nbuf);
    let mut got = 0u16;
    let st = unsafe { NtQuerySystemEnvironmentValue(&name, buf.as_mut_ptr(), (buf.len() * 2) as u16, &mut got) };
    if st < 0 {
        return Err(st);
    }
    Ok((got as usize / 2).min(buf.len()))
}

fn set(name: &[u8], value: &[u8]) -> i32 {
    let (mut nbuf, mut vbuf) = ([0u16; 16], [0u16; 16]);
    let (name, value) = (wide(name, &mut nbuf), wide(value, &mut vbuf));
    unsafe { NtSetSystemEnvironmentValue(&name, &value) }
}

/// Prints what `os_type` holds and returns its length in `buf`, or None when it cannot be read.
fn report(label: &[u8], buf: &mut [u16; 64]) -> Option<usize> {
    match query(b"os_type", buf) {
        Ok(n) => {
            Line::new().text(b"os_type ").text(label).text(b" ").wide(buf.get(..n).unwrap_or(&[])).print();
            Some(n)
        }
        Err(st) => {
            Line::new().text(b"os_type ").text(label).text(b" not readable, status ").hex(st as u32).print();
            None
        }
    }
}

fn confirmed(value: Value) -> bool {
    Line::new().text(b"Set os_type to ").text(value.name()).text(b" and restart now? [y/N] ").print();
    let (mut c, mut done) = (0u8, 0u32);
    unsafe { ReadFile(GetStdHandle(STD_INPUT), &mut c, 1, &mut done, core::ptr::null_mut()) };
    done == 1 && (c == b'y' || c == b'Y')
}

fn privilege(which: u32) -> i32 {
    let mut was = 0u8;
    unsafe { RtlAdjustPrivilege(which, 1, 0, &mut was) }
}

fn run() -> u32 {
    let line = unsafe {
        let p = GetCommandLineA();
        let mut n = 0;
        while *p.add(n) != 0 {
            n += 1;
        }
        core::slice::from_raw_parts(p, n)
    };
    let action = parse(line);
    if action == Action::Usage {
        write(b"usage: os_type [nt|irix [/y] [/stage]]\r\n  no argument: show os_type\r\n  /y: restart without asking\r\n  /stage: also set OSMODE, the Origin 300 stage's page\r\n       os_type var NAME [VALUE [/y]]\r\n  show or set another firmware variable; /y restarts after a set\r\n");
        return 2;
    }
    let mut buf = [0u16; 64];
    let privileged = privilege(SE_SYSTEM_ENVIRONMENT_PRIVILEGE);
    if privileged < 0 {
        Line::new().text(b"os_type: the firmware-variable privilege was refused, status ").hex(privileged as u32).print();
        return 1;
    }
    if let Action::Var { name, value, restart } = action {
        return var(name, value, restart);
    }
    let Action::Set { value, yes, stage } = action else { return if report(b"is", &mut buf).is_some() { 0 } else { 1 } };
    if !yes && !confirmed(value) {
        write(b"os_type: not changed\r\n");
        return 1;
    }
    report(b"was", &mut buf);
    let st = set(b"os_type", value.name());
    Line::new().text(b"os_type set ").text(value.name()).text(b", status ").hex(st as u32).print();
    let read_back = if st < 0 { None } else { report(b"reads back", &mut buf) };
    if !may_restart(privileged, st, read_back.and_then(|n| buf.get(..n)), value) {
        return 1;
    }
    if stage {
        let st = set(b"OSMODE", value.name());
        Line::new().text(b"OSMODE set ").text(value.name()).text(b", status ").hex(st as u32).print();
        if st < 0 {
            return 1;
        }
    }
    restart(yes)
}

fn restart(force: bool) -> u32 {
    write(b"restarting\r\n");
    privilege(SE_SHUTDOWN_PRIVILEGE);
    if unsafe { ExitWindowsEx(EWX_REBOOT | if force { EWX_FORCE } else { 0 }, 0) } == 0 {
        write(b"os_type: the restart was refused\r\n");
        return 1;
    }
    0
}

/// `var NAME [VALUE] [/y]`: shows a firmware variable, or sets it, reads it back and (with `/y`) restarts.
fn var(name: &[u8], value: Option<&[u8]>, restart_after: bool) -> u32 {
    if let Some(v) = value {
        let st = set(name, v);
        Line::new().text(b"var ").text(name).text(b" set ").text(v).text(b", status ").hex(st as u32).print();
        if st < 0 {
            return 1;
        }
    }
    let mut buf = [0u16; 64];
    let n = match query(name, &mut buf) {
        Ok(n) => n,
        Err(st) => {
            Line::new().text(b"var ").text(name).text(b" not readable, status ").hex(st as u32).print();
            return 1;
        }
    };
    let got = buf.get(..n).unwrap_or(&[]);
    Line::new().text(b"var ").text(name).text(if value.is_some() { b" reads back " } else { b" is " }).wide(got).print();
    if value.is_some_and(|v| !got.iter().copied().eq(v.iter().map(|&c| u16::from(c)))) {
        return 1;
    }
    if restart_after { restart(true) } else { 0 }
}

#[no_mangle]
pub extern "system" fn start() -> ! {
    unsafe { ExitProcess(run()) }
}

#[panic_handler]
fn panic(_: &core::panic::PanicInfo) -> ! {
    unsafe { ExitProcess(3) }
}
