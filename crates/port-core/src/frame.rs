//! The miniport half of Setup's text mode for a board with no host-addressable pixels: the shadow frame the stage reserved, mapped
//! for the client that asks for the video memory, and the timer that has the refresher push its changes to the board. The board's
//! head is the miniport's own (`shadow_refresh::Refresher` draws through its `Chip`); everything here is the NT side.
//!
//! The refresher starts when a client maps the frame, so a display driver that draws itself is never overdrawn by a blank
//! shadow. One lock guards the refresher's state and the board's command FIFO, which the timer's DPC and the mode and
//! pointer requests share.
use core::mem::size_of;

use gdi_core::Chip;
use nt_bindings::kernel as nk;
use nt_bindings::videoport as vp;
use shadow_refresh::{Geometry, Refresher, Shadow};

use crate::nt::{in_buf, out_buf};

/// One refresher tick: scanning reads the shadow uncached, so a tick looks at a few bands and draws fewer.
pub const TICK_MS: i32 = 33;
pub const SCAN_BANDS: u32 = 4;
pub const PUSH_BANDS: u32 = 2;

/// The video port gives a miniport's requests at or below this; the kernel's timer, pool and raise-to-DPC calls need no more.
const DISPATCH_LEVEL: u8 = 2;
/// What [`Frame::lock`] returns for a lock taken above DISPATCH_LEVEL, which no real previous IRQL equals.
const HIGH: nk::KIRQL = 0xff;

fn above_dispatch() -> bool {
    unsafe { vp::VideoPortGetCurrentIrql() as u8 > DISPATCH_LEVEL }
}

fn phys(lo: u32) -> vp::PHYSICAL_ADDRESS {
    let mut p: vp::PHYSICAL_ADDRESS = unsafe { core::mem::zeroed() };
    p.QuadPart = lo as i64;
    p
}

#[repr(C)]
pub struct Frame {
    lock: nk::KSPIN_LOCK,
    timer: nk::KTIMER,
    dpc: nk::KDPC,
    refresher: Refresher,
    shadow: Shadow,
    /// The refresher's uncached mapping of the shadow, null until [`Frame::attach`] found one.
    mapped: *mut u32,
    /// The pool copy of what was last pushed, allocated when a client first maps the frame.
    copy: *mut u32,
    geo: Geometry,
    /// The refresher is armed: a client has mapped the frame.
    running: bool,
}

impl Frame {
    /// A frame with no shadow; the kernel objects are still to be initialised by [`Frame::init`] once the extension has its address.
    pub fn new() -> Frame {
        let geo = Geometry { width: 0, height: 0, bytes_per_pixel: 4 };
        // SAFETY: the kernel objects are plain data that the Ke*Initialize calls overwrite before any use
        Frame { lock: unsafe { core::mem::zeroed() }, timer: unsafe { core::mem::zeroed() }, dpc: unsafe { core::mem::zeroed() }, refresher: Refresher::new(geo), shadow: Shadow::NONE, mapped: core::ptr::null_mut(), copy: core::ptr::null_mut(), geo, running: false }
    }

    /// Maps the stage's shadow for the refresher. A node with none (or one that is too small for `geo`) leaves the frame absent, and
    /// the frame-buffer request is refused; false when the mapping itself failed.
    ///
    /// # Safety
    /// `e` is the miniport's extension, and `sh` was claimed with `VideoPortVerifyAccessRanges`.
    pub unsafe fn attach(&mut self, e: vp::PVOID, sh: Shadow, geo: Geometry) -> bool {
        if !geo.valid() || !sh.holds(geo) {
            return true;
        }
        let va = vp::VideoPortGetDeviceBase(e, phys(sh.base), sh.size, 0);
        if va.is_null() {
            return false;
        }
        self.shadow = sh;
        self.mapped = va.cast();
        self.geo = geo;
        self.refresher = Refresher::new(geo);
        true
    }

    /// Sets up the lock, timer and DPC. `routine` is called with `ctx` at DISPATCH_LEVEL on each tick.
    ///
    /// # Safety
    /// Once, from `HwInitialize`, with `self` at its final address.
    pub unsafe fn init(&mut self, routine: unsafe extern "C" fn(*mut nk::KDPC, vp::PVOID, vp::PVOID, vp::PVOID), ctx: vp::PVOID) {
        nk::KeInitializeSpinLock(&mut self.lock);
        nk::KeInitializeTimerEx(&mut self.timer, nk::_TIMER_TYPE_NotificationTimer);
        nk::KeInitializeDpc(&mut self.dpc, Some(routine), ctx);
    }

    /// Whether the stage's frame is mapped, so the frame-buffer request can be answered.
    pub fn present(&self) -> bool {
        !self.mapped.is_null()
    }

    /// Whether the frame can show a mode of `geo`: the one it was attached for, or any other that fits and is servable.
    pub fn serves(&self, geo: Geometry) -> bool {
        self.present() && geo.valid() && self.shadow.holds(geo)
    }

    /// Takes the lock, raising to DISPATCH_LEVEL; the caller hands the result to [`Frame::unlock`]. A request that arrives above
    /// DISPATCH_LEVEL (which the video port's documentation leaves open for a miniport with an interrupt) takes it where it is.
    ///
    /// # Safety
    /// Not from the tick (use [`Frame::tick_lock`]) and not with the lock held.
    pub unsafe fn lock(&mut self) -> nk::KIRQL {
        if above_dispatch() {
            nk::KeAcquireSpinLockAtDpcLevel(&mut self.lock);
            return HIGH;
        }
        nk::KeAcquireSpinLockRaiseToDpc(&mut self.lock)
    }

    /// # Safety
    /// With the lock held, and the value [`Frame::lock`] returned.
    pub unsafe fn unlock(&mut self, old: nk::KIRQL) {
        if old == HIGH {
            nk::KeReleaseSpinLockFromDpcLevel(&mut self.lock);
        } else {
            nk::KeReleaseSpinLock(&mut self.lock, old);
        }
    }

    /// The lock, from the tick's DPC, which already runs at DISPATCH_LEVEL.
    ///
    /// # Safety
    /// At DISPATCH_LEVEL, with the lock free.
    pub unsafe fn tick_lock(&mut self) {
        nk::KeAcquireSpinLockAtDpcLevel(&mut self.lock)
    }

    /// # Safety
    /// After [`Frame::tick_lock`].
    pub unsafe fn tick_unlock(&mut self) {
        nk::KeReleaseSpinLockFromDpcLevel(&mut self.lock)
    }

    /// One tick's drawing, if a client holds the frame, through the head the caller built over the board. Call with the lock held.
    ///
    /// # Safety
    /// As the refresher's `run`; the lock is held.
    pub unsafe fn tick<C: Chip>(&mut self, chip: &mut C) {
        if self.running && !self.copy.is_null() {
            self.refresher.run(chip, self.mapped, self.copy, SCAN_BANDS, PUSH_BANDS);
        }
    }

    /// A mode set: the shadow goes to colour 0 unless the caller keeps it, and the whole screen is drawn again from it. Takes the
    /// lock only for the refresher; zeroing megabytes of uncached memory stays outside it.
    ///
    /// # Safety
    /// Without the lock held.
    pub unsafe fn mode_set(&mut self, geo: Geometry, keep: bool) {
        if !self.serves(geo) {
            return;
        }
        if !keep {
            vp::VideoPortZeroDeviceMemory(self.mapped.cast(), geo.bytes() as u32);
        }
        let old = self.lock();
        self.geo = geo;
        self.refresher.set_geometry(geo);
        self.unlock(old);
    }

    /// Draw everything again (the board lost its screen, e.g. a mode set that left the shadow alone).
    ///
    /// # Safety
    /// Without the lock held.
    pub unsafe fn invalidate(&mut self) {
        let old = self.lock();
        self.refresher.invalidate();
        self.unlock(old);
    }

    /// `IOCTL_VIDEO_MAP_VIDEO_MEMORY` for a mode of `geo`: maps the shadow for the client and starts the refresher. Refused with
    /// `ERROR_INVALID_FUNCTION` when no frame serves the mode, as it was before the board had one.
    ///
    /// # Safety
    /// As [`in_buf`]; `sb` is the request's status block; without the lock held.
    pub unsafe fn map_video_memory(&mut self, e: vp::PVOID, r: &vp::VIDEO_REQUEST_PACKET, sb: &mut vp::STATUS_BLOCK, geo: Geometry) -> vp::VP_STATUS {
        // the pool and the timer below need DISPATCH_LEVEL or lower; refused rather than risked
        if !self.serves(geo) || above_dispatch() {
            return vp::ERROR_INVALID_FUNCTION as i32;
        }
        let (Some(req_mem), Some(out)) = (in_buf::<vp::VIDEO_MEMORY>(r), out_buf::<vp::VIDEO_MEMORY_INFORMATION>(r)) else {
            return vp::ERROR_INSUFFICIENT_BUFFER as i32;
        };
        // the copy is a few megabytes of pool, taken only once a client wants the frame (a desktop never does)
        if self.copy.is_null() {
            let copy = nk::ExAllocatePool(nk::_POOL_TYPE_NonPagedPool, self.shadow.size);
            if copy.is_null() {
                return vp::ERROR_NOT_ENOUGH_MEMORY as i32;
            }
            self.copy = copy.cast();
        }
        let mut len = geo.bytes() as u32;
        let mut in_io = 0u32;
        let mut va = req_mem.RequestedVirtualAddress;
        let st = vp::VideoPortMapMemory(e, phys(self.shadow.base), &mut len, &mut in_io, &mut va);
        if st != vp::NO_ERROR as i32 {
            return st;
        }
        out.VideoRamBase = va;
        out.VideoRamLength = len;
        out.FrameBufferBase = va;
        out.FrameBufferLength = len;
        sb.Information = size_of::<vp::VIDEO_MEMORY_INFORMATION>() as u32;
        let old = self.lock();
        self.geo = geo;
        self.refresher.set_geometry(geo);
        if !self.running {
            let mut due: nk::LARGE_INTEGER = core::mem::zeroed();
            due.QuadPart = -(TICK_MS as i64) * 10_000;
            self.running = true;
            nk::KeSetTimerEx(&mut self.timer, due, TICK_MS, &mut self.dpc);
        }
        self.unlock(old);
        st
    }

    /// `IOCTL_VIDEO_UNMAP_VIDEO_MEMORY`: the client is done with the shadow, and the display driver may draw.
    ///
    /// # Safety
    /// As [`in_buf`]; without the lock held.
    pub unsafe fn unmap_video_memory(&mut self, e: vp::PVOID, r: &vp::VIDEO_REQUEST_PACKET) -> vp::VP_STATUS {
        let Some(m) = in_buf::<vp::VIDEO_MEMORY>(r) else { return vp::ERROR_INSUFFICIENT_BUFFER as i32 };
        self.stop();
        vp::VideoPortUnmapMemory(e, m.RequestedVirtualAddress, core::ptr::null_mut())
    }

    /// Stops the refresher: `IOCTL_VIDEO_RESET_DEVICE` and the unmap. Without the lock held.
    ///
    /// # Safety
    /// Without the lock held.
    pub unsafe fn stop(&mut self) {
        let old = self.lock();
        self.running = false;
        if !above_dispatch() {
            nk::KeCancelTimer(&mut self.timer);
        }
        self.unlock(old);
    }

    /// The HAL's hand-over for a bug check: no lock, no wait. A tick already queued finds the refresher stopped.
    pub fn stop_now(&mut self) {
        self.running = false;
    }
}
