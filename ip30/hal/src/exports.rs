//! The 69 names the kernel and drivers import from the HAL. Each is a thin wrapper that reads
//! kernel state, calls the logic in the other modules against the hardware backend, and writes
//! the results back. What milestone 1 does not need stops the machine with `STUB_BUGCHECK` and
//! the export's ordinal, or returns a plain "not available".
use crate::cache::{self, Geometry, IoBuf};
use crate::init::{self, Kernel, HAL_BUGCHECK};
use crate::nt::*;
use bridge::pci;
use crate::buses::{AssignError, Buses};
use crate::platform::Platform;
use crate::{bigbar, bootvars, clock, console, dma, entry, irq, reset, rtc, serial};
use hal_display::takeback::Raised;
use hal_display::{font, loader, Console, Head};
use core::ffi::c_void;
use core::panic::PanicInfo;
use mips_cpu::{wired, Cp0};
use mmio::Mmio;
use mmio::Io;

const TRUE: u8 = 1;
const FALSE: u8 = 0;
const STATUS_SUCCESS: i32 = 0;
/// `ORIG`: the bug check for a HAL export that is not built yet. Parameter 1 is its ordinal.
const STUB_BUGCHECK: u32 = HAL_BUGCHECK;
const WHY_NOT_INITIALISED: u32 = 0x100;
const MDL_IO_PAGE_READ: i16 = 0x40;

/// One line on the UART per call of the exports that matter for bringing a driver up (feature `trace`).
macro_rules! trace {
    ($($a:tt)*) => {
        #[cfg(feature = "trace")]
        {
            if let Some(u) = state_opt().and_then(|s| s.uart) {
                let mut t = crate::fault::Text::new();
                let _ = core::fmt::Write::write_fmt(&mut t, format_args!($($a)*));
                console::put_str(&mut Mmio, u, t.bytes());
            }
        }
    };
}

#[panic_handler]
fn panic(info: &PanicInfo) -> ! {
    let line = info.location().map_or(0, |l| l.line());
    bug_check(STUB_BUGCHECK, 0, line, 0, 0)
}



/// Everything the HAL keeps between calls.
pub struct State {
    pub platform: Platform,
    /// The PCI buses: the onboard Bridge's and the expansions', each with its own windows and small window through KSEG1
    /// (the Octane's devices need no mapping).
    buses: Buses,
    pub enables: irq::Enables,
    pub clock: clock::Clock,
    /// The second processor's own Count/Compare clock and IPI mask.
    pub clock_b: clock::Clock,
    b_ready: bool,
    /// The kernel has started processor 1, so a driver may connect its interrupt there.
    b_started: bool,
    stall_scale: u32,
    /// Count ticks per second as calibrated, and the profile interval in Count ticks that the next start uses.
    count_rate: u32,
    profile_ticks: u32,
    pub uart: Option<u64>,
    /// The IOC3's BAR0 as a PCI address: what the serial nodes and the reported ranges are relative to.
    ioc3_bar: u32,
    /// A memory BAR too big for a device window, once phase 1 has planned it; its `va` is the wired page's, set when the range is reserved.
    big: Option<pci::Big>,
    big_planned: bool,
    reset_display: *mut c_void,
    /// The boot text on the V12 or the IMPACT board, when the loader's tree describes one and gave a font.
    screen: Option<Screen>,
    /// False while a video driver has the display; the next text takes it back.
    hal_owns_display: bool,
}

/// The boards' FIFO waits are bounded by their poll counts, so the stall does nothing.
pub struct Port;

impl Io for Port {
    fn io_read(&mut self, pa: u64, bytes: u8) -> u64 {
        Mmio.io_read(pa, bytes)
    }
    fn io_write(&mut self, pa: u64, bytes: u8, v: u64) {
        Mmio.io_write(pa, bytes, v)
    }
    fn sync(&mut self) {
        Mmio.sync()
    }
}

impl odsy::Stall for Port {
    fn stall_us(&mut self, _us: u32) {}
}

/// HEART's widget number, the VPro board's host when it restarts the board.
const HEART_WIDGET: u32 = 8;

/// The text head of whichever board the loader's display node names.
pub enum Screen {
    Odsy(Console<'static, odsy::head::TextHead<Port>>),
    Mgras(Console<'static, mgras::head::TextHead<Port>>),
}

macro_rules! screen {
    ($s:expr, $c:ident => $e:expr) => {
        match $s {
            Screen::Odsy($c) => $e,
            Screen::Mgras($c) => $e,
        }
    };
}

impl Screen {
    fn size(&self) -> (u32, u32) {
        screen!(self, c => c.size())
    }
    fn cursor(&self) -> (u32, u32) {
        screen!(self, c => c.cursor())
    }
    fn set_cursor(&mut self, col: u32, row: u32) {
        screen!(self, c => c.set_cursor(col, row))
    }
    fn write(&mut self, s: &[u8]) {
        screen!(self, c => c.write(s))
    }
    fn reclaim(&mut self) -> Result<(), hal_display::Fault> {
        screen!(self, c => c.reclaim())
    }
    fn driver_ran(&mut self) {
        screen!(self, c => c.head().driver_ran())
    }
}

static mut STATE: Option<State> = None;
/// The font's glyph rows: 4 KiB, which must not be built on the kernel stack.
static mut GLYPHS: font::Rows = [[0; 16]; 256];
/// The console's character cells: 24 KB of zeroes in the image's bss, not on the kernel stack.
static mut CELLS: hal_display::console::Cells = [0; hal_display::console::MAX_CELLS];

pub fn state_opt() -> Option<&'static mut State> {
    unsafe { (*(&raw mut STATE)).as_mut() }
}

pub fn state() -> &'static mut State {
    st()
}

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

/// The range comes from the kernel's system PTE pool through `MmMapIoSpace`.
struct PtePool;

impl wired::Reserve for PtePool {
    fn map(&mut self, pa: u64, len: u32) -> Option<u32> {
        let mut at: _LARGE_INTEGER = unsafe { core::mem::zeroed() };
        at.QuadPart = pa as i64;
        let va = unsafe { MmMapIoSpace(at, len, 0) };
        (!va.is_null()).then_some(va as u32)
    }
    fn unmap(&mut self, va: u32, len: u32) {
        unsafe { MmUnmapIoSpace(va as *mut c_void, len) }
    }
}

/// This processor's wired entry for the big BAR, once its range exists. The TLB is per processor.
unsafe fn install_big(s: &State, b: &mut Mmio) {
    if let Some(g) = s.big.filter(|g| g.va != 0) {
        bigbar::install(b, g.va, g.io_page);
    }
}

// ---- start up ----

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
        p.DataBusError = Some(entry::bus_error);
        p.InstructionBusError = Some(entry::bus_error);
        unsafe { KeSetCacheErrorRoutine(entry::hal_cache_error_vector) };
    }
    fn install_interrupt_entries(&mut self) {
        let p = pcr();
        p.InterruptRoutine[irq::IRQL_DEVICE as usize] = Some(unsafe { core::mem::transmute(entry::hal_device_entry as unsafe extern "C" fn()) });
        p.InterruptRoutine[irq::IRQL_HIGH as usize] = Some(unsafe { core::mem::transmute(entry::hal_high_entry as unsafe extern "C" fn()) });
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

/// The platform words the firmware stage put on the system node, else the Octane's defaults.
unsafe fn platform_from(loader_block: *mut c_void) -> Platform {
    let root = *((loader_block as usize + LOADER_CONFIGURATION_ROOT) as *const *const ConfigNode);
    if root.is_null() || (*root).data.is_null() {
        return Platform::OCTANE;
    }
    let data = core::slice::from_raw_parts((*root).data, (*root).data_length as usize);
    Platform::from_resource_list(data).unwrap_or(Platform::OCTANE)
}

#[no_mangle]
pub unsafe extern "C" fn HalInitSystem(phase: u32, loader_block: *mut c_void) -> u8 {
    let mut b = Mmio;
    if phase != 0 {
        // Phase 1: the memory manager is up; the clock starts. IP7 reaches the CPU once the kernel
        // lowers IRQL. The second processor's clock and IPI mask wait for `secondary_ready`: its HAL
        // interrupt entries do not exist yet, and a line raised before they do is never cleared.
        let s = st();
        if !s.big_planned {
            // a BAR no device window holds (QEMU's VGA card's frame buffer) goes through the widget's 2 GiB window and a wired page of its own
            s.big_planned = true;
            let slots = s.platform.slots();
            s.big = at_high(|| bigbar::plan(&mut b, &slots));
            trace!("HAL: big BAR {:x?}\n", s.big);
            if let Some(g) = s.big.as_mut() {
                // any 4 KiB-aligned physical address outside RAM: the PTEs MmMapIoSpace writes are never loaded, the wired entry covers the range
                match wired::reserve(&mut PtePool, bridge::bridge_base(s.platform.bridge_widget)) {
                    Some(va) => g.va = va,
                    None => bug_check(HAL_BUGCHECK, init::WHY_NO_WIRED_RANGE, 0, 0, 0),
                }
            }
            s.buses.set_big(s.big);
        }
        at_high(|| install_big(s, &mut b));
        if pcr().Number == 0 {
            s.clock = clock::Clock::arm(&mut b, s.clock.interval);
            at_high(|| s.enables.enable_own(&mut b, 0));
        }
        return TRUE;
    }
    let platform = platform_from(loader_block);
    match init::phase0(&mut b, &mut Kern, &platform) {
        Err(e) => bug_check(e.code, e.a, e.b, 0, 0),
        Ok(ph) => {
            *(&raw mut STATE) = Some(State {
                platform: ph.platform,
                buses: Buses::new(&ph.platform, ph.windows, ph.expansion_windows),
                enables: irq::Enables::default(),
                clock: clock::Clock::new(ph.cal.interval),
                clock_b: clock::Clock::new(ph.cal.interval),
                b_ready: false,
                b_started: false,
                stall_scale: ph.cal.stall_scale,
                count_rate: ph.cal.rate,
                profile_ticks: clock::profile_ticks(ph.cal.rate, clock::PROFILE_DEFAULT),
                uart: ph.uart,
                ioc3_bar: ph.ioc3_bar,
                big: None,
                big_planned: false,
                reset_display: core::ptr::null_mut(),
                screen: open_screen(loader_block as u32),
                hal_owns_display: true,
            });
            // UART only: the display shows what the kernel prints, and checks read this line from the UART.
            let line = crate::banner::format(&ph.banner);
            if let Some(u) = ph.uart {
                console::init(&mut b, u);
                console::put_str(&mut b, u, line.bytes());
            }
        }
    }
    TRUE
}

/// The boot text head the loader's display controller names, when the loader gave a font.
unsafe fn open_screen(block: u32) -> Option<Screen> {
    let mem = |a: u32| *(a as *const u8);
    let at = loader::font_address(&mem, block);
    if at == 0 {
        return None;
    }
    let mut cfg = [0u8; 128];
    // the resource's own size field, capped
    let size = ((at + 2) as *const u32).read_unaligned().min(0x4000) as usize;
    let font = || font::Font::parse(core::slice::from_raw_parts(at as *const u8, size), &mut *(&raw mut GLYPHS));
    if let Some(n) = loader::display_node_named(&mem, block, mgras::display::IDENTIFIER.as_bytes(), &mut cfg) {
        let d = mgras::display::Config::parse_list(&cfg[..n])?;
        let head = mgras::head::TextHead::new(Port, d.base as u64, d.lane, d.width, d.height).with_takeback(d.takeback());
        return Console::new(head, font()?, &mut *(&raw mut CELLS)).ok().map(Screen::Mgras);
    }
    let n = loader::display_node_named(&mem, block, odsy::display::IDENTIFIER.as_bytes(), &mut cfg)?;
    let d = odsy::display::Config::parse_list(&cfg[..n])?;
    let win = odsy::Window { base: d.base as u64, lane: d.lane };
    let head = odsy::head::TextHead::new(Port, odsy::fifo::Fifo::standard(win), d.width, d.height).with_takeback(win, HEART_WIDGET);
    Console::new(head, font()?, &mut *(&raw mut CELLS)).ok().map(Screen::Odsy)
}

#[no_mangle]
pub unsafe extern "C" fn HalInitializeProcessor(number: u32) {
    // Processor 0 is set up by HalInitSystem. The second one's interrupt table is rebuilt by the kernel after
    // this call, so its entries, IPI mask and clock wait for its first idle (`secondary_ready`).
    if number == 0 {
        return;
    }
    init::secondary(&mut Mmio);
    let s = st();
    let mut k = Kern;
    k.install_irql_tables(irq::irql_mask(), irq::irql_table());
    at_high(|| install_big(s, &mut Mmio));
}

/// The second processor's interrupts, once the kernel has finished with its PCR: the HAL's entries in
/// `InterruptRoutine`, the error routines, its IPI mask and its clock.
unsafe fn secondary_ready() {
    let mut b = Mmio;
    let s = st();
    let mut k = Kern;
    // not in HalInitializeProcessor: the kernel puts its own 50 back after that call, so stalls run short
    k.set_stall_scale(s.stall_scale);
    k.install_error_routines();
    k.install_interrupt_entries();
    // phase 1 may have reserved the range after this processor's own initialisation
    at_high(|| install_big(s, &mut b));
    at_high(|| {
        s.enables.enable_own(&mut b, 1);
        s.clock_b = clock::Clock::arm(&mut b, s.clock.interval);
        s.b_ready = true;
    });
    trace!("HAL: processor 1 takes interrupts\n");
}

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
    let ranges = state_opt().and_then(|s| serial::ranges(s.ioc3_bar));
    report_hal_resources(crate::banner::NAME, ranges.as_ref().map_or(&[][..], |r| &r[..]));
}

#[no_mangle]
pub unsafe extern "C" fn HalProcessorIdle() {
    let mut b = Mmio;
    if pcr().Number != 0 && !st().b_ready {
        secondary_ready();
    }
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

/// The pages an MDL describes, which follow its header.
unsafe fn mdl_pages<'a>(mdl: *mut _MDL) -> &'a [u32] {
    let m = &*mdl;
    let n = ((m.ByteOffset + m.ByteCount + 4095) / 4096) as usize;
    core::slice::from_raw_parts((mdl as *const u32).add(core::mem::size_of::<_MDL>() / 4), n)
}

/// A common buffer is cached, physically contiguous memory inside the Bridge direct map: HEART is
/// taken as coherent (unknown after the PROM; QEMU models no caches), so no uncached alias is needed.
#[no_mangle]
pub unsafe extern "C" fn HalAllocateCommonBuffer(_adapter: *mut c_void, len: u32, logical: *mut LargeInt, _cached: u8) -> *mut c_void {
    // physical memory below 2 GiB: the direct map reaches at most that far above its base
    let va = MmAllocateContiguousMemory(len, 0x7fff_ffff);
    trace!("HAL: common buffer {} bytes at {:#x}\n", len, va as usize);
    if va.is_null() {
        return va;
    }
    let phys = MmGetPhysicalAddress(va).QuadPart as u64;
    match (dma::logical(phys), dma::logical(phys + len as u64 - 1)) {
        (Some(l), Some(_)) => {
            *logical = LargeInt::from_u64(l as u64);
            va
        }
        _ => {
            MmFreeContiguousMemory(va);
            core::ptr::null_mut()
        }
    }
}

#[no_mangle]
pub unsafe extern "C" fn HalFreeCommonBuffer(_adapter: *mut c_void, _len: u32, _logical: u64, va: *mut c_void, _cached: u8) {
    MmFreeContiguousMemory(va);
}

#[no_mangle]
pub unsafe extern "C" fn HalFlushCommonBuffer() -> u8 {
    TRUE
}

static mut ADAPTER: dma::Adapter = dma::Adapter { magic: dma::ADAPTER_MAGIC, map_registers: 0 };
/// What a `MapRegisterBase` points at: nothing is mapped, but drivers test it for non-NULL.
static mut MAP_REGISTER_BASE: u32 = 0;

/// Only bus masters exist on this machine: slave DMA has no controller. A scatter/gather master
/// gets the one adapter.
#[no_mangle]
pub unsafe extern "C" fn HalGetAdapter(desc: *mut _DEVICE_DESCRIPTION, map_registers: *mut u32) -> *mut c_void {
    let d = &*desc;
    trace!("HAL: get adapter master {} sg {} maxlen {}\n", d.Master, d.ScatterGather, d.MaximumLength);
    if d.Master == 0 {
        return core::ptr::null_mut();
    }
    let n = dma::map_registers(d.MaximumLength);
    *map_registers = n;
    (*(&raw mut ADAPTER)).map_registers = n;
    (&raw mut ADAPTER).cast()
}

/// With no map registers there is nothing to wait for: the driver's routine runs at once, with
/// the device, IRP and context the kernel left in the wait context block.
#[no_mangle]
pub unsafe extern "C" fn HalAllocateAdapterChannel(_adapter: *mut c_void, wcb: *mut _WAIT_CONTEXT_BLOCK, _registers: u32, routine: PDRIVER_CONTROL) -> i32 {
    if let Some(f) = routine {
        let w = &*wcb;
        f(w.DeviceObject.cast(), w.CurrentIrp.cast(), (&raw mut MAP_REGISTER_BASE).cast(), w.DeviceContext);
    }
    STATUS_SUCCESS
}

#[no_mangle]
pub unsafe extern "C" fn IoFreeAdapterChannel(_adapter: *mut c_void) {}

#[no_mangle]
pub unsafe extern "C" fn IoFreeMapRegisters(_adapter: *mut c_void, _base: *mut c_void, _registers: u32) {}

/// A coherent machine has nothing to flush when a transfer ends.
#[no_mangle]
pub unsafe extern "C" fn IoFlushAdapterBuffers(_adapter: *mut c_void, _mdl: *mut _MDL, _base: *mut c_void, _va: *mut c_void, _len: u32, _write: u8) -> u8 {
    TRUE
}

/// The physical run at `va`, as the Bridge's bus address, and its length in `*length`. A run
/// outside the direct map cannot be reached by the device: stop rather than hand out a bad address.
#[no_mangle]
pub unsafe extern "C" fn IoMapTransfer(_adapter: *mut c_void, mdl: *mut _MDL, _base: *mut c_void, va: *mut c_void, length: *mut u32, _write: u8) -> _LARGE_INTEGER {
    let m = &*mdl;
    let view = dma::Mdl { start_va: m.StartVa as u32, byte_offset: m.ByteOffset, byte_count: m.ByteCount, pages: mdl_pages(mdl) };
    trace!("HAL: map transfer va {:#x} len {}\n", va as usize, *length);
    let mut out: _LARGE_INTEGER = core::mem::zeroed();
    let map = if CRASH_DUMP { dma::map_crash_dump } else { dma::map };
    match map(&view, va as u32, *length) {
        Some((logical, n)) => {
            *length = n;
            out.QuadPart = logical as i64;
        }
        None => bug_check(init::HAL_BUGCHECK, init::WHY_DMA_RANGE, va as u32, *length, 0),
    }
    out
}

/// Set when the crash dump path starts (its first call is for its registers): only a dump may map outside its MDL.
static mut CRASH_DUMP: bool = false;

/// The dump path's map registers: none exist, so the token is the dummy one the adapter channel hands out, and the
/// count asked for stands. NT calls this inside the bug check, so it takes no lock.
#[no_mangle]
pub unsafe extern "C" fn HalAllocateCrashDumpRegisters(adapter: *mut c_void, registers: *mut u32) -> *mut c_void {
    CRASH_DUMP = true;
    let a = adapter.cast::<dma::Adapter>();
    if a.is_null() || (*a).magic != dma::ADAPTER_MAGIC {
        *registers = 0;
        return core::ptr::null_mut();
    }
    (&raw mut MAP_REGISTER_BASE).cast()
}

#[no_mangle]
pub unsafe extern "C" fn HalReadDmaCounter(_adapter: *mut c_void) -> u32 {
    0
}

#[no_mangle]
pub unsafe extern "C" fn HalTranslateBusAddress(interface: u32, bus_number: u32, addr: u64, space: *mut u32, out: *mut u64) -> u8 {
    let s = st();
    // stock Serial maps the IOC3's UARTs as Internal memory addresses: refuse that so it leaves the ports alone
    if interface == INTERNAL && serial::refuses_internal(s.ioc3_bar, addr, *space) {
        return FALSE;
    }
    let r = at_high(|| s.buses.translate(&mut Mmio, interface, bus_number, addr, *space));
    trace!("HAL: translate if {} bus {} addr {:#x} space {} -> {:x?}\n", interface, bus_number, addr, *space, r);
    match r {
        Some((phys, sp)) => {
            *space = sp;
            *out = phys;
            TRUE
        }
        None => FALSE,
    }
}

const PCI_CONFIGURATION: u32 = 4;
/// `INTERFACE_TYPE` Internal: a device on the system board itself.
const INTERNAL: u32 = 0;

/// Configuration space of the PCI buses, one per Bridge: the other bus data types (EISA, POS, CMOS) do not exist here.
unsafe fn bus_data(ty: u32, bus: u32, slot: u32, buf: *mut c_void, offset: u32, len: u32, write: bool) -> u32 {
    if ty != PCI_CONFIGURATION || len == 0 {
        return 0;
    }
    let s = st();
    let Some(p) = u8::try_from(bus).ok().and_then(|b| s.platform.bus_slots(b)) else { return 0 };
    let n = at_high(|| {
        if write {
            pci::config_write(&mut Mmio, &p, slot, offset, core::slice::from_raw_parts(buf as *const u8, len as usize)) as u32
        } else {
            pci::config_read(&mut Mmio, &p, slot, offset, core::slice::from_raw_parts_mut(buf as *mut u8, len as usize)) as u32
        }
    });
    trace!("HAL: bus data {} slot {:#x} off {} len {} -> {}\n", if write { "set" } else { "get" }, slot, offset, len, n);
    n
}

#[no_mangle]
pub unsafe extern "C" fn HalGetBusData(ty: u32, bus: u32, slot: u32, buf: *mut c_void, len: u32) -> u32 {
    bus_data(ty, bus, slot, buf, 0, len, false)
}

#[no_mangle]
pub unsafe extern "C" fn HalGetBusDataByOffset(ty: u32, bus: u32, slot: u32, buf: *mut c_void, off: u32, len: u32) -> u32 {
    bus_data(ty, bus, slot, buf, off, len, false)
}

#[no_mangle]
pub unsafe extern "C" fn HalSetBusData(ty: u32, bus: u32, slot: u32, buf: *mut c_void, len: u32) -> u32 {
    bus_data(ty, bus, slot, buf, 0, len, true)
}

#[no_mangle]
pub unsafe extern "C" fn HalSetBusDataByOffset(ty: u32, bus: u32, slot: u32, buf: *mut c_void, off: u32, len: u32) -> u32 {
    bus_data(ty, bus, slot, buf, off, len, true)
}

const STATUS_NOT_FOUND: i32 = 0xc000_0225u32 as i32;
const STATUS_INSUFFICIENT_RESOURCES: i32 = 0xc000_009au32 as i32;
const STATUS_INVALID_PARAMETER: i32 = 0xc000_000du32 as i32;
const PAGED_POOL: u32 = 1;

/// Sizes and places the slot's BARs, turns the card on and returns its resources as a
/// `CM_RESOURCE_LIST` in paged pool for the caller to free.
#[no_mangle]
pub unsafe extern "C" fn HalAssignSlotResources(
    _registry: *mut c_void, _class: *mut c_void, _driver: *mut c_void, _device: *mut c_void,
    bus_type: u32, bus: u32, slot: u32, resources: *mut *mut c_void,
) -> i32 {
    if bus_type != 5 {
        return STATUS_INVALID_PARAMETER;
    }
    let s = st();
    let r = at_high(|| s.buses.assign(&mut Mmio, &s.platform, bus, slot));
    trace!("HAL: assign bus {} slot {:#x}: {:?}\n", bus, slot, r);
    let a = match r {
        Ok(a) => a,
        Err(AssignError::NoBus) => return STATUS_INVALID_PARAMETER,
        Err(AssignError::Slot(pci::AssignError::NoDevice)) => return STATUS_NOT_FOUND,
        Err(AssignError::Slot(pci::AssignError::DoesNotFit(_))) => return STATUS_INSUFFICIENT_RESOURCES,
    };
    let len = pci::resource_list_len(&a);
    let list = ExAllocatePool(PAGED_POOL, len as u32) as *mut u8;
    if list.is_null() {
        return STATUS_INSUFFICIENT_RESOURCES;
    }
    pci::encode_resources(&a, bus, core::slice::from_raw_parts_mut(list, len));
    *resources = list.cast();
    STATUS_SUCCESS
}

#[no_mangle]
pub unsafe extern "C" fn HalAdjustResourceList(_list: *mut *mut c_void) -> i32 {
    STATUS_SUCCESS
}

// ---- interrupts, clock and time ----

#[no_mangle]
pub unsafe extern "C" fn HalGetInterruptVector(interface: u32, bus: u32, level: u32, vector: u32, irql: *mut u8, affinity: *mut u32) -> u32 {
    trace!("HAL: interrupt vector for interface {} bus {} level {} vector {}\n", interface, bus, level, vector);
    let p = &st().platform;
    // an Internal interface is a widget that raises its own interrupt; a PCI card's level is the Bridge pin HalAssignSlotResources reported
    let found = if interface == INTERNAL { irq::from_direct(p, vector) } else { irq::from_bus_level(p, bus, level) };
    match found {
        Some((v, i)) => {
            *irql = i;
            *affinity = irq::affinity(p, v, st().b_started);
            v
        }
        None => 0,
    }
}

#[no_mangle]
pub unsafe extern "C" fn HalEnableSystemInterrupt(vector: u32, _irql: u8, _mode: u32) -> u8 {
    trace!("HAL: enable vector {:#x}\n", vector);
    let s = st();
    // the kernel calls this on each processor in the interrupt's affinity: the vector goes in that processor's mask
    let cpu = pcr().Number as u8;
    match irq::source_of_vector(&s.platform, vector) {
        Some(src) if at_high(|| s.enables.enable(&mut Mmio, &s.platform, src, cpu)) => TRUE,
        _ => FALSE,
    }
}

#[no_mangle]
pub unsafe extern "C" fn HalDisableSystemInterrupt(vector: u32, _irql: u8) {
    let s = st();
    if let Some(src) = irq::source_of_vector(&s.platform, vector) {
        let cpu = pcr().Number as u8;
        at_high(|| s.enables.disable(&mut Mmio, &s.platform, src, cpu));
    }
}

#[no_mangle]
pub unsafe extern "C" fn HalSetTimeIncrement(_increment: u32) -> u32 {
    hal_common::clock::TIME_INCREMENT
}

/// The interval applies from the next HalStartProfileInterrupt; a profile already running keeps its own.
#[no_mangle]
pub unsafe extern "C" fn HalSetProfileInterval(interval: u32) -> u32 {
    let s = st();
    s.profile_ticks = clock::profile_ticks(s.count_rate, interval);
    clock::profile_interval(s.count_rate, s.profile_ticks)
}

/// `ProfileTime` (KPROFILE_SOURCE 0) is the only source driven: the others are CPU event counters.
const PROFILE_TIME: u32 = 0;

/// The kernel runs these on each processor that profiles; Compare is that processor's own.
fn this_clock(s: &mut State) -> &mut clock::Clock {
    if pcr().Number == 0 { &mut s.clock } else { &mut s.clock_b }
}

#[no_mangle]
pub unsafe extern "C" fn HalStartProfileInterrupt(source: u32) {
    let s = st();
    if source == PROFILE_TIME && s.profile_ticks != 0 {
        let ticks = s.profile_ticks;
        at_high(|| this_clock(s).start_profile(&mut Mmio, ticks));
    }
}

#[no_mangle]
pub unsafe extern "C" fn HalStopProfileInterrupt(source: u32) {
    if source == PROFILE_TIME {
        let s = st();
        at_high(|| this_clock(s).stop_profile(&mut Mmio));
    }
}

#[no_mangle]
pub unsafe extern "C" fn HalCalibratePerformanceCounter(_number: *mut i32) {}

#[no_mangle]
pub unsafe extern "C" fn HalRequestIpi(mask: u32) {
    irq::send_ipi(&mut Mmio, mask);
}

#[no_mangle]
pub unsafe extern "C" fn HalStartNextProcessor(loader_block: *mut c_void, state: *mut c_void) -> u8 {
    // The stage parks the second processor on the restart block of its HEART number (devarc's `secondary`).
    // This releases that block: the kernel's context goes into the block's save area and START is set.
    use hal_common::restart::{Block, READY, START};
    const SPB_RESTART_BLOCK: usize = 0x8000_1000 + 12;
    const CONTEXT_A0: usize = 160;
    const CONTEXT_FIR: usize = 284;
    const LOADER_PRCB: usize = 28;
    /// Reads of the block's status to wait for a parked processor that has not marked itself ready: the stage's
    /// processor is ready long before the kernel asks, so this only bounds one that never comes.
    const READY_POLLS: u32 = 1 << 20;
    if st().platform.cpus < 2 {
        return FALSE;
    }
    let Some(first) = Block::at(SPB_RESTART_BLOCK as *const u32) else { return FALSE };
    let Some(rb) = first.next() else { return FALSE };
    let mut polls = 0;
    let status = loop {
        let status = rb.status();
        if status & (START | READY) != 0 || polls == READY_POLLS {
            break status;
        }
        polls += 1;
    };
    if status & START != 0 {
        return FALSE;
    }
    if status & READY == 0 {
        return FALSE;
    }
    let ctx = state as *const u8;
    rb.set_context(*(ctx.add(CONTEXT_A0) as *const u32), *(ctx.add(CONTEXT_FIR) as *const u32));
    let prcb = *((loader_block as usize + LOADER_PRCB) as *const *mut u8);
    *prcb.add(16) = 1;
    *(prcb.add(24) as *mut u32) = rb.address();
    rb.start(status);
    st().b_started = true;
    say(format_args!("{}: processor 1 started\n", crate::banner::NAME));
    TRUE
}

/// One line on the console, whatever the build's trace setting.
fn say(args: core::fmt::Arguments) {
    if let Some(u) = state_opt().and_then(|s| s.uart) {
        let mut t = crate::fault::Text::new();
        let _ = core::fmt::Write::write_fmt(&mut t, args);
        console::put_str(&mut Mmio, u, t.bytes());
    }
}

/// HEART's counter, 52 bits at 12.5 MHz.
#[no_mangle]
pub unsafe extern "C" fn KeQueryPerformanceCounter(frequency: *mut _LARGE_INTEGER) -> _LARGE_INTEGER {
    let count = clock::rt_count(&mut Mmio);
    if !frequency.is_null() {
        (*frequency).QuadPart = heart::pi::COUNT_HZ as i64;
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
    let Some(bar0) = st().uart.map(|u| u - ioc3::UART_A) else { return FALSE };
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
    let Some(bar0) = st().uart.map(|u| u - ioc3::UART_A) else { return FALSE };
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

// ---- boot variables: the PROM's environment in the DS1687 NVRAM ----

/// The RAM copy: names no NVRAM field exists for.
static mut BOOT_ENV: arcfw::env::Env = arcfw::env::Env::new();

#[no_mangle]
pub unsafe extern "C" fn HalGetEnvironmentVariable(name: *const u8, length: u16, buffer: *mut u8) -> u32 {
    let Some(bar0) = st().uart.map(|u| u - ioc3::UART_A) else { return bootvars::ENOENT };
    let out = core::slice::from_raw_parts_mut(buffer, length as usize);
    let r = at_high(|| bootvars::get(&mut Mmio, bar0, st().platform.bridge_widget, &*(&raw const BOOT_ENV), cstr(name), out, &mut |us| clock::stall(&mut Mmio, pcr().StallScaleFactor, us)));
    trace!("HAL: get variable {:?} -> {}\n", core::str::from_utf8(cstr(name)), r);
    r
}

#[no_mangle]
pub unsafe extern "C" fn HalSetEnvironmentVariable(name: *const u8, value: *const u8) -> u32 {
    let Some(bar0) = st().uart.map(|u| u - ioc3::UART_A) else { return bootvars::EIO };
    let r = at_high(|| bootvars::set(&mut Mmio, bar0, st().platform.bridge_widget, &mut *(&raw mut BOOT_ENV), cstr(name), cstr(value)));
    trace!("HAL: set variable {:?} = {:?} -> {}\n", core::str::from_utf8(cstr(name)), core::str::from_utf8(cstr(value)), r);
    r
}

// ---- restart, display, debugger port ----

unsafe fn cstr<'a>(p: *const u8) -> &'a [u8] {
    let mut n = 0;
    while *p.add(n) != 0 {
        n += 1;
    }
    core::slice::from_raw_parts(p, n)
}

/// Calls an ARC vector entry of the little-endian firmware layer.
fn enter_firmware(entry: u32) {
    unsafe { core::mem::transmute::<usize, unsafe extern "C" fn()>(entry as usize)() }
}

#[no_mangle]
pub unsafe extern "C" fn HalReturnToFirmware(routine: u32) -> ! {
    let mut b = Mmio;
    let action = reset::action(routine);
    match action {
        reset::Action::Reboot | reset::Action::Restart => {
            if !reset::through_arcs(&mut b, &geometry(), action, enter_firmware) {
                reset::cold_reset(&mut b, &geometry());
            }
        }
        reset::Action::PowerOff | reset::Action::Halt => {
            let uart = (*(&raw mut STATE)).as_ref().and_then(|s| s.uart);
            if let Some(u) = uart {
                console::put_str(&mut b, u, reset::SAFE_TO_TURN_OFF);
            }
            b.set_status(0);
            if let (reset::Action::PowerOff, Some(u)) = (action, uart) {
                let bar0 = u - ioc3::UART_A;
                ds1687::power_off(&mut b, bar0);
                // IRIX waits 10 seconds between passes
                loop {
                    for _ in 0..1000 {
                        clock::stall(&mut b, pcr().StallScaleFactor, 10_000);
                    }
                    ds1687::power_off_pass(&mut b, bar0);
                }
            }
        }
    }
    loop {}
}

/// Serialises the screen and the UART between processors; a stopped holder is taken over after a bounded wait.
static DISPLAY_LOCK: hal_display::lock::Lock = hal_display::lock::Lock::new();

/// Text goes to the head the loader described, if any, and always to the UART.
#[no_mangle]
pub unsafe extern "C" fn HalDisplayString(s: *const u8) {
    let _lock = DISPLAY_LOCK.enter(hal_display::lock::SPINS);
    if let Some(state) = (*(&raw mut STATE)).as_mut() {
        if let Some(c) = state.screen.as_mut() {
            let taking_back = !state.hal_owns_display;
            // Raised against the driver's thread; only a bug check's text keeps it, as the next access to user memory would fault at HIGH_LEVEL.
            let _raised = Raised::new(|level| KeSwapIrql(level), IRQL_HIGH, taking_back, cstr(s));
            if taking_back {
                state.hal_owns_display = true;
                if !state.reset_display.is_null() {
                    let reset: unsafe extern "C" fn(u32, u32) -> u8 = core::mem::transmute(state.reset_display);
                    let (cols, rows) = c.size();
                    reset(cols, rows);
                }
                c.driver_ran();
                let _ = c.reclaim();
            }
            c.write(cstr(s));
        }
        if let Some(u) = state.uart {
            console::put_str(&mut Mmio, u, cstr(s));
        }
    }
}

#[no_mangle]
pub unsafe extern "C" fn HalQueryDisplayParameters(w: *mut u32, h: *mut u32, col: *mut u32, row: *mut u32) {
    let _lock = DISPLAY_LOCK.enter(hal_display::lock::SPINS);
    let (cols, rows, c, r) = match state_opt().and_then(|s| s.screen.as_ref()) {
        Some(c) => (c.size().0, c.size().1, c.cursor().0, c.cursor().1),
        None => (80, 25, 0, 0),
    };
    (*w, *h, *col, *row) = (cols, rows, c, r);
}

#[no_mangle]
pub unsafe extern "C" fn HalSetDisplayParameters(column: u32, row: u32) {
    let _lock = DISPLAY_LOCK.enter(hal_display::lock::SPINS);
    if let Some(c) = state_opt().and_then(|s| s.screen.as_mut()) {
        c.set_cursor(column, row);
    }
}

#[no_mangle]
pub unsafe extern "C" fn HalAcquireDisplayOwnership(reset: *mut c_void) {
    st().reset_display = reset;
    st().hal_owns_display = false;
}

/// The VPro miniport's hand-over of the kernel's microcode array (`hal-extra.def`, not an NT export): a STOP-screen takeback has no file
/// system to read it from. The bytes must stay in non-paged memory for good; they are checked whole here, whatever the caller did.
#[no_mangle]
pub unsafe extern "C" fn HalSetDisplayMicrocode(array: *const u8, len: u32) -> u8 {
    if array.is_null() {
        return FALSE;
    }
    let _lock = DISPLAY_LOCK.enter(hal_display::lock::SPINS);
    let file: &'static [u8] = core::slice::from_raw_parts(array, len as usize);
    match state_opt().and_then(|s| s.screen.as_mut()) {
        Some(Screen::Odsy(c)) => match odsy::ucode::check(file) {
            Ok(records) => {
                c.head().set_microcode(records);
                TRUE
            }
            Err(_) => FALSE,
        },
        _ => FALSE,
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

/// The bus address of the serial port the debugger uses, set when `KdPortInitialize` starts it (zero: none).
#[no_mangle]
pub static mut KdComPortInUse: u32 = 0;

fn uart() -> Option<u64> {
    unsafe { (*(&raw mut STATE)).as_ref().and_then(|s| s.uart) }
}

#[no_mangle]
pub unsafe extern "C" fn KdPortInitialize(_params: *const u32, _loader_block: *mut c_void, initialize: u8) -> u8 {
    if let Some(port) = state_opt().and_then(|s| serial::debugger_port(s.ioc3_bar, initialize != 0)) {
        KdComPortInUse = port;
    }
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
