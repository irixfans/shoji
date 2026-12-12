//! kona.dll: the display driver of the InfiniteReality (KONA) pipe. `gdi-core` is the platform (a cached mirror of the
//! screen and the `Drv*` entry points), `kona::gdi` the head; this file asks the miniport (`kona.sys`) for the pipe window
//! and what its attach found, and reaches the pipe through the KX window. The writer's count of the command it has open
//! lives in the miniport's STOP block, which the miniport reads at a bug check.
#![no_std]
#![no_builtins]

use core::ffi::c_void;
use core::ptr::null_mut;

use gdi_core::glesc::PixelFormat;
use gdi_core::nt::{d, Driver};
use gdi_core::stopblock::{Reply, StopBlock, IOCTL_STOP_BLOCK};
use kona::gdi::{Chip, GlChip, RegsReply, IOCTL_REGS};
use kona::pool::{StartReply, IOCTL_START};
#[cfg(feature = "test-hooks")]
use kona::gdi::IOCTL_SAY;
use kona::kx::Kx;
use kona::tokens::Mode;
use nt_mem as _;

/// The DLL cannot stall; a wait on the FIFO polls, and its long phase runs on [`now_us`].
fn no_stall(_us: u32) {}

/// Microseconds on the engine's performance counter.
fn now_us() -> u64 {
    let (mut count, mut freq) = (0i64, 0i64);
    unsafe {
        d::EngQueryPerformanceCounter(&mut count);
        d::EngQueryPerformanceFrequency(&mut freq);
    }
    let (count, freq) = (count as u64, (freq as u64).max(1));
    count / freq * 1_000_000 + count % freq * 1_000_000 / freq
}

/// One line for the serial console, through the miniport, when the FIFO stays full past the bound. A bench aid: a ship miniport has no
/// `IOCTL_SAY`, and the STOP block still tells the bug check the writer died.
#[cfg(feature = "test-hooks")]
fn say_fifo_dead(miniport: usize) {
    let line = b"kona.dll: error: command FIFO still full after 60 s, drawing stopped\n\0";
    let mut ret = 0u32;
    unsafe {
        d::EngDeviceIoControl(miniport as d::HANDLE, IOCTL_SAY, line.as_ptr() as *mut c_void, line.len() as u32, null_mut(), 0, &mut ret);
    }
}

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
type Board = GlChip<Kx>;

/// Pool tag of the GL sub-escape server, "Kgls".
const PORT_TAG: u32 = 0x736c_674b;

/// The context memory the miniport pinned, or a record that says the firmware did not run.
unsafe fn started(hdriver: d::HANDLE) -> StartReply {
    let mut r = StartReply::default();
    let mut ret = 0u32;
    let ok = d::EngDeviceIoControl(hdriver, IOCTL_START, null_mut(), 0, &mut r as *mut _ as *mut c_void, core::mem::size_of::<StartReply>() as u32, &mut ret) == 0;
    if ok { r } else { StartReply::default() }
}

/// How many polls a switch or swap waits for the pipe: the DLL cannot stall, so a poll is one register read.
const EVENT_POLLS: u32 = 2_000_000;

/// The miniport's STOP block, null when it answers no block of this layout.
unsafe fn stop_block(hdriver: d::HANDLE) -> *mut StopBlock {
    let mut r = Reply::default();
    let mut ret = 0u32;
    if d::EngDeviceIoControl(hdriver, IOCTL_STOP_BLOCK, null_mut(), 0, &mut r as *mut _ as *mut c_void, core::mem::size_of::<Reply>() as u32, &mut ret) != 0 {
        return null_mut();
    }
    StopBlock::at(r).unwrap_or(null_mut())
}

pub struct KonaDriver;

impl Driver for KonaDriver {
    type Chip = Board;
    const NAME: &'static str = "kona";
    /// Without it win32k finds no pixel formats and no `OPENGL_CMD` escape, so no ICD context could ever reach the pipe.
    const GL: bool = true;

    /// The formats `konagl.dll` turns into the pipe's buffer configuration (`kona::visual`).
    fn pixel_formats() -> &'static [PixelFormat] {
        &kona::visual::FORMATS
    }

    unsafe fn open(hdriver: d::HANDLE) -> Option<Self::Chip> {
        let mut r = RegsReply::default();
        let mut ret = 0u32;
        let ok = d::EngDeviceIoControl(hdriver, IOCTL_REGS, null_mut(), 0, &mut r as *mut _ as *mut c_void, core::mem::size_of::<RegsReply>() as u32, &mut ret) == 0;
        if !ok || r.base == 0 {
            return None;
        }
        let pipe = r.pipe()?;
        let start = started(hdriver);
        let mut chip = Chip::new(Kx { stall: no_stall, now_us: Some(now_us) }, &pipe, Mode::Rgb24, 1280, 1024).with_stop(stop_block(hdriver));
        if start.started != 0 {
            chip = chip.with_events(start.events(&pipe, cmd_core::Wait { polls: EVENT_POLLS, stall_us: 0 }));
        }
        #[cfg(feature = "test-hooks")]
        let chip = chip.on_dead(say_fifo_dead, hdriver as usize);
        #[cfg(feature = "punt")]
        return Some(Punt(chip));
        // the GL context server is 8 KB: built in place in pool memory, never on the kernel stack
        #[cfg(not(feature = "punt"))]
        {
            let port = d::EngAllocMem(d::FL_ZERO_MEMORY, core::mem::size_of::<kona::glsub::Port>() as u32, PORT_TAG) as *mut kona::glsub::Port;
            if port.is_null() {
                return None;
            }
            kona::glsub::Port::init_zeroed(port);
            // a pipe whose firmware ran has the desktop's context on it already; one that draws from power-up keeps the one-context path
            if start.started != 0 {
                (*port).start(&start, pipe.lanes.lane);
            }
            Some(GlChip::new(chip, port))
        }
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
