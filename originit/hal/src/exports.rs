//! The 69 names the kernel and drivers import from the HAL. Each is a thin wrapper that reads
//! kernel state, calls the logic in the other modules against the hardware backend, and writes
//! the results back. What milestone 1 does not need stops the machine with `STUB_BUGCHECK` and
//! the export's ordinal, or returns a plain "not available".
use crate::cache::{self, Geometry, IoBuf};
use crate::init::{self, Kernel, HAL_BUGCHECK};
use crate::nt::*;
use crate::pci::{self, IoPair, Windows};
use crate::platform::Platform;
use crate::{clock, console, dma, irq, reset, rtc};
use core::ffi::c_void;
use core::panic::PanicInfo;
use hal_common::stubs;
use ip27hw::mmio::Mmio;
use ip27hw::Backend;

const TRUE: u8 = 1;
const FALSE: u8 = 0;
const STATUS_SUCCESS: i32 = 0;
/// `ORIG`: the bug check for a HAL export that is not built yet. Parameter 1 is its ordinal.
const STUB_BUGCHECK: u32 = HAL_BUGCHECK;
const WHY_NOT_INITIALISED: u32 = 0x100;
const DATA_BUS_ERROR: u32 = 0x2e;
const MDL_IO_PAGE_READ: i16 = 0x40;
/// Pool type for the common buffer: cached, cache-aligned, non-paged (the Origin is coherent).
const NON_PAGED_POOL_CACHE_ALIGNED: u32 = 4;

#[panic_handler]
fn panic(info: &PanicInfo) -> ! {
    let line = info.location().map_or(0, |l| l.line());
    bug_check(STUB_BUGCHECK, 0, line, 0, 0)
}

stubs! { STUB_BUGCHECK;
    HalAllocateAdapterChannel = 4,
    HalAssignSlotResources = 7,
    HalGetBusData = 19,
    HalGetBusDataByOffset = 20,
    HalGetEnvironmentVariable = 22,
    HalRequestIpi = 34,
    HalSetBusData = 36,
    HalSetBusDataByOffset = 37,
    HalSetEnvironmentVariable = 39,
    IoFlushAdapterBuffers = 53,
    IoFreeAdapterChannel = 54,
    IoFreeMapRegisters = 55,
    IoMapTransfer = 56,
}

/// Everything the HAL keeps between calls.
struct State {
    platform: Platform,
    windows: Windows,
    io: IoPair,
    enables: irq::Enables,
    uart: Option<u64>,
    /// Physical address of the IOC3's memory BAR0 in the Bridge window.
    ioc3_bar: Option<u64>,
    reset_display: *mut c_void,
}

static mut STATE: Option<State> = None;

fn st() -> &'static mut State {
    match unsafe { (*(&raw mut STATE)).as_mut() } {
        Some(s) => s,
        None => bug_check(STUB_BUGCHECK, WHY_NOT_INITIALISED, 0, 0, 0),
    }
}

/// The cache sizes the kernel copied from the loader block. Before it has, the R10000's own
/// primaries with no secondary cache.
fn geometry() -> Geometry {
    let p = pcr();
    let d = Geometry::r10000(p.SecondLevelDcacheSize);
    let pick = |v: u32, dflt: u32| if v == 0 { dflt } else { v };
    Geometry {
        d_size: pick(p.FirstLevelDcacheSize, d.d_size),
        d_line: pick(p.FirstLevelDcacheFillSize, d.d_line),
        i_size: pick(p.FirstLevelIcacheSize, d.i_size),
        i_line: pick(p.FirstLevelIcacheFillSize, d.i_line),
        s_size: p.SecondLevelDcacheSize,
        s_line: if p.SecondLevelDcacheSize == 0 { 0 } else { pick(p.SecondLevelDcacheFillSize, 128) },
        pte_cache: p.AlignedCachePolicy,
    }
}

/// Runs `f` at HIGH_LEVEL: the register sequences below must not be interleaved with interrupts.
fn at_high<R>(f: impl FnOnce() -> R) -> R {
    unsafe {
        let old = KeSwapIrql(IRQL_HIGH);
        let r = f();
        KeSwapIrql(old);
        r
    }
}

// ---- start up ----

/// A bus error before the decoding of the Hub's error registers exists (milestone 3).
unsafe extern "C" fn bus_error(_record: *mut c_void, _frame: *mut c_void, _trap: *mut c_void, _lo: u32, _hi: u32) -> u8 {
    bug_check(DATA_BUS_ERROR, 0, 0, 0, 0)
}

struct Kern;

impl Kernel for Kern {
    fn prcb_major_version(&self) -> u16 {
        unsafe { *(pcr().Prcb as *const u16).add(1) }
    }
    fn set_tb_entries(&mut self, n: u32) {
        unsafe { *KeNumberTbEntries = n }
    }
    fn set_process_ids(&mut self, n: u32) {
        unsafe { *KeNumberProcessIds = n }
    }
    fn install_irql_tables(&mut self, mask: [u8; 32], table: [u8; 9]) {
        let p = pcr();
        p.IrqlMask = mask;
        p.IrqlTable = table;
    }
    // The cache error routine is not installed: it must run uncached from a per-CPU area and
    // log from there (milestone 3). A cache error today reaches the kernel's own handler.
    fn install_error_routines(&mut self) {
        let p = pcr();
        p.DataBusError = Some(unsafe { core::mem::transmute(bus_error as *const () as usize) });
        p.InstructionBusError = Some(unsafe { core::mem::transmute(bus_error as *const () as usize) });
    }
    fn set_stall_scale(&mut self, scale: u32) {
        pcr().StallScaleFactor = scale;
    }
    fn set_dma_io_coherency(&mut self, bits: u32) {
        unsafe { KeSetDmaIoCoherency(bits) }
    }
    fn set_dispatch_table_version(&mut self, v: u32) {
        unsafe { (*HalDispatchTable).Version = v }
    }
    fn set_time_increment(&mut self, max: u32, min: u32) {
        unsafe { KeSetTimeIncrement(max, min) }
    }
}

#[no_mangle]
pub unsafe extern "C" fn HalInitSystem(phase: u32, _loader_block: *mut c_void) -> u8 {
    if phase != 0 {
        return TRUE;
    }
    // The firmware stage's platform block is not read yet (devarc has none): Origin 200 defaults.
    let platform = Platform::ORIGIN200;
    let mut b = Mmio;
    match init::phase0(&mut b, &mut Kern, &platform) {
        Err(e) => bug_check(e.code, e.a, e.b, 0, 0),
        Ok(ph) => {
            *(&raw mut STATE) = Some(State {
                platform,
                windows: ph.windows,
                io: IoPair::default(),
                enables: irq::Enables::default(),
                uart: ph.uart,
                ioc3_bar: ph.uart.map(|u| u - ip27hw::map::ioc3::UART_A),
                reset_display: core::ptr::null_mut(),
            });
            if let Some(u) = ph.uart {
                console::init(&mut b, u);
                console::put_str(&mut b, u, crate::banner::format(&ph.banner).bytes());
            }
        }
    }
    TRUE
}

#[no_mangle]
pub unsafe extern "C" fn HalInitializeProcessor(_number: u32) {}

#[no_mangle]
pub unsafe extern "C" fn HalAllProcessorsStarted() -> u8 {
    TRUE
}

#[no_mangle]
pub unsafe extern "C" fn HalReportResourceUsage() {}

#[no_mangle]
pub unsafe extern "C" fn HalProcessorIdle() {
    let mut b = Mmio;
    let s = b.status();
    b.set_status(s | 1);
}

// ---- caches ----

#[no_mangle]
pub unsafe extern "C" fn HalSweepDcache() {
    cache::sweep_dcache(&mut Mmio, &geometry());
}

#[no_mangle]
pub unsafe extern "C" fn HalSweepIcache() {
    cache::sweep_icache(&mut Mmio, &geometry());
}

#[no_mangle]
pub unsafe extern "C" fn HalSweepDcacheRange(start: u32, len: u32) {
    cache::sweep_dcache_range(&mut Mmio, &geometry(), start, len);
}

#[no_mangle]
pub unsafe extern "C" fn HalSweepIcacheRange(start: u32, len: u32) {
    cache::sweep_icache_range(&mut Mmio, &geometry(), start, len);
}

#[no_mangle]
pub unsafe extern "C" fn HalFlushDcachePage(color: u32, pfn: u32, len: u32) {
    cache::flush_dcache_page(&mut Mmio, &geometry(), color, pfn, len);
}

#[no_mangle]
pub unsafe extern "C" fn HalPurgeDcachePage(color: u32, pfn: u32, len: u32) {
    cache::purge_dcache_page(&mut Mmio, &geometry(), color, pfn, len);
}

#[no_mangle]
pub unsafe extern "C" fn HalPurgeIcachePage(color: u32, pfn: u32, len: u32) {
    cache::purge_icache_page(&mut Mmio, &geometry(), color, pfn, len);
}

#[no_mangle]
pub unsafe extern "C" fn HalChangeColorPage(new_color: u32, old_color: u32, pfn: u32) {
    cache::change_color_page(&mut Mmio, &geometry(), new_color, old_color, pfn);
}

#[no_mangle]
pub unsafe extern "C" fn HalZeroPage(new_color: u32, old_color: u32, pfn: u32) {
    cache::zero_page(&mut Mmio, &geometry(), new_color, old_color, pfn, || {
        KeChangeColorPage(new_color as *mut c_void, old_color as *mut c_void, pfn)
    });
}

#[no_mangle]
pub unsafe extern "C" fn KeFlushWriteBuffer() {
    Mmio.sync();
}

#[no_mangle]
pub unsafe extern "C" fn HalFlushIoBuffers(mdl: *mut _MDL, read: u8, dma: u8) {
    let m = &*mdl;
    let pages = core::slice::from_raw_parts((mdl as *const u32).add(core::mem::size_of::<_MDL>() / 4), 16);
    let n = ((m.ByteOffset + m.ByteCount + 4095) / 4096) as usize;
    let buf = IoBuf {
        start_va: m.StartVa as u32,
        byte_offset: m.ByteOffset,
        byte_count: m.ByteCount,
        pages: &pages[..n.min(pages.len())],
        code: m.MdlFlags & MDL_IO_PAGE_READ != 0,
    };
    cache::flush_io_buffers(&mut Mmio, &geometry(), &buf, read != 0, dma != 0);
}

// ---- DMA and bus ----

#[no_mangle]
pub unsafe extern "C" fn HalGetDmaAlignmentRequirement() -> u32 {
    let g = geometry();
    g.d_line.max(g.s_line)
}

#[no_mangle]
pub unsafe extern "C" fn HalAllocateCommonBuffer(_adapter: *mut c_void, len: u32, logical: *mut LargeInt, _cached: u8) -> *mut c_void {
    let va = ExAllocatePool(NON_PAGED_POOL_CACHE_ALIGNED, len);
    if va.is_null() {
        return va;
    }
    let phys = MmGetPhysicalAddress(va).QuadPart as u64;
    let end = phys + len as u64 - 1;
    let reg = dma::read_direct_map(&mut Mmio, st().platform.bridge_widget);
    match (dma::logical(phys, reg), dma::logical(end, reg)) {
        (Some(l), Some(_)) => {
            *logical = LargeInt::from_u64(l as u64);
            va
        }
        _ => {
            ExFreePool(va);
            core::ptr::null_mut()
        }
    }
}

#[no_mangle]
pub unsafe extern "C" fn HalFreeCommonBuffer(_adapter: *mut c_void, _len: u32, _logical: u64, va: *mut c_void, _cached: u8) {
    ExFreePool(va);
}

#[no_mangle]
pub unsafe extern "C" fn HalFlushCommonBuffer() -> u8 {
    TRUE
}

#[no_mangle]
pub unsafe extern "C" fn HalGetAdapter(_desc: *mut c_void, _map_registers: *mut u32) -> *mut c_void {
    core::ptr::null_mut()
}

#[no_mangle]
pub unsafe extern "C" fn HalAllocateCrashDumpRegisters(_adapter: *mut c_void, _registers: *mut u32) -> *mut c_void {
    core::ptr::null_mut()
}

#[no_mangle]
pub unsafe extern "C" fn HalReadDmaCounter(_adapter: *mut c_void) -> u32 {
    0
}

#[no_mangle]
pub unsafe extern "C" fn HalTranslateBusAddress(interface: u32, bus_number: u32, addr: u64, space: *mut u32, out: *mut u64) -> u8 {
    let s = st();
    let r = at_high(|| pci::translate(&mut Mmio, &mut s.windows, &mut s.io, interface, bus_number, addr, *space));
    match r {
        Some((phys, sp)) => {
            *space = sp;
            *out = phys;
            TRUE
        }
        None => FALSE,
    }
}

#[no_mangle]
pub unsafe extern "C" fn HalAdjustResourceList(_list: *mut *mut c_void) -> i32 {
    STATUS_SUCCESS
}

// ---- interrupts, clock and time ----

#[no_mangle]
pub unsafe extern "C" fn HalGetInterruptVector(_interface: u32, _bus: u32, level: u32, _vector: u32, irql: *mut u8, affinity: *mut u32) -> u32 {
    match irq::from_bus_level(level) {
        Some((v, i)) => {
            *irql = i;
            *affinity = 1;
            v
        }
        None => 0,
    }
}

#[no_mangle]
pub unsafe extern "C" fn HalEnableSystemInterrupt(vector: u32, _irql: u8, _mode: u32) -> u8 {
    match irq::source_of_vector(vector) {
        Some(src) => {
            let s = st();
            at_high(|| s.enables.enable(&mut Mmio, &s.platform, 0, src));
            TRUE
        }
        None => FALSE,
    }
}

#[no_mangle]
pub unsafe extern "C" fn HalDisableSystemInterrupt(vector: u32, _irql: u8) {
    if let Some(src) = irq::source_of_vector(vector) {
        let s = st();
        at_high(|| s.enables.disable(&mut Mmio, &s.platform, 0, src));
    }
}

#[no_mangle]
pub unsafe extern "C" fn HalSetTimeIncrement(_increment: u32) -> u32 {
    hal_common::clock::TIME_INCREMENT
}

#[no_mangle]
pub unsafe extern "C" fn HalSetProfileInterval(interval: u32) -> u32 {
    interval
}

#[no_mangle]
pub unsafe extern "C" fn HalStartProfileInterrupt(_source: u32) {}

#[no_mangle]
pub unsafe extern "C" fn HalStopProfileInterrupt(_source: u32) {}

#[no_mangle]
pub unsafe extern "C" fn HalCalibratePerformanceCounter(_number: *mut i32) {}

#[no_mangle]
pub unsafe extern "C" fn HalStartNextProcessor(_loader_block: *mut c_void, _state: *mut c_void) -> u8 {
    FALSE
}

/// The Hub real-time counter, shared by the node's CPUs, at 1.25 MHz.
#[no_mangle]
pub unsafe extern "C" fn KeQueryPerformanceCounter(frequency: *mut _LARGE_INTEGER) -> _LARGE_INTEGER {
    let count = clock::rt_count(&mut Mmio);
    if !frequency.is_null() {
        (*frequency).QuadPart = ip27hw::map::pi::RT_HZ as i64;
    }
    let mut out: _LARGE_INTEGER = core::mem::zeroed();
    out.QuadPart = count as i64;
    out
}

#[no_mangle]
pub unsafe extern "C" fn KeStallExecutionProcessor(microseconds: u32) {
    clock::stall(&mut Mmio, pcr().StallScaleFactor, microseconds);
}

#[no_mangle]
pub unsafe extern "C" fn HalQueryRealTimeClock(tf: *mut _TIME_FIELDS) -> u8 {
    let s = st();
    let Some(bar0) = s.ioc3_bar else { return FALSE };
    match at_high(|| rtc::read_time(&mut Mmio, bar0)) {
        Some(t) => {
            let f = &mut *tf;
            f.Year = t.year as i16;
            f.Month = t.month as i16;
            f.Day = t.day as i16;
            f.Hour = t.hour as i16;
            f.Minute = t.minute as i16;
            f.Second = t.second as i16;
            f.Milliseconds = 0;
            f.Weekday = t.weekday as i16;
            TRUE
        }
        None => FALSE,
    }
}

#[no_mangle]
pub unsafe extern "C" fn HalSetRealTimeClock(tf: *mut _TIME_FIELDS) -> u8 {
    let s = st();
    let Some(bar0) = s.ioc3_bar else { return FALSE };
    let f = &*tf;
    let t = rtc::Time {
        year: f.Year as u16,
        month: f.Month as u8,
        day: f.Day as u8,
        hour: f.Hour as u8,
        minute: f.Minute as u8,
        second: f.Second as u8,
        weekday: f.Weekday as u8,
    };
    at_high(|| rtc::write_time(&mut Mmio, bar0, &t));
    TRUE
}

// ---- restart, display, debugger port ----

unsafe fn cstr<'a>(p: *const u8) -> &'a [u8] {
    let mut n = 0;
    while *p.add(n) != 0 {
        n += 1;
    }
    core::slice::from_raw_parts(p, n)
}

const HALT: u32 = 0;
const POWER_OFF: u32 = 1;
const RESTART: u32 = 2;
const REBOOT: u32 = 3;
const INTERACTIVE: u32 = 4;

#[no_mangle]
pub unsafe extern "C" fn HalReturnToFirmware(routine: u32) -> ! {
    let mut b = Mmio;
    match routine {
        RESTART | REBOOT | INTERACTIVE => reset::whole_hub_reset(&mut b, &geometry()),
        HALT | POWER_OFF | _ => {
            if let Some(u) = (*(&raw mut STATE)).as_ref().and_then(|s| s.uart) {
                console::put_str(&mut b, u, reset::SAFE_TO_TURN_OFF);
            }
            b.set_status(0);
        }
    }
    loop {}
}

#[no_mangle]
pub unsafe extern "C" fn HalDisplayString(s: *const u8) {
    if let Some(u) = (*(&raw mut STATE)).as_ref().and_then(|s| s.uart) {
        console::put_str(&mut Mmio, u, cstr(s));
    }
}

#[no_mangle]
pub unsafe extern "C" fn HalQueryDisplayParameters(w: *mut u32, h: *mut u32, col: *mut u32, row: *mut u32) {
    *w = 80;
    *h = 25;
    *col = 0;
    *row = 0;
}

#[no_mangle]
pub unsafe extern "C" fn HalSetDisplayParameters(_columns: u32, _rows: u32) {}

#[no_mangle]
pub unsafe extern "C" fn HalAcquireDisplayOwnership(reset: *mut c_void) {
    st().reset_display = reset;
}

#[no_mangle]
pub unsafe extern "C" fn HalMakeBeep(_frequency: u32) -> u8 {
    FALSE
}

#[no_mangle]
pub unsafe extern "C" fn HalCallBios() -> u8 {
    FALSE
}

/// Set once something else has claimed the debugger's serial port (zero: none).
#[no_mangle]
pub static mut KdComPortInUse: u32 = 0;

fn uart() -> Option<u64> {
    unsafe { (*(&raw mut STATE)).as_ref().and_then(|s| s.uart) }
}

#[no_mangle]
pub unsafe extern "C" fn KdPortInitialize(_params: *const u32, _loader_block: *mut c_void, initialize: u8) -> u8 {
    if initialize != 0 {
        if let Some(u) = uart() {
            console::init(&mut Mmio, u);
        }
    }
    TRUE
}

#[no_mangle]
pub unsafe extern "C" fn KdPortGetByte(input: *mut u8) -> u8 {
    KdPortPollByte(input)
}

#[no_mangle]
pub unsafe extern "C" fn KdPortPollByte(input: *mut u8) -> u8 {
    match uart().and_then(|u| console::poll_byte(&mut Mmio, u)) {
        Some(c) => {
            *input = c;
            TRUE
        }
        None => FALSE,
    }
}

#[no_mangle]
pub unsafe extern "C" fn KdPortPutByte(c: u8) {
    if let Some(u) = uart() {
        console::put_byte(&mut Mmio, u, c);
    }
}

#[no_mangle]
pub unsafe extern "C" fn KdPortSave() {}

#[no_mangle]
pub unsafe extern "C" fn KdPortRestore() {}

// ---- partition routines: the kernel's own implementations, through the dispatch table ----

#[no_mangle]
pub unsafe extern "C" fn IoAssignDriveLetters(loader: *mut _LOADER_PARAMETER_BLOCK, device: PSTRING, path: PUCHAR, path_string: PSTRING) {
    ((*HalDispatchTable).HalIoAssignDriveLetters.unwrap())(loader, device, path, path_string)
}

#[no_mangle]
pub unsafe extern "C" fn IoReadPartitionTable(device: PDEVICE_OBJECT, sector: u32, recognized: u8, buffer: *mut *mut _DRIVE_LAYOUT_INFORMATION) -> i32 {
    ((*HalDispatchTable).HalIoReadPartitionTable.unwrap())(device, sector, recognized, buffer)
}

#[no_mangle]
pub unsafe extern "C" fn IoSetPartitionInformation(device: PDEVICE_OBJECT, sector: u32, number: u32, ty: u32) -> i32 {
    ((*HalDispatchTable).HalIoSetPartitionInformation.unwrap())(device, sector, number, ty)
}

#[no_mangle]
pub unsafe extern "C" fn IoWritePartitionTable(device: PDEVICE_OBJECT, sector: u32, spt: u32, heads: u32, buffer: *mut _DRIVE_LAYOUT_INFORMATION) -> i32 {
    ((*HalDispatchTable).HalIoWritePartitionTable.unwrap())(device, sector, spt, heads, buffer)
}
