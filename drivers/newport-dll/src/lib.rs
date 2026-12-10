//! newport.dll: the display driver of the Indy's Newport graphics. `gdi-core` is the platform (a cached mirror of the
//! screen and the `Drv*` entry points), `newport::gdi` the head; this file connects the two: it asks the miniport
//! (`newport.sys`) for the REX3 window and the lane rule, and counts every register access.
#![no_std]
#![no_builtins]

use core::ffi::c_void;
use core::mem::size_of;
use core::ptr::null_mut;

use gdi_core::glesc::{self, PixelFormat};
use gdi_core::nt::{d, Driver};
use gdi_core::Counted;
use mmio::Block;
use newport::gdi::{Accel, Gdi, RegsReply, IOCTL_REGS};
use newport::Depth;
use newport::rex3::Lanes;
use nt_mem as _;

/// REX3's registers through the mapping the miniport made: uncached, so plain volatile word accesses stay in order.
pub struct Window(*mut u8);

impl Block for Window {
    fn read8(&mut self, off: u32) -> u8 {
        unsafe { self.0.add(off as usize).read_volatile() }
    }
    fn write8(&mut self, off: u32, v: u8) {
        unsafe { self.0.add(off as usize).write_volatile(v) }
    }
    fn read32(&mut self, off: u32) -> u32 {
        unsafe { self.0.add(off as usize).cast::<u32>().read_volatile() }
    }
    fn write32(&mut self, off: u32, v: u32) {
        unsafe { self.0.add(off as usize).cast::<u32>().write_volatile(v) }
    }
    fn sync(&mut self) {
        core::sync::atomic::fence(core::sync::atomic::Ordering::SeqCst);
    }
    /// The drawing paths never wait on the clock: they poll REX3's status.
    fn stall_us(&mut self, _us: u32) {}
}

pub struct NewportDriver;

const ACCEL: Accel = if cfg!(feature = "punt") { Accel::NONE } else { Accel::ALL };

impl Driver for NewportDriver {
    type Chip = Gdi<Counted<Window>>;
    const NAME: &'static str = "newport";
    const GL: bool = true;

    /// The CPU path's one format, as before the list existed.
    fn pixel_formats() -> &'static [PixelFormat] {
        glesc::CPU_ONLY
    }

    unsafe fn open(hdriver: d::HANDLE) -> Option<Self::Chip> {
        let mut r = RegsReply::default();
        let mut ret = 0u32;
        let ok = d::EngDeviceIoControl(hdriver, IOCTL_REGS, null_mut(), 0, &mut r as *mut _ as *mut c_void, size_of::<RegsReply>() as u32, &mut ret) == 0;
        if !ok || r.base == 0 {
            return None;
        }
        let lanes = if r.lanes == 1 { Lanes::Numeric } else { Lanes::Fixed };
        // a depth this DLL does not know is refused rather than drawn in the wrong format
        let depth = Depth::from_bits(r.bits)?;
        let mut chip = Gdi::new(Counted::new(Window(r.base as *mut u8)), lanes, ACCEL).with_depth(depth);
        chip.read_board_revision();
        Some(chip)
    }

    /// The lane rule, pointer images taken, pointer moves, images turned down, the board revision (0xff: not read) and the
    /// planes the revision register gives (0: not told), which stand in for a start-up note: the DLL has no console of its own to write one to.
    fn extra(chip: &Self::Chip, out: &mut [u32]) {
        out[0] = (chip.lanes() == Lanes::Numeric) as u32;
        out[1] = chip.shapes;
        out[2] = chip.moves;
        out[3] = chip.declined;
        out[4] = chip.board_revision().map_or(0xff, u32::from);
        out[5] = chip.planes().map_or(0, u32::from);
    }
}

gdi_core::gdi_driver!(NewportDriver);

#[panic_handler]
fn panic(_: &core::panic::PanicInfo) -> ! {
    loop {}
}
