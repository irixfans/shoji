//! VideoPort miniport for the Express (GR2) board of the Indy and Indigo2, under stock `videoprt.sys` with our `gr2.dll` as the
//! display driver. The board has no host-addressable pixels, so the DLL draws through the command FIFO and this driver finds the
//! board, answers the mode and palette requests and hands the DLL the register window. The chip logic is in `gr2`.
//!
//! A client that draws into memory (Setup's text mode) gets a shadow frame in the memory the firmware reserved, which a timer
//! pushes to the screen as runs; the refresher starts when a client maps the shadow, so the display DLL is never overdrawn.
//!
//! The HAL's text head starts the board before this driver loads (the reset it needs lives in the HAL), so a board that is not in
//! the console-microcode state is refused. This driver never resets or restarts the board.
#![no_std]
#![no_builtins]

use core::ffi::c_void;
use core::mem::{size_of, MaybeUninit};
use core::panic::PanicInfo;
use core::ptr;
use core::slice;

use cmd_core::Stall;
use gr2::display::{Config, Shadow, WINDOW_BYTES};
use gr2::fifo::Fifo;
use gr2::gdi::{Chip, RegsReply, IOCTL_REGS};
#[cfg(feature = "test-hooks")]
use gr2::gdi::IOCTL_SAY;
use gr2::loader::IOCTL_CHECK_UCODE;
use gr2::probe::{attach, probe_lane, Board};
use gr2::refresh::{Geometry, Refresher};
use gr2::timing::Rate;
use gr2::token::{color, recti2d};
use gr2::{palette, Lane, Window};
use gr2_defs::{ge7, hq2};
use mmio::Io;
use nt_bindings::kernel as nk;
use nt_bindings::videoport as vp;
use nt_mem as _;
use port_core::modes::Mode;
use port_core::nt::{avail_modes, current_mode, in_buf, num_modes, out_buf, requested_mode};
#[cfg(feature = "test-hooks")]
use port_core::nt::say;

mod modes;
mod ucode;
use modes::{MODE_60, MODE_72};

const GEO: Geometry = Geometry { width: 1280, height: 1024 };
/// One refresher tick and what it may do: scanning reads the shadow uncached and a push is a few FIFO stores a run.
const TICK_MS: i32 = 33;
const SCAN_BANDS: u32 = 8;
const PUSH_BANDS: u32 = 2;

extern "C" {
    fn HalDisplayString(s: *const u8);
}

/// The shared word the text start sets to 1 when the console microcode is running.
const CONSOLE_RUNNING: u32 = 1;

/// One line on the serial console when the board is found, for the boot check to wait on. It goes out before the video port hands
/// the display to the HAL: a later print would use up the HAL's take-back at a bug check.
unsafe fn announce() {
    HalDisplayString(b"gr2.sys: board found, 1280x1024x8\n\0".as_ptr());
}

/// The board through the mapping `VideoPortGetDeviceBase` made, uncached: the chip crate's "physical" addresses are kernel
/// addresses here.
struct Mapped;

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
    fn stall_us(&mut self, us: u32) {
        unsafe { vp::VideoPortStallExecution(us) }
    }
}

#[repr(C)]
pub struct DevExt {
    /// Guards `chip` and `refresher` against the refresher DPC, which share the FIFO with the mode and palette requests.
    lock: nk::KSPIN_LOCK,
    timer: nk::KTIMER,
    dpc: nk::KDPC,
    chip: MaybeUninit<Chip<Mapped>>,
    refresher: MaybeUninit<Refresher>,
    /// The shadow's physical base (0: the firmware left none), the refresher's mapping of it, and the pool copy of what was last
    /// pushed.
    shadow_phys: u32,
    shadow: *mut u32,
    copy: *mut u32,
    /// The refresher is armed: a client has mapped the shadow.
    running: bool,
    win: MaybeUninit<Window>,
    fifo: MaybeUninit<Fifo>,
    board: MaybeUninit<Board>,
    /// The monitor code picked the 72 Hz set.
    hz72: bool,
}

unsafe fn ext<'a>(p: vp::PVOID) -> &'a mut DevExt {
    &mut *(p as *mut DevExt)
}

fn mode_of(d: &DevExt) -> &'static Mode {
    if d.hz72 {
        &MODE_72
    } else {
        &MODE_60
    }
}

struct Found(Option<(Config, Shadow)>);

/// Called by the video port with the display controller node's configuration data: the registry's full resource descriptor,
/// whose device-specific block is the firmware stage's ([`gr2::display`]).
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
    if !id.is_null() && hal_display::node::names_another_board(slice::from_raw_parts(id as *const u8, id_len as usize), gr2::display::IDENTIFIER) {
        return vp::ERROR_INVALID_PARAMETER as i32;
    }
    let found = &mut *(ctx as *mut Found);
    if found.0.is_none() {
        found.0 = Config::parse_shadow(slice::from_raw_parts(data as *const u8, len as usize));
    }
    if found.0.is_some() {
        vp::NO_ERROR as i32
    } else {
        vp::ERROR_INVALID_PARAMETER as i32
    }
}

fn phys(lo: u32) -> vp::PHYSICAL_ADDRESS {
    let mut p: vp::PHYSICAL_ADDRESS = unsafe { core::mem::zeroed() };
    p.QuadPart = lo as i64;
    p
}

unsafe extern "C" fn find_adapter(e: vp::PVOID, _context: vp::PVOID, _args: vp::PWSTR, cfg: vp::PVIDEO_PORT_CONFIG_INFO, again: vp::PUCHAR) -> vp::VP_STATUS {
    *again = 0;
    let c = &mut *cfg;
    if (c.Length as usize) < size_of::<vp::VIDEO_PORT_CONFIG_INFO>() {
        return vp::ERROR_INVALID_PARAMETER as i32;
    }

    let mut found = Found(None);
    vp::VideoPortGetDeviceData(e, vp::_VIDEO_DEVICE_DATA_TYPE_VpControllerData, Some(query_display), (&mut found as *mut Found).cast());
    let Some((dc, sh)) = found.0 else { return vp::ERROR_DEV_NOT_EXIST as i32 };
    // the one mode this miniport knows
    if dc.width != MODE_60.width || dc.height != MODE_60.height {
        return vp::ERROR_DEV_NOT_EXIST as i32;
    }

    // the shadow is optional: without one only the display driver DLL can draw
    let has_shadow = GEO.valid() && sh.base % 4 == 0 && sh.size as usize >= GEO.bytes();
    let mut ranges: [vp::VIDEO_ACCESS_RANGE; 2] = core::mem::zeroed();
    ranges[0].RangeStart = phys(dc.base);
    ranges[0].RangeLength = WINDOW_BYTES;
    ranges[1].RangeStart = phys(sh.base);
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
    let mapped = vp::VideoPortGetDeviceBase(e, ranges[0].RangeStart, ranges[0].RangeLength, 0);
    if mapped.is_null() {
        return vp::ERROR_NOT_ENOUGH_MEMORY as i32;
    }
    let base = mapped as usize as u64;

    // nothing is written until the probe word reads back and the HAL's start has run
    let mut io = Mapped;
    let through = Window { base, lane: Lane::Through };
    if through.rd(&mut io, hq2::probe_word::OFFSET) != hq2::PROBE_WORD || through.rd(&mut io, ge7::ucode_ready::OFFSET) != CONSOLE_RUNNING {
        return vp::ERROR_DEV_NOT_EXIST as i32;
    }
    // the byte ports need the lane rule, and no rule that settles one stops the start (request GR2-9)
    let Some(lane) = probe_lane(base, &mut io) else { return vp::ERROR_DEV_NOT_EXIST as i32 };
    let win = Window { base, lane };
    let Ok(board) = attach(&win, &mut io) else { return vp::ERROR_DEV_NOT_EXIST as i32 };
    let Some(rate) = Rate::for_monitor(board.monitor) else { return vp::ERROR_DEV_NOT_EXIST as i32 };

    let d = ext(e);
    d.win = MaybeUninit::new(win);
    d.fifo = MaybeUninit::new(Fifo::new(base));
    d.chip = MaybeUninit::new(Chip::new(Mapped, win, &board));
    d.refresher = MaybeUninit::new(Refresher::new(GEO));
    d.board = MaybeUninit::new(board);
    if has_shadow {
        let shadow = vp::VideoPortGetDeviceBase(e, ranges[1].RangeStart, ranges[1].RangeLength, 0);
        let copy = nk::ExAllocatePool(nk::_POOL_TYPE_NonPagedPool, GEO.bytes() as u32);
        if shadow.is_null() || copy.is_null() {
            return vp::ERROR_NOT_ENOUGH_MEMORY as i32;
        }
        d.shadow_phys = sh.base;
        d.shadow = shadow.cast();
        d.copy = copy.cast();
    }
    d.hz72 = rate == Rate::Hz72;
    announce();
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
        d.refresher.assume_init_mut().run(d.chip.assume_init_mut(), d.shadow, d.copy, SCAN_BANDS, PUSH_BANDS);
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

/// Run `f` with the lock held: the refresher DPC shares the FIFO.
unsafe fn locked<R>(d: &mut DevExt, f: impl FnOnce(&mut DevExt) -> R) -> R {
    let old = nk::KeAcquireSpinLockRaiseToDpc(&mut d.lock);
    let r = f(d);
    nk::KeReleaseSpinLock(&mut d.lock, old);
    r
}

/// The HAL's hand-over for a bug check. The board is not taken back here: the HAL's text head restarts it, so this only stops the
/// refresher and reports that it did nothing else. Takes no lock.
unsafe extern "C" fn reset_hw(e: vp::PVOID, _columns: u32, _rows: u32) -> vp::BOOLEAN {
    ext(e).running = false;
    0
}

/// Clears the screen to colour 0 unless the caller keeps it. The board is already in the mode the HAL started it in.
unsafe fn set_mode(d: &mut DevExt, keep: bool) -> vp::VP_STATUS {
    if keep {
        return vp::NO_ERROR as i32;
    }
    let m = mode_of(d);
    let mut io = Mapped;
    let cmds = [color(0), recti2d(0, 0, (m.width - 1) as u16, (m.height - 1) as u16)];
    match d.fifo.assume_init_mut().send(&mut io, &cmds) {
        Ok(()) => vp::NO_ERROR as i32,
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
    let rgb = (0..n).map(|i| {
        let e = base.add(head + 4 * i);
        [e.read(), e.add(1).read(), e.add(2).read()]
    });
    match palette::load(d.win.assume_init_ref(), &mut Mapped, first, rgb) {
        Ok(()) => vp::NO_ERROR as i32,
        Err(_) => vp::ERROR_INVALID_PARAMETER as i32,
    }
}

unsafe extern "C" fn start_io(e: vp::PVOID, rp: vp::PVIDEO_REQUEST_PACKET) -> vp::BOOLEAN {
    let d = ext(e);
    let r = &*rp;
    let sb = &mut *r.StatusBlock;
    sb.Information = 0;
    let too_small = vp::ERROR_INSUFFICIENT_BUFFER as i32;
    let ok = vp::NO_ERROR as i32;
    let mode = mode_of(d);

    sb.Status = match r.IoControlCode {
        vp::K_IOCTL_VIDEO_QUERY_NUM_AVAIL_MODES => num_modes(r, slice::from_ref(mode)),
        vp::K_IOCTL_VIDEO_QUERY_AVAIL_MODES => avail_modes(r, slice::from_ref(mode)),
        vp::K_IOCTL_VIDEO_QUERY_CURRENT_MODE => current_mode(r, mode),
        vp::K_IOCTL_VIDEO_SET_CURRENT_MODE => match requested_mode(r, 1) {
            Ok(m) => {
                // a mode set clears the screen, so the shadow goes to colour 0 with it; zeroing a megabyte of uncached memory stays
                // outside the lock
                if !m.keep_memory && !d.shadow.is_null() {
                    vp::VideoPortZeroDeviceMemory(d.shadow.cast(), GEO.bytes() as u32);
                }
                locked(d, |d| {
                    d.refresher.assume_init_mut().invalidate();
                    set_mode(d, m.keep_memory)
                })
            }
            Err(st) => st,
        },
        vp::K_IOCTL_VIDEO_RESET_DEVICE => locked(d, |d| {
            disarm(d);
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
        // the client is done with the shadow, and the display driver may draw
        vp::K_IOCTL_VIDEO_UNMAP_VIDEO_MEMORY => match in_buf::<vp::VIDEO_MEMORY>(r) {
            Some(m) => {
                locked(d, |d| disarm(d));
                vp::VideoPortUnmapMemory(e, m.RequestedVirtualAddress, ptr::null_mut())
            }
            None => too_small,
        },
        #[cfg(feature = "test-hooks")]
        IOCTL_SAY => say(r),
        IOCTL_CHECK_UCODE => ucode::handle(r, sb),
        IOCTL_REGS => match out_buf::<RegsReply>(r) {
            Some(o) => {
                let win = d.win.assume_init_ref();
                *o = RegsReply::new(win.base as u32, win.lane);
                sb.Information = size_of::<RegsReply>() as u32;
                ok
            }
            None => too_small,
        },
        // none reported: gr2.dll programs VC1's cursor itself, and the engine draws the pointer when it declines
        vp::K_IOCTL_VIDEO_QUERY_POINTER_CAPABILITIES => match out_buf::<vp::VIDEO_POINTER_CAPABILITIES>(r) {
            Some(p) => {
                *p = core::mem::zeroed();
                sb.Information = size_of::<vp::VIDEO_POINTER_CAPABILITIES>() as u32;
                ok
            }
            None => too_small,
        },
        // the rest: the display driver uses its defaults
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
    assert!(size_of::<vp::VIDEO_ACCESS_RANGE>() == 16);
    assert!(size_of::<vp::VIDEO_NUM_MODES>() == 8);
    assert!(size_of::<vp::VIDEO_CLUT>() == 8);
    assert!(offset_of!(vp::VIDEO_CLUT, LookupTable) == 4);
    assert!(size_of::<vp::VIDEO_POINTER_CAPABILITIES>() == 20);
    // the resource list layout `gr2::display` reads
    assert!(size_of::<nk::CM_PARTIAL_RESOURCE_DESCRIPTOR>() == gr2::display::DESC);
    assert!(offset_of!(nk::CM_PARTIAL_RESOURCE_LIST, PartialDescriptors) == gr2::display::HEADER);
    assert!(offset_of!(nk::CM_FULL_RESOURCE_DESCRIPTOR, PartialResourceList) == gr2::display::FULL_PREFIX);
    assert!(nk::_CM_RESOURCE_TYPE_CmResourceTypeDeviceSpecific as u8 == gr2::display::TYPE_DEVICE_SPECIFIC);
};
