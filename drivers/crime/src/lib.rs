//! VideoPort miniport for the O2's CRM graphics (CRIME's rendering engine and GBE), run under stock `videoprt.sys` with our
//! `crime.dll` as the display driver. It sets the mode itself, 640x480 to 1280x1024 at 8, 16 and 32 bits, from the timing in
//! `gbe::mode`, in tiles of memory it allocates, and hands the display driver the engine window and those tiles. The
//! firmware's mode is kept only to put back for the HAL's text (`HwResetHw`). The tile list, the engine's tile table and the
//! GBE registers follow the byte-order rule read from the CRIME ID.
//!
//! A client that draws into a linear frame buffer instead (Setup's text mode, the stock `framebuf.dll`) is given the
//! firmware's shadow, which a timer pushes into the tiles; `crime.dll` never asks for it.
//!
//! Register use is backed by the crime repository's `devices/gbe/gbe.md` and `devices/re/de-2d-drawing.md` (see `gbe::mode`
//! and `crime::gdi`); the firmware's display block and the colour-map FIFO wait follow SGI's PROM bring-up as before.
#![no_std]
#![no_builtins]

use core::ffi::c_void;
use core::mem::size_of;
use core::panic::PanicInfo;
use core::ptr;
use core::slice;

#[cfg(feature = "test-hooks")]
use crime::probe;
use crime::gdi::{load_tile_table, PointerPlace, PointerShape, RegsReply, TileMem, IOCTL_FLUSH, IOCTL_POINTER_PLACE, IOCTL_POINTER_SHAPE, IOCTL_REGS, RE_BASE, RE_WINDOW, TEX_POOL_TILES};
#[cfg(feature = "test-hooks")]
use crime::gdi::{IOCTL_PROBE, IOCTL_SAY};
use crime::tri::load_depth_table;
use crime::nt_io::{Pool, Window};
use crime::refresh::{self, Refresher};
use crime::rule::{self, Rule};
use gbe::mode::{self, Depth, Mode, Regs, BOOT_MODE, MODE_COUNT, TILE_BYTES};
use nt_bindings::kernel as nk;
use nt_bindings::videoport as vp;
use nt_mem as _;

#[cfg(feature = "test-hooks")]
extern "C" {
    fn HalDisplayString(s: *const u8);
}

const REFRESH_HZ: u32 = 60;

/// One refresher tick: scanning reads the shadow uncached and a pushed band is doubleword stores into the tiles.
const TICK_MS: i32 = 33;
const SCAN_BANDS: u32 = 16;
const PUSH_BANDS: u32 = 4;

/// GBE's registers sit at 0x16000000 on the internal bus; the part used is the first megabyte. CRIME's own registers are
/// read once, for the byte-order rule, and the rendering engine's window follows at `RE_BASE`.
const GBE_BASE: u32 = 0x1600_0000;
const GBE_WINDOW: u32 = 0x10_0000;
const CRIME_WINDOW: u32 = 0x1000;
const CMAP: u32 = 0x50000;
const CMFIFO: u32 = 0x58000;
const CTRLSTAT: u32 = 0;
/// The colour-map FIFO's fill count is its low six bits.
const CMFIFO_FILL: u32 = 0x3f;

/// The three register windows the probe reads, by physical address.
#[cfg(feature = "test-hooks")]
struct Three([Window; 3]);

#[cfg(feature = "test-hooks")]
impl Three {
    fn at(&mut self, pa: u64) -> &mut Window {
        let i = if pa >= gbe::display::REGS as u64 { 2 } else if pa >= RE_BASE { 1 } else { 0 };
        &mut self.0[i]
    }
}

#[cfg(feature = "test-hooks")]
impl crime::Io for Three {
    fn io_read(&mut self, pa: u64, bytes: u8) -> u64 {
        self.at(pa).io_read(pa, bytes)
    }
    fn io_write(&mut self, pa: u64, bytes: u8, v: u64) {
        self.at(pa).io_write(pa, bytes, v)
    }
    fn sync(&mut self) {}
}

const fn most_tiles() -> u32 {
    let (mut i, mut most) = (0, 0);
    while i < MODE_COUNT {
        let t = mode::mode(i).tile_count();
        if t > most {
            most = t;
        }
        i += 1;
    }
    most
}

/// A mode's depth buffer, 32 bits a pixel in tiles of 128 by 128 whatever the colour depth: its grid of tiles.
const fn depth_grid(i: usize) -> (u32, u32) {
    let f = mode::mode(i).format;
    ((f.width + 127) / 128, (f.height + 127) / 128)
}

const fn most_depth_tiles() -> u32 {
    let (mut i, mut most) = (0, 0);
    while i < MODE_COUNT {
        let (a, r) = depth_grid(i);
        if a * r > most {
            most = a * r;
        }
        i += 1;
    }
    most
}

/// The tile list, then the largest mode's tiles, the largest depth buffer's (80 for 1280 x 1024), the texture area and a tile
/// of slack to align the pool to 64 KiB.
const POOL_TILES: u32 = 1 + most_tiles() + most_depth_tiles() + TEX_POOL_TILES;
const POOL_BYTES: u32 = (POOL_TILES + 1) * TILE_BYTES;
/// The largest mode's mirror: what GDI draws on, in memory the engine reads by DMA.
const MIRROR_BYTES: u32 = most_mirror_bytes();

const fn most_mirror_bytes() -> u32 {
    let (mut i, mut most) = (0, 0);
    while i < MODE_COUNT {
        let m = mode::mode(i);
        let b = m.format.width * m.format.height * m.depth.bytes();
        if b > most {
            most = b;
        }
        i += 1;
    }
    most
}

/// GBE reads tile numbers of 13 bits: memory below 512 MiB.
const POOL_LIMIT: u32 = 0x1fff_ffff;

#[repr(C)]
pub struct DevExt {
    /// Guards the tiles, `mode` and `refresher` against the refresher DPC.
    lock: nk::KSPIN_LOCK,
    timer: nk::KTIMER,
    dpc: nk::KDPC,
    refresher: Refresher,
    gbe: *mut u8,
    crime: *mut u8,
    engine: *mut u8,
    /// The pool's uncached mapping, 64 KiB aligned: the tile list in its first tile, the tiles after it.
    pool: *mut u8,
    pool_phys: u32,
    /// The mirror: contiguous cached memory the display driver draws on, and its physical address.
    mirror: *mut u8,
    mirror_phys: u32,
    rule: u32,
    /// The mode set, an index of `gbe::mode::mode`, or `u32::MAX`.
    mode: u32,
    /// What the firmware left, to put back for the HAL's text.
    boot: Option<gbe::Config>,
    /// The firmware's shadow (none without a display block): its physical base and length, the refresher's mapping of it,
    /// and the pool copy of what was last pushed.
    shadow_phys: u32,
    shadow_bytes: u32,
    shadow: *mut u32,
    copy: *mut u32,
    /// The refresher is armed: a client has mapped the shadow.
    running: bool,
    /// The hardware pointer, kept to put back after a mode set (all zero is a cursor with nothing loaded).
    pointer: gbe::cursor::Cursor,
}

unsafe fn ext<'a>(p: vp::PVOID) -> &'a mut DevExt {
    &mut *(p as *mut DevExt)
}

fn phys(lo: u32) -> vp::PHYSICAL_ADDRESS {
    let mut p: vp::PHYSICAL_ADDRESS = unsafe { core::mem::zeroed() };
    p.QuadPart = lo as i64;
    p
}

struct Found(Option<gbe::Config>);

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
        found.0 = gbe::parse(slice::from_raw_parts(data as *const u8, len as usize));
    }
    if found.0.is_some() {
        vp::NO_ERROR as i32
    } else {
        vp::ERROR_INVALID_PARAMETER as i32
    }
}

/// GBE's registers behind CRIME's byte-order rule.
struct Gbe {
    w: Window,
    rule: Rule,
}

impl Regs for Gbe {
    fn wr(&mut self, off: u32, v: u32) {
        self.rule.write32(&mut self.w, (GBE_BASE + off) as u64, v)
    }
    fn rd(&mut self, off: u32) -> u32 {
        self.rule.read32(&mut self.w, (GBE_BASE + off) as u64)
    }
    fn stall_us(&mut self, mut us: u32) {
        // the video port stalls for short times only
        while us > 0 {
            let n = us.min(50);
            unsafe { vp::VideoPortStallExecution(n) };
            us -= n;
        }
    }
}

impl DevExt {
    fn rule(&self) -> Rule {
        if self.rule == 1 {
            Rule::PassThrough
        } else {
            Rule::Reversed
        }
    }

    fn gbe(&self) -> Gbe {
        Gbe { w: Window { va: self.gbe, pa_base: GBE_BASE as u64 }, rule: self.rule() }
    }

    fn tile_phys(&self, i: u32) -> u32 {
        self.pool_phys + (1 + i) * TILE_BYTES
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

    // the firmware's display block names the mode to put back; its absence only costs that
    let mut found = Found(None);
    vp::VideoPortGetDeviceData(e, vp::_VIDEO_DEVICE_DATA_TYPE_VpControllerData, Some(query_display), (&mut found as *mut Found).cast());

    let boot = found.0.filter(|c| c.supported());
    let mut ranges: [vp::VIDEO_ACCESS_RANGE; 4] = core::mem::zeroed();
    ranges[0].RangeStart = phys(GBE_BASE);
    ranges[0].RangeLength = GBE_WINDOW;
    ranges[1].RangeStart = phys(crime::BASE as u32);
    ranges[1].RangeLength = CRIME_WINDOW;
    ranges[2].RangeStart = phys(RE_BASE as u32);
    ranges[2].RangeLength = RE_WINDOW;
    if let Some(b) = boot {
        ranges[3].RangeStart = phys(b.shadow_base);
        ranges[3].RangeLength = b.frame_bytes() as u32;
    }
    for r in ranges.iter_mut() {
        r.RangeVisible = 1;
    }
    let status = vp::VideoPortVerifyAccessRanges(e, if boot.is_some() { 4 } else { 3 }, ranges.as_mut_ptr());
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
    d.gbe = vp::VideoPortGetDeviceBase(e, ranges[0].RangeStart, ranges[0].RangeLength, 0).cast();
    d.crime = vp::VideoPortGetDeviceBase(e, ranges[1].RangeStart, ranges[1].RangeLength, 0).cast();
    d.engine = vp::VideoPortGetDeviceBase(e, ranges[2].RangeStart, ranges[2].RangeLength, 0).cast();
    if d.gbe.is_null() || d.crime.is_null() || d.engine.is_null() {
        return vp::ERROR_NOT_ENOUGH_MEMORY as i32;
    }
    // CRIME's byte-order rule, from its ID; a window that matches neither rule is a chip this driver does not know
    let mut w = Window { va: d.crime, pa_base: crime::BASE };
    match rule::init_at(&mut w, crime::BASE) {
        Ok(r) => d.rule = (r == Rule::PassThrough) as u32,
        Err(_) => return vp::ERROR_DEV_NOT_EXIST as i32,
    }
    d.boot = boot;
    if !alloc_pool(e, d) || !alloc_mirror(d) {
        return vp::ERROR_NOT_ENOUGH_MEMORY as i32;
    }
    if boot.is_some() {
        let shadow = vp::VideoPortGetDeviceBase(e, ranges[3].RangeStart, ranges[3].RangeLength, 0);
        let copy = nk::ExAllocatePool(nk::_POOL_TYPE_NonPagedPool, ranges[3].RangeLength);
        if shadow.is_null() || copy.is_null() {
            return vp::ERROR_NOT_ENOUGH_MEMORY as i32;
        }
        d.shadow_phys = ranges[3].RangeStart.QuadPart as u32;
        d.shadow_bytes = ranges[3].RangeLength;
        d.shadow = shadow.cast();
        d.copy = copy.cast();
    }
    d.mode = u32::MAX;
    vp::NO_ERROR as i32
}

/// The tile list and every tile of the largest mode, in contiguous memory, 64 KiB aligned. The memory is written back
/// from the CPU's cache once and then reached only through an uncached mapping, so no dirty line lands on a tile later.
unsafe fn alloc_pool(e: vp::PVOID, d: &mut DevExt) -> bool {
    let mut limit: nk::PHYSICAL_ADDRESS = core::mem::zeroed();
    limit.QuadPart = POOL_LIMIT as i64;
    let va = nk::MmAllocateContiguousMemory(POOL_BYTES, limit);
    if va.is_null() {
        return false;
    }
    let mdl = nk::IoAllocateMdl(va, POOL_BYTES, 0, 0, ptr::null_mut());
    if mdl.is_null() {
        return false;
    }
    nk::MmBuildMdlForNonPagedPool(mdl);
    nk::KeFlushIoBuffers(mdl, 0, 1);
    let at = nk::MmGetPhysicalAddress(va).QuadPart as u32;
    let aligned = (at + TILE_BYTES - 1) & !(TILE_BYTES - 1);
    let pool = vp::VideoPortGetDeviceBase(e, phys(aligned), POOL_BYTES - TILE_BYTES, 0);
    if pool.is_null() {
        return false;
    }
    d.pool = pool.cast();
    d.pool_phys = aligned;
    true
}

/// Contiguous memory below the engine's reach, left cached: GDI draws on it at cache speed, `IOCTL_FLUSH` writes the rows
/// a push reads back from the cache first. The mirror is only ever reached by the CPU through this one mapping.
unsafe fn alloc_mirror(d: &mut DevExt) -> bool {
    let mut limit: nk::PHYSICAL_ADDRESS = core::mem::zeroed();
    limit.QuadPart = POOL_LIMIT as i64;
    let va = nk::MmAllocateContiguousMemory(MIRROR_BYTES, limit);
    if va.is_null() {
        return false;
    }
    d.mirror = va.cast();
    d.mirror_phys = nk::MmGetPhysicalAddress(va).QuadPart as u32;
    true
}

/// Writes `len` bytes at `off` of the mirror back from the CPU's cache, the transfer's read of host memory (`HalFlushIoBuffers`).
unsafe fn flush_mirror(d: &DevExt, off: u32, len: u32) -> bool {
    if len == 0 || off as u64 + len as u64 > MIRROR_BYTES as u64 {
        return false;
    }
    let mdl = nk::IoAllocateMdl(d.mirror.add(off as usize).cast(), len, 0, 0, ptr::null_mut());
    if mdl.is_null() {
        return false;
    }
    nk::MmBuildMdlForNonPagedPool(mdl);
    nk::KeFlushIoBuffers(mdl, 0, 1);
    nk::IoFreeMdl(mdl);
    true
}

/// The byte-rule probe's readings (`crime::probe`): the ID's two words, the engine status word, GBE's ID and the verdict
/// (0 none, 1 pass-through, 2 reversed). Only the diagnostic request runs it: start-up reads the CRIME ID and nothing else.
#[cfg(feature = "test-hooks")]
unsafe fn run_probe(d: &DevExt) -> [u32; 5] {
    let mut three = Three([Window { va: d.crime, pa_base: crime::BASE }, Window { va: d.engine, pa_base: RE_BASE }, Window { va: d.gbe, pa_base: gbe::display::REGS as u64 }]);
    let pr = probe::run(&mut three, crime::BASE, RE_BASE, gbe::display::REGS as u64);
    let verdict = match pr.rule() {
        Some(Rule::PassThrough) => 1,
        Some(Rule::Reversed) => 2,
        None => 0,
    };
    [pr.id as u32, (pr.id >> 32) as u32, pr.status, pr.gbe, verdict]
}

unsafe extern "C" fn initialize(e: vp::PVOID) -> vp::BOOLEAN {
    let d = ext(e);
    nk::KeInitializeSpinLock(&mut d.lock);
    nk::KeInitializeTimerEx(&mut d.timer, nk::_TIMER_TYPE_NotificationTimer);
    nk::KeInitializeDpc(&mut d.dpc, Some(refresh_dpc), e);
    1
}

/// Can the shadow stand for the mode set: 8 bits a pixel and a frame that fits the firmware's.
fn shadow_serves(d: &DevExt) -> bool {
    !d.shadow.is_null() && d.mode < MODE_COUNT as u32 && {
        let m = mode::mode(d.mode as usize);
        refresh::serves(&m) && m.format.width * m.format.height <= d.shadow_bytes
    }
}

/// One refresher tick, at DISPATCH_LEVEL.
unsafe extern "C" fn refresh_dpc(_dpc: *mut nk::KDPC, e: vp::PVOID, _a: vp::PVOID, _b: vp::PVOID) {
    let d = ext(e);
    nk::KeAcquireSpinLockAtDpcLevel(&mut d.lock);
    if d.running && shadow_serves(d) {
        let (m, rule) = (mode::mode(d.mode as usize), d.rule());
        let mut tiles = Pool(d.pool.add(TILE_BYTES as usize));
        d.refresher.run(&m, rule, &mut tiles, d.shadow, d.copy, SCAN_BANDS, PUSH_BANDS);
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

/// Run `f` with the lock held: the refresher DPC shares the tiles.
unsafe fn locked<R>(d: &mut DevExt, f: impl FnOnce(&mut DevExt) -> R) -> R {
    let old = nk::KeAcquireSpinLockRaiseToDpc(&mut d.lock);
    let r = f(d);
    nk::KeReleaseSpinLock(&mut d.lock, old);
    r
}

/// The HAL's hand-over for a bug check, and its first `HalDisplayString`: put the firmware's mode back, so the HAL's text
/// draws where the display scans. Stops the refresher; takes no lock and waits for nothing but the clock and the beam.
unsafe extern "C" fn reset_hw(e: vp::PVOID, _columns: u32, _rows: u32) -> vp::BOOLEAN {
    let d = ext(e);
    d.running = false;
    let Some(boot) = d.boot else { return 1 };
    let mut g = d.gbe();
    mode::program(&mut g, &mode::mode(BOOT_MODE), boot.list);
    d.mode = u32::MAX;
    1
}

fn mode_info(m: &mut vp::VIDEO_MODE_INFORMATION, i: u32) {
    let md = mode::mode(i as usize);
    let (w, h, bits) = (md.format.width, md.format.height, md.depth.bits());
    m.Length = size_of::<vp::VIDEO_MODE_INFORMATION>() as u32;
    m.ModeIndex = i;
    m.VisScreenWidth = w;
    m.VisScreenHeight = h;
    m.ScreenStride = w * md.depth.bytes();
    m.NumberOfPlanes = 1;
    m.BitsPerPlane = bits;
    m.Frequency = REFRESH_HZ;
    // a 4:3 tube of about 17 inches, a 5:4 one at 1280 by 1024
    m.XMillimeter = 320;
    m.YMillimeter = if w * 3 == h * 4 { 240 } else { 256 };
    m.AttributeFlags = vp::VIDEO_MODE_COLOR | vp::VIDEO_MODE_GRAPHICS | vp::VIDEO_MODE_NO_OFF_SCREEN;
    // the display reads 5-5-5 halfwords, and bytes red, green, blue at increasing addresses, which a little-endian mirror
    // holds as the masks below
    let (rm, gm, bm, rb, gb, bb) = match md.depth {
        Depth::Bits8 => (0, 0, 0, 8, 8, 8),
        Depth::Bits16 => (0x7c00, 0x03e0, 0x001f, 5, 5, 5),
        Depth::Bits32 => (0x0000_00ff, 0x0000_ff00, 0x00ff_0000, 8, 8, 8),
    };
    m.NumberRedBits = rb;
    m.NumberGreenBits = gb;
    m.NumberBlueBits = bb;
    m.RedMask = rm;
    m.GreenMask = gm;
    m.BlueMask = bm;
    if md.depth == Depth::Bits8 {
        m.AttributeFlags |= vp::VIDEO_MODE_PALETTE_DRIVEN | vp::VIDEO_MODE_MANAGED_PALETTE;
    }
    m.VideoMemoryBitmapWidth = w;
    m.VideoMemoryBitmapHeight = h;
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
                n.NumModes = MODE_COUNT as u32;
                n.ModeInformationLength = one as u32;
                sb.Information = size_of::<vp::VIDEO_NUM_MODES>() as u32;
                ok
            }
            None => too_small,
        },
        vp::K_IOCTL_VIDEO_QUERY_AVAIL_MODES if r.OutputBufferLength as usize >= one * MODE_COUNT && !r.OutputBuffer.is_null() => {
            for i in 0..MODE_COUNT {
                mode_info(&mut *(r.OutputBuffer as *mut u8).add(i * one).cast::<vp::VIDEO_MODE_INFORMATION>(), i as u32);
            }
            sb.Information = (one * MODE_COUNT) as u32;
            ok
        }
        vp::K_IOCTL_VIDEO_QUERY_AVAIL_MODES => too_small,
        vp::K_IOCTL_VIDEO_QUERY_CURRENT_MODE => match out_buf::<vp::VIDEO_MODE_INFORMATION>(r) {
            Some(m) if d.mode < MODE_COUNT as u32 => {
                mode_info(m, d.mode);
                sb.Information = one as u32;
                ok
            }
            Some(_) => invalid,
            None => too_small,
        },
        vp::K_IOCTL_VIDEO_SET_CURRENT_MODE => match in_buf::<vp::VIDEO_MODE>(r) {
            Some(m) if m.RequestedMode & keep < MODE_COUNT as u32 => {
                // zeroing the shadow stays outside the lock
                if m.RequestedMode & vp::VIDEO_MODE_NO_ZERO_MEMORY == 0 && !d.shadow.is_null() {
                    vp::VideoPortZeroDeviceMemory(d.shadow.cast(), d.shadow_bytes);
                }
                locked(d, |d| set_mode(d, m.RequestedMode & keep))
            }
            Some(_) => invalid,
            None => too_small,
        },
        vp::K_IOCTL_VIDEO_RESET_DEVICE => locked(d, |d| {
            disarm(d);
            ok
        }),
        vp::K_IOCTL_VIDEO_SET_COLOR_REGISTERS => set_colors(d, r),
        // the refresher starts when a client takes the shadow, so a display driver that draws itself is never overdrawn
        vp::K_IOCTL_VIDEO_MAP_VIDEO_MEMORY => match (in_buf::<vp::VIDEO_MEMORY>(r), out_buf::<vp::VIDEO_MEMORY_INFORMATION>(r)) {
            _ if !shadow_serves(d) => vp::ERROR_INVALID_FUNCTION as i32,
            (Some(req), Some(out)) => {
                let m = mode::mode(d.mode as usize);
                let mut len = m.format.width * m.format.height;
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
                        d.refresher.invalidate();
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
        // the display driver's console line and the byte-rule probe are bench aids: a ship miniport takes neither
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
            Some(o) if d.mode < MODE_COUNT as u32 => {
                *o = RegsReply {
                    engine: d.engine as u32,
                    tiles: d.pool.add(TILE_BYTES as usize) as u32,
                    mode: d.mode,
                    rule: d.rule,
                    mirror: d.mirror as u32,
                    mirror_phys: d.mirror_phys,
                    depth_first: most_tiles(),
                    tiles_phys: d.tile_phys(0),
                    tex_first: most_tiles() + most_depth_tiles(),
                    tex_count: TEX_POOL_TILES,
                };
                sb.Information = size_of::<RegsReply>() as u32;
                ok
            }
            Some(_) => invalid,
            None => too_small,
        },
        #[cfg(feature = "test-hooks")]
        IOCTL_PROBE => match out_buf::<[u32; 5]>(r) {
            Some(o) => {
                *o = run_probe(d);
                sb.Information = size_of::<[u32; 5]>() as u32;
                ok
            }
            None => too_small,
        },
        IOCTL_FLUSH => match in_buf::<[u32; 2]>(r) {
            Some(&[off, len]) if flush_mirror(d, off, len) => ok,
            Some(_) => invalid,
            None => too_small,
        },
        // the display driver programs the cursor through the private requests above; stock videoprt pointer requests stay unanswered
        IOCTL_POINTER_SHAPE => match in_buf::<PointerShape>(r) {
            Some(s) if d.mode < MODE_COUNT as u32 => {
                locked(d, |d| {
                    let mut g = d.gbe();
                    d.pointer.load(&mut g, &s.glyph, s.place.pos());
                });
                ok
            }
            Some(_) => invalid,
            None => too_small,
        },
        IOCTL_POINTER_PLACE => match in_buf::<PointerPlace>(r) {
            Some(p) if d.mode < MODE_COUNT as u32 => {
                locked(d, |d| {
                    let mut g = d.gbe();
                    d.pointer.place(&mut g, p.pos());
                });
                ok
            }
            Some(_) => invalid,
            None => too_small,
        },
        // none reported: the pointer is not the video port's
        vp::K_IOCTL_VIDEO_QUERY_POINTER_CAPABILITIES => match out_buf::<vp::VIDEO_POINTER_CAPABILITIES>(r) {
            Some(p) => {
                *p = core::mem::zeroed();
                sb.Information = size_of::<vp::VIDEO_POINTER_CAPABILITIES>() as u32;
                ok
            }
            None => too_small,
        },
        // colour capabilities and the rest
        _ => vp::ERROR_INVALID_FUNCTION as i32,
    };
    1
}

/// Builds the tile list in the pool's first tile and the engine's tile table, then sets the mode. The caller holds the lock.
unsafe fn set_mode(d: &mut DevExt, i: u32) -> vp::VP_STATUS {
    let m: Mode = mode::mode(i as usize);
    let rule = d.rule();
    let mut pool = Pool(d.pool);
    // 16-bit big-endian tile numbers in raster order, four to a doubleword
    let count = m.tile_count();
    for g in 0..count.div_ceil(4) {
        let mut b = [0u8; 8];
        for k in 0..4 {
            let t = 4 * g + k;
            if t < count {
                b[2 * k as usize..2 * k as usize + 2].copy_from_slice(&((d.tile_phys(t) >> 16) as u16).to_be_bytes());
            }
        }
        let (at, v) = rule.ram_store(8 * g as usize, &b);
        pool.store(at, 8, v);
    }
    let mut g = d.gbe();
    mode::program(&mut g, &m, d.pool_phys);
    d.pointer.restore(&mut g);
    let mut re = Window { va: d.engine, pa_base: RE_BASE };
    load_tile_table(&mut re, rule, &m, |t| d.tile_phys(t));
    // group C holds the depth tiles after the colour pool's (software expectation: the shipped GL driver asks the kernel for slot 2; crime 2698e9eb)
    let (across, rows) = depth_grid(i as usize);
    let fits = load_depth_table(&mut re, rule, across, rows, |t| d.tile_phys(most_tiles() + t));
    debug_assert!(fits, "the depth grid fits the 16 by 16 table in every mode");
    d.mode = i;
    // a mode set under a mapped shadow loses the screen, so the shadow goes up again
    d.refresher.invalidate();
    vp::NO_ERROR as i32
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
    // only the 8-bit modes have a colour map to load
    if d.mode >= MODE_COUNT as u32 || mode::mode(d.mode as usize).depth != Depth::Bits8 {
        return vp::NO_ERROR as i32;
    }
    let mut g = d.gbe();
    for i in 0..n {
        let e = base.add(head + 4 * i);
        // the PROM waits for the FIFO to drain (revision below 2, CTRLSTAT bits 3:0) or to fill (later); a bounded wait keeps
        // a stuck FIFO from hanging the system
        let want = if g.rd(CTRLSTAT) & 0xf < 2 { 0 } else { CMFIFO_FILL };
        let mut spins = 0;
        while g.rd(CMFIFO) & CMFIFO_FILL != want && spins < 1000 {
            g.stall_us(10);
            spins += 1;
        }
        g.wr(CMAP + 4 * (first + i) as u32, gbe::cmap_entry(e.read(), e.add(1).read(), e.add(2).read()));
    }
    vp::NO_ERROR as i32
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
    assert!(size_of::<nk::KDPC>() == 32);
    assert!(size_of::<nk::KTIMER>() == 40);
    assert!(size_of::<nk::KSPIN_LOCK>() == 4);
    assert!(size_of::<vp::VIDEO_NUM_MODES>() == 8);
    assert!(size_of::<vp::VIDEO_CLUT>() == 8);
    assert!(offset_of!(vp::VIDEO_CLUT, LookupTable) == 4);
    assert!(size_of::<vp::VIDEO_POINTER_CAPABILITIES>() == 20);
    assert!(size_of::<PointerShape>() == 8 + 4 * gbe::cursor::GLYPH_WORDS);
    assert!(size_of::<PointerPlace>() == 8);
    assert!(size_of::<vp::VIDEO_MEMORY>() == 4);
    // the resource list layout `gbe::parse` reads
    assert!(size_of::<nk::CM_PARTIAL_RESOURCE_DESCRIPTOR>() == gbe::DESC);
    assert!(offset_of!(nk::CM_PARTIAL_RESOURCE_LIST, PartialDescriptors) == gbe::HEADER);
    assert!(offset_of!(nk::CM_FULL_RESOURCE_DESCRIPTOR, PartialResourceList) == gbe::FULL_PREFIX);
    assert!(nk::_CM_RESOURCE_TYPE_CmResourceTypeDeviceSpecific as u8 == gbe::TYPE_DEVICE_SPECIFIC);
};
