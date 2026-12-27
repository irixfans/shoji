//! VideoPort miniport for the InfiniteReality (KONA) pipe on an Onyx2's XIO widget, under stock `videoprt.sys` with our
//! `kona.dll` as the display driver. The pipe has no host-addressable pixels, so the DLL draws through the command
//! FIFO and this driver only finds the pipe, attaches to it, clears the screen and hands the DLL the register window and what
//! the attach found, and finishes the command it left open at a bug check. The chip logic is in `kona`. The window is reached through the KX window (the HAL and the firmware
//! stage do the same), since the HAL maps no XIO widget for a driver.
//!
//! A pipe whose firmware runs also gets the start-up packets here, with pinned memory for the event page and the contexts' save areas and
//! return pages, which `IOCTL_START` hands the display driver (it cannot allocate contiguous memory itself).
//!
//! A client that draws into memory (Setup's text mode) gets a shadow frame in the memory the firmware stage reserved, which a timer
//! pushes to the pipe as image writes; the refresher starts when a client maps the frame, so the display driver is never overdrawn.
#![no_std]
#![no_builtins]

use core::ffi::c_void;
use core::mem::{size_of, MaybeUninit};
use core::panic::PanicInfo;
use core::ptr;
use core::slice;

use cmd_core::Wait;
use gdi_core::stopblock::{self, Reply as StopReply, StopBlock, IOCTL_STOP_BLOCK};
use gdi_core::{Chip as _, Rect};
use kona::board::Kind;
use kona::display::Config;
use kona::gdi::{Chip, RegsReply, IOCTL_REGS};
use kona::hostmem::{self, IoSpace};
use kona::pool::{SlotInfo, StartReply, IOCTL_START, POOL};
#[cfg(feature = "test-hooks")]
use kona::gdi::IOCTL_SAY;
use kona::kx::Kx;
use kona::startup::Fail;
use kona::tokens::Mode as PixelMode;
use kona::Pipe;
use nt_bindings::kernel as nk;
use nt_bindings::videoport as vp;
use nt_mem as _;
use port_core::frame::Frame;
use port_core::nt::{avail_modes, current_mode, num_modes, out_buf, requested_mode};
use shadow_refresh::Geometry;
#[cfg(feature = "test-hooks")]
use port_core::nt::say;

mod fwfile;
mod modes;
use modes::MODES;

extern "C" {
    fn HalDisplayString(s: *const u8);
}

/// One line on the serial console once the pipe is attached, for the boot check to wait on. It goes out before the
/// video port hands the display to the HAL: a later print would use up the HAL's take-back at a bug check.
unsafe fn announce(widget: u32) {
    let mut line = *b"kona.sys: pipe at widget 00 attached, 1280x1024x32\n\0";
    line[25] = b'0' + (widget / 10 % 10) as u8;
    line[26] = b'0' + (widget % 10) as u8;
    HalDisplayString(line.as_ptr());
}

/// The serial line's account of why the pipe was refused, before the video port hands the display to the HAL.
unsafe fn log_refusal(widget: u32, e: kona::Error) {
    use kona::Error as E;
    let why: &[u8] = match e {
        E::NotKona(_) => b"identity register is not the pipe's",
        E::Classification(_) => b"classification word is not a display pipe's",
        E::SyncTimeout => b"engine sync probe timed out",
        E::MapRam(_) => b"map RAM test failed",
        E::Display(_) => b"display-ID load refused by the command FIFO",
    };
    let mut line = [0u8; 96];
    let head = b"kona.sys: error: pipe at widget 00: ";
    line[..head.len()].copy_from_slice(head);
    line[32] = b'0' + (widget / 10 % 10) as u8;
    line[33] = b'0' + (widget % 10) as u8;
    line[head.len()..head.len() + why.len()].copy_from_slice(why);
    line[head.len() + why.len()] = b'\n';
    HalDisplayString(line.as_ptr());
}

/// One serial line, assembled from parts that need no formatting machinery.
unsafe fn say_line(parts: &[&str]) {
    let mut line = [0u8; 128];
    let mut n = 0;
    for p in parts {
        for b in p.bytes() {
            if n < line.len() - 2 {
                line[n] = b;
                n += 1;
            }
        }
    }
    line[n] = b'\n';
    HalDisplayString(line.as_ptr());
}

fn kind_name(k: Kind) -> &'static str {
    match k {
        Kind::Unspecified => "not named by the attach reads",
        Kind::Reality => "Onyx2 Reality (board set 2)",
        Kind::Ir3 => "InfiniteReality3 (board set 5)",
        Kind::Ir4 => "InfiniteReality4 (board set 6)",
    }
}

/// What the firmware load left the pipe as.
#[derive(PartialEq)]
enum Loaded {
    /// The ARM runs: the start-up packets follow.
    Started,
    /// No files, or files the loader refused: the pipe keeps its textport.
    Textport,
    /// A read failed mid-load and the ARM is stalled.
    Failed,
}

/// Loads the firmware from the user's IRIX files, if the install has them. Absent or refused files leave the pipe in its
/// textport; a read that fails mid-load leaves the ARM stalled, so that one fails the adapter.
unsafe fn load_firmware(e: vp::PVOID, kx: &mut Kx, pipe: &Pipe) -> Loaded {
    use kona::fw::{Error, LoadError};
    let mut dir = [0u16; fwfile::DIR_MAX];
    let n = fwfile::directory(e, &mut dir);
    let mut files = match fwfile::Set::open(&dir[..n]) {
        Ok(f) => f,
        Err(f) => {
            say_line(&["kona.sys: firmware file ", f.name(), " not found, the pipe keeps its textport"]);
            return Loaded::Textport;
        }
    };
    match kona::fw::load(kx, pipe, &mut files, kona::fw::Options::default()) {
        Ok(()) => {
            say_line(&["kona.sys: firmware loaded, ARM started"]);
            Loaded::Started
        }
        Err(LoadError::Refused(er)) => {
            let (what, f) = match er {
                Error::Short(f) => ("is too short", Some(f)),
                Error::Header(f) => ("has a header the loader does not know", Some(f)),
                Error::Chunk(f) => ("has a malformed chunk list", Some(f)),
                Error::Read(f) => ("could not be read", Some(f)),
                Error::Layout => ("files do not fit the section directory", None),
            };
            say_line(&["kona.sys: error: firmware ", f.map_or("", |f| f.name()), if f.is_some() { " " } else { "" }, what, ", the pipe keeps its textport"]);
            Loaded::Textport
        }
        Err(LoadError::Aborted(_)) => {
            say_line(&["kona.sys: error: firmware read failed mid-load, the ARM is stalled"]);
            Loaded::Failed
        }
    }
}

/// Called once when the command FIFO stays full past the bound and the pipe is given up.
fn log_fifo_dead(_: usize) {
    unsafe { HalDisplayString(b"kona.sys: error: command FIFO still full after at least 60 s of stalls, drawing stopped\n\0".as_ptr()) }
}

/// 16 KiB pages of a context's memory: its 64 KiB save area and its return page.
const SAVE_PAGES: u32 = 4;
const CONTEXT_PAGES: u32 = SAVE_PAGES + 1;
/// The retry bound of the start-up's waits for the pipe's replies, and of its text channel.
const REPLY_WAIT: Wait = Wait { polls: 100_000, stall_us: 20 };
const TEXT_WAIT: Wait = Wait { polls: 2000, stall_us: 50 };

/// Pinned memory for the event page, the desktop's context and `POOL` GL contexts, in one contiguous block, and the record that names it
/// for the pipe: save areas through map RAM runs, the event page and return pages in the physical form. False: no memory or no map RAM.
unsafe fn alloc_contexts(d: &mut DevExt, pipe: &Pipe) -> bool {
    let pages = 1 + CONTEXT_PAGES * (1 + POOL as u32);
    let mut limit: nk::PHYSICAL_ADDRESS = core::mem::zeroed();
    limit.QuadPart = 0xffff_ffff;
    let raw = nk::MmAllocateContiguousMemory(hostmem::block_bytes(pages as u64 * hostmem::PAGE) as u32, limit) as *mut u8;
    if raw.is_null() {
        return false;
    }
    let skip = hostmem::align_offset(nk::MmGetPhysicalAddress(raw.cast()).QuadPart as u64);
    let (va, pa) = (raw.add(skip as usize), nk::MmGetPhysicalAddress(raw.cast()).QuadPart as u64 + skip);
    ptr::write_bytes(va, 0, (pages as u64 * hostmem::PAGE) as usize);
    let mut kx = Kx { stall, now_us: None };
    let event = hostmem::physical(pa);
    let mut slots = [SlotInfo::default(); 1 + POOL];
    for (i, info) in slots.iter_mut().enumerate() {
        let at = (1 + CONTEXT_PAGES * i as u32) as u64 * hostmem::PAGE;
        let Some(first) = d.space.alloc(SAVE_PAGES) else { return false };
        if !hostmem::map_run(&mut kx, pipe.base, &pipe.lanes, first, pa + at, SAVE_PAGES) {
            return false;
        }
        let save = hostmem::mapped(hostmem::pipe_addr(first, 0));
        let rdata_at = at + SAVE_PAGES as u64 * hostmem::PAGE;
        let rdata = hostmem::physical(pa + rdata_at);
        *info = SlotInfo {
            index: i as u32,
            save_hi: save.hi,
            save_lo: save.lo,
            rdata_hi: rdata.hi,
            rdata_lo: rdata.lo,
            save_va: va as usize + at as usize,
            rdata_va: va as usize + rdata_at as usize,
        };
    }
    d.start = StartReply { started: 0, board_set: 0, event_va: va as usize, event_hi: event.hi, event_lo: event.lo, desktop: slots[0], pool: [SlotInfo::default(); POOL] };
    d.start.pool.copy_from_slice(&slots[1..]);
    true
}

/// The start-up packets over a running ARM: the event page, the desktop's context, the board's configuration, the X server's tables and
/// the desktop's display ID painted over the screen. On success the record `IOCTL_START` answers says the pipe runs.
unsafe fn start_pipe(d: &mut DevExt) -> bool {
    let pipe = *d.pipe.assume_init_ref();
    if !alloc_contexts(d, &pipe) {
        say_line(&["kona.sys: error: no memory for the pipe's contexts"]);
        return false;
    }
    let mem = d.start.memory(pipe.lanes.lane);
    let m = &MODES[0];
    let mut chip = head(&pipe, d.stop).with_events(kona::startup::events(&mem, &pipe, REPLY_WAIT));
    let report = match kona::startup::run(&mut chip, &pipe, &mem, m.width, m.height, REPLY_WAIT, TEXT_WAIT) {
        Ok(r) => r,
        Err(f) => {
            let (Fail::Packet(step) | Fail::NoReply(step)) = f;
            say_line(&["kona.sys: error: start-up stopped at ", step]);
            return false;
        }
    };
    if kona::startup::paint_desktop(&mut chip, m.width, m.height).is_err() {
        say_line(&["kona.sys: error: the desktop's display ID was not painted"]);
        return false;
    }
    say_line(&["kona.sys: pipe configured, board ", kind_name(report.kind())]);
    d.start.started = 1;
    d.start.board_set = report.board_set;
    true
}

fn stall(us: u32) {
    unsafe { vp::VideoPortStallExecution(us) }
}

/// Each wait of the take-back at a bug check: stalls of a microsecond with no clock, so about this long. A wait that runs out
/// leaves the block dead and the HAL on its serial line.
const TAKE_BACK_BOUND_US: u64 = 1_000_000;

/// The frame text-mode Setup draws: the mode's pixels, 0x00RRGGBB words.
fn geometry() -> Geometry {
    let m = &MODES[0];
    Geometry { width: m.width, height: m.height, bytes_per_pixel: m.bits_per_pixel / 8 }
}

fn phys(lo: u32) -> vp::PHYSICAL_ADDRESS {
    let mut p: vp::PHYSICAL_ADDRESS = unsafe { core::mem::zeroed() };
    p.QuadPart = lo as i64;
    p
}

#[repr(C)]
pub struct DevExt {
    pipe: MaybeUninit<Pipe>,
    /// Setup's text-mode frame, which the stage reserved.
    frame: MaybeUninit<Frame>,
    /// Room for the STOP block, which must start 8-aligned for the accounting in its tail; the port promises 4.
    stop_mem: [u32; stopblock::BYTES / 4 + 1],
    /// The block inside `stop_mem`, null until the pipe attached.
    stop: *mut StopBlock,
    /// What `IOCTL_START` answers: zero until the firmware runs and the start-up packets went out.
    start: StartReply,
    /// Map RAM entries the contexts' save areas took.
    space: IoSpace<{ MAP_TEST_ENTRIES as usize / 64 }>,
}

/// The map RAM entries the attach tests: a full test of the 262144 takes minutes on QEMU's model, a bounded poll of KX accesses.
const MAP_TEST_ENTRIES: u32 = 4096;

unsafe fn ext<'a>(p: vp::PVOID) -> &'a mut DevExt {
    &mut *(p as *mut DevExt)
}

struct Found(Option<Config>);

/// Called by the video port with the display controller node's configuration data: the registry's full resource
/// descriptor, whose device-specific block is the firmware stage's ([`kona::display`]).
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
    if !id.is_null() && hal_display::node::names_another_board(slice::from_raw_parts(id as *const u8, id_len as usize), kona::display::IDENTIFIER) {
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
    let Some(dc) = found.0 else { return vp::ERROR_DEV_NOT_EXIST as i32 };
    let mode = &MODES[0];
    if dc.width != mode.width || dc.height != mode.height || dc.bits_per_pixel != mode.bits_per_pixel {
        return vp::ERROR_DEV_NOT_EXIST as i32;
    }
    // the shadow is optional: without one only the display driver DLL can draw
    if dc.shadow.holds(geometry()) {
        let mut range: vp::VIDEO_ACCESS_RANGE = core::mem::zeroed();
        range.RangeStart = phys(dc.shadow.base);
        range.RangeLength = dc.shadow.size;
        range.RangeVisible = 1;
        let status = vp::VideoPortVerifyAccessRanges(e, 1, &mut range);
        if status != vp::NO_ERROR as i32 {
            return status;
        }
    }
    // the stage attached to the pipe; do it again here, which checks the identity and the lane rule before anything is drawn
    let mut kx = Kx { stall, now_us: None };
    let wait = Wait { polls: 5000, stall_us: 1 };
    let pipe = match kona::bring_up(&mut kx, dc.base as u64, wait, 0, MAP_TEST_ENTRIES) {
        Ok(p) => p,
        Err(e) => {
            log_refusal(dc.widget, e);
            return vp::ERROR_DEV_NOT_EXIST as i32;
        }
    };

    // IRIX's own two reads name the product; a node that claims another is not this pipe's, so draw nothing on it
    let kind = kona::board::probe(&mut kx, &pipe);
    if !kona::board::node_agrees(dc.kind, kind) {
        say_line(&["kona.sys: error: the display node says ", kind_name(dc.kind), ", the pipe reads as ", kind_name(kind)]);
        return vp::ERROR_DEV_NOT_EXIST as i32;
    }
    say_line(&["kona.sys: board ", kind_name(kind)]);

    if let Err(e) = kona::attach::paint_display_id(&mut kx, &pipe, dc.width, dc.height) {
        log_refusal(dc.widget, kona::Error::Display(e));
        return vp::ERROR_DEV_NOT_EXIST as i32;
    }

    // last: a loaded ARM has no textport, so no textport token may follow
    let loaded = load_firmware(e, &mut kx, &pipe);
    if loaded == Loaded::Failed {
        return vp::ERROR_DEV_NOT_EXIST as i32;
    }

    c.NumEmulatorAccessEntries = 0;
    c.EmulatorAccessEntries = ptr::null_mut();
    c.EmulatorAccessEntriesContext = 0;
    c.HardwareStateSize = 0;
    c.VdmPhysicalVideoMemoryAddress.QuadPart = 0;
    c.VdmPhysicalVideoMemoryLength = 0;

    let d = ext(e);
    let at = (d.stop_mem.as_mut_ptr() as usize + 7) & !7;
    d.stop = at as *mut StopBlock;
    // no head ids are assigned yet
    d.stop.write(StopBlock { lane_rule: kona::display::lane_code(pipe.lanes.lane), ..StopBlock::new(0) });
    d.pipe = MaybeUninit::new(pipe);
    d.space = IoSpace::new(MAP_TEST_ENTRIES);
    d.frame = MaybeUninit::new(Frame::new());
    if !d.frame.assume_init_mut().attach(e, dc.shadow, geometry()) {
        return vp::ERROR_NOT_ENOUGH_MEMORY as i32;
    }
    // a pipe whose ARM runs gets the start-up packets now; one that failed them has no textport to fall back to
    if loaded == Loaded::Started && !start_pipe(d) {
        return vp::ERROR_DEV_NOT_EXIST as i32;
    }
    announce(dc.widget);
    vp::NO_ERROR as i32
}

unsafe extern "C" fn initialize(e: vp::PVOID) -> vp::BOOLEAN {
    ext(e).frame.assume_init_mut().init(refresh_dpc, e);
    1
}

/// A head over the pipe for the mode's pixels, with the STOP block keeping its accounting.
unsafe fn head(pipe: &Pipe, stop: *mut StopBlock) -> Chip<Kx> {
    let m = &MODES[0];
    Chip::new(Kx { stall, now_us: None }, pipe, PixelMode::Rgb24, m.width as i32, m.height as i32).on_dead(log_fifo_dead, 0).with_stop(stop)
}

/// One refresher tick, at DISPATCH_LEVEL.
unsafe extern "C" fn refresh_dpc(_dpc: *mut nk::KDPC, e: vp::PVOID, _a: vp::PVOID, _b: vp::PVOID) {
    let d = ext(e);
    let f = d.frame.assume_init_mut();
    f.tick_lock();
    f.tick(&mut head(d.pipe.assume_init_ref(), d.stop));
    f.tick_unlock();
}

/// The HAL's hand-over for a bug check: finishes the command kona.dll left open, or mops the pipe up if its count is lost. It
/// takes no lock and every wait is bounded. False: the pipe could not be taken back.
unsafe extern "C" fn reset_hw(e: vp::PVOID, _columns: u32, _rows: u32) -> vp::BOOLEAN {
    let d = ext(e);
    if d.stop.is_null() {
        return 0;
    }
    // no lock: a tick already queued finds the refresher stopped
    d.frame.assume_init_mut().stop_now();
    let mut kx = Kx { stall, now_us: None };
    kona::stop::take_back(&mut kx, d.pipe.assume_init_ref(), &mut *d.stop, TAKE_BACK_BOUND_US).is_ok() as vp::BOOLEAN
}

/// Unless the caller keeps the screen it is cleared to black, and so is the shadow, which is drawn again. The start-up packets went
/// out at attach (`start_pipe`) when the firmware loaded; a pipe without it stays in its power-up mode (K1).
unsafe fn set_mode(d: &mut DevExt, keep: bool) -> vp::VP_STATUS {
    d.frame.assume_init_mut().mode_set(geometry(), keep);
    if keep {
        return vp::NO_ERROR as i32;
    }
    let m = &MODES[0];
    // the tick draws through the same FIFO
    let old = d.frame.assume_init_mut().lock();
    let cleared = head(d.pipe.assume_init_ref(), d.stop).fill(Rect::new(0, 0, m.width as i32, m.height as i32), 0);
    d.frame.assume_init_mut().unlock(old);
    if cleared { vp::NO_ERROR as i32 } else { vp::ERROR_INVALID_PARAMETER as i32 }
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
        IOCTL_STOP_BLOCK => match out_buf::<StopReply>(r) {
            Some(o) => {
                *o = StopReply { addr: d.stop as u32, len: stopblock::BYTES as u32 };
                sb.Information = size_of::<StopReply>() as u32;
                ok
            }
            None => too_small,
        },
        IOCTL_REGS => match out_buf::<RegsReply>(r) {
            Some(o) => {
                *o = RegsReply::of(d.pipe.assume_init_ref());
                sb.Information = size_of::<RegsReply>() as u32;
                ok
            }
            None => too_small,
        },
        IOCTL_START => match out_buf::<StartReply>(r) {
            Some(o) => {
                *o = d.start;
                sb.Information = size_of::<StartReply>() as u32;
                ok
            }
            None => too_small,
        },
        // none reported: kona.dll draws the pointer into its mirror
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
    // the resource list layout `kona::display` reads
    assert!(size_of::<nk::CM_PARTIAL_RESOURCE_DESCRIPTOR>() == kona::display::DESC);
    assert!(offset_of!(nk::CM_PARTIAL_RESOURCE_LIST, PartialDescriptors) == kona::display::HEADER);
    assert!(offset_of!(nk::CM_FULL_RESOURCE_DESCRIPTOR, PartialResourceList) == kona::display::FULL_PREFIX);
    assert!(nk::_CM_RESOURCE_TYPE_CmResourceTypeDeviceSpecific as u8 == kona::display::TYPE_DEVICE_SPECIFIC);
};
