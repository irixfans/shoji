//! The ARC firmware vector: every call NT's loaders can make, as o32 C
//! functions. Pointers arrive as 32-bit guest addresses.
use super::status::*;
use super::{exec, files, memdesc, trace};
use crate::cpu::Global;
use crate::mem::{cstr, rd32, wr32};
use crate::{env, p, time, tree};

fn s(a: u32) -> &'static [u8] {
    unsafe { cstr(a) }
}
fn show(a: u32) -> &'static str {
    core::str::from_utf8(s(a)).unwrap_or("?")
}

/// Programs load at their link address, so the top address is only logged.
pub extern "C" fn load(path: u32, top: u32, entry: u32, low: u32) -> u32 {
    let st = match exec::load(s(path)) {
        Ok(img) => {
            unsafe {
                wr32(entry, img.entry);
                wr32(low, img.low);
            }
            ESUCCESS
        }
        Err(e) => e,
    };
    trace::call(0, format_args!("\"{}\", top {:#x}) = {}", show(path), top, st));
    st
}
pub extern "C" fn invoke(entry: u32, stack: u32, argc: u32, argv: u32, envp: u32) -> u32 {
    trace::call(1, format_args!("entry {:#x}, sp {:#x}, argc {})", entry, stack, argc));
    unsafe { crate::cpu::invoke(entry, stack, argc, argv, envp) }
}
pub extern "C" fn execute(path: u32, argc: u32, argv: u32, envp: u32) -> u32 {
    trace::call(2, format_args!("\"{}\", argc {})", show(path), argc));
    exec::execute(s(path), argc, argv, envp)
}

fn stop(msg: &str) -> ! {
    p!("[arc] {}: halted\n", msg);
    loop {}
}
pub extern "C" fn halt() -> ! {
    stop("Halt")
}
pub extern "C" fn power_down() -> ! {
    stop("PowerDown")
}
pub extern "C" fn restart() -> ! {
    stop("Restart")
}
pub extern "C" fn reboot() -> ! {
    p!("[arc] Reboot\n");
    let reset: extern "C" fn() -> ! = unsafe { core::mem::transmute(0xbfc0_0000u32) };
    reset()
}
pub extern "C" fn enter_interactive_mode() -> ! {
    stop("EnterInteractiveMode")
}

pub extern "C" fn get_peer(c: u32) -> u32 {
    let r = tree::peer(c);
    trace::call(9, format_args!("{:#x}) = {:#x}", c, r));
    r
}
pub extern "C" fn get_child(c: u32) -> u32 {
    let r = tree::child(c);
    trace::call(10, format_args!("{:#x}) = {:#x}", c, r));
    r
}
pub extern "C" fn get_parent(c: u32) -> u32 {
    let r = tree::parent(c);
    trace::call(11, format_args!("{:#x}) = {:#x}", c, r));
    r
}
pub extern "C" fn get_configuration_data(buf: u32, c: u32) -> u32 {
    let r = match tree::config_data(c, buf) {
        Some(n) if n != 0 => ESUCCESS,
        _ => EINVAL,
    };
    trace::call(12, format_args!("{:#x}, {:#x}) = {}", buf, c, r));
    r
}
/// The tree is fixed: AddChild, DeleteComponent and the rest NT never calls refuse.
pub extern "C" fn add_child(_p: u32, _c: u32, _d: u32) -> u32 {
    0
}
pub extern "C" fn delete_component(_c: u32) -> u32 {
    EINVAL
}
pub extern "C" fn get_component(path: u32) -> u32 {
    let (c, used) = tree::resolve(s(path));
    let r = if used == 0 { 0 } else { c };
    trace::call(15, format_args!("\"{}\") = {:#x}", show(path), r));
    r
}
pub extern "C" fn save_configuration() -> u32 {
    ESUCCESS
}
pub extern "C" fn get_system_id() -> u32 {
    0
}
pub extern "C" fn get_memory_descriptor(cur: u32) -> u32 {
    let r = memdesc::next(cur);
    trace::call(18, format_args!("{:#x}) = {:#x}", cur, r));
    r
}

static TIME: Global<[u16; 8]> = Global::new([0; 8]);
pub extern "C" fn get_time() -> u32 {
    let t = TIME.m();
    let secs = time::seconds();
    *t = [2026, 11, 23, (secs / 3600 % 24) as u16, (secs / 60 % 60) as u16, (secs % 60) as u16,
        time::millis() as u16, 0];
    trace::call(20, format_args!(")"));
    t.as_ptr() as u32
}
pub extern "C" fn get_relative_time() -> u32 {
    let r = time::seconds();
    trace::call(21, format_args!(") = {}", r));
    r
}
pub extern "C" fn get_directory_entry(_id: u32, _e: u32, _len: u32, _n: u32) -> u32 {
    EINVAL
}

pub extern "C" fn open(path: u32, mode: u32, id: u32) -> u32 {
    let (r, got) = match files::open(s(path), mode) {
        Ok(i) => {
            unsafe { wr32(id, i) };
            (ESUCCESS, i)
        }
        Err(e) => (e, 0),
    };
    trace::call(23, format_args!("\"{}\", mode {}) = {} id {}", show(path), mode, r, got));
    r
}
pub extern "C" fn close(id: u32) -> u32 {
    trace::call(24, format_args!("{})", id));
    files::close(id)
}
pub extern "C" fn read(id: u32, buf: u32, n: u32, count: u32) -> u32 {
    let b = unsafe { core::slice::from_raw_parts_mut(buf as *mut u8, n as usize) };
    let r = match files::read(id, b) {
        Ok(got) => {
            unsafe { wr32(count, got as u32) };
            ESUCCESS
        }
        Err(e) => e,
    };
    trace::call(25, format_args!("{}, len {}) = {}", id, n, r));
    r
}
pub extern "C" fn get_read_status(id: u32) -> u32 {
    let r = files::read_status(id);
    trace::call(26, format_args!("{}) = {}", id, r));
    r
}
pub extern "C" fn write(id: u32, buf: u32, n: u32, count: u32) -> u32 {
    let b = unsafe { core::slice::from_raw_parts(buf as *const u8, n as usize) };
    trace::call(27, format_args!(")"));
    match files::write(id, b) {
        Ok(got) => {
            unsafe { wr32(count, got as u32) };
            ESUCCESS
        }
        Err(e) => e,
    }
}
pub extern "C" fn seek(id: u32, off: u32, mode: u32) -> u32 {
    // LARGE_INTEGER is {LowPart, HighPart}; native little-endian.
    let (lo, hi) = unsafe { (rd32(off), rd32(off + 4)) };
    let v = (i64::from(hi as i32) << 32) | i64::from(lo);
    let r = files::seek(id, v, mode);
    trace::call(28, format_args!("{}, {}, mode {}) = {}", id, v, mode, r));
    r
}
pub extern "C" fn mount(_p: u32, _op: u32) -> u32 {
    EINVAL
}

pub extern "C" fn get_environment_variable(name: u32) -> u32 {
    let r = env::get(s(name)).unwrap_or(0);
    trace::call(30, format_args!("\"{}\") = {:#x}", show(name), r));
    r
}
pub extern "C" fn set_environment_variable(name: u32, value: u32) -> u32 {
    trace::call(31, format_args!("\"{}\", \"{}\")", show(name), show(value)));
    if env::set(s(name), s(value)) { ESUCCESS } else { ENOMEM }
}

pub extern "C" fn get_file_information(id: u32, out: u32) -> u32 {
    let r = match files::info(id) {
        Ok(i) => {
            let w = |o: u32, v: u64| unsafe {
                wr32(out + o, v as u32);
                wr32(out + o + 4, (v >> 32) as u32);
            };
            w(0, i.start);
            w(8, i.end);
            w(16, i.cur);
            unsafe {
                wr32(out + 24, 25); // DiskPeripheral
                wr32(out + 28, 0); // FileNameLength
                wr32(out + 32, 0); // Attributes, Filename
            }
            ESUCCESS
        }
        Err(e) => e,
    };
    trace::call(32, format_args!("{}) = {}", id, r));
    r
}
pub extern "C" fn set_file_information(_id: u32, _f: u32, _m: u32) -> u32 {
    EROFS
}

pub extern "C" fn flush_all_caches() {
    crate::board::flush_caches();
    trace::call(34, format_args!(")"));
    trace::summary();
}
pub extern "C" fn test_unicode_character(_id: u32, _c: u32) -> u32 {
    EINVAL
}
pub extern "C" fn get_display_status(_id: u32) -> u32 {
    0
}

/// Private-vector slots: nothing in NT reads them.
pub extern "C" fn private_stub() -> u32 {
    0
}

