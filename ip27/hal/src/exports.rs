//! The 69 names the kernel and drivers import from the HAL. Each is a thin wrapper that reads
//! kernel state, calls the logic in the other modules against the hardware backend, and writes
//! the results back. What milestone 1 does not need stops the machine with `STUB_BUGCHECK` and
//! the export's ordinal, or returns a plain "not available".
use crate::cache::{self, Geometry, IoBuf};
use crate::cpus::cached;
use crate::init::{self, Kernel, HAL_BUGCHECK};
use crate::nt::*;
use bridge::pci::{self, IoPacker, MemPacker, SmallWindow, Windows};
use crate::platform::Platform;
use crate::{bootvars, clock, console, dma, entry, irq, onewire, reset, rtc};
use hal_display::takeback::Raised;
use hal_display::{font, loader, Console, Head};
use hal_display::linear::Linear;
use mips_cpu::wired;
use core::ffi::c_void;
use core::panic::PanicInfo;
use mips_cpu::Cp0;
use mmio::Mmio;
use mmio::launch;
use mmio::Io;

const TRUE: u8 = 1;
const FALSE: u8 = 0;
const STATUS_SUCCESS: i32 = 0;
/// `ORIG`: the bug check for a HAL export that is not built yet. Parameter 1 is its ordinal.
const STUB_BUGCHECK: u32 = HAL_BUGCHECK;
const WHY_NOT_INITIALISED: u32 = 0x100;
/// A `stop-test` build's bug check, to see the STOP screen.
#[cfg(feature = "stop-test")]
const WHY_STOP_TEST: u32 = 0x101;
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
    /// The wired small window once phase 1 has reserved its virtual range.
    small: Option<SmallWindow>,
    /// A BAR too big for a device window, placed by phase 1 and mapped by a wired page of its own, and the PCI bus it is on.
    big: Option<pci::Big>,
    big_bus: u32,
    /// PCI bus 1, the Origin 2000's PCI carrier, when the platform has one.
    carrier: Option<CarrierBus>,
    /// What each NT processor unmasked in its Hub, by processor number.
    pub enables: [irq::Enables; irq::MAX_CPUS as usize],
    /// The Bridges' pin enables, one register each however many processors take the pins.
    bridges: irq::Bridges,
    pub clock: clock::Clock,
    /// The other processors' own Count/Compare clocks and IPI masks, by NT processor number less one.
    pub clock_b: [clock::Clock; irq::MAX_CPUS as usize - 1],
    stall_scale: u32,
    /// Count ticks per second as calibrated, and the profile interval in Count ticks that the next start uses.
    count_rate: u32,
    profile_ticks: u32,
    b_ready: [bool; irq::MAX_CPUS as usize - 1],
    /// Node and slice of each NT processor, from the stage's restart blocks.
    cpus: crate::cpus::Cpus,
    io_packer: IoPacker,
    mem_packer: MemPacker,
    /// Bridge direct map register as the firmware left it.
    direct_map: u32,
    pub uart: Option<u64>,
    /// Physical address of the IOC3's memory BAR0 in the Bridge window.
    ioc3_bar: Option<u64>,
    reset_display: *mut c_void,
    /// The boot text on the machine's display, when the loader's tree describes one this HAL has a head for.
    screen: Option<Screen>,
    /// False while a video driver has the display; the next text takes it back.
    hal_owns_display: bool,
}

/// The carrier's Bridge as a PCI bus of its own: device windows and BAR packers are per Bridge.
struct CarrierBus {
    slots: bridge::pci::Slots,
    windows: Windows,
    /// The wired page that maps its small window, once phase 1 has the range.
    small: Option<SmallWindow>,
    io_packer: IoPacker,
    mem_packer: MemPacker,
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

impl mgras::Stall for Port {
    fn stall_us(&mut self, _us: u32) {}
}

/// The text head of whichever board the loader's display node names.
pub enum Screen {
    Rad4(Console<'static, Linear<rad4::display::Framebuffer<Mmio>>>),
    Mgras(Console<'static, mgras::head::TextHead<Port>>),
    Kona(Console<'static, kona::head::TextHead<Port>>),
}

macro_rules! screen {
    ($s:expr, $c:ident => $e:expr) => {
        match $s {
            Screen::Rad4($c) => $e,
            Screen::Mgras($c) => $e,
            Screen::Kona($c) => $e,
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

/// This processor's wired entries; the range must exist. The pages are the primary Bridge's small window, the carrier's if
/// there is one, then the big BAR's.
unsafe fn install_wired(s: &State, b: &mut Mmio) {
    if let Some(sw) = s.small {
        let mut pages = [None; 3];
        let mut n = 1;
        pages[0] = Some(sw.small_window);
        if let Some(c) = s.carrier.as_ref().and_then(|c| c.small) {
            pages[n] = Some(c.small_window);
            n += 1;
        }
        if let Some(g) = s.big {
            pages[n] = Some(g.io_page);
            n += 1;
        }
        wired::install(b, sw.va, &pages[..n]);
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

/// The configuration data the firmware stage put on the system node; empty when it put none.
unsafe fn system_data<'a>(loader_block: *mut c_void) -> &'a [u8] {
    let root = *((loader_block as usize + LOADER_CONFIGURATION_ROOT) as *const *const ConfigNode);
    if root.is_null() || (*root).data.is_null() {
        return &[];
    }
    core::slice::from_raw_parts((*root).data, (*root).data_length as usize)
}

#[no_mangle]
pub unsafe extern "C" fn HalInitSystem(phase: u32, loader_block: *mut c_void) -> u8 {
    let mut b = Mmio;
    if phase != 0 {
        // Phase 1: the memory manager is up, so the wired range can be reserved; then the clock starts.
        // IP7 reaches the CPU once the kernel lowers IRQL.
        let s = st();
        // every processor runs phase 1: the first reserves the range, each writes its own entry
        if s.small.is_none() {
            let widget = hub::widget_base(s.platform.bridge_widget);
            // a BAR no device window holds (RAD4's BAR2) goes through a Hub big window and a wired page of its own
            let slots = s.platform.slots();
            s.big = at_high(|| pci::plan_big(&mut b, &slots));
            if s.big.is_none() {
                if let Some(cs) = s.platform.carrier_slots() {
                    s.big = at_high(|| pci::plan_big(&mut b, &cs));
                    s.big_bus = 1;
                }
            }
            trace!("HAL: big BAR {:x?} on bus {}\n", s.big, s.big_bus);
            let bridges = 1 + s.carrier.is_some() as u32;
            match wired::reserve_pairs(&mut PtePool, widget, wired::pairs(bridges, s.big.is_some() as u32)) {
                Some(va) => {
                    s.small = Some(SmallWindow { va, small_window: widget });
                    if let Some(c) = s.carrier.as_mut() {
                        let base = bridge::bridge_base(c.slots.widget);
                        c.small = Some(SmallWindow { va: va + wired::PAGE, small_window: base });
                    }
                    if let Some(g) = s.big.as_mut() {
                        g.va = va + bridges * wired::PAGE;
                    }
                    trace!("HAL: wired window at {:#x}\n", va);
                }
                None => bug_check(HAL_BUGCHECK, init::WHY_NO_WIRED_RANGE, 0, 0, 0),
            }
        }
        at_high(|| install_wired(s, &mut b));
        // The second processor's clock and IPI mask wait for `secondary_ready`: its HAL interrupt
        // entries do not exist yet, and a line raised before they do is never cleared.
        if pcr().Number == 0 {
            s.clock = clock::Clock::arm(&mut b, s.clock.interval);
            s.enables[0].enable_ipi(&mut b, 0);
        }
        return TRUE;
    }
    let data = system_data(loader_block);
    let platform = Platform::from_resource_list(data).unwrap_or(Platform::ORIGIN200);
    // read now, on the processor that wrote it: a second processor sees other memory through KSEG1 this low
    if let Some((page, size)) = crate::platform::env_page(data) {
        arcfw::env::NvBlock::at(page, size).restore(&mut *(&raw mut BOOT_ENV));
    }
    let slices = 1 + (hub::hub64(&mut b, hub::HUB_PI + hub::pi::CPU_PRESENT_B) & 1) as u8;
    let cpus = crate::cpus::Cpus::from_blocks(&mut b, slices);
    match init::phase0(&mut b, &mut Kern, &platform) {
        Err(e) => bug_check(e.code, e.a, e.b, 0, 0),
        Ok(ph) => {
            *(&raw mut STATE) = Some(State {
                platform: ph.platform,
                windows: ph.windows,
                small: None,
                big: None,
                big_bus: 0,
                carrier: ph.carrier_windows.zip(ph.platform.carrier_slots()).map(|(windows, slots)| CarrierBus {
                    slots,
                    windows,
                    small: None,
                    io_packer: IoPacker::new(pci::IO_BASE),
                    mem_packer: MemPacker::new(),
                }),
                enables: [irq::Enables::default(); irq::MAX_CPUS as usize],
                bridges: irq::Bridges::default(),
                clock: clock::Clock::new(ph.cal.interval),
                clock_b: core::array::from_fn(|_| clock::Clock::new(ph.cal.interval)),
                stall_scale: ph.cal.stall_scale,
                count_rate: ph.cal.rate,
                profile_ticks: clock::profile_ticks(ph.cal.rate, clock::PROFILE_DEFAULT),
                b_ready: [false; irq::MAX_CPUS as usize - 1],
                cpus,
                io_packer: IoPacker::new(pci::IO_BASE),
                mem_packer: MemPacker::new(),
                direct_map: dma::read_direct_map(&mut b, ph.platform.bridge_widget),
                uart: ph.uart,
                ioc3_bar: ph.uart.map(|u| u - ioc3::UART_A),
                reset_display: core::ptr::null_mut(),
                screen: open_screen(loader_block as u32),
                hal_owns_display: true,
            });
            // UART only: the display belongs to NT's own boot text, and the checks read this line from the UART.
            let line = crate::banner::format(&ph.banner);
            if let Some(u) = ph.uart {
                console::init(&mut b, u);
                console::put_str(&mut b, u, line.bytes());
            }
        }
    }
    TRUE
}

/// The font NT's loader left in memory, when it did.
unsafe fn loader_font(mem: &impl Fn(u32) -> u8, block: u32) -> Option<font::Font<'static>> {
    let at = loader::font_address(mem, block);
    if at == 0 {
        return None;
    }
    // the resource's own size field, capped
    let size = ((at + 2) as *const u32).read_unaligned().min(0x4000) as usize;
    font::Font::parse(core::slice::from_raw_parts(at as *const u8, size), &mut *(&raw mut GLYPHS))
}

/// The RAD4's own console font from the expansion ROM the stage enabled; PCI memory reads as little-endian words.
unsafe fn rom_font(rom: &rad4::display::Rom) -> Option<font::Font<'static>> {
    use mmio::Io;
    let mut glyphs = [0u8; rad4::rom::FONT_BYTES];
    let byte = |o: u32| (Mmio.read32(u64::from(rom.address) + u64::from(o & !3)) >> (8 * (o & 3))) as u8;
    if !rad4::rom::read_font(rom.size, rom.device, byte, &mut glyphs) {
        return None;
    }
    font::Font::from_glyphs(rad4::rom::GLYPH_WIDTH, rad4::rom::GLYPH_ROWS as u32, &glyphs, &mut *(&raw mut GLYPHS))
}

/// The boot text head the loader's display controller names, when this HAL has one for it. A RAD4 draws with its own ROM's font when the
/// stage enabled the ROM, else the loader's; the other heads need the loader's.
unsafe fn open_screen(block: u32) -> Option<Screen> {
    let mem = |a: u32| *(a as *const u8);
    let mut cfg = [0u8; 128];
    if let Some(n) = loader::display_node_named(&mem, block, rad4::display::IDENTIFIER.as_bytes(), &mut cfg) {
        let d = rad4::display::Config::parse_list(&cfg[..n])?;
        let font = d.rom.as_ref().and_then(|r| rom_font(r)).or_else(|| loader_font(&mem, block))?;
        return Console::new(rad4::display::head(Mmio, &d), font, &mut *(&raw mut CELLS)).ok().map(Screen::Rad4);
    }
    let font = loader_font(&mem, block)?;
    if let Some(n) = loader::display_node_named(&mem, block, mgras::display::IDENTIFIER.as_bytes(), &mut cfg) {
        let d = mgras::display::Config::parse_list(&cfg[..n])?;
        let head = mgras::head::TextHead::new(Port, d.base as u64, d.lane, d.width, d.height).with_takeback(d.takeback());
        return Console::new(head, font, &mut *(&raw mut CELLS)).ok().map(Screen::Mgras);
    }
    let n = loader::display_node_named(&mem, block, kona::display::IDENTIFIER.as_bytes(), &mut cfg)?;
    let d = kona::display::Config::parse_list(&cfg[..n])?;
    let pipe = kona::Pipe { base: d.base as u64, lanes: kona::Lanes { lane: d.lane, sys_end: d.sys_end }, revision: 0, map_entries: 0 };
    let head = kona::head::TextHead::new(Port, &pipe, d.width, d.height);
    Console::new(head, font, &mut *(&raw mut CELLS)).ok().map(Screen::Kona)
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
    at_high(|| install_wired(s, &mut b));
    trace!("HAL: processor {} initialised\n", number);
}

/// The slice of its node's Hub that NT processor `number` is; a processor the stage never chained is slice A.
pub unsafe fn slice_of(number: u8) -> u8 {
    st().cpus.place(number).map_or(0, |at| at.slice)
}

/// A secondary processor's interrupts, once the kernel has finished with its PCR: the HAL's
/// entries in `InterruptRoutine`, the error routines, its IPI mask and its clock.
unsafe fn secondary_ready(number: u8) {
    let mut b = Mmio;
    let s = st();
    let mut k = Kern;
    // not in HalInitializeProcessor: the kernel puts its own 50 back after that call, so stalls run short
    k.set_stall_scale(s.stall_scale);
    k.install_error_routines();
    k.install_interrupt_entries();
    at_high(|| {
        let i = number as usize - 1;
        let slice = slice_of(number);
        s.enables[number as usize].enable_ipi(&mut b, slice);
        s.clock_b[i] = clock::Clock::arm(&mut b, s.clock.interval);
        s.b_ready[i] = true;
    });
    trace!("HAL: processor {} takes interrupts\n", number);
}

#[no_mangle]
pub unsafe extern "C" fn HalAllProcessorsStarted() -> u8 {
    TRUE
}

/// No ISA bus, so no AT disk ports: their translation fails and the `atdisk.sys` that `setupldr` always loads would
/// store through a NULL base. Claimed addresses make it skip its default probe. The IOC3 UART ranges are reported so
/// a stock `Serial` that starts first finds them claimed, and the console port is the one `KdComPortInUse` names.
#[no_mangle]
pub unsafe extern "C" fn HalReportResourceUsage() {
    let info = IoGetConfigurationInformation();
    (*info).AtDiskPrimaryAddressClaimed = TRUE;
    (*info).AtDiskSecondaryAddressClaimed = TRUE;
    let cards = ioc3_cards();
    let mut ranges = [hal_common::resources::Range { interface_type: 0, bus_number: 0, space: hal_common::resources::Space::Memory, start: 0, length: 0 }; hal_common::resources::MAX_RANGES];
    let n = crate::serial::ranges(cards.as_slice(), &mut ranges);
    report_hal_resources(crate::banner::NAME, &ranges[..n]);
    KdComPortInUse = crate::serial::debugger_port(cards.as_slice(), u32::from(st().platform.ioc3_device));
}

/// The IOC3s on the Bridges' PCI buses, read as `ioc3ser.sys` finds its card.
struct Cards {
    list: [crate::serial::Card; crate::serial::MAX_CARDS],
    n: usize,
}

impl Cards {
    fn as_slice(&self) -> &[crate::serial::Card] {
        &self.list[..self.n]
    }
}

unsafe fn ioc3_cards() -> Cards {
    let mut c = Cards { list: [crate::serial::Card { bus: 0, device: 0, bar0: 0 }; crate::serial::MAX_CARDS], n: 0 };
    for bus in 0..2 {
        for device in 0..u32::from(bridge::DEVICES) {
            let mut cfg = [0u32; 5];
            if bus_data(PCI_CONFIGURATION, bus, device, cfg.as_mut_ptr().cast(), 0, 20, false) < 20 {
                continue;
            }
            if let Some(card) = crate::serial::card(bus, device, &cfg) {
                if let Some(slot) = c.list.get_mut(c.n) {
                    *slot = card;
                    c.n += 1;
                }
            }
        }
    }
    c
}

#[no_mangle]
pub unsafe extern "C" fn HalProcessorIdle() {
    let mut b = Mmio;
    let n = pcr().Number as u8;
    if n != 0 && !st().b_ready[n as usize - 1] {
        secondary_ready(n);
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

const ADAPTERS: usize = 16;
static mut ADAPTER_POOL: [dma::Adapter; ADAPTERS] = [const { dma::Adapter { magic: 0, map_registers: 0, held: (0, 0), dump: (0, 0) } }; ADAPTERS];
/// The map registers (translation entries) and the requests waiting for them, under one lock.
static mut REGISTERS: dma::Registers<Waiter> = dma::Registers::new();
static mut MAP_LOCK: u32 = 0;

/// A request waiting for map registers.
#[derive(Clone, Copy)]
struct Waiter {
    adapter: *mut dma::Adapter,
    wcb: *mut _WAIT_CONTEXT_BLOCK,
    registers: u32,
    routine: PDRIVER_CONTROL,
}

/// `IO_ALLOCATION_ACTION`: what a driver's routine says to do with the channel and registers it ran with
/// (`DeallocateObjectKeepRegisters`, 3, keeps them for `IoFreeMapRegisters`).
const KEEP_OBJECT: i32 = 1;
const DEALLOCATE_OBJECT: i32 = 2;

fn widgets() -> (u8, u8) {
    let p = &st().platform;
    (p.bridge_widget, p.hub_widget)
}

/// Runs `f` with the registers locked. The driver routines are never called under the lock.
unsafe fn locked<R>(f: impl FnOnce(&mut dma::Registers<Waiter>) -> R) -> R {
    let mut old = 0u8;
    KeAcquireSpinLock(&raw mut MAP_LOCK, &mut old);
    let r = f(&mut *(&raw mut REGISTERS));
    KeReleaseSpinLock(&raw mut MAP_LOCK, old);
    r
}

/// A `MapRegisterBase` is the first entry plus one, so it is never NULL.
fn base_token(first: u32) -> *mut c_void {
    (first as usize + 1) as *mut c_void
}
fn token_base(t: *mut c_void) -> Option<u32> {
    (t as usize).checked_sub(1).map(|v| v as u32)
}

/// Only bus masters exist on this machine: slave DMA has no controller. The adapter reports no more
/// map registers than one request may hold, so a driver limits its transfers to what the table can map.
#[no_mangle]
pub unsafe extern "C" fn HalGetAdapter(desc: *mut _DEVICE_DESCRIPTION, map_registers: *mut u32) -> *mut c_void {
    let d = &*desc;
    trace!("HAL: get adapter master {} sg {} maxlen {}\n", d.Master, d.ScatterGather, d.MaximumLength);
    if d.Master == 0 {
        return core::ptr::null_mut();
    }
    let n = dma::map_registers(d.MaximumLength).min(dma::MAX_REQUEST);
    *map_registers = n;
    let pool = &mut *(&raw mut ADAPTER_POOL);
    match pool.iter_mut().find(|a| a.magic == 0) {
        Some(a) => {
            *a = dma::Adapter { magic: dma::ADAPTER_MAGIC, map_registers: n, held: (0, 0), dump: (0, 0) };
            (a as *mut dma::Adapter).cast()
        }
        None => core::ptr::null_mut(),
    }
}

/// Calls the driver's routine with `first` entries as its map registers and acts on its answer.
unsafe fn run_request(adapter: *mut dma::Adapter, wcb: *mut _WAIT_CONTEXT_BLOCK, registers: u32, first: u32, routine: PDRIVER_CONTROL) {
    let Some(f) = routine else { return };
    let w = &*wcb;
    let action = f(w.DeviceObject.cast(), w.CurrentIrp.cast(), base_token(first), w.DeviceContext) as i32;
    trace!("HAL: channel registers {}+{} action {}\n", first, registers, action);
    match action {
        KEEP_OBJECT => (*adapter).held = (first, registers),
        DEALLOCATE_OBJECT => free_registers(first, registers),
        _ => {}
    }
}

/// Gives `registers` entries back (clearing them) and starts the oldest waiting requests that now fit.
unsafe fn free_registers(first: u32, registers: u32) {
    trace!("HAL: free registers {}+{}\n", first, registers);
    let (bridge_widget, _) = widgets();
    dma::clear_entries(&mut Mmio, bridge_widget, first, registers);
    locked(|r| r.free(first, registers));
    while let Some((w, at)) = locked(|r| r.next_ready(|w| w.registers)) {
        run_request(w.adapter, w.wcb, w.registers, at, w.routine);
    }
}

/// The routine runs at once if the table has a run of `registers` free entries and no earlier request
/// is waiting, and otherwise when earlier requests give theirs back.
#[no_mangle]
pub unsafe extern "C" fn HalAllocateAdapterChannel(adapter: *mut c_void, wcb: *mut _WAIT_CONTEXT_BLOCK, registers: u32, routine: PDRIVER_CONTROL) -> i32 {
    let adapter = adapter.cast::<dma::Adapter>();
    if registers > bridge::ATE_ENTRIES {
        return STATUS_INSUFFICIENT_RESOURCES;
    }
    match locked(|r| r.request(registers, Waiter { adapter, wcb, registers, routine })) {
        dma::Request::Granted(first) => run_request(adapter, wcb, registers, first, routine),
        dma::Request::Queued => {}
        dma::Request::Full => return STATUS_INSUFFICIENT_RESOURCES,
    }
    STATUS_SUCCESS
}

/// Frees what a `KeepObject` routine held.
#[no_mangle]
pub unsafe extern "C" fn IoFreeAdapterChannel(adapter: *mut c_void) {
    let a = &mut *adapter.cast::<dma::Adapter>();
    let (first, n) = core::mem::replace(&mut a.held, (0, 0));
    if n != 0 {
        free_registers(first, n);
    }
}

#[no_mangle]
pub unsafe extern "C" fn IoFreeMapRegisters(_adapter: *mut c_void, base: *mut c_void, registers: u32) {
    if let Some(first) = token_base(base) {
        free_registers(first, registers);
    }
}

/// A coherent machine has nothing to flush when a transfer ends.
#[no_mangle]
pub unsafe extern "C" fn IoFlushAdapterBuffers(_adapter: *mut c_void, _mdl: *mut _MDL, _base: *mut c_void, _va: *mut c_void, _len: u32, _write: u8) -> u8 {
    TRUE
}

/// The bus address of the run at `va` and its length in `*length`: through the direct map when the
/// pages are in it, otherwise through the request's translation entries, which also join scattered
/// pages into one run. A run nothing reaches stops the machine rather than hand out a bad address.
#[no_mangle]
pub unsafe extern "C" fn IoMapTransfer(_adapter: *mut c_void, mdl: *mut _MDL, base: *mut c_void, va: *mut c_void, length: *mut u32, _write: u8) -> _LARGE_INTEGER {
    let m = &*mdl;
    let view = dma::Mdl { start_va: m.StartVa as u32, byte_offset: m.ByteOffset, byte_count: m.ByteCount, pages: mdl_pages(mdl) };
    let reg = st().direct_map;
    trace!("HAL: map transfer va {:#x} len {} base {:#x}\n", va as usize, *length, base as usize);
    let first = token_base(base).filter(|&f| f < bridge::ATE_ENTRIES);
    // no lock under a dump (see HalAllocateCrashDumpRegisters), and the adapter may be NULL there
    let entries = first.map_or(0, |f| dma::entries_from(f, CRASH_DUMP.then(|| (*(&raw const REGISTERS)).dump_run_at(f))));
    let mut out: _LARGE_INTEGER = core::mem::zeroed();
    let map = if CRASH_DUMP { dma::map_crash_dump } else { dma::map };
    match map(&view, va as u32, *length, reg, first.unwrap_or(0), entries) {
        Some(got) => {
            let (bridge_widget, hub_widget) = widgets();
            dma::write_entries(&mut Mmio, bridge_widget, hub_widget, &view, &got);
            *length = got.len;
            out.QuadPart = got.pci as i64;
        }
        None => bug_check(init::HAL_BUGCHECK, init::WHY_DMA_RANGE, va as u32, *length, 0),
    }
    out
}

/// Set when the crash dump path starts (its first call is for its registers): only a dump may map outside its MDL.
static mut CRASH_DUMP: bool = false;

/// The dump path's map registers. NT calls this inside the bug check, after "Beginning dump of physical memory", with the
/// other processors frozen, so it takes no lock: a frozen processor may hold `MAP_LOCK` for good and spinning on it would hang the dump.
#[no_mangle]
pub unsafe extern "C" fn HalAllocateCrashDumpRegisters(adapter: *mut c_void, registers: *mut u32) -> *mut c_void {
    CRASH_DUMP = true;
    let a = adapter.cast::<dma::Adapter>();
    if !a.is_null() && (*a).magic == dma::ADAPTER_MAGIC {
        if let Some((first, n)) = (*(&raw mut REGISTERS)).reserve_for_dump(&mut *a, *registers) {
            *registers = n;
            return base_token(first);
        }
    }
    *registers = 0;
    core::ptr::null_mut()
}

/// Bytes left in a system DMA controller's transfer; the Origin has only bus masters and no such controller.
#[no_mangle]
pub unsafe extern "C" fn HalReadDmaCounter(_adapter: *mut c_void) -> u32 {
    0
}

#[no_mangle]
pub unsafe extern "C" fn HalTranslateBusAddress(interface: u32, bus_number: u32, addr: u64, space: *mut u32, out: *mut u64) -> u8 {
    let s = st();
    let big = |bus| s.big.filter(|_| s.big_bus == bus);
    // no VGA card on the bus: stock vga.sys's port probe has nothing to answer it and would bus-error
    let no_vga = bus_slots(s, bus_number).is_some_and(|p| at_high(|| pci::vga_absent(&mut Mmio, &p, interface, addr, *space)));
    let r = match (interface, bus_number, s.carrier.as_mut()) {
        _ if no_vga => None,
        // the carrier's Bridge, PCI bus 1: translated as the first bus of its own wired page
        (5, 1, Some(c)) => {
            let (small, big) = (c.small, big(1));
            at_high(|| pci::translate(&mut Mmio, &mut c.windows, small, big, interface, 0, addr, *space))
        }
        _ => {
            let (small, big) = (s.small, big(0));
            at_high(|| pci::translate(&mut Mmio, &mut s.windows, small, big, interface, bus_number, addr, *space))
        }
    };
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

/// The slots of PCI bus 0 (the Bridge) and bus 1 (the carrier's Bridge, if the platform has one): a Bridge has one bus and
/// the other bus data types (EISA, POS, CMOS) do not exist here.
fn bus_slots(s: &State, bus: u32) -> Option<bridge::pci::Slots> {
    match bus {
        0 => Some(s.platform.slots()),
        1 => s.carrier.as_ref().map(|c| c.slots),
        _ => None,
    }
}

unsafe fn bus_data(ty: u32, bus: u32, slot: u32, buf: *mut c_void, offset: u32, len: u32, write: bool) -> u32 {
    if ty != PCI_CONFIGURATION || len == 0 {
        return 0;
    }
    let s = st();
    let Some(p) = bus_slots(s, bus) else { return 0 };
    let n = at_high(|| {
        if write {
            pci::config_write(&mut Mmio, &p, slot, offset, core::slice::from_raw_parts(buf as *const u8, len as usize)) as u32
        } else {
            pci::config_read(&mut Mmio, &p, slot, offset, core::slice::from_raw_parts_mut(buf as *mut u8, len as usize)) as u32
        }
    });
    trace!("HAL: bus data {} bus {} slot {:#x} off {} len {} -> {}\n", if write { "set" } else { "get" }, bus, slot, offset, len, n);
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
    let s = st();
    if bus_type != 5 || bus_slots(s, bus).is_none() {
        return STATUS_INVALID_PARAMETER;
    }
    let big = s.big.filter(|_| s.big_bus == bus);
    let r = match s.carrier.as_mut() {
        Some(c) if bus == 1 => at_high(|| pci::assign_slot(&mut Mmio, &c.slots, &c.windows, big, &mut c.io_packer, &mut c.mem_packer, slot)),
        _ => {
            let p = s.platform.slots();
            at_high(|| pci::assign_slot(&mut Mmio, &p, &s.windows, big, &mut s.io_packer, &mut s.mem_packer, slot))
        }
    };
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

/// Bit n set: NT processor n takes interrupts (the boot processor always does).
fn running(s: &State) -> u32 {
    s.b_ready.iter().enumerate().fold(1, |m, (i, &r)| m | (r as u32) << (i + 1))
}

/// Serialises the shared Bridge enables between processors; the Hub masks are each processor's own.
static IRQ_LOCK: hal_display::lock::Lock = hal_display::lock::Lock::new();

/// The indexes in `State::enables` of the Bridges' node's slices.
fn node_cpus(s: &State) -> core::ops::Range<usize> {
    s.cpus.node(s.platform.nasid)
}

#[no_mangle]
pub unsafe extern "C" fn HalGetInterruptVector(_interface: u32, bus: u32, level: u32, _vector: u32, irql: *mut u8, affinity: *mut u32) -> u32 {
    trace!("HAL: interrupt vector for level {} vector {}\n", level, _vector);
    // HalAssignSlotResources reports the Bridge pin as both level and vector; bus 1 is the carrier's Bridge
    let s = st();
    let Some((v, i)) = irq::from_bus_level(&s.platform, bus, level) else { return 0 };
    let Some(cpu) = irq::source_on(&s.platform, v).and_then(|src| irq::device_cpu(&s.platform, &s.cpus, src, running(s))) else {
        return 0;
    };
    *irql = i;
    *affinity = 1 << cpu;
    v
}

#[no_mangle]
pub unsafe extern "C" fn HalEnableSystemInterrupt(vector: u32, _irql: u8, _mode: u32) -> u8 {
    trace!("HAL: enable vector {:#x}\n", vector);
    let s = st();
    // a processor on another node cannot take the Bridges' interrupts: refuse rather than enable a level that never arrives
    let (Some(src), Some(slice)) = (irq::source_on(&s.platform, vector), irq::device_slice(&s.platform, &s.cpus, pcr().Number as u8)) else {
        return FALSE;
    };
    let _g = IRQ_LOCK.enter(hal_display::lock::SPINS);
    let node = node_cpus(s);
    at_high(|| irq::enable_pin(&mut Mmio, &s.platform, &mut s.bridges, &mut s.enables[node], slice, src));
    TRUE
}

#[no_mangle]
pub unsafe extern "C" fn HalDisableSystemInterrupt(vector: u32, _irql: u8) {
    let s = st();
    if let Some(src) = irq::source_on(&s.platform, vector) {
        let _g = IRQ_LOCK.enter(hal_display::lock::SPINS);
        let node = node_cpus(s);
        if let Some(node) = s.enables.get_mut(node) {
            at_high(|| irq::disable_pin(&mut Mmio, &s.platform, &mut s.bridges, node, src));
        }
    }
}

#[no_mangle]
pub unsafe extern "C" fn HalSetTimeIncrement(_increment: u32) -> u32 {
    hal_common::clock::TIME_INCREMENT
}

#[no_mangle]
/// The interval applies from the next HalStartProfileInterrupt; a profile already running keeps its own.
pub unsafe extern "C" fn HalSetProfileInterval(interval: u32) -> u32 {
    let s = st();
    s.profile_ticks = clock::profile_ticks(s.count_rate, interval);
    clock::profile_interval(s.count_rate, s.profile_ticks)
}

/// Approximation: only `ProfileTime` (KPROFILE_SOURCE 0) is driven, as a timer on Compare that runs `KeProfileInterrupt` inside the
/// clock handler at IRQL 7, not at `PROFILE_LEVEL` 8. The event-counter sources are ignored: QEMU models no CPU counters to overflow.
const PROFILE_TIME: u32 = 0;

/// The kernel runs these on each processor that profiles; Compare is that processor's own.
fn this_clock(s: &mut State) -> &mut clock::Clock {
    match pcr().Number as usize {
        0 => &mut s.clock,
        n => &mut s.clock_b[n - 1],
    }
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
    irq::send_ipi(&mut Mmio, mask, pcr().Number as u8, &st().cpus);
}

#[no_mangle]
pub unsafe extern "C" fn HalStartNextProcessor(loader_block: *mut c_void, state: *mut c_void) -> u8 {
    // The firmware parks each processor on the restart block of its place (devarc's `secondary`), a node's
    // slices before the next node's. This starts the blocks in that order, so NT's processor n is `State::cpus`' n.
    const READY: u32 = 0x40;
    const START: u32 = 0x100;
    const SPB_RESTART_BLOCK: usize = 0x8000_1000 + 12;
    const CONTEXT_A0: usize = 160;
    const CONTEXT_FIR: usize = 284;
    const LOADER_PRCB: usize = 28;
    /// Reads of a block's status to wait for a parked processor that has not marked itself ready: the stage's processors
    /// are ready long before the kernel asks, so this only bounds a processor that never comes.
    const READY_POLLS: u32 = 1 << 20;
    let mut rb = core::ptr::read_volatile(SPB_RESTART_BLOCK as *const u32) as *mut u32;
    let mut number = 0u8;
    while !rb.is_null() {
        let place = st().cpus.place(number);
        // block 0 is the boot processor's; one read site keeps the volatile count at lint-mmio's baseline
        let mut polls = 0;
        let mut prom;
        let status = loop {
            let status = core::ptr::read_volatile(rb.add(7));
            // a processor the stage did not park waits in the PROM's loop when the boot node's directory says the PROM runs
            prom = number != 0 && polls == 0 && status & (START | READY) == 0 && place.is_some() && launch::prom_route(&mut Mmio, 0);
            if number == 0 || prom || status & (START | READY) != 0 || polls == READY_POLLS {
                break status;
            }
            polls += 1;
        };
        if number != 0 && status & START == 0 {
            if !prom && status & READY == 0 {
                say(format_args!("OrigiNT HAL (IP27): processor {} not started: its restart block is not ready (status {:#x})\n", number, status));
                return FALSE;
            }
            // a block the stage's table does not place is not started: its node and slice are unknown
            let Some(place) = place else {
                say(format_args!("OrigiNT HAL (IP27): processor {} not started: the stage's table does not place it\n", number));
                return FALSE;
            };
            let ctx = state as *const u8;
            core::ptr::write_volatile(rb.add(10), *(ctx.add(CONTEXT_A0) as *const u32));
            core::ptr::write_volatile(rb.add(11), *(ctx.add(CONTEXT_FIR) as *const u32));
            let prcb = *((loader_block as usize + LOADER_PRCB) as *const *mut u8);
            *prcb.add(16) = number;
            *(prcb.add(24) as *mut u32) = cached(rb as u32);
            core::ptr::write_volatile(rb.add(7), status | START);
            let pause = |b: &mut Mmio| clock::stall(b, pcr().StallScaleFactor, 1000);
            let node = u64::from(place.nasid) << 32;
            let launched = if prom { launch::launch(&mut Mmio, node, place.nasid, place.slice, launch::started(true), cached(rb as u32), pause) } else { launch::Launched::Taken };
            if launched != launch::Launched::Taken {
                say(format_args!("OrigiNT HAL (IP27): processor {} not started through the PROM: {:?}\n", number, launched));
                return FALSE;
            }
            say(format_args!(
                "OrigiNT HAL (IP27): processor {} started on node {}, cpu {}{}\n",
                number, place.nasid, (b'A' + place.slice) as char, if prom { " through the PROM" } else { "" }
            ));
            return TRUE;
        }
        rb = core::ptr::read_volatile(rb.add(3)) as *mut u32;
        number += 1;
    }
    FALSE
}

/// One line on the console, whatever the build's trace setting.
fn say(args: core::fmt::Arguments) {
    if let Some(u) = state_opt().and_then(|s| s.uart) {
        let mut t = crate::fault::Text::new();
        let _ = core::fmt::Write::write_fmt(&mut t, args);
        console::put_str(&mut Mmio, u, t.bytes());
    }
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

// ---- boot variables: the PROM's environment in the NVRAM ----

/// The RAM copy: NT's boot paths and the names the PROM keeps no field for, and the working set of a get or set.
static mut BOOT_ENV: arcfw::env::Env = arcfw::env::Env::new();

/// The station address from the IOC3's one-wire part, read on the first `eaddr` request.
static mut STATION: onewire::Station = onewire::Station::new();

#[no_mangle]
pub unsafe extern "C" fn HalGetEnvironmentVariable(name: *const u8, length: u16, buffer: *mut u8) -> u32 {
    let Some(bar0) = st().ioc3_bar else { return bootvars::ENOENT };
    let out = core::slice::from_raw_parts_mut(buffer, length as usize);
    if bootvars::is_eaddr(cstr(name)) {
        let scale = st().stall_scale;
        let a = at_high(|| (*(&raw mut STATION)).get(&mut Mmio, bar0, &mut |us| clock::stall(&mut Mmio, scale, us)));
        trace!("HAL: get variable eaddr -> {:?}\n", a);
        return bootvars::eaddr(a, out);
    }
    let nvram = bar0 + rtc::NVRAM;
    let r = bootvars::with_table(&mut Mmio, nvram, |f| at_high(f), |b, ok| bootvars::get(b, nvram, ok, &mut *(&raw mut BOOT_ENV), cstr(name), out));
    trace!("HAL: get variable {:?} -> {}\n", core::str::from_utf8(cstr(name)), r);
    r
}

#[no_mangle]
pub unsafe extern "C" fn HalSetEnvironmentVariable(name: *const u8, value: *const u8) -> u32 {
    let Some(bar0) = st().ioc3_bar else { return bootvars::EIO };
    let nvram = bar0 + rtc::NVRAM;
    let r = bootvars::with_table(&mut Mmio, nvram, |f| at_high(f), |b, ok| bootvars::set(b, nvram, ok, &mut *(&raw mut BOOT_ENV), cstr(name), cstr(value)));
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

const HALT: u32 = 0;
const POWER_OFF: u32 = 1;
const RESTART: u32 = 2;
const REBOOT: u32 = 3;
const INTERACTIVE: u32 = 4;

#[no_mangle]
pub unsafe extern "C" fn HalReturnToFirmware(routine: u32) -> ! {
    let mut b = Mmio;
    match routine {
        RESTART | HALT | INTERACTIVE | REBOOT => {
            let (nodes, n) = (*(&raw mut STATE)).as_ref().map_or(crate::cpus::Cpus::boot(), |s| s.cpus).nodes();
            let kind = if routine == REBOOT { reset::Kind::Reboot } else { reset::Kind::Restart };
            reset::restart(&mut b, &geometry(), &nodes[..n], kind)
        }
        POWER_OFF => {
            if let Some(u) = (*(&raw mut STATE)).as_ref().and_then(|s| s.uart) {
                console::put_str(&mut b, u, reset::SAFE_TO_TURN_OFF);
            }
            // one module, so one controller: through its first node
            let (nodes, _) = (*(&raw mut STATE)).as_ref().map_or(crate::cpus::Cpus::boot(), |s| s.cpus).nodes();
            let _ = hub::elsc::power_off(&mut b, nodes[0], &mut |b| crate::clock::rt_count(b));
            b.set_status(0);
        }
        _ => {
            if let Some(u) = (*(&raw mut STATE)).as_ref().and_then(|s| s.uart) {
                console::put_str(&mut b, u, reset::SAFE_TO_TURN_OFF);
            }
            b.set_status(0);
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
    // not at once: win32k sets its mode after this call, and a STOP must show the HAL taking back a changed mode
    #[cfg(feature = "stop-test")]
    {
        STOP_TICKS = 1;
    }
}

/// A `stop-test` build's clock ticks since the video port took the display (0: not yet), counted by the clock
/// interrupt, which bug-checks at `STOP_AFTER_TICKS`.
#[cfg(feature = "stop-test")]
pub static mut STOP_TICKS: u32 = 0;
#[cfg(feature = "stop-test")]
pub const STOP_AFTER_TICKS: u32 = 1500;
#[cfg(feature = "stop-test")]
pub fn stop_test_bug_check() -> ! {
    bug_check(HAL_BUGCHECK, WHY_STOP_TEST, 0, 0, 0)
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
