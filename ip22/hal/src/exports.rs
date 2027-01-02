//! The 69 names the kernel and drivers import from the HAL. Each is a thin wrapper that reads
//! kernel state, calls the logic in the other modules against the hardware backend, and writes
//! the results back. What the machine cannot do returns a plain "not available".
use crate::cache::{self, Geometry, GeometryError, IoBuf};
use crate::fault::{self, Outcome, Probe};
use crate::init::{self, Kernel, HAL_BUGCHECK};
use crate::nt::*;
use crate::isr::{self, Stats};
use crate::{banner, bootvars, bus, cacheerr, clock, dma, express, impact, irq, nodes, ostype, reset};
use ioc2::ioc::Board;
use hal_display::takeback::Raised;
use hal_display::{font, loader, Console, Head};
use core::arch::global_asm;
use core::ffi::c_void;
use core::panic::PanicInfo;
use hal_common::clock::{PerfCounter, TIME_INCREMENT};
use ip22hw::hw::Hw;
use mips_cpu::Cp0;
use mmio::Io;
use ioc2::int3::{Enables, Int3};
use ioc2::ioc;
use arcfw::env::Env;
use ip22hw::mmio::Mmio;
use newport::rex3;
use ds1386 as rtc;

const TRUE: u8 = 1;
const FALSE: u8 = 0;
const STATUS_SUCCESS: i32 = 0;
const STATUS_NOT_SUPPORTED: i32 = 0xc000_00bbu32 as i32;
const STUB_BUGCHECK: u32 = HAL_BUGCHECK;
const WHY_NOT_INITIALISED: u32 = 0x100;
const WHY_CACHE_ERROR: u32 = 0x14;
const DATA_BUS_ERROR: u32 = 0x2e;
const INSTRUCTION_BUS_ERROR: u32 = 0x2f;
const MDL_IO_PAGE_READ: i16 = 0x40;

#[panic_handler]
fn panic(info: &PanicInfo) -> ! {
    let line = info.location().map_or(0, |l| l.line());
    bug_check(STUB_BUGCHECK, 0, line, 0, 0)
}

/// Everything the HAL keeps between calls.
struct State {
    int3: Int3,
    enables: Enables,
    stats: Stats,
    count_hz: u32,
    /// Count ticks between profile interrupts, as `HalSetProfileInterval` last set them.
    profile_ticks: u32,
    reset_display: *mut c_void,
    console: Option<Screen>,
    /// False while a video driver has the display; the next text takes it back.
    hal_owns_display: bool,
    /// Physical address and size of the boot-variable page the ARC stage named, if it did.
    boot_vars: Option<(u32, u32)>,
    board: Board,
}

static mut STATE: Option<State> = None;
/// The font's glyph rows: 4 KiB, which must not be built on the kernel stack.
static mut GLYPHS: font::Rows = [[0; 16]; 256];
/// The console's character cells: 24 KB of zeroes in the image's bss, not on the kernel stack.
static mut CELLS: hal_display::console::Cells = [0; hal_display::console::MAX_CELLS];
static mut PERF: PerfCounter = PerfCounter::new();
static mut CLOCK: clock::Clock = clock::Clock::new();
static mut BOOT_ENV: Env = Env::new();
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
    let Some(cpu) = mips_cpu::r4000::decode(h.prid(), h.config()) else {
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

// `KeSetCacheErrorRoutine` makes the cache-error vector (in ip22hw's assembly) jump to the routine's uncached alias with
// ERL set and no usable stack. The vector saves three registers into a HAL-owned area through its
// uncached alias, moves the stack into the area and calls `hal_cache_error`. Not run: QEMU has no
// caches, so no guest can raise it.
#[repr(C, align(128))]
struct CacheErrArea([u32; 2048]);

#[no_mangle]
static mut HAL_CACHE_ERR_AREA: CacheErrArea = CacheErrArea([0; 2048]);

extern "C" {
    fn hal_cache_error_vector();
}

/// Writes the saved registers to serial channel B, then bug-checks with them.
#[no_mangle]
unsafe extern "C" fn hal_cache_error(area: *const cacheerr::CacheErrState) -> ! {
    let s = *area;
    for &c in cacheerr::describe(&s).bytes() {
        ioc::scc_put(&mut Mmio, c);
    }
    bug_check(HAL_BUGCHECK, WHY_CACHE_ERROR, s.cache_err, s.error_epc, s.status)
}

// The kernel enters `InterruptRoutine[irql]` with the trap frame in s8 and takes an ordinary
// return; each stub moves the frame into a0.
macro_rules! entries {
    ($($entry:ident => $isr:ident),*) => {
        global_asm!(".set push", ".set noreorder", ".text",
            $(concat!(".globl ", stringify!($entry), "\n", stringify!($entry), ":\n move $4, $30\n j ", stringify!($isr), "\n nop"),)*
            ".set pop");
        extern "C" { $(fn $entry();)* }
    };
}
entries!(windy_entry_ip2 => windy_isr_ip2, windy_entry_ip3 => windy_isr_ip3, windy_entry_ip45 => windy_isr_ip45,
    windy_entry_ip6 => windy_isr_ip6, windy_entry_ip7 => windy_isr_ip7);

/// Calls the routine the kernel connected to `vector`, with its own address in a0: the interrupt
/// object's dispatch code finds the object from it.
unsafe fn dispatch(vector: u8) {
    #[cfg(feature = "selftest")]
    {
        LAST_VECTOR = vector;
    }
    if let Some(f) = pcr().InterruptRoutine[vector as usize] {
        core::mem::transmute::<unsafe extern "C" fn(), unsafe extern "C" fn(usize)>(f)(f as usize);
    }
}

#[no_mangle]
unsafe extern "C" fn windy_isr_ip2(_frame: *mut c_void) {
    let s = st();
    if let Some(v) = isr::local0(&mut Mmio, &s.int3, &s.enables, &mut s.stats) {
        dispatch(v);
    }
}

#[no_mangle]
unsafe extern "C" fn windy_isr_ip3(_frame: *mut c_void) {
    let s = st();
    if let Some(v) = isr::local1(&mut Mmio, &s.int3, &s.enables, &mut s.stats) {
        dispatch(v);
    }
}

/// The 8254 timers are parked, so anything here is spurious: acknowledge and count it.
#[no_mangle]
unsafe extern "C" fn windy_isr_ip45(_frame: *mut c_void) {
    let s = st();
    isr::timers(&mut Mmio, &s.int3, &mut s.stats);
    #[cfg(feature = "selftest")]
    {
        at_high(|| puts(crate::selftest::spurious_line(s.stats.spurious_timer).bytes()));
        EVENTS += 1;
    }
}

#[no_mangle]
unsafe extern "C" fn windy_isr_ip6(_frame: *mut c_void) {
    bus_error(DATA_BUS_ERROR);
}

#[no_mangle]
unsafe extern "C" fn windy_isr_ip7(frame: *mut c_void) {
    let due = (*(&raw mut CLOCK)).tick(&mut Mmio);
    (*(&raw mut PERF)).update(due.count);
    if due.profile {
        profile_interrupt(frame);
    }
    if !due.clock {
        return;
    }
    #[cfg(feature = "selftest")]
    puts(crate::selftest::tick_line(ds1386::seconds(&mut Mmio)).bytes());
    KeUpdateSystemTime(frame, TIME_INCREMENT);
}

// In ip22hw's assembly: calls target(a0, a1) with $30 (s8) = frame.
extern "C" {
    fn hal_call_s8(target: usize, a0: usize, a1: usize, frame: usize);
}

/// `KeProfileInterrupt` saves floating-point state through s8, which compiled HAL code reuses, so it runs with s8 set to the trap frame.
unsafe fn profile_interrupt(frame: *mut c_void) {
    hal_call_s8(KeProfileInterrupt as *const () as usize, frame as usize, 0, frame as usize);
}

#[cfg(feature = "selftest")]
unsafe fn puts(bytes: &[u8]) {
    for &c in bytes {
        ioc::scc_put(&mut Mmio, c);
    }
}

/// Interrupts the test handlers have seen, and the vector the dispatcher last called.
#[cfg(feature = "selftest")]
static mut EVENTS: u32 = 0;
#[cfg(feature = "selftest")]
static mut LAST_VECTOR: u8 = 0;

/// Prints the vector and the IRQL the kernel entered at, then masks the source: `ioc raise`
/// leaves the level up, as an uncleared device would.
#[cfg(feature = "selftest")]
unsafe extern "C" fn selftest_isr(_object: usize) {
    let (v, irql) = (LAST_VECTOR, pcr().CurrentIrql);
    at_high(|| puts(crate::selftest::irq_line(v, irql).bytes()));
    let s = st();
    s.int3.disable(&mut Mmio, &mut s.enables, v);
    EVENTS += 1;
}

/// Phase 1: connects the handlers, says it is ready and waits (up to a minute) for `ioc raise`.
#[cfg(feature = "selftest")]
unsafe fn selftest() {
    for v in crate::selftest::VECTORS {
        pcr().InterruptRoutine[v as usize] = Some(core::mem::transmute::<unsafe extern "C" fn(usize), unsafe extern "C" fn()>(selftest_isr));
        HalEnableSystemInterrupt(v as u32, 0, 0);
    }
    at_high(|| puts(b"selftest: ready\r\n"));
    for _ in 0..6000 {
        if core::ptr::read_volatile(&raw const EVENTS) >= crate::selftest::EXPECTED {
            break;
        }
        clock::stall(&mut Mmio, pcr().StallScaleFactor, 10_000);
    }
    at_high(|| puts(b"selftest: done\r\n"));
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
    fn install_error_routines(&mut self) {
        let p = pcr();
        p.DataBusError = Some(unsafe { core::mem::transmute(data_bus_error as *const () as usize) });
        p.InstructionBusError = Some(unsafe { core::mem::transmute(instruction_bus_error as *const () as usize) });
        unsafe { KeSetCacheErrorRoutine(hal_cache_error_vector) };
    }
    fn install_interrupt_entries(&mut self) {
        let p = pcr();
        // The kernel calls slot IRQL for a line; slots 0 to 2 are its own software interrupts,
        // and IP4 and IP5 (the 8254 timers) share IRQL 5.
        let entries: [(usize, *const ()); 5] = [
            (irq::LINE_IRQL[2] as usize, windy_entry_ip2 as *const ()),
            (irq::LINE_IRQL[3] as usize, windy_entry_ip3 as *const ()),
            (irq::LINE_IRQL[4] as usize, windy_entry_ip45 as *const ()),
            (irq::LINE_IRQL[6] as usize, windy_entry_ip6 as *const ()),
            (irq::LINE_IRQL[7] as usize, windy_entry_ip7 as *const ()),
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
    fn geometry(&self, cpu: &mips_cpu::r4000::Cpu) -> Result<Geometry, GeometryError> {
        let p = pcr();
        Geometry::of(cpu, p.AlignedCachePolicy, p.SecondLevelDcacheSize)
            .map(|g| g.with_kernel_sizes(p.FirstLevelDcacheSize, p.FirstLevelDcacheFillSize, p.FirstLevelIcacheSize, p.FirstLevelIcacheFillSize))
    }
}

#[no_mangle]
pub unsafe extern "C" fn HalInitSystem(phase: u32, loader_block: *mut c_void) -> u8 {
    if phase != 0 {
        // The kernel zeroes Count after phase 0, so the clock starts from the Count it left.
        (*(&raw mut CLOCK)).arm(&mut Mmio, st().count_hz);
        (*(&raw mut PERF)).update(Mmio.count());
        #[cfg(feature = "selftest")]
        selftest();
        return TRUE;
    }
    let mut h = Mmio;
    match init::phase0(&mut h, &mut Kern) {
        Err(e) => bug_check(e.code, e.a, e.b, 0, 0),
        Ok(ph) => {
            *(&raw mut STATE) = Some(State {
                int3: ph.int3,
                enables: Enables::default(),
                stats: Stats::new(),
                count_hz: ph.count_hz,
                profile_ticks: clock::profile_ticks(ph.count_hz, clock::PROFILE_DEFAULT),
                reset_display: core::ptr::null_mut(),
                console: open_console(loader_block as u32, ph.board, ph.count_hz),
                hal_owns_display: true,
                boot_vars: boot_vars_page(loader_block as u32),
                board: ph.board,
            });
            // Serial only: the screen belongs to NT's own boot text.
            let line = banner::format(&ph.banner);
            for &c in line.bytes() {
                ioc::scc_put(&mut h, c);
            }
            // Stock `Serial` skips the port this names; channel B is the one the HAL's own output uses.
            *(&raw mut KdComPortInUse) = nodes::DEBUG_PORT;
        }
    }
    TRUE
}

/// The boot-variable page the ARC stage put in the system node's platform words.
unsafe fn boot_vars_page(block: u32) -> Option<(u32, u32)> {
    let mem = |a: u32| *(a as *const u8);
    let mut data = [0u8; 64];
    let n = loader::system_data(&mem, block, &mut data)?;
    bootvars::page_of(&data[..n])
}

type NewportHead = newport::display::Display<ip22hw::window::Rex3Window<Mmio>>;
type ExpressHead = gr2::text::TextHead<'static, express::ExpressBus<Mmio>>;
type ImpactHead = mgras::gio::GioHead<impact::ImpactBus<Mmio>>;

/// The text console on whichever display board the loader's tree describes.
enum Screen {
    Newport(Console<'static, NewportHead>),
    Express(Console<'static, ExpressHead>),
    Impact(Console<'static, ImpactHead>),
}

impl Screen {
    fn write(&mut self, s: &[u8]) {
        match self {
            Screen::Newport(c) => c.write(s),
            Screen::Express(c) => c.write(s),
            Screen::Impact(c) => c.write(s),
        }
    }

    fn size(&self) -> (u32, u32) {
        match self {
            Screen::Newport(c) => c.size(),
            Screen::Express(c) => c.size(),
            Screen::Impact(c) => c.size(),
        }
    }

    fn cursor(&self) -> (u32, u32) {
        match self {
            Screen::Newport(c) => c.cursor(),
            Screen::Express(c) => c.cursor(),
            Screen::Impact(c) => c.cursor(),
        }
    }

    fn set_cursor(&mut self, col: u32, row: u32) {
        match self {
            Screen::Newport(c) => c.set_cursor(col, row),
            Screen::Express(c) => c.set_cursor(col, row),
            Screen::Impact(c) => c.set_cursor(col, row),
        }
    }

    fn reclaim(&mut self) -> Result<(), hal_display::Fault> {
        match self {
            Screen::Newport(c) => c.reclaim(),
            Screen::Express(c) => c.reclaim(),
            // the driver may have stopped inside a command, so the board starts again first
            Screen::Impact(c) => {
                c.head().driver_ran();
                c.reclaim()
            }
        }
    }
}

/// Text on Newport, Express or IMPACT, whichever display controller node the loader's tree has, with the loader's font.
unsafe fn open_console(block: u32, board: Board, count_hz: u32) -> Option<Screen> {
    let mem = |a: u32| *(a as *const u8);
    let mut cfg = [0u8; 128];
    let font_at = loader::font_address(&mem, block);
    if font_at == 0 {
        return None;
    }
    // the resource's own size field, capped
    let size = ((font_at + 2) as *const u32).read_unaligned().min(0x4000) as usize;
    let bytes = core::slice::from_raw_parts(font_at as *const u8, size);
    if let Some(n) = loader::display_node_named(&mem, block, nodes::NEWPORT_DISPLAY.as_bytes(), &mut cfg) {
        let d = newport::config::parse_list(&cfg[..n]).filter(|d| d.rex3_base == rex3::INDY_BASE)?;
        let font = font::Font::parse(bytes, &mut *(&raw mut GLYPHS))?;
        let head = newport::display::Display::new(ip22hw::window::Rex3Window(Mmio), d.width, d.height);
        return Console::new(head, font, &mut *(&raw mut CELLS)).ok().map(Screen::Newport);
    }
    if let Some(n) = loader::display_node_named(&mem, block, mgras::display::IDENTIFIER.as_bytes(), &mut *(&raw mut IMPACT_NODE)) {
        let font = font::Font::parse(bytes, &mut *(&raw mut GLYPHS))?;
        let node: &'static [u8; 1024] = &*(&raw const IMPACT_NODE);
        return open_impact(&node[..n], font, board, count_hz).map(Screen::Impact);
    }
    let n = loader::display_node_named(&mem, block, gr2::display::IDENTIFIER.as_bytes(), &mut cfg)?;
    let Some((screen, files)) = gr2::display::Config::parse_files_list(&cfg[..n]) else {
        express::say(&mut Mmio, format_args!("Express display node has no block with the files"));
        return None;
    };
    let Some(font) = font::Font::parse(bytes, &mut *(&raw mut GLYPHS)) else {
        express::say(&mut Mmio, format_args!("Express console font did not parse"));
        return None;
    };
    open_express(screen, files, font, board, count_hz).map(Screen::Express)
}

/// The IMPACT display node's data, which holds the board's timing tables.
static mut IMPACT_NODE: [u8; 1024] = [0; 1024];

/// The IMPACT text head: the board started from the timing tables the stage put in the node. Any refusal leaves the screen dark
/// and serial channel B as the only output.
unsafe fn open_impact(node: &'static [u8], font: font::Font<'static>, board: Board, count_hz: u32) -> Option<Console<'static, ImpactHead>> {
    let screen = mgras::display::Config::parse_list(node).filter(|c| board == Board::Indigo2 && u64::from(c.base) == express::GRAPHICS_SLOT);
    let timing = mgras::display::Config::timing_in_list(node).and_then(mgras::gio::Timing::new);
    let (Some(screen), Some(timing)) = (screen, timing) else {
        express::say(&mut Mmio, format_args!("IMPACT board refused: the display node has no usable board and timing tables"));
        return None;
    };
    let bus = impact::ImpactBus::new(Mmio, count_hz);
    (*(&raw mut PROBE)).begin();
    let head = mgras::gio::GioHead::new(bus, u64::from(screen.base), timing, screen.width, screen.height);
    if (*(&raw mut PROBE)).end() {
        express::say(&mut Mmio, format_args!("IMPACT board refused: bus error"));
        return None;
    }
    let head = head.map_err(|e| express::say(&mut Mmio, format_args!("IMPACT board refused: {e:x?}"))).ok()?;
    express::say(&mut Mmio, format_args!("IMPACT byte-lane rule: {:?}", head.lane()));
    let console = Console::new(head, font, &mut *(&raw mut CELLS)).ok();
    if console.is_none() {
        express::say(&mut Mmio, format_args!("IMPACT text start failed: FIFO stopped"));
    }
    console
}

/// The staged file at `f` through KSEG1, or none when the stage staged nothing or described memory that is not RAM.
unsafe fn staged_bytes(f: gr2::display::File) -> &'static [u8] {
    match f.addr.checked_add(f.len) {
        Some(end) if f.addr != 0 && f.len != 0 && end < 0x1000_0000 => core::slice::from_raw_parts((0xa000_0000 | f.addr) as *const u8, f.len as usize),
        _ => &[],
    }
}

/// What a prepared Express board keeps for its head's life: the checked images and the VC1 blocks point into the stage's memory.
static mut EXPRESS: Option<gr2::handover::Prepared<'static>> = None;

/// The Express text head: the board reset, probed and its files checked, then started by the console's first reclaim. Any
/// refusal (no files, a board that does not answer or a bus error, a monitor or timing the files do not cover) leaves the screen
/// dark and serial channel B as the only output.
unsafe fn open_express(screen: gr2::display::Config, files: gr2::display::Files, font: font::Font<'static>, board: Board, count_hz: u32) -> Option<Console<'static, ExpressHead>> {
    let Some(mut bus) = express::ExpressBus::new(Mmio, board, u64::from(screen.base), count_hz) else {
        express::say(&mut Mmio, format_args!("Express board at {:#x} has no reset line on this machine", screen.base));
        return None;
    };
    let staged = gr2::handover::Staged {
        console_hq2: staged_bytes(files.console_hq2),
        console_ge7: staged_bytes(files.console_ge7),
        timing_60hz: staged_bytes(files.timing_60hz),
        timing_72hz: staged_bytes(files.timing_72hz),
    };
    (*(&raw mut PROBE)).begin();
    let prepared = gr2::handover::Prepared::new(&mut bus, u64::from(screen.base), screen.width, screen.height, staged);
    if (*(&raw mut PROBE)).end() {
        express::say(&mut Mmio, format_args!("bus error while probing the Express board"));
        return None;
    }
    *(&raw mut EXPRESS) = Some(prepared.ok()?);
    let p = (*(&raw const EXPRESS)).as_ref()?;
    let head = gr2::text::TextHead::new(bus, p.win, p.board, p.data());
    let console = Console::new(head, font, &mut *(&raw mut CELLS)).ok();
    if console.is_none() {
        express::say(&mut Mmio, format_args!("Express console not started"));
    }
    console
}

#[no_mangle]
pub unsafe extern "C" fn HalInitializeProcessor(_number: u32) {}

#[no_mangle]
pub unsafe extern "C" fn HalAllProcessorsStarted() -> u8 {
    TRUE
}

/// No ISA bus, so no AT disk ports: the `atdisk.sys` that `setupldr` always loads would probe addresses nothing answers.
/// Claimed addresses make it skip its default probe.
#[no_mangle]
pub unsafe extern "C" fn HalReportResourceUsage() {
    let info = IoGetConfigurationInformation();
    (*info).AtDiskPrimaryAddressClaimed = TRUE;
    (*info).AtDiskSecondaryAddressClaimed = TRUE;
    report_hal_ranges(banner::name(st().board), &mut nodes::serial_report());
}

/// `report_hal_name` with a resource list: the HAL's name and the ranges it owns. Physical addresses need no translation, so one
/// list serves as raw and translated.
unsafe fn report_hal_ranges(name: &str, list: &mut [u32]) {
    let mut units = [0u16; 64];
    let n = hal_common::utf16_name(name, &mut units);
    let mut hal = UnicodeString { length: (2 * n) as u16, maximum_length: (2 * units.len()) as u16, buffer: units.as_mut_ptr() };
    let list_ptr = list.as_mut_ptr() as *mut c_void;
    IoReportHalResourceUsage(&mut hal, list_ptr, list_ptr, 4 * list.len() as u32);
}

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

/// The page frame numbers an MDL describes, which follow its header.
unsafe fn mdl_pages<'a>(mdl: *mut _MDL) -> &'a [u32] {
    let m = &*mdl;
    let n = ((m.ByteOffset + m.ByteCount + 4095) / 4096) as usize;
    core::slice::from_raw_parts((mdl as *const u32).add(core::mem::size_of::<_MDL>() / 4), n)
}

#[no_mangle]
pub unsafe extern "C" fn HalFlushIoBuffers(mdl: *mut _MDL, read: u8, dma: u8) {
    let m = &*mdl;
    let buf = IoBuf {
        start_va: m.StartVa as u32,
        byte_offset: m.ByteOffset,
        byte_count: m.ByteCount,
        pages: mdl_pages(mdl),
        code: m.MdlFlags & MDL_IO_PAGE_READ != 0,
    };
    cache::flush_io_buffers(&mut Mmio, &geometry(), &buf, read != 0, dma != 0);
}

// ---- DMA and bus ----

#[no_mangle]
pub unsafe extern "C" fn HalGetDmaAlignmentRequirement() -> u32 {
    geometry().d_line
}

/// A bus master takes the buffer as one run of bus addresses, which MmAllocateNonCachedMemory does
/// not promise: contiguous KSEG0 memory, written back, handed out through its uncached KSEG1 alias.
#[no_mangle]
pub unsafe extern "C" fn HalAllocateCommonBuffer(_adapter: *mut c_void, len: u32, logical: *mut LargeInt, _cached: u8) -> *mut c_void {
    let k0 = MmAllocateContiguousMemory(len, bus::KSEG_REACH) as u32;
    if k0 == 0 {
        return core::ptr::null_mut();
    }
    cache::sweep_dcache_range(&mut Mmio, &geometry(), k0, len);
    *logical = LargeInt::from_u64(bus::kseg_phys(k0));
    bus::kseg1_alias(k0) as *mut c_void
}

#[no_mangle]
pub unsafe extern "C" fn HalFreeCommonBuffer(_adapter: *mut c_void, _len: u32, _logical: u64, va: *mut c_void, _cached: u8) {
    MmFreeContiguousMemory(bus::kseg0_of(va as u32) as *mut c_void);
}

/// Only scatter/gather bus masters exist (the HPC3); an adapter only remembers the map registers it reported.
static mut ADAPTERS: dma::Adapters = dma::Adapters::new();
/// What a `MapRegisterBase` points at: nothing is mapped, but drivers test it for non-NULL.
static mut MAP_REGISTER_BASE: u32 = 0;
/// Set when the crash dump path starts (its first call is for its registers): only a dump may map outside its MDL.
static mut CRASH_DUMP: bool = false;

#[no_mangle]
pub unsafe extern "C" fn HalGetAdapter(desc: *mut _DEVICE_DESCRIPTION, map_registers: *mut u32) -> *mut c_void {
    let d = &*desc;
    if d.Master == 0 {
        return core::ptr::null_mut();
    }
    let n = hal_common::dma::map_registers(d.MaximumLength);
    match (*(&raw mut ADAPTERS)).get(n) {
        Some(a) => {
            *map_registers = n;
            (a as *mut dma::Adapter).cast()
        }
        None => core::ptr::null_mut(),
    }
}

/// There are no map registers to wait for: the driver's routine runs at once.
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

/// The caches are not coherent with the HPC3: a read leaves stale lines to throw away.
#[no_mangle]
pub unsafe extern "C" fn IoFlushAdapterBuffers(_adapter: *mut c_void, mdl: *mut _MDL, _base: *mut c_void, _va: *mut c_void, _len: u32, write: u8) -> u8 {
    if write == 0 {
        HalFlushIoBuffers(mdl, TRUE, TRUE);
    }
    TRUE
}

/// The physical run at `va` is the bus address (design 4.5); the cache is made ready for the
/// transfer first, written back for a device read of memory and invalidated for a write to it.
#[no_mangle]
pub unsafe extern "C" fn IoMapTransfer(_adapter: *mut c_void, mdl: *mut _MDL, _base: *mut c_void, va: *mut c_void, length: *mut u32, write: u8) -> _LARGE_INTEGER {
    let m = &*mdl;
    let view = hal_common::dma::Mdl { start_va: m.StartVa as u32, byte_offset: m.ByteOffset, byte_count: m.ByteCount, pages: mdl_pages(mdl) };
    let mut out: _LARGE_INTEGER = core::mem::zeroed();
    let Some((run, logical)) = dma::map(&view, va as u32, *length, CRASH_DUMP).and_then(|r| bus::dma_logical(r.phys, r.len).map(|l| (r, l))) else {
        bug_check(init::HAL_BUGCHECK, init::WHY_DMA_RANGE, va as u32, *length, 0)
    };
    *length = run.len;
    out.QuadPart = logical as i64;
    match run.how {
        dma::How::Mdl => HalFlushIoBuffers(mdl, (write == 0) as u8, TRUE),
        // the MDL does not describe these pages, so flush the run itself
        dma::How::Kseg0 => cache::sweep_dcache_range(&mut Mmio, &geometry(), va as u32, run.len),
        dma::How::Kseg1 => {}
    }
    out
}

#[no_mangle]
pub unsafe extern "C" fn HalFlushCommonBuffer() -> u8 {
    TRUE
}

#[no_mangle]
pub unsafe extern "C" fn HalAllocateCrashDumpRegisters(adapter: *mut c_void, registers: *mut u32) -> *mut c_void {
    CRASH_DUMP = true;
    let n = dma::dump_registers((*(&raw const ADAPTERS)).lookup(adapter.cast()), *registers);
    *registers = n;
    if n == 0 {
        return core::ptr::null_mut();
    }
    (&raw mut MAP_REGISTER_BASE).cast()
}

/// Bytes left in a system DMA controller's transfer; only bus masters exist here, so there is no such controller.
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

/// The Indigo2's EISA interface unit: 0 not probed yet, 1 answered, 2 absent.
static mut EISA_UNIT: u8 = 0;

/// The slot record of EISA slot `slot` on the Indigo2, read once the interface unit has answered a no-fault probe.
unsafe fn eisa_slot_record(bus: u32, slot: u32) -> Option<[u8; bus::EISA_SLOT_LEN]> {
    if board_now() != Board::Indigo2 || bus != 0 {
        return None;
    }
    at_high(|| {
        let unit = &mut *(&raw mut EISA_UNIT);
        if *unit == 0 {
            (*(&raw mut PROBE)).begin();
            Mmio.read32(ioc2::eisa::EIU_PROBE);
            *unit = if (*(&raw mut PROBE)).end() { 2 } else { 1 };
        }
        if *unit != 1 {
            return None;
        }
        bus::eisa_slot_information(ioc2::eisa::slot_id(&mut Mmio, slot)?)
    })
}

/// The slot's ID as an EISA slot record on the Indigo2 and nothing for any other type ([`bus::bus_data`]).
unsafe fn get_bus_data(ty: u32, bus: u32, slot: u32, buf: *mut c_void, off: u32, len: u32) -> u32 {
    if ty == bus::EISA_CONFIGURATION && !buf.is_null() {
        if let Some(rec) = eisa_slot_record(bus, slot) {
            return bus::copy_out(&rec, off, len, core::slice::from_raw_parts_mut(buf.cast::<u8>(), len as usize));
        }
    }
    bus::bus_data(ty, bus, slot, len)
}

#[no_mangle]
pub unsafe extern "C" fn HalGetBusData(ty: u32, bus: u32, slot: u32, buf: *mut c_void, len: u32) -> u32 {
    get_bus_data(ty, bus, slot, buf, 0, len)
}

#[no_mangle]
pub unsafe extern "C" fn HalGetBusDataByOffset(ty: u32, bus: u32, slot: u32, buf: *mut c_void, off: u32, len: u32) -> u32 {
    get_bus_data(ty, bus, slot, buf, off, len)
}

#[no_mangle]
pub unsafe extern "C" fn HalSetBusData(ty: u32, bus: u32, slot: u32, _buf: *mut c_void, len: u32) -> u32 {
    bus::bus_data(ty, bus, slot, len)
}

#[no_mangle]
pub unsafe extern "C" fn HalSetBusDataByOffset(ty: u32, bus: u32, slot: u32, _buf: *mut c_void, _off: u32, len: u32) -> u32 {
    bus::bus_data(ty, bus, slot, len)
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
/// The interval applies from the next HalStartProfileInterrupt; a profile already running keeps its own.
pub unsafe extern "C" fn HalSetProfileInterval(interval: u32) -> u32 {
    let s = st();
    s.profile_ticks = clock::profile_ticks(s.count_hz, interval);
    clock::profile_interval(s.count_hz, s.profile_ticks)
}

/// `ProfileTime` (KPROFILE_SOURCE 0) is the only source driven: the others are CPU event counters.
const PROFILE_TIME: u32 = 0;

#[no_mangle]
pub unsafe extern "C" fn HalStartProfileInterrupt(source: u32) {
    let ticks = st().profile_ticks;
    if source == PROFILE_TIME && ticks != 0 {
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

/// One processor: nobody to interrupt.
#[no_mangle]
pub unsafe extern "C" fn HalRequestIpi(_mask: u32) {}

#[no_mangle]
pub unsafe extern "C" fn HalStartNextProcessor(_loader_block: *mut c_void, _state: *mut c_void) -> u8 {
    FALSE
}

#[no_mangle]
pub unsafe extern "C" fn KeQueryPerformanceCounter(frequency: *mut _LARGE_INTEGER) -> _LARGE_INTEGER {
    // the clock interrupt updates PERF too, so a read must not be interrupted halfway
    let total = at_high(|| (*(&raw mut PERF)).update(Mmio.count()));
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

// ---- boot variables ----

/// The board from the system ID, since the kernel may ask before phase 0 has made the state.
fn board_now() -> Board {
    Board::from_sysid(ioc::sysid(&mut Mmio))
}

/// The NT block's page, through KSEG1 as the stage uses it.
unsafe fn boot_vars() -> Option<&'static mut [u8]> {
    let (phys, size) = (*(&raw mut STATE)).as_ref()?.boot_vars?;
    Some(core::slice::from_raw_parts_mut((0xa000_0000 | phys) as *mut u8, size as usize))
}

#[no_mangle]
pub unsafe extern "C" fn HalGetEnvironmentVariable(name: *const u8, length: u16, buffer: *mut u8) -> u32 {
    let out = core::slice::from_raw_parts_mut(buffer, length as usize);
    let name = cstr(name);
    if ostype::is_name(name) {
        return at_high(|| ostype::read(&mut Mmio, board_now(), out));
    }
    if ostype::is_autoload(name) {
        return at_high(|| ostype::read_autoload(&mut Mmio, board_now(), out));
    }
    let Some(page) = boot_vars() else { return bootvars::ENOENT };
    at_high(|| bootvars::get(page, &mut *(&raw mut BOOT_ENV), name, out))
}

#[no_mangle]
pub unsafe extern "C" fn HalSetEnvironmentVariable(name: *const u8, value: *const u8) -> u32 {
    let (name, value) = (cstr(name), cstr(value));
    if ostype::is_name(name) {
        return at_high(|| ostype::write(&mut Mmio, board_now(), value));
    }
    if ostype::is_autoload(name) {
        return at_high(|| ostype::write_autoload(&mut Mmio, board_now(), value));
    }
    let Some(page) = boot_vars() else { return bootvars::EIO };
    at_high(|| bootvars::set(page, &mut *(&raw mut BOOT_ENV), name, value))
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

/// Calls an ARC vector entry of the little-endian firmware layer.
fn enter_firmware(entry: u32) {
    unsafe { core::mem::transmute::<usize, unsafe extern "C" fn()>(entry as usize)() }
}

#[no_mangle]
pub unsafe extern "C" fn HalReturnToFirmware(routine: u32) -> ! {
    let mut h = Mmio;
    let g = geometry();
    match routine {
        RESTART | REBOOT => reset::restart(&mut h, &g, routine, enter_firmware),
        INTERACTIVE => reset::return_to_prom(&mut h, &g),
        HALT => {
            if !reset::halt_through_arcs(&mut h, &g, enter_firmware) {
                reset::halt(&mut h);
            }
        }
        POWER_OFF => {
            let scale = pcr().StallScaleFactor;
            reset::power_off(&mut h, scale);
            loop {
                reset::power_off_pass(&mut h, scale);
            }
        }
        _ => reset::halt(&mut h),
    }
    loop {}
}

/// Serialises the screen and serial channel B; a holder that never leaves (a bug check from an interrupt) is taken over.
static DISPLAY_LOCK: hal_display::lock::Lock = hal_display::lock::Lock::new();

/// Text goes to Newport when the loader described one, and always to serial channel B.
#[no_mangle]
pub unsafe extern "C" fn HalDisplayString(s: *const u8) {
    let _lock = DISPLAY_LOCK.enter(hal_display::lock::SPINS);
    let mut h = Mmio;
    if let Some(state) = (*(&raw mut STATE)).as_mut() {
        if let Some(c) = state.console.as_mut() {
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
                let _ = c.reclaim();
            }
            c.write(cstr(s));
        }
    }
    for &c in cstr(s) {
        if c == b'\n' {
            ioc::scc_put(&mut h, b'\r');
        }
        ioc::scc_put(&mut h, c);
    }
}

#[no_mangle]
pub unsafe extern "C" fn HalQueryDisplayParameters(w: *mut u32, h: *mut u32, col: *mut u32, row: *mut u32) {
    let _lock = DISPLAY_LOCK.enter(hal_display::lock::SPINS);
    let (cols, rows, c, r) = match st().console.as_ref() {
        Some(c) => (c.size().0, c.size().1, c.cursor().0, c.cursor().1),
        None => (80, 25, 0, 0),
    };
    (*w, *h, *col, *row) = (cols, rows, c, r);
}

#[no_mangle]
pub unsafe extern "C" fn HalSetDisplayParameters(column: u32, row: u32) {
    let _lock = DISPLAY_LOCK.enter(hal_display::lock::SPINS);
    if let Some(c) = st().console.as_mut() {
        c.set_cursor(column, row);
    }
}

#[no_mangle]
pub unsafe extern "C" fn HalAcquireDisplayOwnership(reset: *mut c_void) {
    st().reset_display = reset;
    st().hal_owns_display = false;
    #[cfg(feature = "stop-test")]
    bug_check(HAL_BUGCHECK, 0x101, 0, 0, 0);
}

/// The Indigo2's EISA-space timer: 0 not probed yet, 1 answered, 2 absent.
static mut BEEPER: u8 = 0;

/// Only the Indigo2 has a bell (a counter in EISA I/O space, used only if its probe answers); the Indy's is unknown.
#[no_mangle]
pub unsafe extern "C" fn HalMakeBeep(frequency: u32) -> u8 {
    if board_now() != Board::Indigo2 {
        return FALSE;
    }
    at_high(|| {
        let state = &mut *(&raw mut BEEPER);
        if *state == 0 {
            (*(&raw mut PROBE)).begin();
            Mmio.read8(ioc2::beeper::PROBE_ADDR);
            let faulted = (*(&raw mut PROBE)).end();
            *state = if faulted { 2 } else { 1 };
            if !faulted {
                ioc2::beeper::init(&mut Mmio);
            }
        }
        (*state == 1 && ioc2::beeper::tone(&mut Mmio, frequency)) as u8
    })
}

#[no_mangle]
pub unsafe extern "C" fn HalCallBios() -> u8 {
    FALSE
}

/// The physical address of the serial port the debugger uses, as the tree's Port descriptor gives it (zero: none).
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
