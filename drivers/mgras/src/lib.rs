//! VideoPort miniport for the IMPACT (MGRAS) board on an Origin 2000's XIO widget, under stock `videoprt.sys` with our
//! `mgras.dll` as the display driver. The board has no host-addressable pixels, so the DLL draws through the command
//! FIFO and this driver only finds the board, sets the mode and hands the DLL the register window. The chip logic is in
//! `mgras`. On an Origin the window is reached through the KX window (the HAL and the firmware stage do the same), since the
//! HAL maps no XIO widget for a driver; on the Octane the HAL does map the widget's small window, so the video port maps it.
//!
//! A client that draws into memory (Setup's text mode) gets a shadow frame in the memory the firmware stage reserved, which a timer
//! pushes to the board as runs of one colour; the refresher starts when a client maps the frame, so the display driver is never
//! overdrawn.
#![no_std]
#![no_builtins]

use core::ffi::c_void;
use core::mem::{size_of, MaybeUninit};
use core::panic::PanicInfo;
use core::ptr;
use core::slice;

use cmd_core::Accounting;
use mgras::display::Config;
use mgras::gdi::{Gdi, RegsReply, IOCTL_REGS};
#[cfg(feature = "test-hooks")]
use mgras::gdi::IOCTL_SAY;
use mgras::loader::{UcodeState, IOCTL_LOAD_UCODE, IOCTL_UCODE_STATE};
use mgras::kx::Kx;
use mgras::{check_state_on, fill, gio, read_variant, start_desktop, Block, Fifo, Host, Op};
use nt_bindings::kernel as nk;
use nt_bindings::videoport as vp;
use nt_mem as _;
use port_core::frame::Frame;
use port_core::nt::{avail_modes, current_mode, in_buf, num_modes, out_buf, requested_mode};
use shadow_refresh::Geometry;
#[cfg(feature = "test-hooks")]
use port_core::nt::say;

mod modes;
mod ucode;
use modes::MODES;

extern "C" {
    fn HalDisplayString(s: *const u8);
}

/// One line on the serial console when the board is found, for the boot check to wait on. It goes out before the
/// video port hands the display to the HAL: a later print would use up the HAL's take-back at a bug check.
unsafe fn announce(widget: u32) {
    let mut line = *b"mgras.sys: board at widget 00, 1280x1024x32\n\0";
    line[27] = b'0' + (widget / 10 % 10) as u8;
    line[28] = b'0' + (widget % 10) as u8;
    HalDisplayString(line.as_ptr());
}

fn stall(us: u32) {
    unsafe { vp::VideoPortStallExecution(us) }
}

fn phys(lo: u32) -> vp::PHYSICAL_ADDRESS {
    let mut p: vp::PHYSICAL_ADDRESS = unsafe { core::mem::zeroed() };
    p.QuadPart = lo as i64;
    p
}

/// The frame text-mode Setup draws, in the mode's pixel format (red in bits 7:0, the board's word).
fn geometry() -> Geometry {
    let m = &MODES[0];
    Geometry { width: m.width, height: m.height, bytes_per_pixel: m.bits_per_pixel / 8 }
}

#[repr(C)]
pub struct DevExt {
    cfg: MaybeUninit<Config>,
    fifo: MaybeUninit<Fifo>,
    /// The Octane's or Indigo2's mapped window, or null where the KX window reaches the board.
    mapped: *mut u8,
    /// Raster engines on the board, from its version words.
    re_count: u32,
    acct: Accounting,
    /// The set-up has run: the first mode set did it.
    started: bool,
    /// The microcode load ran and the host-interface program was started.
    ucode_loaded: bool,
    /// What the load left, for `IOCTL_UCODE_STATE`.
    ucode_state: UcodeState,
    /// The first state query has tried the load.
    autoload_tried: bool,
    /// The microcode directory, read where the stack is shallow.
    ucode_dir: ucode::DirBuf,
    /// Setup's text-mode frame and the head its refresher draws through.
    frame: MaybeUninit<Frame>,
    gdi: MaybeUninit<Gdi<Kx>>,
}

unsafe fn ext<'a>(p: vp::PVOID) -> &'a mut DevExt {
    &mut *(p as *mut DevExt)
}

struct Found(Option<Config>);

/// Called by the video port with the display controller node's configuration data: the registry's full resource
/// descriptor, whose device-specific block is the firmware stage's ([`mgras::display`]).
unsafe extern "C" fn query_display(
    _e: vp::PVOID,
    ctx: vp::PVOID,
    ty: vp::VIDEO_DEVICE_DATA_TYPE,
    id: vp::PVOID,
    id_len: u32,
    data: vp::PVOID,
    len: u32,
    _component: vp::PVOID,
    _component_len: u32,
) -> vp::VP_STATUS {
    if ty != vp::_VIDEO_DEVICE_DATA_TYPE_VpControllerData || data.is_null() {
        return vp::ERROR_INVALID_PARAMETER as i32;
    }
    // every display miniport of a family is offered every display node: leave another board's to its own
    if !id.is_null() && hal_display::node::names_another_board(slice::from_raw_parts(id as *const u8, id_len as usize), mgras::display::IDENTIFIER) {
        return vp::ERROR_INVALID_PARAMETER as i32;
    }
    let found = &mut *(ctx as *mut Found);
    if found.0.is_none() {
        found.0 = Config::parse(slice::from_raw_parts(data as *const u8, len as usize));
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
    vp::VideoPortGetDeviceData(e, vp::_VIDEO_DEVICE_DATA_TYPE_VpControllerData, Some(query_display), (&mut found as *mut Found).cast());
    let Some(mut dc) = found.0 else { return vp::ERROR_DEV_NOT_EXIST as i32 };
    let mode = &MODES[0];
    if dc.width != mode.width || dc.height != mode.height || dc.bits_per_pixel != mode.bits_per_pixel {
        return vp::ERROR_DEV_NOT_EXIST as i32;
    }
    // the stage probed the board; look again before anything is written, and refuse a window that is not an IMPACT's
    let mut ranges: [vp::VIDEO_ACCESS_RANGE; 2] = core::mem::zeroed();
    let mut count = 0;
    if dc.is_mapped() {
        ranges[0].RangeStart = phys(dc.base);
        ranges[0].RangeLength = dc.size;
        ranges[0].RangeVisible = 1;
        count = 1;
    }
    // the shadow is optional: without one only the display driver DLL can draw
    let has_shadow = dc.shadow.holds(geometry());
    if has_shadow {
        ranges[count].RangeStart = phys(dc.shadow.base);
        ranges[count].RangeLength = dc.shadow.size;
        ranges[count].RangeVisible = 1;
        count += 1;
    }
    if count != 0 {
        let status = vp::VideoPortVerifyAccessRanges(e, count as u32, ranges.as_mut_ptr());
        if status != vp::NO_ERROR as i32 {
            return status;
        }
    }
    let mut mapped: *mut u8 = ptr::null_mut();
    if dc.is_mapped() {
        mapped = vp::VideoPortGetDeviceBase(e, ranges[0].RangeStart, ranges[0].RangeLength, 0).cast();
        if mapped.is_null() {
            return vp::ERROR_NOT_ENOUGH_MEMORY as i32;
        }
    }
    let mut kx = Kx::new(stall, mapped);
    let base = kx.base(&dc);
    if !check_state_on(&mut kx, dc.host, dc.lane, base).is_impact() {
        return vp::ERROR_DEV_NOT_EXIST as i32;
    }
    // the stage only reads the board, so the byte-lane rule of a GIO one is found here as the HAL's head finds it
    if dc.host == Host::Gio {
        let Ok(lane) = gio::probe_lane(&mut kx, base) else { return vp::ERROR_DEV_NOT_EXIST as i32 };
        dc.lane = lane;
    }
    let Ok(variant) = read_variant(&mut kx, dc.host, dc.lane, base) else { return vp::ERROR_DEV_NOT_EXIST as i32 };

    c.NumEmulatorAccessEntries = 0;
    c.EmulatorAccessEntries = ptr::null_mut();
    c.EmulatorAccessEntriesContext = 0;
    c.HardwareStateSize = 0;
    c.VdmPhysicalVideoMemoryAddress.QuadPart = 0;
    c.VdmPhysicalVideoMemoryLength = 0;

    let d = ext(e);
    d.fifo = MaybeUninit::new(Fifo::for_host(dc.host, base, dc.lane));
    d.mapped = mapped;
    d.re_count = variant.re_count;
    d.cfg = MaybeUninit::new(dc);
    d.acct = Accounting::new();
    d.started = false;
    d.ucode_loaded = false;
    d.ucode_state = UcodeState::NONE;
    d.autoload_tried = false;
    ucode::read_dir(e, &mut d.ucode_dir);
    d.gdi = MaybeUninit::new(Gdi::for_host(Kx::new(stall, mapped), dc.host, base, dc.lane));
    d.frame = MaybeUninit::new(Frame::new());
    if !d.frame.assume_init_mut().attach(e, dc.shadow, geometry()) {
        return vp::ERROR_NOT_ENOUGH_MEMORY as i32;
    }
    announce(d.cfg.assume_init_ref().widget);
    vp::NO_ERROR as i32
}

unsafe extern "C" fn initialize(e: vp::PVOID) -> vp::BOOLEAN {
    ext(e).frame.assume_init_mut().init(refresh_dpc, e);
    1
}

/// One refresher tick, at DISPATCH_LEVEL.
unsafe extern "C" fn refresh_dpc(_dpc: *mut nk::KDPC, e: vp::PVOID, _a: vp::PVOID, _b: vp::PVOID) {
    let d = ext(e);
    let f = d.frame.assume_init_mut();
    f.tick_lock();
    f.tick(d.gdi.assume_init_mut());
    f.tick_unlock();
}

/// The HAL's hand-over for a bug check: the refresher stops, with no lock taken. The board is not reset here: the HAL's head does that
/// (`mgras::take_back`), which also drops any command this driver left open.
unsafe extern "C" fn reset_hw(e: vp::PVOID, _columns: u32, _rows: u32) -> vp::BOOLEAN {
    ext(e).frame.assume_init_mut().stop_now();
    0
}

/// Sets the board up on the first call, then clears the screen to black unless the caller keeps it. The shadow goes to black with
/// it and is drawn again.
unsafe fn set_mode(d: &mut DevExt, keep: bool) -> vp::VP_STATUS {
    d.frame.assume_init_mut().mode_set(geometry(), keep);
    let old = d.frame.assume_init_mut().lock();
    let st = set_mode_locked(d, keep);
    d.frame.assume_init_mut().unlock(old);
    st
}

/// The board's own part of [`set_mode`], with the lock the refresher's tick shares held.
unsafe fn set_mode_locked(d: &mut DevExt, keep: bool) -> vp::VP_STATUS {
    let fifo = d.fifo.assume_init_ref();
    let mut kx = Kx::new(stall, d.mapped);
    if !d.started {
        if start_desktop(&mut kx, fifo, &mut d.acct, d.re_count).is_err() {
            return vp::ERROR_INVALID_PARAMETER as i32;
        }
        d.started = true;
    }
    if !keep {
        let m = &MODES[0];
        let Some(b) = Block::new(0, 0, m.width as u16, m.height as u16) else { return vp::ERROR_INVALID_PARAMETER as i32 };
        if fifo.send(&mut kx, &mut d.acct, &fill(b, 0, Op::Copy)).is_err() {
            return vp::ERROR_INVALID_PARAMETER as i32;
        }
    }
    vp::NO_ERROR as i32
}

unsafe extern "C" fn start_io(e: vp::PVOID, rp: vp::PVIDEO_REQUEST_PACKET) -> vp::BOOLEAN {
    let d = ext(e);
    let r = &*rp;
    let sb = &mut *r.StatusBlock;
    sb.Information = 0;
    let too_small = vp::ERROR_INSUFFICIENT_BUFFER as i32;
    let ok = vp::NO_ERROR as i32;

    sb.Status = match r.IoControlCode {
        vp::K_IOCTL_VIDEO_QUERY_NUM_AVAIL_MODES => num_modes(r, &MODES),
        vp::K_IOCTL_VIDEO_QUERY_AVAIL_MODES => avail_modes(r, &MODES),
        vp::K_IOCTL_VIDEO_QUERY_CURRENT_MODE => current_mode(r, &MODES[0]),
        vp::K_IOCTL_VIDEO_SET_CURRENT_MODE => match requested_mode(r, MODES.len()) {
            Ok(m) => set_mode(d, m.keep_memory),
            Err(st) => st,
        },
        vp::K_IOCTL_VIDEO_RESET_DEVICE => {
            d.frame.assume_init_mut().stop();
            ok
        }
        // the refresher starts when a client takes the frame; none to give means the request is not implemented
        vp::K_IOCTL_VIDEO_MAP_VIDEO_MEMORY => d.frame.assume_init_mut().map_video_memory(e, r, sb, geometry()),
        vp::K_IOCTL_VIDEO_UNMAP_VIDEO_MEMORY => d.frame.assume_init_mut().unmap_video_memory(e, r),
        // the display driver's console line is a bench aid: a ship miniport does not take it
        #[cfg(feature = "test-hooks")]
        IOCTL_SAY => say(r),
        IOCTL_LOAD_UCODE => ucode::handle(d, r, sb),
        IOCTL_UCODE_STATE => ucode::state(d, r, sb),
        IOCTL_REGS => match out_buf::<RegsReply>(r) {
            Some(o) => {
                let cfg = d.cfg.assume_init_ref();
                o.base = if d.mapped.is_null() { cfg.base } else { d.mapped as u32 };
                o.lane = mgras::display::lane_code(cfg.lane);
                o.mapped = !d.mapped.is_null() as u32;
                o.host = cfg.host.code();
                sb.Information = size_of::<RegsReply>() as u32;
                ok
            }
            None => too_small,
        },
        // none reported: mgras.dll draws the pointer into its mirror
        vp::K_IOCTL_VIDEO_QUERY_POINTER_CAPABILITIES => match out_buf::<vp::VIDEO_POINTER_CAPABILITIES>(r) {
            Some(p) => {
                *p = core::mem::zeroed();
                sb.Information = size_of::<vp::VIDEO_POINTER_CAPABILITIES>() as u32;
                ok
            }
            None => too_small,
        },
        // no palette at 32 bits, and the rest: the display driver uses its defaults
        _ => vp::ERROR_INVALID_FUNCTION as i32,
    };
    1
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
    assert!(size_of::<vp::VIDEO_PORT_CONFIG_INFO>() == 72);
    assert!(offset_of!(vp::VIDEO_PORT_CONFIG_INFO, NumEmulatorAccessEntries) == 24);
    assert!(offset_of!(vp::VIDEO_PORT_CONFIG_INFO, HardwareStateSize) == 52);
    assert!(size_of::<vp::VIDEO_HW_INITIALIZATION_DATA>() == 40);
    assert!(offset_of!(vp::VIDEO_HW_INITIALIZATION_DATA, HwStartIO) == 20);
    assert!(offset_of!(vp::VIDEO_HW_INITIALIZATION_DATA, HwDeviceExtensionSize) == 24);
    assert!(size_of::<vp::VIDEO_REQUEST_PACKET>() == 24);
    assert!(offset_of!(vp::VIDEO_REQUEST_PACKET, OutputBuffer) == 16);
    assert!(size_of::<vp::STATUS_BLOCK>() == 8);
    assert!(size_of::<vp::VIDEO_NUM_MODES>() == 8);
    assert!(size_of::<vp::VIDEO_POINTER_CAPABILITIES>() == 20);
    // the resource list layout `mgras::display` reads
    assert!(size_of::<nk::CM_PARTIAL_RESOURCE_DESCRIPTOR>() == mgras::display::DESC);
    assert!(offset_of!(nk::CM_PARTIAL_RESOURCE_LIST, PartialDescriptors) == mgras::display::HEADER);
    assert!(offset_of!(nk::CM_FULL_RESOURCE_DESCRIPTOR, PartialResourceList) == mgras::display::FULL_PREFIX);
    assert!(nk::_CM_RESOURCE_TYPE_CmResourceTypeDeviceSpecific as u8 == mgras::display::TYPE_DEVICE_SPECIFIC);
};
