//! VideoPort miniport for the VPro (Odyssey) board, under stock `videoprt.sys` with our `odsy.dll` as the display driver.
//! The firmware starts the board (microcode, command FIFO, scan-out); our own stage leaves the microcode to this driver, which loads the user's
//! array from `System32\ucode\buzz_ucode.bin` when it is there. The driver finds the board where the stage's display node says
//! (the Octane2's widget 11 when there is none), finds the byte-lane rule by the identity probe, sends the console driver's set-up words once,
//! and offers the one mode the firmware scans out: 1280 x 1024 at 32 bits. A board found down is refused, so the HAL's serial console stays.
//! The board has no host-addressable pixels, so the display driver draws by command words. A client that draws into memory (Setup's
//! text mode) gets a shadow frame in the memory the firmware stage reserved, which a timer pushes to the board; the refresher starts
//! when a client maps the frame, so the display driver is never overdrawn.
#![no_std]
#![no_builtins]

use core::ffi::c_void;
use core::mem::{size_of, MaybeUninit};
use core::panic::PanicInfo;
use core::ptr;

use cmd_core::Stall;
use mmio::Io;
use nt_bindings::kernel as nk;
use nt_bindings::videoport as vp;
use nt_mem as _;
use odsy::display::{Found, Shadow};
use odsy::fifo::Fifo;
use odsy::gdi::{lane_code, Gdi, RegsReply, IOCTL_REGS};
#[cfg(feature = "test-hooks")]
use odsy::gdi::IOCTL_SAY;
use odsy::mapped::Mapped;
use odsy::i2c::TwoWire;
use odsy::genlock::{Genlock, GEN_LOCK_FLAG};
use odsy::modeset::{dual_channel_fitted, set_mode_sync, ClockPart, ClockPort, Sync};
use odsy::probe::{microcode_ready, probe, probe_lane};
use odsy::timing::{Mode, Modes};
use odsy::{setup, Window};
use port_core::frame::Frame;
use shadow_refresh::Geometry;

mod ucode;

#[cfg(feature = "test-hooks")]
extern "C" {
    fn HalDisplayString(s: *const u8);
}

/// The register window, 0x410000 bytes at the widget's base (OpenBSD maps this; IRIX 0x401000). Where the base is comes from the loader's
/// display node: the Octane2's 0x1b000000 when there is none, a Fuel's 0x0d000000, a Tezro's 0x0c000000 (odsy `widget-placement.md`).
const WINDOW_BYTES: u32 = 0x41_0000;
const WIDTH: u32 = 1280;
const HEIGHT: u32 = 1024;
const REFRESH_HZ: u32 = 60;

/// The registry value `tools/odsy-modes` writes under the service's `Device0` key: the modes beyond the firmware's.
const MODES_VALUE: [u16; 10] = [b'O' as u16, b'd' as u16, b's' as u16, b'y' as u16, b'M' as u16, b'o' as u16, b'd' as u16, b'e' as u16, b's' as u16, 0];

/// The DWORD under the service's `Device0` key that picks the sync source of a registry mode: 1 locks to the genlock input (`setmon`'s
/// external input-sync source), anything else or absent runs free.
const GENLOCK_VALUE: [u16; 14] = [
    b'G' as u16, b'e' as u16, b'n' as u16, b'l' as u16, b'o' as u16, b'c' as u16, b'k' as u16, b'S' as u16, b'o' as u16, b'u' as u16, b'r' as u16, b'c' as u16, b'e' as u16, 0,
];

#[repr(C)]
pub struct DevExt {
    base: *mut u8,
    lane: u32,
    /// Whether the mode was set.
    mode_set: u32,
    /// Whether the node gave an interrupt allocation and the board's sources were routed to it.
    irq_routed: u32,
    /// Whether our own stage started the board (its display node is there), which leaves the microcode unloaded.
    staged: u32,
    /// The mode set: its index (0 is the firmware's, then the registry's settable modes in order), size and rate.
    cur_index: u32,
    cur_width: u32,
    cur_height: u32,
    cur_hz: u32,
    /// The mode set is running: a genlock event in that time is picked up by the set's own last pass.
    setting: u32,
    /// `genlock` holds the state of the external-sync mode now set, and the interrupt queues `genlock_dpc` for the flags source's bit 31.
    genlock_on: u32,
    genlock: MaybeUninit<Genlock>,
    genlock_dpc: MaybeUninit<nk::KDPC>,
    /// Setup's text-mode frame and the head its refresher draws through.
    frame: MaybeUninit<Frame>,
    gdi: MaybeUninit<Gdi<Bus>>,
}

unsafe fn ext<'a>(p: vp::PVOID) -> &'a mut DevExt {
    &mut *(p as *mut DevExt)
}

fn phys(lo: u32) -> vp::PHYSICAL_ADDRESS {
    let mut p: vp::PHYSICAL_ADDRESS = unsafe { core::mem::zeroed() };
    p.QuadPart = lo as i64;
    p
}

/// The frame text-mode Setup draws for the mode now set: 32-bit pixels, red in bits 7:0, the board's word.
fn geometry(d: &DevExt) -> Geometry {
    Geometry { width: d.cur_width, height: d.cur_height, bytes_per_pixel: 4 }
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

/// What the video port's walk of the display node found: whether a node was there, and its parsed form.
struct Node {
    seen: bool,
    config: Option<odsy::display::Config>,
}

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
    let found = &mut *(ctx as *mut Node);
    found.seen = true;
    if found.config.is_none() {
        found.config = odsy::display::Config::parse(core::slice::from_raw_parts(data as *const u8, len as usize));
    }
    if found.config.is_some() { vp::NO_ERROR as i32 } else { vp::ERROR_INVALID_PARAMETER as i32 }
}

unsafe extern "C" fn find_adapter(e: vp::PVOID, _context: vp::PVOID, _args: vp::PWSTR, cfg: vp::PVIDEO_PORT_CONFIG_INFO, again: vp::PUCHAR) -> vp::VP_STATUS {
    *again = 0;
    let c = &mut *cfg;
    if (c.Length as usize) < size_of::<vp::VIDEO_PORT_CONFIG_INFO>() {
        return vp::ERROR_INVALID_PARAMETER as i32;
    }
    let mut node = Node { seen: false, config: None };
    vp::VideoPortGetDeviceData(e, vp::_VIDEO_DEVICE_DATA_TYPE_VpControllerData, Some(query_display), (&mut node as *mut Node).cast());
    let irq = node.config.as_ref().and_then(|c| c.irq);
    let shadow = node.config.as_ref().map_or(Shadow::NONE, |c| c.shadow);
    let staged = node.config.is_some() as u32;
    let found = match (node.config, node.seen) {
        (Some(c), _) => Found::Node(c),
        (None, true) => Found::Rejected,
        (None, false) => Found::Nothing,
    };
    // a node at a widget no host places the board at is not answered with a look at the Octane2's
    let Some(at) = found.base() else { return vp::ERROR_DEV_NOT_EXIST as i32 };
    let mut ranges: [vp::VIDEO_ACCESS_RANGE; 2] = core::mem::zeroed();
    ranges[0].RangeStart = phys(at);
    ranges[0].RangeLength = WINDOW_BYTES;
    ranges[0].RangeVisible = 1;
    // the shadow is optional: without one only the display driver DLL can draw
    let has_shadow = shadow.holds(firmware_geometry());
    ranges[1].RangeStart = phys(shadow.base);
    ranges[1].RangeLength = shadow.size;
    ranges[1].RangeVisible = 1;
    let status = vp::VideoPortVerifyAccessRanges(e, 1 + has_shadow as u32, ranges.as_mut_ptr());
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
    d.base = vp::VideoPortGetDeviceBase(e, ranges[0].RangeStart, ranges[0].RangeLength, 0).cast();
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
    d.irq_routed = 0;
    d.staged = staged;
    if let Some(irq) = irq {
        // the stage's allocation: route the five sources to it and take the video port's interrupt. No source is enabled yet
        // (nothing here services DMA, retrace or software sync), so the handler only answers for the flags source.
        odsy::intr::route(&mut bus, &win, &irq.route);
        c.BusInterruptLevel = irq.level;
        c.BusInterruptVector = irq.vector;
        d.irq_routed = 1;
    }
    set_firmware_mode(d);
    d.gdi = MaybeUninit::new(Gdi::new(Bus(Mapped(d.base)), Fifo::standard(win)));
    d.frame = MaybeUninit::new(Frame::new());
    if !d.frame.assume_init_mut().attach(e, shadow, firmware_geometry()) {
        return vp::ERROR_NOT_ENOUGH_MEMORY as i32;
    }
    vp::NO_ERROR as i32
}

/// One refresher tick, at DISPATCH_LEVEL.
unsafe extern "C" fn refresh_dpc(_dpc: *mut nk::KDPC, e: vp::PVOID, _a: vp::PVOID, _b: vp::PVOID) {
    let d = ext(e);
    let f = d.frame.assume_init_mut();
    f.tick_lock();
    f.tick(d.gdi.assume_init_mut());
    f.tick_unlock();
}

/// The HAL's hand-over for a bug check: the refresher stops, with no lock taken.
unsafe extern "C" fn reset_hw(e: vp::PVOID, _columns: u32, _rows: u32) -> vp::BOOLEAN {
    ext(e).frame.assume_init_mut().stop_now();
    0
}

fn firmware_geometry() -> Geometry {
    Geometry { width: WIDTH, height: HEIGHT, bytes_per_pixel: 4 }
}

fn set_firmware_mode(d: &mut DevExt) {
    d.cur_index = 0;
    d.cur_width = WIDTH;
    d.cur_height = HEIGHT;
    d.cur_hz = REFRESH_HZ;
}

unsafe extern "C" fn hw_interrupt(e: vp::PVOID) -> vp::BOOLEAN {
    let d = ext(e);
    let Some(lane) = odsy::gdi::lane_from_code(d.lane) else { return 0 };
    if d.irq_routed == 0 {
        return 0;
    }
    let mut bus = Bus(Mapped(d.base));
    let Some(pending) = odsy::intr::flags_interrupt(&mut bus, &Window { base: 0, lane }) else { return 0 };
    // the retune is two-wire traffic that polls for tens of milliseconds, so it runs from a DPC
    if pending & GEN_LOCK_FLAG != 0 && d.genlock_on != 0 {
        nk::KeInsertQueueDpc(d.genlock_dpc.as_mut_ptr(), ptr::null_mut(), ptr::null_mut());
    }
    1
}

/// The retune after a genlock event, at DISPATCH_LEVEL. A mode set in progress finishes with its own pass.
unsafe extern "C" fn genlock_dpc(_dpc: *mut nk::KDPC, e: vp::PVOID, _a: vp::PVOID, _b: vp::PVOID) {
    let d = ext(e);
    let Some(lane) = odsy::gdi::lane_from_code(d.lane) else { return };
    if d.genlock_on == 0 || d.setting != 0 {
        return;
    }
    let (mut bus, win) = (Bus(Mapped(d.base)), Window { base: 0, lane });
    let f = d.frame.assume_init_mut();
    f.tick_lock();
    d.genlock.assume_init_mut().service(&mut bus, &win, &mut TwoWire::option(win));
    f.tick_unlock();
}

/// One DWORD of the service's registry key, or `None` when it is absent or not four bytes.
unsafe fn registry_dword(e: vp::PVOID, name: &[u16]) -> Option<u32> {
    unsafe extern "C" fn take(_e: vp::PVOID, ctx: vp::PVOID, _name: vp::PWSTR, data: vp::PVOID, len: u32) -> vp::VP_STATUS {
        if len == 4 {
            *(ctx as *mut Option<u32>) = Some(ptr::read_unaligned(data as *const u32));
        }
        vp::NO_ERROR as i32
    }
    let mut v: Option<u32> = None;
    vp::VideoPortGetRegistryParameters(e, name.as_ptr() as vp::PWSTR, 0, Some(take), (&mut v as *mut Option<u32>).cast());
    v
}

unsafe extern "C" fn read_modes(_e: vp::PVOID, ctx: vp::PVOID, _name: vp::PWSTR, data: vp::PVOID, len: u32) -> vp::VP_STATUS {
    let visit = &mut *(ctx as *mut &mut dyn FnMut(&[u8]));
    visit(core::slice::from_raw_parts(data as *const u8, len as usize));
    vp::NO_ERROR as i32
}

/// Calls `each(k, mode)` for the k-th registry mode the board can be set to, in order. The value is only valid inside the call.
/// Nothing is read while the clock port cannot program the clock, because no mode could be set.
unsafe fn registry_modes(e: vp::PVOID, mut each: impl FnMut(u32, &Mode)) {
    if !<TwoWire as ClockPort>::PROGRAMMABLE {
        return;
    }
    let mut visit = |data: &[u8]| {
        let Ok(modes) = Modes::parse(data) else { return };
        let mut k = 0;
        for i in 0..modes.len() {
            if let Ok(m) = modes.get(i) {
                if m.check().is_ok() {
                    each(k, &m);
                    k += 1;
                }
            }
        }
    };
    let mut dyn_visit: &mut dyn FnMut(&[u8]) = &mut visit;
    vp::VideoPortGetRegistryParameters(e, MODES_VALUE.as_ptr() as vp::PWSTR, 0, Some(read_modes), (&mut dyn_visit as *mut &mut dyn FnMut(&[u8])).cast());
}

/// Sets registry mode `k` and records it as current; false when there is none or the board refused it.
unsafe fn set_registry_mode(e: vp::PVOID, k: u32) -> bool {
    let d = ext(e);
    let (base, lane) = (d.base, d.lane);
    let Some(lane) = odsy::gdi::lane_from_code(lane) else { return false };
    // locking to the genlock input needs the interrupt: without one the clock could never follow a lock change
    let external = registry_dword(e, &GENLOCK_VALUE) == Some(1);
    if external && d.irq_routed == 0 {
        return false;
    }
    // a board with the Dual Channel Display card loads the card's registers after the mode (odsy_LoadDCD2Regs)
    let dual = dual_channel_fitted(&mut Bus(Mapped(base)), &Window { base: 0, lane }, &mut TwoWire::option(Window { base: 0, lane }));
    let mut done = None;
    d.genlock_on = 0;
    d.setting = 1;
    registry_modes(e, |i, m| {
        if i == k {
            let mut bus = Bus(Mapped(base));
            let win = Window { base: 0, lane };
            // the strap's board revision picks the part (inferred); the card, found by its register 0, is loaded after it
            let part = if dual { ClockPart::Dcd2 } else { ClockPart::of_board(&mut bus, &win) };
            let mut clock = TwoWire::option(win);
            let sync = if external { Sync::External } else { Sync::Internal };
            if set_mode_sync(&mut bus, &win, m, part, &mut clock, sync).is_ok() {
                done = Some((m.width(), m.height(), m.hz));
                if let Some(mut g) = Genlock::for_mode(m, part).filter(|_| external) {
                    // a lock that came before the interrupt was enabled raises no event, so take the state once
                    g.service(&mut bus, &win, &mut clock);
                    d.genlock = MaybeUninit::new(g);
                    d.genlock_on = 1;
                }
            }
        }
    });
    d.setting = 0;
    let Some((w, h, hz)) = done else { return false };
    d.cur_index = k + 1;
    d.cur_width = w;
    d.cur_height = h;
    d.cur_hz = hz;
    true
}

/// The console driver's set-up words, once, over the state the firmware left.
unsafe extern "C" fn initialize(e: vp::PVOID) -> vp::BOOLEAN {
    let d = ext(e);
    d.frame.assume_init_mut().init(refresh_dpc, e);
    nk::KeInitializeDpc(d.genlock_dpc.as_mut_ptr(), Some(genlock_dpc), e);
    let Some(lane) = odsy::gdi::lane_from_code(d.lane) else { return 0 };
    let mut bus = Bus(Mapped(d.base));
    let win = Window { base: 0, lane };
    if d.staged != 0 {
        ucode::load_array(&mut bus, &win);
    }
    let mut fifo = Fifo::standard(win);
    setup::run(&mut bus, &win, &mut fifo).is_ok() as vp::BOOLEAN
}

fn mode_info(m: &mut vp::VIDEO_MODE_INFORMATION, index: u32, width: u32, height: u32, hz: u32) {
    m.Length = size_of::<vp::VIDEO_MODE_INFORMATION>() as u32;
    m.ModeIndex = index;
    m.VisScreenWidth = width;
    m.VisScreenHeight = height;
    m.ScreenStride = width * 4;
    m.NumberOfPlanes = 1;
    m.BitsPerPlane = 32;
    m.Frequency = hz;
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
    m.VideoMemoryBitmapWidth = width;
    m.VideoMemoryBitmapHeight = height;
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
                let mut count = 1;
                registry_modes(e, |_, _| count += 1);
                n.NumModes = count;
                n.ModeInformationLength = one as u32;
                sb.Information = size_of::<vp::VIDEO_NUM_MODES>() as u32;
                ok
            }
            None => too_small,
        },
        vp::K_IOCTL_VIDEO_QUERY_AVAIL_MODES => match out_buf::<vp::VIDEO_MODE_INFORMATION>(r) {
            Some(first) => {
                mode_info(first, 0, WIDTH, HEIGHT, REFRESH_HZ);
                let room = r.OutputBufferLength as usize / one;
                let base = first as *mut vp::VIDEO_MODE_INFORMATION;
                let mut written = 1;
                registry_modes(e, |k, m| {
                    if (k as usize) + 1 < room {
                        mode_info(&mut *base.add(k as usize + 1), k + 1, m.width(), m.height(), m.hz);
                        written += 1;
                    }
                });
                sb.Information = (written * one) as u32;
                ok
            }
            None => too_small,
        },
        vp::K_IOCTL_VIDEO_QUERY_CURRENT_MODE => match out_buf::<vp::VIDEO_MODE_INFORMATION>(r) {
            Some(m) if d.mode_set != 0 => {
                mode_info(m, d.cur_index, d.cur_width, d.cur_height, d.cur_hz);
                sb.Information = one as u32;
                ok
            }
            Some(_) => invalid,
            None => too_small,
        },
        // index 0 is the firmware's scan-out, which changes nothing on the board; the others are the registry's
        vp::K_IOCTL_VIDEO_SET_CURRENT_MODE => match in_buf::<vp::VIDEO_MODE>(r) {
            Some(m) if m.RequestedMode & keep == 0 => {
                set_firmware_mode(d);
                d.mode_set = 1;
                let geo = geometry(d);
                d.frame.assume_init_mut().mode_set(geo, m.RequestedMode & vp::VIDEO_MODE_NO_ZERO_MEMORY != 0);
                ok
            }
            Some(m) if set_registry_mode(e, (m.RequestedMode & keep) - 1) => {
                d.mode_set = 1;
                let geo = geometry(d);
                d.frame.assume_init_mut().mode_set(geo, m.RequestedMode & vp::VIDEO_MODE_NO_ZERO_MEMORY != 0);
                ok
            }
            Some(_) => invalid,
            None => too_small,
        },
        vp::K_IOCTL_VIDEO_RESET_DEVICE => {
            d.frame.assume_init_mut().stop();
            ok
        }
        // the refresher starts when a client takes the frame; none to give means the request is not implemented
        vp::K_IOCTL_VIDEO_MAP_VIDEO_MEMORY if d.mode_set != 0 => {
            let geo = geometry(d);
            d.frame.assume_init_mut().map_video_memory(e, r, sb, geo)
        }
        vp::K_IOCTL_VIDEO_UNMAP_VIDEO_MEMORY => d.frame.assume_init_mut().unmap_video_memory(e, r),
        // 32 bits a pixel: no colour map
        vp::K_IOCTL_VIDEO_SET_COLOR_REGISTERS => ok,
        // the display driver's console line is a bench aid: a ship miniport does not take it
        #[cfg(feature = "test-hooks")]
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
    // the video port calls this only when the display node's allocation gave an NT interrupt (find_adapter sets the level and vector)
    hw.HwInterrupt = Some(hw_interrupt);
    hw.HwStartIO = Some(start_io);
    hw.HwDeviceExtensionSize = size_of::<DevExt>() as u32;
    hw.HwResetHw = Some(reset_hw);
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
