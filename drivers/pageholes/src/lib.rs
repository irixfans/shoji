//! pageholes.exe: leaves NTFS volume D: only gaps of an odd number of 512-byte clusters, moves the pagefile into them and restarts NT,
//! so that a crash dump has writes that start inside a page. Without a size on its command line it only restarts.
#![no_std]
#![no_builtins]

use core::ffi::c_void;
use core::ptr::null_mut;

type Handle = *mut c_void;

extern "C" {
    fn Sleep(ms: u32);
    fn ExitProcess(code: u32) -> !;
    fn GetCommandLineA() -> *const u8;
    fn CreateFileA(name: *const u8, access: u32, share: u32, security: *mut c_void, disposition: u32, flags: u32, template: Handle) -> Handle;
    fn SetFilePointer(h: Handle, distance: u32, high: *mut u32, from: u32) -> u32;
    fn SetEndOfFile(h: Handle) -> i32;
    fn CloseHandle(h: Handle) -> i32;
    fn RegOpenKeyExA(key: u32, name: *const u8, options: u32, access: u32, out: *mut Handle) -> i32;
    fn RegSetValueExA(key: Handle, name: *const u8, reserved: u32, kind: u32, data: *const u8, len: u32) -> i32;
    fn RegCloseKey(key: Handle) -> i32;
    fn RtlAdjustPrivilege(privilege: u32, enable: u8, current_thread: u8, was_enabled: *mut u8) -> i32;
    fn ExitWindowsEx(flags: u32, reason: u32) -> i32;
}

const MIB: u64 = 1 << 20;
/// One gap: 16385 clusters, so a piece of the pagefile in it ends 512 bytes into a page.
const GAP: u64 = 8 * MIB + 512;
/// What each file keeps ahead of its gap.
const HEAD: u64 = 64 << 10;
const FILES: usize = 64;
const GENERIC_WRITE: u32 = 0x4000_0000;
const CREATE_ALWAYS: u32 = 2;
const HKEY_LOCAL_MACHINE: u32 = 0x8000_0002;
const KEY_SET_VALUE: u32 = 2;
const REG_MULTI_SZ: u32 = 7;
const SE_SHUTDOWN_PRIVILEGE: u32 = 19;
/// EWX_REBOOT | EWX_FORCE
const REBOOT: u32 = 6;

/// Moves the end of the file, which allocates or frees its clusters; nothing is written to them.
unsafe fn set_size(h: Handle, size: u64) -> bool {
    let mut high = (size >> 32) as u32;
    SetFilePointer(h, size as u32, &mut high, 0);
    SetEndOfFile(h) != 0
}

unsafe fn create(name: *const u8) -> Handle {
    CreateFileA(name, GENERIC_WRITE, 0, null_mut(), CREATE_ALWAYS, 0, null_mut())
}

/// Leaves gaps for `mib` MiB and 16 more, which NT's own files take from. The gaps are the cut-off ends of files that keep their heads:
/// one file grown and deleted would leave a single gap, since NTFS puts what a file gains right after its end.
unsafe fn make_gaps(mib: u32) {
    let n = (((mib + 16) / 8) as usize).min(FILES);
    let mut files = [null_mut(); FILES];
    for i in 0..n {
        let mut name = *b"D:\\GAP00.DAT\0";
        name[6] += (i / 10) as u8;
        name[7] += (i % 10) as u8;
        files[i] = create(name.as_ptr());
        set_size(files[i], HEAD + GAP);
    }
    let fill = create(c"D:\\FILL.DAT".as_ptr() as *const u8);
    let (mut size, mut step) = (0, 64 * MIB);
    while step >= HEAD {
        if set_size(fill, size + step) {
            size += step;
        } else {
            step /= 2;
        }
    }
    CloseHandle(fill);
    for h in files.iter().take(n) {
        set_size(*h, HEAD);
        CloseHandle(*h);
    }
}

/// Appends `v` in decimal and returns the new length.
fn dec(b: &mut [u8], n: usize, v: u32) -> usize {
    let n = if v >= 10 { dec(b, n, v / 10) } else { n };
    b[n] = b'0' + (v % 10) as u8;
    n + 1
}

/// The next start's pagefile: a new name, since NT keeps an old file where it is.
unsafe fn set_pagefile(mib: u32) {
    let mut v = [0u8; 64];
    let name = b"D:\\page2.sys ";
    v[..name.len()].copy_from_slice(name);
    let n = dec(&mut v, name.len(), mib);
    v[n] = b' ';
    let n = dec(&mut v, n + 1, mib);
    let mut key = null_mut();
    if RegOpenKeyExA(HKEY_LOCAL_MACHINE, c"SYSTEM\\CurrentControlSet\\Control\\Session Manager\\Memory Management".as_ptr() as *const u8, 0, KEY_SET_VALUE, &mut key) == 0 {
        // two zeros end a REG_MULTI_SZ
        RegSetValueExA(key, c"PagingFiles".as_ptr() as *const u8, 0, REG_MULTI_SZ, v.as_ptr(), n as u32 + 2);
        RegCloseKey(key);
    }
}

/// The number that ends the command line, 0 for none.
unsafe fn size() -> u32 {
    let (mut p, mut v) = (GetCommandLineA(), 0);
    while *p != 0 {
        v = if (*p).is_ascii_digit() { v * 10 + (*p - b'0') as u32 } else { 0 };
        p = p.add(1);
    }
    v
}

#[no_mangle]
pub unsafe extern "C" fn start() -> ! {
    // let the logon finish first
    Sleep(10_000);
    let mib = size();
    if mib != 0 {
        make_gaps(mib);
        set_pagefile(mib);
    }
    let mut was = 0u8;
    RtlAdjustPrivilege(SE_SHUTDOWN_PRIVILEGE, 1, 0, &mut was);
    ExitWindowsEx(REBOOT, 0);
    ExitProcess(0)
}

// No C runtime is linked: the compiler's block fills and copies call these.
#[no_mangle]
pub unsafe extern "C" fn memset(dst: *mut u8, c: i32, n: usize) -> *mut u8 {
    for i in 0..n {
        *dst.add(i) = c as u8;
    }
    dst
}

#[no_mangle]
pub unsafe extern "C" fn memcpy(dst: *mut u8, src: *const u8, n: usize) -> *mut u8 {
    for i in 0..n {
        *dst.add(i) = *src.add(i);
    }
    dst
}

#[panic_handler]
fn panic(_: &core::panic::PanicInfo) -> ! {
    loop {}
}
