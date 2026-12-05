//! kona.dll: the display driver of the InfiniteReality (KONA) pipe. `gdi-core` is the platform (a cached mirror of the
//! screen and the `Drv*` entry points), `kona::gdi` the head; this file asks the miniport (`kona.sys`) for the pipe window
//! and what its attach found, and reaches the pipe through the KX window.
#![no_std]
#![no_builtins]

use core::ffi::c_void;
use core::ptr::null_mut;

use gdi_core::glesc::{self, PixelFormat};
use gdi_core::nt::{d, Driver};
use kona::gdi::{Chip, RegsReply, IOCTL_REGS};
use kona::kx::Kx;
use kona::tokens::Mode;
use nt_mem as _;

/// The DLL has no clock; every wait on the FIFO is bounded by its poll count.
fn no_stall(_us: u32) {}

/// The chip with every hook turned down: each call is written from the mirror, as the accelerated build's screen must be.
#[cfg(feature = "punt")]
pub struct Punt(Chip<Kx>);

#[cfg(feature = "punt")]
impl gdi_core::Chip for Punt {
    fn push(&mut self, m: &gdi_core::Mirror, r: gdi_core::Rect) {
        gdi_core::Chip::push(&mut self.0, m, r)
    }
    fn fence(&mut self) {
        gdi_core::Chip::fence(&mut self.0)
    }
    fn bus(&self) -> (u32, u32) {
        gdi_core::Chip::bus(&self.0)
    }
    fn bus_reset(&mut self) {
        gdi_core::Chip::bus_reset(&mut self.0)
    }
}

#[cfg(feature = "punt")]
type Board = Punt;
#[cfg(not(feature = "punt"))]
type Board = Chip<Kx>;

pub struct KonaDriver;

impl Driver for KonaDriver {
    type Chip = Board;
    const NAME: &'static str = "kona";

    /// The CPU path's one format: the pipe's own are not built.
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
        let chip = Chip::new(Kx { stall: no_stall }, &r.pipe()?, Mode::Rgb24, 1280, 1024);
        #[cfg(feature = "punt")]
        return Some(Punt(chip));
        #[cfg(not(feature = "punt"))]
        Some(chip)
    }

    /// Pipe stores and reads since the last reset of the count.
    fn extra(chip: &Self::Chip, out: &mut [u32]) {
        let (w, r) = gdi_core::Chip::bus(chip);
        out[0] = w;
        out[1] = r;
    }
}

gdi_core::gdi_driver!(KonaDriver);

#[panic_handler]
fn panic(_: &core::panic::PanicInfo) -> ! {
    loop {}
}
