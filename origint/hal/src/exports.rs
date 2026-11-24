//! The 69 names the kernel and drivers import from the HAL. Each is a thin wrapper that reads
//! kernel state, calls the logic in the other modules against the hardware backend, and writes
//! the results back. What milestone 1 does not need stops the machine with `STUB_BUGCHECK` and
//! the export's ordinal, or returns a plain "not available".
use crate::cache::{self, Geometry, IoBuf};
use crate::init::{self, Kernel, HAL_BUGCHECK};
use crate::nt::*;
use crate::pci::{self, IoPacker, IoPair, MemPacker, Windows};
use crate::platform::Platform;
use crate::{clock, console, dma, entry, irq, refill, reset, rtc};
use core::ffi::c_void;
use core::panic::PanicInfo;
use mmio::Mmio;
use mmio::{Backend, Io};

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
    windows: Windows,
    io: IoPair,
    pub enables: irq::Enables,
    pub clock: clock::Clock,
    /// The second processor's own Count/Compare clock and IPI mask, and what it has seen of the port pair.
    pub clock_b: clock::Clock,
    enables_b: irq::Enables,
    stall_scale: u32,
    /// Bumped when the wired port pair changes; each processor's last seen value.
    io_gen: u32,
    io_seen: [u32; 2],
    b_started: bool,
    b_ready: bool,
    /// The node of the second processor when it is not on this node's Hub.
    peer: Option<u8>,
    io_packer: IoPacker,
    mem_packer: MemPacker,
    /// Bridge direct map register as the firmware left it.
    direct_map: u32,
    pub uart: Option<u64>,
    /// Physical address of the IOC3's memory BAR0 in the Bridge window.
    ioc3_bar: Option<u64>,
    reset_display: *mut c_void,
}

static mut STATE: Option<State> = None;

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

/// The code `KeFillLargeEntryTb` is sent to (`refill::install_large`); it must stay in the image.
#[used]
static LARGE_FILL: [u32; 20] = refill::LARGE_FILL;
#[used]
static LARGE_FILL_MP: [u32; 20] = refill::LARGE_FILL_MP;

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
        p.InterruptRoutine[irq::IRQL_IPI as usize] = Some(unsafe { core::mem::transmute(entry::hal_high_entry as unsafe extern "C" fn()) });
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

/// The platform words the firmware stage put on the system node, else the Origin 200 defaults.
unsafe fn platform_from(loader_block: *mut c_void) -> Platform {
    let root = *((loader_block as usize + LOADER_CONFIGURATION_ROOT) as *const *const ConfigNode);
    if root.is_null() || (*root).data.is_null() {
        return Platform::ORIGIN200;
    }
    let data = core::slice::from_raw_parts((*root).data, (*root).data_length as usize);
    Platform::from_resource_list(data).unwrap_or(Platform::ORIGIN200)
}

#[no_mangle]
pub unsafe extern "C" fn HalInitSystem(phase: u32, loader_block: *mut c_void) -> u8 {
    let mut b = Mmio;
    if phase != 0 {
        // Phase 1: the clock starts. IP7 reaches the CPU once the kernel lowers IRQL.
        let s = st();
        s.clock = clock::Clock::arm(&mut b, s.clock.interval);
        s.enables.enable(&mut b, &s.platform, 0, irq::Source::Ipi(0));
        return TRUE;
    }
    let platform = platform_from(loader_block);
    match init::phase0(&mut b, &mut Kern, &platform) {
        Err(e) => bug_check(e.code, e.a, e.b, 0, 0),
        Ok(ph) => {
            *(&raw mut STATE) = Some(State {
                platform: ph.platform,
                windows: ph.windows,
                io: IoPair::default(),
                enables: irq::Enables::default(),
                clock: clock::Clock { interval: ph.cal.interval, compare: 0 },
                clock_b: clock::Clock { interval: ph.cal.interval, compare: 0 },
                enables_b: irq::Enables::default(),
                stall_scale: ph.cal.stall_scale,
                io_gen: 0,
                io_seen: [0; 2],
                b_started: false,
                b_ready: false,
                peer: None,
                io_packer: IoPacker::new(pci::IO_BASE),
                mem_packer: MemPacker::new(),
                direct_map: dma::read_direct_map(&mut b, ph.platform.bridge_widget),
                uart: ph.uart,
                ioc3_bar: ph.uart.map(|u| u - ioc3::UART_A),
                reset_display: core::ptr::null_mut(),
            });
            if let Some(u) = ph.uart {
                console::init(&mut b, u);
                console::put_str(&mut b, u, crate::banner::format(&ph.banner).bytes());
            }
            let g = geometry();
            // the routine is at one address in the uniprocessor kernel and another in the multiprocessor one
            let large = match refill::install_large(&mut b, &g, LARGE_FILL.as_ptr() as u32) {
                refill::Outcome::Unknown(_) => refill::install_large_at(&mut b, &g, refill::LARGE_SITE_MP, LARGE_FILL_MP.as_ptr() as u32),
                done => done,
            };
            if let Some(u) = ph.uart {
                if let refill::Outcome::Unknown(_) = refill::install(&mut b, &g) {
                    console::put_str(&mut b, u, b"HAL: TLB refill is not build 1381's, stock refill kept\n");
                }
                if let refill::Outcome::Unknown(_) = large {
                    console::put_str(&mut b, u, b"HAL: KeFillLargeEntryTb is not build 1381's, left alone\n");
                }
            }
        }
    }
    TRUE
}

#[no_mangle]
pub unsafe extern "C" fn HalInitializeProcessor(number: u32) {
    // Processor 0 is set up by HalInitSystem. A second one needs the per-processor halves of that.
    // Its interrupt table is rebuilt by the kernel after this call, so the entries, the IPI mask
    // and the clock wait for its first idle (`secondary_ready`).
    if number == 0 {
        return;
    }
    let mut b = Mmio;
    let s = st();
    let mut k = Kern;
    k.install_irql_tables(irq::irql_mask(), irq::irql_table());
    k.set_stall_scale(s.stall_scale);
    at_high(|| {
        s.io.replay(&mut b, &mut s.windows);
        s.io_seen[1] = s.io_gen;
    });
    trace!("HAL: processor {} initialised\n", number);
}

/// The slice of its node's Hub that NT processor `number` is: the second processor is slice B
/// of the first one's Hub, or slice A of another node's.
pub unsafe fn slice_of(number: u8) -> u8 {
    irq::target(number & 1, st().peer).1
}

/// The second processor's interrupts, once the kernel has finished with its PCR: the HAL's
/// entries in `InterruptRoutine`, the error routines, its IPI mask and its clock.
unsafe fn secondary_ready() {
    let mut b = Mmio;
    let s = st();
    let mut k = Kern;
    k.install_error_routines();
    k.install_interrupt_entries();
    at_high(|| {
        let slice = slice_of(1);
        s.enables_b.enable(&mut b, &s.platform, slice, irq::Source::Ipi(slice));
        s.clock_b = clock::Clock::arm(&mut b, s.clock.interval);
        s.b_ready = true;
    });
    trace!("HAL: processor 1 takes interrupts\n");
}

/// The processor that did not write the port pair rewrites its own wired entry (IPI handler).
pub unsafe fn sync_io_pair() {
    let s = st();
    let me = pcr().Number as usize & 1;
    if s.io_seen[me] != s.io_gen {
        s.io_seen[me] = s.io_gen;
        s.io.replay(&mut Mmio, &mut s.windows);
        trace!("HAL: processor {} port pair synced\n", me);
    }
}

#[no_mangle]
pub unsafe extern "C" fn HalAllProcessorsStarted() -> u8 {
    TRUE
}

#[no_mangle]
pub unsafe extern "C" fn HalReportResourceUsage() {}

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

/// A common buffer is cached, physically contiguous memory inside the Bridge direct map: the
/// Origin is coherent, so no uncached alias is needed.
#[no_mangle]
pub unsafe extern "C" fn HalAllocateCommonBuffer(_adapter: *mut c_void, len: u32, logical: *mut LargeInt, _cached: u8) -> *mut c_void {
    let reg = st().direct_map;
    // physical memory below 2 GiB: the direct map reaches at most that far above its base
    let va = MmAllocateContiguousMemory(len, 0x7fff_ffff);
    trace!("HAL: common buffer {} bytes at {:#x}\n", len, va as usize);
    if va.is_null() {
        return va;
    }
    let phys = MmGetPhysicalAddress(va).QuadPart as u64;
    match (dma::logical(phys, reg), dma::logical(phys + len as u64 - 1, reg)) {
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
    let reg = st().direct_map;
    trace!("HAL: map transfer va {:#x} len {}\n", va as usize, *length);
    let mut out: _LARGE_INTEGER = core::mem::zeroed();
    match dma::map_run(&view, va as u32, *length).and_then(|(p, n)| dma::logical(p, reg).map(|l| (l, n))) {
        Some((logical, n)) => {
            *length = n;
            out.QuadPart = logical as i64;
        }
        None => bug_check(init::HAL_BUGCHECK, init::WHY_DMA_RANGE, va as u32, *length, 0),
    }
    out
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
    let before = s.io;
    let r = at_high(|| pci::translate(&mut Mmio, &mut s.windows, &mut s.io, interface, bus_number, addr, *space));
    if s.b_started && s.io != before {
        // the miniport may run its next port access on the other processor: it rewrites its wired
        // entry in its IPI handler, and this waits (bounded) until it has
        let me = pcr().Number as usize & 1;
        s.io_gen = s.io_gen.wrapping_add(1);
        s.io_seen[me] = s.io_gen;
        irq::send_ipi(&mut Mmio, 1 << (1 - me), me as u8, s.peer);
        let mut spins = 0u32;
        while core::ptr::read_volatile(&s.io_seen[1 - me]) != s.io_gen && s.b_ready && spins < 50_000_000 {
            spins += 1;
        }
    }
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

/// Configuration space of PCI bus 0 only: the Bridge has one bus and the other bus data types
/// (EISA, POS, CMOS) do not exist here.
unsafe fn bus_data(ty: u32, bus: u32, slot: u32, buf: *mut c_void, offset: u32, len: u32, write: bool) -> u32 {
    if ty != PCI_CONFIGURATION || bus != 0 || len == 0 {
        return 0;
    }
    let s = st();
    let p = s.platform;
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
    if bus_type != 5 || bus != 0 {
        return STATUS_INVALID_PARAMETER;
    }
    let s = st();
    let p = s.platform;
    let r = at_high(|| pci::assign_slot(&mut Mmio, &p, &s.windows, &mut s.io_packer, &mut s.mem_packer, slot));
    trace!("HAL: assign slot {:#x}: {:?}\n", slot, r);
    let a = match r {
        Ok(a) => a,
        Err(pci::AssignError::NoDevice) => return STATUS_NOT_FOUND,
        Err(pci::AssignError::DoesNotFit(_)) => return STATUS_INSUFFICIENT_RESOURCES,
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
pub unsafe extern "C" fn HalGetInterruptVector(_interface: u32, _bus: u32, level: u32, _vector: u32, irql: *mut u8, affinity: *mut u32) -> u32 {
    trace!("HAL: interrupt vector for level {} vector {}\n", level, _vector);
    // HalAssignSlotResources reports the Bridge pin as both level and vector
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
    trace!("HAL: enable vector {:#x}\n", vector);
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
pub unsafe extern "C" fn HalRequestIpi(mask: u32) {
    irq::send_ipi(&mut Mmio, mask, pcr().Number as u8 & 1, st().peer);
}

#[no_mangle]
pub unsafe extern "C" fn HalStartNextProcessor(loader_block: *mut c_void, state: *mut c_void) -> u8 {
    // the firmware parks a processor on its restart block (devarc's `secondary`); this takes the
    // first block that is ready and not started, as the shipped multiprocessor HALs do
    const READY: u32 = 0x40;
    const START: u32 = 0x100;
    const SPB_RESTART_BLOCK: usize = 0x8000_1000 + 12;
    const CONTEXT_A0: usize = 160;
    const CONTEXT_FIR: usize = 284;
    const LOADER_PRCB: usize = 28;
    // a Hub with no slice B has no second processor: the firmware left the other one on the node
    // it numbered 1 (devarc's Origin 2000 stage)
    if hub::hub64(&mut Mmio, hub::HUB_PI + hub::pi::CPU_PRESENT_B) & 1 == 0 {
        st().peer = Some(1);
    }
    let mut rb = core::ptr::read_volatile(SPB_RESTART_BLOCK as *const u32) as *mut u32;
    let mut number = 0u8;
    while !rb.is_null() {
        let status = core::ptr::read_volatile(rb.add(7));
        if status & READY != 0 && status & START == 0 {
            let ctx = state as *const u8;
            core::ptr::write_volatile(rb.add(10), *(ctx.add(CONTEXT_A0) as *const u32));
            core::ptr::write_volatile(rb.add(11), *(ctx.add(CONTEXT_FIR) as *const u32));
            let prcb = *((loader_block as usize + LOADER_PRCB) as *const *mut u8);
            *prcb.add(16) = number;
            *(prcb.add(24) as *mut u32) = rb as u32;
            st().b_started = true;
            core::ptr::write_volatile(rb.add(7), status | START);
            trace!("HAL: starting processor {} at {:#x}\n", number, *(ctx.add(CONTEXT_FIR) as *const u32));
            return TRUE;
        }
        rb = core::ptr::read_volatile(rb.add(3)) as *mut u32;
        number += 1;
    }
    FALSE
}

/// The Hub real-time counter, shared by the node's CPUs, at 1.25 MHz.
#[no_mangle]
pub unsafe extern "C" fn KeQueryPerformanceCounter(frequency: *mut _LARGE_INTEGER) -> _LARGE_INTEGER {
    let count = clock::rt_count(&mut Mmio);
    if !frequency.is_null() {
        (*frequency).QuadPart = hub::pi::RT_HZ as i64;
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

// ---- boot variables: not built (the PROM's checksum rule is unread), reported as absent ----

const ENOENT: u32 = 14;
const EIO: u32 = 8;

#[no_mangle]
pub unsafe extern "C" fn HalGetEnvironmentVariable(_name: *const u8, _length: u16, _buffer: *mut u8) -> u32 {
    ENOENT
}

#[no_mangle]
pub unsafe extern "C" fn HalSetEnvironmentVariable(_name: *const u8, _value: *const u8) -> u32 {
    EIO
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
