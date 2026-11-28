//! VideoPort miniport for Newport graphics on the Indy, run under stock
//! `videoprt.sys` with our `newport.dll` as the display driver. The mode and palette logic is
//! in `newport`; this crate is the NT glue: the entry points the video port
//! calls, the register mapping, and the private request that hands the DLL the register window.
//!
//! Newport has no host-addressable pixels, so the DLL draws through REX3 itself and the
//! miniport only sets the mode and the palette. A client that asks for a linear frame buffer instead (Setup's text mode,
//! the stock `framebuf.dll`) gets a shadow in the memory the firmware reserved, which a timer pushes to the screen.
#![no_std]
#![no_builtins]

use core::ffi::c_void;
use core::mem::{size_of, MaybeUninit};
use core::panic::PanicInfo;
use core::ptr;
use core::slice;

use mmio::Block;
use newport::{Newport, HEIGHT, WIDTH};
use newport::config::{self as newport_cfg, DisplayConfig};
use newport::gdi::{RegsReply, IOCTL_REGS, IOCTL_SAY};
use newport::refresh::{Geometry, Refresher};
use newport::rex3::{self, Lanes};
use nt_bindings::kernel as nk;
use nt_bindings::videoport as vp;

extern "C" {
    fn HalDisplayString(s: *const u8);
}


/// The only mode: 1280x1024, 8 bits per pixel, colour index.
const MODE_INDEX: u32 = 0;
/// The attached monitor's rate is the firmware's timing tables' business.
const REFRESH_HZ: u32 = 60;

const GEO: Geometry = Geometry::INDY;
/// One refresher tick and what it may do: scanning reads the shadow uncached and pushing is one word write per pixel.
const TICK_MS: i32 = 33;
const SCAN_BANDS: u32 = 8;
const PUSH_BANDS: u32 = 2;

/// REX3's registers through the mapping `VideoPortGetDeviceBase` made. The
/// mapping is uncached, so plain volatile word accesses stay in order.
struct Window(*mut u8);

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
    fn stall_us(&mut self, us: u32) {
        unsafe { vp::VideoPortStallExecution(us) }
    }
}

#[repr(C)]
pub struct DevExt {
    /// Guards `nport` and `refresher` against the refresher DPC.
    lock: nk::KSPIN_LOCK,
    timer: nk::KTIMER,
    dpc: nk::KDPC,
    nport: MaybeUninit<Newport<Window>>,
    refresher: MaybeUninit<Refresher>,
    /// The register window's kernel address, for the display driver.
    regs: *mut u8,
    /// The shadow's physical base (0: the firmware left none), the refresher's mapping of it, and the pool copy of what was
    /// last pushed.
    shadow_phys: u32,
    shadow: *mut u32,
    copy: *mut u32,
    /// The refresher is armed: a client has mapped the shadow.
    running: bool,
}

unsafe fn ext<'a>(p: vp::PVOID) -> &'a mut DevExt {
    &mut *(p as *mut DevExt)
}

fn phys(lo: u32) -> vp::PHYSICAL_ADDRESS {
    let mut p: vp::PHYSICAL_ADDRESS = unsafe { core::mem::zeroed() };
    p.QuadPart = lo as i64;
    p
}

struct Found(Option<DisplayConfig>);

/// Called by the video port with the display controller node's configuration
/// data: the registry's full resource descriptor, whose device-specific block
/// is the firmware's ([`newport_cfg`]).
unsafe extern "C" fn query_display(
    _e: vp::PVOID,
    ctx: vp::PVOID,
    ty: vp::VIDEO_DEVICE_DATA_TYPE,
    _id: vp::PVOID,
    _id_len: u32,
    data: vp::PVOID,
    len: u32,
    _component: vp::PVOID,
    _component_len: u32,
) -> vp::VP_STATUS {
    if ty != vp::_VIDEO_DEVICE_DATA_TYPE_VpControllerData || data.is_null() {
        return vp::ERROR_INVALID_PARAMETER as i32;
    }
    let found = &mut *(ctx as *mut Found);
    if found.0.is_none() {
        found.0 = newport_cfg::parse(slice::from_raw_parts(data as *const u8, len as usize));
    }
    if found.0.is_some() {
        vp::NO_ERROR as i32
    } else {
        vp::ERROR_INVALID_PARAMETER as i32
    }
}

unsafe extern "C" fn find_adapter(
    e: vp::PVOID,
    _context: vp::PVOID,
    _args: vp::PWSTR,
    cfg: vp::PVIDEO_PORT_CONFIG_INFO,
    again: vp::PUCHAR,
) -> vp::VP_STATUS {
    *again = 0;
    let c = &mut *cfg;
    if (c.Length as usize) < size_of::<vp::VIDEO_PORT_CONFIG_INFO>() {
        return vp::ERROR_INVALID_PARAMETER as i32;
    }

    let mut found = Found(None);
    vp::VideoPortGetDeviceData(
        e,
        vp::_VIDEO_DEVICE_DATA_TYPE_VpControllerData,
        Some(query_display),
        (&mut found as *mut Found).cast(),
    );
    let Some(dc) = found.0 else { return vp::ERROR_DEV_NOT_EXIST as i32 };
    // the one mode this miniport knows
    if dc.width != WIDTH || dc.height != HEIGHT || dc.bits_per_pixel != 8 {
        return vp::ERROR_DEV_NOT_EXIST as i32;
    }

    // the shadow is optional: without one only the display driver DLL can draw
    let has_shadow = dc.shadow_base % 4 == 0 && dc.shadow_size as usize >= GEO.bytes();
    let mut ranges: [vp::VIDEO_ACCESS_RANGE; 2] = core::mem::zeroed();
    ranges[0].RangeStart = phys(dc.rex3_base);
    ranges[0].RangeLength = rex3::WINDOW;
    ranges[1].RangeStart = phys(dc.shadow_base);
    ranges[1].RangeLength = GEO.bytes() as u32;
    ranges[0].RangeVisible = 1;
    ranges[1].RangeVisible = 1;
    let status = vp::VideoPortVerifyAccessRanges(e, if has_shadow { 2 } else { 1 }, ranges.as_mut_ptr());
    if status != vp::NO_ERROR as i32 {
        return status;
    }

    c.NumEmulatorAccessEntries = 0;
    c.EmulatorAccessEntries = ptr::null_mut();
    c.EmulatorAccessEntriesContext = 0;
    c.HardwareStateSize = 0;
    c.VdmPhysicalVideoMemoryAddress.QuadPart = 0;
    c.VdmPhysicalVideoMemoryLength = 0;

    let regs = vp::VideoPortGetDeviceBase(e, ranges[0].RangeStart, ranges[0].RangeLength, 0);
    if regs.is_null() {
        return vp::ERROR_NOT_ENOUGH_MEMORY as i32;
    }

    let d = ext(e);
    d.nport = MaybeUninit::new(Newport::new(Window(regs.cast())));
    d.refresher = MaybeUninit::new(Refresher::new(GEO));
    d.regs = regs.cast();
    if has_shadow {
        let shadow = vp::VideoPortGetDeviceBase(e, ranges[1].RangeStart, ranges[1].RangeLength, 0);
        let copy = nk::ExAllocatePool(nk::_POOL_TYPE_NonPagedPool, GEO.bytes() as u32);
        if shadow.is_null() || copy.is_null() {
            return vp::ERROR_NOT_ENOUGH_MEMORY as i32;
        }
        d.shadow_phys = dc.shadow_base;
        d.shadow = shadow.cast();
        d.copy = copy.cast();
    }
    vp::NO_ERROR as i32
}

unsafe extern "C" fn initialize(e: vp::PVOID) -> vp::BOOLEAN {
    let d = ext(e);
    nk::KeInitializeSpinLock(&mut d.lock);
    nk::KeInitializeTimerEx(&mut d.timer, nk::_TIMER_TYPE_NotificationTimer);
    nk::KeInitializeDpc(&mut d.dpc, Some(refresh_dpc), e);
    1
}

/// One refresher tick, at DISPATCH_LEVEL.
unsafe extern "C" fn refresh_dpc(_dpc: *mut nk::KDPC, e: vp::PVOID, _a: vp::PVOID, _b: vp::PVOID) {
    let d = ext(e);
    nk::KeAcquireSpinLockAtDpcLevel(&mut d.lock);
    if d.running {
        let nport = d.nport.assume_init_mut();
        // a timeout leaves its band marked, and the next tick tries again
        let _ = d.refresher.assume_init_mut().run(&mut nport.rex, d.shadow, d.copy, SCAN_BANDS, PUSH_BANDS);
    }
    nk::KeReleaseSpinLockFromDpcLevel(&mut d.lock);
}

/// The caller holds the lock.
unsafe fn arm(d: &mut DevExt) {
    let mut due: nk::LARGE_INTEGER = core::mem::zeroed();
    due.QuadPart = -(TICK_MS as i64) * 10_000;
    d.running = true;
    nk::KeSetTimerEx(&mut d.timer, due, TICK_MS, &mut d.dpc);
}

/// The caller holds the lock. A tick already queued finds `running` clear.
unsafe fn disarm(d: &mut DevExt) {
    d.running = false;
    nk::KeCancelTimer(&mut d.timer);
}

/// Run `f` with the lock held: the refresher DPC shares REX3.
unsafe fn locked<R>(d: &mut DevExt, f: impl FnOnce(&mut DevExt) -> R) -> R {
    let old = nk::KeAcquireSpinLockRaiseToDpc(&mut d.lock);
    let r = f(d);
    nk::KeReleaseSpinLock(&mut d.lock, old);
    r
}

/// The HAL's hand-over for a bug check: stop the refresher, hide the hardware pointer (the STOP screen has none) and put the
/// console palette back so its text is readable. Takes no lock; its bus waits are bounded polls.
unsafe extern "C" fn reset_hw(e: vp::PVOID, _columns: u32, _rows: u32) -> vp::BOOLEAN {
    let d = ext(e);
    d.running = false;
    let n = d.nport.assume_init_mut();
    let hidden = newport::vc2::set_cursor(&mut n.rex, false).is_ok();
    (n.restore_console_palette().is_ok() && hidden) as vp::BOOLEAN
}

fn mode_info(m: &mut vp::VIDEO_MODE_INFORMATION) {
    m.Length = size_of::<vp::VIDEO_MODE_INFORMATION>() as u32;
    m.ModeIndex = MODE_INDEX;
    m.VisScreenWidth = WIDTH;
    m.VisScreenHeight = HEIGHT;
    m.ScreenStride = WIDTH;
    m.NumberOfPlanes = 1;
    m.BitsPerPlane = 8;
    m.Frequency = REFRESH_HZ;
    // a 5:4 tube of about 17 inches
    m.XMillimeter = 320;
    m.YMillimeter = 256;
    // the colour map takes 8 bits per channel, so GDI's palette goes in unshifted
    m.NumberRedBits = 8;
    m.NumberGreenBits = 8;
    m.NumberBlueBits = 8;
    m.RedMask = 0;
    m.GreenMask = 0;
    m.BlueMask = 0;
    m.AttributeFlags = vp::VIDEO_MODE_COLOR
        | vp::VIDEO_MODE_GRAPHICS
        | vp::VIDEO_MODE_PALETTE_DRIVEN
        | vp::VIDEO_MODE_MANAGED_PALETTE
        | vp::VIDEO_MODE_NO_OFF_SCREEN;
    m.VideoMemoryBitmapWidth = WIDTH;
    m.VideoMemoryBitmapHeight = HEIGHT;
    m.DriverSpecificAttributeFlags = 0;
}

unsafe fn out_buf<'a, T>(r: &vp::VIDEO_REQUEST_PACKET) -> Option<&'a mut T> {
    if (r.OutputBufferLength as usize) < size_of::<T>() || r.OutputBuffer.is_null() {
        None
    } else {
        Some(&mut *(r.OutputBuffer as *mut T))
    }
}

unsafe fn in_buf<'a, T>(r: &vp::VIDEO_REQUEST_PACKET) -> Option<&'a T> {
    if (r.InputBufferLength as usize) < size_of::<T>() || r.InputBuffer.is_null() {
        None
    } else {
        Some(&*(r.InputBuffer as *const T))
    }
}

unsafe extern "C" fn start_io(e: vp::PVOID, rp: vp::PVIDEO_REQUEST_PACKET) -> vp::BOOLEAN {
    let d = ext(e);
    let r = &*rp;
    let sb = &mut *r.StatusBlock;
    sb.Information = 0;
    let too_small = vp::ERROR_INSUFFICIENT_BUFFER as i32;
    let invalid = vp::ERROR_INVALID_PARAMETER as i32;
    let ok = vp::NO_ERROR as i32;

    sb.Status = match r.IoControlCode {
        vp::K_IOCTL_VIDEO_QUERY_NUM_AVAIL_MODES => match out_buf::<vp::VIDEO_NUM_MODES>(r) {
            Some(n) => {
                n.NumModes = 1;
                n.ModeInformationLength = size_of::<vp::VIDEO_MODE_INFORMATION>() as u32;
                sb.Information = size_of::<vp::VIDEO_NUM_MODES>() as u32;
                ok
            }
            None => too_small,
        },
        vp::K_IOCTL_VIDEO_QUERY_AVAIL_MODES | vp::K_IOCTL_VIDEO_QUERY_CURRENT_MODE => {
            match out_buf::<vp::VIDEO_MODE_INFORMATION>(r) {
                Some(m) => {
                    mode_info(m);
                    sb.Information = size_of::<vp::VIDEO_MODE_INFORMATION>() as u32;
                    ok
                }
                None => too_small,
            }
        }
        vp::K_IOCTL_VIDEO_SET_CURRENT_MODE => match in_buf::<vp::VIDEO_MODE>(r) {
            Some(m) if m.RequestedMode & !(vp::VIDEO_MODE_NO_ZERO_MEMORY | vp::VIDEO_MODE_MAP_MEM_LINEAR) == MODE_INDEX => {
                // zeroing a megabyte of uncached memory stays outside the lock
                if m.RequestedMode & vp::VIDEO_MODE_NO_ZERO_MEMORY == 0 && !d.shadow.is_null() {
                    vp::VideoPortZeroDeviceMemory(d.shadow.cast(), GEO.bytes() as u32);
                }
                locked(d, |d| set_mode(d))
            }
            Some(_) => invalid,
            None => too_small,
        },
        vp::K_IOCTL_VIDEO_RESET_DEVICE => locked(d, |d| {
            disarm(d);
            let _ = d.nport.assume_init_mut().restore_console_palette();
            ok
        }),
        vp::K_IOCTL_VIDEO_SET_COLOR_REGISTERS => locked(d, |d| set_colors(d, r)),
        // the refresher starts when a client takes the shadow, so a display driver that draws itself is never overdrawn
        vp::K_IOCTL_VIDEO_MAP_VIDEO_MEMORY => match (in_buf::<vp::VIDEO_MEMORY>(r), out_buf::<vp::VIDEO_MEMORY_INFORMATION>(r)) {
            _ if d.shadow.is_null() => vp::ERROR_INVALID_FUNCTION as i32,
            (Some(req), Some(out)) => {
                let mut len = GEO.bytes() as u32;
                let mut in_io = 0u32;
                let mut va = req.RequestedVirtualAddress;
                let st = vp::VideoPortMapMemory(e, phys(d.shadow_phys), &mut len, &mut in_io, &mut va);
                if st == ok {
                    out.VideoRamBase = va;
                    out.VideoRamLength = len;
                    out.FrameBufferBase = va;
                    out.FrameBufferLength = len;
                    sb.Information = size_of::<vp::VIDEO_MEMORY_INFORMATION>() as u32;
                    locked(d, |d| {
                        d.refresher.assume_init_mut().invalidate();
                        if !d.running {
                            arm(d);
                        }
                    });
                }
                st
            }
            _ => too_small,
        },
        vp::K_IOCTL_VIDEO_UNMAP_VIDEO_MEMORY => match in_buf::<vp::VIDEO_MEMORY>(r) {
            Some(m) => vp::VideoPortUnmapMemory(e, m.RequestedVirtualAddress, ptr::null_mut()),
            None => too_small,
        },
        IOCTL_SAY => {
            // the display driver's line for the serial console; the HAL takes the screen to print it
            let mut line = [0u8; 128];
            let n = (r.InputBufferLength as usize).min(line.len() - 1);
            ptr::copy_nonoverlapping(r.InputBuffer as *const u8, line.as_mut_ptr(), n);
            HalDisplayString(line.as_ptr());
            ok
        }
        IOCTL_REGS => match out_buf::<RegsReply>(r) {
            Some(o) => {
                o.base = d.regs as u32;
                o.lanes = (d.nport.assume_init_ref().rex.lanes == Lanes::Numeric) as u32;
                sb.Information = size_of::<RegsReply>() as u32;
                ok
            }
            None => too_small,
        },
        // none reported: newport.dll programs VC2's cursor itself, and the engine draws the pointer when it declines
        vp::K_IOCTL_VIDEO_QUERY_POINTER_CAPABILITIES => match out_buf::<vp::VIDEO_POINTER_CAPABILITIES>(r) {
            Some(p) => {
                *p = core::mem::zeroed();
                sb.Information = size_of::<vp::VIDEO_POINTER_CAPABILITIES>() as u32;
                ok
            }
            None => too_small,
        },
        // colour capabilities and the rest: the display driver uses its defaults
        _ => vp::ERROR_INVALID_FUNCTION as i32,
    };
    1
}

/// The caller holds the lock.
unsafe fn set_mode(d: &mut DevExt) -> vp::VP_STATUS {
    match d.nport.assume_init_mut().set_mode() {
        Ok(()) => {
            // a mode set under a mapped shadow loses the screen, so the shadow goes up again
            d.refresher.assume_init_mut().invalidate();
            vp::NO_ERROR as i32
        }
        Err(_) => vp::ERROR_INVALID_PARAMETER as i32,
    }
}

unsafe fn set_colors(d: &mut DevExt, r: &vp::VIDEO_REQUEST_PACKET) -> vp::VP_STATUS {
    // a VIDEO_CLUT: two USHORTs (count, first), then four bytes an entry
    let head = 4usize;
    if (r.InputBufferLength as usize) < head || r.InputBuffer.is_null() {
        return vp::ERROR_INSUFFICIENT_BUFFER as i32;
    }
    let base = r.InputBuffer as *const u8;
    let n = u16::from_le_bytes([base.read(), base.add(1).read()]) as usize;
    let first = u16::from_le_bytes([base.add(2).read(), base.add(3).read()]) as usize;
    if (r.InputBufferLength as usize) < head + 4 * n {
        return vp::ERROR_INSUFFICIENT_BUFFER as i32;
    }
    if first + n > 256 {
        return vp::ERROR_INVALID_PARAMETER as i32;
    }
    let rgb = (0..n).map(|i| {
        let e = base.add(head + 4 * i);
        [e.read(), e.add(1).read(), e.add(2).read()]
    });
    match d.nport.assume_init_mut().load_palette(first as u16, rgb) {
        Ok(()) => vp::NO_ERROR as i32,
        Err(_) => vp::ERROR_INVALID_PARAMETER as i32,
    }
}

#[no_mangle]
pub unsafe extern "C" fn DriverEntry(driver: *mut c_void, registry: *mut c_void) -> u32 {
    let mut hw: vp::VIDEO_HW_INITIALIZATION_DATA = core::mem::zeroed();
    hw.HwInitDataSize = size_of::<vp::VIDEO_HW_INITIALIZATION_DATA>() as u32;
    hw.AdapterInterfaceType = vp::_INTERFACE_TYPE_Internal;
    hw.HwFindAdapter = Some(find_adapter);
    hw.HwInitialize = Some(initialize);
    hw.HwInterrupt = None;
    hw.HwStartIO = Some(start_io);
    hw.HwDeviceExtensionSize = size_of::<DevExt>() as u32;
    hw.HwResetHw = Some(reset_hw);
    vp::VideoPortInitialize(driver, registry, &mut hw, ptr::null_mut())
}

#[panic_handler]
fn panic(_: &PanicInfo) -> ! {
    loop {}
}

// Layouts from clang's view of the DDK headers, for the MIPS build.
#[cfg(target_pointer_width = "32")]
const _: () = {
    use core::mem::offset_of;
    assert!(size_of::<vp::VIDEO_MODE_INFORMATION>() == 80);
    assert!(offset_of!(vp::VIDEO_MODE_INFORMATION, BitsPerPlane) == 24);
    assert!(offset_of!(vp::VIDEO_MODE_INFORMATION, NumberRedBits) == 40);
    assert!(offset_of!(vp::VIDEO_MODE_INFORMATION, AttributeFlags) == 64);
    assert!(offset_of!(vp::VIDEO_MODE_INFORMATION, DriverSpecificAttributeFlags) == 76);
    assert!(size_of::<vp::VIDEO_PORT_CONFIG_INFO>() == 72);
    assert!(offset_of!(vp::VIDEO_PORT_CONFIG_INFO, NumEmulatorAccessEntries) == 24);
    assert!(offset_of!(vp::VIDEO_PORT_CONFIG_INFO, HardwareStateSize) == 52);
    assert!(size_of::<vp::VIDEO_HW_INITIALIZATION_DATA>() == 40);
    assert!(offset_of!(vp::VIDEO_HW_INITIALIZATION_DATA, HwStartIO) == 20);
    assert!(offset_of!(vp::VIDEO_HW_INITIALIZATION_DATA, HwDeviceExtensionSize) == 24);
    assert!(size_of::<vp::VIDEO_REQUEST_PACKET>() == 24);
    assert!(offset_of!(vp::VIDEO_REQUEST_PACKET, OutputBuffer) == 16);
    assert!(size_of::<vp::STATUS_BLOCK>() == 8);
    assert!(size_of::<vp::VIDEO_ACCESS_RANGE>() == 16);
    assert!(size_of::<vp::VIDEO_MEMORY_INFORMATION>() == 16);
    assert!(size_of::<vp::VIDEO_MEMORY>() == 4);
    assert!(size_of::<nk::KDPC>() == 32);
    assert!(size_of::<nk::KTIMER>() == 40);
    assert!(size_of::<nk::KSPIN_LOCK>() == 4);
    assert!(size_of::<vp::VIDEO_NUM_MODES>() == 8);
    assert!(size_of::<vp::VIDEO_CLUT>() == 8);
    assert!(offset_of!(vp::VIDEO_CLUT, LookupTable) == 4);
    assert!(size_of::<vp::VIDEO_POINTER_CAPABILITIES>() == 20);
    // the resource list layout `newport_cfg` reads
    assert!(size_of::<nk::CM_PARTIAL_RESOURCE_DESCRIPTOR>() == newport::config::DESC);
    assert!(offset_of!(nk::CM_PARTIAL_RESOURCE_LIST, PartialDescriptors) == newport::config::HEADER);
    assert!(offset_of!(nk::CM_FULL_RESOURCE_DESCRIPTOR, PartialResourceList) == newport_cfg::FULL_PREFIX);
    assert!(nk::_CM_RESOURCE_TYPE_CmResourceTypeDeviceSpecific as u8 == newport::config::TYPE_DEVICE_SPECIFIC);
};
