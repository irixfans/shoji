//! crime.dll: the display driver of the O2's CRM graphics. `gdi-core` is the platform (a cached mirror of the screen and
//! the `Drv*` entry points), `crime::gdi` the head; this file connects the two: it asks the miniport (`crime.sys`) for the
//! engine window, the tiles, the mode and the byte-order rule.
#![no_std]
#![no_builtins]

use core::ffi::c_void;
use core::mem::size_of;
use core::ptr::null_mut;

use crime::gdi::{Accel, Gdi, MirrorMem, PointerPlace, PointerShape, RegsReply, TileMem, IOCTL_FLUSH, IOCTL_POINTER_PLACE, IOCTL_POINTER_SHAPE, IOCTL_REGS, RE_BASE};
#[cfg(feature = "test-hooks")]
use crime::gdi::IOCTL_PROBE;
use crime::nt_io::{Pool, Window};
use crime::rule::Rule;
use gdi_core::glesc::{self, PixelFormat};
use gdi_core::nt::{d, Driver};
use nt_mem as _;

pub struct CrimeDriver;

/// The tile pool, and the miniport's write-back of the mirror from the CPU's cache.
pub struct Mem {
    pool: Pool,
    hdriver: d::HANDLE,
}

impl TileMem for Mem {
    fn store(&mut self, off: usize, bytes: usize, v: u64) {
        self.pool.store(off, bytes, v)
    }

    fn load(&mut self, off: usize, bytes: usize) -> u64 {
        self.pool.load(off, bytes)
    }

    fn writeback(&mut self, off: usize, len: usize) {
        let mut range = [off as u32, len as u32];
        let mut ret = 0u32;
        unsafe { d::EngDeviceIoControl(self.hdriver, IOCTL_FLUSH, range.as_mut_ptr().cast(), 8, null_mut(), 0, &mut ret) };
    }

    fn pointer_shape(&mut self, glyph: &[u32; gbe::cursor::GLYPH_WORDS], pos: Option<u32>) -> bool {
        let mut req = PointerShape { place: PointerPlace::new(pos), glyph: *glyph };
        let mut ret = 0u32;
        unsafe { d::EngDeviceIoControl(self.hdriver, IOCTL_POINTER_SHAPE, (&mut req as *mut PointerShape).cast(), size_of::<PointerShape>() as u32, null_mut(), 0, &mut ret) == 0 }
    }

    fn pointer_place(&mut self, pos: Option<u32>) {
        let mut req = PointerPlace::new(pos);
        let mut ret = 0u32;
        unsafe { d::EngDeviceIoControl(self.hdriver, IOCTL_POINTER_PLACE, (&mut req as *mut PointerPlace).cast(), size_of::<PointerPlace>() as u32, null_mut(), 0, &mut ret) };
    }

    #[cfg(feature = "test-hooks")]
    fn probe(&self) -> [u32; 5] {
        let (mut p, mut ret) = ([0u32; 5], 0u32);
        unsafe { d::EngDeviceIoControl(self.hdriver, IOCTL_PROBE, null_mut(), 0, p.as_mut_ptr().cast(), size_of::<[u32; 5]>() as u32, &mut ret) };
        p
    }
}

const ACCEL: Accel = if cfg!(feature = "punt") { Accel::NONE } else { Accel::ALL };

impl Driver for CrimeDriver {
    type Chip = Gdi<Window, Mem>;
    const NAME: &'static str = "crime";
    const GL: bool = true;

    /// The CPU path's one format, as before the list existed.
    fn pixel_formats() -> &'static [PixelFormat] {
        glesc::CPU_ONLY
    }

    unsafe fn open(hdriver: d::HANDLE) -> Option<Self::Chip> {
        let mut r = RegsReply::default();
        let mut ret = 0u32;
        let ok = d::EngDeviceIoControl(hdriver, IOCTL_REGS, null_mut(), 0, &mut r as *mut _ as *mut c_void, size_of::<RegsReply>() as u32, &mut ret) == 0;
        if !ok || r.engine == 0 || r.tiles == 0 || r.mode as usize >= gbe::mode::MODE_COUNT {
            return None;
        }
        let window = Window { va: r.engine as *mut u8, pa_base: RE_BASE };
        let mem = Mem { pool: Pool(r.tiles as *mut u8), hdriver };
        let chip = Gdi::new(window, mem, r.rule(), gbe::mode::mode(r.mode as usize), ACCEL).with_depth(r.depth_first).with_textures(r.tiles_phys, r.tex_first, r.tex_count);
        Some(if r.mirror == 0 { chip } else { chip.with_mirror(MirrorMem { va: r.mirror as *mut u8, phys: r.mirror_phys }) })
    }

    fn extra(chip: &Self::Chip, out: &mut [u32]) {
        out[0] = (chip.rule() == Rule::PassThrough) as u32;
        out[1..6].copy_from_slice(&chip.probe());
    }
}

gdi_core::gdi_driver!(CrimeDriver);

#[panic_handler]
fn panic(_: &core::panic::PanicInfo) -> ! {
    loop {}
}
