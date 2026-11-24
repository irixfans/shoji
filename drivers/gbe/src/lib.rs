//! VideoPort miniport for the O2's GBE, run under stock `videoprt.sys` and `framebuf.dll`.
//!
//! `framebuf.dll` draws into one linear buffer and reports nothing about what it touched, and
//! GBE scans 64 KiB tiles. The miniport presents a linear shadow in the memory the firmware
//! reserved and a DPC timer copies the bands that changed into the tiles. The firmware leaves the
//! mode running; the miniport loads the palette and the window mode. Glue and refresher timer as
//! in `drivers/newport`; the display logic is in `gbe`.
//!
//! Register use is backed by SGI's PROM bring-up (shipped 4.18 `firmware`, reproduced in
//! `windo2/prom/firmware/src/gbe_display.rs`): the window-mode registers set to 3, the display ID control
//! at 0x40004 cleared, colour-map entries written as red, green, blue in bits 31:8 after the colour-map
//! FIFO's fill count (low six bits) has drained on a revision below 2. The tile list (16-bit entries,
//! upper half of each tile address) and the 512-byte tile rows are the PROM's and the public Linux
//! `gbefb` and NetBSD `crmfb` drivers'.
#![no_std]
#![no_builtins]

use core::ffi::c_void;
use core::mem::size_of;
use core::panic::PanicInfo;
use core::ptr;
use core::slice;

use nt_bindings::kernel as nk;
use nt_bindings::videoport as vp;

const MODE_INDEX: u32 = 0;
const REFRESH_HZ: u32 = 60;

/// One refresher tick: scan up to `SCAN_BANDS` bands and push at most `PUSH_BANDS`.
const TICK_MS: i32 = 33;
const SCAN_BANDS: u32 = 16;
const PUSH_BANDS: u32 = 4;

/// GBE's registers sit at 0x16000000 on the internal bus; the part used is the first megabyte.
const GBE_BASE: u32 = 0x1600_0000;
const GBE_WINDOW: u32 = 0x10_0000;
const REG_CTRLSTAT: usize = 0;
const REG_WID0: usize = 0x48000;
const REG_CMAP: usize = 0x50000;
const REG_CMFIFO: usize = 0x58000;
const REG_DID_CONTROL: usize = 0x40004;
/// Window mode 0 as the PROM sets every mode register: both buffer halves, 8-bit colour index, colour
/// map 0, gamma on (the PROM loads an identity ramp).
const WID_I8: u32 = 3;
/// The colour-map FIFO's fill count is its low six bits.
const CMFIFO_FILL: u32 = 0x3f;

#[repr(C)]
pub struct DevExt {
    /// Guards the refresher state against the refresher DPC.
    lock: nk::KSPIN_LOCK,
    timer: nk::KTIMER,
    dpc: nk::KDPC,
    regs: *mut u8,
    cfg: gbe::Config,
    tiles: gbe::Tiles,
    refresher: gbe::Refresher,
    /// Physical base of the shadow, mapped into the caller by MAP_VIDEO_MEMORY.
    shadow_phys: u32,
    /// The refresher's own mapping of the shadow, and the pool copy of what was last pushed.
    shadow: *mut u32,
    copy: *mut u32,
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

impl DevExt {
    /// GBE is a big-endian device: a 32-bit access from the little-endian CPU swaps the value.
    unsafe fn wr(&self, off: usize, v: u32) {
        self.regs.add(off).cast::<u32>().write_volatile(v.swap_bytes());
    }
    unsafe fn rd(&self, off: usize) -> u32 {
        self.regs.add(off).cast::<u32>().read_volatile().swap_bytes()
    }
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
    if !dc.supported() {
        return vp::ERROR_DEV_NOT_EXIST as i32;
    }

    // the list sits in one page (it never crosses 8 KiB, and this one holds at most 160 bytes)
    let list_page = dc.list & !0xfff;
    let mut ranges: [vp::VIDEO_ACCESS_RANGE; 3] = core::mem::zeroed();
    ranges[0].RangeStart = phys(GBE_BASE);
    ranges[0].RangeLength = GBE_WINDOW;
    ranges[1].RangeStart = phys(dc.shadow_base);
    ranges[1].RangeLength = dc.frame_bytes() as u32;
    ranges[2].RangeStart = phys(list_page);
    ranges[2].RangeLength = 0x2000;
    for r in ranges.iter_mut() {
        r.RangeVisible = 1;
    }
    let status = vp::VideoPortVerifyAccessRanges(e, 3, ranges.as_mut_ptr());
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
    let shadow = vp::VideoPortGetDeviceBase(e, ranges[1].RangeStart, ranges[1].RangeLength, 0);
    let list = vp::VideoPortGetDeviceBase(e, ranges[2].RangeStart, ranges[2].RangeLength, 0);
    let copy = nk::ExAllocatePool(nk::_POOL_TYPE_NonPagedPool, dc.frame_bytes() as u32);
    if regs.is_null() || shadow.is_null() || list.is_null() || copy.is_null() {
        return vp::ERROR_NOT_ENOUGH_MEMORY as i32;
    }

    let d = ext(e);
    d.cfg = dc;
    d.regs = regs.cast();
    d.shadow_phys = dc.shadow_base;
    d.shadow = shadow.cast();
    d.copy = copy.cast();
    d.refresher = gbe::Refresher::new();
    // each list entry is 16 bits, big-endian, the upper half of a tile's address
    let entries = list.cast::<u8>().add((dc.list - list_page) as usize);
    for i in 0..dc.tile_count() {
        let entry = u16::from_be_bytes([entries.add(2 * i).read_volatile(), entries.add(2 * i + 1).read_volatile()]);
        if entry == 0 {
            return vp::ERROR_DEV_NOT_EXIST as i32;
        }
        let tile = vp::VideoPortGetDeviceBase(e, phys(dc.tile_base(entry)), gbe::TILE_BYTES as u32, 0);
        if tile.is_null() {
            return vp::ERROR_NOT_ENOUGH_MEMORY as i32;
        }
        d.tiles.base[i] = tile.cast();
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
        let cfg = d.cfg;
        d.refresher.run(&cfg, &d.tiles, d.shadow, d.copy, SCAN_BANDS, PUSH_BANDS);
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

/// The HAL's hand-over for a bug check: stop the refresher. Takes no lock and waits for nothing.
unsafe extern "C" fn reset_hw(e: vp::PVOID, _columns: u32, _rows: u32) -> vp::BOOLEAN {
    ext(e).running = false;
    1
}

fn mode_info(m: &mut vp::VIDEO_MODE_INFORMATION, cfg: &gbe::Config) {
    m.Length = size_of::<vp::VIDEO_MODE_INFORMATION>() as u32;
    m.ModeIndex = MODE_INDEX;
    m.VisScreenWidth = cfg.width;
    m.VisScreenHeight = cfg.height;
    m.ScreenStride = cfg.width;
    m.NumberOfPlanes = 1;
    m.BitsPerPlane = 8;
    m.Frequency = REFRESH_HZ;
    // a 4:3 tube of about 17 inches
    m.XMillimeter = 320;
    m.YMillimeter = 240;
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
    m.VideoMemoryBitmapWidth = cfg.width;
    m.VideoMemoryBitmapHeight = cfg.height;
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

/// Run `f` with the lock held: the refresher DPC shares the tiles.
unsafe fn locked<R>(d: &mut DevExt, f: impl FnOnce(&mut DevExt) -> R) -> R {
    let old = nk::KeAcquireSpinLockRaiseToDpc(&mut d.lock);
    let r = f(d);
    nk::KeReleaseSpinLock(&mut d.lock, old);
    r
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
        vp::K_IOCTL_VIDEO_QUERY_AVAIL_MODES | vp::K_IOCTL_VIDEO_QUERY_CURRENT_MODE => match out_buf::<vp::VIDEO_MODE_INFORMATION>(r) {
            Some(m) => {
                mode_info(m, &d.cfg);
                sb.Information = size_of::<vp::VIDEO_MODE_INFORMATION>() as u32;
                ok
            }
            None => too_small,
        },
        vp::K_IOCTL_VIDEO_SET_CURRENT_MODE => match in_buf::<vp::VIDEO_MODE>(r) {
            Some(m) if m.RequestedMode & !(vp::VIDEO_MODE_NO_ZERO_MEMORY | vp::VIDEO_MODE_MAP_MEM_LINEAR) == MODE_INDEX => {
                // zeroing the shadow stays outside the lock
                if m.RequestedMode & vp::VIDEO_MODE_NO_ZERO_MEMORY == 0 {
                    vp::VideoPortZeroDeviceMemory(d.shadow.cast(), d.cfg.frame_bytes() as u32);
                }
                locked(d, |d| set_mode(d))
            }
            Some(_) => invalid,
            None => too_small,
        },
        vp::K_IOCTL_VIDEO_RESET_DEVICE => locked(d, |d| {
            disarm(d);
            ok
        }),
        vp::K_IOCTL_VIDEO_SET_COLOR_REGISTERS => set_colors(d, r),
        vp::K_IOCTL_VIDEO_MAP_VIDEO_MEMORY => match (in_buf::<vp::VIDEO_MEMORY>(r), out_buf::<vp::VIDEO_MEMORY_INFORMATION>(r)) {
            (Some(req), Some(out)) => {
                let mut len = d.cfg.frame_bytes() as u32;
                let mut in_io = 0u32;
                let mut va = req.RequestedVirtualAddress;
                let st = vp::VideoPortMapMemory(e, phys(d.shadow_phys), &mut len, &mut in_io, &mut va);
                if st == ok {
                    out.VideoRamBase = va;
                    out.VideoRamLength = len;
                    out.FrameBufferBase = va;
                    out.FrameBufferLength = len;
                    sb.Information = size_of::<vp::VIDEO_MEMORY_INFORMATION>() as u32;
                }
                st
            }
            _ => too_small,
        },
        vp::K_IOCTL_VIDEO_UNMAP_VIDEO_MEMORY => match in_buf::<vp::VIDEO_MEMORY>(r) {
            Some(m) => vp::VideoPortUnmapMemory(e, m.RequestedVirtualAddress, ptr::null_mut()),
            None => too_small,
        },
        // no hardware pointer: framebuf.dll then draws a software one into the shadow
        vp::K_IOCTL_VIDEO_QUERY_POINTER_CAPABILITIES => match out_buf::<vp::VIDEO_POINTER_CAPABILITIES>(r) {
            Some(p) => {
                *p = core::mem::zeroed();
                sb.Information = size_of::<vp::VIDEO_POINTER_CAPABILITIES>() as u32;
                ok
            }
            None => too_small,
        },
        // colour capabilities and the rest: framebuf.dll falls back to defaults
        _ => vp::ERROR_INVALID_FUNCTION as i32,
    };
    1
}

/// The caller holds the lock. The firmware's timing and tile list stay; the window mode and the
/// display ID table are set for 8-bit colour index.
unsafe fn set_mode(d: &mut DevExt) -> vp::VP_STATUS {
    d.wr(REG_DID_CONTROL, 0);
    d.wr(REG_WID0, WID_I8);
    d.refresher.invalidate();
    if !d.running {
        arm(d);
    }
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
    locked(d, |d| {
        for i in 0..n {
            let e = base.add(head + 4 * i);
            // the PROM waits for the FIFO to drain (revision below 2, CTRLSTAT bits 3:0) or to fill (later); a
            // bounded wait keeps a stuck FIFO from hanging the system
            let want = if d.rd(REG_CTRLSTAT) & 0xf < 2 { 0 } else { CMFIFO_FILL };
            let mut spins = 0;
            while d.rd(REG_CMFIFO) & CMFIFO_FILL != want && spins < 1000 {
                vp::VideoPortStallExecution(10);
                spins += 1;
            }
            d.wr(REG_CMAP + 4 * (first + i), gbe::cmap_entry(e.read(), e.add(1).read(), e.add(2).read()));
        }
        vp::NO_ERROR as i32
    })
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
    assert!(size_of::<vp::VIDEO_NUM_MODES>() == 8);
    assert!(size_of::<vp::VIDEO_CLUT>() == 8);
    assert!(offset_of!(vp::VIDEO_CLUT, LookupTable) == 4);
    assert!(size_of::<vp::VIDEO_POINTER_CAPABILITIES>() == 20);
    assert!(size_of::<vp::VIDEO_MEMORY>() == 4);
    assert!(size_of::<nk::KDPC>() == 32);
    assert!(size_of::<nk::KTIMER>() == 40);
    assert!(size_of::<nk::KSPIN_LOCK>() == 4);
    // the resource list layout `gbe::parse` reads
    assert!(size_of::<nk::CM_PARTIAL_RESOURCE_DESCRIPTOR>() == gbe::DESC);
    assert!(offset_of!(nk::CM_PARTIAL_RESOURCE_LIST, PartialDescriptors) == gbe::HEADER);
    assert!(offset_of!(nk::CM_FULL_RESOURCE_DESCRIPTOR, PartialResourceList) == gbe::FULL_PREFIX);
    assert!(nk::_CM_RESOURCE_TYPE_CmResourceTypeDeviceSpecific as u8 == gbe::TYPE_DEVICE_SPECIFIC);
};
