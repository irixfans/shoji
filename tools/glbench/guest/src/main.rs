//! The benchmark scenes as a bare program. `count.py` loads it into Unicorn, writes the scene number to `MAILBOX[0]`,
//! runs from `_start` to `done` and reads the frame hash and counters back; it counts only between the two marks.
#![no_std]
#![no_main]

extern crate alloc;

use core::alloc::{GlobalAlloc, Layout};
use core::ptr::{addr_of_mut, read_volatile, write_volatile};
use gl_core::Gl;

#[path = "../../../../crates/gl-core/benches/raster/scenes.rs"]
mod scenes;

/// A bump allocator over the memory the runner maps above the program: a scene's allocations total a few megabytes.
struct Bump;
static mut NEXT: usize = 0x8080_0000;

unsafe impl GlobalAlloc for Bump {
    unsafe fn alloc(&self, l: Layout) -> *mut u8 {
        let p = (NEXT + l.align() - 1) & !(l.align() - 1);
        NEXT = p + l.size();
        p as *mut u8
    }
    unsafe fn dealloc(&self, _: *mut u8, _: Layout) {}
}

#[global_allocator]
static A: Bump = Bump;

#[panic_handler]
fn panic(_: &core::panic::PanicInfo) -> ! {
    loop {}
}

/// In: [0] the scene (an index into `SCENES`, or 100 plus a fuzz variant). Out: [1] and [2] the frame hash, [3] fragments, [4] triangles.
#[no_mangle]
pub static mut MAILBOX: [u32; 8] = [0; 8];

#[no_mangle]
#[inline(never)]
pub extern "C" fn mark_begin() {
    core::hint::black_box(1u32);
}

#[no_mangle]
#[inline(never)]
pub extern "C" fn mark_end() {
    core::hint::black_box(2u32);
}

#[no_mangle]
#[inline(never)]
pub extern "C" fn done() -> ! {
    loop {}
}

#[no_mangle]
pub unsafe extern "C" fn _start() -> ! {
    let mb = addr_of_mut!(MAILBOX) as *mut u32;
    let sel = read_volatile(mb) as usize;
    let g: Gl = if sel < 100 {
        let s = &scenes::SCENES[sel];
        let mut g = Gl::new(s.w, s.h, "bench", "bench");
        mark_begin();
        (s.draw)(&mut g);
        mark_end();
        g
    } else {
        mark_begin();
        let g = scenes::fuzz(sel as u32 - 100);
        mark_end();
        g
    };
    let h = scenes::frame_hash(&g);
    let st = g.stats_sum();
    write_volatile(mb.add(1), h as u32);
    write_volatile(mb.add(2), (h >> 32) as u32);
    write_volatile(mb.add(3), st.fragments);
    write_volatile(mb.add(4), st.triangles);
    done()
}
