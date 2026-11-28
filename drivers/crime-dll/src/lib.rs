//! crime.dll: the display driver of the O2's CRM graphics. `gdi-core` is the platform (a cached mirror of the screen and
//! the `Drv*` entry points), `crime::gdi` the head; this file connects the two: it asks the miniport (`crime.sys`) for the
//! engine window, the tiles, the mode and the byte-order rule.
#![no_std]
#![no_builtins]

use core::ffi::c_void;
use core::ptr::null_mut;

use crime::gdi::{Accel, Gdi, RegsReply, IOCTL_REGS, RE_BASE};
use crime::nt_io::{Pool, Window};
use crime::rule::Rule;
use gdi_core::nt::{d, Driver};
use nt_mem as _;

pub struct CrimeDriver;

const ACCEL: Accel = if cfg!(feature = "punt") { Accel::NONE } else { Accel::ALL };

impl Driver for CrimeDriver {
    type Chip = Gdi<Window, Pool>;
    const NAME: &'static str = "crime";

    unsafe fn open(hdriver: d::HANDLE) -> Option<Self::Chip> {
        let mut r = RegsReply::default();
        let mut ret = 0u32;
        let ok = d::EngDeviceIoControl(hdriver, IOCTL_REGS, null_mut(), 0, &mut r as *mut _ as *mut c_void, 16, &mut ret) == 0;
        if !ok || r.engine == 0 || r.tiles == 0 || r.mode as usize >= gbe::mode::MODE_COUNT {
            return None;
        }
        let window = Window { va: r.engine as *mut u8, pa_base: RE_BASE };
        Some(Gdi::new(window, Pool(r.tiles as *mut u8), r.rule(), gbe::mode::mode(r.mode as usize), ACCEL))
    }

    fn extra(chip: &Self::Chip, out: &mut [u32]) {
        out[0] = (chip.rule() == Rule::PassThrough) as u32;
    }
}

gdi_core::gdi_driver!(CrimeDriver);

#[panic_handler]
fn panic(_: &core::panic::PanicInfo) -> ! {
    loop {}
}
