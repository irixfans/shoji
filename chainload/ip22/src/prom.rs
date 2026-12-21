//! SGI's PROM as a program it loaded sees it: the 32-bit ARCS firmware vector through the system parameter block.
use core::ptr::read_volatile;

use chainload::arcs::Arcs;

pub const KSEG1: u32 = 0xa000_0000;
const SPB: u32 = 0x8000_1000;

/// The PROM's 32-bit ARCS firmware vector: slot numbers are the ARCS ones.
pub struct Arcs32;

pub fn slot(n: u32) -> usize {
    unsafe { read_volatile((read_volatile((SPB + 0x20) as *const u32) + 4 * n) as *const u32) as usize }
}

impl Arcs32 {
    fn open_mode(&mut self, path: &[u8], mode: u32) -> Result<u32, u32> {
        let f: extern "C" fn(*const u8, u32, *mut u32) -> u32 = unsafe { core::mem::transmute(slot(23)) };
        let mut id = 0;
        match f(path.as_ptr(), mode, &mut id) {
            0 => Ok(id),
            e => Err(e),
        }
    }
}

impl Arcs for Arcs32 {
    fn write(&mut self, file: u32, s: &[u8]) {
        let f: extern "C" fn(u32, *const u8, u32, *mut u32) -> u32 = unsafe { core::mem::transmute(slot(27)) };
        let mut n = 0;
        f(file, s.as_ptr(), s.len() as u32, &mut n);
    }
    fn open(&mut self, path: &[u8]) -> Result<u32, u32> {
        self.open_mode(path, 0)
    }
    fn open_rw(&mut self, path: &[u8]) -> Result<u32, u32> {
        self.open_mode(path, 2)
    }
    fn read(&mut self, file: u32, dst: *mut u8, n: u32) -> Result<u32, u32> {
        let f: extern "C" fn(u32, *mut u8, u32, *mut u32) -> u32 = unsafe { core::mem::transmute(slot(25)) };
        let mut got = 0;
        match f(file, dst, n, &mut got) {
            0 => Ok(got),
            e => Err(e),
        }
    }
    fn close(&mut self, file: u32) {
        let f: extern "C" fn(u32) -> u32 = unsafe { core::mem::transmute(slot(24)) };
        f(file);
    }
    fn getenv(&mut self, name: &[u8]) -> Option<&'static [u8]> {
        let f: extern "C" fn(*const u8) -> *const u8 = unsafe { core::mem::transmute(slot(30)) };
        let v = f(name.as_ptr());
        if v.is_null() {
            return None;
        }
        let mut n = 0;
        while unsafe { *v.add(n) } != 0 {
            n += 1;
        }
        Some(unsafe { core::slice::from_raw_parts(v, n + 1) })
    }
}

#[panic_handler]
fn panic(_: &core::panic::PanicInfo) -> ! {
    loop {}
}
