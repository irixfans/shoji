//! rad4disp.dll: the display driver of the PsiTech RAD4. `gdi-core` is the platform (a cached mirror of the screen and the
//! `Drv*` entry points), `rad4::gdi` the head: GDI draws on the mirror and the dirty rectangles are stored to the frame
//! buffer by the CPU. The board has no drawing engine, so nothing else is asked of `rad4.sys` than what `framebuf.dll`
//! asks: the current mode and the frame buffer's mapping.
#![no_std]
#![no_builtins]

use core::ffi::c_void;
use core::mem::size_of;
use core::ptr::null_mut;

use gdi_core::nt::{d, Driver};
use gdi_core::{Chip, Mirror, Rect};
use nt_mem as _;
use rad4::gdi::{mode_index, Gdi, Path, Window};

#[cfg(feature = "punt")]
const PATH: Path = Path::Punt;
#[cfg(not(feature = "punt"))]
const PATH: Path = Path::Push;

/// The head and the frame buffer mapping it stores through, which the miniport gets back when the surface goes.
pub struct Board {
    gdi: Gdi<Window>,
    hdriver: d::HANDLE,
    va: *mut c_void,
}

impl Chip for Board {
    fn push(&mut self, m: &Mirror, r: Rect) {
        self.gdi.push(m, r)
    }
    fn fence(&mut self) {
        self.gdi.fence()
    }
    fn bus(&self) -> (u32, u32) {
        self.gdi.bus()
    }
    fn bus_reset(&mut self) {
        self.gdi.bus_reset()
    }
}

/// Gives the frame buffer's mapping back to the miniport.
unsafe fn unmap(hdriver: d::HANDLE, va: *mut c_void) {
    let mut mem = d::VIDEO_MEMORY { RequestedVirtualAddress: va };
    let mut ret = 0u32;
    d::EngDeviceIoControl(hdriver, d::K_IOCTL_VIDEO_UNMAP_VIDEO_MEMORY, &mut mem as *mut _ as *mut c_void, size_of::<d::VIDEO_MEMORY>() as u32, null_mut(), 0, &mut ret);
}

impl Drop for Board {
    fn drop(&mut self) {
        unsafe { unmap(self.hdriver, self.va) }
    }
}

pub struct Rad4Driver;

impl Driver for Rad4Driver {
    type Chip = Board;
    const NAME: &'static str = "rad4disp";

    unsafe fn open(hdriver: d::HANDLE) -> Option<Board> {
        let mut ret = 0u32;
        let mut cur = d::VIDEO_MODE_INFORMATION::default();
        let cb = size_of::<d::VIDEO_MODE_INFORMATION>() as u32;
        if d::EngDeviceIoControl(hdriver, d::K_IOCTL_VIDEO_QUERY_CURRENT_MODE, null_mut(), 0, &mut cur as *mut _ as *mut c_void, cb, &mut ret) != 0 {
            return None;
        }
        let mode = mode_index(cur.ModeIndex, cur.VisScreenWidth, cur.VisScreenHeight, cur.BitsPerPlane)?;

        let mut req = d::VIDEO_MEMORY { RequestedVirtualAddress: null_mut() };
        let mut got = d::VIDEO_MEMORY_INFORMATION::default();
        let n = size_of::<d::VIDEO_MEMORY_INFORMATION>() as u32;
        if d::EngDeviceIoControl(hdriver, d::K_IOCTL_VIDEO_MAP_VIDEO_MEMORY, &mut req as *mut _ as *mut c_void, size_of::<d::VIDEO_MEMORY>() as u32, &mut got as *mut _ as *mut c_void, n, &mut ret) != 0 {
            return None;
        }
        // the window addresses the whole frame buffer, so a shorter mapping is not ours to use
        if got.FrameBufferBase.is_null() || got.VideoRamLength < rad4::FB_LEN {
            unmap(hdriver, got.VideoRamBase);
            return None;
        }
        Some(Board { gdi: Gdi::new(Window::new(got.FrameBufferBase.cast()), mode, PATH), hdriver, va: got.VideoRamBase })
    }

    /// Board stores and loads since the last reset of the count, and the accesses the window refused.
    fn extra(chip: &Board, out: &mut [u32]) {
        let (w, r) = chip.gdi.bus();
        out[0] = w;
        out[1] = r;
        out[2] = chip.gdi.board().refused();
    }
}

gdi_core::gdi_driver!(Rad4Driver);

#[panic_handler]
fn panic(_: &core::panic::PanicInfo) -> ! {
    loop {}
}
