//! The 69 names the kernel and drivers import from the HAL. Each is a thin wrapper that reads
//! kernel state, calls the logic in the other modules against the hardware backend, and writes
//! the results back. What milestone 1 does not need stops the machine with `HAL_BUGCHECK` and
//! the export's ordinal, or returns a plain "not available".
use crate::cache::{self, Geometry, GeometryError, IoBuf};
use crate::fault::{self, Outcome, Probe};
use crate::init::{self, Kernel, HAL_BUGCHECK};
use crate::nt::*;
use crate::{banner, bus, clock, irq, reset};
use core::ffi::c_void;
use core::panic::PanicInfo;
use hal_common::clock::PerfCounter;
use hal_common::stubs;
use ip22hw::hw::Hw;
use ip22hw::int3::{Enables, Int3};
use ip22hw::ioc;
use ip22hw::mmio::Mmio;
use ip22hw::rtc;

const TRUE: u8 = 1;
const FALSE: u8 = 0;
const STATUS_SUCCESS: i32 = 0;
const STATUS_NOT_SUPPORTED: i32 = 0xc000_00bbu32 as i32;
const STUB_BUGCHECK: u32 = HAL_BUGCHECK;
const WHY_NOT_INITIALISED: u32 = 0x100;
const WHY_INTERRUPT_ENTRY: u32 = 0x13;
const WHY_CACHE_ERROR: u32 = 0x14;
const DATA_BUS_ERROR: u32 = 0x2e;
const INSTRUCTION_BUS_ERROR: u32 = 0x2f;
const MDL_IO_PAGE_READ: i16 = 0x40;

#[panic_handler]
fn panic(info: &PanicInfo) -> ! {
    let line = info.location().map_or(0, |l| l.line());
    bug_check(STUB_BUGCHECK, 0, line, 0, 0)
}

stubs! { STUB_BUGCHECK;
    HalAllocateAdapterChannel = 4,
    HalGetAdapter = 18,
    HalGetEnvironmentVariable = 22,
    HalRequestIpi = 34,
    HalSetEnvironmentVariable = 39,
    IoFlushAdapterBuffers = 53,
    IoFreeAdapterChannel = 54,
    IoFreeMapRegisters = 55,
    IoMapTransfer = 56,
}

/// Everything the HAL keeps between calls.
struct State {
    int3: Int3,
    enables: Enables,
    reset_display: *mut c_void,
}

static mut STATE: Option<State> = None;
static mut PERF: PerfCounter = PerfCounter::new();
static mut PROBE: Probe = Probe::new();

fn st() -> &'static mut State {
    match unsafe { (*(&raw mut STATE)).as_mut() } {
        Some(s) => s,
        None => bug_check(STUB_BUGCHECK, WHY_NOT_INITIALISED, 0, 0, 0),
    }
}

/// The cache geometry from the CPU and what the kernel has put in the PCR. The kernel calls the
/// cache routines before `HalInitSystem`, so nothing here may depend on phase 0 having run.
fn geometry() -> Geometry {
    let mut h = Mmio;
    let Some(cpu) = ip22hw::cpu::decode(h.prid(), h.config()) else {
        bug_check(HAL_BUGCHECK, init::WHY_UNSUPPORTED_CPU, h.prid(), 0, 0)
    };
    let p = pcr();
    Geometry::of_or_primary(&cpu, p.AlignedCachePolicy, p.SecondLevelDcacheSize)
        .with_kernel_sizes(p.FirstLevelDcacheSize, p.FirstLevelDcacheFillSize, p.FirstLevelIcacheSize, p.FirstLevelIcacheFillSize)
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

unsafe extern "C" fn bus_error(code: u32) -> u8 {
    match fault::bus_error(&mut Mmio, &mut *(&raw mut PROBE)) {
        Outcome::Probed => TRUE,
        Outcome::Fatal(e) => bug_check(code, e.cpu_addr, e.cpu_status, e.gio_addr, e.gio_status),
    }
}

unsafe extern "C" fn data_bus_error(_record: *mut c_void, _frame: *mut c_void, _trap: *mut c_void, _lo: u32, _hi: u32) -> u8 {
    bus_error(DATA_BUS_ERROR)
}

unsafe extern "C" fn instruction_bus_error(_record: *mut c_void, _frame: *mut c_void, _trap: *mut c_void, _lo: u32, _hi: u32) -> u8 {
    bus_error(INSTRUCTION_BUS_ERROR)
}

/// Runs uncached after a cache error. Logging from there is not worked out: it stops the machine.
unsafe extern "C" fn cache_error() -> ! {
    bug_check(STUB_BUGCHECK, WHY_CACHE_ERROR, 0, 0, 0)
}

/// The entry convention for the INT3 levels is read from the kernel at milestone 4. Until then
/// the lines are masked, and one that fires stops the machine saying which.
macro_rules! unsettled_entries {
    ($($name:ident = $line:literal),*) => {
        $(unsafe extern "C" fn $name() -> ! {
            bug_check(STUB_BUGCHECK, WHY_INTERRUPT_ENTRY, $line, 0, 0)
        })*
    };
}
unsettled_entries!(entry_ip2 = 2, entry_ip3 = 3, entry_ip45 = 45, entry_ip6 = 6, entry_ip7 = 7);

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
    fn install_error_routines(&mut self) {
        let p = pcr();
        p.DataBusError = Some(unsafe { core::mem::transmute(data_bus_error as *const () as usize) });
        p.InstructionBusError = Some(unsafe { core::mem::transmute(instruction_bus_error as *const () as usize) });
        unsafe { KeSetCacheErrorRoutine(cache_error) };
    }
    fn install_interrupt_entries(&mut self) {
        let p = pcr();
        // The kernel calls slot IRQL for a line; slots 0 to 2 are its own software interrupts,
        // and IP4 and IP5 (the 8254 timers) share IRQL 5.
        let entries: [(usize, *const ()); 5] = [
            (irq::LINE_IRQL[2] as usize, entry_ip2 as *const ()),
            (irq::LINE_IRQL[3] as usize, entry_ip3 as *const ()),
            (irq::LINE_IRQL[4] as usize, entry_ip45 as *const ()),
            (irq::LINE_IRQL[6] as usize, entry_ip6 as *const ()),
            (irq::LINE_IRQL[7] as usize, entry_ip7 as *const ()),
        ];
        for (slot, f) in entries {
            p.InterruptRoutine[slot] = Some(unsafe { core::mem::transmute(f as usize) });
        }
    }
    fn set_stall_scale(&mut self, scale: u32) {
        pcr().StallScaleFactor = scale;
    }
    fn set_dispatch_table_version(&mut self, v: u32) {
        unsafe { (*HalDispatchTable).Version = v }
    }
    fn set_time_increment(&mut self, max: u32, min: u32) {
        unsafe { KeSetTimeIncrement(max, min) }
    }
    fn geometry(&self, cpu: &ip22hw::cpu::Cpu) -> Result<Geometry, GeometryError> {
        let p = pcr();
        Geometry::of(cpu, p.AlignedCachePolicy, p.SecondLevelDcacheSize)
            .map(|g| g.with_kernel_sizes(p.FirstLevelDcacheSize, p.FirstLevelDcacheFillSize, p.FirstLevelIcacheSize, p.FirstLevelIcacheFillSize))
    }
}

#[no_mangle]
pub unsafe extern "C" fn HalInitSystem(phase: u32, _loader_block: *mut c_void) -> u8 {
    if phase != 0 {
        // The kernel zeroes Count after phase 0, so the Compare parked there matches soon after.
        clock::park_compare(&mut Mmio);
        return TRUE;
    }
    let mut h = Mmio;
    match init::phase0(&mut h, &mut Kern) {
        Err(e) => bug_check(e.code, e.a, e.b, 0, 0),
        Ok(ph) => {
            *(&raw mut STATE) = Some(State {
                int3: ph.int3,
                enables: Enables::default(),
                reset_display: core::ptr::null_mut(),
            });
            for &c in banner::format(&ph.banner).bytes() {
                ioc::scc_put(&mut h, c);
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
    let mut h = Mmio;
    let s = h.status();
    h.set_status(s | 1);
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
    geometry().d_line
}

/// Uncached pages: the HPC3 descriptor rings live here, and the DMA is not coherent.
#[no_mangle]
pub unsafe extern "C" fn HalAllocateCommonBuffer(_adapter: *mut c_void, len: u32, logical: *mut LargeInt, _cached: u8) -> *mut c_void {
    let va = MmAllocateNonCachedMemory(len);
    if va.is_null() {
        return va;
    }
    let phys = MmGetPhysicalAddress(va).QuadPart as u64;
    match bus::dma_logical(phys, len) {
        Some(l) => {
            *logical = LargeInt::from_u64(l as u64);
            va
        }
        None => {
            MmFreeNonCachedMemory(va, len);
            core::ptr::null_mut()
        }
    }
}

#[no_mangle]
pub unsafe extern "C" fn HalFreeCommonBuffer(_adapter: *mut c_void, len: u32, _logical: u64, va: *mut c_void, _cached: u8) {
    MmFreeNonCachedMemory(va, len);
}

#[no_mangle]
pub unsafe extern "C" fn HalFlushCommonBuffer() -> u8 {
    TRUE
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
    match bus::translate(interface, bus_number, addr, *space) {
        Some((phys, sp)) => {
            *space = sp;
            *out = phys;
            TRUE
        }
        None => FALSE,
    }
}

/// There is no PCI and no configuration space to read: nothing is returned.
#[no_mangle]
pub unsafe extern "C" fn HalGetBusData(_ty: u32, _bus: u32, _slot: u32, _buf: *mut c_void, _len: u32) -> u32 {
    0
}

#[no_mangle]
pub unsafe extern "C" fn HalGetBusDataByOffset(_ty: u32, _bus: u32, _slot: u32, _buf: *mut c_void, _off: u32, _len: u32) -> u32 {
    0
}

#[no_mangle]
pub unsafe extern "C" fn HalSetBusData(_ty: u32, _bus: u32, _slot: u32, _buf: *mut c_void, _len: u32) -> u32 {
    0
}

#[no_mangle]
pub unsafe extern "C" fn HalSetBusDataByOffset(_ty: u32, _bus: u32, _slot: u32, _buf: *mut c_void, _off: u32, _len: u32) -> u32 {
    0
}

#[no_mangle]
pub unsafe extern "C" fn HalAssignSlotResources(
    _registry: *mut c_void, _class: *mut c_void, _driver: *mut c_void, _device: *mut c_void,
    _bus_type: u32, _bus: u32, _slot: u32, _resources: *mut *mut c_void,
) -> i32 {
    STATUS_NOT_SUPPORTED
}

#[no_mangle]
pub unsafe extern "C" fn HalAdjustResourceList(_list: *mut *mut c_void) -> i32 {
    STATUS_SUCCESS
}

// ---- interrupts, clock and time ----

#[no_mangle]
pub unsafe extern "C" fn HalGetInterruptVector(interface: u32, _bus: u32, level: u32, vector: u32, irql: *mut u8, affinity: *mut u32) -> u32 {
    match irq::get_vector(interface, level, vector) {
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
    let s = st();
    if vector > 0xff {
        return FALSE;
    }
    if at_high(|| s.int3.enable(&mut Mmio, &mut s.enables, vector as u8)) { TRUE } else { FALSE }
}

#[no_mangle]
pub unsafe extern "C" fn HalDisableSystemInterrupt(vector: u32, _irql: u8) {
    let s = st();
    if vector <= 0xff {
        at_high(|| s.int3.disable(&mut Mmio, &mut s.enables, vector as u8));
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

#[no_mangle]
pub unsafe extern "C" fn KeQueryPerformanceCounter(frequency: *mut _LARGE_INTEGER) -> _LARGE_INTEGER {
    let total = (*(&raw mut PERF)).update(Mmio.count());
    if !frequency.is_null() {
        (*frequency).QuadPart = pcr().StallScaleFactor as i64 * 1_000_000;
    }
    let mut out: _LARGE_INTEGER = core::mem::zeroed();
    out.QuadPart = total as i64;
    out
}

#[no_mangle]
pub unsafe extern "C" fn KeStallExecutionProcessor(microseconds: u32) {
    clock::stall(&mut Mmio, pcr().StallScaleFactor, microseconds);
}

#[no_mangle]
pub unsafe extern "C" fn HalQueryRealTimeClock(tf: *mut _TIME_FIELDS) -> u8 {
    match at_high(|| rtc::read_time(&mut Mmio)) {
        Some(t) => {
            let f = &mut *tf;
            f.Year = t.year as i16;
            f.Month = t.month as i16;
            f.Day = t.day as i16;
            f.Hour = t.hour as i16;
            f.Minute = t.minute as i16;
            f.Second = t.second as i16;
            f.Milliseconds = 0;
            f.Weekday = rtc::weekday(t.year, t.month, t.day) as i16;
            TRUE
        }
        None => FALSE,
    }
}

#[no_mangle]
pub unsafe extern "C" fn HalSetRealTimeClock(tf: *mut _TIME_FIELDS) -> u8 {
    let f = &*tf;
    let t = rtc::Time {
        year: f.Year as u16,
        month: f.Month as u8,
        day: f.Day as u8,
        hour: f.Hour as u8,
        minute: f.Minute as u8,
        second: f.Second as u8,
    };
    if at_high(|| rtc::write_time(&mut Mmio, &t)) { TRUE } else { FALSE }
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
    let mut h = Mmio;
    let g = geometry();
    match routine {
        RESTART | REBOOT => reset::restart(&mut h, &g),
        INTERACTIVE => reset::return_to_prom(&mut h, &g),
        HALT | POWER_OFF | _ => reset::halt(&mut h),
    }
    loop {}
}

/// Serial channel B for now: the Newport text path comes with milestone 3.
#[no_mangle]
pub unsafe extern "C" fn HalDisplayString(s: *const u8) {
    let mut h = Mmio;
    for &c in cstr(s) {
        if c == b'\n' {
            ioc::scc_put(&mut h, b'\r');
        }
        ioc::scc_put(&mut h, c);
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

/// The PROM left channel B configured; the debugger shares it polled.
#[no_mangle]
pub unsafe extern "C" fn KdPortInitialize(_params: *const u32, _loader_block: *mut c_void, _initialize: u8) -> u8 {
    TRUE
}

#[no_mangle]
pub unsafe extern "C" fn KdPortGetByte(input: *mut u8) -> u8 {
    while KdPortPollByte(input) == FALSE {}
    TRUE
}

#[no_mangle]
pub unsafe extern "C" fn KdPortPollByte(input: *mut u8) -> u8 {
    match ioc::scc_poll(&mut Mmio) {
        Some(c) => {
            *input = c;
            TRUE
        }
        None => FALSE,
    }
}

#[no_mangle]
pub unsafe extern "C" fn KdPortPutByte(c: u8) {
    ioc::scc_put(&mut Mmio, c);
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
