//! The IP35 family's way back to IRIX: from the little-endian stage (`OSMODE=irix` at a restart, or the menu entry), which parks the
//! other processors, rewrites flash sector 0 from the stock copy (D-0032) and resets the node into the stock PROM; and from NT, whose
//! HAL stops the processors itself and calls `ip35_irix_entry` for the rewrite alone.
use alloc::vec::Vec;
use core::alloc::{GlobalAlloc, Layout};
use core::arch::{asm, global_asm};
use core::cell::UnsafeCell;
use core::convert::Infallible;
use core::ptr::write_volatile;

use arcfw::fw::{self, Global};
use arcfw::stage::Platform;
use nodeflash::bootblock::{ip35_stub_words, Ip35Stub};
use nodeflash::driver::{Little, Window};
use nodeflash::install;
use nodeflash::log;

use super::{count, ld64, pr, sd64, Ip35, HUB_PHYS, NODE_NAMED, PI1_OFFSET, SWITCH_BYTES, SWITCH_PHYS, VA_HUB};
#[cfg(not(feature = "pic"))]
use super::{VA_HEAD_E, VA_HEAD_F};

const PI_CPU_NUM: u32 = 0x20;
const CPU_PRESENT_A: u32 = 0x40;
const CPU_ENABLE_A: u32 = 0x50;
/// The switch region's first bytes are the service's stack; `nodeflash` allocates whole sectors from the rest.
const STACK: u32 = 0x1_0000;
const SPB: u32 = 0xa000_1000;

// ---- the allocator `nodeflash` needs: bump, never freed, over the arena

struct Arena(UnsafeCell<(usize, usize)>);
unsafe impl Sync for Arena {}

/// In the permanent pages, so the HAL's call into the service finds it intact.
#[global_allocator]
#[unsafe(link_section = ".bss.perm")]
static HEAP: Arena = Arena(UnsafeCell::new((0, 0)));

/// The arena over the switch region, which NT does not touch (uncached, like the flash window).
fn set_arena() {
    let at = 0xa000_0000 + (SWITCH_PHYS + STACK) as usize;
    unsafe { *HEAP.0.get() = (at, at + (SWITCH_BYTES - STACK) as usize) };
}

unsafe impl GlobalAlloc for Arena {
    unsafe fn alloc(&self, l: Layout) -> *mut u8 {
        let (next, end) = unsafe { &mut *self.0.get() };
        let at = next.next_multiple_of(l.align());
        if *next == 0 || at + l.size() > *end {
            return core::ptr::null_mut();
        }
        *next = at + l.size();
        at as *mut u8
    }
    unsafe fn dealloc(&self, _: *mut u8, _: Layout) {}
}

// ---- the flash through a little-endian CPU

/// The boot space through xkphys, `0x9000_0000_1800_0000` plus the offset, as the shim does (KSEG1 bus-errors on QEMU).
/// Each access sets Status.KX around itself.
struct Boot;

impl Window for Boot {
    fn store64(&mut self, offset: u32, value: u64) {
        let (hi, lo) = ((value >> 32) as u32, value as u32);
        unsafe {
            asm!(
                ".set push", ".set noat", ".set mips3",
                "mfc0 {s}, $12",
                "ori {t}, {s}, 0x80",
                "mtc0 {t}, $12",
                "nop", "nop", "nop", "nop",
                "lui {a}, 0x9000", "dsll32 {a}, {a}, 0", "lui {t}, 0x1800", "or {a}, {a}, {t}", "daddu {a}, {a}, {off}",
                "dsll32 {t}, {hi}, 0", "dsll32 {u}, {lo}, 0", "dsrl32 {u}, {u}, 0", "or {t}, {t}, {u}",
                "sd {t}, 0({a})",
                "mtc0 {s}, $12",
                "nop", "nop", "nop", "nop",
                ".set pop",
                off = in(reg) offset, hi = in(reg) hi, lo = in(reg) lo,
                s = out(reg) _, t = out(reg) _, u = out(reg) _, a = out(reg) _,
                options(nostack),
            );
        }
    }
    fn load16(&mut self, offset: u32) -> u16 {
        let v: u32;
        unsafe {
            asm!(
                ".set push", ".set noat", ".set mips3",
                "mfc0 {s}, $12",
                "ori {t}, {s}, 0x80",
                "mtc0 {t}, $12",
                "nop", "nop", "nop", "nop",
                "lui {a}, 0x9000", "dsll32 {a}, {a}, 0", "lui {t}, 0x1800", "or {a}, {a}, {t}", "daddu {a}, {a}, {off}",
                "lhu {v}, 0({a})",
                "mtc0 {s}, $12",
                "nop", "nop", "nop", "nop",
                ".set pop",
                off = in(reg) offset, v = out(reg) v,
                s = out(reg) _, t = out(reg) _, a = out(reg) _,
                options(nostack),
            );
        }
        v as u16
    }
    /// Count runs at half the CPU clock; 50 ticks a microsecond is under that for any clock over 100 MHz.
    fn delay_us(&mut self, us: u32) {
        let t0 = count();
        while count().wrapping_sub(t0) < us * 50 {}
    }
}

/// The stub the shim installed, rebuilt from the same constants (`chainload/ip35`): a mismatch is refused before the erase.
fn stub() -> Vec<u8> {
    use chainload::ip35 as board;
    let p = Ip35Stub {
        blob_flash: board::BLOB_FLASH,
        magic_read: install::IP35.lane.le_fetch(b"NTCL", 0),
        md_pa: board::MD_MEMORY_CONFIG,
        ram_phys: board::RECORD_PHYS,
        words: board::BLOB_BYTES / 4,
        entry: board::LAYER_ENTRY,
    };
    install::stub_bytes(&install::IP35, &ip35_stub_words(p))
}

// ---- the node's processors and its reset

/// A Bedrock register of the node, byte-reversed for a little-endian processor.
fn hub(pa: u32) -> u64 {
    unsafe { ld64(VA_HUB + (pa - HUB_PHYS)) }.swap_bytes()
}

fn set_hub(pa: u32, v: u64) {
    unsafe { sd64(VA_HUB + (pa - HUB_PHYS), v.swap_bytes()) };
}

/// Position `n` is slot `n & 1` of processor interface `n >> 1`.
fn pi(n: u32, reg: u32) -> u32 {
    NODE_NAMED + (n >> 1) * PI1_OFFSET + reg + 8 * (n & 1)
}

pub enum Refused {
    /// Only the boot processor (the one the stage runs on) returns.
    NotBoot,
    /// Another processor's enable would not clear.
    Park,
    Flash(install::Error),
}

fn why(r: &Refused) -> &'static str {
    use install::Error::*;
    match r {
        Refused::NotBoot => "not the boot processor",
        Refused::Park => "another processor would not park",
        Refused::Flash(Flash(_)) => "the flash did not answer as it should",
        Refused::Flash(UnknownPart(..)) => "the flash is not the part the stock PROM accepts",
        Refused::Flash(NotAStockImage) => "sector 0 or the payload is not the stock image",
        Refused::Flash(AlreadyBigEndian) => "the mode word already says big-endian",
        Refused::Flash(NotInstalled) => "the dual-order block is not in sector 0",
        Refused::Flash(StubMismatch) => "the stub in the flash is not the shim's",
        Refused::Flash(NoStockCopy | BadStockCopy) => "no valid stock copy of sector 0 in the flash tail",
        Refused::Flash(_) => "refused",
    }
}

/// Clears each other fitted processor's Bedrock CPU enable (software expectation; QEMU leaves the line unconnected).
/// Returns the positions cleared.
fn park_others(me: u64) -> Result<u32, Refused> {
    let mut cleared = 0;
    for n in (0..4).filter(|&n| u64::from(n) != me && hub(pi(n, CPU_PRESENT_A)) & 1 != 0) {
        set_hub(pi(n, CPU_ENABLE_A), 0);
        cleared |= 1 << n;
        if hub(pi(n, CPU_ENABLE_A)) & 1 != 0 {
            arcfw::p!("[arc] return to IRIX: processor {} did not park\n", n);
            unpark(cleared);
            return Err(Refused::Park);
        }
        arcfw::p!("[arc] return to IRIX: processor {} parked\n", n);
    }
    Ok(cleared)
}

/// Whether a cleared enable survives the node reset is unknown, so none is left clear.
fn unpark(mask: u32) {
    for n in (0..4).filter(|&n| mask >> n & 1 != 0) {
        set_hub(pi(n, CPU_ENABLE_A), 1);
    }
}

/// Every head back to big-endian system mode, as `hand_off_bridge` found them; a node reset leaves them little-endian and the stock
/// PROM's I/O discovery stops. The stage's console is gone after this.
fn restore_heads() {
    #[cfg(feature = "pic")]
    return super::ip53::restore_heads();
    #[cfg(not(feature = "pic"))]
    {
        const SYS_END: u32 = 1 << 9;
        for head in [VA_HEAD_E, VA_HEAD_F] {
            let control = (head + 0x20) as *mut u32;
            unsafe { write_volatile(control, core::ptr::read_volatile(control) | SYS_END) };
        }
    }
}

/// The shim's restart stores, after clearing the stage's SPB so the PROM's second processor does not trust it.
fn reset_node() -> ! {
    use chainload::ip35 as board;
    unsafe { write_volatile(SPB as *mut u32, 0) };
    set_hub(board::NI_RESET_ENABLE, board::RESET_ENABLE);
    set_hub(board::NI_PORT_RESET, board::PORT_RESET_LOCAL);
    loop {}
}

fn return_to_irix() -> Result<Infallible, Refused> {
    let me = hub(HUB_PHYS + PI_CPU_NUM);
    if me != 0 {
        return Err(Refused::NotBoot);
    }
    set_arena();
    let parked = park_others(me)?;
    pr("[arc] return to IRIX: warning: sector 0 is erased next; a power loss before it is rewritten needs external reprogramming\n");
    pr("[arc] return to IRIX: rewriting sector 0 from the stock copy\n");
    let r = install::switch_to_irix(&mut Little(Boot), &install::IP35, &stub());
    unpark(parked);
    r.map_err(Refused::Flash)?;
    pr("[arc] return to IRIX: sector 0 rewritten, big-endian, block kept; resetting the node\n");
    restore_heads();
    reset_node()
}

/// At a restart: switches if `OSMODE` asks for IRIX; returns only when it does not, or is refused.
pub fn if_asked(_: &mut Ip35) {
    let st = fw::stage();
    if !st.wants_irix() {
        return;
    }
    pr("[arc] OSMODE irix: restarting in IRIX\n");
    let Err(r) = return_to_irix();
    arcfw::p!("[arc] return to IRIX refused: {}\n", why(&r));
    st.env.set(b"OSMODE", b"nt");
}

/// The firmware menu, offered where the stage would stop; its one entry is `OSMODE=irix` and a restart.
pub fn menu() -> ! {
    let plat = super::PLAT.m();
    pr("\nFirmware menu\n  1  Restart in IRIX\nSelection: ");
    loop {
        if plat.get() == Some(b'1') {
            pr("1\n");
            fw::stage().env.set(b"OSMODE", b"irix");
            if_asked(plat);
            pr("\nSelection: ");
        }
    }
}

// ---- NT's way back

/// The status the HAL gets for a refusal, which its own `irix::refusal` words.
fn status(e: &install::Error) -> u32 {
    use install::Error::*;
    match e {
        Flash(_) => 1,
        UnknownPart(..) => 2,
        NotAStockImage => 3,
        AlreadyBigEndian => 4,
        NotInstalled => 5,
        StubMismatch => 6,
        NoStockCopy | BadStockCopy => 7,
        _ => 8,
    }
}

/// What the HAL asks of the service: the way back to IRIX, or one variable kept in NT's flash log.
const CMD_SWITCH: u32 = 0;
const CMD_LOG: u32 = 1;
/// The status of a log set that was refused (the part, the pair or the value), apart from the switch's own.
const LOG_REFUSED: u32 = 9;

fn cstr<'a>(p: *const u8) -> &'a [u8] {
    let mut n = 0;
    while unsafe { *p.add(n) } != 0 {
        n += 1;
    }
    unsafe { core::slice::from_raw_parts(p, n) }
}

/// Runs the HAL's request and returns 0, or the refusal's status. Everything it touches is code in the layer's
/// permanent pages, the switch region, the caller's two strings and the flash window: the stage's data pages belong to NT by now.
extern "C" fn switch_main(cmd: u32, name: *const u8, value: *const u8) -> u32 {
    *SERVING.m() = true;
    if cmd == CMD_LOG {
        let (name, value) = (cstr(name), cstr(value));
        let mut bus = Little(Boot);
        let kept = match log::open(&mut bus, &install::IP35) {
            Ok(mut l) => arcfw::flashlog::is_logged(name) && l.set(name, value),
            Err(_) => false,
        };
        return if kept { 0 } else { LOG_REFUSED };
    }
    set_arena();
    install::switch_to_irix(&mut Little(Boot), &install::IP35, &stub()).err().map_or(0, |e| status(&e))
}

/// At start: NT's kept variables from the flash log into `env`. A part or pair the log cannot use leaves `env` as it was.
pub fn load_log(env: &mut arcfw::env::Env) {
    use arcfw::env::Store;
    let mut bus = Little(Boot);
    match log::open(&mut bus, &install::IP35) {
        Ok(mut l) => {
            l.load(env);
            for n in arcfw::flashlog::LOGGED {
                if let Some(v) = env.get(n) {
                    arcfw::p!("flash log: {}={}\n", core::str::from_utf8(n).unwrap_or("?"), core::str::from_utf8(v).unwrap_or("?"));
                }
            }
        }
        Err(e) => arcfw::p!("flash log: not read ({:?})\n", e),
    }
}

/// Set once NT is in the service, so a panic halts without printing: the console state is in pages NT has taken.
#[unsafe(link_section = ".bss.perm")]
static SERVING: Global<bool> = Global::new(false);

pub fn serving() -> bool {
    *SERVING.m()
}

// NT's kernel stack is 12 KiB, so the service takes its own; the caller's registers other than ra and sp survive in `switch_main`'s frame.
global_asm!(
    ".set push", ".set noreorder", ".text",
    ".globl ip35_irix_entry",
    "ip35_irix_entry:",
    "  move $8, $29",
    "  li $29, {top}",
    "  addiu $29, $29, -16",
    "  sw $31, 12($29)",
    "  sw $8, 8($29)",
    "  jal {main}",
    "  nop",
    "  lw $31, 12($29)",
    "  lw $29, 8($29)",
    "  jr $31",
    "  nop",
    ".set pop",
    top = const 0xa000_0000u32 + SWITCH_PHYS + STACK,
    main = sym switch_main,
);

unsafe extern "C" {
    fn ip35_irix_entry();
}

/// What the platform block tells the HAL: the service's KSEG1 address.
pub fn entry() -> u32 {
    ip35_irix_entry as *const () as usize as u32
}
