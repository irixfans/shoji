//! The 69 names the kernel imports from the HAL: thin wrappers over the logic modules. What
//! panic stops the machine with `STUB_BUGCHECK`.
use crate::cache::{self, Geometry, IoBuf};
use crate::nt::*;
use arcfw::o2cpu;
use crate::{banner, bus, clock, cpu, dma, ds2502, env, irq, kd, pci, poweroff, reset, rtc, serial};
use core::ffi::c_void;
use core::panic::PanicInfo;
use hal_display::takeback::Raised;
use hal_display::{font, loader, Console};
use mips_cpu::Cp0;
use mmio::Io;
use o2hw::Mmio;

const TRUE: u8 = 1;
const FALSE: u8 = 0;
const STATUS_SUCCESS: i32 = 0;
const STATUS_NOT_SUPPORTED: i32 = 0xc000_00bbu32 as i32;
/// `WIN2`: the bug check for a Rust panic in the HAL; parameter 2 is the line.
const STUB_BUGCHECK: u32 = 0x5749_4e32;
const MISMATCHED_HAL: u32 = 0x79;
/// The CRIME ID matched no byte-order rule; parameters 1 and 2 are its low and high words.
const CRIME_RULE_UNKNOWN: u32 = 0x5749_4e43;
/// The firmware reported no CPU clock through its private vector 12.
const CPU_CLOCK_UNKNOWN: u32 = 0x5749_4e4b;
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

/// What the processor's PRId and Config say, with the primary cache sizes and policy the kernel copied from the loader
/// block where it has them.
fn geometry() -> Geometry {
    let p = pcr();
    let mut g = Geometry::probe(Mmio.prid(), Mmio.config());
    g.pte_cache = p.AlignedCachePolicy;
    if p.FirstLevelDcacheSize != 0 && p.FirstLevelDcacheFillSize != 0 && p.FirstLevelIcacheSize != 0 && p.FirstLevelIcacheFillSize != 0 {
        g.d_size = p.FirstLevelDcacheSize;
        g.d_line = p.FirstLevelDcacheFillSize;
        g.i_size = p.FirstLevelIcacheSize;
        g.i_line = p.FirstLevelIcacheFillSize;
    }
    g
}

use crate::isr::{self, CLOCK, ENABLES, PERF, COUNT_RATE, CLOCK_INTERVAL, PROFILE_TICKS};
static mut RESET_DISPLAY: *mut c_void = core::ptr::null_mut();

type Screen = Console<'static, gbe::display::Display<Mmio>>;
/// The boot text on the GBE, when the loader's tree describes it and gives a font.
static mut SCREEN: Option<Screen> = None;
/// False while a video driver has the display; the next text takes it back.
static mut HAL_OWNS_DISPLAY: bool = true;
/// The font's glyph rows and the console's character cells, in bss rather than on the kernel stack.
static mut GLYPHS: font::Rows = [[0; 16]; 256];
static mut CELLS: hal_display::console::Cells = [0; hal_display::console::MAX_CELLS];
/// Serialises the screen and the serial port; a holder that never leaves (a bug check from an interrupt) is taken over.
static DISPLAY_LOCK: hal_display::lock::Lock = hal_display::lock::Lock::new();

/// The boot text head the loader's display controller names, when it is the GBE and the loader gave a font.
unsafe fn open_screen(block: u32) -> Option<Screen> {
    let mem = |a: u32| *(a as *const u8);
    let mut data = [0u8; 128];
    let n = loader::display_node_named(&mem, block, gbe::display::IDENTIFIER.as_bytes(), &mut data)?;
    let head = gbe::display::Display::new(Mmio, gbe::parse_list(&data[..n])?)?;
    let at = loader::font_address(&mem, block);
    if at == 0 {
        return None;
    }
    // the resource's own size field, capped
    let size = ((at + 2) as *const u32).read_unaligned().min(0x4000) as usize;
    let font = font::Font::parse(core::slice::from_raw_parts(at as *const u8, size), &mut *(&raw mut GLYPHS))?;
    Console::new(head, font, &mut *(&raw mut CELLS)).ok()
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

#[no_mangle]
pub unsafe extern "C" fn HalInitSystem(phase: u32, loader_block: *mut c_void) -> u8 {
    if phase != 0 {
        isr::arm_clock();
        trace!("phase 1");
        return TRUE;
    }
    let prcb = pcr().Prcb as *const u16;
    // PRCB: MinorVersion, MajorVersion
    if *prcb.add(1) != 1 {
        bug_check(MISMATCHED_HAL, 1, *prcb.add(1) as u32, 0, 0);
    }
    let mut b = Mmio;
    if let Err(id) = crime::rule::init(&mut b) {
        bug_check(CRIME_RULE_UNKNOWN, id as u32, (id >> 32) as u32, 0, 0);
    }
    *KeNumberTbEntries = cpu::tb_entries(b.prid());
    *KeNumberProcessIds = 256;
    let p = pcr();
    p.IrqlMask = irq::irql_mask();
    p.IrqlTable = irq::irql_table();
    crate::entry::install_cache_error_routine();
    (*HalDispatchTable).Version = 1;
    KeSetTimeIncrement(clock::TIME_INCREMENT, 10_000);

    // the firmware's measured rate: this HAL has none of its own to fall back on
    let Some(rate) = o2cpu::firmware_count_hz_now() else {
        bug_check(CPU_CLOCK_UNKNOWN, 0, 0, 0, 0)
    };
    p.StallScaleFactor = clock::stall_scale(rate);
    SCREEN = open_screen(loader_block as u32);
    COUNT_RATE = rate;
    CLOCK_INTERVAL = clock::interval_ticks(COUNT_RATE, clock::TIME_INCREMENT);
    PROFILE_TICKS = clock::profile_ticks(COUNT_RATE, clock::PROFILE_DEFAULT);
    isr::install();
    // armed in phase 1; until then keep Compare from matching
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

/// No ISA bus, so no AT disk ports: their translation fails and the `atdisk.sys` that `setupldr` always loads would
/// store through a NULL base. Claimed addresses make it skip its default probe.
#[no_mangle]
pub unsafe extern "C" fn HalReportResourceUsage() {
    let info = IoGetConfigurationInformation();
    (*info).AtDiskPrimaryAddressClaimed = TRUE;
    (*info).AtDiskSecondaryAddressClaimed = TRUE;
    // the UARTs are ours: stock Serial finds them claimed and skips them
    hal_common::target::report_hal_resources(banner::NAME, &serial::uart_ranges());
}

#[no_mangle]
pub unsafe extern "C" fn HalProcessorIdle() {
    trace!("report_usage");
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

unsafe fn mdl_pages<'a>(mdl: *const _MDL) -> &'a [u32] {
    let m = &*mdl;
    let n = ((m.ByteOffset + m.ByteCount + 4095) / 4096) as usize;
    core::slice::from_raw_parts((mdl as *const u32).add(core::mem::size_of::<_MDL>() / 4), n)
}

/// Cache work for `length` bytes at `va` inside the MDL's buffer.
unsafe fn flush_range(mdl: *const _MDL, va: u32, length: u32, read: bool, dma: bool) {
    let m = &*mdl;
    let first = (((va & !4095) - (m.StartVa as u32 & !4095)) / 4096) as usize;
    let pages = mdl_pages(mdl);
    let buf = IoBuf {
        start_va: va,
        byte_offset: va & 4095,
        byte_count: length,
        pages: &pages[first..],
        code: m.MdlFlags & MDL_IO_PAGE_READ != 0,
    };
    cache::flush_io_buffers(&mut Mmio, &geometry(), &buf, read, dma);
}

#[no_mangle]
pub unsafe extern "C" fn HalFlushIoBuffers(mdl: *mut _MDL, read: u8, dma: u8) {
    let m = &*mdl;
    flush_range(mdl, m.StartVa as u32 + m.ByteOffset, m.ByteCount, read != 0, dma != 0);
}

// ---- DMA and bus ----

#[no_mangle]
pub unsafe extern "C" fn HalGetDmaAlignmentRequirement() -> u32 {
    trace!("dma_align");
    geometry().dma_alignment()
}

/// Common buffers sit below 256 MiB, where CRIME and MACE leave RAM alone.
const COMMON_BUFFER_LIMIT: u64 = 0x0fff_ffff;

/// A bus master reaches the buffer as one run of bus addresses, so the pages must be physically
/// contiguous, which MmAllocateNonCachedMemory does not promise. Take contiguous KSEG0 memory,
/// write its cache lines back so none can overwrite the device's data later, and hand out the
/// uncached KSEG1 alias.
#[no_mangle]
pub unsafe extern "C" fn HalAllocateCommonBuffer(_adapter: *mut c_void, len: u32, logical: *mut LargeInt, _cached: u8) -> *mut c_void {
    trace!("common_buffer");
    let k0 = MmAllocateContiguousMemory(len, COMMON_BUFFER_LIMIT) as u32;
    if k0 == 0 {
        return core::ptr::null_mut();
    }
    cache::sweep_dcache_range(&mut Mmio, &geometry(), k0, len);
    let Some(bus_address) = bus::dma_logical(bus::kseg_phys(k0), mace::pci::DMA_VIEW_BASE) else {
        MmFreeContiguousMemory(k0 as *mut c_void);
        return core::ptr::null_mut();
    };
    *logical = LargeInt::from_u64(bus_address);
    bus::kseg1_alias(k0) as *mut c_void
}

#[no_mangle]
pub unsafe extern "C" fn HalFreeCommonBuffer(_adapter: *mut c_void, _len: u32, _logical: u64, va: *mut c_void, _cached: u8) {
    MmFreeContiguousMemory(bus::kseg0_of(va as u32) as *mut c_void);
}

#[no_mangle]
pub unsafe extern "C" fn HalFlushCommonBuffer() -> u8 {
    TRUE
}

/// Only a bus master gets an adapter object, a pool block the kernel never reads.
#[no_mangle]
pub unsafe extern "C" fn HalGetAdapter(desc: *const _DEVICE_DESCRIPTION, map_registers: *mut u32) -> *mut c_void {
    trace!("get_adapter master={} sg={} len={:#x}", (*desc).Master, (*desc).ScatterGather, (*desc).MaximumLength);
    if (*desc).Master == 0 {
        return core::ptr::null_mut();
    }
    let a = ExAllocatePool(0, core::mem::size_of::<dma::Adapter>() as u32).cast::<dma::Adapter>();
    if a.is_null() {
        return core::ptr::null_mut();
    }
    a.write(dma::Adapter::new());
    *map_registers = dma::MAP_REGISTERS;
    a.cast()
}

type DriverControl = unsafe extern "C" fn(*mut c_void, *mut c_void, *mut c_void, *mut c_void) -> u32;

/// There is nothing to wait for: the driver's routine runs at once with a non-null base.
#[no_mangle]
pub unsafe extern "C" fn HalAllocateAdapterChannel(adapter: *mut c_void, wcb: *mut _WAIT_CONTEXT_BLOCK, registers: u32, routine: DriverControl) -> i32 {
    trace!("adapter_channel");
    (*wcb).NumberOfMapRegisters = registers;
    routine((*wcb).DeviceObject, (*wcb).CurrentIrp, adapter, (*wcb).DeviceContext);
    STATUS_SUCCESS
}

/// An `IoMapTransfer` that asks for memory outside its MDL is a driver bug: parameters are the address,
/// the length asked for and the MDL's start and byte count.
const DMA_RANGE_BUGCHECK: u32 = 0x5749_4e44;

#[no_mangle]
pub unsafe extern "C" fn IoMapTransfer(_adapter: *mut c_void, mdl: *mut _MDL, _base: *mut c_void, current_va: u32, length: *mut u32, write_to_device: u8) -> LargeInt {
    let m = &*mdl;
    let view = dma::Mdl { start_va: m.StartVa as u32, byte_offset: m.ByteOffset, byte_count: m.ByteCount, pages: mdl_pages(mdl) };
    let current_va = dma::buffer_va(&view, current_va, CRASH_DUMP);
    let Some(r) = dma::map(&view, current_va, *length, CRASH_DUMP) else {
        bug_check(DMA_RANGE_BUGCHECK, current_va, *length, m.StartVa as u32, m.ByteCount)
    };
    trace!("map_transfer va={:#x} len={:#x} -> {:#x}+{:#x} w={}", current_va, *length, r.phys, r.len, write_to_device);
    *length = r.len;
    if r.in_mdl {
        flush_range(mdl, current_va, r.len, write_to_device == 0, true);
    } else {
        dma::flush_kseg0(&mut Mmio, &geometry(), current_va, r.len);
    }
    let Some(bus_address) = bus::dma_logical(r.phys, mace::pci::DMA_VIEW_BASE) else {
        bug_check(DMA_RANGE_BUGCHECK, current_va, *length, m.StartVa as u32, m.ByteCount)
    };
    LargeInt::from_u64(bus_address)
}

#[no_mangle]
pub unsafe extern "C" fn IoFlushAdapterBuffers(_adapter: *mut c_void, mdl: *mut _MDL, _base: *mut c_void, current_va: u32, length: u32, write_to_device: u8) -> u8 {
    // diskdump.sys flushes address 0, length 0 after a command that mapped nothing
    if length != 0 {
        flush_range(mdl, current_va, length, write_to_device == 0, true);
    }
    TRUE
}

#[no_mangle]
pub unsafe extern "C" fn IoFreeAdapterChannel(_adapter: *mut c_void) {}

#[no_mangle]
pub unsafe extern "C" fn IoFreeMapRegisters(_adapter: *mut c_void, _base: *mut c_void, _registers: u32) {}

/// Set when the crash dump path asks for its registers (inside the bug check): only a dump may map memory
/// its MDL does not describe.
static mut CRASH_DUMP: bool = false;
/// The station address once the ID chip has been read.
static mut EADDR: Option<[u8; 6]> = None;

/// The dump path's map registers. The hardware has none, so the adapter itself is the base a later
/// `IoMapTransfer` is given, and the count is the adapter's, held to what was asked. NULL and zero for
/// a pointer that is not an adapter of ours.
#[no_mangle]
pub unsafe extern "C" fn HalAllocateCrashDumpRegisters(adapter: *mut c_void, registers: *mut u32) -> *mut c_void {
    let a = adapter.cast::<dma::Adapter>();
    let n = dma::dump_registers(a.as_ref(), *registers);
    *registers = n;
    if n == 0 {
        return core::ptr::null_mut();
    }
    CRASH_DUMP = true;
    adapter
}

#[no_mangle]
pub unsafe extern "C" fn HalReadDmaCounter(_adapter: *mut c_void) -> u32 {
    trace!("read_dma");
    0
}

#[no_mangle]
pub unsafe extern "C" fn HalTranslateBusAddress(interface: u32, bus_number: u32, addr: u64, space: *mut u32, out: *mut u64) -> u8 {
    trace!("translate if={} bus={} addr={:#x} space={}", interface, bus_number, addr, *space);
    match bus::translate(interface, bus_number, addr, *space) {
        Some((phys, sp)) => {
            *space = sp;
            *out = phys;
            TRUE
        }
        None => FALSE,
    }
}

const PCI_CONFIGURATION: u32 = 4;
const STATUS_NO_SUCH_DEVICE: i32 = 0xc000_000eu32 as i32;
static mut PCI_ALLOC: pci::Allocator = pci::Allocator::new();

unsafe fn bus_data(ty: u32, bus: u32, slot: u32, buf: *mut u8, offset: u32, len: u32, write: bool) -> u32 {
    if ty != PCI_CONFIGURATION || bus != 0 || offset >= 256 {
        return 0;
    }
    let (dev, func) = pci::split_slot(slot);
    let n = len.min(256 - offset);
    trace!("bus_data w={} slot={:#x} off={:#x} len={}", write as u32, slot, offset, len);
    at_high(|| {
        let mut b = Mmio;
        if !pci::present(&mut b, dev, func) {
            // no device: report an invalid vendor id, as the other HALs do
            if !write && offset == 0 && len >= 2 {
                *buf = 0xff;
                *buf.add(1) = 0xff;
                return 2;
            }
            return 0;
        }
        let bytes = core::slice::from_raw_parts_mut(buf, n as usize);
        if write {
            pci::write_bytes(&mut b, dev, func, offset, bytes);
        } else {
            pci::read_bytes(&mut b, dev, func, offset, bytes);
        }
        n
    })
}

#[no_mangle]
pub unsafe extern "C" fn HalGetBusData(ty: u32, bus: u32, slot: u32, buf: *mut c_void, len: u32) -> u32 {
    bus_data(ty, bus, slot, buf as *mut u8, 0, len, false)
}

#[no_mangle]
pub unsafe extern "C" fn HalGetBusDataByOffset(ty: u32, bus: u32, slot: u32, buf: *mut c_void, off: u32, len: u32) -> u32 {
    bus_data(ty, bus, slot, buf as *mut u8, off, len, false)
}

#[no_mangle]
pub unsafe extern "C" fn HalSetBusData(ty: u32, bus: u32, slot: u32, buf: *mut c_void, len: u32) -> u32 {
    bus_data(ty, bus, slot, buf as *mut u8, 0, len, true)
}

#[no_mangle]
pub unsafe extern "C" fn HalSetBusDataByOffset(ty: u32, bus: u32, slot: u32, buf: *mut c_void, off: u32, len: u32) -> u32 {
    bus_data(ty, bus, slot, buf as *mut u8, off, len, true)
}

/// The device's BARs and interrupt as a resource list. BARs the firmware left unassigned are
/// given addresses here (an approximation until the firmware does it).
#[no_mangle]
pub unsafe extern "C" fn HalAssignSlotResources(
    _registry: *mut c_void, _class: *mut c_void, _driver: *mut c_void, _device: *mut c_void,
    bus_type: u32, bus: u32, slot: u32, resources: *mut *mut c_void,
) -> i32 {
    if bus_type != _INTERFACE_TYPE_PCIBus as u32 || bus != 0 {
        return STATUS_NOT_SUPPORTED;
    }
    let (dev, func) = pci::split_slot(slot);
    trace!("assign_slot dev={} func={}", dev, func);
    let mut raw = [0u8; 4 + 8 + 8 + 16 * 7];
    let len = at_high(|| {
        let mut b = Mmio;
        if !pci::present(&mut b, dev, func) {
            return None;
        }
        let mut bars = [pci::Bar { kind: pci::Kind::Io, address: 0, len: 0 }; 6];
        let n = pci::claim(&mut b, dev, func, &mut *(&raw mut PCI_ALLOC), &mut bars);
        Some(pci::resource_list(bus, &bars[..n], pci::interrupt_bit(dev), &mut raw))
    });
    let Some(len) = len else { return STATUS_NO_SUCH_DEVICE };
    let list = ExAllocatePool(0, len as u32) as *mut u8;
    if list.is_null() {
        return 0xc000_009au32 as i32; // STATUS_INSUFFICIENT_RESOURCES
    }
    core::ptr::copy_nonoverlapping(raw.as_ptr(), list, len);
    *resources = list as *mut c_void;
    STATUS_SUCCESS
}

#[no_mangle]
pub unsafe extern "C" fn HalAdjustResourceList(_list: *mut *mut c_void) -> i32 {
    trace!("adjust_list");
    STATUS_SUCCESS
}

// ---- interrupts, clock and time ----

#[no_mangle]
pub unsafe extern "C" fn HalGetInterruptVector(_interface: u32, _bus: u32, _level: u32, vector: u32, irql: *mut u8, affinity: *mut u32) -> u32 {
    trace!("get_vector level={} vector={}", _level, vector);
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
    trace!("enable vector={:#x}", vector);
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

/// The interval applies from the next `HalStartProfileInterrupt`; a profile already running keeps its own.
#[no_mangle]
pub unsafe extern "C" fn HalSetProfileInterval(interval: u32) -> u32 {
    PROFILE_TICKS = clock::profile_ticks(COUNT_RATE, interval);
    clock::profile_interval(COUNT_RATE, PROFILE_TICKS)
}

/// `ProfileTime` (KPROFILE_SOURCE 0) is the only source driven: the others are CPU event counters.
const PROFILE_TIME: u32 = 0;

#[no_mangle]
pub unsafe extern "C" fn HalStartProfileInterrupt(source: u32) {
    if source == PROFILE_TIME && PROFILE_TICKS != 0 {
        let ticks = PROFILE_TICKS;
        at_high(|| (*(&raw mut CLOCK)).start_profile(&mut Mmio, ticks));
    }
}

#[no_mangle]
pub unsafe extern "C" fn HalStopProfileInterrupt(source: u32) {
    if source == PROFILE_TIME {
        at_high(|| (*(&raw mut CLOCK)).stop_profile(&mut Mmio));
    }
}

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
        (*frequency).QuadPart = COUNT_RATE as i64;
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
    // The stock PROM forces eaddr from the ID chip, so the flash body does not hold it. Count is not
    // calibrated before HalInitSystem, and the one-wire slots need it: no scale, no answer.
    if ds2502::is_eaddr(n) && pcr().StallScaleFactor != 0 {
        let mut b = Mmio;
        let mut line = ds2502::IsaLine::new(&mut b, pcr().StallScaleFactor);
        if let Some(t) = ds2502::eaddr_variable(&mut line, &mut *core::ptr::addr_of_mut!(EADDR)) {
            if t.len() + 1 > length as usize {
                return ENOMEM;
            }
            core::ptr::copy_nonoverlapping(t.as_ptr(), buffer, t.len());
            *buffer.add(t.len()) = 0;
            return ESUCCESS;
        }
    }
    at_high(|| {
        let mut b = Mmio;
        let len = match env::load(&mut b, &mut seg) {
            Ok(l) => l,
            Err(_) => return ENOENT,
        };
        match env::get(&seg, len, arcfw::env::stored_name(n)) {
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
        match env::set(&mut seg, len, arcfw::env::stored_name(n), v) {
            Err(_) => ENOSPC,
            Ok(()) => match env::program(&mut b, &seg, len, pcr().StallScaleFactor) {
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
const POWER_DOWN: u32 = 1;

#[no_mangle]
pub unsafe extern "C" fn HalReturnToFirmware(routine: u32) -> ! {
    let mut b = Mmio;
    match routine {
        RESTART | REBOOT | INTERACTIVE => reset::cold_reset(&mut b, &geometry()),
        _ => {
            if routine == POWER_DOWN {
                b.set_status(0);
                poweroff::power_off(&mut b, pcr().StallScaleFactor);
                for &c in b"\r\n *** Power supply did not shut down ***" {
                    kd::put_byte(&mut b, c);
                }
            }
            for &c in b"\r\nIt is now safe to turn off your computer.\r\n" {
                kd::put_byte(&mut b, c);
            }
            b.set_status(0);
        }
    }
    loop {}
}

/// Text goes to the GBE when the loader described it, and always to the serial port.
#[no_mangle]
pub unsafe extern "C" fn HalDisplayString(s: *const u8) {
    let _lock = DISPLAY_LOCK.enter(hal_display::lock::SPINS);
    if let Some(c) = (*(&raw mut SCREEN)).as_mut() {
        let taking_back = !HAL_OWNS_DISPLAY;
        // Raised against the driver's thread; only a bug check's text keeps it, as the next access to user memory would fault at HIGH_LEVEL.
        let _raised = Raised::new(|level| KeSwapIrql(level), IRQL_HIGH, taking_back, cstr(s));
        if taking_back {
            HAL_OWNS_DISPLAY = true;
            if !RESET_DISPLAY.is_null() {
                let reset: unsafe extern "C" fn(u32, u32) -> u8 = core::mem::transmute(RESET_DISPLAY);
                let (cols, rows) = c.size();
                reset(cols, rows);
            }
            let _ = c.reclaim();
        }
        c.write(cstr(s));
    }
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
    let _lock = DISPLAY_LOCK.enter(hal_display::lock::SPINS);
    let (cols, rows, c, r) = match (*(&raw const SCREEN)).as_ref() {
        Some(c) => (c.size().0, c.size().1, c.cursor().0, c.cursor().1),
        None => (80, 25, 0, 0),
    };
    (*w, *h, *col, *row) = (cols, rows, c, r);
}

#[no_mangle]
pub unsafe extern "C" fn HalSetDisplayParameters(column: u32, row: u32) {
    let _lock = DISPLAY_LOCK.enter(hal_display::lock::SPINS);
    if let Some(c) = (*(&raw mut SCREEN)).as_mut() {
        c.set_cursor(column, row);
    }
}

#[no_mangle]
pub unsafe extern "C" fn HalAcquireDisplayOwnership(reset: *mut c_void) {
    RESET_DISPLAY = reset;
    HAL_OWNS_DISPLAY = false;
    // not at once: the kernel should have the video driver running when the STOP comes
    #[cfg(feature = "stop-test")]
    {
        crate::isr::STOP_TICKS = 1;
    }
}

#[no_mangle]
pub unsafe extern "C" fn HalMakeBeep(_frequency: u32) -> u8 {
    FALSE
}

#[no_mangle]
pub unsafe extern "C" fn HalCallBios() -> u8 {
    FALSE
}

/// The physical address of the UART the kernel debugger initialised (zero: none), which stock Serial compares with its ports.
#[no_mangle]
pub static mut KdComPortInUse: u32 = 0;

#[no_mangle]
pub unsafe extern "C" fn KdPortInitialize(params: *const u32, _loader_block: *mut c_void, initialize: u8) -> u8 {
    if initialize != 0 {
        let baud = if params.is_null() || *params.add(1) == 0 { 19200 } else { *params.add(1) };
        kd::init(&mut Mmio, baud);
        // stock Serial skips the port the debugger has
        KdComPortInUse = serial::debugger_port();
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
