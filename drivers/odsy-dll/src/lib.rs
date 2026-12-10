//! odsy.dll: the display driver of the VPro (Odyssey) board. `gdi-core` is the platform (a cached mirror of the screen and the
//! `Drv*` entry points), `odsy::gdi` the head; this file connects the two: it asks the miniport (`odsy.sys`) for the register
//! window and the byte-lane rule.
#![no_std]
#![no_builtins]

use core::ffi::c_void;
use core::mem::size_of;
use core::ptr::null_mut;

use cmd_core::Stall;
use gdi_core::glesc::{self, PixelFormat};
use gdi_core::nt::{d, Driver};
#[cfg(feature = "punt")]
use gdi_core::Chip as _;
use mmio::Io;
use nt_mem as _;
use odsy::fifo::Fifo;
use odsy::gdi::{lane_from_code, RegsReply, IOCTL_REGS};
use odsy::mapped::Mapped;
use odsy::{Gdi, Window};

/// The board's registers through the miniport's mapping. Waits poll the status register, which takes time enough, so a stall does nothing.
pub struct Bus(Mapped);

impl Io for Bus {
    fn io_read(&mut self, pa: u64, bytes: u8) -> u64 {
        self.0.io_read(pa, bytes)
    }
    fn io_write(&mut self, pa: u64, bytes: u8, v: u64) {
        self.0.io_write(pa, bytes, v)
    }
    fn sync(&mut self) {
        self.0.sync()
    }
}

impl Stall for Bus {
    fn stall_us(&mut self, _us: u32) {}
}

/// The chip with every hook turned down: each call is written from the mirror, as the accelerated build's screen must be.
#[cfg(feature = "punt")]
pub struct Punt(Gdi<Bus>);

#[cfg(feature = "punt")]
impl gdi_core::Chip for Punt {
    fn push(&mut self, m: &gdi_core::Mirror, r: gdi_core::Rect) {
        self.0.push(m, r)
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
type Board = Gdi<Bus>;

pub struct OdsyDriver;

impl Driver for OdsyDriver {
    type Chip = Board;
    const NAME: &'static str = "odsy";
    const CUT_ESCAPE: bool = cfg!(feature = "cut-check");
    const GL: bool = true;

    /// The CPU path's one format; the board's own (single-buffered, no depth, 10/10/10/2) are not built.
    fn pixel_formats() -> &'static [PixelFormat] {
        glesc::CPU_ONLY
    }

    unsafe fn open(hdriver: d::HANDLE) -> Option<Self::Chip> {
        let mut r = RegsReply::default();
        let mut ret = 0u32;
        let ok = d::EngDeviceIoControl(hdriver, IOCTL_REGS, null_mut(), 0, &mut r as *mut _ as *mut c_void, size_of::<RegsReply>() as u32, &mut ret) == 0;
        let lane = lane_from_code(r.lane)?;
        if !ok || r.base == 0 {
            return None;
        }
        let win = Window { base: 0, lane };
        let gdi = Gdi::new(Bus(Mapped(r.base as *mut u8)), Fifo::standard(win)).with_window(win);
        #[cfg(feature = "punt")]
        return Some(Punt(gdi));
        #[cfg(not(feature = "punt"))]
        Some(gdi)
    }
}

gdi_core::gdi_driver!(OdsyDriver);

#[panic_handler]
fn panic(_: &core::panic::PanicInfo) -> ! {
    loop {}
}
