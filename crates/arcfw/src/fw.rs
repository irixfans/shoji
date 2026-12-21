//! The firmware side of the stage: the ARC vector's `extern "C"` entry points over one global
//! [`Stage`], the system parameter block, and entry into a loaded program. Single-threaded: the
//! stage runs on the boot processor only.
use core::cell::UnsafeCell;
use core::fmt::{self, Write};

use crate::devsvc::{DevPlatform, DevServices};
use crate::restart::Blocks;
use crate::stage::{Exit, Out, Platform, Stage};
use crate::env::Store;
use crate::status::*;
use crate::tree;

pub struct Global<T>(UnsafeCell<T>);
unsafe impl<T> Sync for Global<T> {}
impl<T> Global<T> {
    pub const fn new(v: T) -> Self {
        Self(UnsafeCell::new(v))
    }
    /// The single-threaded firmware's access to its own state.
    #[allow(clippy::mut_from_ref)]
    pub fn m(&'static self) -> &'static mut T {
        unsafe { &mut *self.0.get() }
    }
}

pub static STAGE: Global<Stage> = Global::new(Stage::new(crate::stage::Layout::EMPTY));
/// Restart blocks live in a page the memory list reports firmware-permanent; the front-end's
/// linker script places this section there.
#[unsafe(link_section = ".bss.perm")]
pub static RESTART: Global<Blocks> = Global::new(Blocks::new());

struct Hooks {
    plat: DevPlatform,
    store: *mut dyn Store,
}
static HOOKS: Global<Option<Hooks>> = Global::new(None);

pub fn stage() -> &'static mut Stage {
    STAGE.m()
}
/// The machine below the stage, as the device-services table the front-end gave `set_hooks`.
pub fn plat() -> &'static mut dyn Platform {
    &mut HOOKS.m().as_mut().expect("platform installed").plat
}
fn store() -> &'static mut dyn Store {
    unsafe { &mut *HOOKS.m().as_ref().expect("platform installed").store }
}

pub fn print(a: fmt::Arguments) {
    let _ = Out(plat()).write_fmt(a);
}

#[macro_export]
macro_rules! p {
    ($($a:tt)*) => { $crate::fw::print(format_args!($($a)*)) };
}

#[cfg(feature = "trace")]
fn trace(name: &str, a: fmt::Arguments) {
    print(format_args!("[arc] {name}({a}\n"));
}
#[cfg(not(feature = "trace"))]
fn trace(_: &str, _: fmt::Arguments) {}

fn cstr(a: u32) -> &'static [u8] {
    let mut n = 0;
    unsafe {
        while *((a + n) as *const u8) != 0 {
            n += 1;
        }
        core::slice::from_raw_parts(a as *const u8, n as usize)
    }
}
fn show(a: u32) -> &'static str {
    core::str::from_utf8(cstr(a)).unwrap_or("?")
}
unsafe fn wr32(a: u32, v: u32) {
    unsafe { core::ptr::write_volatile(a as *mut u32, v) }
}
unsafe fn rd32(a: u32) -> u32 {
    unsafe { core::ptr::read_volatile(a as *const u32) }
}

pub const SPB: u32 = 0xa000_1000;
pub const FW_VECTOR: u32 = 0xa000_1800;
pub const PRIVATE_VECTOR: u32 = 0xa000_1c00;
/// Entries up to FlushAllCaches; the vector length `0x8c` keeps SGI's, and `setupldr` then skips
/// `GetDisplayStatus` and uses 80 by 25.
const FW_VECTOR_ENTRIES: u32 = 35;
const PRIVATE_ENTRIES: u32 = 13;
const CPU_MHZ_ENTRY: u32 = 12;

// ---- the PROM's exception vectors

static PROM_VECTORS: Global<crate::vectors::Borrowed> = Global::new(crate::vectors::Borrowed::new());

/// Puts `stub` in the RAM vectors for the front-end's guarded probes, keeping the PROM's words under it.
pub fn borrow_vectors(stub: [u32; crate::vectors::STUB_WORDS]) {
    PROM_VECTORS.m().borrow(stub, |at| unsafe { rd32(0xa000_0000 + at) }, |at, w| unsafe { wr32(0xa000_0000 + at, w) });
}

/// Gives the PROM its vectors back: its RAM words, and Status.BEV on because it runs from its flash vectors. True if both took.
pub fn return_vectors() -> bool {
    let words = PROM_VECTORS.m().give_back(|at| unsafe { rd32(0xa000_0000 + at) }, |at, w| unsafe { wr32(0xa000_0000 + at, w) });
    let status: u32;
    unsafe {
        core::arch::asm!(
            ".set push", ".set noreorder", ".set noat",
            "mfc0 {s}, $12", "lui {b}, 0x40", "or {s}, {s}, {b}", "mtc0 {s}, $12", "nop", "nop", "nop", "nop", "mfc0 {s}, $12",
            ".set pop",
            s = out(reg) status, b = out(reg) _, options(nostack),
        );
    }
    words && status & 0x40_0000 != 0
}

// ---- the vector

extern "C" fn load(path: u32, top: u32, entry: u32, low: u32) -> u32 {
    let r = match stage().load(plat(), cstr(path)) {
        Ok(img) => unsafe {
            wr32(entry, img.entry);
            wr32(low, img.low);
            ESUCCESS
        },
        Err(e) => e,
    };
    trace("Load", format_args!("\"{}\", top {:#x}) = {}", show(path), top, r));
    r
}

extern "C" fn invoke(entry: u32, stack: u32, argc: u32, argv: u32, envp: u32) -> u32 {
    trace("Invoke", format_args!("entry {:#x}, sp {:#x}, argc {})", entry, stack, argc));
    unsafe { arc_invoke(entry, stack, argc, argv, envp) }
}

pub extern "C" fn execute(path: u32, argc: u32, argv: u32, envp: u32) -> u32 {
    trace("Execute", format_args!("\"{}\", argc {})", show(path), argc));
    let img = match stage().load(plat(), cstr(path)) {
        Ok(i) => i,
        Err(e) => return e,
    };
    // stack just below the load address, a0..a2 = argc, argv, envp
    unsafe { arc_invoke(img.entry, img.low - 16, argc, argv, envp) }
}

extern "C" fn halt() -> ! {
    plat().exit(Exit::Halt)
}
extern "C" fn power_down() -> ! {
    plat().exit(Exit::PowerDown)
}
extern "C" fn restart() -> ! {
    plat().exit(Exit::Restart)
}
extern "C" fn reboot() -> ! {
    plat().exit(Exit::Reboot)
}
extern "C" fn enter_interactive_mode() -> ! {
    plat().exit(Exit::Interactive)
}

extern "C" fn get_peer(c: u32) -> u32 {
    stage().tree.peer(c)
}
extern "C" fn get_child(c: u32) -> u32 {
    stage().tree.child(c)
}
extern "C" fn get_parent(c: u32) -> u32 {
    stage().tree.parent(c)
}
extern "C" fn get_configuration_data(buf: u32, c: u32) -> u32 {
    let t = &stage().tree;
    match t.index(c).map(|i| t.config(i)) {
        Some(d) if !d.is_empty() => {
            unsafe { core::ptr::copy_nonoverlapping(d.as_ptr(), buf as *mut u8, d.len()) };
            ESUCCESS
        }
        _ => EINVAL,
    }
}
/// The tree is fixed: AddChild, DeleteComponent and the rest NT never calls refuse.
extern "C" fn add_child(_p: u32, _c: u32, _d: u32) -> u32 {
    0
}
extern "C" fn delete_component(_c: u32) -> u32 {
    EINVAL
}
extern "C" fn get_component(path: u32) -> u32 {
    let t = &stage().tree;
    t.resolve(cstr(path)).0.map_or(0, |i| t.addr(i))
}
extern "C" fn save_configuration() -> u32 {
    ESUCCESS
}
extern "C" fn get_system_id() -> u32 {
    0
}
extern "C" fn get_memory_descriptor(cur: u32) -> u32 {
    stage().mem.next(cur)
}
extern "C" fn get_time() -> u32 {
    let st = stage();
    st.time_fields(plat());
    st.time_addr()
}
extern "C" fn get_relative_time() -> u32 {
    stage().relative_time(plat())
}
extern "C" fn get_directory_entry(_id: u32, _e: u32, _len: u32, _n: u32) -> u32 {
    EINVAL
}

extern "C" fn open(path: u32, mode: u32, id: u32) -> u32 {
    let r = match stage().open(plat(), cstr(path), mode) {
        Ok(i) => {
            unsafe { wr32(id, i) };
            ESUCCESS
        }
        Err(e) => e,
    };
    trace("Open", format_args!("\"{}\", mode {}) = {}", show(path), mode, r));
    r
}
extern "C" fn close(id: u32) -> u32 {
    stage().close(id)
}
extern "C" fn read(id: u32, buf: u32, n: u32, count: u32) -> u32 {
    let b = unsafe { core::slice::from_raw_parts_mut(buf as *mut u8, n as usize) };
    match stage().read(plat(), id, b) {
        Ok(got) => {
            unsafe { wr32(count, got as u32) };
            ESUCCESS
        }
        Err(e) => e,
    }
}
extern "C" fn get_read_status(id: u32) -> u32 {
    stage().read_status(plat(), id)
}
extern "C" fn write(id: u32, buf: u32, n: u32, count: u32) -> u32 {
    let b = unsafe { core::slice::from_raw_parts(buf as *const u8, n as usize) };
    match stage().write(plat(), id, b) {
        Ok(got) => {
            unsafe { wr32(count, got as u32) };
            ESUCCESS
        }
        Err(e) => e,
    }
}
extern "C" fn seek(id: u32, off: u32, mode: u32) -> u32 {
    // LARGE_INTEGER is {LowPart, HighPart}; native little-endian.
    let (lo, hi) = unsafe { (rd32(off), rd32(off + 4)) };
    stage().seek(id, (i64::from(hi as i32) << 32) | i64::from(lo), mode)
}
extern "C" fn mount(_p: u32, _op: u32) -> u32 {
    EINVAL
}
extern "C" fn get_environment_variable(name: u32) -> u32 {
    stage().env.ptr(cstr(name)).unwrap_or(0)
}
extern "C" fn set_environment_variable(name: u32, value: u32) -> u32 {
    trace("SetEnvironmentVariable", format_args!("\"{}\", \"{}\")", show(name), show(value)));
    if stage().env_set(store(), cstr(name), cstr(value)) { ESUCCESS } else { ENOMEM }
}
extern "C" fn get_file_information(id: u32, out: u32) -> u32 {
    match stage().info(id) {
        Ok(i) => {
            let w = |o: u32, v: u64| unsafe {
                wr32(out + o, v as u32);
                wr32(out + o + 4, (v >> 32) as u32);
            };
            w(0, i.start);
            w(8, i.end);
            w(16, i.cur);
            unsafe {
                wr32(out + 24, i.typ);
                wr32(out + 28, 0); // FileNameLength
                wr32(out + 32, 0); // Attributes, Filename
            }
            ESUCCESS
        }
        Err(e) => e,
    }
}
extern "C" fn set_file_information(_id: u32, _f: u32, _m: u32) -> u32 {
    EROFS
}
extern "C" fn flush_all_caches() {
    plat().flush_caches();
}
/// Private-vector slots: nothing in NT reads them, except the CPU clock (entry 12).
extern "C" fn private_stub() -> u32 {
    0
}

/// The Count rate the machine front-end reports, 0 until `set_count_hz`.
static COUNT_HZ: Global<u32> = Global::new(0);

/// Sets the Count rate private vector 12 reports. An O2 front-end calls it before `install`; the HAL reads the rate there.
pub fn set_count_hz(hz: u32) {
    *COUNT_HZ.m() = hz;
}

/// Private vector entry 12: the CPU clock in MHz, as the stock PROM's returns it.
extern "C" fn cpu_mhz() -> u32 {
    crate::o2cpu::cpu_mhz(*COUNT_HZ.m())
}

fn fp(f: *const ()) -> u32 {
    f as usize as u32
}

fn install_vector() {
    let t: [u32; FW_VECTOR_ENTRIES as usize] = [
        fp(load as *const ()), fp(invoke as *const ()), fp(execute as *const ()),
        fp(halt as *const ()), fp(power_down as *const ()), fp(restart as *const ()),
        fp(reboot as *const ()), fp(enter_interactive_mode as *const ()), 0,
        fp(get_peer as *const ()), fp(get_child as *const ()), fp(get_parent as *const ()),
        fp(get_configuration_data as *const ()), fp(add_child as *const ()),
        fp(delete_component as *const ()), fp(get_component as *const ()),
        fp(save_configuration as *const ()), fp(get_system_id as *const ()),
        fp(get_memory_descriptor as *const ()), 0,
        fp(get_time as *const ()), fp(get_relative_time as *const ()),
        fp(get_directory_entry as *const ()), fp(open as *const ()), fp(close as *const ()),
        fp(read as *const ()), fp(get_read_status as *const ()), fp(write as *const ()),
        fp(seek as *const ()), fp(mount as *const ()),
        fp(get_environment_variable as *const ()), fp(set_environment_variable as *const ()),
        fp(get_file_information as *const ()), fp(set_file_information as *const ()),
        fp(flush_all_caches as *const ()),
    ];
    for (i, f) in t.iter().enumerate() {
        unsafe { wr32(FW_VECTOR + 4 * i as u32, *f) };
    }
    for i in 0..PRIVATE_ENTRIES {
        unsafe { wr32(PRIVATE_VECTOR + 4 * i, fp(private_stub as *const ())) };
    }
    unsafe { wr32(PRIVATE_VECTOR + 4 * CPU_MHZ_ENTRY, fp(cpu_mhz as *const ())) };
}

/// Withdraw an SPB left by the stock PROM or an earlier run, so a parked processor does not follow it until `install` publishes ours.
pub fn withdraw_spb() {
    unsafe { wr32(SPB, 0) };
}

/// The restart-block address of the first CPU, for the SPB.
fn install_spb(ge_vector: u32, utlb_vector: u32) {
    let first = RESTART.m().addr(0);
    unsafe {
        wr32(SPB + 0x04, 0x48);
        core::ptr::write_volatile((SPB + 0x08) as *mut u16, 1); // Version
        core::ptr::write_volatile((SPB + 0x0a) as *mut u16, 10); // Revision: SGI's, which setupldr accepts
        wr32(SPB + 0x0c, first);
        wr32(SPB + 0x10, 0);
        wr32(SPB + 0x14, ge_vector);
        wr32(SPB + 0x18, utlb_vector);
        wr32(SPB + 0x1c, FW_VECTOR_ENTRIES * 4);
        wr32(SPB + 0x20, FW_VECTOR);
        wr32(SPB + 0x24, PRIVATE_ENTRIES * 4);
        wr32(SPB + 0x28, PRIVATE_VECTOR);
        wr32(SPB + 0x2c, 0); // AdapterCount
        // last: a parked processor follows the SPB once it sees the signature
        wr32(SPB, 0x5343_5241); // "ARCS" in little-endian memory
    }
}

/// Points the Restart and Reboot entries at code that keeps no state. The stage's own state sits in memory the kernel reclaims, so
/// the HAL can call only entries that need none of it.
pub fn set_exit_entries(restart: extern "C" fn() -> !, reboot: extern "C" fn() -> !) {
    for (at, v) in crate::restart::exit_slots(FW_VECTOR, fp(restart as *const ()), fp(reboot as *const ())) {
        unsafe { wr32(at, v) };
    }
}

/// Make the machine's device services and the store the stage's: before this the stage has no console to print on.
pub fn set_hooks(svc: DevServices, s: &'static mut dyn Store) {
    *HOOKS.m() = Some(Hooks { plat: DevPlatform::new(svc), store: s });
}

/// Link the stage in place and publish the SPB and vector. The tree must be built first (`link`
/// fixes its addresses) and `set_hooks` called.
pub fn install(cpus: usize, ge_vector: u32, utlb_vector: u32) {
    RESTART.m().link(RESTART.m() as *const Blocks as u32);
    for i in 0..cpus {
        RESTART.m().chain(i, i as u32, false);
    }
    let st = stage();
    st.link(st as *const Stage as u32);
    install_vector();
    install_spb(ge_vector, utlb_vector);
}

/// The restart-block address of the first CPU.
pub fn stage_restart() -> u32 {
    RESTART.m().addr(0)
}

/// Dump the memory list and the tree to the console.
pub fn dump() {
    p!("memory descriptors:\n");
    let names = ["ExceptionBlock", "SystemParameterBlock", "FreeMemory", "BadMemory", "LoadedProgram", "FirmwareTemporary", "FirmwarePermanent"];
    for d in stage().mem.list() {
        p!("  type {} {:<20} base {:#010x} size {:#x} ({} KiB)\n", d.typ, names[d.typ as usize], u64::from(d.base) << 12, u64::from(d.pages) << 12, d.pages * 4);
    }
    p!("configuration tree:\n");
    let _ = stage().tree.dump(&mut Out(plat()));
}

/// Start the boot program with the stage's boot variables; returns its exit status.
pub fn boot(path: &[u8]) -> u32 {
    let (argc, argv, envp) = stage().build_args(path);
    RESTART.m().boot_started(0);
    let mut buf = [0u8; 200];
    buf[..path.len()].copy_from_slice(path);
    execute(buf.as_ptr() as u32, argc, argv, envp)
}

/// Starts Setup from the CD as the firmware's "run a program" would. On a disk with no partition it runs ARCINST first, the way Setup's own
/// message tells a user to, and then Setup; false when there is no Setup CD or an installed system to boot instead.
pub fn start_setup(store: &mut dyn crate::env::Store, console_in: &str, console_out: &str) -> bool {
    let mut arcinst = crate::stage::Buf::<160>::new();
    if stage().arcinst_for_blank_disk(plat(), &mut arcinst) {
        p!("no partition on the disk: running ARCINST from the CD\n");
        stage().runtime_defaults(console_in, console_out);
        let r = boot(arcinst.as_bytes());
        p!("[arc] ARCINST returned {}\n", r);
        stage().forget_volumes();
    }
    stage().derive_setup(plat(), store)
}

#[allow(dead_code)]
const _: fn() = || {
    let _ = tree::MAX_NODES;
};

// ARC Invoke: call `entry(argc, argv, envp)` on a new stack, and come back if it returns, with its
// return value. a0 entry, a1 stack, a2 argc, a3 argv, envp is the fifth argument on the caller's stack.
core::arch::global_asm!(
    ".text",
    ".set push",
    ".set noreorder",
    ".set noat",
    ".globl arc_invoke",
    "arc_invoke:",
    "  lw $8, 16($29)",
    "  addiu $29, $29, -48",
    "  sw $31, 44($29)",
    "  sw $30, 40($29)",
    "  sw $16, 36($29)",
    "  sw $17, 32($29)",
    "  sw $18, 28($29)",
    "  sw $19, 24($29)",
    "  sw $20, 20($29)",
    "  sw $21, 16($29)",
    "  sw $22, 12($29)",
    "  sw $23, 8($29)",
    "  move $16, $29",
    "  move $25, $4",
    "  addiu $29, $5, -16",
    "  move $4, $6",
    "  move $5, $7",
    "  move $6, $8",
    "  jalr $25",
    "  move $7, $5",
    "  move $29, $16",
    "  lw $23, 8($29)",
    "  lw $22, 12($29)",
    "  lw $21, 16($29)",
    "  lw $20, 20($29)",
    "  lw $19, 24($29)",
    "  lw $18, 28($29)",
    "  lw $17, 32($29)",
    "  lw $16, 36($29)",
    "  lw $30, 40($29)",
    "  lw $31, 44($29)",
    "  jr $31",
    "  addiu $29, $29, 48",
    ".set pop",
);

unsafe extern "C" {
    fn arc_invoke(entry: u32, stack: u32, argc: u32, argv: u32, envp: u32) -> u32;
}
