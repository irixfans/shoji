//! VideoPort miniport for the VPro (Odyssey) board, under stock `videoprt.sys` with our `odsy.dll` as the display driver.
//! The firmware starts the board (microcode, command FIFO, scan-out); this driver finds it where the stage's display node says
//! (the Octane2's widget 11 when there is none), finds the
//! byte-lane rule by the identity probe, sends the console driver's set-up words once, and offers the one mode the firmware
//! scans out: 1280 x 1024 at 32 bits. A board found down is refused, so the HAL's serial console stays.
//! The board has no host-addressable pixels, so there is no frame buffer to map; the display driver draws by command words.
#![no_std]
#![no_builtins]

use core::ffi::c_void;
use core::mem::size_of;
use core::panic::PanicInfo;
use core::ptr;

use cmd_core::Stall;
use mmio::Io;
use nt_bindings::videoport as vp;
use nt_mem as _;
use odsy::fifo::Fifo;
use odsy::gdi::{lane_code, RegsReply, IOCTL_REGS, IOCTL_SAY};
use odsy::mapped::Mapped;
use odsy::probe::{microcode_ready, probe, probe_lane};
use odsy::{setup, Window};

extern "C" {
    fn HalDisplayString(s: *const u8);
}

/// The Octane2's V12 at widget 11: the small window at physical 0x1b000000, the register window 0x410000 bytes (odsy `widget-placement.md`).
/// Used when the loader's tree has no display node; a Fuel's is at 0x0d000000 and the node says so.
const WIDGET_PHYS: u32 = 0x1b00_0000;
const WINDOW_BYTES: u32 = 0x41_0000;
const WIDTH: u32 = 1280;
const HEIGHT: u32 = 1024;
const REFRESH_HZ: u32 = 60;

#[repr(C)]
pub struct DevExt {
    base: *mut u8,
    lane: u32,
    /// Whether the mode was set.
    mode_set: u32,
}

unsafe fn ext<'a>(p: vp::PVOID) -> &'a mut DevExt {
    &mut *(p as *mut DevExt)
}

fn phys(lo: u32) -> vp::PHYSICAL_ADDRESS {
    let mut p: vp::PHYSICAL_ADDRESS = unsafe { core::mem::zeroed() };
    p.QuadPart = lo as i64;
    p
}

/// The video port's stall, which takes short times only.
struct Bus(Mapped);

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
    fn stall_us(&mut self, mut us: u32) {
        while us > 0 {
            let n = us.min(50);
            unsafe { vp::VideoPortStallExecution(n) };
            us -= n;
        }
    }
}

struct Found(Option<odsy::display::Config>);

/// Called by the video port with the display controller node's configuration data (the full resource descriptor).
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
        found.0 = odsy::display::Config::parse(core::slice::from_raw_parts(data as *const u8, len as usize));
    }
    if found.0.is_some() { vp::NO_ERROR as i32 } else { vp::ERROR_INVALID_PARAMETER as i32 }
}

unsafe extern "C" fn find_adapter(e: vp::PVOID, _context: vp::PVOID, _args: vp::PWSTR, cfg: vp::PVIDEO_PORT_CONFIG_INFO, again: vp::PUCHAR) -> vp::VP_STATUS {
    *again = 0;
    let c = &mut *cfg;
    if (c.Length as usize) < size_of::<vp::VIDEO_PORT_CONFIG_INFO>() {
        return vp::ERROR_INVALID_PARAMETER as i32;
    }
    let mut found = Found(None);
    vp::VideoPortGetDeviceData(e, vp::_VIDEO_DEVICE_DATA_TYPE_VpControllerData, Some(query_display), (&mut found as *mut Found).cast());
    let at = found.0.map_or(WIDGET_PHYS, |n| n.base);
    let mut range: vp::VIDEO_ACCESS_RANGE = core::mem::zeroed();
    range.RangeStart = phys(at);
    range.RangeLength = WINDOW_BYTES;
    range.RangeVisible = 1;
    let status = vp::VideoPortVerifyAccessRanges(e, 1, &mut range);
    if status != vp::NO_ERROR as i32 {
        return status;
    }
    c.NumEmulatorAccessEntries = 0;
    c.EmulatorAccessEntries = ptr::null_mut();
    c.EmulatorAccessEntriesContext = 0;
    c.HardwareStateSize = 0;
    c.VdmPhysicalVideoMemoryAddress.QuadPart = 0;
    c.VdmPhysicalVideoMemoryLength = 0;

    let d = ext(e);
    d.base = vp::VideoPortGetDeviceBase(e, range.RangeStart, range.RangeLength, 0).cast();
    if d.base.is_null() {
        return vp::ERROR_NOT_ENOUGH_MEMORY as i32;
    }
    let mut bus = Bus(Mapped(d.base));
    let Ok(lane) = probe_lane(&mut bus, 0) else { return vp::ERROR_DEV_NOT_EXIST as i32 };
    let win = Window { base: 0, lane };
    if probe(&mut bus, &win).is_err() || !microcode_ready(&mut bus, &win) {
        // down: the firmware did not start it (a serial console leaves it so), and the HAL's console stays
        return vp::ERROR_DEV_NOT_EXIST as i32;
    }
    d.lane = lane_code(lane);
    d.mode_set = 0;
    vp::NO_ERROR as i32
}

/// The console driver's set-up words, once, over the state the firmware left.
unsafe extern "C" fn initialize(e: vp::PVOID) -> vp::BOOLEAN {
    let d = ext(e);
    let Some(lane) = odsy::gdi::lane_from_code(d.lane) else { return 0 };
    let mut bus = Bus(Mapped(d.base));
    let win = Window { base: 0, lane };
    let mut fifo = Fifo::standard(win);
    setup::run(&mut bus, &win, &mut fifo).is_ok() as vp::BOOLEAN
}

fn mode_info(m: &mut vp::VIDEO_MODE_INFORMATION) {
    m.Length = size_of::<vp::VIDEO_MODE_INFORMATION>() as u32;
    m.ModeIndex = 0;
    m.VisScreenWidth = WIDTH;
    m.VisScreenHeight = HEIGHT;
    m.ScreenStride = WIDTH * 4;
    m.NumberOfPlanes = 1;
    m.BitsPerPlane = 32;
    m.Frequency = REFRESH_HZ;
    m.XMillimeter = 320;
    m.YMillimeter = 256;
    m.AttributeFlags = vp::VIDEO_MODE_COLOR | vp::VIDEO_MODE_GRAPHICS | vp::VIDEO_MODE_NO_OFF_SCREEN;
    // red in bits 7:0, the board's own order, so a mirror in memory needs no per-pixel conversion
    m.NumberRedBits = 8;
    m.NumberGreenBits = 8;
    m.NumberBlueBits = 8;
    m.RedMask = 0x0000_00ff;
    m.GreenMask = 0x0000_ff00;
    m.BlueMask = 0x00ff_0000;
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
    let one = size_of::<vp::VIDEO_MODE_INFORMATION>();
    let keep = !(vp::VIDEO_MODE_NO_ZERO_MEMORY | vp::VIDEO_MODE_MAP_MEM_LINEAR);

    sb.Status = match r.IoControlCode {
        vp::K_IOCTL_VIDEO_QUERY_NUM_AVAIL_MODES => match out_buf::<vp::VIDEO_NUM_MODES>(r) {
            Some(n) => {
                n.NumModes = 1;
                n.ModeInformationLength = one as u32;
                sb.Information = size_of::<vp::VIDEO_NUM_MODES>() as u32;
                ok
            }
            None => too_small,
        },
        vp::K_IOCTL_VIDEO_QUERY_AVAIL_MODES => match out_buf::<vp::VIDEO_MODE_INFORMATION>(r) {
            Some(m) => {
                mode_info(m);
                sb.Information = one as u32;
                ok
            }
            None => too_small,
        },
        vp::K_IOCTL_VIDEO_QUERY_CURRENT_MODE => match out_buf::<vp::VIDEO_MODE_INFORMATION>(r) {
            Some(m) if d.mode_set != 0 => {
                mode_info(m);
                sb.Information = one as u32;
                ok
            }
            Some(_) => invalid,
            None => too_small,
        },
        // the firmware's scan-out is the only mode, so setting it changes nothing on the board
        vp::K_IOCTL_VIDEO_SET_CURRENT_MODE => match in_buf::<vp::VIDEO_MODE>(r) {
            Some(m) if m.RequestedMode & keep == 0 => {
                d.mode_set = 1;
                ok
            }
            Some(_) => invalid,
            None => too_small,
        },
        vp::K_IOCTL_VIDEO_RESET_DEVICE => ok,
        // 32 bits a pixel: no colour map
        vp::K_IOCTL_VIDEO_SET_COLOR_REGISTERS => ok,
        IOCTL_SAY => {
            // the display driver's line for the serial console; the HAL takes the screen to print it
            let mut line = [0u8; 128];
            let n = (r.InputBufferLength as usize).min(line.len() - 1);
            ptr::copy_nonoverlapping(r.InputBuffer as *const u8, line.as_mut_ptr(), n);
            HalDisplayString(line.as_ptr());
            ok
        }
        IOCTL_REGS => match out_buf::<RegsReply>(r) {
            Some(o) if d.mode_set != 0 => {
                *o = RegsReply { base: d.base as u32, lane: d.lane };
                sb.Information = size_of::<RegsReply>() as u32;
                ok
            }
            Some(_) => invalid,
            None => too_small,
        },
        // no hardware pointer yet: the display driver draws a software one into its mirror
        vp::K_IOCTL_VIDEO_QUERY_POINTER_CAPABILITIES => match out_buf::<vp::VIDEO_POINTER_CAPABILITIES>(r) {
            Some(p) => {
                *p = core::mem::zeroed();
                sb.Information = size_of::<vp::VIDEO_POINTER_CAPABILITIES>() as u32;
                ok
            }
            None => too_small,
        },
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
    vp::VideoPortInitialize(driver, registry, &mut hw, ptr::null_mut())
}

#[panic_handler]
fn panic(_: &PanicInfo) -> ! {
    loop {}
}

// Layouts from clang's view of the DDK headers, for the MIPS build (the same ones the CRIME miniport asserts).
#[cfg(target_pointer_width = "32")]
const _: () = {
    use core::mem::offset_of;
    assert!(size_of::<vp::VIDEO_MODE_INFORMATION>() == 80);
    assert!(offset_of!(vp::VIDEO_MODE_INFORMATION, BitsPerPlane) == 24);
    assert!(size_of::<vp::VIDEO_PORT_CONFIG_INFO>() == 72);
    assert!(size_of::<vp::VIDEO_HW_INITIALIZATION_DATA>() == 40);
    assert!(size_of::<vp::VIDEO_REQUEST_PACKET>() == 24);
    assert!(size_of::<vp::VIDEO_ACCESS_RANGE>() == 16);
    assert!(size_of::<vp::VIDEO_NUM_MODES>() == 8);
    assert!(size_of::<vp::VIDEO_POINTER_CAPABILITIES>() == 20);
    assert!(size_of::<vp::VIDEO_MODE>() == 4);
};
