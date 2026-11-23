//! The 69 names the kernel imports from the HAL: thin wrappers over the logic modules. What
//! milestone 1 does not need stops the machine with `STUB_BUGCHECK` and the ordinal.
use crate::cache::{self, Geometry, IoBuf};
use crate::nt::*;
use crate::{banner, bus, clock, env, irq, kd, reset, rtc};
use core::ffi::c_void;
use core::panic::PanicInfo;
use o2hw::mmio::Mmio;
use o2hw::{map, rule, Backend};

const TRUE: u8 = 1;
const FALSE: u8 = 0;
const STATUS_SUCCESS: i32 = 0;
const STATUS_NOT_SUPPORTED: i32 = 0xc000_00bbu32 as i32;
/// `WIN2`: the bug check for a HAL export that is not built yet. Parameter 1 is its ordinal.
const STUB_BUGCHECK: u32 = 0x5749_4e32;
const MISMATCHED_HAL: u32 = 0x79;
const ESUCCESS: u32 = 0;
const EIO: u32 = 8;
const ENOENT: u32 = 14;
const ENOMEM: u32 = 16;
const ENOSPC: u32 = 17;
const MDL_IO_PAGE_READ: i16 = 0x40;

#[panic_handler]
fn panic(info: &PanicInfo) -> ! {
    let line = info.location().map_or(0, |l| l.line());
    bug_check(STUB_BUGCHECK, 0, line, 0, 0)
}

macro_rules! stubs {
    ($($name:ident = $ordinal:literal),* $(,)?) => {
        $(
            #[no_mangle]
            pub unsafe extern "C" fn $name() -> ! {
                bug_check(STUB_BUGCHECK, $ordinal, 0, 0, 0)
            }
        )*
    };
}

/// The cache sizes the kernel copied from the loader block. Before it has, the R5000's own.
fn geometry() -> Geometry {
    let p = pcr();
    let g = Geometry {
        d_size: p.FirstLevelDcacheSize,
        d_line: p.FirstLevelDcacheFillSize,
        i_size: p.FirstLevelIcacheSize,
        i_line: p.FirstLevelIcacheFillSize,
        pte_cache: p.AlignedCachePolicy,
    };
    if g.d_size == 0 || g.d_line == 0 || g.i_size == 0 || g.i_line == 0 {
        Geometry { pte_cache: g.pte_cache, ..Geometry::R5000 }
    } else {
        g
    }
}

static mut ENABLES: irq::Enables = irq::Enables { crime: 0, isa: 0 };
static mut PERF: clock::PerfCounter = clock::PerfCounter::new();
static mut RESET_DISPLAY: *mut c_void = core::ptr::null_mut();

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

#[no_mangle]
pub unsafe extern "C" fn HalInitSystem(phase: u32, _loader_block: *mut c_void) -> u8 {
    if phase != 0 {
        return TRUE;
    }
    let prcb = pcr().Prcb as *const u16;
    // PRCB: MinorVersion, MajorVersion
    if *prcb.add(1) != 1 {
        bug_check(MISMATCHED_HAL, 1, *prcb.add(1) as u32, 0, 0);
    }
    *KeNumberTbEntries = 48;
    *KeNumberProcessIds = 256;
    let p = pcr();
    p.IrqlMask = irq::irql_mask();
    p.IrqlTable = irq::irql_table();
    (*HalDispatchTable).Version = 1;
    KeSetTimeIncrement(clock::TIME_INCREMENT, 10_000);

    let mut b = Mmio;
    let rate = clock::measure_count_rate(&mut b);
    p.StallScaleFactor = clock::stall_scale(rate);
    let crime = rule::read64(&mut b, map::CRIME_ID);
    let mace = rule::read32(&mut b, map::MACE_PCI_REV);
    for &c in banner::banner(crime, mace, rate).as_bytes() {
        kd::put_byte(&mut b, c);
    }
    // No clock interrupt yet: keep Compare from matching for a whole Count wrap.
    let now = b.count();
    b.set_compare(now.wrapping_sub(1));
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
    geometry().d_line
}

#[no_mangle]
pub unsafe extern "C" fn HalAllocateCommonBuffer(_adapter: *mut c_void, len: u32, logical: *mut LargeInt, _cached: u8) -> *mut c_void {
    let va = MmAllocateNonCachedMemory(len);
    if !va.is_null() {
        let phys = MmGetPhysicalAddress(va).as_u64();
        *logical = LargeInt::from_u64(bus::dma_logical(phys, rule::PCI_DMA_VIEW_BASE));
    }
    va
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
    match bus::translate(interface, bus_number, addr, *space) {
        Some((phys, sp)) => {
            *space = sp;
            *out = phys;
            TRUE
        }
        None => FALSE,
    }
}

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
pub unsafe extern "C" fn HalGetInterruptVector(_interface: u32, _bus: u32, _level: u32, vector: u32, irql: *mut u8, affinity: *mut u32) -> u32 {
    match irq::from_bus_level(vector) {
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
        Some(s) => {
            let old = KeSwapIrql(IRQL_HIGH);
            (*(&raw mut ENABLES)).enable(&mut Mmio, s);
            KeSwapIrql(old);
            TRUE
        }
        None => FALSE,
    }
}

#[no_mangle]
pub unsafe extern "C" fn HalDisableSystemInterrupt(vector: u32, _irql: u8) {
    if let Some(s) = irq::source_of_vector(vector) {
        let old = KeSwapIrql(IRQL_HIGH);
        (*(&raw mut ENABLES)).disable(&mut Mmio, s);
        KeSwapIrql(old);
    }
}

#[no_mangle]
pub unsafe extern "C" fn HalSetTimeIncrement(_increment: u32) -> u32 {
    clock::TIME_INCREMENT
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
pub unsafe extern "C" fn HalRequestIpi(_mask: u32) {}

#[no_mangle]
pub unsafe extern "C" fn HalStartNextProcessor(_loader_block: *mut c_void, _state: *mut c_void) -> u8 {
    FALSE
}

#[no_mangle]
pub unsafe extern "C" fn KeQueryPerformanceCounter(frequency: *mut LARGE_INTEGER) -> LARGE_INTEGER {
    let count = Mmio.count();
    let total = (*(&raw mut PERF)).update(count);
    if !frequency.is_null() {
        (*frequency).QuadPart = pcr().StallScaleFactor as i64 * 1_000_000;
    }
    let mut out: LARGE_INTEGER = core::mem::zeroed();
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
            f.Weekday = t.weekday as i16;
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
        weekday: f.Weekday as u8,
    };
    at_high(|| rtc::write_time(&mut Mmio, &t));
    TRUE
}

// ---- environment, restart, display, debugger port ----

#[no_mangle]
pub unsafe extern "C" fn HalGetEnvironmentVariable(name: *const u8, length: u16, buffer: *mut u8) -> u32 {
    let mut seg = [0u8; 1024];
    let n = cstr(name);
    at_high(|| {
        let mut b = Mmio;
        let len = match env::load(&mut b, &mut seg) {
            Ok(l) => l,
            Err(_) => return ENOENT,
        };
        match env::get(&seg, len, n) {
            None => ENOENT,
            Some(v) if v.len() + 1 > length as usize => ENOMEM,
            Some(v) => {
                core::ptr::copy_nonoverlapping(v.as_ptr(), buffer, v.len());
                *buffer.add(v.len()) = 0;
                ESUCCESS
            }
        }
    })
}

#[no_mangle]
pub unsafe extern "C" fn HalSetEnvironmentVariable(name: *const u8, value: *const u8) -> u32 {
    let mut seg = [0u8; 1024];
    let (n, v) = (cstr(name), cstr(value));
    at_high(|| {
        let mut b = Mmio;
        let len = match env::load(&mut b, &mut seg) {
            Ok(l) => l,
            Err(_) => return EIO,
        };
        match env::set(&mut seg, len, n, v) {
            Err(_) => ENOSPC,
            Ok(()) => match env::program(&mut b, &seg, len) {
                Ok(()) => ESUCCESS,
                Err(_) => EIO,
            },
        }
    })
}

unsafe fn cstr<'a>(p: *const u8) -> &'a [u8] {
    let mut n = 0;
    while *p.add(n) != 0 {
        n += 1;
    }
    core::slice::from_raw_parts(p, n)
}

const RESTART: u32 = 2;
const REBOOT: u32 = 3;
const INTERACTIVE: u32 = 4;

#[no_mangle]
pub unsafe extern "C" fn HalReturnToFirmware(routine: u32) -> ! {
    let mut b = Mmio;
    match routine {
        RESTART | REBOOT | INTERACTIVE => reset::cold_reset(&mut b, &geometry()),
        _ => {
            for &c in b"\r\nIt is now safe to turn off your computer.\r\n" {
                kd::put_byte(&mut b, c);
            }
            b.set_status(0);
        }
    }
    loop {}
}

#[no_mangle]
pub unsafe extern "C" fn HalDisplayString(s: *const u8) {
    let mut b = Mmio;
    for &c in cstr(s) {
        if c == b'\n' {
            kd::put_byte(&mut b, b'\r');
        }
        kd::put_byte(&mut b, c);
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
    RESET_DISPLAY = reset;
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

#[no_mangle]
pub unsafe extern "C" fn KdPortInitialize(params: *const u32, _loader_block: *mut c_void, initialize: u8) -> u8 {
    if initialize != 0 {
        let baud = if params.is_null() || *params.add(1) == 0 { 19200 } else { *params.add(1) };
        kd::init(&mut Mmio, baud);
    }
    TRUE
}

#[no_mangle]
pub unsafe extern "C" fn KdPortGetByte(input: *mut u8) -> u8 {
    KdPortPollByte(input)
}

#[no_mangle]
pub unsafe extern "C" fn KdPortPollByte(input: *mut u8) -> u8 {
    match kd::poll_byte(&mut Mmio) {
        Some(c) => {
            *input = c;
            TRUE
        }
        None => FALSE,
    }
}

#[no_mangle]
pub unsafe extern "C" fn KdPortPutByte(c: u8) {
    kd::put_byte(&mut Mmio, c);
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

// Adapter objects exist from the disk milestone on; until then nothing may ask for one.
stubs! {
    HalAllocateAdapterChannel = 4,
    IoFlushAdapterBuffers = 53,
    IoFreeAdapterChannel = 54,
    IoFreeMapRegisters = 55,
    IoMapTransfer = 56,
}
