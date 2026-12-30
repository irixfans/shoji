//! The little-endian Indy image does not fit the flash with its code in place: `recomp-link` puts the translated
//! routines in RAM, packs them into the flash and names the block here. All zero in an image with nothing packed.

use core::ptr::{addr_of, read_volatile, write_volatile};

// shared with the O2's post1; only its byte accesses are reached
#[allow(dead_code)]
#[path = "../../../ip32/prom/post1/src/lz4.rs"]
mod lz4;

struct Memory;

impl lz4::Bus for Memory {
    fn r8(&mut self, a: u32) -> u8 {
        unsafe { read_volatile(a as *const u8) }
    }
    fn w8(&mut self, a: u32, v: u8) {
        unsafe { write_volatile(a as *mut u8, v) }
    }
    fn r32(&mut self, a: u32) -> u32 {
        unsafe { read_volatile(a as *const u32) }
    }
    fn w32(&mut self, a: u32, v: u32) {
        unsafe { write_volatile(a as *mut u32, v) }
    }
}

/// The LZ4 block's flash address and length, then the code's RAM address and length.
#[no_mangle]
#[used]
#[link_section = ".rodata.recomp_packed"]
static recomp_packed: [u32; 4] = [0; 4];

/// Unpacks the block through the uncached alias, so no cache holds any of it.
///
/// # Safety
/// Memory is up, and nothing at the block's RAM address is in use.
pub unsafe fn unpack() {
    let [block, packed, to, len] = read_volatile(addr_of!(recomp_packed));
    let to = to | 0x2000_0000;
    if len != 0 && !lz4::block(&mut Memory, block, block + packed, to, len) {
        // the exception report names this place
        crate::trap::<0x1f>();
    }
}
