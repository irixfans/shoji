//! mgras.dll: the display driver of the IMPACT (MGRAS) board. `gdi-core` is the platform (a cached mirror of the screen
//! and the `Drv*` entry points), `mgras::gdi` the head; this file asks the miniport (`mgras.sys`) for the board window
//! and the byte-lane rule and reaches the board through the KX window, or the window the miniport mapped on the Octane.
#![no_std]
#![no_builtins]

use core::ffi::c_void;
use core::ptr::null_mut;

use gdi_core::glesc::{self, PixelFormat};
use gdi_core::nt::{d, Driver};
use mgras::gdi::{Gdi, RegsReply, IOCTL_REGS};
use mgras::kx::Kx;
use mgras::loader::{UcodeState, IOCTL_UCODE_STATE};
use nt_mem as _;

/// The DLL has no clock; every wait on the FIFO is bounded by its poll count.
fn no_stall(_us: u32) {}

/// The chip with every hook turned down: each call is written from the mirror, as the accelerated build's screen must be.
#[cfg(feature = "punt")]
pub struct Punt(Gdi<Kx>);

#[cfg(feature = "punt")]
impl gdi_core::Chip for Punt {
    fn push(&mut self, m: &gdi_core::Mirror, r: gdi_core::Rect) {
        self.0.push(m, r)
    }
    fn fence(&mut self) {
        self.0.fence()
    }
    fn bus(&self) -> (u32, u32) {
        self.0.bus()
    }
    fn bus_reset(&mut self) {
        self.0.bus_reset()
    }
}

#[cfg(feature = "punt")]
type Board = Punt;
#[cfg(not(feature = "punt"))]
type Board = Gdi<Kx>;

/// Pool tag of the miniport's state answer, 1.9 KB that does not belong on a kernel stack: "Mgst".
const STATE_TAG: u32 = 0x7473_674d;

pub struct MgrasDriver;

impl Driver for MgrasDriver {
    type Chip = Board;
    const NAME: &'static str = "mgras";
    const CUT_ESCAPE: bool = cfg!(feature = "cut-check");
    const GL: bool = true;

    /// The CPU path's one format: the board's own are not built (the design's requests I1, I2, I6 and I7).
    fn pixel_formats() -> &'static [PixelFormat] {
        glesc::CPU_ONLY
    }

    unsafe fn open(hdriver: d::HANDLE) -> Option<Self::Chip> {
        let mut r = RegsReply::default();
        let mut ret = 0u32;
        let ok = d::EngDeviceIoControl(hdriver, IOCTL_REGS, null_mut(), 0, &mut r as *mut _ as *mut c_void, core::mem::size_of::<RegsReply>() as u32, &mut ret) == 0;
        if !ok || r.base == 0 {
            return None;
        }
        // a mapped window is addressed by offset, a KX window by the widget's address
        let (kx, base) = if r.mapped != 0 { (Kx::new(no_stall, r.base as *mut u8), 0) } else { (Kx::new(no_stall, null_mut()), r.base as u64) };
        let mut gdi = Gdi::for_host(kx, r.host()?, base, r.lane()?);
        // the miniport loads the user's microcode on this first query; a miniport without the request leaves the state as "nothing runs"
        let st = d::EngAllocMem(d::FL_ZERO_MEMORY, core::mem::size_of::<UcodeState>() as u32, STATE_TAG) as *mut UcodeState;
        if !st.is_null() {
            let mut got = 0u32;
            let asked = d::EngDeviceIoControl(hdriver, IOCTL_UCODE_STATE, null_mut(), 0, st.cast(), core::mem::size_of::<UcodeState>() as u32, &mut got) == 0;
            if asked && got as usize == core::mem::size_of::<UcodeState>() {
                gdi.set_microcode(&*st);
            }
            d::EngFreeMem(st.cast());
        }
        #[cfg(feature = "punt")]
        return Some(Punt(gdi));
        #[cfg(not(feature = "punt"))]
        Some(gdi)
    }

    /// Board stores and reads since the last reset of the count.
    fn extra(chip: &Self::Chip, out: &mut [u32]) {
        let (w, r) = gdi_core::Chip::bus(chip);
        out[0] = w;
        out[1] = r;
    }
}

gdi_core::gdi_driver!(MgrasDriver);

#[panic_handler]
fn panic(_: &core::panic::PanicInfo) -> ! {
    loop {}
}
