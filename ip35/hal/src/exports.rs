//! The 69 names the kernel and drivers import from the HAL. Each is a thin wrapper that reads
//! kernel state, calls the logic in the other modules against the hardware backend, and writes
//! the results back. What milestone 1 does not need stops the machine with `STUB_BUGCHECK` and
//! the export's ordinal, or returns a plain "not available".
use crate::cache::{self, Geometry, IoBuf};
use crate::init::{self, Kernel, HAL_BUGCHECK};
use crate::nt::*;
use bridge::pci::{self, IoPacker, MemPacker, SmallWindow, Windows};
use crate::irq::MAX_CPUS;
use crate::platform::Platform;
use crate::{ate, bootvars, clock, console, dma, entry, graphics, irix, irq, isa, ramgrow, reset, rtc, smp, vga};
use arcfw::env::Env;
use mips_cpu::wired;
use core::ffi::c_void;
use core::panic::PanicInfo;
use hal_display::takeback::Raised;
use hal_display::{font, loader, Console, Head};
use mips_cpu::Cp0;
use mmio::Mmio;
use mmio::launch;
use mmio::Io;
use mmio::mapped::Mapped;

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
    /// The IOC3 head's device windows, PCI bus 1.
    windows_io: Windows,
    /// A second PIC's two heads, PCI buses 2 and 3.
    windows_later: Option<[Windows; 2]>,
    /// The wired small windows (PCI head, then IOC3 head) once phase 1 has reserved their virtual range.
    small: Option<SmallWindow>,
    /// A PIC head's memory BAR that no device window holds (`pic::big`), the bus it is on, and the node's big windows it came from.
    big: Option<pci::Big>,
    big_bus: u8,
    big_windows: bedrock::big::Table,
    /// Per NT processor: its interrupt masks. The heads' pin-enable words are shared, in `heads`.
    pub enables: [irq::Enables; MAX_CPUS],
    pub heads: irq::Heads,
    /// Which processor serves each device level.
    spread: irq::Spread,
    /// Per NT processor Count/Compare clocks; a processor is started once its clock is armed.
    pub clocks: clock::Clocks,
    stall_scale: u32,
    /// Count ticks per second as calibrated, and the profile interval in Count ticks that the next start uses.
    count_rate: u32,
    profile_ticks: u32,
    /// Where each NT processor sits on the node, from its CPU number register.
    at: [irq::Position; MAX_CPUS],
    io_packer: IoPacker,
    mem_packer: MemPacker,
    /// The same for the bus behind a bridge, inside the bridge's own windows.
    behind_io: IoPacker,
    behind_mem: MemPacker,
    /// Bridge direct map register as the firmware left it.
    direct_map: u32,
    pub uart: Option<console::Uart>,
    uart_pci: Option<console::Pci>,
    /// Physical address of the console chip's memory BAR0, where the calendar clock is.
    clock_bar: Option<u64>,
    reset_display: *mut c_void,
    /// What the stage published beyond the platform words: its environment page and its way back to IRIX.
    stage_words: Option<bootvars::StageWords>,
    /// The hive's `NonPagedPoolSize` data phase 0 set, to put back to 0.
    pool_set: Option<*mut u32>,
    /// The VPro board the loader's display node names: its widget 16 MiB page is the HAL's second wired entry.
    vpro: Option<odsy::display::Config>,
    /// The boot text on the VPro or the InfiniteReality pipe, when the loader gave a font.
    screen: Option<Screen>,
    /// Without a board head: the loader's font, and the text screen on the PCI VGA card, found on first use.
    vga_font: Option<font::Font<'static>>,
    vga: Vga,
    /// False while a video driver has the display; the next text takes it back.
    hal_owns_display: bool,
    /// The first STOP text has been offered to the L1 display (once: a bug check prints several strings).
    stop_on_l1: bool,
}

/// The VPro's FIFO waits are bounded by their poll counts, so the stall does nothing.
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

/// The text head of the board the loader's display node names.
enum Screen {
    Vpro(Console<'static, odsy::head::TextHead<Port>>),
    Kona(Console<'static, kona::head::TextHead<Port>>),
}

macro_rules! screen {
    ($s:expr, $c:ident => $e:expr) => {
        match $s {
            Screen::Vpro($c) => $e,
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

/// The legacy VGA ports and memory as `HalTranslateBusAddress` gives them for the console card: pointers into the head's wired window.
struct Card {
    ports: Mapped,
    memory: Mapped,
}

impl Card {
    fn new(ports: u32, memory: u32) -> Card {
        Card { ports: Mapped(ports as *mut u8), memory: Mapped(memory as *mut u8) }
    }
}

impl vga::Legacy for Card {
    fn out(&mut self, port: u16, v: u8) {
        self.ports.write8(u64::from(port) - u64::from(VGA_PORTS), v)
    }
    fn inp(&mut self, port: u16) -> u8 {
        self.ports.read8(u64::from(port) - u64::from(VGA_PORTS))
    }
    fn poke(&mut self, off: u32, v: u8) {
        self.memory.write8(u64::from(off), v)
    }
    fn peek(&mut self, off: u32) -> u8 {
        self.memory.read8(u64::from(off))
    }
}

/// The first legacy VGA port the HAL translates, and the first byte of the legacy VGA memory.
const VGA_PORTS: u32 = 0x3c0;
const VGA_MEMORY: u64 = 0xa_0000;

/// The VGA text screen: not looked for until the HAL has its PCI windows, and not again once no card is there.
enum Vga {
    Unprobed,
    Absent,
    Ready(vga::Text<Card>),
}

/// The font's glyph rows: 4 KiB, which must not be built on the kernel stack.
static mut GLYPHS: font::Rows = [[0; 16]; 256];
/// The console's character cells: 24 KB of zeroes in the image's bss, not on the kernel stack.
static mut CELLS: hal_display::console::Cells = [0; hal_display::console::MAX_CELLS];

static mut STATE: Option<State> = None;
/// Translation entries handed out for runs beyond the direct window; not in `State`, which is built on the boot stack.
static mut ATES: ate::Table = ate::Table::new(0);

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

/// Serialises the interrupt enables: the heads' enable words are read and written by whichever processor connects.
static IRQ_LOCK: hal_display::lock::Lock = hal_display::lock::Lock::new();
/// A type-1 configuration cycle is two accesses, the selector and the data, so two processors must not interleave them.
static CFG1_LOCK: hal_display::lock::Lock = hal_display::lock::Lock::new();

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

/// This processor's wired entries; the range must exist.
unsafe fn install_wired(s: &State, b: &mut Mmio) {
    if let Some(sw) = s.small {
        // pairs: the PCI heads' small windows, then the display's (see `graphics::pages`)
        wired::install(b, sw.va, &graphics::pages(&s.platform, sw.small_window, s.vpro.as_ref(), s.big.map(|g| g.io_page)));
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

/// The configuration data of the system node, where the firmware stage put its words.
unsafe fn system_data<'a>(loader_block: *mut c_void) -> Option<&'a [u8]> {
    let root = *((loader_block as usize + LOADER_CONFIGURATION_ROOT) as *const *const ConfigNode);
    if root.is_null() || (*root).data.is_null() {
        return None;
    }
    Some(core::slice::from_raw_parts((*root).data, (*root).data_length as usize))
}

/// The platform words the firmware stage put on the system node, else the Origin 300 defaults.
unsafe fn platform_from(loader_block: *mut c_void) -> Platform {
    system_data(loader_block).and_then(Platform::from_resource_list).unwrap_or(Platform::ORIGIN300)
}

#[no_mangle]
pub unsafe extern "C" fn HalInitSystem(phase: u32, loader_block: *mut c_void) -> u8 {
    let mut b = Mmio;
    if phase != 0 {
        // Phase 1: the memory manager is up, so the wired range can be reserved; then the clock starts.
        // IP7 reaches the CPU once the kernel lowers IRQL.
        let s = st();
        // the kernel has read it by now, and the hive it keeps must not
        if let Some(value) = s.pool_set.take() {
            value.write(0);
        }
        // every processor runs phase 1: the first reserves the range, each writes its own entry
        if s.small.is_none() {
            let widget = bedrock::widget_base(s.platform.bridge_widget);
            // a card's BAR no device window holds goes through a Bedrock big window and the fourth wired page
            if s.platform.board.is_pic() {
                let pics = s.platform.pics();
                for bus in 0..pics.buses() {
                    let Some(head) = pics.head(bus) else { continue };
                    let found = at_high(|| head.plan_big(&mut b, s.platform.present(bus) as u32, 0, &mut s.big_windows));
                    if let Some(p) = found {
                        s.big = Some(pci::Big { slot: p.device as u32, va: 0, pci: p.pci, size: p.size, window: p.window as u32, io_page: p.io_page });
                        s.big_bus = bus;
                        break;
                    }
                }
                trace!("HAL: big BAR {:x?} on bus {}\n", s.big, s.big_bus);
            } else if let Some(head_e) = s.platform.bus_slots(0) {
                // an XBridge board's option head: the same route through the XBridge's 32-bit memory alias
                s.big = at_high(|| bridge::xbig::plan(&mut b, &head_e, 0, &mut s.big_windows));
                trace!("HAL: big BAR {:x?} on bus 0\n", s.big);
            }
            match wired::reserve_pairs(&mut PtePool, widget, if s.vpro.is_some() || s.big.is_some() { 2 } else { 1 }) {
                Some(va) => {
                    s.small = Some(SmallWindow { va, small_window: widget });
                    if let Some(g) = s.big.as_mut() {
                        g.va = va + 3 * wired::PAGE;
                    }
                    trace!("HAL: wired window at {:#x}\n", va);
                }
                None => bug_check(HAL_BUGCHECK, init::WHY_NO_WIRED_RANGE, 0, 0, 0),
            }
        }
        at_high(|| install_wired(s, &mut b));
        // A further processor's clock and IPI mask wait for `secondary_ready`: its HAL interrupt
        // entries do not exist yet, and a line raised before they do is never cleared.
        if pcr().Number == 0 {
            s.clocks.arm(&mut b, 0);
            s.enables[0].enable_ipi(&mut s.heads, &mut b, &s.platform, s.at[0]);
        }
        return TRUE;
    }
    let platform = platform_from(loader_block);
    match init::phase0(&mut b, &mut Kern, &platform) {
        Err(e) => bug_check(e.code, e.a, e.b, 0, 0),
        Ok(ph) => {
            let screen = open_screen(loader_block as u32, &ph.platform);
            let vga_font = if screen.is_none() { oem_font(loader_block as u32) } else { None };
            (*(&raw mut ATES)).limit(ate::entries(&ph.platform));
            *(&raw mut STATE) = Some(State {
                platform: ph.platform,
                windows: ph.windows,
                windows_io: ph.io_windows,
                windows_later: ph.later_windows,
                small: None,
                big: None,
                big_bus: 0,
                big_windows: bedrock::big::Table::new(0),
                enables: [irq::Enables::default(); MAX_CPUS],
                heads: irq::Heads::default(),
                spread: irq::Spread::default(),
                clocks: clock::Clocks::new(ph.cal.interval),
                stall_scale: ph.cal.stall_scale,
                count_rate: ph.cal.rate,
                profile_ticks: clock::profile_ticks(ph.cal.rate, clock::PROFILE_DEFAULT),
                at: {
                    let mut at = [irq::Position(0); MAX_CPUS];
                    at[0] = irq::Position::of_this_cpu(&mut b);
                    at
                },
                io_packer: IoPacker::new(pci::IO_BASE),
                mem_packer: MemPacker::new(),
                behind_io: IoPacker::new(pic::behind::IO_BASE),
                behind_mem: {
                    let (base, limit) = ph.platform.behind_mem_range(&mut b);
                    MemPacker::within(base, limit)
                },
                direct_map: dma::read_direct_map(&mut b, &ph.platform),
                uart: ph.uart,
                uart_pci: ph.uart_pci,
                clock_bar: ph.uart.map(console::Uart::bar0),
                reset_display: core::ptr::null_mut(),
                stage_words: system_data(loader_block).and_then(bootvars::StageWords::from_resource_list),
                pool_set: None,
                vpro: display_config(loader_block as u32, &ph.platform),
                screen,
                vga_font,
                vga: Vga::Unprobed,
                hal_owns_display: true,
                stop_on_l1: false,
            });
            st().pool_set = grow_memory(loader_block);
            // UART only: the screen belongs to NT's own boot text, and the checks read the banner from the UART log.
            let line = crate::banner::format(&ph.banner);
            if let Some(u) = ph.uart {
                console::init(&mut b, u);
                console::put_str(&mut b, u, line.bytes());
            }
            if let (Some(u), Some(at)) = (ph.uart, ph.uart_pci) {
                // the HAL prints and takes debugger input on this port, so stock Serial must skip it
                *(&raw mut KdComPortInUse) = console::debugger_port(u, at);
            }
        }
    }
    TRUE
}

/// Adds the RAM the stage left out to the loader's memory list (`ramgrow`); the hive value to put back in phase 1.
unsafe fn grow_memory(loader_block: *mut c_void) -> Option<*mut u32> {
    let block = loader_block as usize;
    let more = st().stage_words?.more_ram?;
    // text-mode Setup's hive has no value to set
    if *((block + LOADER_SETUP_BLOCK) as *const usize) != 0 {
        return None;
    }
    let base = *((block + LOADER_REGISTRY_BASE) as *const *mut u8);
    let length = *((block + LOADER_REGISTRY_LENGTH) as *const u32) as usize;
    let hive = core::slice::from_raw_parts_mut(base, length);
    let value = ramgrow::grow((block + LOADER_MEMORY_LIST) as *const ramgrow::Link, hive, more)??;
    Some(base.add(value).cast())
}

/// The VPro board the loader's display controller node names, whether or not the loader gave a font.
unsafe fn display_config(block: u32, platform: &Platform) -> Option<odsy::display::Config> {
    let mem = |a: u32| *(a as *const u8);
    let mut cfg = [0u8; 128];
    let n = loader::display_node_named(&mem, block, odsy::display::IDENTIFIER.as_bytes(), &mut cfg)?;
    odsy::display::Config::parse_list(&cfg[..n]).and_then(|c| graphics::accept(platform, c))
}

/// The OEM font the loader left in memory, copied into the glyph rows.
unsafe fn oem_font(block: u32) -> Option<font::Font<'static>> {
    let mem = |a: u32| *(a as *const u8);
    let at = loader::font_address(&mem, block);
    if at == 0 {
        return None;
    }
    // the resource's own size field, capped
    let size = ((at + 2) as *const u32).read_unaligned().min(0x4000) as usize;
    font::Font::parse(core::slice::from_raw_parts(at as *const u8, size), &mut *(&raw mut GLYPHS))
}

/// The boot text head for the display node's board, when the loader gave a font. The Bedrock's own widget is the VPro board's host
/// when it restarts the board.
unsafe fn open_screen(block: u32, platform: &Platform) -> Option<Screen> {
    let font = oem_font(block)?;
    if let Some(d) = display_config(block, platform) {
        let win = odsy::Window { base: u64::from(d.base), lane: d.lane };
        let head = odsy::head::TextHead::new(Port, odsy::fifo::Fifo::standard(win), d.width, d.height).with_takeback(win, u32::from(platform.bedrock_widget));
        return Console::new(head, font, &mut *(&raw mut CELLS)).ok().map(Screen::Vpro);
    }
    let mem = |a: u32| *(a as *const u8);
    let mut cfg = [0u8; 128];
    let n = loader::display_node_named(&mem, block, kona::display::IDENTIFIER.as_bytes(), &mut cfg)?;
    let d = kona::display::Config::parse_list(&cfg[..n])?;
    let pipe = kona::Pipe { base: d.base as u64, lanes: kona::Lanes { lane: d.lane, sys_end: d.sys_end }, revision: 0, map_entries: 0 };
    let head = kona::head::TextHead::new(Port, &pipe, d.width, d.height);
    Console::new(head, font, &mut *(&raw mut CELLS)).ok().map(Screen::Kona)
}

#[no_mangle]
pub unsafe extern "C" fn HalInitializeProcessor(number: u32) {
    // Processor 0 is set up by HalInitSystem. A further one needs the per-processor halves of that.
    // Its interrupt table is rebuilt by the kernel after this call, so the entries, the IPI mask
    // and the clock wait for its first idle (`secondary_ready`).
    if number == 0 || number as usize >= MAX_CPUS {
        return;
    }
    let mut b = Mmio;
    init::secondary(&mut b);
    let s = st();
    // its own register says where it sits, whatever HalStartNextProcessor guessed
    s.at[number as usize] = irq::Position::of_this_cpu(&mut b);
    let mut k = Kern;
    k.install_irql_tables(irq::irql_mask(), irq::irql_table());
    at_high(|| install_wired(s, &mut b));
    trace!("HAL: processor {} initialised\n", number);
}

/// The slot (A or B) of its processor interface that NT processor `number` occupies.
pub unsafe fn slice_of(number: u8) -> u8 {
    st().at[number as usize % MAX_CPUS].slot()
}

/// A further processor's interrupts, once the kernel has finished with its PCR: the HAL's
/// entries in `InterruptRoutine`, the error routines, its IPI mask and its clock.
unsafe fn secondary_ready(number: usize) {
    let mut b = Mmio;
    let s = st();
    let mut k = Kern;
    // not in HalInitializeProcessor: the kernel puts its own 50 back after that call, so stalls run short
    k.set_stall_scale(s.stall_scale);
    k.install_error_routines();
    k.install_interrupt_entries();
    at_high(|| {
        s.enables[number].enable_ipi(&mut s.heads, &mut b, &s.platform, s.at[number]);
        s.clocks.arm(&mut b, number);
    });
    trace!("HAL: processor {} takes interrupts\n", number);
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
    match state_opt().and_then(|s| Some(console::range(s.uart?, s.uart_pci?))) {
        Some(port) => {
            report_hal_resources(crate::banner::NAME, &[port]);
        }
        None => report_hal_name(crate::banner::NAME),
    }
}

#[no_mangle]
pub unsafe extern "C" fn HalProcessorIdle() {
    let mut b = Mmio;
    let number = pcr().Number as usize;
    if number != 0 && number < MAX_CPUS && !st().clocks.is_armed(number) {
        secondary_ready(number);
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
    // outside the window the buffer is mapped through the translation table; HalFreeCommonBuffer gives the entries back
    let bus = dma::reachable(phys, len, reg).or_else(|| ate_map(phys, len).filter(|&(_, n)| n == len).map(|(l, _)| l));
    match bus {
        Some(l) => {
            *logical = LargeInt::from_u64(l as u64);
            va
        }
        None => {
            ate_unmap(phys);
            MmFreeContiguousMemory(va);
            core::ptr::null_mut()
        }
    }
}

#[no_mangle]
pub unsafe extern "C" fn HalFreeCommonBuffer(_adapter: *mut c_void, _len: u32, _logical: u64, va: *mut c_void, _cached: u8) {
    ate_unmap(MmGetPhysicalAddress(va).QuadPart as u64);
    MmFreeContiguousMemory(va);
}

#[no_mangle]
pub unsafe extern "C" fn HalFlushCommonBuffer() -> u8 {
    TRUE
}

/// Serialises the translation table and the entries written for it.
static ATE_LOCK: hal_display::lock::Lock = hal_display::lock::Lock::new();

/// Maps the physical run `phys`, `bytes` long, through the translated window: its bus address and the bytes it covers.
unsafe fn ate_map(phys: u64, bytes: u32) -> Option<(u32, u32)> {
    let s = st();
    let _lock = ATE_LOCK.enter(hal_display::lock::SPINS);
    let m = (*(&raw mut ATES)).map(phys, bytes)?;
    let widget = dma::bedrock_widget(s.direct_map);
    at_high(|| ate::program(&mut Mmio, &s.platform, &m, phys, widget));
    Some((m.logical, m.bytes))
}

/// Frees the translation entries of the run that began at `phys`, if it has any.
unsafe fn ate_unmap(phys: u64) {
    let s = st();
    let _lock = ATE_LOCK.enter(hal_display::lock::SPINS);
    if let Some((first, pages)) = (*(&raw mut ATES)).unmap(phys) {
        at_high(|| ate::clear(&mut Mmio, &s.platform, first, pages));
    }
}

static mut ADAPTER: dma::Adapter = dma::Adapter { magic: dma::ADAPTER_MAGIC, map_registers: 0 };
/// The adapter of a master whose description asked for 64-bit addresses (see `dma::wants_64_bit`).
static mut ADAPTER64: dma::Adapter = dma::Adapter { magic: dma::ADAPTER64_MAGIC, map_registers: 0 };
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
    if dma::wants_64_bit(d.Reserved1) {
        (*(&raw mut ADAPTER64)).map_registers = n;
        return (&raw mut ADAPTER64).cast();
    }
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

/// A coherent machine has nothing to flush when a transfer ends, but a run mapped through the translation table gives its entries back.
#[no_mangle]
pub unsafe extern "C" fn IoFlushAdapterBuffers(_adapter: *mut c_void, mdl: *mut _MDL, _base: *mut c_void, va: *mut c_void, len: u32, _write: u8) -> u8 {
    let m = &*mdl;
    let view = dma::Mdl { start_va: m.StartVa as u32, byte_offset: m.ByteOffset, byte_count: m.ByteCount, pages: mdl_pages(mdl) };
    let s = st();
    let _lock = ATE_LOCK.enter(hal_display::lock::SPINS);
    let clear = |first, pages| at_high(|| ate::clear(&mut Mmio, &s.platform, first, pages));
    if CRASH_DUMP {
        (*(&raw mut ATES)).unmap_dump(clear);
    } else {
        (*(&raw mut ATES)).unmap_transfer(&view, va as u32, len, clear);
    }
    TRUE
}

/// The physical run at `va`, as the bus address a head reaches it at, and its length in `*length`: through the direct window where
/// it fits, else through the translation table, which may cover less than was asked (the driver maps the rest next).
#[no_mangle]
pub unsafe extern "C" fn IoMapTransfer(adapter: *mut c_void, mdl: *mut _MDL, _base: *mut c_void, va: *mut c_void, length: *mut u32, _write: u8) -> _LARGE_INTEGER {
    let m = &*mdl;
    let view = dma::Mdl { start_va: m.StartVa as u32, byte_offset: m.ByteOffset, byte_count: m.ByteCount, pages: mdl_pages(mdl) };
    let reg = st().direct_map;
    trace!("HAL: map transfer va {:#x} len {}\n", va as usize, *length);
    let mut out: _LARGE_INTEGER = core::mem::zeroed();
    let run = dma::transfer_run(&view, va as u32, *length, CRASH_DUMP);
    // a master that asked for 64-bit addresses reaches any run through the 64-bit direct window: no translation entry, no length cut
    if !adapter.is_null() && (*adapter.cast::<dma::Adapter>()).magic == dma::ADAPTER64_MAGIC {
        if let Some((p, n)) = run {
            if let Some(l) = dma::logical64(p, dma::bedrock_widget(reg)) {
                *length = n;
                out.QuadPart = l as i64;
                return out;
            }
        }
    }
    match run.and_then(|(p, n)| dma::reachable(p, n, reg).map(|l| (l, n)).or_else(|| ate_map(p, n))) {
        Some((logical, n)) => {
            *length = n;
            out.QuadPart = logical as i64;
        }
        // no run, or every translation entry is in use
        None => bug_check(init::HAL_BUGCHECK, if run.is_some() { init::WHY_DMA_ATES } else { init::WHY_DMA_RANGE }, va as u32, *length, 0),
    }
    out
}

/// Set when the crash dump path starts (its first call is for its registers): only a dump may map outside its MDL.
static mut CRASH_DUMP: bool = false;

/// The dump path's map registers: a non-NULL base within what the adapter reported, or NULL and zero. It takes no lock, which a
/// frozen processor could hold.
#[no_mangle]
pub unsafe extern "C" fn HalAllocateCrashDumpRegisters(adapter: *mut c_void, registers: *mut u32) -> *mut c_void {
    CRASH_DUMP = true;
    (*(&raw mut ATES)).begin_dump();
    let a = adapter.cast::<dma::Adapter>();
    if !a.is_null() {
        if let Some(n) = dma::crash_dump_registers(&*a, *registers) {
            *registers = n;
            return (&raw mut MAP_REGISTER_BASE).cast();
        }
    }
    *registers = 0;
    core::ptr::null_mut()
}

#[no_mangle]
pub unsafe extern "C" fn HalReadDmaCounter(_adapter: *mut c_void) -> u32 {
    0
}

#[no_mangle]
pub unsafe extern "C" fn HalTranslateBusAddress(interface: u32, bus_number: u32, addr: u64, space: *mut u32, out: *mut u64) -> u8 {
    match translate_bus_address(st(), interface, bus_number, addr, &mut *space) {
        Some(p) => {
            *out = p;
            TRUE
        }
        None => FALSE,
    }
}

/// The pointer `HalTranslateBusAddress` gives for a bus address, and in `space` the address space it is in.
unsafe fn translate_bus_address(s: &mut State, interface: u32, bus_number: u32, addr: u64, space: &mut u32) -> Option<u64> {
    let small = s.small;
    let (interface, bus_number) = match isa::route(interface, bus_number, addr, *space, || console_vga_bus(s)) {
        isa::Route::AsAsked => (interface, bus_number),
        isa::Route::Pci(bus) => (bridge::pci::PCI_BUS, bus),
        isa::Route::Refuse => return None,
    };
    // a bus with no VGA card refuses the legacy VGA probe, which would take one of the head's four windows
    if at_high(|| s.platform.refuses_vga_probe(&mut Mmio, bus_number, interface, addr, *space)) {
        return None;
    }
    // the VPro's widget page is the HAL's second wired entry: a pointer into it, address space 1, as a PCI window gives
    if let (Some(v), Some(w), 0, 0) = (s.vpro.as_ref(), small, interface, bus_number) {
        if let Some(p) = wired::pointer(w.va + wired::PAIR, 0, u64::from(v.base), addr) {
            *space = 1;
            return Some(u64::from(p));
        }
    }
    // the bus behind a bridge is reached through its head's windows: head 0's
    let bus_number = if s.platform.secondary_bus() == Some(bus_number as u8) { 0 } else { bus_number };
    // a BAR the head's device windows do not hold is a pointer into the wired page of its big window
    if let Some(g) = s.big.filter(|_| s.big_bus as u32 == bus_number && small.is_some()) {
        if let Some((p, sp)) = graphics::translate_big(&g, interface, addr, *space) {
            *space = sp;
            return Some(p);
        }
    }
    let r = at_high(|| match bus_number {
        // bus 1 is the IOC3 head, the second page of the wired pair; a PIC's head 1 is in the first
        1 => {
            let io = if s.platform.board.is_pic() {
                small
            } else {
                small.map(|w| SmallWindow { va: w.va + wired::PAGE, small_window: bedrock::widget_base(s.platform.io_widget) })
            };
            pci::translate(&mut Mmio, &mut s.windows_io, io, None, interface, 0, addr, *space)
        }
        2 | 3 if s.platform.buses() > bus_number as u8 => {
            let later = small.and_then(|w| w.of_bus(&s.platform.pics(), bus_number as u8));
            match s.windows_later.as_mut() {
                Some(w) => pci::translate(&mut Mmio, &mut w[bus_number as usize & 1], later, None, interface, 0, addr, *space),
                None => None,
            }
        }
        _ => pci::translate(&mut Mmio, &mut s.windows, small, None, interface, bus_number, addr, *space),
    });
    trace!("HAL: translate if {} bus {} addr {:#x} space {} -> {:x?}\n", interface, bus_number, addr, *space, r);
    let (phys, sp) = r?;
    *space = sp;
    Some(phys)
}

/// The first PCI bus holding a VGA controller: the head the console card is on.
fn console_vga_bus(s: &State) -> Option<u32> {
    (0..s.platform.buses()).find(|&b| s.platform.bus_slots(b).is_some_and(|p| at_high(|| pci::has_vga(&mut Mmio, &p)))).map(u32::from)
}

const PCI_CONFIGURATION: u32 = 4;

/// Configuration space of PCI buses 0 and 1 (the option-card and IOC3 heads), and 2 and 3 on a Tezro's second PIC; the other
/// bus data types (EISA, POS, CMOS) do not exist here.
unsafe fn bus_data(ty: u32, bus: u32, slot: u32, buf: *mut c_void, offset: u32, len: u32, write: bool) -> u32 {
    if ty != PCI_CONFIGURATION || len == 0 {
        return 0;
    }
    let s = st();
    let Some(p) = u8::try_from(bus).ok().and_then(|bus| s.platform.bus_slots(bus)) else { return 0 };
    let n = at_high(|| {
        let _lock = CFG1_LOCK.enter(hal_display::lock::SPINS);
        if write {
            pci::config_write(&mut Mmio, &p, slot, offset, core::slice::from_raw_parts(buf as *const u8, len as usize)) as u32
        } else {
            let out = core::slice::from_raw_parts_mut(buf as *mut u8, len as usize);
            let n = pci::config_read(&mut Mmio, &p, slot, offset, out);
            s.platform.ioc3_interrupt_line(bus, slot, offset, &mut out[..n]);
            n as u32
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
    let s = st();
    // the IOC3 on an XBridge board's bus 1 is set up by the stage and the HAL, not assigned to a driver
    if bus_type != 5 || !s.platform.assignable_slot(bus, slot) {
        return STATUS_INVALID_PARAMETER;
    }
    let Some(p) = s.platform.bus_slots(bus as u8) else { return STATUS_INVALID_PARAMETER };
    let behind = s.platform.secondary_bus() == Some(bus as u8);
    let w = match bus {
        _ if behind || bus == 0 => &s.windows,
        1 => &s.windows_io,
        _ => match s.windows_later.as_ref() {
            Some(w) => &w[bus as usize & 1],
            None => return STATUS_INVALID_PARAMETER,
        },
    };
    let (io, mem) = if behind { (&mut s.behind_io, &mut s.behind_mem) } else { (&mut s.io_packer, &mut s.mem_packer) };
    let r = at_high(|| {
        let _lock = CFG1_LOCK.enter(hal_display::lock::SPINS);
        pci::assign_slot_routed(&mut Mmio, &p, w, s.big.filter(|_| s.big_bus as u32 == bus), io, mem, slot, s.platform.pin_rule(bus))
    });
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
pub unsafe extern "C" fn HalGetInterruptVector(_interface: u32, bus: u32, level: u32, _vector: u32, irql: *mut u8, affinity: *mut u32) -> u32 {
    trace!("HAL: interrupt vector for bus {} level {} vector {}\n", bus, level, _vector);
    // HalAssignSlotResources reports the Bridge pin as both level and vector
    let p = &st().platform;
    // the bus behind a bridge raises its head's pins: head 0's
    let bus = if p.secondary_bus() == Some(bus as u8) { 0 } else { bus };
    if p.board.is_pic() && (2..4).contains(&bus) && bus >= p.buses() as u32 {
        return 0;
    }
    match irq::from_bus_level(bus, level) {
        Some((v, i)) => {
            let s = st();
            *irql = i;
            *affinity = at_high(|| {
                let _lock = IRQ_LOCK.enter(hal_display::lock::SPINS);
                s.spread.affinity((v - irq::VECTOR_BASE) as u8, &s.at, s.clocks.armed())
            });
            v
        }
        None => 0,
    }
}

#[no_mangle]
pub unsafe extern "C" fn HalEnableSystemInterrupt(vector: u32, _irql: u8, _mode: u32) -> u8 {
    trace!("HAL: enable vector {:#x}\n", vector);
    let s = st();
    match irq::source_on(&s.platform, vector) {
        Some(src) => {
            let n = pcr().Number as usize % MAX_CPUS;
            at_high(|| {
                let _lock = IRQ_LOCK.enter(hal_display::lock::SPINS);
                // a device level is enabled on the one processor that serves it; anywhere else is refused
                if irq::device_level(src).is_some_and(|l| !s.spread.admit(l, &s.at, n)) {
                    return FALSE;
                }
                s.enables[n].enable(&mut s.heads, &mut Mmio, &s.platform, s.at[n], src);
                TRUE
            })
        }
        None => FALSE,
    }
}

#[no_mangle]
pub unsafe extern "C" fn HalDisableSystemInterrupt(vector: u32, _irql: u8) {
    let s = st();
    if let Some(src) = irq::source_on(&s.platform, vector) {
        let n = pcr().Number as usize % MAX_CPUS;
        at_high(|| {
            let _lock = IRQ_LOCK.enter(hal_display::lock::SPINS);
            s.enables[n].disable(&mut s.heads, &mut Mmio, &s.platform, s.at[n], src)
        });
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
#[no_mangle]
pub unsafe extern "C" fn HalStartProfileInterrupt(source: u32) {
    let s = st();
    if source == PROFILE_TIME && s.profile_ticks != 0 {
        let ticks = s.profile_ticks;
        at_high(|| s.clocks.start_profile(&mut Mmio, pcr().Number as usize, ticks));
    }
}

#[no_mangle]
pub unsafe extern "C" fn HalStopProfileInterrupt(source: u32) {
    if source == PROFILE_TIME {
        let s = st();
        at_high(|| s.clocks.stop_profile(&mut Mmio, pcr().Number as usize));
    }
}

#[no_mangle]
pub unsafe extern "C" fn HalCalibratePerformanceCounter(_number: *mut i32) {}

#[no_mangle]
pub unsafe extern "C" fn HalRequestIpi(mask: u32) {
    let s = st();
    irq::send_ipi(&mut Mmio, mask, s.at, s.platform.nasid);
}

#[no_mangle]
pub unsafe extern "C" fn HalStartNextProcessor(loader_block: *mut c_void, state: *mut c_void) -> u8 {
    // the firmware parks a processor on its restart block (devarc's `secondary`); this takes the
    // first block that is ready and not started, as the shipped multiprocessor HALs do
    const CONTEXT_A0: usize = 160;
    const CONTEXT_FIR: usize = 284;
    const LOADER_PRCB: usize = 28;
    let s = st();
    let first = || word(arcfw::restart::SPB_KSEG0 as *mut u32, SPB_FIRST_BLOCK) as *mut u32;
    let nth = |number: usize| (0..number).fold(first(), |rb, _| word(rb, NEXT) as *mut u32);
    let hand = |rb: *mut u32, number: usize| {
        let ctx = state as *const u8;
        set_word(rb, 10, *(ctx.add(CONTEXT_A0) as *const u32));
        set_word(rb, 11, *(ctx.add(CONTEXT_FIR) as *const u32));
        let prcb = *((loader_block as usize + LOADER_PRCB) as *const *mut u8);
        *prcb.add(16) = number as u8;
        *(prcb.add(24) as *mut u32) = smp::cached(rb as u32);
    };
    // A processor the stage did not park waits in the PROM's loop, on the little-endian PROM route, and is launched there.
    let (status, n) = block_status();
    let nasid = s.platform.nasid;
    let waiting = (1..n).find(|&i| status[i] & smp::START == 0).filter(|&i| status[i] & smp::READY == 0);
    if let Some(number) = waiting.filter(|_| launch::prom_route(&mut Mmio, u64::from(nasid) << 33)) {
        if let Some(pos) = irq::assign_position(&mut Mmio, nasid, &mut s.at, number) {
            let rb = nth(number);
            hand(rb, number);
            set_word(rb, BOOT_STATUS, smp::START);
            let pause = |b: &mut Mmio| clock::stall(b, pcr().StallScaleFactor, 1000);
            let launched = launch::launch(&mut Mmio, u64::from(nasid) << 33, nasid, pos.0, launch::started(false), smp::cached(rb as u32), pause);
            trace!("HAL: processor {} at {:#x} launched through the PROM: {:?}\n", number, pos.0, launched);
            return if launched == launch::Launched::Taken { TRUE } else { FALSE };
        }
    }
    // a processor the stage chained a block for may still be coming up; NT would otherwise run without it
    let pause = || clock::stall(&mut Mmio, pcr().StallScaleFactor, 1000);
    let waited_from = trace_rt();
    let Some(number) = smp::take(|| block_status(), pause) else {
        trace!("HAL: no processor to start, {} RT ticks waited\n", trace_rt().wrapping_sub(waited_from));
        return FALSE;
    };
    let rb = nth(number);
    let status = word(rb, BOOT_STATUS);
    // The firmware does not say which processor parked on which block: each takes the lowest
    // fitted position the earlier ones do not hold (the Origin 300 fits interface 0 slot A
    // and interface 1 slot A). The processor's own CPU number register settles it later.
    if let Some(_pos) = irq::assign_position(&mut Mmio, s.platform.nasid, &mut s.at, number) {
        trace!("HAL: processor {} at {:#x}\n", number, _pos.0);
    }
    hand(rb, number);
    set_word(rb, BOOT_STATUS, status | smp::START);
    trace!("HAL: starting processor {} at {:#x}, {} RT ticks waited\n", number, *((state as *const u8).add(CONTEXT_FIR) as *const u32), trace_rt().wrapping_sub(waited_from));
    TRUE
}

/// Word indexes of the SPB's first-block pointer, and of a restart block's next pointer and BootStatus.
const SPB_FIRST_BLOCK: usize = 3;
const NEXT: usize = 3;
const BOOT_STATUS: usize = 7;

/// Each chained restart block's BootStatus in chain order, and how many blocks there are.
unsafe fn block_status() -> ([u32; MAX_CPUS], usize) {
    let mut status = [0u32; MAX_CPUS];
    let mut n = 0;
    let mut rb = word(arcfw::restart::SPB_KSEG0 as *mut u32, SPB_FIRST_BLOCK) as *mut u32;
    while !rb.is_null() && n < MAX_CPUS {
        status[n] = word(rb, BOOT_STATUS);
        rb = word(rb, NEXT) as *mut u32;
        n += 1;
    }
    (status, n)
}

/// A word of a restart block (or the SPB), which the parked processors write.
unsafe fn word(block: *mut u32, i: usize) -> u32 {
    core::ptr::read_volatile(block.add(i))
}

unsafe fn set_word(block: *mut u32, i: usize, v: u32) {
    core::ptr::write_volatile(block.add(i), v)
}

/// The Hub real-time count for the trace lines; 0 without the feature.
unsafe fn trace_rt() -> u64 {
    if cfg!(feature = "trace") { clock::rt_count(&mut Mmio) } else { 0 }
}

/// The Hub real-time counter, shared by the node's CPUs, at 1.25 MHz.
#[no_mangle]
pub unsafe extern "C" fn KeQueryPerformanceCounter(frequency: *mut _LARGE_INTEGER) -> _LARGE_INTEGER {
    let count = clock::rt_count(&mut Mmio);
    if !frequency.is_null() {
        (*frequency).QuadPart = bedrock::pi::RT_HZ as i64;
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
    let Some(bar0) = s.clock_bar else { return FALSE };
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
    let Some(bar0) = s.clock_bar else { return FALSE };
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

// ---- boot variables ----

static mut BOOT_ENV: Env = Env::new();

/// The stage's environment page, through KSEG0: any processor calls this, and KSEG1 is slice-flipped this low.
unsafe fn boot_vars() -> Option<&'static mut [u8]> {
    let (phys, size) = (*(&raw mut STATE)).as_ref()?.stage_words?.page;
    Some(core::slice::from_raw_parts_mut(smp::cached(bootvars::KSEG1 | phys) as *mut u8, size as usize))
}

#[no_mangle]
pub unsafe extern "C" fn HalGetEnvironmentVariable(name: *const u8, length: u16, buffer: *mut u8) -> u32 {
    let out = core::slice::from_raw_parts_mut(buffer, length as usize);
    if bootvars::in_nvram(cstr(name)) {
        let Some(bar0) = state_opt().and_then(|s| s.clock_bar) else { return bootvars::ENOENT };
        return at_high(|| bootvars::get_nvram(&mut Mmio, bar0, out));
    }
    let Some(page) = boot_vars() else { return bootvars::ENOENT };
    match state_opt().and_then(|s| s.clock_bar) {
        Some(bar0) => at_high(|| bootvars::get_var(&mut Mmio, bar0, page, &mut *(&raw mut BOOT_ENV), cstr(name), out)),
        None => at_high(|| bootvars::get(page, &mut *(&raw mut BOOT_ENV), cstr(name), out)),
    }
}

#[no_mangle]
pub unsafe extern "C" fn HalSetEnvironmentVariable(name: *const u8, value: *const u8) -> u32 {
    if bootvars::in_nvram(cstr(name)) {
        let Some(bar0) = state_opt().and_then(|s| s.clock_bar) else { return bootvars::EIO };
        return at_high(|| bootvars::set_nvram(&mut Mmio, bar0, cstr(value)));
    }
    let Some(page) = boot_vars() else { return bootvars::EIO };
    let r = match state_opt().and_then(|s| s.clock_bar) {
        Some(bar0) => at_high(|| bootvars::set_var(&mut Mmio, bar0, page, &mut *(&raw mut BOOT_ENV), cstr(name), cstr(value))),
        None => at_high(|| bootvars::set(page, &mut *(&raw mut BOOT_ENV), cstr(name), cstr(value))),
    };
    if r != bootvars::ESUCCESS {
        return r;
    }
    at_high(|| keep(name, value))
}

/// One processor at a time in the stage's flash-log service.
static LOG_BUSY: core::sync::atomic::AtomicBool = core::sync::atomic::AtomicBool::new(false);

/// A name the stage keeps in its flash log goes there too, so it is still set after a power cycle. A stage with no service keeps RAM only.
unsafe fn keep(name: *const u8, value: *const u8) -> u32 {
    use core::sync::atomic::Ordering::{Acquire, Release};
    let Some(entry) = state_opt().filter(|_| arcfw::flashlog::is_logged(cstr(name))).and_then(|s| irix_entry(s)) else { return bootvars::ESUCCESS };
    while LOG_BUSY.swap(true, Acquire) {
        core::hint::spin_loop();
    }
    let service: extern "C" fn(u32, *const u8, *const u8) -> u32 = core::mem::transmute(entry as usize);
    let status = service(irix::SERVICE_LOG, name, value);
    LOG_BUSY.store(false, Release);
    if status != 0 {
        trace!("HAL: the flash log refused a variable, status {}\n", status);
        return bootvars::EIO;
    }
    bootvars::ESUCCESS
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

unsafe fn say(s: &State, t: &str) {
    if let Some(u) = s.uart {
        console::put_str(&mut Mmio, u, t.as_bytes());
    }
}

/// The stage's way back to IRIX, if its build has one.
fn irix_entry(s: &State) -> Option<u32> {
    irix::service_entry(s.stage_words)
}

/// With `OSMODE=irix` in the stage's page: stop the other processor, run the stage's flash rewrite on processor 0, reset
/// into SGI's PROM. Returns, and the restart stays NT's, when OSMODE says otherwise or the switch is refused.
unsafe fn return_to_irix_if_asked() {
    let (Some(page), Some(s)) = (boot_vars(), state_opt()) else { return };
    if !bootvars::wants_irix(page, &mut *(&raw mut BOOT_ENV)) {
        return;
    }
    let mut refuse = |why: &str| irix::refuse(page, &mut *(&raw mut BOOT_ENV), |t| say(s, t), why);
    say(s, "HAL: OSMODE irix: restarting in IRIX\n");
    let Some(entry) = irix_entry(s) else { return refuse("this stage has no way back to IRIX") };
    KeSwapIrql(IRQL_HIGH);
    // the other NT processor stops in its next interprocessor interrupt; it never takes another instruction of the kernel's
    match irix::begin(&mut Mmio, &irix::SWITCH, pcr().Number as u8, s.clocks.armed() & !1, |n| HalRequestIpi(1 << n)) {
        irix::Step::RunHere => {}
        irix::Step::Spin => loop {
            core::hint::spin_loop();
        },
        irix::Step::Refuse(why) => return refuse(why),
    }
    if let Some(why) = rewrite_and_reset(s, entry) {
        refuse(why);
    }
}

/// Processor 0's interprocessor interrupt, after processor 1 handed the return over: the same rewrite, and on a refusal NT's
/// own restart, since processor 1 is spinning in its call.
pub unsafe fn finish_return_to_irix() -> ! {
    let (Some(page), Some(s)) = (boot_vars(), state_opt()) else { loop {} };
    let why = if !irix::stop_rest(&mut Mmio, &irix::SWITCH, s.clocks.armed(), |n| HalRequestIpi(1 << n)) {
        Some(irix::OTHER_STUCK)
    } else {
        irix_entry(s).map_or(Some("this stage has no way back to IRIX"), |e| rewrite_and_reset(s, e))
    };
    if let Some(why) = why {
        irix::refuse(page, &mut *(&raw mut BOOT_ENV), |t| say(s, t), why);
    }
    reset::local_reset(&mut Mmio, &geometry());
    loop {}
}

/// On the boot processor with the other stopped: park, run the service, reset the node. `Some` is a refusal.
unsafe fn rewrite_and_reset(s: &State, entry: u32) -> Option<&'static str> {
    let mut b = Mmio;
    let nasid = s.platform.nasid;
    let here = bedrock::bedrock64(&mut b, bedrock::PI + bedrock::pi::CPU_NUM) as u8 & 3;
    let others = irix::others(&mut b, nasid, here);
    if irix::park(&mut b, nasid, others).is_err() {
        return Some("another processor would not park");
    }
    say(s, "HAL: return to IRIX: warning: sector 0 is erased next; a power loss before it is rewritten needs external reprogramming\n");
    say(s, "HAL: return to IRIX: rewriting sector 0 from the stock copy\n");
    let service: extern "C" fn(u32, *const u8, *const u8) -> u32 = core::mem::transmute(entry as usize);
    let status = service(irix::SERVICE_SWITCH, core::ptr::null(), core::ptr::null());
    irix::unpark(&mut b, nasid, others);
    if status != 0 {
        return Some(irix::refusal(status));
    }
    say(s, "HAL: return to IRIX: sector 0 rewritten, big-endian, block kept; resetting the node\n");
    irix::restore_heads(&mut b, &s.platform);
    // the stock PROM's second processor must not trust the stage's parameter block
    core::ptr::write_volatile((bootvars::KSEG1 + 0x1000) as *mut u32, 0);
    irix::reset_into_prom(&mut b, &geometry());
    None
}

#[no_mangle]
pub unsafe extern "C" fn HalReturnToFirmware(routine: u32) -> ! {
    let mut b = Mmio;
    trace!("HAL: return to firmware {} on processor {}, restart blocks {:x?}\n", routine, pcr().Number, block_status());
    // IRIX's restart path stores the request word and resets the node; its halt and restart leave the PROM the same word.
    let nodes = [state_opt().map_or(0, |s| s.platform.nasid)];
    match routine {
        RESTART | REBOOT => {
            return_to_irix_if_asked();
            let kind = if routine == REBOOT { reset::Kind::Reboot } else { reset::Kind::Restart };
            reset::restart(&mut b, &geometry(), &nodes, kind)
        }
        HALT | INTERACTIVE => reset::restart(&mut b, &geometry(), &nodes, reset::Kind::Restart),
        POWER_OFF => {
            if let Some(u) = (*(&raw mut STATE)).as_ref().and_then(|s| s.uart) {
                console::put_str(&mut b, u, reset::SAFE_TO_TURN_OFF);
            }
            let nasid = nodes[0];
            let _ = bedrock::l1::power_off(&mut bedrock::l1::IoUart { io: &mut Mmio, nasid });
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
    trace!("HAL: display on processor {}\n", pcr().Number);
    let _lock = DISPLAY_LOCK.enter(hal_display::lock::SPINS);
    if let Some(state) = (*(&raw mut STATE)).as_mut() {
        if let Some(c) = state.screen.as_mut() {
            let taking_back = !state.hal_owns_display;
            // as on the VGA head, a driver's debug line must not repaint the display driver's screen: only a bug check takes it back
            if !taking_back || vga::is_stop_text(cstr(s)) {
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
        } else {
            display_on_vga(state, cstr(s));
        }
        if let Some(u) = state.uart {
            console::put_str(&mut Mmio, u, cstr(s));
        }
        // IRIX shows its panic on the L1 display of a tower Tezro only; `show_stop` asks the L1 which brick this is, and a silent L1 shows nothing
        if state.platform.board.is_pic() && !state.stop_on_l1 && cstr(s).windows(5).any(|w| w == b"STOP:") {
            state.stop_on_l1 = true;
            let _ = bedrock::l1::show_stop(&mut bedrock::l1::IoUart { io: &mut Mmio, nasid: state.platform.nasid }, cstr(s));
        }
    }
}

/// The text on the PCI VGA card when no VPro head draws it: the card goes into text mode with the first string, and again at a bug check
/// once a video driver has had it. A board with no VGA card, or no font from the loader, shows nothing.
unsafe fn display_on_vga(state: &mut State, text: &[u8]) {
    if state.vga_font.is_none() {
        return;
    }
    if let Vga::Unprobed = state.vga {
        // before the first translation the HAL has no windows to reach a card through
        if state.small.is_none() {
            return;
        }
        if console_vga_bus(state).is_none() {
            state.vga = Vga::Absent;
            return;
        }
        let (mut io, mut mem) = (1, 0);
        let (Some(ports), Some(memory)) = (
            translate_bus_address(state, bridge::pci::ISA, 0, u64::from(VGA_PORTS), &mut io),
            translate_bus_address(state, bridge::pci::ISA, 0, VGA_MEMORY, &mut mem),
        ) else {
            return;
        };
        if let Some(font) = state.vga_font.as_ref() {
            state.vga = Vga::Ready(vga::Text::new(Card::new(ports as u32, memory as u32), font));
        }
        state.hal_owns_display = true;
    }
    if let (Some(font), Vga::Ready(t)) = (state.vga_font.as_ref(), &mut state.vga) {
        // a print at the caller's level lets the display driver's thread in part way through the font load, and its writes land on our registers
        let _raised = Raised::new(|level| KeSwapIrql(level), IRQL_HIGH, false, text);
        if !state.hal_owns_display {
            // bench drivers print through HalDisplayString while Win32 starts; retaking the card then rewrites registers vga.sys is part way through
            if !vga::is_stop_text(text) {
                return;
            }
            state.hal_owns_display = true;
            t.reclaim(font);
        }
        t.write(text);
    }
}

#[no_mangle]
pub unsafe extern "C" fn HalQueryDisplayParameters(w: *mut u32, h: *mut u32, col: *mut u32, row: *mut u32) {
    let _lock = DISPLAY_LOCK.enter(hal_display::lock::SPINS);
    let (cols, rows, c, r) = match state_opt() {
        Some(State { screen: Some(c), .. }) => (c.size().0, c.size().1, c.cursor().0, c.cursor().1),
        Some(State { vga: Vga::Ready(t), .. }) => (t.size().0, t.size().1, t.cursor().0, t.cursor().1),
        _ => (80, 25, 0, 0),
    };
    (*w, *h, *col, *row) = (cols, rows, c, r);
}

#[no_mangle]
pub unsafe extern "C" fn HalSetDisplayParameters(column: u32, row: u32) {
    let _lock = DISPLAY_LOCK.enter(hal_display::lock::SPINS);
    match state_opt() {
        Some(State { screen: Some(c), .. }) => c.set_cursor(column, row),
        Some(State { vga: Vga::Ready(t), .. }) => t.set_cursor(column, row),
        _ => {}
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
        return 0;
    }
    let _lock = DISPLAY_LOCK.enter(hal_display::lock::SPINS);
    let file: &'static [u8] = core::slice::from_raw_parts(array, len as usize);
    match (state_opt().and_then(|s| s.screen.as_mut()), odsy::ucode::check(file)) {
        (Some(Screen::Vpro(c)), Ok(records)) => {
            c.head().set_microcode(records);
            TRUE
        }
        _ => 0,
    }
}

#[no_mangle]
pub unsafe extern "C" fn HalMakeBeep(_frequency: u32) -> u8 {
    FALSE
}

/// No x86 emulation: the VGA text screen programs the card's registers itself.
#[no_mangle]
pub unsafe extern "C" fn HalCallBios() -> u8 {
    FALSE
}

/// The bus address of the port the HAL uses as the debugger's, which stock `Serial` skips (zero: none).
#[no_mangle]
pub static mut KdComPortInUse: u32 = 0;

fn uart() -> Option<console::Uart> {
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
