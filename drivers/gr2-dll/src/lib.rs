//! gr2.dll: the display driver of the Express (GR2) graphics. `gdi-core` is the platform (a cached mirror of the screen
//! and the `Drv*` entry points), `gr2::gdi` the head; this file asks the miniport (`gr2.sys`) for the board window and the
//! byte-lane rule and gives the head a way to reach the board.
#![no_std]
#![no_builtins]

use core::ffi::c_void;
use core::ptr::null_mut;

use cmd_core::Stall;
use gdi_core::glesc::{self, PixelFormat};
use gdi_core::nt::{d, Driver};
use gr2::gdi::Chip;
use gr2::Window;
use mmio::{Io, Lane};
use nt_mem as _;

/// The request that returns [`RegsReply`]; the miniport answers it once it exists.
pub const IOCTL_REGS: u32 = 0x0023_2000;

/// What `IOCTL_REGS` returns: the window's kernel address, and the lane rule the miniport's probe found
/// (0 through, 1 xor 4, 2 reversed).
#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct RegsReply {
    pub base: u32,
    pub lane: u32,
}

impl RegsReply {
    pub fn lane(&self) -> Option<Lane> {
        match self.lane {
            0 => Some(Lane::Through),
            1 => Some(Lane::Xor4),
            2 => Some(Lane::Reversed),
            _ => None,
        }
    }
}

/// The board through the mapping the miniport made, uncached: the chip's "physical" addresses are kernel addresses here.
pub struct Mapped;

impl Io for Mapped {
    fn io_read(&mut self, pa: u64, bytes: u8) -> u64 {
        let p = pa as usize as *mut u8;
        unsafe {
            match bytes {
                1 => p.read_volatile() as u64,
                2 => p.cast::<u16>().read_volatile() as u64,
                4 => p.cast::<u32>().read_volatile() as u64,
                _ => p.cast::<u32>().read_volatile() as u64 | (p.add(4).cast::<u32>().read_volatile() as u64) << 32,
            }
        }
    }
    fn io_write(&mut self, pa: u64, bytes: u8, v: u64) {
        let p = pa as usize as *mut u8;
        unsafe {
            match bytes {
                1 => p.write_volatile(v as u8),
                2 => p.cast::<u16>().write_volatile(v as u16),
                4 => p.cast::<u32>().write_volatile(v as u32),
                _ => {
                    p.cast::<u32>().write_volatile(v as u32);
                    p.add(4).cast::<u32>().write_volatile((v >> 32) as u32);
                }
            }
        }
    }
    fn sync(&mut self) {
        core::sync::atomic::fence(core::sync::atomic::Ordering::SeqCst);
    }
}

impl Stall for Mapped {
    /// The DLL has no clock; every wait on the FIFO is bounded by its poll count.
    fn stall_us(&mut self, _us: u32) {}
}

pub struct Gr2Driver;

impl Driver for Gr2Driver {
    type Chip = Chip<Mapped>;
    const NAME: &'static str = "gr2";
    const GL: bool = true;

    /// The CPU path's one format: the board's own are not built.
    fn pixel_formats() -> &'static [PixelFormat] {
        glesc::CPU_ONLY
    }

    unsafe fn open(hdriver: d::HANDLE) -> Option<Self::Chip> {
        let mut r = RegsReply::default();
        let mut ret = 0u32;
        let ok = d::EngDeviceIoControl(hdriver, IOCTL_REGS, null_mut(), 0, &mut r as *mut _ as *mut c_void, 8, &mut ret) == 0;
        if !ok || r.base == 0 {
            return None;
        }
        Chip::open(Mapped, Window { base: r.base as u64, lane: r.lane()? }).ok()
    }

    /// FIFO words stored, status reads, and 1 once a FIFO wait has run out (the board is then dead to the head).
    fn extra(chip: &Self::Chip, out: &mut [u32]) {
        out[0] = chip.stores() as u32;
        out[1] = chip.fifo.space.reads;
        out[2] = chip.fault().is_some() as u32;
    }
}

gdi_core::gdi_driver!(Gr2Driver);

#[panic_handler]
fn panic(_: &core::panic::PanicInfo) -> ! {
    loop {}
}
